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

Layout of a Path that holds several types
    The keywords of different types share one schema object, as in
    Naive_Merge, unless one of two things forces an ``anyOf``: the objects
    have two or more Variants, or the scalars are a Closed_Enum beside
    arrays or objects, which ``enum`` and ``const`` would reject. The
    branches are then the Variants, the Closed_Enum, and one branch for the
    remaining types, in that order. ``oneOf`` is never emitted here.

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
from collections.abc import Sequence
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
from jsinfer.core.report import ReportBuilder
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, walk
from jsinfer.core.views import FlagSet, View, ViewPart
from jsinfer.core.workers import run_chunks, single_threaded
from jsinfer.decide.context import Answer, answered, call_point, every_answer, make_context
from jsinfer.deps.exclusions import emit_exclusions, exclusions
from jsinfer.decide.engine import Decision, DecisionEngine
from jsinfer.deps.presence import presence
from jsinfer.deps.tagged_unions import TaggedUnion, discriminator, finish, tagged_nodes
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.arrays import array_node, tuple_or_list
from jsinfer.structure.field_groups import FieldGroup, dependencies, select_groups
from jsinfer.structure.nodes import Built, type_record
from jsinfer.structure.record_map import RecordMapOutcome, closed_or_open, map_node, record_or_map
from jsinfer.structure.variants import find_variants, variant_nodes
from jsinfer.values.inferrer import ValueInferrer

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

STAGE: Final = "Structure_Analyzer"
REMAINING_TYPES: Final = "remaining_types"
CLOSED_ENUM: Final = "closed_enum"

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


@dataclass
class _Objects:
    """The object part of a Path."""

    built: Built
    branches: list[_Branch] = field(default_factory=list)  # one per Variant of a Record; none for a Map
    split: Decision | None = None  # the decision that left two or more branches: Merge-or-Split, or the Discriminator's
    tagged: _Tagged | None = None  # the Tagged_Union of the Path, when a Discriminator was selected
    record: _Record | None = None  # what the Exclusion_Rules of a Record Path are mined from; None for a Map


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


class StructureAnalyzer:
    """Infers the schema of a view. It holds no state."""

    def analyze(self, view: View, ctx: InferenceContext) -> SchemaNode:
        """The schema of the Observations in ``view``."""
        return self.infer(view, ctx).root

    def infer(self, view: View, ctx: InferenceContext) -> SchemaModel:
        """The Schema_Model of the Observations in ``view``, with the Provenance_Record of each Constraint.

        The child views of the root node are analyzed as work units, in at most ``workers`` processes.
        """
        with single_threaded():
            step = self._open(view, ctx)
        for slot, below in zip(step.built.slots, self._below([slot.view for slot in step.built.slots], ctx), strict=True):
            slot.fill(below.node)
            step.built.records.update(below.records)
        with single_threaded():
            self._close(step, ctx)
        return SchemaModel(step.built.node, provenance=dict(step.built.records))

    def walk(self, view: View, ctx: InferenceContext) -> Built:
        """The node of ``view`` with every descendant, and the records of their Constraints."""
        step = self._open(view, ctx)
        for slot in step.built.slots:
            below = self.walk(slot.view, ctx)
            slot.fill(below.node)
            step.built.records.update(below.records)
        self._close(step, ctx)
        return Built(step.built.node, step.built.records)

    # --- the top-level Paths ------------------------------------------------------------------------

    def _below(self, views: Sequence[View], ctx: InferenceContext) -> list[Built]:
        """One result per view, in order."""
        workers = int(ctx.resources.read(resources.WORKERS))
        if workers == 1 or len(views) < 2 or type(ctx.engine) is not DecisionEngine:  # noqa: PLR2004
            return run_chunks(lambda view: self.walk(view, ctx), views, 1, STAGE)
        answers = every_answer(ctx.in_effect, ctx.registry)  # type: ignore[arg-type]
        shared = _Shared(views[0].store, views[0].flags, ctx.config, ctx.bundle, answers)
        # The store is written once and mapped by every worker, not sent along with each unit.
        with tempfile.TemporaryDirectory(prefix="jsinfer-", ignore_cleanup_errors=True) as directory:
            file = str(FilePath(directory) / _SHARED_FILE)
            joblib.dump(shared, file)
            done = run_chunks(_analyze_unit, [(file, view.path, view.parts) for view in views], workers, STAGE)
        out = []
        for built, report in done:
            ctx.report.absorb(report)
            out.append(_renumbered(built))
        return out

    # --- one Path -----------------------------------------------------------------------------------

    def _open(self, view: View, ctx: InferenceContext) -> _Step:
        """Resolve the Decision_Points of one Path and lay out its node; the children are left to the slots."""
        if len(view) == 0:
            return _Step(Built(SchemaNode()))
        kinds = view.array("jtype")
        n_objects, n_arrays = int((kinds == int(JType.OBJECT)).sum()), int((kinds == int(JType.ARRAY)).sum())
        objects = self._objects(view.of_type(JType.OBJECT), len(view), ctx) if n_objects else None
        arrays = self._arrays(view.of_type(JType.ARRAY), ctx) if n_arrays else None
        scalars = self._scalars(view, ctx) if n_objects + n_arrays < len(view) else None
        if objects is None:
            return _Step(_lay_out(view, objects, arrays, scalars))
        record = replace(objects.record, mixed=n_objects < len(view)) if objects.record is not None else None
        return _Step(_lay_out(view, objects, arrays, scalars), objects.branches, objects.tagged, record)

    def _close(self, step: _Step, ctx: InferenceContext) -> None:
        """What is mined after the children are inferred: on each Record branch its dependencies (6, and 9.1 to
        9.9), and last, over all objects of the Path, the Exclusion_Rules (11)."""
        groups: list[tuple[str, ...]] = []
        for branch in step.branches:
            groups += dependencies(step.built, branch.node, branch.objects, ctx, branch.index)[1].field_sets
        if step.tagged is not None:
            finish(step.built, step.tagged.union, step.tagged.base, step.tagged.total)
        if step.record is not None:
            held = step.record
            emit_exclusions(step.built, held.node, exclusions(held.objects, groups, held.nodes, ctx), held.holds, held.mixed)

    def _scalars(self, view: View, ctx: InferenceContext) -> _Scalars:
        found = ValueInferrer().infer_scalar(view, ctx)
        built = Built(found.node, {ConstraintId(found.node.nid, keyword): record for keyword, record in found.records.items()})
        enum = next((found.records[keyword] for keyword in ("const", "enum") if keyword in found.records), None)
        return _Scalars(built, enum if found.closed_enum else None)

    def _arrays(self, arrays: View, ctx: InferenceContext) -> Built:
        outcome = tuple_or_list(arrays, ctx)
        self._array_pattern(arrays, ctx)
        return array_node(arrays, outcome, ctx)

    def _objects(self, objects: View, total: int, ctx: InferenceContext) -> _Objects:
        """The object part of a Path that holds ``total`` values."""
        outcome = record_or_map(objects, ctx)
        self._hybrid_partition(objects, outcome, ctx)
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
            record = _Record(objects, built.node, list(union.nodes), "Tagged_Union branches")
            return _Objects(built, branches, union.decision, _Tagged(union, presence(objects).required, total), record)
        built = variant_nodes(objects, outcome, variants, total)
        split = len(variants.views) > 1
        nodes = built.node.kw["anyOf"] if split else [built.node]
        branches = [_Branch(node, held, index) for index, (node, held) in enumerate(zip(nodes, variants.views, strict=True))]
        record = _Record(objects, built.node, list(nodes), "Variant branches" if split else None)
        return _Objects(built, branches, variants.decision if split else None, record=record)

    def field_groups(self, variant: View, base: frozenset[str], ctx: InferenceContext, index: int = 0) -> list[FieldGroup]:
        """The Field_Groups selected for a Variant whose Base_Fields are ``base`` (6): none, or those a Technique retains."""
        held = presence(variant, index)
        assert base == frozenset(held.required)
        return list(select_groups(variant, held, ctx).groups)

    # --- the steps other tasks build -----------------------------------------------------------------
    # Each is the place its Technique works at, and does nothing while the Technique is not in effect.

    def _hybrid_partition(self, objects: View, outcome: RecordMapOutcome, ctx: InferenceContext) -> None:
        """Part of the keys are fields and the others data (4.5): a partition that replaces the Record-or-Map outcome."""
        call_point(ctx, "record_map_partition")

    def _array_pattern(self, arrays: View, ctx: InferenceContext) -> None:
        """The grammar of the element kinds (7.5 to 7.8)."""
        call_point(ctx, "array_pattern")


# ---------------------------------------------------------------------------
# The layout of one node
# ---------------------------------------------------------------------------


def _lay_out(view: View, objects: _Objects | None, arrays: Built | None, scalars: _Scalars | None) -> Built:
    """One node from the parts of a Path (see the module docstring)."""
    split = objects.split if objects is not None else None
    enum = scalars.enum if scalars is not None and (objects is not None or arrays is not None) else None
    kinds = view.array("jtype")

    sharing: list[Built] = []
    shared = np.zeros(len(kinds), dtype=bool)  # the rows whose types share one schema object
    if objects is not None and split is None:
        sharing.append(objects.built)
        shared |= kinds == int(JType.OBJECT)
    if arrays is not None:
        sharing.append(arrays)
        shared |= kinds == int(JType.ARRAY)
    if scalars is not None and enum is None:
        sharing.append(scalars.built)
        shared |= kinds < int(JType.ARRAY)
    rest = _share(sharing, kinds[shared]) if sharing else None
    if split is None and enum is None:
        assert rest is not None  # the view holds a value
        return rest

    built = objects.built if objects is not None and split is not None else Built(SchemaNode(kw={"anyOf": []}))

    def add(branch: Built, rows: np.ndarray, name: str, decided: Decision | ProvenanceRecord) -> None:
        details = {"branch": name, "types": type_names(_types(rows))}
        support = Support(len(rows), len(kinds))
        record = decided.template.record(support, details=details) if isinstance(decided, Decision) else replace(decided, support=support, details=details)
        built.record(built.node, "anyOf", record, item=len(built.node.kw["anyOf"]))
        built.node.kw["anyOf"].append(branch.node)
        built.absorb(branch)

    if enum is not None and scalars is not None:
        add(scalars.built, kinds[kinds < int(JType.ARRAY)], CLOSED_ENUM, enum)
    if rest is not None:
        decided = split if split is not None else enum
        assert decided is not None
        add(rest, kinds[shared], REMAINING_TYPES, decided)
    return built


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


_held: dict[str, _Shared] = {}  # what this process works on, by the file it was read from


def _analyze_unit(unit: tuple[str, Path, tuple[ViewPart, ...]]) -> tuple[Built, ReportBuilder]:
    """Analyze one view in a worker process. The entries it records go into a report of its own."""
    file, path, parts = unit
    if file not in _held:
        _held.clear()
        _held[file] = joblib.load(file, mmap_mode="r")
    shared, report = _held[file], ReportBuilder()
    ctx = make_context(shared.config, shared.bundle, report, in_effect=answered(shared.answers))
    ctx.flags = shared.flags
    return StructureAnalyzer().walk(View(path, parts, shared.store, shared.flags, shared.flags.epoch), ctx), report


def _renumbered(built: Built) -> Built:
    """The result of another process under node ids of this one: an id is unique only in the process that gave it."""
    ids: dict[int, int] = {}
    for _, node in walk(built.node):
        ids[node.nid] = node.nid = SchemaNode().nid
    return Built(built.node, {replace(constraint, nid=ids[constraint.nid]): record for constraint, record in built.records.items()})
