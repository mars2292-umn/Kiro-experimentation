"""Shared_Definitions and recursion: hashes and sites, names, extraction, cross-Path merges, recursion, and the pass (tasks 46.1 to 46.6)."""

from __future__ import annotations

import json
import random
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import parse, render
from jsinfer.core.schema_model import ConstraintId, SchemaModel, definition_name, definition_ref, node_from_document, walk
from jsinfer.core.views import View, root_view
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.nodes import Definition
from jsinfer.structure.shared_defs import (
    DEFAULT_NAME,
    KIND,
    NOT_SHORTER,
    ONE_REFERENCE,
    RECURSION,
    SHARED_DEFS,
    SharedDefinitionPass,
    canonical_hash,
    definition_names,
    extract_equivalent,
    merge_sites,
    name_definitions,
    site_index,
)
from tests.unit.test_decide_engine import Model

N = 12


@pytest.fixture
def ctx_of(make_ctx):  # noqa: ANN001, ANN201
    """``ctx_of(*off, models=None, **settings)``: a context with the Techniques ``off`` disabled, one worker, and the given settings."""

    def build(*off: str, models: dict[str, Any] | None = None, **settings: Any) -> Any:
        config = RunConfiguration.resolve({"workers": 1, **{f"techniques.{name}": False for name in off}, **settings})
        return make_ctx(config, models=models)

    return build


def infer(documents: list[Any], ctx: Any) -> tuple[SchemaModel, View]:
    view = root_view(build_store(documents, 3), ctx.flags)
    return StructureAnalyzer().infer(view, ctx), view


def document(model: SchemaModel) -> dict[str, Any]:
    """The schema document of a model; fails unless every Constraint has exactly one record."""
    laid, pointers = SchemaEmitter().layout(model)
    SchemaEmitter().explanation(model, pointers)
    return laid


def valid(schema: Any, values: list[Any]) -> list[bool]:
    validator = Validator()
    compiled = validator.compile(schema, "2020-12")
    return [validator.is_valid(compiled, value) for value in values]


def references(schema: Any) -> list[str]:
    found = []
    if isinstance(schema, dict):
        found += [schema["$ref"]] if isinstance(schema.get("$ref"), str) else []
        for value in schema.values():
            found += references(value)
    elif isinstance(schema, list):
        for value in schema:
            found += references(value)
    return found


def entries(ctx: Any, kind: str, section: str = "decisions") -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()[section] if entry["kind"] == kind]


def address(i: int, *, attention: bool = False) -> dict[str, Any]:
    held = {"street": f"{i} Main St", "city": f"City{i}", "zip": f"{10000 + i}", "geo": {"lat": i * 1.5, "lon": i * 2.5}}
    if attention:
        held["attention"] = f"dept {i}"
    return held


def tree(depth: int, width: int = 2) -> dict[str, Any]:
    return {"text": "t", "replies": [tree(depth - 1, width) for _ in range(width)] if depth else []}


def chain(length: int) -> dict[str, Any] | None:
    node = None
    for value in range(length):
        node = {"value": value, "next": node}
    return node


def definition(sites: dict[str, int], body: Any = None) -> Definition:
    node = node_from_document(body if body is not None else {"type": "object", "properties": {}})
    return Definition(node, [], tuple((parse(path), count) for path, count in sites.items()), SHARED_DEFS, None)  # type: ignore[arg-type]


# --- 46.1 hashes and the index of sites ----------------------------------------------------------


def test_equal_subschemas_hash_equal_whatever_their_records() -> None:
    first = {"type": "object", "properties": {"a": {"type": "integer", "minimum": 0}, "b": {"type": "string"}}, "required": ["a", "b"]}
    second = {
        "required": ["b", "a"], "x-provenance": {"/type": {"technique": "baseline:type"}},
        "properties": {"b": {"type": ["string"]}, "a": {"minimum": 0, "type": "integer", "x-provenance": {"/minimum": {}}}}, "type": ["object"],
    }  # fmt: skip
    assert canonical_hash(node_from_document(first)) == canonical_hash(node_from_document(second))
    # A property that happens to be called `x-provenance` is part of the subschema.
    named = {**first, "properties": {**first["properties"], "x-provenance": {"type": "string"}}}
    assert canonical_hash(node_from_document(named)) != canonical_hash(node_from_document(first))


def test_subschemas_that_differ_in_one_required_entry_hash_apart() -> None:
    first = {"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "string"}}, "required": ["a", "b"]}
    assert canonical_hash(node_from_document(first)) != canonical_hash(node_from_document({**first, "required": ["a"]}))
    assert canonical_hash(node_from_document(first)) != canonical_hash(node_from_document({**first, "x-latent-type": "integer"}))


def nested(i: int) -> dict[str, Any]:
    return {"billing": address(i), "shipping": address(i), "origin": {"lat": i * 1.5, "lon": i * 2.5}, "n": i}


def test_the_index_lists_each_subschema_with_its_sites_in_canonical_order(ctx_of) -> None:
    ctx = ctx_of()
    model, _ = infer([nested(i) for i in range(N)], ctx)
    index = site_index(model)
    assert list(index) == sorted(index, key=lambda digest: (-len(index[digest]), digest))
    for digest, sites in index.items():
        assert [(site.path, site.pointer) for site in sites] == sorted((site.path, site.pointer) for site in sites)
        for site in sites:
            assert canonical_hash(site.node) == digest and len(site.node.kw) >= 2 and model.resolve(site.pointer) is site.node
            assert site.count == len(site.view) == N and site.view.path == site.path
    by_paths = {tuple(render(site.path) for site in sites) for sites in index.values()}
    assert ("$.billing", "$.shipping") in by_paths and ("$.billing.geo", "$.origin", "$.shipping.geo") in by_paths
    # At most `most` sites of a candidate are kept, the first in Path order.
    assert ("$.billing.geo", "$.origin") in {tuple(render(site.path) for site in sites) for sites in site_index(model, most=2).values()}
    # Every node the walk inferred from a view holds the view and the entries its analysis recorded; the root's hold all.
    root = model.sites[model.root.nid]
    assert root.entries == (tuple(0 for _ in ctx.report.mark()), ctx.report.mark())
    inner = model.sites[model.root.kw["properties"]["billing"].nid]
    assert all(low <= a <= b <= high for low, a, b, high in zip(root.entries[0], *inner.entries, root.entries[1], strict=True))


def test_the_index_does_not_depend_on_document_order(ctx_of) -> None:
    documents = [nested(i) for i in range(N)]
    shuffled = list(documents)
    random.Random(7).shuffle(shuffled)

    def listed(given: list[Any]) -> list[tuple[str, list[tuple[str, int]]]]:
        index = site_index(infer(given, ctx_of())[0])
        return [(digest, [(render(site.path), site.count) for site in sites]) for digest, sites in index.items()]

    assert listed(documents) == listed(shuffled)


# --- 46.2 names ----------------------------------------------------------------------------------


def test_a_definition_is_named_after_the_key_with_the_most_observations() -> None:
    assert definition_names([definition({"$.billing": 5, "$.orders[*].shipping": 4, "$.shipping": 3})]) == ["shipping"]
    # The key of an Observation is the last object-key step of its Path, whatever follows it.
    assert definition_names([definition({"$.items[*]": 9, "$.extra": 2})]) == ["items"]


def test_keys_of_equal_count_give_the_smallest() -> None:
    assert definition_names([definition({"$.shipping": 5, "$.billing": 5})]) == ["billing"]


def test_paths_without_an_object_key_give_the_default_name() -> None:
    assert definition_names([definition({"$": 3, "$[*]": 8})]) == [DEFAULT_NAME] == ["def"]
    # Two of them collide like any other name.
    assert definition_names([definition({"$": 3}), definition({"$[*]": 8})]) == ["def2", "def"]


def test_a_three_way_collision_is_resolved_by_observations_then_by_the_subschemas() -> None:
    small, large = {"type": "object", "properties": {"a": {}}}, {"type": "object", "properties": {"b": {}}}
    defs = [definition({"$.address": 5}, large), definition({"$.x.address": 9}), definition({"$.y.address": 5}, small)]
    assert definition_names(defs) == ["address3", "address", "address2"]
    assert definition_names(defs[::-1]) == ["address2", "address", "address3"]
    # A suffixed name that is another definition's own name is passed over.
    assert definition_names([*defs, definition({"$.address2": 1})]) == ["address4", "address", "address3", "address2"]


def test_a_key_with_a_slash_and_a_tilde_is_one_escaped_token(ctx_of) -> None:
    assert definition_ref("a/b~c") == "#/$defs/a~1b~0c" and definition_name("#/$defs/a~1b~0c") == "a/b~c"
    assert definition_ref("") == "#/$defs/" and definition_name("#/$defs/") == ""
    assert definition_ref("é x") == "#/$defs/%C3%A9%20x" and definition_name("#/$defs/%C3%A9%20x") == "é x"
    assert [definition_name(other) for other in ("#", "#/$defs", "#/$defs/a/b", "#/properties/a", "#/$defs/a~2", 3)] == [None] * 6
    ctx = ctx_of()
    documents = [{"a/b~c": address(i), "z": [address(i)]} for i in range(N)]
    model, view = infer(documents, ctx)
    assert extract_equivalent(model, view, ctx) >= 1 and "a/b~c" in name_definitions(model).values()
    schema = document(model)
    assert schema["properties"]["a/b~c"] == {"$ref": "#/$defs/a~1b~0c"} == schema["properties"]["z"]["items"]
    assert all(valid(schema, documents)) and valid(schema, [{"a/b~c": {"street": 1}, "z": []}]) == [False]


# --- 46.3 equivalence extraction -----------------------------------------------------------------


def test_an_address_at_two_paths_is_extracted(ctx_of) -> None:
    ctx = ctx_of()
    documents = [{"billing": address(i), "shipping": address(i), "n": i} for i in range(N)]
    model, view = infer(documents, ctx)
    inline = document(model)
    assert merge_sites(model, ctx) == 0, "structurally equivalent subschemas are not merged"
    assert extract_equivalent(model, view, ctx) == 1
    name_definitions(model)
    schema = document(model)
    assert schema["properties"]["billing"] == schema["properties"]["shipping"] == {"$ref": "#/$defs/billing"} and list(schema["$defs"]) == ["billing"]
    assert set(schema["$defs"]["billing"]["properties"]) == {"street", "city", "zip", "geo"}
    assert all(definition_name(ref) in schema["$defs"] for ref in references(schema))
    assert "#/$defs/billing" not in references(schema["$defs"]["billing"]), "a definition that is not recursive does not refer to itself"
    assert all(valid(schema, documents)) and valid(schema, [{**documents[0], "shipping": {}}]) == valid(inline, [{**documents[0], "shipping": {}}]) == [False]
    entry = next(entry for entry in entries(ctx, KIND) if entry["details"]["site_paths"] == ["$.billing", "$.shipping"])
    assert (entry["path"], entry["method"], entry["selected"]) == ("$.billing", "mdl", "extracted")
    scores = {candidate["outcome"]: candidate for candidate in entry["candidates"]}
    assert scores["extracted"]["score"] < scores["inline"]["score"] and scores["extracted"]["data_bits"] == scores["inline"]["data_bits"]
    # Each `$ref` carries the extraction decision with the instances of its own site.
    held = model.definitions["billing"]
    assert sorted(render(path) for path, _ in held.sites) == ["$.billing", "$.shipping"] and held.origin == SHARED_DEFS
    for reference in held.references:
        record = next(record for constraint, record in model.provenance.items() if constraint.nid == reference.node.nid)
        assert (record.technique, record.support.consistent, record.support.total) == (SHARED_DEFS, N, N)


def test_a_small_subschema_stays_inline_and_is_recorded_as_rejected(ctx_of) -> None:
    ctx = ctx_of()
    documents = [{"a": i, "b": i} for i in range(N)]
    model, view = infer(documents, ctx)
    before = document(model)
    assert before["properties"]["a"] == before["properties"]["b"] and len(before["properties"]["a"]) >= 2
    assert extract_equivalent(model, view, ctx) == 0 and name_definitions(model) == {}
    assert document(model) == before and "$defs" not in before
    (entry,) = entries(ctx, KIND)
    assert (entry["path"], entry["method"], entry["selected"]) == ("$.a", "mdl", "inline")
    (rejected,) = entries(ctx, KIND, "rejected")
    assert rejected["path"] == "$.a" and rejected["reason"] == NOT_SHORTER
    assert rejected["details"]["site_paths"] == ["$.a", "$.b"] and rejected["details"]["inline_bits"] <= rejected["details"]["extracted_bits"]
    assert {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]} == {
        "inline": rejected["details"]["inline_bits"], "extracted": rejected["details"]["extracted_bits"],
    }  # fmt: skip


def test_three_sites_refer_to_one_definition(ctx_of) -> None:
    documents = [{"billing": address(i), "shipping": address(i), "origin": address(i)} for i in range(N)]
    ctx = ctx_of()
    model, view = infer(documents, ctx)
    extract_equivalent(model, view, ctx)
    name_definitions(model)
    schema = document(model)
    assert schema["properties"] == dict.fromkeys(("billing", "origin", "shipping"), {"$ref": "#/$defs/billing"})
    assert len(model.definitions["billing"].sites) == 3 and all(valid(schema, documents))
    # A round replaces at most `shared_defs.max_sites` sites of a candidate, the first in Path order; later rounds
    # find the definition's body beside the sites that are left, and they come to refer to it too.
    for rounds, left in ((1, True), (32, False)):
        ctx = ctx_of(**{"shared_defs.max_sites": 2, "shared_defs.max_rounds": rounds})
        model, view = infer(documents, ctx)
        assert extract_equivalent(model, view, ctx) == 1
        name_definitions(model)
        schema = document(model)
        assert schema["properties"]["billing"] == schema["properties"]["origin"] == {"$ref": "#/$defs/billing"}
        assert ("$ref" not in schema["properties"]["shipping"]) == left and all(valid(schema, documents))
        assert len(model.definitions["billing"].sites) == (2 if left else 3)


def test_a_definition_holds_a_reference_to_another(ctx_of) -> None:
    ctx = ctx_of()
    documents = [nested(i) for i in range(N)]
    model, view = infer(documents, ctx)
    assert extract_equivalent(model, view, ctx) == 2
    assert sorted(name_definitions(model).values()) == ["billing", "geo"]
    schema = document(model)
    # `lon`, a number with two bounds at three Paths, was extracted first and then stood in the one `geo` that is left:
    # with one reference it is inline again, and the report says so.
    assert schema["$defs"]["geo"]["properties"]["lon"]["type"] == "number" and len(schema["$defs"]["geo"]["properties"]["lon"]) == 3
    once = [entry for entry in entries(ctx, KIND, "rejected") if entry["reason"] == ONE_REFERENCE]
    assert [entry["details"]["site_paths"] for entry in once] == [["$.billing.geo.lon", "$.origin.lon", "$.shipping.geo.lon"]]
    assert sorted(entry["details"]["site_paths"][0] for entry in entries(ctx, KIND) if entry["selected"] == "extracted") == ["$.billing", "$.billing.geo"]
    assert sorted(schema["$defs"]) == ["billing", "geo"]
    assert schema["$defs"]["billing"]["properties"]["geo"] == schema["properties"]["origin"] == {"$ref": "#/$defs/geo"}
    assert schema["properties"]["billing"] == schema["properties"]["shipping"] == {"$ref": "#/$defs/billing"}
    assert "$defs" not in schema["$defs"]["billing"] and all(valid(schema, documents))
    adapter.to_root(schema)  # in the Kernel_Fragment, and Guarded


def test_nothing_is_extracted_while_the_technique_is_disabled(ctx_of) -> None:
    for ctx in (ctx_of(SHARED_DEFS, RECURSION), ctx_of(SHARED_DEFS)):
        documents = [nested(i) for i in range(N)]
        model, view = infer(documents, ctx)
        before = json.dumps(document(model))
        assert extract_equivalent(model, view, ctx) == 0 and merge_sites(model, ctx) == 0 and name_definitions(model) == {}
        assert json.dumps(document(model)) == before and "$defs" not in before
        assert entries(ctx, KIND) == [] and entries(ctx, KIND, "rejected") == []


# --- 46.4 cross-Path merges ----------------------------------------------------------------------


def near(i: int) -> dict[str, Any]:
    return {"billing": address(i), "shipping": address(i + 3, attention=i % 2 == 0)}


def test_billing_and_shipping_with_one_differing_optional_field_are_merged(ctx_of) -> None:
    ctx = ctx_of()
    documents = [near(i) for i in range(N)]
    model, view = infer(documents, ctx)
    assert "attention" not in document(model)["properties"]["billing"]["properties"]
    assert merge_sites(model, ctx) >= 1
    assert extract_equivalent(model, view, ctx) == 0
    assert list(name_definitions(model).values()) == ["billing"], "the definition of the two `geo` objects, merged first, is pruned"
    schema = document(model)
    assert schema["properties"] == {"billing": {"$ref": "#/$defs/billing"}, "shipping": {"$ref": "#/$defs/billing"}}
    merged = schema["$defs"]["billing"]
    assert set(merged["properties"]) == {"street", "city", "zip", "geo", "attention"} and "attention" not in merged["required"]
    assert all(valid(schema, documents)) and valid(schema, [{"billing": address(1, attention=True), "shipping": address(2)}]) == [True]
    judged = [entry for entry in entries(ctx, "merge_or_split") if entry.get("details", {}).get("site_paths") == ["$.billing", "$.shipping"]]
    assert [(entry["path"], entry["selected"], entry["details"]["origin"]) for entry in judged] == [("$.billing", "merged", SHARED_DEFS)]
    grouped = [entry for entry in entries(ctx, "variant_grouping") if entry.get("details", {}).get("site_paths") == ["$.billing", "$.shipping"]]
    assert [(entry["method"], entry["selected"], entry["candidates"]) for entry in grouped] == [
        ("priority", SHARED_DEFS, [{"technique": SHARED_DEFS, "outcome": SHARED_DEFS}])
    ]
    # The definition was inferred from the objects of both Paths, and each `$ref` counts its own.
    held = model.definitions["billing"]
    assert sorted((render(path), count) for path, count in held.sites) == [("$.billing", N), ("$.shipping", N)]
    assert len(model.sites[held.body.nid].view) == 2 * N and [reference.count for reference in held.references] == [N, N]


def test_three_near_duplicates_end_as_one_definition(ctx_of) -> None:
    ctx = ctx_of()
    documents = [{"billing": address(i), "shipping": address(i + 3), "origin": address(i + 5, attention=True)} for i in range(N)]
    model, _ = infer(documents, ctx)
    merge_sites(model, ctx)
    name_definitions(model)
    schema = document(model)
    (name,) = schema["$defs"]
    assert schema["properties"] == dict.fromkeys(("billing", "origin", "shipping"), {"$ref": definition_ref(name)})
    assert len(model.definitions[name].sites) == 3 and all(valid(schema, documents))


@pytest.mark.parametrize("how", ["decision_model", "fallback"])
def test_a_split_outcome_leaves_the_sites_inline(ctx_of, how: str) -> None:
    # The Decision_Model says split; or neither it nor description-length selection is in effect, and the Fallback_Behavior is split.
    ctx = ctx_of(models={"dm.merge_or_split.synthetic": Model(0.1, 0.9)}) if how == "decision_model" else ctx_of("decide.mdl", "structure.hybrid_record_map")
    documents = [near(i) for i in range(N)]
    model, _ = infer(documents, ctx)
    before = document(model)
    assert merge_sites(model, ctx) == 0 and name_definitions(model) == {} and document(model) == before and "$defs" not in before
    judged = [entry for entry in entries(ctx, "merge_or_split") if entry.get("details", {}).get("origin") == SHARED_DEFS]
    assert {tuple(entry["details"]["site_paths"]) for entry in judged} >= {("$.billing", "$.shipping"), ("$.billing.geo", "$.shipping.geo")}
    assert {(entry["method"], entry["selected"]) for entry in judged} == {(how, "split")}


def test_the_merges_of_a_model_are_limited(ctx_of) -> None:
    ctx = ctx_of(**{"shared_defs.max_merges": 1})
    documents = [near(i) for i in range(N)]
    model, _ = infer(documents, ctx)
    assert merge_sites(model, ctx) == 1
    name_definitions(model)
    schema = document(model)
    # The pair with the greatest overlap of names is taken first: the two `geo` objects, whose names are the same.
    assert list(schema["$defs"]) == ["geo"] and "$ref" not in schema["properties"]["billing"]
    assert schema["properties"]["billing"]["properties"]["geo"] == schema["properties"]["shipping"]["properties"]["geo"] == {"$ref": "#/$defs/geo"}
    assert all(valid(schema, documents))


# --- 46.5 recursion ------------------------------------------------------------------------------


def test_a_comment_tree_is_one_definition_that_refers_to_itself(ctx_of) -> None:
    ctx = ctx_of()
    documents = [{"id": i, "post": tree(2)} for i in range(6)]
    model, _ = infer(documents, ctx)
    assert name_definitions(model) == {"def-1": "replies"}
    schema = document(model)
    assert schema["properties"]["post"] == {"$ref": "#/$defs/replies"}
    body = schema["$defs"]["replies"]
    assert body["properties"]["replies"]["items"] == {"$ref": "#/$defs/replies"} and references(schema).count("#/$defs/replies") == 2
    adapter.to_root(schema)  # the self-reference stands below `items`: the schema is Guarded
    # Trees nested deeper than any observed one validate; a tree with a wrong node at any depth does not.
    assert valid(schema, [{"id": 0, "post": tree(depth)} for depth in (0, 3, 6)]) == [True] * 3
    broken = tree(4)
    broken["replies"][1]["replies"][0]["replies"][1]["text"] = 5
    assert all(valid(schema, documents)) and valid(schema, [{"id": 0, "post": broken}]) == [False]
    held = model.definitions["replies"]
    assert held.origin == RECURSION and [(render(path), count) for path, count in held.sites] == [("$.post", 6), ("$.post.replies[*]", 6 * 6)]
    assert [(render(reference.path), reference.count) for reference in held.references] == [("$.post", 6), ("$.post.replies[*]", 36)]
    judged = [entry for entry in entries(ctx, "merge_or_split") if entry.get("details", {}).get("origin") == RECURSION]
    assert [(entry["path"], entry["selected"], entry["details"]["site_paths"]) for entry in judged] == [("$.post", "merged", ["$.post", "$.post.replies[*]"])]


def test_a_linked_list_refers_to_itself_beside_null(ctx_of) -> None:
    ctx = ctx_of()
    documents = [{"head": chain(3 + i % 2)} for i in range(8)]
    model, _ = infer(documents, ctx)
    assert name_definitions(model) == {"def-1": "next"}
    schema = document(model)
    assert schema["properties"]["head"] == {"$ref": "#/$defs/next"}
    assert schema["$defs"]["next"]["properties"]["next"]["anyOf"] == [{"$ref": "#/$defs/next"}, {"type": "null"}]
    adapter.to_root(schema)
    longer: Any = None
    for value in range(40):
        longer = {"value": value % 3, "next": longer}
    assert all(valid(schema, documents)) and valid(schema, [{"head": longer}, {"head": {"value": 1, "next": {"value": 2}}}]) == [True, False]
    # The branches of the `anyOf` carry the decision that merged the levels, each with the values it describes.
    node = model.root.kw["$defs"]["next"].kw["properties"]["next"]
    records = {constraint.item: record for constraint, record in model.provenance.items() if constraint.nid == node.nid}
    assert {item: (record.details["branch"], record.support.consistent) for item, record in records.items()} == {
        0: ("recursion", 20), 1: ("remaining_types", 8),
    }  # fmt: skip


def test_a_recursion_at_the_root_leaves_the_root_a_reference(ctx_of) -> None:
    ctx = ctx_of()
    documents = [tree(2) for _ in range(5)]
    model, _ = infer(documents, ctx)
    name_definitions(model)
    schema = document(model)
    assert {keyword: schema[keyword] for keyword in schema if keyword not in ("$schema", "$defs")} == {"$ref": "#/$defs/replies"}
    assert list(schema["$defs"]) == ["replies"] and references(schema) == ["#/$defs/replies"] * 2 and "#" not in references(schema)
    adapter.to_root(schema)
    assert all(valid(schema, documents)) and valid(schema, [tree(5), {"text": "t"}, tree(1) | {"more": 1}]) == [True, False, False]
    # The MDL_Scorer reads a root that is a reference as the definition it names.
    scored = ctx.scorer.score(model.root, root_view(build_store(documents, 3), ctx.flags), root=model.root)
    assert scored.n_rejected == 0 and scored.n_scored == 5


def test_a_tree_through_two_properties_is_one_definition(ctx_of) -> None:
    def binary(depth: int) -> dict[str, Any] | None:
        return {"key": depth, "left": binary(depth - 1), "right": binary(depth - 1)} if depth else None

    ctx = ctx_of()
    documents = [{"root": binary(3)} for _ in range(4)]
    model, _ = infer(documents, ctx)
    name_definitions(model)
    schema = document(model)
    (name,) = schema["$defs"]
    assert name == "left", "as many nodes are reached through either property: the smaller key"
    for side in ("left", "right"):
        assert {"$ref": "#/$defs/left"} in schema["$defs"][name]["properties"][side]["anyOf"]
    assert all(valid(schema, documents)) and valid(schema, [{"root": binary(6)}]) == [True]


def test_the_model_is_the_same_for_every_worker_count(ctx_of) -> None:
    documents = [{"id": i, "post": tree(2), "head": chain(3 + i % 2), "tags": ["a", "b"]} for i in range(8)]
    seen = []
    for workers in (1, 2):
        ctx = ctx_of(workers=workers)
        model, view = infer(documents, ctx)
        merge_sites(model, ctx)
        extract_equivalent(model, view, ctx)
        name_definitions(model)
        laid, pointers = SchemaEmitter().layout(model)
        report = ctx.report.build()
        seen.append((laid, SchemaEmitter().explanation(model, pointers), report["decisions"], report["rejected"]))
        assert sorted(laid["$defs"]) == ["next", "replies"] and all(valid(laid, documents))
        # The entries each node holds are the ones recorded at or below its Path.
        for _, node in walk(model.root):
            held = model.sites.get(node.nid)
            if held is not None and held.entries is not None:
                first, last = held.entries
                assert all(0 <= low <= high <= top for low, high, top in zip(first, last, ctx.report.mark(), strict=True))
    assert seen[0] == seen[1]


@pytest.mark.parametrize("how", ["disabled", "fallback"])
def test_without_recursion_detection_each_level_is_inline(ctx_of, how: str) -> None:
    # Disabled; or enabled while neither the Merge-or-Split Decision_Model nor description-length selection is in effect.
    ctx = ctx_of(RECURSION) if how == "disabled" else ctx_of("decide.mdl", "structure.hybrid_record_map")
    documents = [{"post": tree(2)} for _ in range(6)]
    model, _ = infer(documents, ctx)
    assert name_definitions(model) == {} and model.definitions == {}
    schema = document(model)
    assert "$defs" not in schema and references(schema) == []
    level = schema["properties"]["post"]
    for _ in range(2):
        level = level["properties"]["replies"]["items"]
    assert level["properties"]["replies"]["maxItems"] == 0, "the deepest observed level is emitted as it was observed"
    assert all(valid(schema, documents)) and valid(schema, [{"post": tree(3)}]) == [False]
    judged = [entry for entry in entries(ctx, "merge_or_split") if entry.get("details", {}).get("origin") == RECURSION]
    assert [entry["selected"] for entry in judged] == (["split"] * len(judged) if how == "fallback" else [])
    assert (len(judged) > 0) == (how == "fallback")


# --- 46.6 the pass ------------------------------------------------------------------------------------


def shop(i: int) -> dict[str, Any]:
    """Two addresses with the same values over the collection, in other documents, and a comment tree."""
    return {"billing": address(i), "shipping": address((i + 5) % N), "origin": address(i)["geo"], "comments": [tree(i % 3)], "n": i}


def passed(documents: list[Any], ctx: Any) -> tuple[SchemaModel, dict[str, Any]]:
    model, _ = infer(documents, ctx)
    assert SharedDefinitionPass().run(model, model.sites, ctx) is model
    return model, document(model)


def test_the_pass_extracts_names_and_lists_the_sites_as_pointers(ctx_of) -> None:
    ctx = ctx_of()
    documents = [shop(i) for i in range(N)]
    model, schema = passed(documents, ctx)
    assert sorted(schema["$defs"]) == ["billing", "geo", "replies"] and sorted(model.definitions) == ["billing", "geo", "replies"]
    assert schema["properties"]["billing"] == schema["properties"]["shipping"] == {"$ref": "#/$defs/billing"}
    assert all(valid(schema, documents))
    adapter.to_root(schema)
    entry, inner = sorted((entry for entry in entries(ctx, KIND) if entry["selected"] == "extracted"), key=lambda entry: entry["path"])
    assert inner["details"]["sites"] == ["/$defs/billing/properties/geo", "/properties/origin"] and inner["details"]["definition"] == "geo"
    details = entry["details"]
    assert (entry["path"], details["definition"]) == ("$.billing", "billing")
    assert (details["sites"], details["site_paths"]) == (["/properties/billing", "/properties/shipping"], ["$.billing", "$.shipping"])
    assert all(model.resolve(site).kw == {"$ref": definition_ref("billing")} for site in details["sites"])
    # Each `$ref` carries the decision with the instances of its own site, and no record is left without its Constraint.
    for site in details["sites"]:
        record = model.provenance[ConstraintId(model.resolve(site).nid, "$ref")]
        assert (record.technique, record.support.consistent, record.support.total) == (SHARED_DEFS, N, N)
        assert record.resolution is not None and record.resolution.selected == "extracted"
    assert sorted(model.provenance) == model.constraints()


def test_a_definition_is_inferred_again_from_the_union_of_its_sites(ctx_of) -> None:
    ctx = ctx_of()
    model, schema = passed([shop(i) for i in range(N)], ctx)
    body = model.resolve("/$defs/billing")
    # The decisions of the body stand on the objects of both sites, and so do the entries of the report at its Path.
    closed = model.provenance[ConstraintId(body.nid, "additionalProperties")]
    assert closed.resolution is not None and closed.resolution.selected == "closed"
    (entry,) = [entry for entry in entries(ctx, "closed_or_open_record") if entry["path"] == "$.billing"]
    assert {candidate["n_scored"] for candidate in entry["candidates"]} == {2 * N}
    # The body is what the union gives: each city stands twice in it, so the cities are a Closed_Enum, which one site alone does not give.
    (judged,) = [entry for entry in entries(ctx, "closed_or_open_enum") if entry["path"] == "$.billing.city"]
    assert judged["selected"] == "closed" and len(schema["$defs"]["billing"]["properties"]["city"]["enum"]) == N
    alone, _ = infer([{"billing": address(i)} for i in range(N)], ctx_of())
    assert "enum" not in document(alone)["properties"]["billing"]["properties"]["city"]
    # The reference the body held to another definition stands where it stood.
    assert schema["$defs"]["billing"]["properties"]["geo"] == schema["properties"]["origin"] == {"$ref": "#/$defs/geo"}
    assert all(valid(schema, [shop(i) for i in range(N)]))


def test_replacing_a_site_removes_exactly_its_entries(ctx_of) -> None:
    def keyed(ctx: Any) -> list[tuple[str, str, str]]:
        report = ctx.report.build()
        return sorted((section, entry["kind"], entry["path"]) for section in ("decisions", "rejected") for entry in report[section])

    def below(held: list[tuple[str, str, str]], path: str) -> list[tuple[str, str, str]]:
        return [entry for entry in held if entry[2] == path or entry[2].startswith(path + ".")]

    both, one, joined = ctx_of(), ctx_of(), ctx_of()
    passed([shop(i) for i in range(N)], both)
    passed([{key: value for key, value in shop(i).items() if key != "shipping"} for i in range(N)], one)
    passed([{"billing": shop(i)[key]} for key in ("billing", "shipping") for i in range(N)], joined)
    with_two, with_one = keyed(both), keyed(one)
    # Nothing is left at the site that was replaced. The first site holds the entries of the one inference of the body,
    # which are those of a Path that holds the objects of both sites.
    assert below(with_two, "$.shipping") == []
    own = [entry for entry in below(with_two, "$.billing") if entry[1] != KIND]
    assert own == [entry for entry in below(keyed(joined), "$.billing") if entry[1] != KIND] and own != below(with_one, "$.billing")
    # What the run recorded elsewhere is what it records without the second site.
    elsewhere = [entry for entry in with_two if not below([entry], "$.billing") and entry[1] != KIND]
    assert elsewhere == [entry for entry in with_one if not below([entry], "$.billing") and entry[1] != KIND]


def test_the_pass_leaves_a_model_alone_while_both_techniques_are_disabled(ctx_of) -> None:
    ctx = ctx_of(SHARED_DEFS, RECURSION)
    model, _ = infer([shop(i) for i in range(N)], ctx)
    before, entries_before = document(model), ctx.report.build()
    assert SharedDefinitionPass().run(model, model.sites, ctx) is model
    assert document(model) == before and "$defs" not in before and ctx.report.build() == entries_before and model.definitions == {}


def test_a_definition_of_arrays_and_objects_beside_a_closed_enum_keeps_its_array_part(empty_bundle: Any) -> None:
    # At such a Path the arrays and the objects share one schema object, the node of the Record branch. It was
    # listed with the objects alone, so the definition inferred again from its two sites was an object schema, and
    # the soundness check then put the observed arrays, literally, into the enum of the scalars.
    from jsinfer.pipeline.infer import ValueSource, run_pipeline

    rng = random.Random(3)
    values = ["none", [1, 2], [2, 3], {"w": 3, "h": 4}]
    documents = [{"a": rng.choice(values), "b": rng.choice(values)} for _ in range(200)]
    result = run_pipeline(ValueSource(documents), RunConfiguration.resolve({"model_bundle": str(empty_bundle), "workers": 1}))
    (name,) = result.document["$defs"]
    body = result.document["$defs"][name]
    assert body["type"] == ["array", "object"] and body["items"]["type"] == "integer" and (body["minItems"], body["required"]) == (2, ["h", "w"])
    for key in ("a", "b"):
        assert result.document["properties"][key] == {"anyOf": [{"type": "string", "const": "none"}, {"$ref": f"#/$defs/{name}"}]}
    (counts,) = result.report.to_json()["soundness"]
    assert (counts["failed_first_pass"], counts["relaxations"], counts["removals"]) == (0, 0, 0)


def test_a_recursion_whose_levels_are_a_map_is_given_up_before_its_body_is_inferred(ctx_of, monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.structure import analyzer

    rng = random.Random(4)

    def nested(depth: int) -> Any:
        return rng.randrange(100) if depth == 0 else {f"id{rng.randrange(24):02d}": nested(depth - 1)}

    documents = [nested(4) for _ in range(30)]
    searched, walked = [], []
    find, walk = analyzer.find_recursion, StructureAnalyzer.walk
    monkeypatch.setattr(analyzer, "find_recursion", lambda objects, ctx: searched.append(objects.path) or find(objects, ctx))
    monkeypatch.setattr(StructureAnalyzer, "walk", lambda self, view, ctx, inside=analyzer._OUTSIDE: walked.append(len(inside.bodies)) or walk(self, view, ctx, inside))
    model, _ = infer(documents, ctx_of())
    # Maps of maps: the levels a step unites are a Map, which holds no position for the step. Each such body was
    # inferred and dropped, and the Path walked again, at every level of both walks: 12 searches at this depth,
    # 24 and 47 at the next two.
    assert len(searched) <= 6 and len(searched) == len(set(searched))  # noqa: PLR2004
    again, _ = infer(documents, ctx_of("structure.recursion"))
    assert document(model) == document(again) or "$defs" in document(model)
