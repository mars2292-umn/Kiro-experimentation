"""Record or Map, closed or open, and the object nodes (tasks 22.1 and 22.2)."""

from __future__ import annotations

from typing import Any

import numpy as np
import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import FallbackInfo, Support
from jsinfer.core.schema_model import ConstraintId, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.learn.features import feature_spec
from jsinfer.mdl.codes import U
from jsinfer.mdl.scorer import Score
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import NO_KEYS, closed_or_open, map_node, record_node, record_or_map

RECORDS: list[Any] = [{"id": i, "name": f"n{i}", "ok": i % 2 == 0} for i in range(8)]
KEYED: list[Any] = [{f"u{7 * i + j:04d}": {"score": j} for j in range(3)} for i in range(8)]
DM_RECORD_MAP, DM_CLOSED = "dm.record_or_map.synthetic", "dm.closed_or_open_record.synthetic"


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


def dimension(kind: str) -> int:
    return feature_spec()["entries"][kind]["dimension"]


class Model:
    def __init__(self, first: float, second: float) -> None:
        self.probabilities, self.asked = (first, second), []

    def predict_proba(self, features: Any) -> np.ndarray:
        self.asked.append(features)
        return np.array([self.probabilities])


class Tied:
    """A scorer under which every candidate costs the same."""

    def score(self, node: Any, view: View, **more: Any) -> Score:
        return Score(5.0, 5.0, 0.0, 0, len(view))

    def expected_exception_bits(self, f1: int, rows: View) -> float:
        return 0.0


def entry_of(ctx: Any, kind: str) -> dict[str, Any]:
    (entry,) = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]
    return entry


def record_of(built: Built, keyword: str, item: Any = None) -> Any:
    return built.records[ConstraintId(built.node.nid, keyword, item)]


def valid(ctx: Any, built: Built, value: Any) -> bool:
    return ctx.validator.is_valid(ctx.validator.compile(node_to_document(built.node)), value)


# --- 22.1 Record or Map --------------------------------------------------------------------------


def test_identifier_keyed_objects_are_a_map(make_ctx) -> None:
    ctx, rows = make_ctx(), view(KEYED)
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == "map" and len(outcome.keys) == 24 and outcome.decision.method == "mdl"
    built = map_node(rows, outcome, ctx)
    document = node_to_document(built.node)
    assert document["type"] == ["object"] and document["additionalProperties"] == {}
    assert "properties" not in document and "required" not in document and "propertyNames" not in document
    assert document["minProperties"] == 3  # every object holds three keys
    (slot,) = built.slots
    assert (slot.keyword, slot.item, len(slot.view)) == ("additionalProperties", None, 24) and slot.held() is built.node.kw["additionalProperties"]
    record = record_of(built, "additionalProperties")
    assert record.technique == "decide.mdl" and record.support == Support(8, 8) and record.details["judgment"] == "map"
    by_outcome = {candidate.outcome: candidate.score for candidate in record.resolution.candidates}
    assert record.resolution.selected == "map" and by_outcome["map"] < by_outcome["record"]  # the rejected alternative, with its score
    assert record.confidence > 0.99 and record_of(built, "minProperties").technique == "values.bounds"
    entry = entry_of(ctx, "record_or_map")
    assert entry["details"]["keys"] == 24 and entry["details"]["objects"] == 8 and entry["details"]["single_object_keys"] == 24


def test_fixed_fields_are_a_record(make_ctx) -> None:
    ctx, rows = make_ctx(), view(RECORDS)
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == "record" and outcome.keys == ("id", "name", "ok") and outcome.is_record
    built = record_node(rows, outcome)
    assert node_to_document(built.node) == {"type": ["object"], "properties": {"id": {}, "name": {}, "ok": {}}}
    assert [(slot.keyword, slot.item, len(slot.view)) for slot in built.slots] == [("properties", "id", 8), ("properties", "name", 8), ("properties", "ok", 8)]
    record = record_of(built, "properties")
    assert record.technique == "decide.mdl" and record.resolution.selected == "record" and record.details == {"judgment": "record"}
    assert {candidate.outcome for candidate in record.resolution.candidates} == {"record", "map"}
    assert record_of(built, "type").technique == "baseline:type" and record_of(built, "type").support == Support(8, 8)
    with pytest.raises(ValueError, match="classified as Map"):
        map_node(rows, outcome, ctx)


def test_a_key_held_by_some_objects_only_is_a_property_with_the_views_of_its_values(make_ctx) -> None:
    ctx, rows = make_ctx(), view([{"a": 1}, {"a": 2, "b": "x"}, [1], "text", {"a": None}])
    outcome = record_or_map(rows, ctx)
    built = record_node(rows, outcome)
    assert outcome.keys == ("a", "b") and {slot.item: len(slot.view) for slot in built.slots} == {"a": 3, "b": 1}
    assert record_of(built, "properties").support == Support(3, 3)  # the objects, not the other rows of the Path


def test_equal_description_lengths_are_a_record(make_ctx) -> None:
    ctx = make_ctx()
    ctx.scorer = Tied()
    outcome = record_or_map(view(KEYED), ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert outcome.kind == "record" and entry["method"] == "mdl" and {c["score"] for c in entry["candidates"]} == {10.0}


def test_with_both_toggles_off_every_path_is_a_record(make_ctx, all_techniques) -> None:
    model = Model(0.0, 1.0)  # the model would say Map
    ctx = make_ctx(off("decide.dm_record_map", "decide.mdl", "structure.hybrid_record_map"), models={DM_RECORD_MAP: model})
    rows = view(KEYED)
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == "record" and outcome.decision.method == "fallback" and not model.asked
    record = record_of(record_node(rows, outcome), "properties")
    assert record.technique == "fallback:record_or_map" and record.fallback == FallbackInfo("decide.dm_record_map", "disabled")
    assert record.confidence == 9 / 10 and record.cutoff is None  # the Laplace default of the Support


def test_the_decision_model_decides_when_it_is_in_effect(make_ctx, all_techniques) -> None:
    model = Model(0.3, 0.7)
    ctx = make_ctx(models={DM_RECORD_MAP: model})
    outcome = record_or_map(view(RECORDS), ctx)
    assert outcome.kind == "map" and outcome.decision.method == "decision_model" and outcome.decision.confidence == 0.7
    assert len(model.asked) == 1 and model.asked[0].shape == (1, dimension("record_or_map"))
    record = record_of(map_node(view(RECORDS), outcome, ctx), "additionalProperties")
    assert record.technique == "decide.dm_record_map" and record.cutoff.source == "Decision_Model comparison"


def test_objects_without_keys_are_a_record_and_nothing_is_resolved(make_ctx, all_techniques) -> None:
    model = Model(0.0, 1.0)
    ctx, rows = make_ctx(models={DM_RECORD_MAP: model}), view([{}, {}, 3])
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == "record" and outcome.keys == () and outcome.decision is None and not model.asked
    assert ctx.report.build()["decisions"] == []
    built = record_node(rows, outcome)
    assert node_to_document(built.node) == {"type": ["object"], "properties": {}} and built.slots == []
    assert record_of(built, "type").details == {"record_or_map": NO_KEYS} and record_of(built, "type").support == Support(2, 2)
    held = record_of(built, "properties")
    assert held.technique == "fallback:record_or_map" and held.resolution is None and held.details["record_or_map"] == NO_KEYS


# --- 22.2 closed or open -------------------------------------------------------------------------


def test_fields_seen_in_several_documents_close_by_description_length(make_ctx) -> None:
    ctx, rows = make_ctx(), view(RECORDS)
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is True and outcome.closed and outcome.closure.method == "mdl"
    built = record_node(rows, outcome)
    assert node_to_document(built.node)["additionalProperties"] is False
    record = record_of(built, "additionalProperties")
    assert record.technique == "decide.mdl" and record.details == {"judgment": "closed"} and record.resolution.selected == "closed"
    scores = {candidate.outcome: candidate for candidate in record.resolution.candidates}
    assert scores["closed"].score < scores["open"].score and scores["closed"].model_bits == scores["open"].model_bits + 1.0
    assert valid(ctx, built, {"id": 1, "name": "n", "ok": True}) and valid(ctx, built, {"id": 1})
    assert not valid(ctx, built, {"id": 1, "name": "n", "ok": True, "extra": 0})


def test_an_open_record_accepts_an_unknown_key(make_ctx, all_techniques) -> None:
    model = Model(0.2, 0.8)
    ctx, rows = make_ctx(models={DM_CLOSED: model}), view(RECORDS)
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is False and outcome.closure.method == "decision_model" and len(model.asked) == 1
    built = record_node(rows, outcome)
    assert "additionalProperties" not in built.node.kw and ConstraintId(built.node.nid, "additionalProperties") not in built.records
    assert valid(ctx, built, {"id": 1, "name": "n", "ok": True, "extra": 0})


def test_a_stub_decision_model_closes_a_record(make_ctx, all_techniques) -> None:
    model = Model(0.9, 0.1)
    ctx, rows = make_ctx(models={DM_CLOSED: model}), view(RECORDS)
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is True
    record = record_of(record_node(rows, outcome), "additionalProperties")
    assert record.technique == "decide.dm_closed_record" and record.confidence == 0.9 and model.asked[0].shape == (1, dimension("closed_or_open_record"))


def test_a_key_of_one_document_withholds_the_closed_candidate(make_ctx, all_techniques) -> None:
    documents = [{"a": 1, "b": 2}, {"a": 1, "b": 2}, {"a": 1, "b": 2, "rare": 0}]
    model = Model(1.0, 0.0)  # the model would close it
    ctx, rows = make_ctx(models={DM_CLOSED: model}), view(documents)
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is False and not model.asked
    entry = entry_of(ctx, "closed_or_open_record")
    assert (entry["method"], entry["selected"]) == ("mdl", "open")
    assert entry["details"]["withheld"] == [{"outcome": "closed", "facts": {"documents": 3, "single_document_keys": ["rare"]}}]
    assert [c["outcome"] for c in entry["candidates"]] == ["open"]

    ctx = make_ctx(off("decide.mdl", "structure.hybrid_record_map"), models={DM_CLOSED: model})
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is False and not model.asked
    entry = entry_of(ctx, "closed_or_open_record")
    assert (entry["method"], entry["selected"]) == ("fallback", "open")
    assert entry["details"]["fallback"] == {"technique": "decide.dm_closed_record", "reason": "withheld"}
    assert entry["details"]["withheld"][0]["facts"]["single_document_keys"] == ["rare"]


def test_objects_of_one_document_never_close(make_ctx) -> None:
    ctx = make_ctx()
    elements = view([RECORDS]).elements()
    outcome = record_or_map(elements, ctx)
    assert outcome.kind == "record" and closed_or_open(elements, outcome, ctx) is False
    assert entry_of(ctx, "closed_or_open_record")["details"]["withheld"][0]["facts"] == {"documents": 1, "single_document_keys": ["id", "name", "ok"]}


def test_with_every_decision_technique_off_a_record_is_open(make_ctx, all_techniques) -> None:
    ctx, rows = make_ctx(off("decide.dm_closed_record", "decide.mdl", "structure.hybrid_record_map")), view(RECORDS)
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is False
    assert (outcome.closure.method, outcome.closure.fallback) == ("fallback", FallbackInfo("decide.dm_closed_record", "disabled"))
    assert "additionalProperties" not in record_node(rows, outcome).node.kw


def test_the_closed_candidate_pays_for_the_keys_seen_once(make_ctx) -> None:
    ctx = make_ctx()
    documents = [[{"a": 1}, {"a": 1, "once": "zzzz"}], [{"a": 2}, {"a": 2}]]
    elements = view(documents).elements()
    outcome = record_or_map(elements, ctx)
    closed_or_open(elements, outcome, ctx)
    (withheld,) = outcome.closure.details["withheld"]
    assert withheld["facts"]["single_document_keys"] == ["once"]
    # The charge is one expected unseen key at the universal cost of the member under the key seen once.
    assert ctx.scorer.expected_exception_bits(1, elements.child_key("once")) == U("zzzz")


def test_closed_or_open_is_for_records(make_ctx) -> None:
    ctx, rows = make_ctx(), view(KEYED)
    with pytest.raises(ValueError, match="for a Record"):
        closed_or_open(rows, record_or_map(rows, ctx), ctx)


def test_objects_without_keys_can_close(make_ctx) -> None:
    ctx, rows = make_ctx(), view([{}, {}, {}])
    outcome = record_or_map(rows, ctx)
    assert closed_or_open(rows, outcome, ctx) is True
    built = record_node(rows, outcome)
    assert node_to_document(built.node) == {"type": ["object"], "properties": {}, "additionalProperties": False}
    assert valid(ctx, built, {}) and not valid(ctx, built, {"a": 1})
