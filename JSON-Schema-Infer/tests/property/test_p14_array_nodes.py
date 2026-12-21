"""Property 14: Array nodes match their classification (Requirements 7.2, 7.3, 7.4, 7.9).

Collections are generated with planted Tuples, Lists and Paths that hold
only empty arrays, spread over several documents so that Document_Support
does not withhold every Tuple. The Tuple-or-List component is called
directly on the array view; a stub Decision_Model forces each outcome in
turn, and in the remaining cases the description lengths or the
Fallback_Behavior decide. Each child position is filled with the
Naive_Merge subschema of its view, as the walk fills it with an inferred
one.

The classification is compared with a reference: List whenever
Document_Support, computed here from the documents, withholds the Tuple;
otherwise the Decision_Model's class, the lower recorded description length
(List on a tie), or List when neither is in effect.
"""

from __future__ import annotations

import dataclasses
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.learn.bundle import ModelBundle
from jsinfer.pipeline.naive_merge import naive_merge, naive_node
from jsinfer.structure.arrays import array_node, tuple_or_list
from tests.conftest import write_bundle
from tests.pipeline_runs import PATH_BY_PATH
from tests.strategies import array_collections

EVERY_TECHNIQUE = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
PROBABILITIES = st.sampled_from([None, (0.9, 0.1), (0.2, 0.8)])  # no model in effect, Tuple, List


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p14")) / "bundle"))


class Model:
    def __init__(self, probabilities: tuple[float, float]) -> None:
        self.probabilities = probabilities

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


# Feature: json-schema-inference, Property 14: Array nodes match their classification
@given(array_collections(), PROBABILITIES, st.booleans())
def test_array_nodes_match_their_classification(
    bundle: ModelBundle, case: tuple[str, list[list[Any]]], model: tuple[float, float] | None, mdl: bool
) -> None:  # fmt: skip
    planted, documents = case
    arrays = [value for document in documents for value in document if isinstance(value, list)]
    elements = [element for value in arrays for element in value]
    longest = max(len(value) for value in arrays)
    off = ([] if model is not None else ["decide.dm_tuple_list"]) + ([] if mdl else ["decide.mdl", "structure.hybrid_record_map"])
    models = {"dm.tuple_or_list.synthetic": Model(model)} if model else {}
    with mock.patch.object(registry, "TECHNIQUES", EVERY_TECHNIQUE):
        ctx = make_context(RunConfiguration.resolve({**PATH_BY_PATH, **{f"techniques.{technique}": False for technique in off}}), bundle, models=models)
        view = root_view(build_store(documents, 3), FlagSet()).elements()
        outcome = tuple_or_list(view, ctx)
        built = array_node(view, outcome, ctx)

    entries = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "tuple_or_list"]
    node = built.node
    if not elements:
        # Only empty arrays: no Judgment_Call, and neither keyword.
        assert planted != "tuple" or longest == 0
        assert outcome.kind == "empty" and entries == [] and "items" not in node.kw and "prefixItems" not in node.kw and built.slots == []
        assert built.records[next(c for c in built.records if c.keyword == "type")].details == {"tuple_or_list": "no element was observed"}
    else:
        (entry,) = entries
        reaching = sum(1 for document in documents if any(isinstance(value, list) and len(value) == longest for value in document))
        n_documents = sum(1 for document in documents if any(isinstance(value, list) for value in document))
        withheld = n_documents < 2 or reaching < 2  # noqa: PLR2004
        assert ("withheld" in entry["details"]) == withheld
        scores = {candidate["outcome"]: candidate.get("score") for candidate in entry["candidates"]}
        if withheld:
            expected = "list"
            assert entry["details"]["withheld"][0]["outcome"] == "tuple" and entry["details"]["withheld"][0]["facts"]["documents"] == n_documents
        elif model is not None:
            expected = "tuple" if model[0] > model[1] else "list"
            assert entry["method"] == "decision_model"
        elif mdl:
            expected = "tuple" if scores["tuple"] < scores["list"] else "list"
            assert entry["method"] == "mdl"
        else:
            expected = "list"
            assert entry["method"] == "fallback"
        assert outcome.kind == expected and outcome.length == longest
        if expected == "list":
            # One element schema, inferred from every element of every array, and no `prefixItems`.
            assert "prefixItems" not in node.kw
            (slot,) = built.slots
            assert slot.keyword == "items" and len(slot.view) == len(elements)
            assert SchemaModel(naive_node(slot.view)) == naive_merge(elements)
        else:
            # One schema per position up to the maximum length, each from the elements at that position; nothing after.
            assert len(node.kw["prefixItems"]) == longest and node.kw["items"].boolean is False
            assert [(slot.keyword, slot.item) for slot in built.slots] == [("prefixItems", position) for position in range(longest)]
            for slot in built.slots:
                at_position = [value[slot.item] for value in arrays if len(value) > slot.item]
                assert len(slot.view) == len(at_position) and SchemaModel(naive_node(slot.view)) == naive_merge(at_position)
            assert built.records[next(c for c in built.records if c.keyword == "items")] is built.records[next(c for c in built.records if c.keyword == "prefixItems")]

    for slot in built.slots:
        slot.fill(naive_node(slot.view))
    document = node_to_document(node)
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in arrays)
    if outcome.kind == "tuple":
        assert not ctx.validator.is_valid(compiled, [*max(arrays, key=len), None])  # one element past the prefix
    sizes = [len(value) for value in arrays]
    assert document.get("minItems", 0) <= min(sizes) and document.get("maxItems", max(sizes)) >= max(sizes)
    assert {constraint.keyword for constraint in built.records} == set(node.kw)
