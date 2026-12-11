"""The Schema_Emitter: layout, the pointer map, and canonical bytes (tasks 15.1 and 15.2)."""

from __future__ import annotations

import json
import random
from typing import Any

import pytest

from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, constraints_of, node_from_document, walk
from jsinfer.io.emit import KEYWORD_ORDER, SCHEMA_URI, EmitError, SchemaEmitter
from jsinfer.io.validator import Validator

EMITTER = SchemaEmitter()
BIG = 10**29 + 7

DOCUMENT: dict[str, Any] = {
    "x-zeta": 1,
    "$defs": {"b": True, "a": {"type": ["string", "null"], "enum": ["b", None, "a", 2, 1.0, True, [1], {"k": 1}, 1]}},
    "else": False,
    "then": {"maxProperties": 9, "minProperties": 1},
    "if": {"required": ["z", "a", "z"]},
    "not": {"const": 1.0},
    "allOf": [{"$ref": "#/$defs/a"}],
    "oneOf": [True],
    "anyOf": [{"uniqueItems": True, "maxItems": 3, "minItems": 0, "contains": {}, "items": {}, "prefixItems": [{}]}, {"type": "null"}],
    "dependentRequired": {"b": ["y", "x", "y"], "a": []},
    "required": ["id", "email", "id"],
    "propertyNames": {"maxLength": 9, "minLength": 1, "pattern": "^.", "format": "date"},
    "additionalProperties": False,
    "patternProperties": {"^b": True, "^a": {"exclusiveMaximum": 9, "maximum": 8.0, "exclusiveMinimum": 0, "minimum": 1}},
    "properties": {"é": True, "b": {"type": ["object", "integer", "null", "boolean", "array", "string"]}, "a": {"type": ["string"]}},
    "type": "object",
    "$comment": "c",
    "writeOnly": False,
    "readOnly": False,
    "deprecated": False,
    "examples": [1.0],
    "default": {"b": 2.0, "a": [1.5]},
    "description": "d",
    "title": "t",
    "$ref": "#/$defs/b",
    "$id": "https://example.test/s",
    "x-provenance": {"k": 1},
    "x-alpha": {"z": 1, "a": 2.0},
}


def model(document: Any) -> SchemaModel:
    return SchemaModel(node_from_document(document))


def test_keywords_are_written_in_the_fixed_rank_order() -> None:
    document, _ = EMITTER.layout(model(DOCUMENT))
    assert list(document) == [
        "$schema", "$id", "$ref", "title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly", "$comment",
        "type", "properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired",
        "anyOf", "oneOf", "allOf", "not", "if", "then", "else", "$defs", "x-alpha", "x-zeta", "x-provenance",
    ]  # fmt: skip
    assert list(document["anyOf"][0]) == ["prefixItems", "items", "contains", "minItems", "maxItems", "uniqueItems"]
    assert list(document["propertyNames"]) == ["format", "pattern", "minLength", "maxLength"]
    assert list(document["patternProperties"]["^a"]) == ["minimum", "exclusiveMinimum", "maximum", "exclusiveMaximum"]
    assert list(document["then"]) == ["minProperties", "maxProperties"]
    assert [k for k in list(document) if k in KEYWORD_ORDER] == [k for k in KEYWORD_ORDER if k in document]


def test_keys_and_set_like_lists_are_in_canonical_order_without_repeats() -> None:
    document, _ = EMITTER.layout(model(DOCUMENT))
    assert list(document["properties"]) == ["a", "b", "é"] and list(document["patternProperties"]) == ["^a", "^b"]
    assert list(document["$defs"]) == ["a", "b"] and document["dependentRequired"] == {"a": [], "b": ["x", "y"]}
    assert list(document["dependentRequired"]) == ["a", "b"]
    assert document["required"] == ["email", "id"] and document["if"]["required"] == ["a", "z"]
    assert document["properties"]["b"]["type"] == ["null", "boolean", "integer", "string", "array", "object"]
    assert document["properties"]["a"]["type"] == "string" and document["type"] == "object"
    assert document["$defs"]["a"]["enum"] == [None, True, 1, 2, "a", "b", [1], {"k": 1}]
    # Other lists keep their order.
    assert document["anyOf"][1] == {"type": "null"} and document["examples"] == [1]


def test_integral_floats_are_written_as_integers() -> None:
    document, _ = EMITTER.layout(model(DOCUMENT))
    assert document["default"] == {"a": [1.5], "b": 2} and type(document["default"]["b"]) is int
    assert type(document["patternProperties"]["^a"]["maximum"]) is int and type(document["not"]["const"]) is int
    assert type(document["examples"][0]) is int and type(document["x-alpha"]["a"]) is int and list(document["x-alpha"]) == ["a", "z"]
    assert b"1.0" not in EMITTER.emit(model(DOCUMENT)) and b"2.0" not in EMITTER.emit(model(DOCUMENT))


def test_schema_is_named_in_the_root_object_and_nowhere_else() -> None:
    document, _ = EMITTER.layout(model({"$schema": "http://json-schema.org/draft-07/schema#", "properties": {"a": {"$schema": "x", "type": "null"}}}))
    assert document == {"$schema": SCHEMA_URI, "properties": {"a": {"type": "null"}}}
    assert EMITTER.layout(model({}))[0] == {"$schema": SCHEMA_URI}
    assert EMITTER.layout(model(True))[0] is True and EMITTER.layout(model(False))[0] is False
    assert EMITTER.emit(model(True)) == b"true\n"
    assert EMITTER.layout(model({"items": False, "not": True}))[0] == {"$schema": SCHEMA_URI, "items": False, "not": True}


def test_an_empty_defs_is_not_written_so_equal_models_give_identical_bytes() -> None:
    with_empty, without = model({"type": "null", "$defs": {}, "items": {"$defs": {}}}), model({"type": "null", "items": {}})
    assert with_empty == without and EMITTER.emit(with_empty) == EMITTER.emit(without)
    assert EMITTER.layout(with_empty)[0] == {"$schema": SCHEMA_URI, "type": "null", "items": {}}
    assert EMITTER.layout(model({"$defs": {"a": True}}))[0] == {"$schema": SCHEMA_URI, "$defs": {"a": True}}


def test_a_keyword_the_draft_does_not_define_must_start_with_x() -> None:
    for keyword, pointer in (("markdownDescription", ""), ("definitions", ""), ("X-upper", ""), ("id", "")):
        with pytest.raises(EmitError) as raised:
            EMITTER.layout(model({keyword: 1}))
        assert (raised.value.pointer, raised.value.keyword) == (pointer, keyword) and f"/{keyword}" in str(raised.value)
    with pytest.raises(EmitError) as raised:
        EMITTER.layout(model({"properties": {"a/b": {"anyOf": [{"foo": 1}]}}}))
    assert (raised.value.pointer, raised.value.keyword) == ("/properties/a~1b/anyOf/0", "foo")
    # Names are not keywords, and the draft's other keywords are written.
    document, _ = EMITTER.layout(model({"properties": {"foo": True, "markdownDescription": {}}, "$defs": {"definitions": True}, "multipleOf": 2, "minContains": 1}))
    assert list(document["properties"]) == ["foo", "markdownDescription"] and list(document) == ["$schema", "properties", "minContains", "multipleOf", "$defs"]


def test_a_malformed_model_is_refused_with_the_pointer() -> None:
    for kw, keyword in (({"items": 3}, "items"), ({"anyOf": {}}, "anyOf"), ({"properties": []}, "properties"), ({"type": ["float"]}, "type"),
                        ({"required": "a"}, "required"), ({"dependentRequired": []}, "dependentRequired"), ({"const": float("nan")}, "const")):  # fmt: skip
        with pytest.raises(EmitError) as raised:
            EMITTER.layout(SchemaModel(SchemaNode(kw={"not": SchemaNode(kw=kw)})))
        assert raised.value.keyword == keyword and str(raised.value).startswith(f"/not/{keyword}: ")


def test_every_constraint_has_the_pointer_of_what_expresses_it() -> None:
    m = model(DOCUMENT)
    document, pointers = EMITTER.layout(m)
    assert set(pointers) == set(m.constraints())
    root = m.root.nid
    assert pointers[ConstraintId(root, "type")] == "/type"
    assert pointers[ConstraintId(root, "required", "id")] == "/required/1" and pointers[ConstraintId(root, "required", "email")] == "/required/0"
    assert pointers[ConstraintId(root, "anyOf", 1)] == "/anyOf/1" and pointers[ConstraintId(root, "oneOf", 0)] == "/oneOf/0"
    assert pointers[ConstraintId(root, "dependentRequired", "b")] == "/dependentRequired/b"
    assert pointers[ConstraintId(root, "properties")] == "/properties" and pointers[ConstraintId(root, "$ref")] == "/$ref"
    inner = m.root.kw["if"]
    assert pointers[ConstraintId(inner.nid, "required", "z")] == "/if/required/1"
    names = m.root.kw["propertyNames"]
    assert pointers[ConstraintId(names.nid, "format")] == "/propertyNames/format"
    for node_pointer, node in walk(m.root):
        for constraint in constraints_of(node):
            here: Any = document
            for token in pointers[constraint].split("/")[1:]:
                token = token.replace("~1", "/").replace("~0", "~")
                here = here[int(token)] if isinstance(here, list) else here[token]
            assert pointers[constraint].startswith(node_pointer)
            if constraint.keyword == "required":
                assert here == constraint.item


def test_the_bytes_are_canonical_json() -> None:
    data = EMITTER.emit(model({"properties": {"é😀": {"maximum": BIG, "minimum": -BIG}}, "title": 'a "quoted" \\  '}))
    assert data.endswith(b"}\n") and not data.endswith(b"\n\n") and data.startswith(b'{\n  "$schema": ')
    text = data.decode("utf-8")
    assert '"é😀"' in text and str(BIG) in text and f"-{BIG}" in text and "\\u00e9" not in text
    assert json.loads(text)["properties"]["é😀"] == {"minimum": -BIG, "maximum": BIG}
    assert EMITTER.dumps({"a": [1, {"b": None}]}) == b'{\n  "a": [\n    1,\n    {\n      "b": null\n    }\n  ]\n}\n'
    with pytest.raises(ValueError):
        EMITTER.dumps({"a": float("inf")})


def shuffled(value: Any, generator: random.Random, key: str | None = None) -> Any:
    """The same schema written in another order: object keys shuffled, set-like lists shuffled with a member repeated."""
    if isinstance(value, dict):
        keys = list(value)
        generator.shuffle(keys)
        return {k: shuffled(value[k], generator, k if key not in ("properties", "patternProperties", "$defs", "dependentRequired") else None) for k in keys}
    if isinstance(value, list) and (key in ("required", "enum") or (key == "type") or key is None and all(isinstance(v, str) for v in value) and False):
        members = [*value, *value[:1]]
        generator.shuffle(members)
        return members
    if isinstance(value, list):
        return [shuffled(member, generator, key if key in ("anyOf", "oneOf", "allOf", "prefixItems") else None) for member in value]
    return value


def test_a_model_built_in_different_orders_gives_the_same_bytes() -> None:
    reference = EMITTER.emit(model(DOCUMENT))
    for seed in range(25):
        other = shuffled(DOCUMENT, random.Random(seed))
        assert EMITTER.emit(model(other)) == reference, seed
    # The same holds for a node whose keywords are added one at a time, in either order.
    parts = node_from_document({"required": ["b", "a"], "type": ["null", "string"], "properties": {"z": True, "a": False}, "title": "t", "enum": [2, 1]}).kw
    grown, reverse = SchemaNode(), SchemaNode()
    for keyword in parts:
        grown.kw[keyword] = parts[keyword]
    for keyword in reversed(list(parts)):
        reverse.kw[keyword] = parts[keyword]
    assert list(grown.kw) != list(reverse.kw) and EMITTER.emit(SchemaModel(grown)) == EMITTER.emit(SchemaModel(reverse))


def test_equal_models_give_identical_bytes_and_the_output_is_a_valid_schema() -> None:
    a = model({"type": ["string"], "enum": [1, 2.0, 1], "required": ["b", "a"]})
    b = model({"required": ["a", "b", "a"], "enum": [2, 1.0], "type": "string"})
    assert a == b and EMITTER.emit(a) == EMITTER.emit(b)
    assert Validator().meta_errors(json.loads(EMITTER.emit(model(DOCUMENT))), "2020-12") == []
    assert EMITTER.emit(a) != EMITTER.emit(model({"type": "string", "enum": [1, 2], "required": ["a"]}))
