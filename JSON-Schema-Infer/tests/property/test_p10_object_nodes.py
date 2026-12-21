"""Property 10: Object nodes match their classification (Requirements 4.2, 4.3, 4.4, 4.5, 4.6, 4.8, 4.9).

Collections are generated with planted Records and Maps, and the
Record-or-Map and Closed-or-Open-Record components are called directly on
the object view, under random states of the two Decision_Models (stubs that
sometimes say Map and sometimes close a Record) and of the MDL selection
Technique. Each child position is filled with the Naive_Merge subschema of
its view, as the walk fills it with an inferred one.

The classification itself is compared with a reference: the Decision_Model's
class where it decides, the lower recorded description length otherwise
(Record on a tie; open unless closed is strictly lower), the
Fallback_Behavior when neither is in effect, and open whenever
Document_Support, computed here from the documents, withholds the closed
candidate.

The same collections then go through ``StructureAnalyzer.analyze`` and
through the whole pipeline, under the same two Decision_Model states. The
Record, Map and closed-Record clauses are checked on the object node each of
them gives, against the decisions its own report records. Two more stubs
keep all objects at one Path and in one node: arrays are Lists, and Variants
merge (Properties 14, 11 and 12 cover the other outcomes).

A Map may hold a key Constraint under ``propertyNames``: it accepts every
key of every object at the Path, and a Record holds none.

The hybrid clause is read on the walk and on the whole run, over all the
collections; part of them hold fixed fields beside data-valued keys. Where
the report selects a partition, the fields under ``properties`` and the
other observed keys divide the keys with neither side empty, the recorded
description length of the partition is strictly below those of both pure
encodings, the Map part is one value schema under ``patternProperties`` or
``additionalProperties``, and a ``patternProperties`` Pattern matches every
Map key and no field. Only that form has a Closed-or-Open-Record entry,
and closed it refuses a key that is neither. Where no partition is
selected, or the Technique is off, no ``patternProperties`` is emitted.
"""

from __future__ import annotations

import dataclasses
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
import pytest
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.io.emit import SchemaEmitter
from jsinfer.learn.bundle import ModelBundle
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.structure.record_map import closed_or_open, map_node, record_node, record_or_map
from jsinfer.structure.analyzer import StructureAnalyzer
from tests.conftest import write_bundle
from tests.pipeline_runs import PATH_BY_PATH, run
from tests.strategies import object_collections

EVERY_TECHNIQUE = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
PROBABILITIES = st.sampled_from([None, (0.9, 0.1), (0.2, 0.8)])  # no model in effect, the first class, the second class


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p10")) / "bundle"))


class Model:
    def __init__(self, probabilities: tuple[float, float]) -> None:
        self.probabilities = probabilities

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


def entry_of(ctx: Any, kind: str) -> dict[str, Any] | None:
    found = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]
    assert len(found) <= 1
    return found[0] if found else None


def by_length(entry: dict[str, Any], preferred: str, other: str) -> str:
    """The reference of an MDL resolution between two outcomes: ``other`` only when strictly shorter."""
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    return other if other in scores and scores[other] < scores[preferred] else preferred


def object_node(document: Any) -> dict[str, Any]:
    """The one subschema of the elements that takes objects: the node of the Path itself, or a branch of its ``anyOf``."""
    items = document["items"]
    (found,) = [branch for branch in items.get("anyOf", [items]) if "object" in (branch["type"] if isinstance(branch["type"], list) else [branch["type"]])]
    return found


def check_emitted(node: dict[str, Any], decisions: list[dict[str, Any]], ctx: Any, objects: list[dict[str, Any]], keys: list[str], close_model: Any) -> str:
    """The Record, Map and closed-Record clauses on an emitted object node; returns the class the report gives it."""
    here = {entry["kind"]: entry for entry in decisions if entry["path"] == "$[*]"}
    kind = here["record_or_map"]["selected"] if keys else "record"
    compiled = ctx.validator.compile(node)
    assert all(ctx.validator.is_valid(compiled, value) for value in objects)
    split = here.get("record_map_partition")
    assert (split is not None) == (len(keys) >= 2)  # noqa: PLR2004
    if split is not None and split["selected"] != "no_partition":
        return check_partitioned(node, here, ctx, objects, keys)
    assert "patternProperties" not in node and ("propertyNames" not in node or kind == "map")
    if kind == "map":
        check_names(node, ctx, keys)
        assert isinstance(node["additionalProperties"], dict) and "properties" not in node and "required" not in node
        assert "closed_or_open_record" not in here
        return kind
    assert sorted(node.get("properties", {})) == keys
    closed = here["closed_or_open_record"]["selected"] == "closed"
    if close_model is not None and "withheld" not in here["closed_or_open_record"]["details"]:
        assert closed == (close_model[0] > close_model[1])  # the stub that closes a Record closes it, and the other does not
    assert node.get("additionalProperties") is (False if closed else None)
    for value in objects[:3]:
        assert ctx.validator.is_valid(compiled, {**value, "not-observed": 0}) == (not closed)
    return kind


def check_partitioned(node: dict[str, Any], here: dict[str, Any], ctx: Any, objects: list[dict[str, Any]], keys: list[str]) -> str:
    """The hybrid clause on the node of a Path whose keys the report says are partitioned."""
    split = here["record_map_partition"]
    fields = sorted(node["properties"])
    entries = [key for key in keys if key not in fields]
    assert fields and entries and set(fields) <= set(keys)
    # The partition's description length is strictly below both pure encodings, as the entry records them.
    assert split["method"] == "mdl" and split["details"]["replaces"] == here["record_or_map"]["selected"]
    scores = {candidate["outcome"]: candidate["score"] for candidate in split["candidates"]}
    assert scores[split["selected"]] < min(split["details"]["record_bits"], split["details"]["map_bits"]) == scores["no_partition"]
    assert node["required"] == [key for key in fields if all(key in value for value in objects)] and "propertyNames" not in node
    if "patternProperties" in node:
        ((pattern, below),) = node["patternProperties"].items()
        assert all(ctx.validator.matches_pattern(pattern, key) for key in entries) and not any(ctx.validator.matches_pattern(pattern, key) for key in fields)
        closed = here["closed_or_open_record"]["selected"] == "closed"
        assert node.get("additionalProperties") is (False if closed else None)
        assert not ctx.validator.matches_pattern(pattern, "not observed!")
        compiled = ctx.validator.compile(node)
        assert all(ctx.validator.is_valid(compiled, {**value, "not observed!": 0}) == (not closed) for value in objects[:3])
    else:
        below = node["additionalProperties"]
        assert "closed_or_open_record" not in here
    assert isinstance(below, dict)
    one = ctx.validator.compile(below)
    assert all(ctx.validator.is_valid(one, member) for value in objects for key, member in value.items() if key in entries)
    return "hybrid"


def check_names(node: dict[str, Any], ctx: Any, keys: list[str]) -> None:
    """The Map clause on key Constraints: a ``propertyNames`` Constraint accepts every key of every object at the Path."""
    if "propertyNames" in node:
        names = node["propertyNames"]
        assert len(names) == 1 and set(names) <= {"format", "pattern"}
        compiled = ctx.validator.compile(names)
        assert all(ctx.validator.is_valid(compiled, key) for key in keys), (names, keys)


# Feature: json-schema-inference, Property 10: Object nodes match their classification
@given(object_collections(), PROBABILITIES, PROBABILITIES, st.booleans())
def test_object_nodes_match_their_classification(
    bundle: ModelBundle, case: tuple[str, list[list[Any]]], map_model: tuple[float, float] | None, close_model: tuple[float, float] | None, mdl: bool
) -> None:  # fmt: skip
    planted, documents = case
    objects = [value for document in documents for value in document if isinstance(value, dict)]
    keys = sorted({key for value in objects for key in value})
    off = [technique for technique, held in (("decide.dm_record_map", map_model), ("decide.dm_closed_record", close_model)) if held is None]
    off += [] if mdl else ["decide.mdl", "structure.hybrid_record_map"]
    models = {f"dm.{kind}.synthetic": Model(held) for kind, held in (("record_or_map", map_model), ("closed_or_open_record", close_model)) if held}
    with mock.patch.object(registry, "TECHNIQUES", EVERY_TECHNIQUE):
        ctx = make_context(RunConfiguration.resolve({**PATH_BY_PATH, **{f"techniques.{technique}": False for technique in off}}), bundle, models=models)
        view = root_view(build_store(documents, 3), FlagSet()).elements()
        outcome = record_or_map(view, ctx)
        if outcome.is_record:
            closed = closed_or_open(view, outcome, ctx)
            built = record_node(view, outcome)
        else:
            closed, built = False, map_node(view, outcome, ctx)

    # The classification, against the reference.
    entry = entry_of(ctx, "record_or_map")
    assert outcome.keys == tuple(keys) and (keys or planted != "record")  # a planted Record holds a key
    if not keys:
        expected = "record"
        assert entry is None and outcome.decision is None
    elif map_model is not None:
        expected = "record" if map_model[0] > map_model[1] else "map"
        assert entry["method"] == "decision_model"
    elif mdl:
        expected = by_length(entry, "record", "map")
        assert entry["method"] == "mdl"
    else:
        expected = "record"
        assert entry["method"] == "fallback"
    assert outcome.kind == expected

    for slot in built.slots:
        slot.fill(naive_node(slot.view))
    node, document = built.node, node_to_document(built.node)
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in objects)
    assert "patternProperties" not in document and "required" not in document
    assert "propertyNames" not in document or not outcome.is_record

    if outcome.is_record:
        # `properties` lists exactly the observed keys, each inferred from the values of that key.
        assert sorted(document["properties"]) == keys
        for key in keys:
            held = [value[key] for value in objects if key in value]
            assert len(next(slot for slot in built.slots if slot.item == key).view) == len(held)
        # Closed or open, against the reference.
        entry = entry_of(ctx, "closed_or_open_record")
        in_documents = {key: sum(1 for document in documents if any(isinstance(value, dict) and key in value for value in document)) for key in keys}
        n_documents = sum(1 for document in documents if any(isinstance(value, dict) for value in document))
        withheld = n_documents < 2 or any(count < 2 for count in in_documents.values())  # noqa: PLR2004
        assert ("withheld" in entry["details"]) == withheld
        if withheld:
            expected_closed = False
            facts = entry["details"]["withheld"][0]["facts"]
            assert facts == {"documents": n_documents, "single_document_keys": [key for key in keys if in_documents[key] < 2]}  # noqa: PLR2004
            assert entry["method"] in ("mdl", "fallback") and (entry["method"] == "mdl") == mdl
        elif close_model is not None:
            expected_closed = close_model[0] > close_model[1]
            assert entry["method"] == "decision_model"
        elif mdl:
            expected_closed = by_length(entry, "open", "closed") == "closed"
        else:
            expected_closed = False
            assert entry["method"] == "fallback"
        assert closed is expected_closed is outcome.closed
        # A closed Record rejects an otherwise valid object with an added unknown key; an open one accepts it.
        unknown = "not-observed"
        assert unknown not in keys
        assert ("additionalProperties" in node.kw) == closed
        for value in objects[:3]:
            assert ctx.validator.is_valid(compiled, {**value, unknown: 0}) == (not closed)
        if closed:
            assert node.kw["additionalProperties"].boolean is False
    else:
        # A Map: one value schema for the values of all keys, and no `properties` or `required`.
        assert "properties" not in document and isinstance(document["additionalProperties"], dict)
        (slot,) = built.slots
        members = [member for value in objects for member in value.values()]
        assert slot.keyword == "additionalProperties" and len(slot.view) == len(members)
        assert entry_of(ctx, "closed_or_open_record") is None
        sizes = [len(value) for value in objects]
        assert document.get("minProperties", 0) <= min(sizes) and document.get("maxProperties", max(sizes)) >= max(sizes)
        check_names(document, ctx, keys)
    # Every Constraint of the node has its record, and the one inside `propertyNames` shares that of `propertyNames`.
    assert {constraint.keyword for constraint in built.records if constraint.nid == node.nid} == set(node.kw)
    inside = [record for constraint, record in built.records.items() if constraint.nid != node.nid]
    assert len(inside) == ("propertyNames" in node.kw) and all(record is built.records[next(c for c in built.records if c.keyword == "propertyNames")] for record in inside)

    # The walk and the whole run on the same documents.
    values = {**PATH_BY_PATH, **{f"techniques.{technique}": False for technique in off}}
    values |= {"model_bundle": str(bundle.directory), "workers": 1}
    whole = {**models, "dm.tuple_or_list.synthetic": Model((0.1, 0.9)), "dm.merge_or_split.synthetic": Model((0.9, 0.1))}
    ctx = make_context(RunConfiguration.resolve(values), bundle, models=whole)
    root = StructureAnalyzer().analyze(root_view(build_store(documents, 3), FlagSet()), ctx)
    walked = SchemaEmitter().layout(SchemaModel(root))[0]
    result = run(documents, values, whole).result
    classes = {
        check_emitted(object_node(walked), ctx.report.build()["decisions"], ctx, objects, keys, close_model),
        check_emitted(object_node(result.document), result.report["decisions"], ctx, objects, keys, close_model),
    }
    assert len(classes) == 1 and (map_model is None or not keys or classes <= {expected, "hybrid"})
    assert mdl or "hybrid" not in classes
    event(f"planted {planted}: {min(classes)}")
