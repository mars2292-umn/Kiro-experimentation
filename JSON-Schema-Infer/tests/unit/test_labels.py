"""Ground-truth labels (task 31.4): one schema per rule of 22.4, and the Paths the walk reaches."""

from __future__ import annotations

from typing import Any

import pytest

from jsinfer.config import registry
from jsinfer.core.paths import render
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.corpus.normalize import normalize_name
from jsinfer.decide import engine
from jsinfer.learn import labels as labels_module
from jsinfer.learn.labels import JUDGMENT_CLASSES, SEMANTIC_NAMES, SEMANTIC_TYPES, UNKNOWN, SchemaGraph, derive_labels, semantic_label

MAP, CLOSE, TUPLE, ENUM, MERGE = JUDGMENT_CLASSES


def labels(document: Any, max_depth: int = 6, max_paths: int | None = None) -> dict[str, dict[str, str]]:
    """The known labels by Path; every Path is there, and every kind has an entry."""
    found: dict[str, dict[str, str]] = {}
    derived = derive_labels(SchemaModel(node_from_document(document)), max_depth, max_paths)
    for (path, kind), label in derived.items():
        here = found.setdefault(render(path), {})
        assert label == UNKNOWN or label in JUDGMENT_CLASSES[kind]
        if label != UNKNOWN:
            here[kind] = label
    assert len(derived) == len(found) * len(JUDGMENT_CLASSES)
    return found


def test_class_0_is_the_first_outcome_and_the_engine_reads_the_same_order() -> None:
    assert [classes[0] for classes in JUDGMENT_CLASSES.values()] == ["record", "closed", "tuple", "closed", "merged"]
    assert engine.JUDGMENT_CLASSES is JUDGMENT_CLASSES
    for kind, classes in JUDGMENT_CLASSES.items():
        assert registry.decision_point(kind).fallback(object()) in classes


OBJECT = {"type": "object", "properties": {}}
RULES: list[tuple[Any, dict[str, str]]] = [
    # Record or Map, closed or open.
    ({"properties": {}}, {MAP: "record", MERGE: "merged"}),
    ({**OBJECT, "additionalProperties": False}, {MAP: "record", CLOSE: "closed", MERGE: "merged"}),
    ({**OBJECT, "additionalProperties": True}, {MAP: "record", CLOSE: "open", MERGE: "merged"}),
    ({**OBJECT, "additionalProperties": {}}, {MAP: "record", CLOSE: "open", MERGE: "merged"}),
    ({**OBJECT, "patternProperties": {"^a": True}}, {MAP: "record", MERGE: "merged"}),
    ({"patternProperties": {"^a": True}, "additionalProperties": False}, {MAP: "map", MERGE: "merged"}),
    ({"type": "object", "additionalProperties": {}}, {MAP: "map", MERGE: "merged"}),
    ({"type": "object", "additionalProperties": True}, {MERGE: "merged"}),
    ({"type": "object"}, {MERGE: "merged"}),
    ({"type": ["object", "null"], "properties": {}}, {MAP: "record", MERGE: "merged"}),
    ({"type": "null", "properties": {}, "additionalProperties": False}, {}),  # `type` rules objects out
    # Tuple or List.
    ({"prefixItems": [True], "items": False}, {TUPLE: "tuple"}),
    ({"type": "array", "items": {}}, {TUPLE: "list"}),
    ({"items": False}, {TUPLE: "list"}),
    ({"type": "array"}, {}),
    ({"type": "null", "items": {}}, {}),
    # Closed_Enum or open enum.
    ({"enum": ["a", 1, None]}, {ENUM: "closed"}),
    ({"const": None}, {ENUM: "closed"}),
    ({"type": "boolean", "const": True}, {ENUM: "closed"}),
    ({"type": "string"}, {ENUM: "open"}),
    ({"type": "integer"}, {ENUM: "open"}),
    ({"type": ["null", "number"]}, {ENUM: "open"}),
    ({"type": "boolean"}, {}),
    ({"pattern": "a"}, {}),  # it accepts every value that is no string
    ({"enum": ["a", {}]}, {}),
    ({"enum": ["a", []]}, {}),
    ({"type": "string", "enum": ["a", {}]}, {ENUM: "closed"}),  # `type` lets no object through
    ({"type": "object", "enum": [{}]}, {MERGE: "merged"}),
    ({"type": ["object", "array"], "const": 1}, {MERGE: "merged"}),
    ({"type": ["string", "object"], "enum": ["a"]}, {ENUM: "closed", MERGE: "merged"}),
    # Merge or Split.
    ({"anyOf": [OBJECT, {"properties": {}}]}, {MAP: "record", MERGE: "split"}),
    ({"oneOf": [{"type": "object"}, {"type": "object"}, {"type": "null"}]}, {MERGE: "split"}),
    ({"type": "object", "anyOf": [{"required": ["a"]}, {"required": ["b"]}]}, {MERGE: "merged"}),  # conditions on one object
    ({"anyOf": [OBJECT, {"type": "null"}]}, {MAP: "record", MERGE: "merged"}),
    ({"anyOf": [OBJECT], "oneOf": [OBJECT]}, {MAP: "record"}),  # two object subschemas, no two branches of one keyword
    ({"allOf": [OBJECT, {"type": "object"}]}, {MAP: "record"}),
    ({"anyOf": [{"allOf": [OBJECT]}, {"anyOf": [{"type": "null"}, OBJECT]}]}, {MAP: "record", MERGE: "split"}),
    # What speaks of the same value, and what does not.
    ({"if": {"properties": {}}, "then": {"type": "string"}, "else": {"type": "integer"}}, {ENUM: "open"}),
    ({"then": {"type": "string"}}, {}),
    ({"not": {"type": "string"}, "contains": OBJECT, "propertyNames": {"type": "string"}}, {}),
    (True, {}),
    (False, {}),
    ({}, {}),
]


@pytest.mark.parametrize(("document", "expected"), RULES, ids=[str(i) for i in range(len(RULES))])
def test_each_rule_at_the_root(document: Any, expected: dict[str, str]) -> None:
    assert labels(document)["$"] == expected


def test_each_keyword_steps_as_the_inferrer_does() -> None:
    document = {
        "properties": {"a.b": {"const": 1}, "c": {"type": "array", "prefixItems": [{"const": 1}, {"enum": [2]}], "items": {"const": 3}}},
        "patternProperties": {"^x": {"type": "string"}, "^y": {"type": "integer"}},
        "additionalProperties": {"type": "number"},
    }
    assert labels(document) == {
        "$": {MAP: "record", CLOSE: "open", MERGE: "merged"}, '$["a.b"]': {ENUM: "closed"}, "$.c": {TUPLE: "tuple"},
        "${*}": {ENUM: "open"}, "$.c[*]": {ENUM: "closed"},
    }  # fmt: skip
    assert list(labels({"additionalProperties": True, "properties": {"a": False}})) == ["$", "$.a"]


def test_branches_that_disagree_leave_the_kind_unknown() -> None:
    branches = [
        {"type": "object", "properties": {"k": {"const": "a"}, "v": {"type": "string"}}, "additionalProperties": False},
        {"type": "object", "properties": {"k": {"type": "string"}, "v": {"type": "string"}}, "additionalProperties": True},
    ]
    assert labels({"anyOf": branches}) == {"$": {MAP: "record", MERGE: "split"}, "$.k": {}, "$.v": {ENUM: "open"}}


def test_a_label_is_reached_through_references() -> None:
    document = {
        "properties": {"a": {"$ref": "#/$defs/x~1y%20z"}, "b": {"$ref": "#/properties/a"}},
        "$defs": {"x/y z": {"type": "array", "items": {"$ref": "#/$defs/t"}}, "t": {"prefixItems": [{"enum": ["p"]}]}, "unused": {"type": "object"}},
    }
    found = labels(document, max_depth=0)  # no reference here is recursive
    assert found["$.a"] == found["$.b"] == {TUPLE: "list"}
    assert found["$.b[*]"] == {TUPLE: "tuple"} and found["$.b[*][*]"] == {ENUM: "closed"} and len(found) == 7  # noqa: PLR2004
    split = {"oneOf": [{"$ref": "#/$defs/o"}, {"$ref": "#/$defs/p"}], "$defs": {"o": OBJECT, "p": {"$ref": "#/$defs/o"}}}
    assert labels(split)["$"] == {MAP: "record"}  # two branches, one object subschema: both conditions hold
    with pytest.raises(KeyError):
        labels({"$ref": "#/$defs/none"})


def test_a_recursive_schema_stops_at_the_depth_cap() -> None:
    tree = {"$ref": "#/$defs/n", "$defs": {"n": {"type": "object", "properties": {"next": {"$ref": "#/$defs/n"}}, "additionalProperties": False}}}
    for depth in (0, 1, 4):
        found = labels(tree, depth)
        assert list(found) == ["$" + ".next" * i for i in range(depth + 2)]
        known = {MAP: "record", CLOSE: "closed", MERGE: "merged"}
        assert list(found.values()) == [known] * (depth + 1) + [{}]  # the last reference is not followed
    # Two definitions that refer to each other: each reference counts.
    mutual = {"$ref": "#/$defs/a", "$defs": {"a": {"items": {"$ref": "#/$defs/b"}}, "b": {"additionalProperties": {"$ref": "#/$defs/a"}}}}
    assert list(labels(mutual, 2)) == ["$", "$[*]", "$[*]{*}", "$[*]{*}[*]"]
    # A cycle that takes no step ends as well.
    assert labels({"$ref": "#/$defs/a", "$defs": {"a": {"allOf": [{"$ref": "#/$defs/a"}, OBJECT]}}}) == {"$": {MAP: "record", MERGE: "merged"}}


def test_the_shortest_way_to_a_path_decides_how_deep_it_goes() -> None:
    """One Path reached over a recursive reference and without one: it is expanded as far as the shorter way allows."""
    node = {"properties": {"x": {"$ref": "#/$defs/n"}}}
    document = {"anyOf": [{"$ref": "#/$defs/m"}, {"$ref": "#/$defs/n"}], "$defs": {"m": {"anyOf": [{"$ref": "#/$defs/m"}, node]}, "n": node}}
    assert list(labels(document, 1)) == ["$", "$.x", "$.x.x", "$.x.x.x"]


def test_the_number_of_paths_can_be_bounded() -> None:
    wide = {"properties": {name: {"$ref": "#"} for name in "abcdefghijklmnopqrst"}}  # 20 ** 7 Paths without a bound
    found = labels(wide, 6, max_paths=50)
    assert len(found) == 50 and list(found)[:22] == ["$", *(f"$.{name}" for name in "abcdefghijklmnopqrst"), "$.a.a"]  # noqa: PLR2004
    assert all(MAP in label for label in found.values())


# --- semantic types ------------------------------------------------------------------------------------


@pytest.mark.parametrize(("field", "name", "expected"), [
    ({"type": "string", "format": "date"}, "x", "date"),
    ({"type": "string"}, "countryCode", "country-code"),
    ({"type": "string"}, "country_code", "country-code"),
    ({}, "E-Mail", "email"),
    ({"type": "string"}, "x", "none"),
    ({"type": "string", "format": "uuid"}, "email", "uuid"),  # the declared Format wins
    ({"type": "string", "format": "regex"}, "email", "email"),  # not one of the ten
    ({"type": "integer"}, "version", "none"),
    ({"type": ["null", "string"]}, "version", "semver"),
])  # fmt: skip
def test_the_semantic_type_of_a_field(field: dict[str, Any], name: str, expected: str) -> None:
    assert semantic_label(node_from_document(field), name) == expected


def test_a_semantic_type_is_found_through_a_reference() -> None:
    schema = SchemaModel(node_from_document({
        "properties": {"a": {"$ref": "#/$defs/day"}, "version": {"$ref": "#/$defs/count"}, "url": {"anyOf": [{"type": "null"}, {"type": "string"}]},
                       "email": {"type": "integer", "anyOf": [{"type": ["integer", "string"]}]}},
        "$defs": {"day": {"type": "string", "format": "date"}, "count": {"type": "integer"}},
    }))  # fmt: skip
    graph, fields = SchemaGraph(schema), schema.root.kw["properties"]
    assert {name: semantic_label(node, name, graph) for name, node in fields.items()} == {"a": "date", "version": "none", "url": "uri", "email": "none"}
    assert semantic_label(fields["a"], "a") == "none"  # the subschema alone does not say it


def test_the_table_of_names_is_the_documented_one() -> None:
    table = (labels_module.__doc__ or "").split("\n=============  ")[1].split("\n", 1)[1]
    documented: dict[tuple[str, ...], str] = {}
    label = ""
    for line in table.splitlines():
        label = line[:15].strip() or label
        documented.update({normalize_name(name.strip()): label for name in line[15:].split(",") if name.strip()})
    assert documented == SEMANTIC_NAMES and set(SEMANTIC_NAMES.values()) == set(SEMANTIC_TYPES)
    assert all(normalize_name("_".join(name)) == name for name in SEMANTIC_NAMES)


# --- what binds every object at a Path ----------------------------------------------------------------


def test_the_subschemas_that_bind_every_object_at_a_path() -> None:
    def binding(schema: Any) -> list[str]:
        """The `title` of each binding schema object at the root."""
        graph = SchemaGraph(SchemaModel(node_from_document(schema)))
        return sorted(node.kw["title"] for node in graph.binding(graph.walk(2)[()]) if "title" in node.kw)

    a, b, c = ({"title": name, "type": "object"} for name in "abc")
    assert binding({**a, "allOf": [b, {"$ref": "#/$defs/c"}], "$defs": {"c": c}}) == ["a", "b", "c"]
    # Two branches that admit an object bind some objects each, with all that hangs below them.
    assert binding({**a, "anyOf": [b, {"allOf": [c]}]}) == ["a"] == binding({**a, "oneOf": [b, {"title": "any"}]})
    # One branch that does binds them all; the others are ruled out by their type, also behind a reference, or accept nothing.
    for other in ({"type": "null"}, {"$ref": "#/$defs/text"}, False):
        assert binding({**a, "anyOf": [b, other], "$defs": {"text": {"$ref": "#/$defs/more"}, "more": {"type": "string"}}}) == ["a", "b"], other
    assert binding({"anyOf": [b, {"$ref": "#"}]}) == []  # a reference to itself rules nothing out
    assert binding({**a, "if": {"required": ["x"]}, "then": b, "else": c}) == ["a"]
    # Without `if` neither keyword says anything, and what they refer to keeps its place elsewhere.
    assert binding({**a, "then": {"$ref": "#/$defs/c"}, "allOf": [{"$ref": "#/$defs/c"}], "$defs": {"c": c}}) == ["a", "c"]
