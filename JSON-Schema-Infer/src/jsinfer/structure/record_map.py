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
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np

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
from jsinfer.values.inferrer import ValueInferrer

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "record_or_map"
CLOSURE_KIND: Final = "closed_or_open_record"
RECORD: Final = "record"
MAP: Final = "map"
OPEN: Final = "open"
CLOSED: Final = "closed"
NO_KEYS: Final = "no keys were available to evaluate"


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


def closed_or_open(view: View, outcome: RecordMapOutcome, ctx: InferenceContext) -> bool:
    """Judge the Record at ``view`` closed or open (4.7, 4.12); the decision is kept on ``outcome``."""
    if not outcome.is_record:
        raise ValueError("the Closed-or-Open-Record Judgment_Call is resolved for a Record")
    objects = view.of_type(JType.OBJECT)
    keys = list(outcome.keys)
    stats, scorer, engine = view_stats(objects), ctx.scorer, ctx.engine
    assert scorer is not None and engine is not None
    open_node, closed_node = record_candidate(objects, keys), record_candidate(objects, keys, closed=True)
    # The closed candidate pays for the keys it has not seen: Good-Turing expects as many as were seen once.
    single = np.array(sorted(key for key, count in stats.key_counts.items() if count == 1), dtype=np.int64)
    members = objects.child_map()
    under_single = members.subset(np.isin(members.array("key"), single))
    charge = scorer.expected_exception_bits(len(single), under_single)
    score = scorer.score(closed_node, objects)
    closed_score = Score(score.model_bits, score.data_bits + charge, score.exception_bits + charge, score.n_rejected, score.n_scored)
    statistics = {**_key_statistics(objects), "two_object_keys": sum(1 for count in stats.key_counts.values() if count == 2)}  # noqa: PLR2004
    candidates = [
        Candidate(None, (0,), open_node, OPEN),
        Candidate(None, (1,), closed_node, CLOSED, withheld=record_support(objects, keys), score=closed_score),
    ]
    point = DecisionPoint(CLOSURE_KIND, view.path, statistics)
    decision = engine.resolve(point, candidates, objects, lambda: featurize(CLOSURE_KIND, objects, candidates, ctx))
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
