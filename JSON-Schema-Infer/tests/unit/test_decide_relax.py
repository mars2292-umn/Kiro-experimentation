"""The relaxation table (task 24.3): every row, the guard changes an edit needs, and references to a removed subschema."""

from __future__ import annotations

from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.schema_model import ConstraintId, SchemaModel, node_from_document, resolve_pointer
from jsinfer.core.views import FlagSet
from jsinfer.decide import relax
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.ingest import DocumentStore
from jsinfer.kernel import adapter as kernel
from jsinfer.pipeline.soundness import validate_pass


def written(root: Any) -> Any:
    document = SchemaEmitter().layout(root)[0]
    return {key: value for key, value in document.items() if key != "$schema"} if isinstance(document, dict) else document


@pytest.fixture
def table(make_ctx: Any) -> Any:
    """``table(schema, documents)``: the candidates of the first failing Constraint, after checking each with the Kernel and the Validator."""
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}, None))

    def build(schema: Any, documents: list[Any], target: str | None = None, **options: Any) -> list[tuple[str, Any]]:
        model = SchemaModel(node_from_document(schema))
        groups = validate_pass(model, DocumentStore.of([canonical_bytes(document) for document in documents]), FlagSet(), ctx)[0].groups
        group = groups[0] if target is None else next(group for group in groups if group.keyword == target)
        offered = relax.candidates(group, model, ctx, **options)
        for candidate in offered:
            if not candidate.reinduced:
                assert kernel.widens(kernel.to_root(model), kernel.to_root(SchemaModel(candidate.root))), candidate.kind
        assert offered[-1].kind == relax.REMOVE and [c.order_key for c in offered] == sorted(c.order_key for c in offered)
        return [(candidate.kind, written(candidate.root)) for candidate in offered]

    build.ctx = ctx  # type: ignore[attr-defined]
    return build


INTEGER, STRING = {"type": "integer"}, {"type": "string"}
ROWS: dict[str, tuple[Any, list[Any], list[tuple[str, Any]]]] = {
    "type": ({"type": "integer"}, ["a", None], [("add types null, string", {"type": ["null", "integer", "string"]}), ("remove", {})]),
    "type, a non-integral number": ({"type": "integer"}, [1.5], [("add types number", {"type": ["integer", "number"]}), ("remove", {})]),
    "enum": ({"enum": ["a"]}, ["b", "b", 1], [("add values", {"enum": [1, "a", "b"]}), ("remove", {})]),
    "const": ({"const": "a"}, ["b"], [("add values", {"enum": ["a", "b"]}), ("remove", {})]),
    "format": ({"format": "date"}, ["b"], [("remove", {})]),
    "pattern without an inducer": ({"pattern": "^a"}, ["b"], [("remove", {})]),
    "maximum": ({"maximum": 5}, [7, 137], [("loosen to 137", {"maximum": 137}), ("remove", {})]),
    "minimum": ({"minimum": 0}, [-1.5, -7], [("loosen to -7", {"minimum": -7}), ("remove", {})]),
    "maxLength": ({"maxLength": 1}, ["abc"], [("loosen to 3", {"maxLength": 3}), ("remove", {})]),
    "minItems": ({"minItems": 2}, [[1]], [("loosen to 1", {"minItems": 1}), ("remove", {})]),
    "an exclusive bound moves past the value": ({"exclusiveMaximum": 5}, [137], [("loosen to 140", {"exclusiveMaximum": 140}), ("remove", {})]),
    "required": ({"required": ["a", "b"]}, [{"b": 1}], [("remove", {"required": ["b"]})]),
    "dependentRequired": ({"dependentRequired": {"a": ["b", "c"], "d": ["e"]}}, [{"a": 1}], [("remove", {"dependentRequired": {"d": ["e"]}})]),
    "uniqueItems": ({"uniqueItems": True}, [[1, 1]], [("remove", {})]),
    "contains": ({"contains": INTEGER}, [["a"]], [("remove", {})]),
    "propertyNames": ({"propertyNames": {"maxLength": 1}}, [{"ab": 1}], [("remove", {})]),
    "not": ({"not": INTEGER}, [1], [("remove", {})]),
    "additionalProperties": (
        {"properties": {"a": INTEGER}, "additionalProperties": False}, [{"a": 1, "b": "x"}, {"c": [1]}],
        [
            ("add properties", {"properties": {"a": INTEGER, "b": STRING, "c": {"type": "array", "items": INTEGER}}, "additionalProperties": False}),
            ("remove", {"properties": {"a": INTEGER}}),
        ],
    ),
    "items": (
        {"prefixItems": [STRING], "items": False}, [["a", 1, None]],
        [("replace with the schema of the extra elements", {"prefixItems": [STRING], "items": {"type": ["null", "integer"]}}), ("remove", {"prefixItems": [STRING]})],
    ),
    "false": (
        {"properties": {"a": False}}, [{"a": "x"}],
        [("replace with the schema of the values", {"properties": {"a": STRING}}), ("remove", {"properties": {"a": True}})],
    ),
    "false under then": ({"if": INTEGER, "then": False}, [1], [("replace with the schema of the values", {"if": INTEGER, "then": INTEGER}), ("remove", {})]),
    "anyOf": (
        {"anyOf": [INTEGER, {"type": "string", "maxLength": 1}]}, ["abc"],
        [
            ("relax branch 0", {"anyOf": [{"type": ["integer", "string"]}, {"type": "string", "maxLength": 1}]}),
            ("relax branch 1", {"anyOf": [INTEGER, {"type": "string", "maxLength": 3}]}),
            ("add a branch", {"anyOf": [INTEGER, {"type": "string", "maxLength": 1}, STRING]}), ("remove", {}),
        ],
    ),
    "oneOf, several match": ({"oneOf": [INTEGER, {"type": "number"}]}, [1], [("convert to anyOf", {"anyOf": [INTEGER, {"type": "number"}]}), ("remove", {})]),
    "oneOf, none matches": (
        {"oneOf": [INTEGER]}, ["a"],
        [
            ("convert to anyOf and relax branch 0", {"anyOf": [{"type": ["integer", "string"]}]}),
            ("convert to anyOf and add a branch", {"anyOf": [INTEGER, STRING]}), ("remove", {}),
        ],
    ),
    "oneOf beside anyOf": (
        {"anyOf": [True], "oneOf": [INTEGER, {"type": "number"}]}, [1],
        [("convert to anyOf", {"anyOf": [True], "allOf": [{"anyOf": [INTEGER, {"type": "number"}]}]}), ("remove", {"anyOf": [True]})],
    ),
}  # fmt: skip


@pytest.mark.parametrize("row", ROWS)
def test_each_row_of_the_table(table: Any, row: str) -> None:
    schema, documents, expected = ROWS[row]
    assert table(schema, documents) == expected


def test_a_pattern_is_re_induced_only_while_its_technique_is_in_effect(all_techniques: dict, make_ctx: Any, table: Any) -> None:
    asked: list[list[str]] = []

    def inducer(strings: Any) -> str:
        asked.append(list(strings))
        return "^[a-z]$"

    given = {"instances": lambda nid: ["a", 3], "inducer": inducer}
    assert table({"pattern": "^a$"}, ["b"], **given) == [("re-induce ^[a-z]$", {"pattern": "^[a-z]$"}), ("remove", {})]
    assert asked == [["a", "b"]]
    # A Pattern that misses one of the strings, or that the Validator cannot compile, is not offered.
    for source in ("^b$", "(", None):
        assert table({"pattern": "^a$"}, ["b"], instances=lambda nid: ["a"], inducer=lambda strings, source=source: source) == [("remove", {})]
    off = make_ctx(RunConfiguration.resolve({"workers": 1, "techniques.values.pattern": False}, None))
    model = SchemaModel(node_from_document({"pattern": "^a$"}))
    group = validate_pass(model, DocumentStore.of([b'"b"']), FlagSet(), off)[0].groups[0]
    assert [candidate.kind for candidate in relax.candidates(group, model, off, inducer=inducer)] == ["remove"]


def test_an_edit_inside_a_one_of_branch_converts_it(table: Any) -> None:
    """A document that fails at the entry outside the ``oneOf`` relaxes it inside the branch too."""
    schema = {
        "$defs": {"d": {"maxLength": 1}},
        "properties": {"p": {"oneOf": [{"$ref": "#/$defs/d"}, {"type": "null"}]}, "q": {"$ref": "#/$defs/d"}, "r": {"not": {"$ref": "#/$defs/d"}}},
    }
    converted = {"anyOf": [{"$ref": "#/$defs/d"}, {"type": "null"}]}
    properties = {"p": converted, "q": {"$ref": "#/$defs/d"}, "r": {}}
    assert table(schema, [{"q": "abc"}]) == [
        ("loosen to 3", {"properties": properties, "$defs": {"d": {"maxLength": 3}}}),
        ("remove", {"properties": properties, "$defs": {"d": {}}}),
    ]


def test_an_entry_referenced_from_a_property_in_a_one_of_branch(table: Any) -> None:
    """The failing keyword is in a ``$defs`` entry reached only through a property of a ``oneOf`` branch."""
    branch = {"properties": {"a": {"$ref": "#/$defs/d"}}, "required": ["a"]}
    schema = {"$defs": {"d": {"type": "string", "maxLength": 1}}, "oneOf": [branch, {"type": "null"}]}
    offered = dict(table(schema, [{"a": "abc"}]))
    assert offered["convert to anyOf and relax branch 0"] == {"anyOf": [branch, {"type": "null"}], "$defs": {"d": {"type": "string", "maxLength": 3}}}


def test_an_edit_in_an_entry_used_by_every_site_needs_no_guard(table: Any) -> None:
    schema = {"$defs": {"d": INTEGER}, "properties": {"p": {"$ref": "#/$defs/d"}}, "items": {"$ref": "#/$defs/d"}}
    changed = {"properties": {"p": {"$ref": "#/$defs/d"}}, "items": {"$ref": "#/$defs/d"}}
    assert table(schema, [{"p": "x"}]) == [("add types string", {**changed, "$defs": {"d": {"type": ["integer", "string"]}}}), ("remove", {**changed, "$defs": {"d": {}}})]


def test_an_if_is_removed_with_its_then_and_else(table: Any) -> None:
    schema = {"$defs": {"d": {"maximum": 1}}, "if": {"$ref": "#/$defs/d"}, "then": True, "else": {"$ref": "#/$defs/d"}}
    assert table(schema, [5]) == [("loosen to 5", {"$defs": {"d": {"maximum": 5}}}), ("remove", {"$defs": {"d": {}}})]


def test_the_changes_name_the_constraint_before_and_after(make_ctx: Any) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}, None))
    model = SchemaModel(node_from_document({"$defs": {"d": {"maxLength": 1}}, "oneOf": [{"items": {"$ref": "#/$defs/d"}}, False], "properties": {"q": {"$ref": "#/$defs/d"}}}))
    group = validate_pass(model, DocumentStore.of([b'{"q":"abc"}']), FlagSet(), ctx)[0].groups[0]
    first = relax.candidates(group, model, ctx)[0]
    guard, change = first.changes
    assert (guard.kind, guard.pointer, guard.removed) == ("convert to anyOf", "/oneOf", False)
    assert guard.after_ids == (ConstraintId(model.root.nid, "anyOf", 0), ConstraintId(model.root.nid, "anyOf", 1))
    assert (change.kind, change.pointer, change.before, change.after, change.removed) == ("loosen to 3", "/$defs/d/maxLength", 1, 3, False)
    assert first.moved[ConstraintId(model.root.nid, "oneOf", 1)] == ConstraintId(model.root.nid, "anyOf", 1)
    assert written(model)["oneOf"]  # the model given is not edited


def test_a_removed_subschema_that_is_referred_to_moves_to_defs() -> None:
    """Such a ``$ref`` is outside the Kernel_Fragment, so the function is tested and not a run."""
    document = {
        "not": {"title": "n", "items": {"$ref": "#/properties/b"}}, "oneOf": [{"title": "o"}],
        "properties": {"a": {"$ref": "#/not"}, "b": {"$ref": "#/oneOf/0"}, "c": {"$ref": "#/oneOf"}, "d": {"$ref": "#/$defs/relaxed"}}, "$defs": {"relaxed": {}},
    }  # fmt: skip
    old = node_from_document(document)
    draft = relax.Draft(old)
    draft.drop(old.nid, "not")
    draft.convert(old.nid)
    relax.repair_references(old, draft.root)
    assert written(draft.root) == {
        "anyOf": [{"title": "o"}],
        "properties": {"a": {"$ref": "#/$defs/relaxed-2"}, "b": {"$ref": "#/anyOf/0"}, "c": {"$ref": "#/oneOf"}, "d": {"$ref": "#/$defs/relaxed"}},
        "$defs": {"relaxed": {}, "relaxed-2": {"title": "n", "items": {"$ref": "#/properties/b"}}},
    }


@pytest.mark.parametrize(
    ("pointer", "expected"),
    [
        ("/properties/propertyNames/type", ("/properties/propertyNames", "type")), ("/propertyNames/maxLength", ("", "propertyNames")),
        ("/properties/a", ("/properties/a", relax.FALSE)), ("/properties/b/items", ("/properties/b", "items")), ("/not", ("", "not")),
        ("/properties/b/contains", ("/properties/b", "contains")), ("/allOf/0/anyOf", ("/allOf/0", "anyOf")), ("/properties/c/items/type", ("/properties/c/items", "type")),
    ],
)  # fmt: skip
def test_a_keyword_location_names_its_target(pointer: str, expected: tuple[str, str]) -> None:
    schema = {
        "properties": {"propertyNames": {"type": "null"}, "a": False, "b": {"items": False, "contains": {"type": "null"}}, "c": {"items": {"type": "null"}}},
        "propertyNames": {"maxLength": 1}, "not": {}, "allOf": [{"anyOf": [False]}],
    }  # fmt: skip
    assert relax.locate(schema, pointer) == expected


def test_an_unknown_keyword_has_no_row(make_ctx: Any) -> None:
    model = SchemaModel(node_from_document({"multipleOf": 2}))
    group = relax.group_of("", "multipleOf", None, resolve_pointer(model, "").nid, [(0, 3)])
    with pytest.raises(relax.RelaxationError, match="multipleOf"):
        relax.candidates(group, model, make_ctx())
