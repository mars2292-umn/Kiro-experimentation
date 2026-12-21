"""Records and Maps (Requirement 4): the two Judgment_Calls of an object Path, and the nodes they give.

``record_or_map`` judges whether the keys of the objects at a Path are
field names (a Record) or data (a Map). ``closed_or_open`` judges, for a
Record, whether keys that were not observed are refused. Both go through
the DecisionEngine with two candidates the analyzer offers itself, scored on
the objects of the Path with their children as Naive_Merge subschemas.

``record_node`` and ``map_node`` build the node: the keywords this module
decides, their Provenance_Records, and one ``Slot`` per child for the walk.
``required`` is the Dependency_Miner's Baseline_Rule and is not emitted
here; the candidates that are scored list it, as Naive_Merge does.

**The hybrid partition** (4.5, 4.6; ``partition``). Part of the keys of a
Path may be fields and the others data. The keys are sorted by descending
object frequency, ties by name, and the partitions in which the j most
frequent keys are the Record fields and the rest are Map entries are scored
for j = 1 ... min(K - 1, ``hybrid.max_fields``), each as its Naive_Merge
encoding: the fields under ``properties`` with ``required``, the entries'
values under ``additionalProperties``. One more partition comes from the
Pattern the Value_Inferrer induces over the entry keys of the best of them:
the keys the Pattern matches are the entries, the others the fields, and
the entries stand under ``patternProperties``. ``record_map_partition`` is
then resolved between no partition, scored as the better of the all-Record
and the all-Map encoding, and the partitions strictly below it, so a
partition is selected exactly when its description length is below both
pure encodings. A selected partition replaces the Record-or-Map outcome,
whose entry stays in the report.

The emitted form follows one more key induction over the selected
partition's entries, this one recorded: ``patternProperties`` when it gives
a Pattern that the Validator matches against every entry key and no field
name, ``additionalProperties`` otherwise. ``partition_node`` builds the
node; a partitioned Path has this one object schema, with ``required``
over its fields written here, because no Variant is mined on it.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config.resources import HYBRID_MAX_FIELDS
from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import ProvenanceRecord, Support, fallback_technique, laplace
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.decide.support import record_support
from jsinfer.learn.features import featurize
from jsinfer.mdl.scorer import Score
from jsinfer.structure.nodes import Built, Slot, type_record, typed
from jsinfer.values.inferrer import ValueInferrer, select_induced_pattern, unrecorded

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "record_or_map"
CLOSURE_KIND: Final = "closed_or_open_record"
RECORD: Final = "record"
MAP: Final = "map"
OPEN: Final = "open"
CLOSED: Final = "closed"
NO_KEYS: Final = "no keys were available to evaluate"
PARTITION_KIND: Final = "record_map_partition"
TECHNIQUE: Final = "structure.hybrid_record_map"
NO_PARTITION: Final = "no_partition"
HYBRID: Final = "hybrid"
BY_PATTERN: Final = "pattern"
"""The label of the partition by the induced Pattern; a top-j partition is ``top-<j>``."""


@dataclass
class RecordMapOutcome:
    """How an object Path was classified."""

    kind: str  # RECORD or MAP
    keys: tuple[str, ...]  # the keys held by at least one non-flagged object, in code-point order
    decision: Decision | None  # None when no object held a key: the Judgment_Call was not resolved
    closure: Decision | None = None  # the Closed-or-Open-Record decision, once `closed_or_open` has run
    closed: bool = False
    details: Mapping[str, Any] = field(default_factory=dict)  # what the `type` record of the Path notes

    @property
    def is_record(self) -> bool:
        return self.kind == RECORD


def observed_keys(objects: View) -> list[str]:
    """The keys the objects of the view hold, in code-point order."""
    return sorted(objects.store.keys[key] for key in view_stats(objects).key_ids.tolist())


def record_candidate(objects: View, keys: list[str] | None = None, closed: bool = False) -> SchemaNode:
    """The Record schema that is scored: every key under ``properties``, the keys every object holds under ``required``."""
    stats, store = view_stats(objects), objects.store
    keys = observed_keys(objects) if keys is None else keys
    always = [key for key in keys if stats.key_counts.get(store.key_id(key), 0) == stats.n_objects]
    kw: dict[str, Any] = {**typed(JType.OBJECT), "properties": {key: SchemaNode() for key in keys}, "required": always}
    if closed:
        kw["additionalProperties"] = SchemaNode(boolean=False)
    return SchemaNode(kw=kw)


def map_candidate() -> SchemaNode:
    """The Map schema that is scored: one value schema for the values of all keys."""
    return SchemaNode(kw={**typed(JType.OBJECT), "additionalProperties": SchemaNode()})


def _key_statistics(objects: View) -> dict[str, Any]:
    stats = view_stats(objects)
    counts = np.array(sorted(stats.key_counts.values()), dtype=np.int64)
    return {
        "objects": stats.n_objects, "keys": len(counts), "single_object_keys": int((counts == 1).sum()),
        "members": int(counts.sum()),
    }  # fmt: skip


def record_or_map(view: View, ctx: InferenceContext) -> RecordMapOutcome:
    """Classify the objects of ``view`` as a Record or a Map (4.1, 4.10, 4.11)."""
    objects = view.of_type(JType.OBJECT)
    keys = observed_keys(objects)
    if not keys:
        return RecordMapOutcome(RECORD, (), None, details={KIND: NO_KEYS})
    statistics = _key_statistics(objects)
    candidates = [
        Candidate(None, (0,), record_candidate(objects, keys), RECORD),
        Candidate(None, (1,), map_candidate(), MAP),
    ]
    engine = ctx.engine
    assert engine is not None
    decision = engine.resolve(DecisionPoint(KIND, view.path, statistics), candidates, objects, lambda: featurize(KIND, objects, candidates, ctx))
    return RecordMapOutcome(decision.outcome, tuple(keys), decision)


def _closure(view: View, fields: Sequence[str], make: Callable[[bool], SchemaNode], ctx: InferenceContext) -> Decision:
    """Resolve Closed-or-Open-Record over the objects of ``view`` for a Record with the properties ``fields``.

    ``make`` gives the open and the closed candidate. The closed candidate pays for the keys it has not seen:
    Good-Turing expects as many as the fields that were seen once.
    """
    objects = view.of_type(JType.OBJECT)
    stats, scorer, engine, store = view_stats(objects), ctx.scorer, ctx.engine, objects.store
    assert scorer is not None and engine is not None
    open_node, closed_node = make(False), make(True)
    listed = {store.key_id(name): None for name in fields}
    single = np.array(sorted(key for key, count in stats.key_counts.items() if count == 1 and key in listed), dtype=np.int64)
    members = objects.child_map()
    under_single = members.subset(np.isin(members.array("key"), single))
    charge = scorer.expected_exception_bits(len(single), under_single)
    score = scorer.score(closed_node, objects)
    closed_score = Score(score.model_bits, score.data_bits + charge, score.exception_bits + charge, score.n_rejected, score.n_scored)
    statistics = {**_key_statistics(objects), "two_object_keys": sum(1 for count in stats.key_counts.values() if count == 2)}  # noqa: PLR2004
    candidates = [
        Candidate(None, (0,), open_node, OPEN),
        Candidate(None, (1,), closed_node, CLOSED, withheld=record_support(objects, list(fields)), score=closed_score),
    ]
    point = DecisionPoint(CLOSURE_KIND, view.path, statistics)
    return engine.resolve(point, candidates, objects, lambda: featurize(CLOSURE_KIND, objects, candidates, ctx))


def closed_or_open(view: View, outcome: RecordMapOutcome, ctx: InferenceContext) -> bool:
    """Judge the Record at ``view`` closed or open (4.7, 4.12); the decision is kept on ``outcome``."""
    if not outcome.is_record:
        raise ValueError("the Closed-or-Open-Record Judgment_Call is resolved for a Record")
    objects = view.of_type(JType.OBJECT)
    keys = list(outcome.keys)
    decision = _closure(view, keys, lambda closed: record_candidate(objects, keys, closed=closed), ctx)
    outcome.closure, outcome.closed = decision, decision.outcome == CLOSED
    return outcome.closed


def _properties_record(outcome: RecordMapOutcome, n: int, details: Mapping[str, Any]) -> ProvenanceRecord:
    if outcome.decision is not None:
        return outcome.decision.template.record(Support(n, n), details={"judgment": outcome.kind, **details})
    # No key to evaluate: the Path is a Record without a resolution (4.11).
    return ProvenanceRecord(fallback_technique(KIND), Support(n, n), laplace(n, n), details={"judgment": RECORD, KIND: NO_KEYS, **details})


def record_node(view: View, outcome: RecordMapOutcome, *, details: Mapping[str, Any] | None = None) -> Built:
    """The node of a Record over the objects of ``view``: ``properties`` lists exactly the keys they hold (4.2).

    ``view`` may hold the objects of one Variant only; the Support of each
    Constraint is counted over the objects given. A closed Record has
    ``additionalProperties: false`` (4.8); an open one has no
    ``additionalProperties`` (4.9).
    """
    objects = view.of_type(JType.OBJECT)
    n, details = len(objects), dict(details or {})
    node = SchemaNode(kw={**typed(JType.OBJECT), "properties": {}})
    built = Built(node)
    built.record(node, "type", type_record(n, {**outcome.details, **details} if not outcome.keys else details))
    for key in observed_keys(objects):
        node.kw["properties"][key] = SchemaNode()
        built.slots.append(Slot(node, "properties", key, objects.child_key(key)))
    built.record(node, "properties", _properties_record(outcome, n, details))
    if outcome.closed and outcome.closure is not None:
        node.kw["additionalProperties"] = SchemaNode(boolean=False)
        built.record(node, "additionalProperties", outcome.closure.template.record(Support(n, n), details={"judgment": CLOSED, **details}))
    return built


def map_node(view: View, outcome: RecordMapOutcome, ctx: InferenceContext) -> Built:
    """The node of a Map: one value schema under ``additionalProperties``, no ``properties`` or ``required`` (4.3).

    ``minProperties`` and ``maxProperties`` are decided over the key counts
    of the objects (16.5). A Format or Pattern inferred from the keys is
    emitted under ``propertyNames`` (4.4): the keyword and the one inside it
    share the record of the one decision.
    """
    if outcome.decision is None or outcome.kind != MAP:
        raise ValueError("a Map node is built for a Path classified as Map")
    objects = view.of_type(JType.OBJECT)
    n = len(objects)
    node = SchemaNode(kw={**typed(JType.OBJECT), "additionalProperties": SchemaNode()})
    built = Built(node)
    built.record(node, "type", type_record(n))
    built.slots.append(Slot(node, "additionalProperties", None, objects.child_map()))
    built.record(node, "additionalProperties", outcome.decision.template.record(Support(n, n), details={"judgment": MAP}))
    names = ValueInferrer().key_constraint(objects, ctx)
    if names is not None:
        constraint, record = names
        inner = SchemaNode(kw={constraint.keyword: constraint.value})
        node.kw["propertyNames"] = inner
        built.record(node, "propertyNames", record)
        built.record(inner, constraint.keyword, record)
    for bound in ValueInferrer().decide_map_bounds(objects, ctx):
        if bound.limit is not None and bound.record is not None:
            node.kw[bound.keyword] = bound.limit
            built.record(node, bound.keyword, bound.record)
    return built


# ---------------------------------------------------------------------------
# The hybrid partition (4.5, 4.6)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Partition:
    """The keys of a Path divided into Record fields and Map entries, and what the division costs."""

    label: str  # "top-<j>", or BY_PATTERN
    fields: tuple[str, ...]  # in code-point order
    entries: tuple[str, ...]  # in code-point order
    pattern: str | None  # the Pattern the entries are encoded under, for the partition by the Pattern
    node: SchemaNode  # the encoding that was scored
    score: Score

    def to_json(self) -> dict[str, Any]:
        return {"partition": self.label, "fields": len(self.fields), "entries": len(self.entries), "pattern": self.pattern, "bits": self.score.total}


@dataclass
class PartitionOutcome:
    """A selected partition: the decision, the Pattern its entries are emitted under, and the closure of its Record."""

    partition: Partition
    decision: Decision
    pattern: str | None = None  # None: the entries stand under `additionalProperties`
    closure: Decision | None = None
    closed: bool = False

    @property
    def details(self) -> dict[str, Any]:
        """What the records of the partitioned node note."""
        return {"judgment": HYBRID, "partition": self.partition.label, "fields": list(self.partition.fields), "pattern": self.pattern}


def frequency_order(objects: View) -> list[str]:
    """The keys of the objects by descending object frequency, those of equal frequency by name."""
    stats, store = view_stats(objects), objects.store
    counts = {store.keys[key]: count for key, count in stats.key_counts.items()}
    return sorted(counts, key=lambda key: (-counts[key], key))


def partition_candidate(objects: View, fields: Sequence[str], pattern: str | None = None, closed: bool = False) -> SchemaNode:
    """The partition that is scored: the fields as a Record, the other keys' values under one schema.

    That schema stands under ``patternProperties`` with ``pattern``, and under ``additionalProperties`` without one.
    """
    node = record_candidate(objects, sorted(fields))
    if pattern is None:
        node.kw["additionalProperties"] = SchemaNode()
    else:
        node.kw["patternProperties"] = {pattern: SchemaNode()}
        if closed:
            node.kw["additionalProperties"] = SchemaNode(boolean=False)
    return node


def top_partitions(objects: View, ctx: InferenceContext) -> tuple[list[Partition], bool]:
    """The top-j partitions of the keys, j = 1 ... min(K - 1, ``hybrid.max_fields``), and whether the limit cut the series."""
    scorer = ctx.scorer
    assert scorer is not None
    order = frequency_order(objects)
    most = int(ctx.resources.value(HYBRID_MAX_FIELDS))
    found = []
    for j in range(1, min(len(order) - 1, most) + 1):
        node = partition_candidate(objects, order[:j])
        found.append(Partition(f"top-{j}", tuple(sorted(order[:j])), tuple(sorted(order[j:])), None, node, scorer.score(node, objects)))
    return found, len(order) - 1 > most


def _induced(objects: View, fields: Sequence[str], entries: Sequence[str], ctx: InferenceContext) -> str | None:
    """The Pattern the Value_Inferrer induces over the entry keys of a partition, selected against no Pattern.

    The two candidates are the partition's encoding with the entries under ``patternProperties`` and under
    ``additionalProperties``. The decision is written by the engine of ``ctx``.
    """
    store = objects.store
    members = objects.child_map()
    wanted = np.array(sorted(store.key_id(name) for name in entries), dtype=np.int64)
    members = members.subset(np.isin(members.array("key"), wanted))
    ids, counts = np.unique(members.array("key"), return_counts=True)
    strings = {store.keys[key_id]: count for key_id, count in zip(ids.tolist(), counts.tolist(), strict=True)}
    held: dict[int, set[str]] = {}
    for doc, key_id in zip(members.array("doc").tolist(), members.array("key").tolist(), strict=True):
        held.setdefault(doc, set()).add(store.keys[key_id])
    chosen = select_induced_pattern(objects, strings, held, ctx, wrap=lambda kw: partition_candidate(objects, fields, kw.get("pattern")), only_step=True)
    return None if chosen is None else chosen[0].value


def _entry_pattern(objects: View, fields: Sequence[str], entries: Sequence[str], ctx: InferenceContext) -> str | None:
    """The induced Pattern of a partition's entry keys when the Validator matches it against every entry key and no
    field name (4.6); ``None`` otherwise."""
    pattern, validator = _induced(objects, fields, entries, ctx), ctx.validator
    assert validator is not None
    if pattern is None or not all(validator.matches_pattern(pattern, key) for key in entries):
        return None
    return None if any(validator.matches_pattern(pattern, key) for key in fields) else pattern


def pattern_partition(objects: View, best: Partition, ctx: InferenceContext) -> Partition | None:
    """The partition by the Pattern induced over the entry keys of ``best``: the keys it matches are the entries.

    The induction runs in a side engine and writes no report entry. Where the Pattern also matches a field of
    ``best`` the two sets change, and the Pattern is induced once more over the entries as they then are.
    ``None`` without a Pattern, when no key is left on one side, or when the second Pattern is none of 4.6.
    """
    scorer, validator, side = ctx.scorer, ctx.validator, unrecorded(ctx)
    assert scorer is not None and validator is not None
    pattern = _induced(objects, best.fields, best.entries, side)
    if pattern is None:
        return None
    keys = sorted((*best.fields, *best.entries))
    entries = tuple(key for key in keys if validator.matches_pattern(pattern, key))
    fields = tuple(key for key in keys if key not in entries)
    if not fields or not entries:
        return None
    if fields != best.fields:
        pattern = _entry_pattern(objects, fields, entries, side)
        if pattern is None:
            return None
    node = partition_candidate(objects, fields, pattern)
    return Partition(BY_PATTERN, fields, entries, pattern, node, scorer.score(node, objects))


def partition(view: View, outcome: RecordMapOutcome, ctx: InferenceContext) -> PartitionOutcome | None:
    """Resolve ``record_map_partition`` for the objects of ``view`` (4.5); ``None`` when no partition is selected.

    While ``structure.hybrid_record_map`` is not in effect the entry records the Fallback_Behavior, which is no
    partition. Objects that hold fewer than two keys have nothing to partition and get no entry.
    """
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None and ctx.in_effect is not None
    objects = view.of_type(JType.OBJECT)
    keys = list(outcome.keys)
    if len(keys) < 2:  # noqa: PLR2004
        return None
    if not ctx.in_effect(TECHNIQUE, PARTITION_KIND)[0]:
        engine.resolve(DecisionPoint(PARTITION_KIND, view.path), [], objects)
        return None
    pure = {RECORD: record_candidate(objects, keys), MAP: map_candidate()}
    scores = {kind: scorer.score(node, objects) for kind, node in pure.items()}
    better = RECORD if scores[RECORD].total <= scores[MAP].total else MAP
    tops, cut = top_partitions(objects, ctx)
    best = min(tops, key=lambda held: (held.score.total, len(held.fields)))
    patterned = pattern_partition(objects, best, ctx)
    partitions = [best] if patterned is None else [patterned] if patterned.fields == best.fields else [best, patterned]
    offered = [Candidate(TECHNIQUE, (0,), pure[better], NO_PARTITION, score=scores[better])]
    for index, held in enumerate(partitions, start=1):
        if held.score.total < scores[better].total:
            offered.append(Candidate(TECHNIQUE, (index,), held.node, held.label, score=held.score))
    details: dict[str, Any] = {
        "replaces": outcome.kind, "keys": len(keys), "record_bits": scores[RECORD].total, "map_bits": scores[MAP].total,
        "top_partitions": len(tops), "partitions": [held.to_json() for held in partitions],
    }  # fmt: skip
    if cut:
        details["cap_reached"] = True
    decision = engine.resolve(DecisionPoint(PARTITION_KIND, view.path, details), offered, objects)
    if decision.selected is None or decision.outcome == NO_PARTITION:
        return None
    selected = next(held for held in partitions if held.label == decision.outcome)
    # The form (4.6): the key induction once more, in the run's engine, over the entries of the selected partition.
    return PartitionOutcome(selected, decision, _entry_pattern(objects, selected.fields, selected.entries, ctx))


def partition_closed_or_open(view: View, held: PartitionOutcome, ctx: InferenceContext) -> bool:
    """Judge the Record of a partition whose entries stand under ``patternProperties`` closed or open (4.7).

    Closed, it refuses a key that is no field and that the Pattern does not match (4.8); the closed candidate's
    Document_Support counts the fields.
    """
    if held.pattern is None:
        raise ValueError("the Closed-or-Open-Record Judgment_Call is resolved for a partition in the patternProperties form")
    objects = view.of_type(JType.OBJECT)
    fields, pattern = list(held.partition.fields), held.pattern
    decision = _closure(view, fields, lambda closed: partition_candidate(objects, fields, pattern, closed), ctx)
    held.closure, held.closed = decision, decision.outcome == CLOSED
    return held.closed


def partition_node(view: View, held: PartitionOutcome) -> Built:
    """The node of a partitioned Path: the fields under ``properties``, one value schema for the Map entries (4.6).

    ``required`` lists the fields every object holds. The value schema is inferred by the walk from the entries'
    values at the Map wildcard step, and stands under ``patternProperties`` keyed by the Pattern, or under
    ``additionalProperties``. ``properties`` and the Map part carry the partition decision's record.
    """
    objects = view.of_type(JType.OBJECT)
    stats, store, n = view_stats(objects), objects.store, len(objects)
    details, template = held.details, held.decision.template
    node = SchemaNode(kw={**typed(JType.OBJECT), "properties": {}})
    built = Built(node)
    built.record(node, "type", type_record(n))
    for key in held.partition.fields:
        node.kw["properties"][key] = SchemaNode()
        built.slots.append(Slot(node, "properties", key, objects.child_key(key)))
    built.record(node, "properties", template.record(Support(n, n), details=details))
    node.kw["required"] = [key for key in held.partition.fields if stats.key_counts.get(store.key_id(key), 0) == n]
    for key in node.kw["required"]:
        built.record(node, "required", ProvenanceRecord.baseline("required", Support(n, n)), item=key)
    members = objects.child_map()
    wanted = np.array(sorted(store.key_id(name) for name in held.partition.entries), dtype=np.int64)
    entries = members.subset(np.isin(members.array("key"), wanted))
    if held.pattern is None:
        node.kw["additionalProperties"] = SchemaNode()
        built.slots.append(Slot(node, "additionalProperties", None, entries))
        built.record(node, "additionalProperties", template.record(Support(n, n), details=details))
        return built
    node.kw["patternProperties"] = {held.pattern: SchemaNode()}
    built.slots.append(Slot(node, "patternProperties", held.pattern, entries))
    built.record(node, "patternProperties", template.record(Support(n, n), details=details))
    if held.closed and held.closure is not None:
        node.kw["additionalProperties"] = SchemaNode(boolean=False)
        built.record(node, "additionalProperties", held.closure.template.record(Support(n, n), details={"judgment": CLOSED}))
    return built
