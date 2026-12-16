"""Tuple or List, and the array nodes (tasks 22.13 and 22.14)."""

from __future__ import annotations

from typing import Any

import numpy as np

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP
from jsinfer.core.provenance import FallbackInfo, Support
from jsinfer.core.schema_model import ConstraintId, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.learn.features import feature_spec
from jsinfer.mdl.scorer import Score
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.structure.arrays import NO_ELEMENT, array_node, tuple_or_list
from jsinfer.structure.nodes import Built

TRIPLES: list[Any] = [[i + 0.5, f"s{i}", i % 2 == 0] for i in range(12)]
DM = "dm.tuple_or_list.synthetic"


def view(documents: list[Any], flags: FlagSet | None = None) -> View:
    return root_view(build_store(documents, 3), flags if flags is not None else FlagSet())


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


def record_of(built: Built, keyword: str) -> Any:
    return built.records[ConstraintId(built.node.nid, keyword)]


def valid(ctx: Any, built: Built, value: Any) -> bool:
    return ctx.validator.is_valid(ctx.validator.compile(node_to_document(built.node)), value)


# --- 22.13 Tuple or List -------------------------------------------------------------------------


def test_fixed_length_heterogeneous_arrays_of_several_documents_are_a_tuple(make_ctx) -> None:
    ctx, rows = make_ctx(), view(TRIPLES)
    outcome = tuple_or_list(rows, ctx)
    assert (outcome.kind, outcome.length, outcome.decision.method) == ("tuple", 3, "mdl")
    (entry,) = ctx.report.build()["decisions"]
    scores = {c["outcome"]: c["score"] for c in entry["candidates"]}
    assert entry["kind"] == "tuple_or_list" and scores["tuple"] < scores["list"]
    assert entry["details"] == {
        "arrays": 12, "elements": 36, "distinct_lengths": 1, "maximum_length": 3, "modal_length_arrays": 12,
        "fallback": {"technique": "decide.dm_tuple_list", "reason": "missing-model"}, "confidence": outcome.decision.confidence,
    }  # fmt: skip


def test_the_same_arrays_from_one_document_are_a_list(make_ctx, all_techniques) -> None:
    model = Model(1.0, 0.0)  # the model would say Tuple
    ctx = make_ctx(models={DM: model})
    outcome = tuple_or_list(view([TRIPLES]).elements(), ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert outcome.kind == "list" and outcome.length == 3 and not model.asked
    assert entry["details"]["withheld"] == [{"outcome": "tuple", "facts": {"documents": 1, "single_document_positions": [0, 1, 2]}}]
    assert [c["outcome"] for c in entry["candidates"]] == ["list"]


def test_a_last_position_only_one_document_reaches_withholds_the_tuple(make_ctx) -> None:
    ctx = make_ctx()
    outcome = tuple_or_list(view([*TRIPLES, [1.5, "s", True, "extra"]]), ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert outcome.kind == "list" and outcome.length == 4
    assert entry["details"]["withheld"][0]["facts"] == {"documents": 13, "single_document_positions": [3]}


def test_variable_length_homogeneous_arrays_are_a_list(make_ctx) -> None:
    ctx = make_ctx()
    documents = [list(range(length)) for length in (1, 2, 3, 4, 5, 6, 6, 5, 4, 3, 2, 1, 6, 6)]
    outcome = tuple_or_list(view(documents), ctx)
    (entry,) = ctx.report.build()["decisions"]
    scores = {c["outcome"]: c["score"] for c in entry["candidates"]}
    assert outcome.kind == "list" and "withheld" not in entry["details"] and scores["list"] < scores["tuple"]


def test_equal_description_lengths_are_a_list(make_ctx) -> None:
    ctx = make_ctx()

    class Tied:
        def score(self, node: Any, view: View, **more: Any) -> Score:
            return Score(5.0, 5.0, 0.0, 0, len(view))

    ctx.scorer = Tied()
    outcome = tuple_or_list(view(TRIPLES), ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert outcome.kind == "list" and entry["method"] == "mdl" and {c["score"] for c in entry["candidates"]} == {10.0}


def test_the_decision_model_decides_when_it_is_in_effect(make_ctx, all_techniques) -> None:
    for probabilities, kind in (((0.1, 0.9), "list"), ((0.8, 0.2), "tuple")):
        model = Model(*probabilities)
        ctx = make_ctx(models={DM: model})
        outcome = tuple_or_list(view(TRIPLES), ctx)
        assert outcome.kind == kind and outcome.decision.method == "decision_model" and model.asked[0].shape == (1, dimension("tuple_or_list"))


def test_with_every_decision_technique_off_an_array_path_is_a_list(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off("decide.dm_tuple_list", "decide.mdl", "structure.hybrid_record_map"))
    outcome = tuple_or_list(view(TRIPLES), ctx)
    assert outcome.kind == "list" and outcome.decision.method == "fallback"
    assert outcome.decision.fallback == FallbackInfo("decide.dm_tuple_list", "disabled")


def test_only_the_arrays_of_the_path_are_judged(make_ctx) -> None:
    ctx = make_ctx()
    outcome = tuple_or_list(view([*TRIPLES, {"a": 1}, "text", 7]), ctx)
    assert outcome.kind == "tuple" and outcome.decision.details["arrays"] == 12


# --- 22.14 the nodes -----------------------------------------------------------------------------


def test_a_tuple_with_one_shorter_array(make_ctx) -> None:
    ctx, rows = make_ctx(), view([*TRIPLES, [9.5, "short"], [8.5, "short"]])
    outcome = tuple_or_list(rows, ctx)
    assert outcome.kind == "tuple" and outcome.length == 3
    built = array_node(rows, outcome, ctx)
    document = node_to_document(built.node)
    assert document["prefixItems"] == [{}, {}, {}] and document["items"] is False and document["type"] == ["array"]
    assert [(slot.keyword, slot.item, len(slot.view)) for slot in built.slots] == [("prefixItems", 0, 14), ("prefixItems", 1, 14), ("prefixItems", 2, 12)]
    prefix, rest = record_of(built, "prefixItems"), record_of(built, "items")
    assert prefix is rest and prefix.technique == "decide.mdl" and prefix.support == Support(14, 14) and prefix.details == {"judgment": "tuple"}
    assert prefix.resolution.selected == "tuple" and 0.5 < prefix.confidence <= 1.0
    for document_value in [*TRIPLES, [9.5, "short"]]:
        assert valid(ctx, built, document_value)
    assert not valid(ctx, built, [1.5, "a", True, "one too many"])
    for slot in built.slots:
        slot.fill(naive_node(slot.view))
    assert node_to_document(built.node)["prefixItems"] == [{"type": ["number"]}, {"type": ["string"]}, {"type": ["boolean"]}]
    assert not valid(ctx, built, ["a", "a", True]) and valid(ctx, built, [9.5, "short"])


def test_a_list(make_ctx) -> None:
    ctx, rows = make_ctx(), view([[1, 2, 3], [4], [5, 6, 7, 8, 9], [], [1], [2, 3]])
    outcome = tuple_or_list(rows, ctx)
    built = array_node(rows, outcome, ctx)
    document = node_to_document(built.node)
    assert outcome.kind == "list" and document["items"] == {} and "prefixItems" not in document
    (slot,) = built.slots
    assert (slot.keyword, slot.item, len(slot.view)) == ("items", None, 12)  # every element of every array
    record = record_of(built, "items")
    assert record.details == {"judgment": "list"} and record.support == Support(6, 6)
    assert record_of(built, "type").technique == "baseline:type" and record_of(built, "type").details == {}


def test_a_path_with_only_empty_arrays(make_ctx, all_techniques) -> None:
    model = Model(1.0, 0.0)
    ctx, rows = make_ctx(models={DM: model}), view([[], [], {"a": 1}])
    outcome = tuple_or_list(rows, ctx)
    assert (outcome.kind, outcome.length, outcome.decision) == ("empty", 0, None) and not model.asked
    assert [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "tuple_or_list"] == []
    built = array_node(rows, outcome, ctx)
    document = node_to_document(built.node)
    assert "items" not in document and "prefixItems" not in document and document["type"] == ["array"] and built.slots == []
    assert record_of(built, "type").details == {"tuple_or_list": NO_ELEMENT} and record_of(built, "type").support == Support(2, 2)


def test_a_tuple_position_with_only_flagged_elements(make_ctx) -> None:
    ctx, flags, documents = make_ctx(), FlagSet(), [[i, f"s{i}", i % 2 == 0] for i in range(12)]
    store = build_store(documents, 3)
    outcome = tuple_or_list(root_view(store, flags), ctx)
    assert outcome.kind == "tuple"
    column = store.column((ELEM_STEP,))
    flags.flag_items((ELEM_STEP,), np.flatnonzero(column.pos == 1).tolist())
    rows = root_view(store, flags)
    built = array_node(rows, outcome, ctx)
    # Lengths count the flagged elements: the prefix still spans the longest array.
    assert len(built.node.kw["prefixItems"]) == 3 and built.node.kw["items"].boolean is False
    assert [len(slot.view) for slot in built.slots] == [12, 0, 12]
    assert node_to_document(naive_node(built.slots[1].view)) == {}  # the subschema of an empty view
    assert all(valid(ctx, built, document) for document in documents)


def test_arrays_holding_only_flagged_elements_resolve_nothing(make_ctx) -> None:
    ctx, flags = make_ctx(), FlagSet()
    store = build_store([[1, 2], [3]], 3)
    flags.flag_items((ELEM_STEP,), [0, 1, 2])
    rows = root_view(store, flags)
    outcome = tuple_or_list(rows, ctx)
    assert (outcome.kind, outcome.length, outcome.decision) == ("empty", 2, None)
    assert "items" not in array_node(rows, outcome, ctx).node.kw


def test_item_count_bounds_are_decided_with_the_node(make_ctx) -> None:
    ctx, rows = make_ctx(), view(TRIPLES)
    built = array_node(rows, tuple_or_list(rows, ctx), ctx)
    assert built.node.kw["minItems"] == 3 and built.node.kw["maxItems"] == 3
    assert record_of(built, "minItems").technique == "values.bounds" and record_of(built, "maxItems").technique == "values.bounds"
    ctx = make_ctx(off("values.bounds"))
    built = array_node(rows, tuple_or_list(rows, ctx), ctx)
    assert "minItems" not in built.node.kw and "maxItems" not in built.node.kw
