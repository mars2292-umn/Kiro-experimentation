"""The soundness stage: every document that is not a Flagged_Document validates against the schema that covers it (Requirement 3).

``run_soundness`` validates the documents, relaxes the Constraints that
fail, and validates again, until a pass finds no failure. It returns each
covering model with a ``CleanPass`` token over that last pass, which the
Schema_Emitter checks before it writes.

One pass is one validation of every covered document that is not flagged,
whatever was sampled before. Passes 1 to ``soundness.max_passes - 1`` are
each followed by relaxation: for every failing Constraint, in target order,
the DecisionEngine selects among the candidates of ``decide.relax``. When
pass ``soundness.max_passes`` still finds a failure, the failing Constraints
are removed instead, one round per pass.

Every change is checked as a whole: the Kernel's ``Widens`` is asked about
the covering schema before and after it. A yes shows that no accepted value
is lost (``widening-check``). A re-induced Pattern the Kernel refuses is
established by the next pass, which validates every document again
(``next-pass``). Any other refused candidate is dropped and reported. The
removal loop makes each removal with the Kernel's ``RemoveAt`` and is
bounded by the Kernel's ``KeywordCount``.

Order independence
    Failures are grouped by target and the groups are processed in target
    order: the pointer of the node token by token, then the keyword, then
    the entry. The values of a group are a multiset. Nothing but the listed
    document indices depends on the order of the documents.

Provenance
    ``finalize_provenance`` is the last step of the stage, made by the
    pipeline once the token is taken. It recomputes the Support of every
    Constraint over the documents and checks that each has one record.

Counting
    Each changed Constraint is one record: a relaxation step and each guard
    change it needs (a ``oneOf`` converted, a ``not`` removed) are records
    of their own. The report has one entry per record.

``oneOf`` after a change (5.5, 11.5)
    After each relaxation, and after each removal round, the Kernel's
    disjointness check is asked again about every ``oneOf`` of the model
    (``recheck_one_of``). A list it no longer accepts goes under
    ``anyOf``, and the branch form of an Exclusion_Rule into the ``not``
    form. Each is a change like any other: shown by the Widening check
    where it accepts the model after it, and by the next pass otherwise,
    as the rewrite of a rule always is. A failure at the branch form of an
    Exclusion_Rule, or inside one of its branches, is answered by that
    rewrite alone, and the removal loop removes such a ``oneOf`` whole:
    a rule is never left as an ``anyOf`` branch list.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final, NoReturn

from jsinfer.config.resources import MAX_PASSES
from jsinfer.core.determinism import sorted_canonical_bytes
from jsinfer.core.jsonvalue import JType, jtype
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, Path, ShapePath, key_step
from jsinfer.core.provenance import (
    MONOTONICITY,
    CandidateScore,
    ProvenanceRecord,
    RelaxationRecord,
    Support,
    check_complete,
    check_records,
    with_support,
)
from jsinfer.core.report import InferenceError
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, constraints_of, resolve_pointer, walk
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.core.workers import StageError, chunks, run_chunks
from jsinfer.decide import relax
from jsinfer.decide.engine import MDL_TECHNIQUE, DecisionPoint, RecordTemplate
from jsinfer.decide.relax import Change, Draft, FailureGroup, Inducer, Relaxation, RelaxationError
from jsinfer.deps import exclusions
from jsinfer.io.emit import CONVERTED, NO_LONGER_DISJOINT, REWRITTEN, CleanPass, Rechecked, SchemaEmitter, join_pointer, model_digest, unaccepted_one_ofs, written
from jsinfer.io.ingest import DocumentStore, parse_document
from jsinfer.io.validator import Compiled, CompileError, Validator
from jsinfer.kernel import adapter as kernel

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

STAGE: Final = "Soundness"
KIND: Final = "relaxation"
CHUNK_SIZE: Final = "ingest.chunk_size"
WIDENING_CHECK, NEXT_PASS = MONOTONICITY
FAILS_BRANCHES: Final = "a document that is no Flagged_Document fails the branches of the rule: the rule is written in the `not` form"

Cover = tuple[SchemaModel, Sequence[int]]
"""A covering schema and the indices of the documents it covers: all of them, or one Schema_Version's."""


def covers_of(model: SchemaModel | Sequence[Cover], docs: DocumentStore) -> list[Cover]:
    """The covers of a call: a single model covers every document."""
    return [(model, range(len(docs)))] if isinstance(model, SchemaModel) else list(model)


# ---------------------------------------------------------------------------
# Flags
# ---------------------------------------------------------------------------

Place = tuple[str | int, ...]
"""Where a value sits in a document: keys and element positions."""


def recheck_one_of(model: SchemaModel) -> list[Rechecked]:
    """Ask the Kernel again about every ``oneOf`` of the model, and take away those it no longer accepts (5.5, 11.5).

    It stands here and not in the Schema_Emitter because it rewrites rules
    with the Dependency_Miner's code, which the check of a Certificate must
    not import (38.3). Called after a pass that may have changed something inside a branch.
    The Variant or Tagged_Union branches go under ``anyOf``, their records
    with them; beside an ``anyOf`` the node holds already, into a new
    ``allOf`` entry. The branch form of an Exclusion_Rule is rewritten into
    the ``not`` form of 11.6. Each record concerned names the change and its
    reason in its details. The model is changed in place; the changes come
    back in tree order.
    """
    done = []
    for pointer, node in unaccepted_one_ofs(model):
        here, before = join_pointer(pointer, "oneOf"), written(node, "oneOf")
        note = {"branch_form": {"from": "oneOf", "reason": NO_LONGER_DISJOINT}}
        if exclusions.is_branch_form(model.provenance, node):
            ids = exclusions.rewrite_as_not(node, model.provenance, NO_LONGER_DISJOINT)
            done.append(Rechecked(REWRITTEN, here, before, written(node, "not"), ids))
            continue
        branches = node.kw.pop("oneOf")
        holder, extra = node, []
        if "anyOf" in node.kw:
            holder = SchemaNode()
            node.kw.setdefault("allOf", []).append(holder)
            extra = [ConstraintId(node.nid, "allOf")]
        holder.kw["anyOf"] = branches
        ids = []
        for index in range(len(branches)):
            record = model.provenance.pop(ConstraintId(node.nid, "oneOf", index), None)
            ids.append(ConstraintId(holder.nid, "anyOf", index))
            if record is not None:
                model.provenance[ids[-1]] = replace(record, details={**record.details, **note})
                if extra:
                    model.provenance.setdefault(extra[0], model.provenance[ids[-1]])
        done.append(Rechecked(CONVERTED, here, before, written(holder, "anyOf"), (*ids, *extra)))
    return done


@dataclass(frozen=True)
class Flagged:
    """The flags by document: the whole documents set aside, and the flagged values inside the others."""

    whole: Mapping[int, bool]
    inside: Mapping[int, Mapping[Place, bool]]

    def is_flagged_document(self, doc: int) -> bool:
        """Whether the document is a Flagged_Item or holds one."""
        return doc in self.whole or doc in self.inside


def flagged_places(docs: DocumentStore, flags: FlagSet) -> Flagged:
    """Find the flagged rows in the documents.

    A flagged item is a row of an ObservationStore column. The rows of a column are in document order and, inside
    a document, in the order of the walk, so counting along the same walk gives the place of a row.
    """
    whole = {int(doc): True for doc in flags.documents()}
    wanted: dict[ShapePath, dict[int, bool]] = {}
    for column, row in flags.items():
        if column == ROOT:
            whole[row] = True
        else:
            wanted.setdefault(column, {})[row] = True
    inside: dict[int, dict[Place, bool]] = {}
    if wanted:
        counts: dict[ShapePath, int] = {}

        def visit(shape: ShapePath, value: Any, doc: int, place: Place) -> None:
            row = counts.get(shape, 0)
            counts[shape] = row + 1
            if row in wanted.get(shape, {}):
                inside.setdefault(doc, {})[place] = True
            if isinstance(value, dict):
                for key, member in value.items():
                    visit((*shape, MAPVAL_STEP), member, doc, (*place, key))
            elif isinstance(value, list):
                for position, element in enumerate(value):
                    visit((*shape, ELEM_STEP), element, doc, (*place, position))

        for doc in range(len(docs)):
            visit(ROOT, docs[doc], doc, ())
    return Flagged(whole, inside)


def _without(value: Any, place: Place, flagged: Mapping[Place, bool]) -> Any:
    """The value without the flagged members and elements inside it."""
    if isinstance(value, dict):
        return {key: _without(member, (*place, key), flagged) for key, member in value.items() if (*place, key) not in flagged}
    if isinstance(value, list):
        return [_without(element, (*place, at), flagged) for at, element in enumerate(value) if (*place, at) not in flagged]
    return value


# ---------------------------------------------------------------------------
# One validation pass
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class PassResult:
    """One validation of a covering schema's documents."""

    flagged: int  # the covered Flagged_Documents, which are not validated
    validated: int
    failed: tuple[int, ...]  # the documents that failed
    groups: tuple[FailureGroup, ...]  # in target order


_Failure = tuple[str, str, "str | None", Any]
_held: dict[str, Compiled] = {}  # the schema of the pass in progress, compiled once per process


def _validate_unit(unit: tuple[Compiled, list[tuple[int, bytes]]]) -> list[tuple[int, list[_Failure]]]:
    """Validate one chunk: the documents that fail, each with its failing targets and the values they reject."""
    given, documents = unit
    if given.digest not in _held:
        _held.clear()
        _held[given.digest] = given
    compiled, validator, out = _held[given.digest], Validator(), []
    for index, raw in documents:
        document = parse_document(raw)[0]
        if not validator.is_valid(compiled, document):
            out.append((index, [(p, keyword, item, value) for p, keyword, item, _, value in relax.targets_of(validator, compiled, document)]))
    return out


def validate_pass(model: SchemaModel | Sequence[Cover], docs: DocumentStore, flags: FlagSet, ctx: InferenceContext) -> list[PassResult]:
    """Validate every covered document that is not a Flagged_Document, and group the failures by Constraint.

    One result per covering schema. The chunks depend on the covered documents and on ``ingest.chunk_size``, and
    the results are merged in chunk order, so the worker count changes nothing.
    """
    return _validate(covers_of(model, docs), docs, flagged_places(docs, flags), ctx)


def _validate(covers: Sequence[Cover], docs: DocumentStore, flagged: Flagged, ctx: InferenceContext) -> list[PassResult]:
    size, workers = ctx.resources.read(CHUNK_SIZE), ctx.resources.read("workers")
    results = []
    for model, indices in covers:
        compiled = ctx.validator.compile(SchemaEmitter().layout(model)[0])
        checked = [int(index) for index in indices if not flagged.is_flagged_document(int(index))]
        units = [(compiled, [(index, docs.raw(index)) for index in checked[span.start : span.stop]]) for span in chunks(len(checked), size)]
        failed: list[int] = []
        found: dict[tuple[str, str, str | None], list[tuple[int, Any]]] = {}
        for part in run_chunks(_validate_unit, units, workers, STAGE):
            for index, failures in part:
                failed.append(index)
                for pointer, keyword, item, value in failures:
                    found.setdefault((pointer, keyword, item), []).append((index, value))
        groups = [relax.group_of(p, keyword, item, resolve_pointer(model, p).nid, failures) for (p, keyword, item), failures in found.items()]
        results.append(PassResult(len(indices) - len(checked), len(checked), tuple(sorted(failed)), tuple(sorted(groups, key=lambda g: g.order))))
    return results


# ---------------------------------------------------------------------------
# The instance walk
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Instance:
    """One value a schema node is evaluated on."""

    doc: int
    path: Path
    value: Any  # without the Flagged_Items inside it
    accepted: bool


class _Walk:
    """Walks documents along a schema and collects what each node is evaluated on."""

    def __init__(self, root: SchemaNode, validator: Validator, wanted: Mapping[int, bool] | None) -> None:
        self.root, self.validator, self.wanted = root, validator, wanted
        self.found: dict[int, list[Instance]] = {}
        self.compiled: dict[int, Compiled] = {}
        self.defs: dict[str, SchemaNode] = root.kw.get("$defs", {})
        self.doc, self.flagged = 0, {}  # the document being walked, and the flagged places in it

    def document(self, doc: int, value: Any, flagged: Mapping[Place, bool], accepted: bool | None) -> None:
        self.doc, self.flagged = doc, flagged
        self.visit(self.root, value, (), (), accepted)

    def accepts(self, node: SchemaNode, value: Any, place: Place) -> bool:
        if node.boolean is not None:
            return node.boolean
        if node.nid not in self.compiled:
            whole = SchemaNode(kw={**node.kw, "$defs": self.defs}) if self.defs else node
            self.compiled[node.nid] = self.validator.compile(SchemaEmitter().layout(whole)[0])
        return self.validator.is_valid(self.compiled[node.nid], self.clean(value, place))

    def clean(self, value: Any, place: Place) -> Any:
        return _without(value, place, self.flagged) if self.flagged else value

    def visit(self, node: SchemaNode, value: Any, path: Path, place: Place, accepted: bool | None) -> None:
        """``accepted`` is True when the node is known to accept the value, and None when that must be found out."""
        if accepted is None:
            accepted = self.accepts(node, value, place)
        self.see(node, value, path, place, accepted)
        if node.boolean is not None:
            return
        # A value the node accepts is accepted by every subschema it must satisfy; of a rejected one that is not known.
        known, kw = True if accepted else None, node.kw
        name = relax.reference_target(node)
        if name is not None and name in self.defs:
            self.visit(self.defs[name], value, path, place, known)
        for entry in kw.get("allOf", ()):
            self.visit(entry, value, path, place, known)
        for keyword in ("anyOf", "oneOf"):
            for branch in kw.get(keyword, ()):
                if self.accepts(branch, value, place):
                    self.visit(branch, value, path, place, True)
        if "if" in kw:
            holds = self.accepts(kw["if"], value, place)
            self.visit(kw["if"], value, path, place, True if holds else None)
            then = kw.get("then" if holds else "else")
            if then is not None:
                self.visit(then, value, path, place, known)
        if isinstance(value, dict):
            self.members(kw, value, path, place, known)
        elif isinstance(value, list):
            self.elements(kw, value, path, place, known)

    def see(self, node: SchemaNode, value: Any, path: Path, place: Place, accepted: bool) -> None:
        """One value ``node`` is evaluated on."""
        if self.wanted is None or node.nid in self.wanted:
            self.found.setdefault(node.nid, []).append(Instance(self.doc, path, self.clean(value, place), accepted))

    def members(self, kw: Mapping[str, Any], value: dict[str, Any], path: Path, place: Place, known: bool | None) -> None:
        properties, patterns = kw.get("properties", {}), kw.get("patternProperties", {})
        for key, member in value.items():
            here = (*place, key)
            if here in self.flagged:
                continue  # neither the value nor its key counts
            if "propertyNames" in kw:
                self.visit(kw["propertyNames"], key, path, here, known)
            routed = False
            if key in properties:
                routed = True
                self.visit(properties[key], member, (*path, key_step(key)), here, known)
            for pattern, below in patterns.items():
                if self.validator.matches_pattern(pattern, key):
                    routed = True
                    self.visit(below, member, (*path, MAPVAL_STEP), here, known)
            if not routed and "additionalProperties" in kw:
                self.visit(kw["additionalProperties"], member, (*path, MAPVAL_STEP), here, known)

    def elements(self, kw: Mapping[str, Any], value: list[Any], path: Path, place: Place, known: bool | None) -> None:
        prefix, below = kw.get("prefixItems", ()), (*path, ELEM_STEP)
        for at, element in enumerate(value):
            here = (*place, at)
            if here in self.flagged:
                continue
            if at < len(prefix):
                self.visit(prefix[at], element, below, here, known)
            elif "items" in kw:
                self.visit(kw["items"], element, below, here, known)
            if "contains" in kw and self.accepts(kw["contains"], element, here):
                self.visit(kw["contains"], element, below, here, True)


Instances = Mapping[int, Sequence[Instance]]
"""The instances of each node, by node id. A node that sees none has no entry."""


def count_instances(
    model: SchemaModel, docs: DocumentStore, flags: FlagSet, *, indices: Iterable[int] | None = None,
    validator: Validator | None = None, accepted: bool = False, wanted: Iterable[int] | None = None,
) -> Instances:  # fmt: skip
    """The values every schema node is evaluated on, and whether the node accepts each.

    ``anyOf`` and ``oneOf`` branches and ``contains`` see the values they accept, and ``then`` and ``else`` the
    values the ``if`` sends them; the contents of ``not`` are not walked; a ``$ref`` continues in the ``$defs``
    entry it names, which therefore sees the values of every referencing site. Documents that are Flagged_Items
    are skipped, a Flagged_Item inside a document is never entered, and its key is not counted.

    ``indices`` are the covered documents (default: all). ``accepted`` says that the model is known to accept
    every document without a Flagged_Item, as after a clean pass. ``wanted`` keeps the instances of some nodes only.
    """
    return _instances(model, docs, flagged_places(docs, flags), range(len(docs)) if indices is None else indices, validator or Validator(), accepted, wanted)


def _instances(
    model: SchemaModel, docs: DocumentStore, flagged: Flagged, indices: Iterable[int], validator: Validator, accepted: bool, wanted: Iterable[int] | None
) -> Instances:
    found = _Walk(model.root, validator, None if wanted is None else {nid: True for nid in wanted})
    for index in (int(index) for index in indices):
        if index in flagged.whole:
            continue
        inside = flagged.inside.get(index, {})
        found.document(index, docs[index], inside, True if accepted and not inside else None)
    return found.found


def instances_of(instances: Instances, nid: int, failures: Sequence[tuple[int, Any]] = ()) -> View:
    """The instances of one node as the root view of a small ObservationStore.

    ``failures`` are the node's failing values with their documents; those the walk missed are added. The view's
    Path is the node's: of the Paths the node is reached by, the one with the fewest steps, then the first in order.
    """
    held = instances.get(nid, ())
    seen: dict[tuple[int, bytes], bool] = {}
    if failures:
        failing = {doc: True for doc, _ in failures}
        seen = {(instance.doc, sorted_canonical_bytes(instance.value)): True for instance in held if instance.doc in failing}
    values = [instance.value for instance in held]
    values += [value for doc, value in failures if (doc, sorted_canonical_bytes(value)) not in seen]
    path = min({instance.path: True for instance in held}, key=lambda path: (len(path), path), default=ROOT)
    return replace(root_view(build_store(values, max(1, len(values))), FlagSet()), path=path)


# ---------------------------------------------------------------------------
# Provenance finalization
# ---------------------------------------------------------------------------

# The values a keyword says something about; a keyword not listed speaks of every value.
_STRINGS: Final = ("format", "pattern", "minLength", "maxLength", "x-latent-type")
_NUMBERS: Final = ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum")
_OBJECTS: Final = (
    "properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired", "minProperties", "maxProperties",
)  # fmt: skip
_ARRAYS: Final = ("prefixItems", "items", "contains", "minItems", "maxItems", "uniqueItems", "x-array-pattern")
_SPEAKS_OF: Final[dict[str, tuple[JType, ...]]] = {
    keyword: kinds
    for keywords, kinds in ((_STRINGS, (JType.STRING,)), (_NUMBERS, (JType.INTEGER, JType.NUMBER)), (_OBJECTS, (JType.OBJECT,)), (_ARRAYS, (JType.ARRAY,)))
    for keyword in keywords
}
# What a keyword is judged together with.
_BESIDE: Final = {"additionalProperties": ("properties", "patternProperties")}
# Keywords that speak of the keys or the size: a flagged member's key is held, and a flagged element has its place.
_OF_THE_WHOLE: Final = ("required", "dependentRequired", "minProperties", "maxProperties", "minItems", "maxItems")


@dataclass
class Tally:
    """What provenance finalization counts: per node, the values it is evaluated on; per Constraint, those that violate it."""

    seen: dict[int, dict[JType, int]] = field(default_factory=dict)
    refused: dict[int, int] = field(default_factory=dict)  # the values the node as a whole rejects
    violated: dict[ConstraintId, int] = field(default_factory=dict)

    def add(self, other: Tally) -> None:
        for nid, kinds in other.seen.items():
            held = self.seen.setdefault(nid, {})
            for kind, count in kinds.items():
                held[kind] = held.get(kind, 0) + count
        for nid, count in other.refused.items():
            self.refused[nid] = self.refused.get(nid, 0) + count
        for constraint, count in other.violated.items():
            self.violated[constraint] = self.violated.get(constraint, 0) + count

    def total(self, nid: int, kinds: Sequence[JType] | None = None) -> int:
        held = self.seen.get(nid, {})
        return sum(held.values()) if kinds is None else sum(held.get(kind, 0) for kind in kinds)


class _Count(_Walk):
    """The walk that keeps counts and no values."""

    def __init__(self, root: SchemaNode, validator: Validator) -> None:
        super().__init__(root, validator, None)
        self.tally = Tally()
        # A value the `if` rejects is no evidence against the Constraints inside it.
        self.tried = {inner.nid: True for _, node in walk(root) if isinstance(node.kw.get("if"), SchemaNode) for _, inner in walk(node.kw["if"])}

    def see(self, node: SchemaNode, value: Any, path: Path, place: Place, accepted: bool) -> None:
        kinds, kind = self.tally.seen.setdefault(node.nid, {}), jtype(value)
        kinds[kind] = kinds.get(kind, 0) + 1
        if accepted or node.nid in self.tried:
            return
        self.tally.refused[node.nid] = self.tally.refused.get(node.nid, 0) + 1
        for constraint in constraints_of(node):
            speaks = kind in _SPEAKS_OF.get(constraint.keyword, (kind,))
            if speaks and constraint.keyword not in ("anyOf", "oneOf", "propertyNames") and not self.holds(node, constraint, value, place):
                self.tally.violated[constraint] = self.tally.violated.get(constraint, 0) + 1

    def holds(self, node: SchemaNode, constraint: ConstraintId, value: Any, place: Place) -> bool:
        """Whether the value satisfies one Constraint of the node, Flagged_Items inside it aside."""
        keyword, item, kw = constraint.keyword, constraint.item, node.kw
        if keyword in ("prefixItems", "items"):
            prefix = kw.get("prefixItems", [])
            below = prefix if keyword == "prefixItems" else [None] * len(prefix) + [kw["items"]] * max(0, len(value) - len(prefix))
            pairs = enumerate(zip(value, below, strict=False))
            return all((*place, at) in self.flagged or on is None or self.accepts(on, element, (*place, at)) for at, (element, on) in pairs)
        held = [item] if keyword == "required" else {item: kw[keyword][item]} if keyword == "dependentRequired" else kw[keyword]
        alone = {keyword: held, **{name: kw[name] for name in _BESIDE.get(keyword, ()) if name in kw}}
        if self.defs:
            alone["$defs"] = self.defs
        compiled = self.validator.compile(SchemaEmitter().layout(SchemaNode(kw=alone))[0])
        return self.validator.is_valid(compiled, value if keyword in _OF_THE_WHOLE else self.clean(value, place))


_Unit = tuple[SchemaNode, list[tuple[int, bytes, Mapping[Place, bool]]]]


def _count_unit(unit: _Unit) -> Tally:
    root, documents = unit
    counting = _Count(root, Validator())
    for index, raw, inside in documents:
        # After a clean pass the schema accepts every document that holds no Flagged_Item.
        counting.document(index, parse_document(raw)[0], inside, None if inside else True)
    return counting.tally


def _support(nodes: Mapping[int, SchemaNode], constraint: ConstraintId, tally: Tally) -> Support:
    node, keyword = nodes[constraint.nid], constraint.keyword
    if keyword in ("anyOf", "oneOf"):  # a branch is consistent with the values it accepts
        return Support(tally.total(node.kw[keyword][constraint.item].nid), tally.total(node.nid))
    if keyword == "propertyNames":  # the keys, not the objects
        inner = node.kw[keyword].nid
        return Support(tally.total(inner) - tally.refused.get(inner, 0), tally.total(inner))
    total = tally.total(node.nid, _SPEAKS_OF.get(keyword))
    return Support(total - tally.violated.get(constraint, 0), total)


def recompute_support(
    model: SchemaModel, docs: DocumentStore, flags: FlagSet, *, indices: Iterable[int] | None = None, workers: int = 1, chunk_size: int = 2000
) -> None:
    """Recompute the Support of every Provenance_Record over the final model, and the default Confidences with it.

    The model accepts every covered document that is not a Flagged_Document. The total of a Constraint is the
    non-flagged values at its node that its keyword speaks of (strings for ``maxLength``, objects for
    ``required``), or the keys for ``propertyNames``; a Constraint in a ``$defs`` entry counts those of every
    referencing site, and one inside ``not`` counts none. Counting is by document, so it is split into chunks.
    """
    flagged = flagged_places(docs, flags)
    covered = [index for index in (int(index) for index in (range(len(docs)) if indices is None else indices)) if index not in flagged.whole]
    units = [
        (model.root, [(index, docs.raw(index), flagged.inside.get(index, {})) for index in covered[span.start : span.stop]])
        for span in chunks(len(covered), chunk_size)
    ]
    tally = Tally()
    for part in run_chunks(_count_unit, units, workers, STAGE):
        tally.add(part)
    nodes = {node.nid: node for _, node in model.nodes()}
    for constraint, record in model.provenance.items():
        if constraint.nid in nodes:  # any other is an orphan, which the check that follows reports
            model.provenance[constraint] = with_support(record, _support(nodes, constraint, tally))


def finalize_provenance(
    model: SchemaModel, docs: DocumentStore, flags: FlagSet, *, indices: Iterable[int] | None = None, workers: int = 1, chunk_size: int = 2000,
    enabled: Callable[[str], bool] = lambda technique: True,
) -> None:  # fmt: skip
    """The last step of the stage, after the token is taken: Supports, default Confidences, and one sound record per Constraint.

    Only Provenance_Records change. The ``format`` or ``pattern`` of a ``propertyNames`` shares the record of the
    ``propertyNames``. ``enabled`` says whether the run enables a Technique. Raises ``ProvenanceError``.
    """
    for _, node in model.nodes():
        names = node.kw.get("propertyNames")
        record = model.provenance.get(ConstraintId(node.nid, "propertyNames"))
        if isinstance(names, SchemaNode) and record is not None:
            for keyword in ("format", "pattern"):
                if keyword in names.kw:
                    model.provenance.setdefault(ConstraintId(names.nid, keyword), record)
    check_complete(model.constraints(), model.provenance)
    recompute_support(model, docs, flags, indices=indices, workers=workers, chunk_size=chunk_size)
    check_records(model.provenance, enabled)


# ---------------------------------------------------------------------------
# The stage
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Sound:
    """A covering model every covered document that is not flagged validates against, with the token of the pass that showed it."""

    model: SchemaModel
    token: CleanPass


@dataclass
class _Run:
    """The state of one covering schema in the stage."""

    version: int
    model: SchemaModel
    indices: Sequence[int]
    docs: DocumentStore
    flagged: Flagged
    ctx: InferenceContext
    inducer: Inducer | None
    relaxations: int = 0
    removals: int = 0
    passes: int = 0

    # --- passes -----------------------------------------------------------------------------------

    def validate(self) -> PassResult:
        self.passes += 1
        return _validate([(self.model, self.indices)], self.docs, self.flagged, self.ctx)[0]

    def run(self, max_passes: int) -> Sound:
        first = result = self.validate()
        limit_reached = False
        start = rounds = 0
        while result.failed:
            if self.passes < max_passes:
                for group in result.groups:
                    self.relax(group)
            else:
                if not limit_reached:
                    limit_reached, start = True, kernel.keyword_count(kernel.to_root(self.model))
                rounds += 1
                if rounds > start:
                    raise RelaxationError(f"the removal loop needs more rounds than the {start} Removable_Keywords it started with")
                self.remove_round(result.groups)
            result = self.validate()
        token = CleanPass(model_digest(self.model))
        self.ctx.report.soundness("counts", None, {
            "version": self.version, "flagged": first.flagged, "validated": first.validated, "failed_first_pass": len(first.failed),
            "relaxations": self.relaxations, "removals": self.removals, "passes": self.passes, "limit_reached": limit_reached,
        })  # fmt: skip
        return Sound(self.model, token)

    # --- relaxation -------------------------------------------------------------------------------

    def relax(self, found: FailureGroup) -> None:
        """Select and apply one relaxation for a failure group, against the model as relaxed so far."""
        group = relax.still_failing(found, self.model, self.ctx)
        if group is None:
            return  # an earlier change of this pass took care of it
        if self.rewrite_rule(group):
            return
        ctx = self.ctx
        scored = ctx.in_effect(MDL_TECHNIQUE, KIND)[0]  # type: ignore[misc]
        inducing = self.inducer is not None and ctx.in_effect(relax.PATTERN_TECHNIQUE, relax.PATTERN_KIND)[0]  # type: ignore[misc]
        wanted = [group.nid, *(node.nid for _, node in self.model.nodes() if inducing and "pattern" in node.kw)]
        instances = _instances(self.model, self.docs, self.flagged, self.indices, ctx.validator, False, wanted)
        view = instances_of(instances, group.nid, group.failures)
        pool = relax.candidates(
            group, self.model, ctx, instances=lambda nid: [instance.value for instance in instances.get(nid, ())], inducer=self.inducer,
        )  # fmt: skip
        scores = {c.kind: ctx.scorer.score(c.node, view, root=c.root) for c in pool} if scored else {}  # type: ignore[union-attr]
        before, pointer = kernel.to_root(self.model), Draft(self.model.root).label(group.nid, group.keyword, group.item)
        while pool:
            offered = [replace(c.candidate(), score=scores.get(c.kind)) for c in pool]
            decision = ctx.engine.resolve(DecisionPoint(KIND, view.path, {"constraint": pointer}), offered, view)  # type: ignore[union-attr]
            # The Fallback_Behavior names the documented order and not a candidate: its first one is taken.
            kind = decision.selected.outcome if decision.selected is not None else min(pool, key=lambda c: c.order_key).kind
            chosen = next(c for c in pool if c.kind == kind)
            if kernel.widens(before, kernel.to_root(SchemaModel(chosen.root))):
                shown_by = WIDENING_CHECK
            elif chosen.reinduced:
                shown_by = NEXT_PASS
            else:
                ctx.report.soundness("rejected_edit", view.path, {
                    "version": self.version, "constraint": pointer, "candidate": chosen.kind, "documents": list(group.documents),
                })  # fmt: skip
                pool.remove(chosen)
                continue
            scores_listed = tuple(c for c in decision.resolution.candidates if any(c.outcome == offer.kind for offer in pool))
            self.apply(chosen, chosen.changes, group, shown_by, view.path, scores_listed, decision.template)
            self.relaxations += len(chosen.changes)
            self.recheck(group.documents)
            return
        raise RelaxationError(f"the Widening check refuses every relaxation of {pointer!r}, its removal included")

    def apply(
        self, new: Relaxation | Draft, changes: Sequence[Change], group: FailureGroup, shown_by: str, path: Path | None,
        scores: tuple[CandidateScore, ...], template: RecordTemplate | None,
    ) -> None:  # fmt: skip
        """Take the edited tree as the model, with the Provenance_Records carried over and each change recorded."""
        old = {constraint: True for constraint in self.model.constraints()}
        model = replace(self.model, root=new.root, provenance={})
        now = {constraint: True for constraint in model.constraints()}
        records: dict[ConstraintId, ProvenanceRecord] = {}
        for constraint, record in self.model.provenance.items():
            held = _follow(new.moved, constraint)
            if held in now:
                records[held] = record
        arrived = {_follow(new.moved, constraint): True for constraint in old}
        for constraint in now:
            # A Constraint the change created has no other producer than the decision.
            if constraint not in arrived and template is not None:
                records.setdefault(constraint, template.record(Support(0, 0)))
        for change in changes:
            record_of = RelaxationRecord(change.kind, change.before, change.after, group.documents, shown_by, scores, change.removed)
            for constraint in (_follow(new.moved, constraint) for constraint in change.after_ids):
                if constraint not in now:
                    continue  # a later change of the same edit removed it
                if constraint not in records and template is not None:
                    records[constraint] = template.record(Support(0, 0))
                if constraint in records:
                    records[constraint] = records[constraint].with_change(record_of)
            self.report_change(change, group, shown_by, path, scores, removal=template is None and change.removed)
        model.provenance.update(records)
        self.model = model

    def report_change(
        self, change: Change, group: FailureGroup, shown_by: str, path: Path | None, scores: tuple[CandidateScore, ...], *, removal: bool
    ) -> None:
        body: dict[str, Any] = {"version": self.version, "constraint": change.pointer, "keyword": change.keyword}
        body |= {"change": change.kind, "before": change.before}
        if change.removed:
            body["removed"] = True
        else:
            body["after"] = change.after
        body["documents"] = list(group.documents)
        body["monotonicity"] = shown_by
        if scores:
            body["candidates"] = [{"outcome": c.outcome, **({"score": c.score} if c.score is not None else {})} for c in scores]
        self.ctx.report.soundness("removed" if removal else "relaxation", path, body)

    # --- `oneOf` after a change (5.5, 11.5) ---------------------------------------------------------

    def _copy(self) -> SchemaModel:
        return replace(self.model, root=relax.copy_tree(self.model.root), provenance=dict(self.model.provenance))

    def _take(self, model: SchemaModel, changes: Sequence[Rechecked], documents: Sequence[int], reason: str) -> None:
        """Take a model in which a ``oneOf`` was converted or rewritten, each such change with its record and its entry."""
        shown_by = WIDENING_CHECK if kernel.widens(kernel.to_root(self.model), kernel.to_root(model)) else NEXT_PASS
        for change in changes:
            record_of = RelaxationRecord(change.kind, change.before, change.after, tuple(documents), shown_by)
            for constraint in change.constraints:
                if constraint in model.provenance:
                    model.provenance[constraint] = model.provenance[constraint].with_change(record_of)
            self.ctx.report.soundness("relaxation", None, {
                "version": self.version, "constraint": change.pointer, "keyword": "oneOf", "change": change.kind, "before": change.before,
                "after": change.after, "documents": list(documents), "monotonicity": shown_by, "reason": reason,
            })  # fmt: skip
        self.model = model
        self.relaxations += len(changes)

    def recheck(self, documents: Sequence[int]) -> None:
        """Ask the Kernel again about every ``oneOf`` after a change, and take what ``recheck_one_of`` makes of the model."""
        if not any("oneOf" in node.kw for _, node in self.model.nodes() if node.boolean is None):
            return
        model = self._copy()
        changes = recheck_one_of(model)
        if changes:
            self._take(model, changes, documents, NO_LONGER_DISJOINT)

    def rule_above(self, model: SchemaModel, nid: int, keyword: str) -> tuple[str, SchemaNode] | None:
        """The schema object whose Exclusion_Rule branch form the target is, or lies in a branch of."""
        for pointer, node in model.nodes():
            if node.boolean is None and "oneOf" in node.kw and exclusions.is_branch_form(model.provenance, node):
                inside = {inner.nid for branch in node.kw["oneOf"] for _, inner in walk(branch)}
                if nid in inside or (nid == node.nid and keyword == "oneOf"):
                    return pointer, node
        return None

    def rewrite_rule(self, group: FailureGroup) -> bool:
        """Answer a failure at the branch form of an Exclusion_Rule by the ``not`` form of the rule (11.6); the next pass establishes it."""
        if self.rule_above(self.model, group.nid, group.keyword) is None:
            return False
        model = self._copy()
        pointer, node = self.rule_above(model, group.nid, group.keyword)  # type: ignore[misc]
        here, before = join_pointer(pointer, "oneOf"), relax.shown({"oneOf": node.kw["oneOf"]})["oneOf"]
        ids = exclusions.rewrite_as_not(node, model.provenance, FAILS_BRANCHES)
        change = Rechecked(REWRITTEN, here, before, relax.shown({"not": node.kw["not"]})["not"], ids)
        self._take(model, [change], group.documents, FAILS_BRANCHES)
        return True

    # --- removal ----------------------------------------------------------------------------------

    def remove_round(self, groups: Sequence[FailureGroup]) -> None:
        before = kernel.keyword_count(kernel.to_root(self.model))
        for found in groups:
            group = relax.still_failing(found, self.model, self.ctx)
            if group is not None:
                self.remove(group)
        after = kernel.keyword_count(kernel.to_root(self.model))
        if after >= before:
            raise RelaxationError(f"a removal round left {after} of {before} Removable_Keywords")
        self.recheck(sorted({document for found in groups for document in found.documents}))

    def remove(self, group: FailureGroup) -> None:
        """Remove one failing Constraint, with the guard changes that put it at a Monotone_Position first."""
        draft, before = Draft(self.model.root), kernel.to_root(self.model)
        conversions, negations = draft.guards(group.nid, group.keyword, group.item)
        whole = []
        for owner in conversions:
            if "anyOf" in draft.node(owner).kw or exclusions.is_branch_form(self.model.provenance, draft.node(owner)):
                # Moving it into an `allOf` entry would add a keyword, and a rule is no `anyOf` branch list (11.5).
                whole.append((owner, "oneOf", None))
            else:
                draft.record_conversion(owner)
        for target in [*((owner, keyword, None) for owner, keyword in negations), *whole, (group.nid, group.keyword, group.item)]:
            if draft.holds(*target):  # not when it went with an enclosing one
                self.remove_one(draft, *target)
        if not kernel.widens(before, kernel.to_root(SchemaModel(draft.root))):
            raise RelaxationError(f"the Widening check refuses the removal of {group.keyword!r} at {group.pointer!r}")
        self.apply(draft, draft.changes, group, WIDENING_CHECK, None, (), None)
        removed = sum(1 for change in draft.changes if change.removed)
        self.removals += removed
        self.relaxations += len(draft.changes) - removed

    @staticmethod
    def remove_one(draft: Draft, nid: int, keyword: str, item: str | None) -> None:
        """One removal, made by the Kernel and mirrored on the draft, which keeps the node ids."""
        root = kernel.to_root(SchemaModel(draft.root))
        for pointer in reversed(draft.pointers(nid, keyword, item)):  # from the last dependent, so that the pointers stay right
            root = kernel.remove_at(root, pointer)
        draft.record_removal(nid, keyword, item)
        if kernel.to_root(SchemaModel(draft.root)) != root:
            raise RelaxationError(f"the removal of {keyword!r} differs from the Kernel's")


def _follow(moved: Mapping[ConstraintId, ConstraintId], constraint: ConstraintId) -> ConstraintId:
    while constraint in moved:
        constraint = moved[constraint]
    return constraint


def run_soundness(
    model: SchemaModel | Sequence[Cover], docs: DocumentStore, flags: FlagSet, ctx: InferenceContext, *, inducer: Inducer | None = None
) -> list[Sound]:
    """Make every covering schema accept every covered document that is not a Flagged_Document.

    Returns one model with its token per covering schema (one for a single model), and writes the counts and the
    changes to the report. The Supports of the records are those ``finalize_provenance`` is still to recompute.
    The given models are not changed. ``inducer`` re-induces a Pattern from strings; the candidate is offered only while ``values.pattern`` is in effect.

    Raises ``InferenceError`` at stage ``Soundness`` for a schema outside the Kernel_Fragment or not Guarded,
    which is asked before the first pass whether or not a document fails, and for any internal error.
    """

    def fail(message: str, cause: Exception) -> NoReturn:
        ctx.report.status_failed(STAGE, message)
        raise InferenceError(STAGE, ctx.report.build(), message) from cause

    covers = covers_of(model, docs)
    try:
        for held, _ in covers:
            kernel.to_root(held)
        max_passes, flagged = ctx.resources.read(MAX_PASSES), flagged_places(docs, flags)
        return [_Run(version, held, indices, docs, flagged, ctx, inducer).run(max_passes) for version, (held, indices) in enumerate(covers)]
    except kernel.KernelUnsupported as error:
        fail(f"the schema is outside the Kernel_Fragment: {error.construct} at {error.pointer!r}", error)
    except (kernel.KernelRefused, RelaxationError, CompileError, StageError) as error:
        fail(str(error), error)
