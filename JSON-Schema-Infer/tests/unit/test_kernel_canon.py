"""The Kernel's canonical form and its reference folding, through the adapter (tasks 51.12 and 51.14)."""

from __future__ import annotations

from typing import Any

import _dafny
import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

import jsinfer.kernel._generated.Canon as Canon
import jsinfer.kernel._generated.Schema as Schema
from jsinfer.kernel import adapter
from jsinfer.kernel.adapter import KernelRefused, KernelUnsupported
from tests.strategies import json_values, kernel_schema_documents



class Fixed:
    """Oracles that answer by the texts alone, so that the same question has the same answer for every schema."""

    def satisfies_format(self, name: str, text: str) -> bool:
        return len(name) <= len(text)

    def matches_pattern(self, pattern: str, text: str) -> bool:
        return text.startswith(pattern.lstrip("^")[:1])


ORACLE = adapter.oracles(Fixed())

# One value of each type and several of some, out of order.
MIXED = [{"a": 1}, [2], "b", "a", 2, 1.5, True, False, None, [1, 5], [1], {"a": 0}, "Z", "é", "", [], {}, {"a": 0, "b": 0}, {"b": 0}, -3]
# The Kernel's order: by type, then by value; a proper prefix first; a member by its key and then its value.
ORDERED = [None, False, True, -3, 1.5, 2, "", "Z", "a", "b", "é", [], [1], [1, 5], [2], {}, {"a": 0}, {"a": 0, "b": 0}, {"a": 1}, {"b": 0}]


def accepted(schema: Any, values: list[Any]) -> list[bool]:
    root = adapter.to_root(schema)
    return [adapter.check(root, adapter.to_json(value), ORACLE) is None for value in values]


# --- the canonical form (51.12) --------------------------------------------------------------------


def test_lists_in_two_orders_have_one_canonical_form() -> None:
    def document(order: int) -> dict[str, Any]:
        def lists(names: list[str], values: list[Any], types: list[str]) -> dict[str, Any]:
            return {
                "required": names[::order],
                "enum": values[::order],
                "type": types[::order],
                "dependentRequired": {"k": names[::order], "j": ["z", "y"][::order]},
            }

        inner = lists(["b", "a", "c"], [2, "x", None, [1]], ["string", "null", "array", "integer"])
        return {**lists(["q", "p"], MIXED, ["object", "null"]), "properties": {"a": inner}, "$defs": {"e": {"items": inner}}}

    first, second = adapter.canon(document(1)), adapter.canon(document(-1))
    assert first == second
    assert first["required"] == ["p", "q"] and first["type"] == ["null", "object"]
    assert first["dependentRequired"] == {"j": ["y", "z"], "k": ["p", "q"]}
    assert first["properties"]["a"]["enum"] == [None, 2, "x", [1]]
    assert first["$defs"]["e"]["items"]["type"] == ["array", "integer", "null", "string"]


def test_the_order_goes_by_type_and_then_by_value_and_asks_python_nothing() -> None:
    assert adapter.canon({"enum": MIXED})["enum"] == ORDERED
    assert adapter.canon({"enum": ORDERED[::-1]})["enum"] == ORDERED
    # Strings go by Unicode scalar value, which is not the order of their UTF-16 code units.
    assert adapter.canon({"enum": ["\U0001f600", "\uff5e"]})["enum"] == ["\uff5e", "\U0001f600"]
    # Numbers go by Number_Value, whatever they were written as.
    assert adapter.canon({"enum": [10**30, 1e30 + 1e15, 0.1, 1e-1 - 1e-17, -0.0, 0]})["enum"] == [0, 1e-1 - 1e-17, 0.1, 10**30, 1e30 + 1e15]


def test_one_and_one_point_zero_in_an_enum_become_one_member() -> None:
    assert adapter.canon({"enum": [1, "a", 1.0, "a", [1.0], [1]]})["enum"] == [1, "a", [1]]
    assert adapter.canon({"enum": [{"a": 1.0}, {"a": 1}]})["enum"] == [{"a": 1}]
    assert adapter.canon({"enum": [True, 1, False, 0]})["enum"] == [False, True, 0, 1]


def test_a_duplicated_required_entry_becomes_one_member() -> None:
    """The entry point refuses such a document, which is not well-formed; the function behind it removes the duplicate."""
    with pytest.raises(KernelUnsupported):
        adapter.canon({"required": ["a", "b", "a"]})
    names = _dafny.SeqWithoutIsStrInference([adapter._text(name) for name in ["b", "a", "b", "a"]])
    doubled = Schema.Schema_Node(adapter._EMPTY._replace(required=Schema.Option_Some(names), type__=Schema.Option_Some(names)))
    result = Canon.default__.Canon(Schema.Root_Root(doubled, _dafny.Map({}))).schema.keywords
    assert [adapter._str(name) for name in result.required.value] == ["a", "b"]
    assert [adapter._str(name) for name in result.type__.value] == ["a", "b"]


@pytest.mark.parametrize("key, value", [("x-provenance", {"technique": "t", "support": 3}), ("$schema", "https://json-schema.org/draft/2020-12/schema")])
def test_documents_that_differ_only_in_an_entry_the_equality_leaves_out_have_one_canonical_form(key: str, value: Any) -> None:
    plain = {"type": "object", "title": "t", "properties": {"a": {"minimum": 1}}, "$defs": {"e": {"type": "null"}}}
    assert adapter.canon({**plain, key: value}) == adapter.canon(plain) == plain | {"type": "object"}
    if key == "x-provenance":  # at every subschema position, a `$defs` entry among them
        marked = {**plain, "properties": {"a": {"minimum": 1, key: value}}, "$defs": {"e": {"type": "null", key: [1]}}}
        assert adapter.canon(marked) == adapter.canon(plain)
        assert adapter.canon({**plain, key: value}) == adapter.canon({**plain, key: "another"})


def test_every_other_annotation_and_x_keyword_is_kept() -> None:
    schema = {"title": "t", "description": "d", "x-note": [2, 1], "$id": "https://example.org/s", "default": {"b": 1, "a": 2}, "examples": [3, 1, 3]}
    assert adapter.canon({**schema, "x-provenance": 1, "$schema": "s"}) == schema


@pytest.mark.parametrize(
    "other",
    [
        {"type": "object", "properties": {"b": {"minimum": 1}}, "description": "d"},
        {"type": "object", "properties": {"a": {"minimum": 2}}, "description": "d"},
        {"type": "object", "properties": {"a": {"minimum": 1}}, "description": "e"},
        {"type": "object", "properties": {"a": {"minimum": 1}}},
        {"type": "object", "properties": {"a": {"minimum": 1}}, "description": "d", "x-note": 1},
        {"type": "object", "properties": {"a": {"minimum": 1, "required": []}}, "description": "d"},
        {"type": ["object", "null"], "properties": {"a": {"minimum": 1}}, "description": "d"},
    ],
    ids=["a properties key", "a bound", "a description", "no description", "an x- keyword", "an empty list", "a type"],
)
def test_documents_that_differ_in_a_keyword_have_different_canonical_forms(other: dict[str, Any]) -> None:
    schema = {"type": "object", "properties": {"a": {"minimum": 1}}, "description": "d"}
    assert adapter.canon(other) != adapter.canon(schema)


def test_the_canonical_form_is_its_own_canonical_form_and_accepts_the_same_values() -> None:
    schema = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": ["object", "array", "null"],
        "required": ["b", "a"],
        "dependentRequired": {"a": ["d", "c"]},
        "properties": {"a": {"enum": ["y", 1.0, "x", 1], "x-provenance": {"n": 1}}},
        "items": {"$ref": "#/$defs/e"},
        "$defs": {"e": {"enum": [[2], [1]], "type": ["array", "null"]}},
    }
    once = adapter.canon(schema)
    assert adapter.canon(once) == once
    assert once["properties"]["a"] == {"enum": [1, "x", "y"]} and "$schema" not in once
    values = [None, {}, {"a": 1, "b": 0}, {"a": 1.0, "b": 0, "c": 0, "d": 0}, {"a": "z", "b": 0, "c": 0, "d": 0}, [[1], [2]], [[3]], [None], "s"]
    assert accepted(once, values) == accepted(schema, values) == [True, False, False, True, False, True, False, False, False]


def test_boolean_schemas_and_a_schema_model_have_canonical_forms() -> None:
    assert adapter.canon(True) is True and adapter.canon(False) is False
    document = {"type": ["string", "null"], "enum": ["b", None, "a"]}
    assert adapter.canon(adapter.model_from_root(adapter.to_root(document))) == {"type": ["null", "string"], "enum": [None, "a", "b"]}


@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(schema=kernel_schema_documents(), values=st.lists(json_values(), max_size=6))
def test_for_schemas_of_every_shape_the_canonical_form_is_stable_and_accepts_the_same(schema: Any, values: list[Any]) -> None:
    once = adapter.canon(schema)
    assert adapter.canon(once) == once
    assert accepted(once, values) == accepted(schema, values)
    if isinstance(schema, dict):
        assert adapter.canon({**schema, "x-provenance": {"n": 1}, "$schema": "another"}) == once


# --- folding and unfolding (51.14) -----------------------------------------------------------------

POINT = {"type": "object", "properties": {"x": {"type": "number"}}, "required": ["x"]}
PAIR = {"properties": {"from": POINT, "to": POINT}, "items": {"anyOf": [POINT, {"type": "null"}]}, "title": "pair"}
VALUES = [{"from": {"x": 1}, "to": {"x": 2}}, {"from": {"x": "1"}}, {"to": {}}, [None, {"x": 0}], [{"x": None}], [3], 7]


POINTERS = ["/properties/from", "/items/anyOf/0", "/items", "", "/properties/to/properties/x"]


@pytest.mark.parametrize("pointer", POINTERS)
def test_fold_then_unfold_returns_the_original_root(pointer: str) -> None:
    """With the entry already there, exactly; with a fresh name, the original root and the entry `Fold` added."""
    fresh = adapter.to_root(PAIR)
    folded = adapter.fold(fresh, pointer, "point")
    document = adapter.from_root(folded)
    assert set(document["$defs"]) == {"point"} and document != PAIR
    assert accepted(document, VALUES) == accepted(PAIR, VALUES)
    unfolded = adapter.unfold(folded, pointer)
    assert adapter.from_root(unfolded) == {**PAIR, "$defs": document["$defs"]}
    assert adapter.fold(unfolded, pointer, "point") == folded and adapter.unfold(folded, pointer) == unfolded


def test_two_identical_subschemas_fold_into_one_entry() -> None:
    once = adapter.fold(adapter.to_root(PAIR), "/properties/from", "point")
    twice = adapter.fold(once, "/properties/to", "point")
    thrice = adapter.fold(twice, "/items/anyOf/0", "point")
    reference = {"$ref": "#/$defs/point"}
    assert adapter.from_root(thrice) == {
        "properties": {"from": reference, "to": reference},
        "items": {"anyOf": [reference, {"type": "null"}]},
        "title": "pair",
        "$defs": {"point": POINT},
    }
    assert accepted(adapter.from_root(thrice), VALUES) == accepted(PAIR, VALUES) == [True, False, False, True, False, False, True]


def test_a_taken_name_with_another_entry_is_refused() -> None:
    root = adapter.fold(adapter.to_root(PAIR), "/properties/from", "point")
    with pytest.raises(KernelRefused, match="Refused"):
        adapter.fold(root, "/items", "point")
    with pytest.raises(KernelRefused, match="Refused"):
        adapter.fold(root, "/properties/to/properties/x", "point")


@pytest.mark.parametrize("pointer", ["/properties/missing", "/items/anyOf/7", "/type", "/$defs/missing", "/properties"])
def test_a_pointer_that_names_no_subschema_is_refused(pointer: str) -> None:
    root = adapter.to_root(PAIR)
    with pytest.raises(KernelRefused, match="BadPointer"):
        adapter.fold(root, pointer, "point")
    with pytest.raises(KernelRefused, match="BadPointer"):
        adapter.unfold(root, pointer)


def test_unfold_refuses_what_is_not_only_a_reference() -> None:
    document = {"properties": {"a": {"$ref": "#/$defs/e", "title": "t"}, "b": {"type": "null"}}, "$defs": {"e": True}}
    root = adapter.to_root(document)
    for pointer in ["/properties/a", "/properties/b", "", "/$defs/e"]:
        with pytest.raises(KernelRefused, match="Refused"):
            adapter.unfold(root, pointer)


LIST = {
    "$ref": "#/$defs/node",
    "$defs": {"node": {"type": ["object", "null"], "properties": {"next": {"$ref": "#/$defs/node"}, "value": {"type": "integer"}}}},
}
CHAINS = [None, {}, {"value": 1, "next": {"value": 2, "next": None}}, {"next": {"next": {"value": "x"}}}, {"next": 3}, [], {"value": 1.5}]


def test_a_self_referencing_entry_unfolded_one_level_still_passes_guard() -> None:
    root = adapter.to_root(LIST)
    unfolded = adapter.unfold(root, "/$defs/node/properties/next")
    document = adapter.from_root(unfolded)
    node = LIST["$defs"]["node"]
    assert document["$defs"]["node"] == {**node, "properties": {**node["properties"], "next": node}}
    assert adapter.to_root(document) == unfolded  # well-formed and Guarded: the adapter asks `Guard`
    assert accepted(document, CHAINS) == accepted(LIST, CHAINS) == [True, True, True, False, False, False, False]
    at_root = adapter.from_root(adapter.unfold(root, ""))
    assert at_root == {**node, "$defs": LIST["$defs"]} and accepted(at_root, CHAINS) == accepted(LIST, CHAINS)


def test_folding_inside_and_around_a_recursive_entry_keeps_guard_and_acceptance() -> None:
    root = adapter.to_root(LIST)
    for pointer, name in [
        ("/$defs/node/properties/value", "count"),
        ("/$defs/node/properties/next", "tail"),
        ("/$defs/node", "body"),
        ("", "top"),
        ("/$defs/node", "node"),
    ]:
        folded = adapter.fold(root, pointer, name)
        document = adapter.from_root(folded)
        assert adapter.to_root(document) == folded
        assert accepted(document, CHAINS) == accepted(LIST, CHAINS)
    assert adapter.fold(root, "/$defs/node", "node") == root  # the entry, into its own name: nothing to do


def test_a_fold_at_a_place_no_guard_is_on_gives_the_entry_a_rank_of_its_own() -> None:
    document = {"$ref": "#/$defs/a", "$defs": {"a": {"anyOf": [{"type": "null"}, {"anyOf": [{"type": "string"}, {"$ref": "#/$defs/z"}]}]}, "z": {"const": 1}}}
    folded = adapter.fold(adapter.to_root(document), "/$defs/a/anyOf/1", "b")
    result = adapter.from_root(folded)
    assert result["$defs"]["a"] == {"anyOf": [{"type": "null"}, {"$ref": "#/$defs/b"}]}
    assert result["$defs"]["b"] == {"anyOf": [{"type": "string"}, {"$ref": "#/$defs/z"}]}
    assert adapter.to_root(result) == folded
    values = [None, "s", 1, 1.0, 2, []]
    assert accepted(result, values) == accepted(document, values) == [True, True, True, True, False, False]
