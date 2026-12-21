"""Record or Map, closed or open, the object nodes (tasks 22.1 and 22.2), and the hybrid partition (task 47)."""

from __future__ import annotations

import dataclasses
from typing import Any

import numpy as np
import pytest

import jsinfer
from jsinfer.config import registry
from jsinfer.config.run_config import ConfigError, RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import FallbackInfo, Support
from jsinfer.core.schema_model import ConstraintId, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.learn.features import feature_spec
from jsinfer.mdl.codes import U
from jsinfer.mdl.scorer import Score
from jsinfer.structure.nodes import Built
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.record_map import (
    NO_KEYS,
    PartitionOutcome,
    _entry_pattern,
    closed_or_open,
    frequency_order,
    map_candidate,
    map_node,
    observed_keys,
    partition,
    partition_closed_or_open,
    partition_node,
    pattern_partition,
    record_candidate,
    record_node,
    record_or_map,
    top_partitions,
)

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
    assert "properties" not in document and "required" not in document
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


# --- 47 the hybrid partition ---------------------------------------------------------------------

FIELDS = ("kind", "name", "total")
MIXED: list[Any] = [{"name": f"n{i}", "kind": "k", "total": i, **{f"u{(7 * i + j) % 300:04d}": {"score": j} for j in range(4)}} for i in range(60)]
"""Three fixed fields beside hundreds of id keys."""
ENTRY_PATTERN = "^(?:[a-z][0-9]{4})$(?!\\n)"


def analyzed(ctx: Any, documents: list[Any]) -> dict[str, Any]:
    return node_to_document(StructureAnalyzer().infer(view(documents), ctx).root)


def test_the_keys_are_taken_by_descending_frequency_then_name(make_ctx) -> None:
    rows = view([{"b": 1, "a": 1, "z": 1}, {"b": 1, "a": 1}, {"b": 1, "a": 1, "c": 1}, {"z": 1}])
    assert frequency_order(rows) == ["a", "b", "z", "c"]
    partitions, cut = top_partitions(rows, make_ctx())
    assert [(held.label, held.fields, held.entries) for held in partitions] == [
        ("top-1", ("a",), ("b", "c", "z")), ("top-2", ("a", "b"), ("c", "z")), ("top-3", ("a", "b", "z"), ("c",)),
    ]  # fmt: skip
    assert not cut
    # Each is scored as its Naive_Merge encoding: the fields as a Record with `required`, the other values under one schema.
    assert node_to_document(partitions[1].node) == {"type": ["object"], "properties": {"a": {}, "b": {}}, "required": [], "additionalProperties": {}}
    assert node_to_document(partitions[0].node)["required"] == [] and node_to_document(top_partitions(view(MIXED), make_ctx())[0][2].node)["required"] == list(FIELDS)


def test_three_fixed_fields_beside_id_keys_are_the_best_top_partition(make_ctx) -> None:
    ctx, rows = make_ctx(), view(MIXED)
    partitions, cut = top_partitions(rows, ctx)
    best = min(partitions, key=lambda held: held.score.total)
    assert (best.label, best.fields) == ("top-3", FIELDS) and len(best.entries) == len(observed_keys(rows)) - 3
    assert cut and len(partitions) == 64, "192 keys: the series stops at hybrid.max_fields"
    pure = min(ctx.scorer.score(record_candidate(rows), rows).total, ctx.scorer.score(map_candidate(), rows).total)
    assert best.score.total < pure


def test_the_limit_cuts_the_series_and_the_entry_says_so(make_ctx) -> None:
    ctx, rows = make_ctx(RunConfiguration.resolve({"hybrid.max_fields": 2})), view(MIXED)
    partitions, cut = top_partitions(rows, ctx)
    assert [held.label for held in partitions] == ["top-1", "top-2"] and cut
    partition(rows, record_or_map(rows, ctx), ctx)
    assert entry_of(ctx, "record_map_partition")["details"]["cap_reached"] is True
    ctx = make_ctx()
    partition(view(RECORDS), record_or_map(view(RECORDS), ctx), ctx)
    assert "cap_reached" not in entry_of(ctx, "record_map_partition")["details"]


@pytest.mark.parametrize(("documents", "kind"), [(RECORDS, "record"), (KEYED, "map")])
def test_a_pure_record_and_a_pure_map_are_not_partitioned(make_ctx, documents: list[Any], kind: str) -> None:
    ctx, rows = make_ctx(), view(documents)
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == kind and partition(rows, outcome, ctx) is None
    entry = entry_of(ctx, "record_map_partition")
    assert (entry["method"], entry["selected"], entry["details"]["replaces"]) == ("mdl", "no_partition", kind)
    # No partition is scored as the better pure encoding, and no partition is offered that is not strictly below it.
    (only,) = entry["candidates"]
    assert only["score"] == min(entry["details"]["record_bits"], entry["details"]["map_bits"])
    assert all(held["bits"] >= only["score"] for held in entry["details"]["partitions"])


def test_the_pattern_partition_wins_and_replaces_the_judgment(make_ctx) -> None:
    ctx, rows = make_ctx(), view(MIXED)
    outcome = record_or_map(rows, ctx)
    held = partition(rows, outcome, ctx)
    assert held is not None and (held.partition.label, held.partition.fields, held.pattern) == ("pattern", FIELDS, ENTRY_PATTERN)
    entry = entry_of(ctx, "record_map_partition")
    details = entry["details"]
    assert (entry["method"], entry["selected"], details["replaces"]) == ("mdl", "pattern", outcome.kind)
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    assert scores["pattern"] < scores["no_partition"] == min(details["record_bits"], details["map_bits"])
    # The same sets as the best top-j partition: under the Pattern they are cheaper, and that one is not offered.
    assert details["partitions"] == [{"partition": "pattern", "fields": 3, "entries": len(held.partition.entries), "pattern": ENTRY_PATTERN, "bits": scores["pattern"]}]
    # The Record-or-Map entry stays, and the key induction is recorded once, by the run's engine.
    assert entry_of(ctx, "record_or_map")["selected"] == outcome.kind
    induction = entry_of(ctx, "string_constraint")
    assert induction["selected"] == f"pattern: {ENTRY_PATTERN}" and induction["details"]["step"] == "pattern induction"


def test_a_top_partition_wins_without_pattern_induction(make_ctx) -> None:
    ctx, rows = make_ctx(off("values.pattern")), view(MIXED)
    held = partition(rows, record_or_map(rows, ctx), ctx)
    assert held is not None and (held.partition.label, held.partition.fields, held.pattern) == ("top-3", FIELDS, None)
    entry = entry_of(ctx, "record_map_partition")
    assert entry["selected"] == "top-3" and [candidate["outcome"] for candidate in entry["candidates"]] == ["no_partition", "top-3"]
    built = partition_node(rows, held)
    node = node_to_document(built.node)
    assert node == {"type": ["object"], "properties": dict.fromkeys(FIELDS, {}), "required": list(FIELDS), "additionalProperties": {}}
    assert [(slot.keyword, slot.item) for slot in built.slots] == [("properties", name) for name in FIELDS] + [("additionalProperties", None)]
    # The value schema is inferred from the entries' values at the Map wildcard step: the fields' values are not among them.
    entries = built.slots[-1].view
    assert entries.path == rows.child_map().path and len(entries) == 60 * 4
    for keyword in ("properties", "additionalProperties"):
        record = record_of(built, keyword)
        assert record.technique == "structure.hybrid_record_map" and record.resolution.selected == "top-3"
        assert record.details == {"judgment": "hybrid", "partition": "top-3", "fields": list(FIELDS), "pattern": None}
    assert all(record_of(built, "required", name).technique == "baseline:required" for name in FIELDS)


def test_a_tie_with_a_pure_encoding_is_no_partition(make_ctx) -> None:
    class EqualScores:
        """The run's scorer, under which every schema costs the same on a view."""

        def __init__(self, real: Any) -> None:
            self.real = real

        def score(self, node: Any, view: View, **more: Any) -> Score:
            return Score(5.0, 5.0, 0.0, 0, len(view))

        def __getattr__(self, name: str) -> Any:
            return getattr(self.real, name)

    ctx, rows = make_ctx(), view(MIXED)
    ctx.scorer = EqualScores(ctx.scorer)
    assert partition(rows, record_or_map(rows, ctx), ctx) is None
    entry = entry_of(ctx, "record_map_partition")
    assert entry["selected"] == "no_partition" and [candidate["outcome"] for candidate in entry["candidates"]] == ["no_partition"]


def test_a_pattern_that_also_matches_a_field_gives_the_additional_properties_form(make_ctx) -> None:
    # `u9999` stands in every object and holds something else than the entries: a field whose name the entries' Pattern matches.
    documents = [{**document, "u9999": {"street": f"s{i}", "city": f"c{i}", "zip": f"{i:05d}", "floor": i, "door": f"d{i}"}} for i, document in enumerate(MIXED)]
    ctx, rows = make_ctx(), view(documents)
    best = min(top_partitions(rows, ctx)[0], key=lambda held: held.score.total)
    assert best.fields == (*FIELDS, "u9999")
    assert ctx.validator.matches_pattern(ENTRY_PATTERN, "u9999")
    # Over the entries of that partition the Value_Inferrer induces the Pattern, which is none of 4.6: it matches a field.
    held = PartitionOutcome(best, record_or_map(rows, ctx).decision, _entry_pattern(rows, best.fields, best.entries, ctx))
    assert held.pattern is None and [entry["selected"] for entry in ctx.report.build()["decisions"] if entry["kind"] == "string_constraint"] == [f"pattern: {ENTRY_PATTERN}"]
    node = node_to_document(partition_node(rows, held).node)
    assert "patternProperties" not in node and node["additionalProperties"] == {} and sorted(node["properties"]) == [*FIELDS, "u9999"]
    with pytest.raises(ValueError, match="patternProperties form"):
        partition_closed_or_open(rows, held, ctx)
    # The partition by the Pattern takes that key as an entry, and then every entry key matches and no field does.
    patterned = pattern_partition(rows, best, ctx)
    assert patterned is not None and patterned.fields == FIELDS and "u9999" in patterned.entries
    assert all(ctx.validator.matches_pattern(patterned.pattern, key) for key in patterned.entries)
    assert not any(ctx.validator.matches_pattern(patterned.pattern, key) for key in patterned.fields)


def test_the_emitted_node_in_the_pattern_form(make_ctx) -> None:
    ctx = make_ctx()
    schema = analyzed(ctx, MIXED)
    assert sorted(schema["properties"]) == list(FIELDS) and schema["required"] == list(FIELDS) and list(schema["patternProperties"]) == [ENTRY_PATTERN]
    assert schema["patternProperties"][ENTRY_PATTERN]["properties"]["score"]["type"] == ["integer"]
    assert schema["properties"]["total"]["type"] == ["integer"] and "anyOf" not in schema and "propertyNames" not in schema
    validator = ctx.validator
    compiled = validator.compile(schema)
    assert all(validator.is_valid(compiled, document) for document in MIXED)
    assert validator.is_valid(compiled, {**MIXED[0], "u8888": {"score": 1}}) and not validator.is_valid(compiled, {**MIXED[0], "u8888": {"score": "high"}})
    # Closed-or-Open-Record was resolved on the partitioned Record, and nothing else was mined on the Path.
    kinds = {entry["kind"] for entry in ctx.report.build()["decisions"] if entry["path"] == "$"}
    assert kinds == {"record_or_map", "record_map_partition", "string_constraint", "closed_or_open_record"}


def test_a_closed_partitioned_record_refuses_a_key_that_is_no_field_and_no_entry(make_ctx, all_techniques) -> None:
    ctx, rows = make_ctx(models={DM_CLOSED: Model(0.9, 0.1)}), view(MIXED)
    held = partition(rows, record_or_map(rows, ctx), ctx)
    assert held is not None and partition_closed_or_open(rows, held, ctx) is True
    built = partition_node(rows, held)
    node = node_to_document(built.node)
    assert node["additionalProperties"] is False and list(node["patternProperties"]) == [ENTRY_PATTERN]
    assert valid(ctx, built, MIXED[0]) and valid(ctx, built, {**MIXED[0], "u8888": 1}) and not valid(ctx, built, {**MIXED[0], "other": 1})
    closure = record_of(built, "additionalProperties")
    assert closure.technique == "decide.dm_closed_record" and closure.details == {"judgment": "closed"}
    assert record_of(built, "patternProperties").details == {"judgment": "hybrid", "partition": "pattern", "fields": list(FIELDS), "pattern": ENTRY_PATTERN}
    # The Document_Support of the closed candidate counts the fields: one that stands in one document withholds it,
    # and the entries, most of which stand in one document, do not.
    ctx = make_ctx(models={DM_CLOSED: Model(0.9, 0.1)})
    held = partition(rows, record_or_map(rows, ctx), ctx)
    assert held is not None
    held.partition = dataclasses.replace(held.partition, fields=(*FIELDS, "u0000"))
    assert partition_closed_or_open(rows, held, ctx) is False
    assert entry_of(ctx, "closed_or_open_record")["details"]["withheld"][0]["facts"]["single_document_keys"] == ["u0000"]


def test_with_the_technique_disabled_the_record_or_map_outcome_stands(make_ctx) -> None:
    ctx, rows = make_ctx(off("structure.hybrid_record_map")), view(MIXED)
    outcome = record_or_map(rows, ctx)
    assert partition(rows, outcome, ctx) is None
    entry = entry_of(ctx, "record_map_partition")
    assert (entry["method"], entry["selected"]) == ("fallback", "no_partition")
    assert entry["details"]["fallback"] == {"technique": "structure.hybrid_record_map", "reason": "disabled"}
    schema = analyzed(make_ctx(off("structure.hybrid_record_map")), MIXED)
    assert "patternProperties" not in schema and ("properties" in schema) != (isinstance(schema.get("additionalProperties"), dict))
    # Objects with fewer than two keys have nothing to partition: no entry either way.
    for config in (None, off("structure.hybrid_record_map")):
        ctx = make_ctx(config)
        one = view([{"a": 1}, {"a": 2}])
        assert partition(one, record_or_map(one, ctx), ctx) is None
        assert not [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "record_map_partition"]


def test_disabling_the_prerequisite_alone_is_a_configuration_error() -> None:
    def documents() -> Any:
        raise AssertionError("a document was read")
        yield

    with pytest.raises(ConfigError, match="structure.hybrid_record_map is enabled and its prerequisite decide.mdl is disabled"):
        jsinfer.infer(documents(), RunConfiguration.resolve({"techniques.decide.mdl": False}))
    assert registry.TECHNIQUES["structure.hybrid_record_map"].implemented and registry.TECHNIQUES["structure.hybrid_record_map"].default_enabled
