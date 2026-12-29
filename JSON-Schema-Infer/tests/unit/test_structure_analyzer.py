"""The Structure_Analyzer walk: dispatch, objects, arrays, mixed types, parallel top-level Paths (tasks 25.2 to 25.4)."""

from __future__ import annotations

import dataclasses
import pickle
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, key_step
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.report import comparable_json
from jsinfer.core.schema_model import SchemaModel
from jsinfer.core.views import FlagSet, root_view
from jsinfer.core.workers import StageError
from jsinfer.decide.context import every_answer
from jsinfer.io.emit import SchemaEmitter
from jsinfer.pipeline.naive_merge import naive_merge
from jsinfer.structure import field_groups
from jsinfer.structure.analyzer import STAGE, StructureAnalyzer
from tests.conftest import write_bundle

MERGE, CLOSE, MAP, TUPLE, ENUM = (
    f"dm.{kind}.synthetic" for kind in ("merge_or_split", "closed_or_open_record", "record_or_map", "tuple_or_list", "closed_or_open_enum")
)


class Model:
    """A stub Decision_Model that always answers the same."""

    def __init__(self, first: float) -> None:
        self.first = first

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([[self.first, 1.0 - self.first]])


FIRST, SECOND = Model(0.9), Model(0.1)  # the first or the second class of `JUDGMENT_CLASSES`


@pytest.fixture
def implement(monkeypatch: pytest.MonkeyPatch) -> Any:
    """``implement(*ids)`` registers more Techniques as implemented, and so on by default."""

    def change(*ids: str) -> None:
        held = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) if id in ids else spec for id, spec in registry.TECHNIQUES.items()}
        monkeypatch.setattr(registry, "TECHNIQUES", held)

    return change


@pytest.fixture
def judged(make_ctx: Any, implement: Any) -> Any:
    """``judged(models, **settings)``: a context whose Judgment_Calls the given stub models decide."""
    implement(*(id for id in registry.TECHNIQUES if id.startswith("decide.dm_")))

    def build(models: dict[str, Model], **settings: Any) -> Any:
        return make_ctx(RunConfiguration.resolve({"workers": 1, **{name.replace("__", "."): value for name, value in settings.items()}}), models=models)

    return build


def one_worker(make_ctx: Any, **flags: Any) -> Any:
    return make_ctx(RunConfiguration.resolve({"workers": 1, **{name.replace("__", "."): value for name, value in flags.items()}}))


def infer(ctx: Any, documents: list[Any], flags: FlagSet | None = None) -> tuple[Any, dict[str, ProvenanceRecord]]:
    """The emitted document without `$schema`, and the records by pointer. Every document is checked against it."""
    model = StructureAnalyzer().infer(root_view(build_store(documents, 3), flags or ctx.flags), ctx)
    document, pointers = SchemaEmitter().layout(model)
    assert sorted(pointers) == sorted(model.provenance)  # one record per Constraint, and no other
    if flags is None:
        compiled = ctx.validator.compile(document)
        assert all(ctx.validator.is_valid(compiled, value) for value in documents)
    return {key: value for key, value in document.items() if key != "$schema"}, {pointers[c]: record for c, record in model.provenance.items()}


def decisions(ctx: Any, kind: str) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]


# --- 25.2 objects --------------------------------------------------------------------------------


def test_a_record_lists_its_keys_and_its_children_are_inferred(judged: Any) -> None:
    documents = [{"id": i, "name": f"n{i}", **({"more": {"deep": [i]}} if i % 2 else {})} for i in range(6)]
    ctx = judged({MAP: FIRST, CLOSE: SECOND, MERGE: FIRST, TUPLE: SECOND, ENUM: SECOND})
    document, records = infer(ctx, documents)
    assert document["type"] == "object" and "additionalProperties" not in document
    assert list(document["properties"]) == ["id", "more", "name"] and document["required"] == ["id", "name"]
    more = document["properties"]["more"]
    assert more["required"] == ["deep"] and more["properties"]["deep"]["items"]["type"] == "integer"
    assert records["/required/0"].technique == "baseline:required" and records["/properties"].details["judgment"] == "record"
    assert records["/properties/more/properties/deep/items"].support == Support(3, 3)


def test_a_map_has_one_value_schema_inferred_at_the_wildcard_step(judged: Any) -> None:
    ctx = judged({MAP: SECOND, CLOSE: SECOND, MERGE: SECOND, ENUM: SECOND})
    document, records = infer(ctx, [{f"k{i}{j}": i + j for j in range(3)} for i in range(6)])
    assert document["type"] == "object" and document["additionalProperties"]["type"] == "integer"
    assert "properties" not in document and "required" not in document
    assert records["/additionalProperties"].details["judgment"] == "map"
    assert records["/additionalProperties/type"].support == Support(18, 18)
    assert [entry["path"] for entry in decisions(ctx, "closed_or_open_enum")] == ["${*}"]
    assert decisions(ctx, "closed_or_open_record") == [] and decisions(ctx, "merge_or_split") == []


def test_objects_without_a_key_are_a_record_that_says_so(make_ctx: Any) -> None:
    ctx = one_worker(make_ctx)
    document, records = infer(ctx, [{}, {}])
    assert document["type"] == "object" and document["properties"] == {} and document["required"] == []
    assert records["/type"].details == {"record_or_map": "no keys were available to evaluate"}
    assert decisions(ctx, "record_or_map") == []


TWO_KINDS: list[Any] = [{"a": i, "b": f"s{i}"} if i % 2 else {"x": [i], "y": i / 4 + 0.1, "z": None} for i in range(12)]


def test_two_variants_kept_separate_are_two_branches(judged: Any) -> None:
    ctx = judged({MAP: FIRST, CLOSE: FIRST, MERGE: SECOND, TUPLE: SECOND, ENUM: SECOND})
    document, records = infer(ctx, TWO_KINDS)
    # Two closed Variants that require distinct fields: the Kernel finds them disjoint, so they stand under `oneOf` (5.5).
    assert list(document) == ["oneOf"]
    first, second = document["oneOf"]
    assert list(first["properties"]) == first["required"] == ["a", "b"] and list(second["properties"]) == second["required"] == ["x", "y", "z"]
    assert first["additionalProperties"] is False and second["additionalProperties"] is False
    assert [records[f"/oneOf/{i}"].details for i in (0, 1)] == [{"variant": 0}, {"variant": 1}]
    assert [records[f"/oneOf/{i}"].support for i in (0, 1)] == [Support(6, 12)] * 2
    assert records["/oneOf/0"].technique == "decide.dm_merge_split" and records["/oneOf/1/required/2"].support == Support(6, 6)


# --- 51.5 `oneOf` or `anyOf` over Variants -------------------------------------------------------

KINDS: list[Any] = [{"kind": "a", "x": i} if i % 2 else {"kind": "b", "y": i, "z": f"s{i}", "w": [i]} for i in range(12)]
SPLIT_OPEN = {MAP: FIRST, CLOSE: SECOND, MERGE: SECOND, TUPLE: SECOND}


def test_open_variants_that_fix_a_common_field_to_other_values_stand_under_one_of(judged: Any) -> None:
    document, records = infer(judged({**SPLIT_OPEN, ENUM: FIRST}), KINDS)
    assert list(document) == ["oneOf"] and all("additionalProperties" not in branch for branch in document["oneOf"])
    assert sorted(branch["properties"]["kind"]["const"] for branch in document["oneOf"]) == ["a", "b"]
    assert all("kind" in branch["required"] for branch in document["oneOf"])
    assert sorted(pointer for pointer in records if pointer.count("/") == 2) == ["/oneOf/0", "/oneOf/1"]


def test_two_open_variants_stand_under_any_of(judged: Any) -> None:
    document, records = infer(judged({**SPLIT_OPEN, ENUM: SECOND}), TWO_KINDS)
    assert list(document) == ["anyOf"] and [branch["required"] for branch in document["anyOf"]] == [["a", "b"], ["x", "y", "z"]]
    assert "/anyOf/0" in records and "/anyOf/1" in records


def test_variants_beside_other_types_stand_under_any_of(judged: Any) -> None:
    ctx = judged({MAP: FIRST, CLOSE: FIRST, MERGE: SECOND, TUPLE: SECOND, ENUM: SECOND})
    document, _ = infer(ctx, [*TWO_KINDS, "s", "t", "u"])
    assert list(document) == ["anyOf"] and [branch["type"] for branch in document["anyOf"]] == ["object", "object", "string"]
    assert all(branch["additionalProperties"] is False for branch in document["anyOf"][:2])  # disjoint, but the node is mixed


def test_variants_the_adapter_refuses_stand_under_any_of(judged: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.kernel import adapter

    def refuse(schema: Any) -> Any:
        raise adapter.KernelUnsupported("/anyOf/0", "schema")

    monkeypatch.setattr(adapter, "to_root", refuse)
    ctx = judged({MAP: FIRST, CLOSE: FIRST, MERGE: SECOND, TUPLE: SECOND, ENUM: SECOND})
    assert list(infer(ctx, TWO_KINDS)[0]) == ["anyOf"]


def test_two_merged_candidates_have_the_union_of_fields_and_types(judged: Any) -> None:
    documents = [{"id": i, "v": i, "p": 1, "q": 2} if i % 2 else {"id": i, "v": f"s{i}", "w": True, "x": None, "y": i} for i in range(40)]
    document, records = infer(judged({MAP: FIRST, CLOSE: SECOND, MERGE: FIRST, ENUM: SECOND}), documents)
    assert "anyOf" not in document and list(document["properties"]) == ["id", "p", "q", "v", "w", "x", "y"] and document["required"] == ["id", "v"]
    assert document["properties"]["v"]["type"] == ["integer", "string"]
    assert records["/properties"].details["merge_or_split"] == "merged"


def test_rules_are_mined_on_the_branch_after_its_children(make_ctx: Any, tmp_path: Path) -> None:
    bundle = write_bundle(tmp_path / "b", thresholds={"cooccur.min_support": {"value": 2}, "cooccur.min_confidence": {"value": 0.8}})
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1, "techniques.variants.bernoulli_mixture": False}), bundle)  # one Variant
    document, records = infer(ctx, [{"id": i, **({"street": f"s{i}", "zip": f"z{i}"} if i % 2 else {})} for i in range(40)])
    assert document["dependentRequired"] == {"street": ["zip"], "zip": ["street"]} and "/dependentRequired/zip" in records


RECORDS: list[Any] = [{"a": i, "b": f"s{i}"} for i in range(6)]


@pytest.mark.parametrize(("technique", "documents"), [
    ("groups.bmf", RECORDS),
])  # fmt: skip
def test_an_implemented_technique_without_its_step_is_not_skipped(make_ctx: Any, monkeypatch: pytest.MonkeyPatch, technique: str, documents: list[Any]) -> None:
    monkeypatch.delitem(field_groups.MINERS, technique)  # every Technique of the analyzer has its step now: one is taken away
    with pytest.raises(NotImplementedError, match=technique):
        infer(one_worker(make_ctx), documents)
    infer(one_worker(make_ctx, **{f"techniques__{technique.replace('.', '__')}": False}), documents)


# --- 25.3 arrays ---------------------------------------------------------------------------------


def test_a_list_has_one_element_schema(judged: Any) -> None:
    document, records = infer(judged({TUPLE: SECOND, ENUM: SECOND}), [[1, 2, 3], [4], []])
    assert document["type"] == "array" and document["items"]["type"] == "integer" and "prefixItems" not in document
    assert records["/items/type"].support == Support(4, 4) and records["/items"].details == {"judgment": "list"}


def test_a_tuple_position_with_only_flagged_elements_accepts_everything(judged: Any) -> None:
    documents = [[1, "a", True], [2, "b"], [3, "c"], [4, "d", False]]
    store, flags = build_store(documents, 3), FlagSet()
    elements = store.column((ELEM_STEP,))
    flags.flag_items((ELEM_STEP,), np.flatnonzero(elements.pos == 2).tolist())
    document, records = infer(judged({TUPLE: FIRST, ENUM: SECOND}), documents, flags)
    assert [entry.get("type") for entry in document["prefixItems"]] == ["integer", "string", None] and document["prefixItems"][2] == {}
    assert document["items"] is False
    assert records["/prefixItems"] == records["/items"] and records["/items"].details == {"judgment": "tuple"}


def test_empty_arrays_say_on_their_type_that_no_element_was_seen(make_ctx: Any) -> None:
    document, records = infer(one_worker(make_ctx), [[], []])
    assert "items" not in document and "prefixItems" not in document
    assert records["/type"].details == {"tuple_or_list": "no element was observed"}


# --- 25.4 mixed types ----------------------------------------------------------------------------


def test_with_one_object_branch_all_types_share_one_object(judged: Any) -> None:
    documents = [{"a": i} for i in range(4)] + [[i] for i in range(4)] + [f"s{i}" for i in range(4)] + [None]
    document, records = infer(judged({MAP: FIRST, CLOSE: FIRST, TUPLE: SECOND, ENUM: SECOND}), documents)
    assert document["type"] == ["null", "string", "array", "object"] and "anyOf" not in document
    assert document["properties"]["a"]["type"] == "integer" and document["items"]["type"] == "integer" and document["additionalProperties"] is False
    assert records["/type"].support == Support(13, 13) and records["/type"].technique == "baseline:type"


def test_the_facts_of_every_part_stay_on_the_shared_type(make_ctx: Any) -> None:
    _, records = infer(one_worker(make_ctx), [{}, []])
    assert records["/type"].details == {"record_or_map": "no keys were available to evaluate", "tuple_or_list": "no element was observed"}


def test_with_two_object_branches_the_remaining_types_are_one_branch_more(judged: Any) -> None:
    documents = [*TWO_KINDS, *([i] for i in range(3)), *(f"s{i}" for i in range(5))]
    document, records = infer(judged({MAP: FIRST, CLOSE: SECOND, MERGE: SECOND, TUPLE: SECOND, ENUM: SECOND}), documents)
    assert list(document) == ["anyOf"] and [branch["type"] for branch in document["anyOf"]] == ["object", "object", ["string", "array"]]
    assert [records[f"/anyOf/{i}"].support for i in range(3)] == [Support(6, 20), Support(6, 20), Support(8, 20)]
    rest, variant = records["/anyOf/2"], records["/anyOf/0"]
    assert rest.details == {"branch": "remaining_types", "types": ["string", "array"]}
    assert (rest.technique, rest.resolution, rest.confidence) == (variant.technique, variant.resolution, variant.confidence)


CODES: list[Any] = ["on", "off"] * 5


def test_a_closed_enum_beside_other_types_is_a_branch_of_its_own(judged: Any) -> None:
    models = {MAP: FIRST, CLOSE: SECOND, MERGE: SECOND, TUPLE: SECOND, ENUM: FIRST}
    document, records = infer(judged(models), [*CODES, *([[i]] for i in range(3)), *({"a": [i]} for i in range(3))])
    assert list(document) == ["anyOf"] and [branch["type"] for branch in document["anyOf"]] == ["string", ["array", "object"]]
    assert document["anyOf"][0]["enum"] == ["off", "on"]
    assert records["/anyOf/0"].details == {"branch": "closed_enum", "types": ["string"]}
    assert records["/anyOf/1"].details == {"branch": "remaining_types", "types": ["array", "object"]}
    assert records["/anyOf/0"].support == Support(10, 16) and records["/anyOf/1"].support == Support(6, 16)
    assert records["/anyOf/0"].technique == records["/anyOf/1"].technique == "decide.dm_closed_enum" == records["/anyOf/0/enum"].technique


def test_the_closed_enum_stands_between_the_variants_and_the_remaining_types(judged: Any) -> None:
    models = {MAP: FIRST, CLOSE: SECOND, MERGE: SECOND, TUPLE: SECOND, ENUM: FIRST}
    document, records = infer(judged(models), [*TWO_KINDS, *CODES, [1], [2]])
    assert [branch["type"] for branch in document["anyOf"]] == ["object", "object", "string", "array"]
    techniques = [records[f"/anyOf/{i}"].technique for i in range(4)]
    assert techniques == ["decide.dm_merge_split", "decide.dm_merge_split", "decide.dm_closed_enum", "decide.dm_merge_split"]


def test_a_closed_enum_alone_is_no_branch(judged: Any) -> None:
    document, _ = infer(judged({ENUM: FIRST}), CODES)
    assert document == {"type": "string", "enum": ["off", "on"]}


# --- 25.4 parallel work --------------------------------------------------------------------------

PATHS: list[Any] = [
    {"id": i, "when": f"2024-01-{i % 28 + 1:02d}", "kind": "ab"[i % 2], "tags": ["x", "y", "z"][: i % 4], "pos": [i + 0.5, f"p{i}"],
     "by": {f"k{i}{j}": {"n": j} for j in range(3)}, "mix": [i, "on", {"q": i}, [i]][i % 4]}
    for i in range(40)
]  # fmt: skip


def test_the_model_and_the_report_do_not_depend_on_the_worker_count(make_ctx: Any) -> None:
    found = []
    for workers in (1, 4):
        ctx = make_ctx(RunConfiguration.resolve({"workers": workers}))
        every_answer(ctx.in_effect, ctx.registry)  # as the pipeline does at the start of a run
        document, records = infer(ctx, PATHS)
        found.append((SchemaEmitter().dumps(document), records, comparable_json(ctx.report.build())))
    assert found[0] == found[1]
    assert len(found[0][2]["decisions"]) > 20 and found[0][2]["rejected"]


def test_nodes_made_in_other_processes_get_ids_of_this_one(make_ctx: Any) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"workers": 2}))
    model = StructureAnalyzer().infer(root_view(build_store(PATHS, 3), ctx.flags), ctx)
    ids = [node.nid for _, node in model.nodes()]
    assert len(set(ids)) == len(ids)


def test_stub_models_reach_the_worker_processes(judged: Any) -> None:
    models = {MAP: FIRST, CLOSE: FIRST, MERGE: FIRST, TUPLE: SECOND, ENUM: SECOND}
    bundle = judged(models).bundle
    again = pickle.loads(pickle.dumps(bundle))
    assert again.bundle_id == bundle.bundle_id and again.decision_model("record_or_map").first == 0.9


def test_an_engine_of_another_class_is_asked_in_this_process(make_ctx: Any) -> None:
    from jsinfer.decide.engine import DecisionEngine

    asked: list[str] = []

    class Recording(DecisionEngine):
        def resolve(self, dp: Any, *rest: Any) -> Any:
            asked.append(dp.kind)
            return super().resolve(dp, *rest)

    ctx = make_ctx(RunConfiguration.resolve({"workers": 4}))
    ctx.engine = Recording(ctx)
    infer(ctx, PATHS)
    assert len(asked) >= len(ctx.report.build()["decisions"]) > 20


def test_an_error_below_the_root_names_the_stage(make_ctx: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delitem(field_groups.MINERS, "groups.bmf")
    with pytest.raises(StageError) as caught:
        infer(one_worker(make_ctx), [[record] for record in RECORDS])
    assert caught.value.stage == STAGE and isinstance(caught.value.cause, NotImplementedError)


def test_without_any_technique_the_result_is_the_naive_merge(make_ctx: Any) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1, **{f"techniques.{id}": False for id in registry.TECHNIQUES}}))
    documents = [*PATHS, 1, None, "s", [], {}]
    assert SchemaModel(StructureAnalyzer().analyze(root_view(build_store(documents, 3), ctx.flags), ctx)) == naive_merge(documents)


def test_decisions_are_made_at_the_paths_of_the_walk(make_ctx: Any) -> None:
    ctx = one_worker(make_ctx)
    asked: list[Any] = []
    real = ctx.engine.resolve
    ctx.engine.resolve = lambda dp, *rest: asked.append(dp.path) or real(dp, *rest)
    infer(ctx, [{"m": {f"k{i}{j}": [j] for j in range(4)}} for i in range(12)])
    assert (key_step("m"), MAPVAL_STEP, ELEM_STEP) in asked
