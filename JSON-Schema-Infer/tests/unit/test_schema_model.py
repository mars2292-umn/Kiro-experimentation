"""The Schema_Model: nodes, Constraints, equality, and JSON Pointers (task 11.6)."""

from __future__ import annotations

from typing import Any

import pytest

from jsinfer.core.schema_model import (
    BOUND_KEYWORDS,
    CONSTRAINT_ANNOTATIONS,
    ConstraintId,
    SchemaModel,
    SchemaNode,
    constraints_of,
    escape_token,
    join_pointer,
    node_from_document,
    node_to_document,
    resolve_pointer,
    split_pointer,
    unescape_token,
    walk,
)

DOCUMENT: dict[str, Any] = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "type": "object",
    "title": "t",
    "required": ["id", "email"],
    "properties": {
        "id": {"type": "integer", "minimum": 0, "enum": [1, 2, 3]},
        "email": {"type": "string", "format": "email", "pattern": "@", "minLength": 3, "maxLength": 99},
        "a/b~c": True,
    },
    "patternProperties": {"^x-": {"const": None}},
    "additionalProperties": False,
    "propertyNames": {"pattern": "^[a-z/~-]+$"},
    "dependentRequired": {"id": ["email"], "email": []},
    "anyOf": [{"required": ["id"]}, {"not": {"required": ["email"]}}],
    "oneOf": [True],
    "allOf": [{"$ref": "#/$defs/thing"}],
    "if": {"minProperties": 1},
    "then": {"maxProperties": 9},
    "else": False,
    "x-key": ["id"],
    "x-provenance": {"note": 1},
    "$defs": {"thing": {"type": "array", "items": {"$ref": "#/$defs/thing"}, "prefixItems": [{}], "contains": {}, "uniqueItems": True}},
}


def model(document: Any, **extra: Any) -> SchemaModel:
    return SchemaModel(node_from_document(document), **extra)


def test_a_node_is_a_boolean_schema_or_a_schema_object() -> None:
    assert SchemaNode(boolean=True).kw == {} and SchemaNode().boolean is None
    with pytest.raises(ValueError):
        SchemaNode(boolean=False, kw={"type": "null"})
    with pytest.raises(TypeError):
        node_from_document(3)


def test_node_ids_are_assigned_at_creation_and_never_reused() -> None:
    first = [SchemaNode().nid for _ in range(50)]
    tree = node_from_document(DOCUMENT)
    ids = [node.nid for _, node in walk(tree)]
    assert len(set(first + ids)) == len(first) + len(ids)
    assert first == sorted(first) and min(ids) > max(first)
    again = node_from_document(DOCUMENT)
    assert {node.nid for _, node in walk(again)}.isdisjoint(ids)


def test_a_document_and_its_tree_are_inverse() -> None:
    tree = node_from_document(DOCUMENT)
    assert node_to_document(tree) == DOCUMENT
    assert list(node_to_document(tree)) == list(DOCUMENT)
    assert isinstance(tree.kw["properties"]["id"], SchemaNode) and tree.kw["properties"]["a/b~c"].boolean is True
    assert isinstance(tree.kw["anyOf"][1].kw["not"], SchemaNode) and tree.kw["else"].boolean is False
    for document in (True, False, {}):
        assert node_to_document(node_from_document(document)) == document
    # A value of the wrong shape for its keyword is kept as it is.
    odd = {"items": [True], "properties": [], "anyOf": {"a": 1}, "not": 3}
    assert node_to_document(node_from_document(odd)) == odd


def test_walk_visits_every_node_with_its_pointer() -> None:
    pointers = [pointer for pointer, _ in walk(node_from_document(DOCUMENT))]
    assert pointers == [
        "", "/properties/id", "/properties/email", "/properties/a~1b~0c", "/patternProperties/^x-", "/additionalProperties",
        "/propertyNames", "/anyOf/0", "/anyOf/1", "/anyOf/1/not", "/oneOf/0", "/allOf/0", "/if", "/then", "/else",
        "/$defs/thing", "/$defs/thing/items", "/$defs/thing/prefixItems/0", "/$defs/thing/contains",
    ]  # fmt: skip


def test_constraints_have_the_granularity_of_the_design() -> None:
    tree = node_from_document(DOCUMENT)
    n = tree.nid
    assert constraints_of(tree) == sorted(
        [
            ConstraintId(n, "type"), ConstraintId(n, "required", "id"), ConstraintId(n, "required", "email"),
            ConstraintId(n, "properties"), ConstraintId(n, "patternProperties"), ConstraintId(n, "additionalProperties"),
            ConstraintId(n, "propertyNames"), ConstraintId(n, "dependentRequired", "id"),
            ConstraintId(n, "dependentRequired", "email"), ConstraintId(n, "anyOf", 0), ConstraintId(n, "anyOf", 1),
            ConstraintId(n, "oneOf", 0), ConstraintId(n, "allOf"), ConstraintId(n, "x-key"),
        ]
    )  # fmt: skip
    email = tree.kw["properties"]["email"]
    assert [c.keyword for c in constraints_of(email)] == ["format", "maxLength", "minLength", "pattern", "type"]
    thing = tree.kw["$defs"]["thing"]
    assert [c.keyword for c in constraints_of(thing)] == ["contains", "items", "prefixItems", "type", "uniqueItems"]
    assert [(c.keyword, c.item) for c in constraints_of(tree.kw["allOf"][0])] == [("$ref", None)]
    assert constraints_of(SchemaNode(boolean=True)) == [] and constraints_of(SchemaNode()) == []


def test_what_is_not_a_constraint() -> None:
    tree = node_from_document(DOCUMENT)
    keywords = {c.keyword for c in constraints_of(tree)}
    assert keywords.isdisjoint({"$defs", "$schema", "title", "x-provenance", "if", "then", "else"})
    for keyword in (*BOUND_KEYWORDS, *CONSTRAINT_ANNOTATIONS, "enum", "const", "not"):
        node = SchemaNode(kw={keyword: 1})
        assert constraints_of(node) == [ConstraintId(node.nid, keyword)]
    for keyword in ("title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly", "$comment", "x-other"):
        assert constraints_of(SchemaNode(kw={keyword: 1})) == []
    assert len(BOUND_KEYWORDS) == 10


def test_constraint_ids_are_frozen_and_ordered() -> None:
    ids = [ConstraintId(2, "type"), ConstraintId(1, "required", "b"), ConstraintId(1, "required", "a"), ConstraintId(1, "anyOf", 10),
           ConstraintId(1, "anyOf", 2), ConstraintId(1, "anyOf"), ConstraintId(1, "anyOf", "x")]  # fmt: skip
    assert sorted(ids) == [
        ConstraintId(1, "anyOf"), ConstraintId(1, "anyOf", 2), ConstraintId(1, "anyOf", 10), ConstraintId(1, "anyOf", "x"),
        ConstraintId(1, "required", "a"), ConstraintId(1, "required", "b"), ConstraintId(2, "type"),
    ]  # fmt: skip
    assert ConstraintId(17, "required", "email") == ConstraintId(17, "required", "email")
    assert len({ConstraintId(1, "type"), ConstraintId(1, "type")}) == 1
    assert ConstraintId(1, "a") <= ConstraintId(1, "a") and ConstraintId(1, "b") > ConstraintId(1, "a") and ConstraintId(1, "b") >= ConstraintId(1, "a")
    with pytest.raises(AttributeError):
        ConstraintId(1, "type").nid = 2  # type: ignore[misc]


def test_a_model_lists_the_constraints_of_every_node() -> None:
    m = model(DOCUMENT)
    listed = m.constraints()
    assert listed == sorted(listed) and len(listed) == len(set(listed))
    assert len(listed) == sum(len(constraints_of(node)) for _, node in m.nodes())
    assert m.fully_supported and not model(True, unsupported=[("/x", "multipleOf")]).fully_supported


# --- equality --------------------------------------------------------------------------------


def test_equal_documents_are_equal_models_whatever_the_node_ids() -> None:
    assert model(DOCUMENT) == model(DOCUMENT)
    assert model(True) == model(True) and model(True) != model(False) and model({}) != model(True)
    assert model(DOCUMENT) != DOCUMENT and (model({}) == 3) is False


def test_set_like_lists_are_compared_as_sets() -> None:
    assert model({"required": ["a", "b"]}) == model({"required": ["b", "a", "b"]})
    assert model({"type": ["string", "null"]}) == model({"type": ["null", "string", "null"]})
    assert model({"type": "string"}) == model({"type": ["string"]})
    assert model({"enum": [1, "a", None]}) == model({"enum": [None, "a", 1, 1]})
    assert model({"dependentRequired": {"a": ["x", "y"]}}) == model({"dependentRequired": {"a": ["y", "x", "y"]}})
    assert model({"required": ["a"]}) != model({"required": ["a", "b"]})
    assert model({"type": ["string"]}) != model({"type": ["string", "null"]})
    assert model({"dependentRequired": {"a": ["x"]}}) != model({"dependentRequired": {"b": ["x"]}})
    # Other lists keep their order.
    assert model({"anyOf": [{"type": "null"}, {}]}) != model({"anyOf": [{}, {"type": "null"}]})
    assert model({"prefixItems": [True, False]}) != model({"prefixItems": [False, True]})
    assert model({"examples": [1, 2]}) != model({"examples": [2, 1]})


def test_numbers_are_compared_by_number_value() -> None:
    assert model({"enum": [1, 2]}) == model({"enum": [1.0, 2.0]})
    assert model({"const": 1}) == model({"const": 1.0}) and model({"minimum": 0}) == model({"minimum": -0.0})
    assert model({"enum": [1]}) != model({"enum": [True]}) and model({"const": 0}) != model({"const": False})
    assert model({"enum": [1]}) != model({"enum": ["1"]}) and model({"const": 1}) != model({"const": 1.5})
    assert model({"const": 2**70}) != model({"const": 2**70 + 1}) and model({"const": 2**70}) == model({"const": float(2**70)})
    assert model({"enum": [{"a": [1.0]}]}) == model({"enum": [{"a": [1]}]})
    assert model({"const": {"a": 1, "b": 2}}) == model({"const": {"b": 2, "a": 1}})
    assert model({"const": [1, 2]}) != model({"const": [2, 1]})


def test_a_differing_keyword_at_one_pointer_makes_models_differ() -> None:
    for pointer, change in [
        ("/properties/id", {"type": "integer", "minimum": 1, "enum": [1, 2, 3]}),
        ("/properties/email", {"type": "string", "format": "email", "pattern": "@", "minLength": 3}),
        ("/$defs/thing", {"type": "array"}),
        ("/anyOf/1", {"not": {"required": ["id"]}}),
        ("/additionalProperties", True),
    ]:
        tokens = split_pointer(pointer)
        changed = {**DOCUMENT}
        target: Any = changed
        for token in tokens[:-1]:
            target[token] = list(target[token]) if isinstance(target[token], list) else dict(target[token])
            target = target[token]
        if isinstance(target, list):
            target[int(tokens[-1])] = change
        else:
            target[tokens[-1]] = change
        assert model(changed) != model(DOCUMENT), pointer
    assert model({**DOCUMENT, "minProperties": 0}) != model(DOCUMENT)
    assert model({k: v for k, v in DOCUMENT.items() if k != "title"}) != model(DOCUMENT)
    # The same keyword at another pointer is another schema.
    assert model({"properties": {"a": {"type": "null"}, "b": {}}}) != model({"properties": {"a": {}, "b": {"type": "null"}}})


def test_what_equality_leaves_out() -> None:
    reference = model(DOCUMENT)
    assert model({**DOCUMENT, "x-provenance": {"other": 2}}) == reference
    assert model({k: v for k, v in DOCUMENT.items() if k not in ("x-provenance", "$schema")}) == reference
    assert model({**DOCUMENT, "$schema": "http://json-schema.org/draft-07/schema#"}) == reference
    assert model(DOCUMENT, dialect_assumed=True, ignored=[("/x", "markdownDescription")]) == reference
    assert model(DOCUMENT, provenance={ConstraintId(1, "type"): object()}) == reference
    nested = {"properties": {"a": {"x-provenance": 1, "type": "null"}}}
    assert model(nested) == model({"properties": {"a": {"type": "null"}}})
    # The record of unsupported constructs is part of the model.
    assert model(DOCUMENT, unsupported=[("/x", "multipleOf")]) != reference
    assert model({}, unsupported=[("/a", "x"), ("/b", "y")]) == model({}, unsupported=[("/b", "y"), ("/a", "x")])
    # An empty `$defs` is no `$defs`; a `$defs` with an entry is compared.
    assert model({"$defs": {}, "type": "null"}) == model({"type": "null"}) and model({"$defs": {"a": True}}) != model({})
    assert model({"properties": {"a": {"$defs": {}}}}) == model({"properties": {"a": {}}})
    # Other `x-` keywords and annotations are compared.
    assert model({**DOCUMENT, "x-key": ["email"]}) != reference and model({**DOCUMENT, "title": "u"}) != reference
    with pytest.raises(TypeError):
        hash(reference)


# --- JSON Pointers ---------------------------------------------------------------------------


def test_tokens_are_escaped_and_unescaped() -> None:
    for token, escaped in [("a", "a"), ("a/b", "a~1b"), ("a~b", "a~0b"), ("~1", "~01"), ("~/", "~0~1"), ("", ""), ("é/😀", "é~1😀")]:
        assert escape_token(token) == escaped and unescape_token(escaped) == token
    for bad in ("~", "a~2", "~a", "a~"):
        with pytest.raises(ValueError):
            unescape_token(bad)


def test_pointers_are_joined_and_split() -> None:
    assert join_pointer("") == "" and join_pointer("", "properties", "a/b~c") == "/properties/a~1b~0c"
    assert join_pointer("/anyOf", 0, "required", 12) == "/anyOf/0/required/12"
    assert split_pointer("") == [] and split_pointer("/") == [""] and split_pointer("/a//b") == ["a", "", "b"]
    assert split_pointer("/properties/a~1b~0c") == ["properties", "a/b~c"]
    for pointer in ("", "/properties/a~1b~0c/enum/0", "//", "/~0~1"):
        assert join_pointer("", *split_pointer(pointer)) == pointer
    for bad in ("a", "properties/a", "#/a", "/a~"):
        with pytest.raises(ValueError):
            split_pointer(bad)


def test_a_pointer_resolves_to_a_node_a_value_or_a_part_of_a_value() -> None:
    m = model(DOCUMENT)
    assert m.resolve("") is m.root
    assert m.resolve("/properties/id") is m.root.kw["properties"]["id"]
    assert m.resolve("/properties/a~1b~0c").boolean is True
    assert m.resolve("/properties/id/enum") == [1, 2, 3] and m.resolve("/properties/id/enum/2") == 3
    assert m.resolve("/required/1") == "email" and m.resolve("/dependentRequired/id/0") == "email"
    assert m.resolve("/anyOf/1/not/required/0") == "email" and m.resolve("/x-provenance/note") == 1
    assert m.resolve("/$defs/thing/items/$ref") == "#/$defs/thing"
    assert resolve_pointer(m.root.kw["properties"]["email"], "/format") == "email"
    for pointer, node in m.nodes():
        assert m.resolve(pointer) is node
    for missing in ("/nope", "/properties/zz", "/required/2", "/required/-1", "/required/01", "/required/x", "/type/0",
                    "/else/type", "/properties/id/minimum/0", "/anyOf/2"):  # fmt: skip
        with pytest.raises(KeyError):
            m.resolve(missing)
