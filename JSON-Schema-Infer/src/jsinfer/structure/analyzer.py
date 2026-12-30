"""The Structure_Analyzer walk: from the root view of a collection to its Schema_Model (Requirements 4, 5, 7, 9 and 15).

``StructureAnalyzer.walk`` infers the schema of one view. It looks at the
JSON types present there:

1. **Objects.** Record or Map; for a Record, closed or open, then its
   Variants (groupings, selection, Merge-or-Split).
2. **Arrays.** Tuple or List, and the item-count bounds.
3. **Scalars.** ``ValueInferrer.infer_scalar``.

The three parts are laid out in one node (``_lay_out``), the walk recurses
into each child view, and then each Record branch gets its ``required`` list,
its Field_Groups and its Co_Occurrence_Rules. An empty view gives the schema ``{}``.

Recursion (8.4)
    Before the objects of a Path are analyzed, ``find_recursion`` looks for a
    step below them whose objects are the same subschema again. When there is
    one, the body of a Shared_Definition is inferred here from the objects of
    every level, and the object part of the Path is a reference to it; so is
    the object part of the step inside the body. A reference is an empty
    schema object while the walk runs, which accepts every value, and becomes
    a ``$ref`` when ``infer`` puts the definitions under the root ``$defs``.
    Beside values of other types a reference is one branch of an ``anyOf``.
    A body in which no reference came to stand (its step turned out to be a
    Map, say) is dropped with the entries it recorded, and the Path is
    analyzed as any other.

What the walk keeps
    While ``structure.shared_defs`` or ``structure.recursion`` is enabled,
    every node inferred from a view is listed with that view and the report
    entries its analysis recorded (``Built.analyzed``, then
    ``SchemaModel.sites``): the Shared_Definition pass works from them.

Layout of a Path that holds several types
    The keywords of different types share one schema object, as in
    Naive_Merge, unless one of two things forces an ``anyOf``: the objects
    have two or more Variants, or the scalars are a Closed_Enum beside
    arrays or objects, which ``enum`` and ``const`` would reject. The
    branches are then the Variants, the Closed_Enum, and one branch for the
    remaining types, in that order.

``oneOf`` over branches (5.5, 10.7)
    The Variants of a Path that holds objects only, or the branches of its
    Tagged_Union, stand under ``oneOf``
    when the Kernel's disjointness check accepts every pair of them
    (``io.emit.branch_keyword``), and under ``anyOf`` otherwise. The check
    reads the ``required`` lists of the branches and the ``const`` and
    ``enum`` of their properties, so it is asked when the walk closes the
    Path: after the children are inferred and the dependencies mined. A
    node that holds branches for other types too keeps ``anyOf``.

Parallel work
    ``infer`` analyzes the child views of the root node, the top-level
    Paths, as independent work units. The units depend on the data only. A
    unit writes to a report and creates nodes of its own, and the results
    are merged in Path order, so the model and the report are the same for
    every worker count. An engine other than the ``DecisionEngine`` (one
    that records what it is asked, say) holds state of this process, and
    its units run here whatever the worker count.
"""

from __future__ import annotations

import tempfile
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field, replace
from pathlib import Path as FilePath
from typing import TYPE_CHECKING, Any, Final

import joblib
import numpy as np

from jsinfer.config import resources
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.observations import ObservationStore
from jsinfer.core.paths import Path
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.report import Mark, ReportBuilder
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, walk
from jsinfer.core.views import FlagSet, View, ViewPart
from jsinfer.core.workers import run_chunks, single_threaded
from jsinfer.decide.context import Answer, answered, every_answer, make_context
from jsinfer.deps.exclusions import emit_exclusions, exclusions
from jsinfer.decide.engine import Decision, DecisionEngine, RecordTemplate
from jsinfer.io.emit import branch_keyword
from jsinfer.deps.presence import presence
from jsinfer.deps.tagged_unions import TaggedUnion, discriminator, finish, tagged_nodes
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.arrays import ArrayOutcome, ArrayPattern, array_node, array_pattern, settle_pattern, tuple_or_list
from jsinfer.structure.field_groups import FieldGroup, dependencies, select_groups
from jsinfer.structure.nodes import Analyzed, Built, Definition, Reference, Slot, type_record
from jsinfer.structure.record_map import closed_or_open, map_node, partition, partition_closed_or_open, partition_node, record_or_map
from jsinfer.structure.shared_defs import RECURSION, SHARED_DEFS, Recursion, find_recursion, install
from jsinfer.structure.variants import find_variants, form_exceptions, variant_nodes
from jsinfer.values.inferrer import ValueInferrer, decide_type_exception

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

STAGE: Final = "Structure_Analyzer"
REMAINING_TYPES: Final = "remaining_types"
CLOSED_ENUM: Final = "closed_enum"
RECURSIVE: Final = "recursion"
VARIANT_BRANCHES: Final = "Variant branches"
TAGGED_BRANCHES: Final = "Tagged_Union branches"

_SHARED_FILE: Final = "shared.joblib"


@dataclass(frozen=True, eq=False)
class _Branch:
    """The node of one Variant of a Record, whose dependencies are mined once its children are inferred."""

    node: SchemaNode
    objects: View
    index: int


@dataclass(frozen=True, eq=False)
class _Tagged:
    """A Tagged_Union whose branches are completed once their children are inferred."""

    union: TaggedUnion
    base: tuple[str, ...]  # the Base_Fields of the Path: what every object there holds
    total: int  # the rows of the Path, among which the Support of a branch is counted


@dataclass(frozen=True)
class _Inside:
    """Where the walk is, with respect to the recursions whose bodies it is inferring."""

    targets: Mapping[Path, Recursion] = field(default_factory=dict)  # the Paths whose objects are a reference to a definition
    bodies: frozenset[Path] = frozenset()  # the Paths a body is being inferred at: no recursion is looked for there again


_OUTSIDE: Final = _Inside()


@dataclass
class _Objects:
    """The object part of a Path."""

    built: Built
    branches: list[_Branch] = field(default_factory=list)  # one per Variant of a Record; none for a Map
    split: Decision | None = None  # the decision that left two or more branches: Merge-or-Split, or the Discriminator's
    tagged: _Tagged | None = None  # the Tagged_Union of the Path, when a Discriminator was selected
    record: _Record | None = None  # what the Exclusion_Rules of a Record Path are mined from; None for a Map
    reference: Recursion | None = None  # the recursion whose definition the object part refers to; the node is then empty


@dataclass(frozen=True, eq=False)
class _Record:
    """The objects of a Record Path, and the schema object and branches they are described by."""

    objects: View
    node: SchemaNode  # the Path's object schema: the Record node, or the node that holds its branches
    nodes: list[SchemaNode]  # every branch at the Path; the Record node itself when there is one schema
    holds: str | None = None  # which branches the schema object holds, in words
    mixed: bool = False  # whether the Path holds values that are no objects


@dataclass
class _Scalars:
    """The scalar part of a Path."""

    built: Built
    enum: ProvenanceRecord | None = None  # the record of the Closed_Enum, when the scalars are one


@dataclass
class _Step:
    """The node of one view with its child positions still open."""

    built: Built
    branches: list[_Branch] = field(default_factory=list)
    tagged: _Tagged | None = None
    record: _Record | None = None
    view: View | None = None  # the view the node stands for: the one given, without the rows flagged at its Path (17.2, 17.3)
    arrays: tuple[View, ArrayOutcome] | None = None  # the arrays of the Path and how they were classified
    below: dict[Slot, Built] = field(default_factory=dict)  # what the walk inferred for each slot
    inside: _Inside = _OUTSIDE


class StructureAnalyzer:
    """Infers the schema of a view. It holds no state."""

    def analyze(self, view: View, ctx: InferenceContext) -> SchemaNode:
        """The schema of the Observations in ``view``."""
        return self.infer(view, ctx).root

    def infer(self, view: View, ctx: InferenceContext) -> SchemaModel:
        """The Schema_Model of the Observations in ``view``, with the Provenance_Record of each Constraint.

        The child views of the root node are analyzed as work units, in at most ``workers`` processes.
        """
        first = ctx.report.mark()
        with single_threaded():
            step = self._open(view, ctx, _OUTSIDE)
        for slot, below in zip(step.built.slots, self._below([slot.view for slot in step.built.slots], ctx), strict=True):
            self._fill(step, slot, below)
        with single_threaded():
            self._close(step, ctx)
        built = self._analyzed(step, step.view or view, first, ctx)
        model = SchemaModel(built.node, provenance=dict(built.records), sites=dict(built.analyzed))
        install(model, built.definitions)
        return model

    def walk(self, view: View, ctx: InferenceContext, inside: _Inside = _OUTSIDE) -> Built:
        """The node of ``view`` with every descendant, the records of their Constraints, what each node was analyzed
        from, and the recursive definitions found on the way, which the caller puts under ``$defs``."""
        first = ctx.report.mark()
        step = self._open(view, ctx, inside)
        for slot in step.built.slots:
            self._fill(step, slot, self.walk(slot.view, ctx, inside))
        self._close(step, ctx)
        return self._analyzed(step, step.view or view, first, ctx)

    @staticmethod
    def _fill(step: _Step, slot: Slot, below: Built) -> None:
        slot.fill(below.node)
        step.below[slot] = below
        step.built.records.update(below.records)
        step.built.analyzed.update(below.analyzed)
        step.built.definitions.extend(below.definitions)

    @staticmethod
    def _analyzed(step: _Step, view: View, first: Mark, ctx: InferenceContext) -> Built:
        """The finished node of a view, listed with the view and the entries recorded since ``first``.

        The list is what the Shared_Definition pass works from, and it is kept only while one of its two Techniques
        is enabled: it holds the rows of every view, which a run without them has no use for.
        """
        built = step.built
        if ctx.enabled(SHARED_DEFS) or ctx.enabled(RECURSION):
            built.analyzed[built.node.nid] = Analyzed(view, (first, ctx.report.mark()))
            for branch in step.branches:
                held = branch.objects
                if step.arrays is not None and len(step.branches) == 1 and branch.node is not built.node:
                    # The one Record branch shares its schema object with the arrays of the Path (the scalars are a
                    # Closed_Enum beside them): the node describes both, so it is listed with the rows of both. Listed
                    # with the objects alone, a Shared_Definition inferred again from its sites lost the array part.
                    held = view.subset(np.isin(view.array("jtype"), (int(JType.ARRAY), int(JType.OBJECT))))
                built.analyzed.setdefault(branch.node.nid, Analyzed(held))
        variants = [branch.objects for branch in step.branches] if len(step.branches) > 1 else []
        return Built(built.node, built.records, analyzed=built.analyzed, definitions=built.definitions, variants=variants, entries=(first, ctx.report.mark()))

    # --- the top-level Paths ------------------------------------------------------------------------

    def _below(self, views: Sequence[View], ctx: InferenceContext) -> list[Built]:
        """One result per view, in order."""
        workers = int(ctx.resources.read(resources.WORKERS))
        if workers == 1 or len(views) < 2 or type(ctx.engine) is not DecisionEngine:  # noqa: PLR2004
            return run_chunks(lambda view: self.walk(view, ctx), views, 1, STAGE)
        answers = every_answer(ctx.in_effect, ctx.registry)  # type: ignore[arg-type]
        shared = _Shared(views[0].store, views[0].flags, ctx.config, ctx.bundle, answers, ctx.exceptions_off)
        # The store is written once and mapped by every worker, not sent along with each unit.
        with tempfile.TemporaryDirectory(prefix="jsinfer-", ignore_cleanup_errors=True) as directory:
            file = str(FilePath(directory) / _SHARED_FILE)
            joblib.dump(shared, file)
            done = run_chunks(_analyze_unit, [(file, view.path, view.parts) for view in views], workers, STAGE)
        out = []
        for _, _, raised in done:
            # What the units flagged (17.2, 17.3), unit after unit: the flags of the run are the same with any number of workers.
            for column, rows in raised:
                views[0].flags.flag_items(column, rows)
        for built, report, _ in done:
            start = ctx.report.absorb(report)
            out.append(_renumbered(built, start, views[0]))
        return out

    # --- one Path -----------------------------------------------------------------------------------

    def _open(self, view: View, ctx: InferenceContext, inside: _Inside = _OUTSIDE) -> _Step:
        """Resolve the Decision_Points of one Path and lay out its node; the children are left to the slots."""
        if len(view) == 0:
            return _Step(Built(SchemaNode()))
        view = decide_type_exception(view, ctx)
        kinds = view.array("jtype")
        n_objects, n_arrays = int((kinds == int(JType.OBJECT)).sum()), int((kinds == int(JType.ARRAY)).sum())
        objects = self._objects(view.of_type(JType.OBJECT), len(view), ctx, inside) if n_objects else None
        held = view.of_type(JType.ARRAY) if n_arrays else None
        outcome = tuple_or_list(held, ctx) if held is not None else None
        arrays = array_node(held, outcome, ctx) if held is not None and outcome is not None else None
        classified = (held, outcome) if held is not None and outcome is not None else None
        scalars = self._scalars(view, ctx) if n_objects + n_arrays < len(view) else None
        # The object and scalar parts may have flagged rows of their own (a structural form, a string, a number).
        view = view.refreshed()
        n_objects = int((view.array("jtype") == int(JType.OBJECT)).sum())
        if objects is None:
            return _Step(_lay_out(view, objects, arrays, scalars), view=view, arrays=classified, inside=inside)
        record = replace(objects.record, mixed=n_objects < len(view)) if objects.record is not None else None
        return _Step(_lay_out(view, objects, arrays, scalars), objects.branches, objects.tagged, record, view, classified, inside=inside)

    def _close(self, step: _Step, ctx: InferenceContext) -> None:
        """What is mined after the children are inferred: on each Record branch its dependencies (6, and 9.1 to
        9.9), and last, over all objects of the Path, the Exclusion_Rules (11)."""
        if step.arrays is not None:
            self._array_pattern(step, ctx)
        groups: list[tuple[str, ...]] = []
        for branch in step.branches:
            groups += dependencies(step.built, branch.node, branch.objects, ctx, branch.index)[1].field_sets
        if step.tagged is not None:
            finish(step.built, step.tagged.union, step.tagged.base, step.tagged.total)
        if step.record is not None:
            held = step.record
            emit_exclusions(step.built, held.node, exclusions(held.objects, groups, held.nodes, ctx), held.holds, held.mixed)
            if held.holds is not None and not held.mixed:
                _settle_branches(step.built, held)

    def _scalars(self, view: View, ctx: InferenceContext) -> _Scalars:
        found = ValueInferrer().infer_scalar(view, ctx)
        built = Built(found.node, {ConstraintId(found.node.nid, keyword): record for keyword, record in found.records.items()})
        enum = next((found.records[keyword] for keyword in ("const", "enum") if keyword in found.records), None)
        return _Scalars(built, enum if found.closed_enum else None)

    def _recursive(self, objects: View, ctx: InferenceContext, inside: _Inside) -> _Objects | None:
        """The object part of a Path at which a recursion starts (8.4): a reference to the definition, whose body is
        inferred here from the objects of every level. ``None`` when no recursion starts at the Path."""
        start = ctx.report.mark()
        recursion = find_recursion(objects, ctx)
        if recursion is None:
            return None
        judged = ctx.report.mark()
        outcome = record_or_map(recursion.union, ctx)
        if not outcome.is_record and partition(recursion.union, outcome, ctx) is None:
            # The levels together are a Map, so the body would hold no position for a step and nothing would refer
            # to it. Seen here and not after the body is inferred: the body's walk meets the same question a level
            # down, and so does the Path's own walk after it, which doubled the work with every level of nesting.
            ctx.report.forget_between(start, ctx.report.mark())
            return None
        ctx.report.forget_between(judged, ctx.report.mark())  # the body's walk decides it again, and records it
        within = _Inside({**inside.targets, **recursion.targets()}, inside.bodies | {objects.path})
        body = self.walk(recursion.union, ctx, within)
        if not recursion.references:
            # The step is no position of the body (a Map took its place, say), so nothing would refer to the definition.
            ctx.report.forget_between(start, ctx.report.mark())
            return None
        node = SchemaNode()
        recursion.references.insert(0, Reference(node, objects.path, len(objects)))
        definition = Definition(body.node, recursion.references, recursion.sites, RECURSION, recursion.template)
        return _Objects(Built(node, body.records, analyzed=body.analyzed, definitions=[*body.definitions, definition]), reference=recursion)

    def _objects(self, objects: View, total: int, ctx: InferenceContext, inside: _Inside = _OUTSIDE) -> _Objects:
        """The object part of a Path that holds ``total`` values."""
        if objects.path in inside.targets:
            # The objects one step into a recursive definition are described by the definition itself.
            recursion = inside.targets[objects.path]
            reference = Reference(SchemaNode(), objects.path, len(objects))
            recursion.references.append(reference)
            return _Objects(Built(reference.node), reference=recursion)
        if objects.path not in inside.bodies:
            recursive = self._recursive(objects, ctx, inside)
            if recursive is not None:
                return recursive
        first = ctx.report.mark()
        outcome = record_or_map(objects, ctx)
        if outcome.is_record:
            decided = ctx.report.mark()
            kept = form_exceptions(objects, ctx)
            if kept is not objects:
                # Objects of a form were flagged (17.3): the Path is decided again on the others, and what was
                # decided with them is forgotten. The entries of the form step stay.
                ctx.report.forget_between(first, decided)
                total -= len(objects) - len(kept)
                objects = kept
                outcome = record_or_map(objects, ctx)
        hybrid = partition(objects, outcome, ctx)
        if hybrid is not None:
            # Part of the keys are fields and the others data (4.5): one object schema, on which nothing more is mined.
            if hybrid.pattern is not None:
                partition_closed_or_open(objects, hybrid, ctx)
            return _Objects(partition_node(objects, hybrid))
        if not outcome.is_record:
            return _Objects(map_node(objects, outcome, ctx))
        closed_or_open(objects, outcome, ctx)
        variants = find_variants(objects, ctx)
        union = discriminator(objects, variants.views, ctx)
        if union is not None:
            # The value groups of the Discriminator replace the Variants. The fallback branch, the last when there
            # is one, is not mined: it requires the Base_Fields of the Path only.
            built = tagged_nodes(objects, outcome, union, total)
            branches = [_Branch(node, held, index) for index, (node, held) in enumerate(zip(union.nodes, union.views, strict=False)) if index < len(union.dedicated)]
            record = _Record(objects, built.node, list(union.nodes), TAGGED_BRANCHES)
            return _Objects(built, branches, union.decision, _Tagged(union, presence(objects).required, total), record)
        built = variant_nodes(objects, outcome, variants, total)
        split = len(variants.views) > 1
        nodes = built.node.kw["anyOf"] if split else [built.node]
        branches = [_Branch(node, held, index) for index, (node, held) in enumerate(zip(nodes, variants.views, strict=True))]
        record = _Record(objects, built.node, list(nodes), VARIANT_BRANCHES if split else None)
        return _Objects(built, branches, variants.decision if split else None, record=record)

    def field_groups(self, variant: View, base: frozenset[str], ctx: InferenceContext, index: int = 0) -> list[FieldGroup]:
        """The Field_Groups selected for a Variant whose Base_Fields are ``base`` (6): none, or those a Technique retains."""
        held = presence(variant, index)
        assert base == frozenset(held.required)
        return list(select_groups(variant, held, ctx).groups)

    def array_pattern(self, view: View, ctx: InferenceContext) -> ArrayPattern | None:
        """The Array_Pattern of the arrays of ``view`` over the JSON types of their elements (7.5); ``None`` when no
        non-flagged element is there. The walk also tells the object elements of a List apart by their Variant."""
        return array_pattern(view, ctx)

    def _array_pattern(self, step: _Step, ctx: InferenceContext) -> None:
        """The grammar of the element kinds, once the element views are analyzed (7.5 to 7.8)."""
        assert step.arrays is not None
        arrays, outcome = step.arrays
        outside = not step.inside.targets and not step.inside.bodies
        settle_pattern(step.built, arrays, outcome, step.below, ctx, (lambda view: self.walk(view, ctx)) if outside else None)


# ---------------------------------------------------------------------------
# The layout of one node
# ---------------------------------------------------------------------------


def _lay_out(view: View, objects: _Objects | None, arrays: Built | None, scalars: _Scalars | None) -> Built:
    """One node from the parts of a Path (see the module docstring)."""
    split = objects.split if objects is not None else None
    reference = objects.reference if objects is not None else None  # a `$ref` shares its schema object with no keyword
    enum = scalars.enum if scalars is not None and (objects is not None or arrays is not None) else None
    kinds = view.array("jtype")

    sharing: list[Built] = []
    shared = np.zeros(len(kinds), dtype=bool)  # the rows whose types share one schema object
    if objects is not None and split is None and reference is None:
        sharing.append(objects.built)
        shared |= kinds == int(JType.OBJECT)
    if arrays is not None:
        sharing.append(arrays)
        shared |= kinds == int(JType.ARRAY)
    if scalars is not None and enum is None:
        sharing.append(scalars.built)
        shared |= kinds < int(JType.ARRAY)
    rest = _share(sharing, kinds[shared]) if sharing else None
    if split is None and enum is None and reference is None:
        assert rest is not None  # the view holds a value
        return rest
    if reference is not None and rest is None and enum is None:
        assert objects is not None
        return objects.built  # objects only: the reference is the node of the Path

    built = objects.built if objects is not None and split is not None else Built(SchemaNode(kw={"anyOf": []}))

    def add(branch: Built, rows: np.ndarray, name: str, decided: Decision | RecordTemplate | ProvenanceRecord) -> None:
        details = {"branch": name, "types": type_names(_types(rows))}
        support = Support(len(rows), len(kinds))
        if isinstance(decided, ProvenanceRecord):
            record = replace(decided, support=support, details=details)
        else:
            record = (decided.template if isinstance(decided, Decision) else decided).record(support, details=details)
        built.record(built.node, "anyOf", record, item=len(built.node.kw["anyOf"]))
        built.node.kw["anyOf"].append(branch.node)
        built.absorb(branch)

    if reference is not None and objects is not None:
        add(objects.built, kinds[kinds == int(JType.OBJECT)], RECURSIVE, reference.template)
    if enum is not None and scalars is not None:
        add(scalars.built, kinds[kinds < int(JType.ARRAY)], CLOSED_ENUM, enum)
    if rest is not None:
        decided = split if split is not None else reference.template if reference is not None else enum
        assert decided is not None
        add(rest, kinds[shared], REMAINING_TYPES, decided)
    return built


def _settle_branches(built: Built, record: _Record) -> None:
    """5.5, 10.7: move the Variant or Tagged_Union branches of an object-only Path under ``oneOf`` when the Kernel
    finds every pair disjoint.

    The records of the branches move with them. A node whose list holds another branch is left alone. The
    dedicated branches of a Tagged_Union, and a fallback branch that names its values with ``enum``, require the
    Discriminator with values no other branch has; the open fallback branch constrains it with ``not``, which the
    check does not read, so that list stays under ``anyOf``.
    """
    node, branches = record.node, record.nodes
    held = node.kw.get("anyOf")
    if not isinstance(held, list) or len(held) != len(branches) or any(a is not b for a, b in zip(held, branches, strict=True)):
        return
    if branch_keyword(branches) != "oneOf":
        return
    node.kw["oneOf"] = node.kw.pop("anyOf")
    for index in range(len(branches)):
        built.records[ConstraintId(node.nid, "oneOf", index)] = built.records.pop(ConstraintId(node.nid, "anyOf", index))


def _types(kinds: np.ndarray) -> list[JType]:
    return [JType(kind) for kind in np.unique(kinds).tolist()]


def _share(parts: list[Built], kinds: np.ndarray) -> Built:
    """One schema object for the parts; ``kinds`` are the types of the rows they cover."""
    first, *others = parts
    if not others:
        return first
    details: dict[str, Any] = {}
    for part in parts:
        details.update(part.records[ConstraintId(part.node.nid, "type")].details)
    for part in others:
        first.take(part)
    first.node.kw["type"] = type_names(_types(kinds))
    first.record(first.node, "type", type_record(len(kinds), details))
    return first


# ---------------------------------------------------------------------------
# Work units in other processes
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _Shared:
    """What every unit of a run needs. A context is built from it in the worker: the Validator and the registry do not travel."""

    store: ObservationStore
    flags: FlagSet
    config: RunConfiguration
    bundle: ModelBundle
    answers: dict[tuple[str, str], Answer]  # which Techniques are in effect, as the run found out at its start
    exceptions_off: bool = False  # the run abandoned outlier exclusion (17.9)


_held: dict[str, _Shared] = {}  # what this process works on, by the file it was read from


def _analyze_unit(unit: tuple[str, Path, tuple[ViewPart, ...]]) -> tuple[Built, ReportBuilder, list[tuple[Any, list[int]]]]:
    """Analyze one view in a worker process. The entries it records go into a report of its own.

    The views the nodes were analyzed from travel back as their Paths and rows, without the store, and with them
    what the unit flagged: the columns and their rows. The flags of other units are of other rows, and a worker
    that keeps them from one unit to the next decides nothing differently for it.
    """
    file, path, parts = unit
    if file not in _held:
        _held.clear()
        _held[file] = joblib.load(file, mmap_mode="r")
    shared, report = _held[file], ReportBuilder()
    ctx = make_context(shared.config, shared.bundle, report, in_effect=answered(shared.answers))
    ctx.flags, ctx.exceptions_off = shared.flags, shared.exceptions_off
    before = shared.flags.epoch
    built = StructureAnalyzer().walk(View(path, parts, shared.store, shared.flags, before), ctx)
    built.analyzed = {nid: replace(held, view=(held.view.path, held.view.parts)) for nid, held in built.analyzed.items()}  # type: ignore[arg-type]
    built.variants = [(held.path, held.parts) for held in built.variants]  # type: ignore[misc]
    return built, report, [(column, rows.tolist()) for column, rows in shared.flags.since(before)]


def _renumbered(built: Built, start: Mark, like: View) -> Built:
    """The result of another process as this one holds it.

    The nodes get ids of this process: an id is unique only in the process that gave it. The views are views of
    this process's store again (``like`` is one of them), and the marks of the unit's report are marks of the
    run's, which took the unit's entries from ``start`` on.
    """
    ids: dict[int, int] = {}
    for tree in (built.node, *(definition.body for definition in built.definitions)):
        for _, node in walk(tree):
            ids[node.nid] = node.nid = SchemaNode().nid
    analyzed = {}
    for nid, held in built.analyzed.items():
        path, parts = held.view  # type: ignore[misc]
        entries = None if held.entries is None else tuple(tuple(a + b for a, b in zip(start, mark, strict=True)) for mark in held.entries)
        analyzed[ids[nid]] = Analyzed(View(path, parts, like.store, like.flags, like.flags.epoch), entries)  # type: ignore[arg-type]
    records = {replace(constraint, nid=ids[constraint.nid]): record for constraint, record in built.records.items()}
    variants = [View(path, parts, like.store, like.flags, like.flags.epoch) for path, parts in built.variants]  # type: ignore[misc]
    entries = None if built.entries is None else tuple(tuple(a + b for a, b in zip(start, mark, strict=True)) for mark in built.entries)
    return Built(built.node, records, analyzed=analyzed, definitions=built.definitions, variants=variants, entries=entries)  # type: ignore[arg-type]
