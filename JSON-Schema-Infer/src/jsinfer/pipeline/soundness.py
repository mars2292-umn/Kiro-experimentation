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

Counting
    Each changed Constraint is one record: a relaxation step and each guard
    change it needs (a ``oneOf`` converted, a ``not`` removed) are records
    of their own. The report has one entry per record.
"""

from __future__ import annotations

from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final, NoReturn

from jsinfer.config.resources import MAX_PASSES
from jsinfer.core.determinism import sorted_canonical_bytes
from jsinfer.core.jsonvalue import JType, jtype
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, Path, ShapePath, key_step
from jsinfer.core.provenance import MONOTONICITY, CandidateScore, ProvenanceRecord, RelaxationRecord, Support
from jsinfer.core.report import InferenceError
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, resolve_pointer, walk
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.core.workers import StageError, chunks, run_chunks
from jsinfer.decide import relax
from jsinfer.decide.engine import MDL_TECHNIQUE, DecisionPoint, RecordTemplate
from jsinfer.decide.relax import Change, Draft, FailureGroup, Inducer, Relaxation, RelaxationError
from jsinfer.io.emit import CleanPass, SchemaEmitter, model_digest
from jsinfer.io.ingest import DocumentStore, parse_document
from jsinfer.io.validator import Compiled, CompileError, Validator
from jsinfer.kernel import adapter as kernel

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

STAGE: Final = "Soundness"
KIND: Final = "relaxation"
CHUNK_SIZE: Final = "ingest.chunk_size"
WIDENING_CHECK, NEXT_PASS = MONOTONICITY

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
        if self.wanted is None or node.nid in self.wanted:
            self.found.setdefault(node.nid, []).append(Instance(self.doc, path, self.clean(value, place), accepted))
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


# The values a keyword says something about; a keyword not listed speaks of every value.
_STRINGS: Final = ("format", "pattern", "minLength", "maxLength")
_NUMBERS: Final = ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum")
_OBJECTS: Final = (
    "properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired", "minProperties", "maxProperties",
)  # fmt: skip
_ARRAYS: Final = ("prefixItems", "items", "contains", "minItems", "maxItems", "uniqueItems")


def _speaks_of(keyword: str, value: Any) -> bool:
    kind = jtype(value)
    for keywords, kinds in (
        (_STRINGS, (JType.STRING,)), (_NUMBERS, (JType.INTEGER, JType.NUMBER)), (_OBJECTS, (JType.OBJECT,)), (_ARRAYS, (JType.ARRAY,)),
    ):  # fmt: skip
        if keyword in keywords:
            return kind in kinds
    return True


def support_of(model: SchemaModel, constraint: ConstraintId, instances: Instances) -> Support:
    """The Support of one Constraint over the instances of a clean pass.

    The total is the node's values the keyword speaks of, all of them consistent. A branch of an ``anyOf`` or
    ``oneOf`` is consistent with the values it accepts.
    """
    seen = [instance for instance in instances.get(constraint.nid, ()) if _speaks_of(constraint.keyword, instance.value)]
    if constraint.keyword in ("anyOf", "oneOf"):
        owner = next(node for _, node in model.nodes() if node.nid == constraint.nid)
        return Support(len(instances.get(owner.kw[constraint.keyword][constraint.item].nid, ())), len(seen))
    return Support(len(seen), len(seen))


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
    touched: dict[ConstraintId, bool] = field(default_factory=dict)  # the Constraints whose record received a change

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
        self.recompute_support()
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
                self.touched[constraint] = True
        for change in changes:
            record_of = RelaxationRecord(change.kind, change.before, change.after, group.documents, shown_by, scores, change.removed)
            for constraint in (_follow(new.moved, constraint) for constraint in change.after_ids):
                if constraint not in now:
                    continue  # a later change of the same edit removed it
                if constraint not in records and template is not None:
                    records[constraint] = template.record(Support(0, 0))
                if constraint in records:
                    records[constraint] = records[constraint].with_change(record_of)
                    self.touched[constraint] = True
            self.report_change(change, group, shown_by, path, scores, removal=template is None and change.removed)
        self.touched = {held: True for held in (_follow(new.moved, constraint) for constraint in self.touched) if held in now}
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

    def remove(self, group: FailureGroup) -> None:
        """Remove one failing Constraint, with the guard changes that put it at a Monotone_Position first."""
        draft, before = Draft(self.model.root), kernel.to_root(self.model)
        conversions, negations = draft.guards(group.nid, group.keyword, group.item)
        whole = []
        for owner in conversions:
            if "anyOf" in draft.node(owner).kw:
                whole.append((owner, "oneOf", None))  # moving it into an `allOf` entry would add a keyword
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

    # --- the end of the stage -----------------------------------------------------------------------

    def recompute_support(self) -> None:
        """The Support of every Constraint whose record received a change, over the final model. Confidences stay."""
        touched = sorted(constraint for constraint in self.touched if constraint in self.model.provenance)
        if not touched:
            return
        wanted = {constraint.nid: True for constraint in touched}
        for _, node in walk(self.model.root):
            if node.nid in wanted:
                wanted.update({branch.nid: True for keyword in ("anyOf", "oneOf") for branch in node.kw.get(keyword, ())})
        instances = _instances(self.model, self.docs, self.flagged, self.indices, self.ctx.validator, True, list(wanted))
        for constraint in touched:
            record = self.model.provenance[constraint]
            self.model.provenance[constraint] = replace(record, support=support_of(self.model, constraint, instances))


def _follow(moved: Mapping[ConstraintId, ConstraintId], constraint: ConstraintId) -> ConstraintId:
    while constraint in moved:
        constraint = moved[constraint]
    return constraint


def run_soundness(
    model: SchemaModel | Sequence[Cover], docs: DocumentStore, flags: FlagSet, ctx: InferenceContext, *, inducer: Inducer | None = None
) -> list[Sound]:
    """Make every covering schema accept every covered document that is not a Flagged_Document.

    Returns one model with its token per covering schema (one for a single model), and writes the counts and the
    changes to the report. The given models are not changed. ``inducer`` re-induces a Pattern from strings; the
    candidate is offered only while ``values.pattern`` is in effect.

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
