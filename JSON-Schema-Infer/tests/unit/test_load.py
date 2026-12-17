"""The Schema_Loader: entry checks, dialect, keyword parsing and accounting, draft translation (tasks 15.4 to 15.6, 15.11)."""

from __future__ import annotations

import json
from typing import Any

import pytest

from jsinfer.core.schema_model import SchemaModel, SchemaNode, node_from_document, node_to_document
from jsinfer.io.emit import SCHEMA_URI, SchemaEmitter
from jsinfer.io.load import SchemaLoader, SchemaLoadError, translation_log
from jsinfer.io.validator import META_SCHEMAS, Validator
from jsinfer.kernel import adapter

VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)
EMITTER = SchemaEmitter()
D4, D6, D7, D19 = (META_SCHEMAS[d] for d in ("draft-04", "draft-06", "draft-07", "2019-09"))


def document_of(model: SchemaModel) -> Any:
    return node_to_document(model.root)


# --- 15.4 entry checks and dialect -----------------------------------------------------------


def test_a_schema_is_loaded_from_bytes_text_or_a_parsed_document() -> None:
    schema = {"type": "object", "properties": {"n": {"minimum": 2**70}}}
    text = json.dumps(schema)
    models = [LOADER.load(schema), LOADER.load(text), LOADER.load(text.encode("utf-8")), LOADER.load(b"\xef\xbb\xbf" + text.encode("utf-8"))]
    assert all(m == models[0] for m in models) and document_of(models[2]) == schema
    assert LOADER.load(True).root.boolean is True and LOADER.load("false").root.boolean is False and LOADER.load(b"{}").root.kw == {}


@pytest.mark.parametrize(
    ("source", "line", "col"),
    [(b'{"type": }', 1, 10), ('{\n  "type": "string",\n  "minLength": 1,\n}', 3, 17), (b"", 1, 1), ("{'a': 1}", 1, 2), (b'{"a": NaN}', 1, 7), (b"\xff", 1, 1), ("1 2", 1, 3)],
)
def test_input_that_is_not_json_fails_the_json_check_with_line_and_column(source: Any, line: int, col: int) -> None:
    with pytest.raises(SchemaLoadError) as raised:
        LOADER.load(source)
    assert (raised.value.check, raised.value.line, raised.value.col) == ("json", line, col)
    assert str(raised.value).startswith("json: ") and f"(line {line}, column {col})" in str(raised.value)


@pytest.mark.parametrize("source", ["[]", "3", '"schema"', "null", "1.5", b"[true]"])
def test_a_root_that_is_neither_an_object_nor_a_boolean_fails_the_root_check(source: Any) -> None:
    with pytest.raises(SchemaLoadError) as raised:
        LOADER.load(source)
    assert raised.value.check == "root" and raised.value.line is None


@pytest.mark.parametrize(
    "schema",
    [{"type": "strin"}, {"minLength": -1}, {"properties": []}, {"required": "a"}, {"$schema": D4, "required": []}, {"$schema": D7, "exclusiveMinimum": True},
     {"$schema": D4, "exclusiveMinimum": 1, "minimum": 0}, {"items": [True]}, {"properties": {"a": {"enum": 3}}}],  # fmt: skip
)
def test_a_document_that_fails_its_meta_schema_fails_the_meta_check(schema: Any) -> None:
    with pytest.raises(SchemaLoadError) as raised:
        LOADER.load(schema)
    assert raised.value.check == "meta" and "schema" in raised.value.message


@pytest.mark.parametrize("draft", ["draft-04", "draft-06", "draft-07", "2019-09", "2020-12"])
def test_the_dialect_is_read_from_every_form_of_the_draft_uri(draft: str) -> None:
    uri = META_SCHEMAS[draft].rstrip("#")
    bare = uri.split("://", 1)[1]
    # Array-form `items` is a schema in every draft but 2020-12, which tells the drafts apart.
    for form in (f"http://{bare}", f"https://{bare}", f"http://{bare}#", f"https://{bare}#"):
        model = LOADER.load({"$schema": form, "type": "array"})
        assert model.dialect_assumed is False and model.unsupported == [] and document_of(model) == {"type": "array"}
        tuple_form = {"$schema": form, "items": [{"type": "null"}]}
        if draft == "2020-12":
            with pytest.raises(SchemaLoadError):
                LOADER.load(tuple_form)
        else:
            assert document_of(LOADER.load(tuple_form)) == {"prefixItems": [{"type": "null"}]}


def test_an_absent_or_unknown_schema_uri_is_read_as_2020_12_and_recorded() -> None:
    absent = LOADER.load({"type": "null"})
    assert absent.dialect_assumed is True and absent.fully_supported and absent.unsupported == []
    for uri in ("https://example.test/my-dialect", "http://json-schema.org/draft-03/schema#", "https://json-schema.org/draft/next/schema", ""):
        unknown = LOADER.load({"$schema": uri, "type": "null", "prefixItems": [True]})
        assert unknown.dialect_assumed is True and unknown.unsupported == [("/$schema", "$schema")] and not unknown.fully_supported
        assert document_of(unknown) == {"type": "null", "prefixItems": [True]}
    assert LOADER.load(True).dialect_assumed is True


# --- 15.5 keywords and accounting ------------------------------------------------------------

EVERYTHING = {
    "$id": "https://example.test/e", "title": "t", "description": "d", "default": 1, "examples": [1], "deprecated": True, "readOnly": True, "writeOnly": False,
    "$comment": "c", "x-anything": {"k": [1]}, "x-": None,
    "type": ["object", "null"], "properties": {"a": True, "b": False}, "required": ["a"], "additionalProperties": {"type": "null"}, "patternProperties": {"^x": {}},
    "propertyNames": {"maxLength": 3}, "items": {"type": "integer"}, "prefixItems": [True], "contains": {"const": 1}, "enum": [1, None], "const": 1, "format": "date",
    "pattern": "^a", "minimum": 1, "maximum": 2, "exclusiveMinimum": 0, "exclusiveMaximum": 3, "minLength": 1, "maxLength": 2, "minItems": 1, "maxItems": 2,
    "minProperties": 1, "maxProperties": 2, "uniqueItems": True, "anyOf": [True], "oneOf": [False, {}], "allOf": [{}], "not": {}, "if": {}, "then": True, "else": False,
    "dependentRequired": {"a": ["b"]}, "$defs": {"d": {"$ref": "#/$defs/d"}}, "$ref": "#/$defs/d",
}  # fmt: skip


def test_every_supported_keyword_and_annotation_is_kept() -> None:
    model = LOADER.load(EVERYTHING)
    assert document_of(model) == EVERYTHING and model.fully_supported and model.ignored == []
    assert isinstance(model.root.kw["properties"]["a"], SchemaNode) and model.root.kw["properties"]["b"].boolean is False
    assert model.root.kw["oneOf"][0].boolean is False and isinstance(model.root.kw["$defs"]["d"], SchemaNode)
    assert model == SchemaModel(node_from_document(EVERYTHING))


@pytest.mark.parametrize(
    ("construct", "records"),
    [
        ({"multipleOf": 2}, [("/multipleOf", "multipleOf")]),
        ({"dependentSchemas": {"a": {"required": ["b"]}}}, [("/dependentSchemas", "dependentSchemas")]),
        ({"unevaluatedProperties": False}, [("/unevaluatedProperties", "unevaluatedProperties")]),
        ({"unevaluatedItems": False}, [("/unevaluatedItems", "unevaluatedItems")]),
        ({"minContains": 2, "maxContains": 3}, [("/maxContains", "maxContains"), ("/minContains", "minContains")]),
        ({"contentEncoding": "base64", "contentMediaType": "image/png", "contentSchema": {}},
         [("/contentEncoding", "contentEncoding"), ("/contentMediaType", "contentMediaType"), ("/contentSchema", "contentSchema")]),
        ({"$dynamicRef": "#node", "$dynamicAnchor": "node"}, [("/$dynamicAnchor", "$dynamicAnchor"), ("/$dynamicRef", "$dynamicRef")]),
        ({"$anchor": "top"}, [("/$anchor", "$anchor")]),
        ({"$ref": "https://example.test/other.json"}, [("/$ref", "$ref")]),
        ({"$ref": "other.json#/$defs/a"}, [("/$ref", "$ref")]),
        ({"$ref": "#anchor"}, [("/$ref", "$ref")]),
        ({"$ref": "#/$defs/missing"}, [("/$ref", "$ref")]),
        ({"$ref": "#/type"}, [("/$ref", "$ref")]),
        ({"properties": {"a": {"$id": "sub"}}}, [("/properties/a/$id", "$id")]),
        ({"properties": {"a": {"$anchor": "here"}}}, [("/properties/a/$anchor", "$anchor")]),
        ({"items": {"$schema": SCHEMA_URI}}, [("/items/$schema", "$schema")]),
        ({"$schema": D7, "dependencies": {"a": {"required": ["b"]}, "c": ["d"], "e": True}}, [("/dependencies/a", "dependencies"), ("/dependencies/e", "dependencies")]),
        ({"$schema": D19, "$recursiveRef": "#", "$recursiveAnchor": True}, [("/$recursiveAnchor", "$recursiveAnchor"), ("/$recursiveRef", "$recursiveRef")]),
        ({"anyOf": [{"type": "null"}, {"properties": {"p/q": {"multipleOf": 3}}}]}, [("/anyOf/1/properties/p~1q/multipleOf", "multipleOf")]),
    ],
    ids=lambda value: next(iter(value)) if isinstance(value, dict) else "",
)
def test_an_unsupported_construct_is_omitted_recorded_and_the_rest_is_loaded(construct: dict[str, Any], records: list[tuple[str, str]]) -> None:
    model = LOADER.load({"type": "object", "title": "kept", **construct})
    assert model.unsupported == records and not model.fully_supported and model.ignored == []
    document = document_of(model)
    assert document["type"] == "object" and document["title"] == "kept"
    assert all(keyword not in json.dumps(document) for _, keyword in records if keyword not in ("$id", "$schema", "dependencies"))
    if "dependencies" in construct:
        assert document["dependentRequired"] == {"c": ["d"]} and "dependencies" not in document
    EMITTER.emit(model)  # what was loaded can be written


def test_an_unknown_keyword_is_omitted_recorded_as_ignored_and_the_model_stays_fully_supported() -> None:
    model = LOADER.load({"markdownDescription": "m", "type": "string", "properties": {"a": {"foo": 1, "x-foo": 2, "$unknown": 3}}, "dependencies": {"a": ["b"]}, "X-upper": 1})
    assert model.ignored == [("/X-upper", "X-upper"), ("/dependencies", "dependencies"), ("/markdownDescription", "markdownDescription"),
                             ("/properties/a/$unknown", "$unknown"), ("/properties/a/foo", "foo")]  # fmt: skip
    assert model.fully_supported and model.unsupported == []
    assert document_of(model) == {"type": "string", "properties": {"a": {"x-foo": 2}}}


def test_a_name_is_not_a_keyword() -> None:
    schema = {
        "properties": {"multipleOf": {"type": "number"}, "$ref": {"type": "string"}, "markdownDescription": True, "$id": {}, "dependentSchemas": False},
        "patternProperties": {"unevaluatedItems": {}}, "$defs": {"$anchor": {}, "foo": {"$ref": "#/properties/$ref"}}, "dependentRequired": {"minContains": ["$dynamicRef"]},
        "required": ["multipleOf"], "enum": [{"multipleOf": 2, "foo": 1}], "const": {"$ref": "not a reference"}, "default": {"unevaluatedProperties": False},
    }  # fmt: skip
    model = LOADER.load(schema)
    assert model.fully_supported and model.ignored == [] and document_of(model) == schema


def test_a_pattern_the_validator_cannot_compile_is_loaded_and_refused_at_compilation() -> None:
    """The meta-schema does not judge a regular expression, so the loader keeps the Pattern; no verdict is ever given on it."""
    from jsinfer.io.validator import CompileError

    model = LOADER.load({"pattern": "("})
    assert model.fully_supported and document_of(model) == {"pattern": "("}
    with pytest.raises(CompileError):
        VALIDATOR.compile(json.loads(EMITTER.emit(model)))


def test_local_references_resolve_within_the_document_recursive_ones_included() -> None:
    schema = {
        "properties": {"self": {"$ref": "#"}, "name": {"type": "string"}, "same": {"$ref": "#/properties/name"}, "deep": {"$ref": "#/$defs/a/items/anyOf/1"},
                       "odd": {"$ref": "#/$defs/%C3%A9%20x~1y"}},
        "$defs": {"a": {"items": {"anyOf": [{"$ref": "#/$defs/a"}, {"type": "null"}]}}, "é x/y": True},
    }  # fmt: skip
    model = LOADER.load(schema)
    assert model.fully_supported and document_of(model) == schema
    assert model.resolve("/properties/self/$ref") == "#"
    # A reference into a part that was left out no longer resolves.
    partial = LOADER.load({"$ref": "#/dependentSchemas/a", "dependentSchemas": {"a": {}}, "items": {"$ref": "#/foo/x"}, "foo": {"x": {}}})
    assert partial.unsupported == [("/$ref", "$ref"), ("/dependentSchemas", "dependentSchemas"), ("/items/$ref", "$ref")]
    assert partial.ignored == [("/foo", "foo")] and document_of(partial) == {"items": {}}


# --- 15.6 draft translation ------------------------------------------------------------------


@pytest.mark.parametrize(
    ("schema", "expected", "log"),
    [
        ({"$schema": D7, "definitions": {"a": {"type": "null"}}, "$defs": None}, {"$defs": {"a": {"type": "null"}}}, [("definitions", "/definitions", "/$defs")]),
        ({"$schema": D7, "items": [{"type": "null"}, True]}, {"prefixItems": [{"type": "null"}, True]}, [("items", "/items", "/prefixItems")]),
        ({"$schema": D6, "items": [True], "additionalItems": {"type": "null"}}, {"prefixItems": [True], "items": {"type": "null"}},
         [("additionalItems", "/additionalItems", "/items"), ("items", "/items", "/prefixItems")]),
        ({"$schema": D19, "items": [True], "additionalItems": False}, {"prefixItems": [True], "items": False},
         [("additionalItems", "/additionalItems", "/items"), ("items", "/items", "/prefixItems")]),
        ({"$schema": D7, "dependencies": {"a": ["b", "c"], "d": []}}, {"dependentRequired": {"a": ["b", "c"], "d": []}},
         [("dependencies", "/dependencies/a", "/dependentRequired/a"), ("dependencies", "/dependencies/d", "/dependentRequired/d")]),
        ({"$schema": D4, "id": "https://example.test/x"}, {"$id": "https://example.test/x"}, [("id", "/id", "/$id")]),
        ({"$schema": D4, "minimum": 1, "exclusiveMinimum": True}, {"exclusiveMinimum": 1}, [("minimum", "/minimum", "/exclusiveMinimum")]),
        ({"$schema": D4, "maximum": 9, "exclusiveMaximum": True}, {"exclusiveMaximum": 9}, [("maximum", "/maximum", "/exclusiveMaximum")]),
        ({"$schema": D4, "minimum": 1, "exclusiveMinimum": False, "maximum": 9, "exclusiveMaximum": False}, {"minimum": 1, "maximum": 9}, []),
        ({"$schema": D4, "minimum": 1, "maximum": 9, "exclusiveMaximum": True}, {"minimum": 1, "exclusiveMaximum": 9}, [("maximum", "/maximum", "/exclusiveMaximum")]),
    ],
    ids=["definitions", "array items", "additionalItems", "2019-09 items", "dependencies", "id", "exclusiveMinimum true", "exclusiveMaximum true", "false flags", "mixed"],
)
def test_each_rewrite(schema: dict[str, Any], expected: dict[str, Any], log: list[tuple[str, str, str]]) -> None:
    schema = {key: value for key, value in schema.items() if value is not None}
    model = LOADER.load(schema)
    assert document_of(model) == expected and model.fully_supported and model.ignored == [] and not model.dialect_assumed
    assert translation_log(model) == log
    assert json.loads(EMITTER.emit(model))["$schema"] == SCHEMA_URI


def test_references_follow_the_rewrites() -> None:
    schema = {
        "$schema": D7,
        "definitions": {"a": {"items": [{"type": "string"}, {"type": "null"}], "additionalItems": {"type": "integer"}}, "é x": {"type": "boolean"}},
        "properties": {
            "first": {"$ref": "#/definitions/a/items/0"},
            "rest": {"$ref": "#/definitions/a/additionalItems"},
            "whole": {"$ref": "#/definitions/a"},
            "odd": {"$ref": "#/definitions/%C3%A9%20x"},
            "same": {"$ref": "#/properties/first"},
            "top": {"$ref": "#"},
        },
    }
    model = LOADER.load(schema)
    assert model.fully_supported
    properties = document_of(model)["properties"]
    assert properties == {
        "first": {"$ref": "#/$defs/a/prefixItems/0"}, "rest": {"$ref": "#/$defs/a/items"}, "whole": {"$ref": "#/$defs/a"},
        "odd": {"$ref": "#/$defs/%C3%A9%20x"}, "same": {"$ref": "#/properties/first"}, "top": {"$ref": "#"},
    }  # fmt: skip
    emitted = VALIDATOR.compile(json.loads(EMITTER.emit(model)))
    original = VALIDATOR.compile(schema)
    for instance in ({"first": "s"}, {"first": 1}, {"rest": 1}, {"rest": "s"}, {"whole": ["s", None, 3]}, {"whole": ["s", None, "x"]}, {"odd": True}, {"odd": 1}, {"top": {"first": 2}}):
        assert VALIDATOR.is_valid(emitted, instance) is VALIDATOR.is_valid(original, instance)


def test_what_the_declared_draft_ignores_is_discarded_and_recorded() -> None:
    lone = LOADER.load({"$schema": D7, "additionalItems": False, "items": {"type": "null"}, "properties": {"a": {"additionalItems": {"type": "null"}}}})
    assert lone.ignored == [("/additionalItems", "additionalItems"), ("/properties/a/additionalItems", "additionalItems")]
    assert document_of(lone) == {"items": {"type": "null"}, "properties": {"a": {}}} and lone.fully_supported
    for draft in (D4, D6, D7):
        siblings = LOADER.load({"$schema": draft, "properties": {"a": {"$ref": "#/definitions/d", "type": "string", "title": "t", "maxLength": 1}}, "definitions": {"d": {"minLength": 2}}})
        assert siblings.ignored == [("/properties/a/maxLength", "maxLength"), ("/properties/a/title", "title"), ("/properties/a/type", "type")]
        assert document_of(siblings) == {"properties": {"a": {"$ref": "#/$defs/d"}}, "$defs": {"d": {"minLength": 2}}}
        assert VALIDATOR.is_valid(VALIDATOR.compile(json.loads(EMITTER.emit(siblings))), {"a": 12345})
    kept = LOADER.load({"$schema": D19, "properties": {"a": {"$ref": "#/$defs/d", "type": "string", "maxLength": 1}}, "$defs": {"d": {"minLength": 1}}})
    assert kept.ignored == [] and document_of(kept)["properties"]["a"] == {"$ref": "#/$defs/d", "type": "string", "maxLength": 1}
    # A `$ref` at the root beside the definitions it points into: the definitions stay.
    rooted = LOADER.load({"$schema": D7, "$ref": "#/definitions/n", "definitions": {"n": {"type": "null"}}, "type": "string", "$comment": "c"})
    assert rooted.ignored == [("/type", "type")] and document_of(rooted) == {"$ref": "#/$defs/n", "$defs": {"n": {"type": "null"}}, "$comment": "c"}


def test_in_a_2020_12_schema_only_definitions_is_taken_over() -> None:
    model = LOADER.load({"$schema": SCHEMA_URI, "definitions": {"a": {}}, "dependencies": {"a": ["b"]}, "additionalItems": False, "id": "x"})
    assert translation_log(model) == [("definitions", "/definitions", "/$defs")] and document_of(model) == {"$defs": {"a": {}}}
    assert sorted(keyword for _, keyword in model.ignored) == ["additionalItems", "dependencies", "id"] and model.fully_supported


@pytest.mark.parametrize("uri", [None, SCHEMA_URI, "https://example.test/dialect"], ids=["absent", "2020-12", "unknown"])
def test_definitions_is_taken_as_defs_under_every_dialect(uri: str | None) -> None:
    schema: dict[str, Any] = {
        "properties": {"a": {"$ref": "#/definitions/text"}, "b": {"$ref": "#/definitions/list"}, "c": {"$ref": "#/$defs/own"}},
        "definitions": {"text": {"type": "string"}, "list": {"items": {"$ref": "#/definitions/text"}}, "own": {"type": "null"}},
        "$defs": {"own": {"type": "integer"}},
    }
    if uri is not None:
        schema["$schema"] = uri
    model = LOADER.load(schema)
    assert document_of(model) == {
        "properties": {"a": {"$ref": "#/$defs/text"}, "b": {"$ref": "#/$defs/list"}, "c": {"$ref": "#/$defs/own"}},
        "$defs": {"own": {"type": "integer"}, "text": {"type": "string"}, "list": {"items": {"$ref": "#/$defs/text"}}},
    }
    # The entry `$defs` already holds under the same name is the one a `#/$defs/own` reference means; the other is ignored.
    assert model.ignored == [("/definitions/own", "definitions")]
    assert model.unsupported == ([("/$schema", "$schema")] if uri and "example" in uri else [])
    assert translation_log(model) == [("definitions", "/definitions", "/$defs")]
    if uri != "https://example.test/dialect":
        original, emitted = VALIDATOR.compile(schema), VALIDATOR.compile(json.loads(EMITTER.emit(model)))
        for instance in ({"a": "s"}, {"a": 1}, {"b": ["s"]}, {"b": [1]}, {"c": 1}, {"c": None}, {}):
            assert VALIDATOR.is_valid(emitted, instance) is VALIDATOR.is_valid(original, instance)


NEWER = {
    "draft-04": {"const": 1, "contains": {"type": "string"}, "propertyNames": {"maxLength": 1}, "if": True, "then": False, "else": False,
                 "dependentRequired": {"a": ["b"]}, "prefixItems": [False], "format": "uuid", "$id": "https://example.test/new"},
    "draft-06": {"if": True, "then": False, "else": False, "dependentRequired": {"a": ["b"]}, "prefixItems": [False], "format": "iri"},
    "draft-07": {"dependentRequired": {"a": ["b"]}, "prefixItems": [False], "format": "duration"},
    "2019-09": {"prefixItems": [False]},
}
INSTANCES: list[Any] = [1, 2, "s", "", [1], ["s"], {"a": 1}, {"ab": 1}, {"a": 1, "b": 2}, {}, None, "not a uuid, an iri or a duration \x00 {{"]


@pytest.mark.parametrize("draft", sorted(NEWER))
def test_a_keyword_or_format_newer_than_the_declared_draft_is_discarded_and_recorded(draft: str) -> None:
    newer = NEWER[draft]
    schema = {"$schema": META_SCHEMAS[draft], "type": ["integer", "string", "array", "object", "null"], "maxLength": 40, **newer}
    model = LOADER.load(schema)
    assert model.ignored == sorted((f"/{keyword}", keyword) for keyword in newer)
    assert document_of(model) == {"type": ["integer", "string", "array", "object", "null"], "maxLength": 40} and model.fully_supported
    original, emitted = VALIDATOR.compile(schema), VALIDATOR.compile(json.loads(EMITTER.emit(model)))
    for instance in INSTANCES:
        assert VALIDATOR.is_valid(emitted, instance) is VALIDATOR.is_valid(original, instance), instance
    # The same keywords in a draft 2020-12 schema are constraints.
    assert LOADER.load({key: value for key, value in schema.items() if key not in ("$schema", "$id")}).ignored == []


@pytest.mark.parametrize("draft", ["draft-04", "draft-06", "draft-07"])
def test_what_defs_holds_besides_schemas_is_ignored_under_a_draft_that_does_not_know_it(draft: str) -> None:
    """The meta-schemas of these drafts let anything stand under `$defs`."""
    held = {"good": {"minLength": 1, "$defs": {"inner": 3}}, "text": "a description", "wrong": {"minLength": "x"}, "list": []}
    uses = {"a": {"$ref": "#/$defs/good"}, "b": {"$ref": "#/$defs/wrong"}}
    model = LOADER.load({"$schema": META_SCHEMAS[draft], "$defs": held, "properties": uses})
    assert document_of(model)["$defs"] == {"good": {"minLength": 1, "$defs": {}}} and document_of(model)["properties"] == {"a": {"$ref": "#/$defs/good"}, "b": {}}
    assert sorted(model.ignored) == [(f"/$defs/{name}", "$defs") for name in ("good/$defs/inner", "list", "text", "wrong")]
    assert model.unsupported == [("/properties/b/$ref", "$ref")]
    assert LOADER.load({"$schema": META_SCHEMAS[draft], "$defs": 5, "type": "null"}).ignored == [("/$defs", "$defs")]


@pytest.mark.parametrize("draft", ["draft-04", "draft-06", "draft-07"])
def test_an_annotation_of_the_wrong_type_is_ignored_under_a_draft_that_does_not_know_it(draft: str) -> None:
    for deprecated, kept in ((True, True), ("use b", False)):
        model = LOADER.load({"$schema": META_SCHEMAS[draft], "properties": {"a": {"type": "null", "deprecated": deprecated}}})
        assert document_of(model)["properties"]["a"] == {"type": "null", **({"deprecated": True} if kept else {})}
        assert model.ignored == ([] if kept else [("/properties/a/deprecated", "deprecated")]) and model.fully_supported
    wrong = {"examples": 1, "$comment": 2, "readOnly": "x", "writeOnly": 0}
    if draft == "draft-04":  # the later ones check some of these
        model = LOADER.load({"$schema": META_SCHEMAS[draft], **wrong})
        assert document_of(model) == {} and {keyword for _, keyword in model.ignored} == set(wrong)


@pytest.mark.parametrize("draft", ["draft-04", "draft-06", "draft-07"])
def test_a_root_id_with_a_fragment_is_ignored(draft: str) -> None:
    keyword = "id" if draft == "draft-04" else "$id"
    for given, kept in (("#field", False), ("http://example.test/s#part", False), ("http://example.test/s#", True), ("http://example.test/s", True)):
        model = LOADER.load({"$schema": META_SCHEMAS[draft], keyword: given, "type": "null"})
        assert document_of(model) == {**({"$id": given} if kept else {}), "type": "null"}
        assert model.ignored == ([] if kept else [(f"/{keyword}", keyword)]) and model.fully_supported
        assert VALIDATOR.meta_errors(json.loads(EMITTER.emit(model))) == []
    inner = LOADER.load({"$schema": META_SCHEMAS[draft], "properties": {"a": {keyword: "#field"}}})  # names a place a reference may mean
    assert inner.unsupported == [(f"/properties/a/{keyword}", keyword)] and inner.ignored == []


def test_annotations_and_defs_are_kept_though_newer_than_the_draft() -> None:
    schema = {"$schema": D4, "examples": [1], "$comment": "c", "readOnly": True, "writeOnly": False, "deprecated": True, "title": "t",
              "properties": {"a": {"$ref": "#/$defs/n"}}, "$defs": {"n": {"type": "null", "const": 5}}}  # fmt: skip
    model = LOADER.load(schema)
    assert model.ignored == [("/$defs/n/const", "const")]
    assert document_of(model) == {**{k: v for k, v in schema.items() if k != "$schema"}, "$defs": {"n": {"type": "null"}}}
    original, emitted = VALIDATOR.compile(schema), VALIDATOR.compile(json.loads(EMITTER.emit(model)))
    for instance in ({"a": None}, {"a": 5}, {}):
        assert VALIDATOR.is_valid(emitted, instance) is VALIDATOR.is_valid(original, instance)


def test_the_loaded_model_is_a_2020_12_model_with_the_original_verdicts() -> None:
    schema = {"$schema": D4, "type": "object", "properties": {"n": {"minimum": 0, "exclusiveMinimum": True}, "t": {"items": [{"type": "string"}], "additionalItems": False}},
              "dependencies": {"n": ["t"]}, "definitions": {"unused": {}}}  # fmt: skip
    model = LOADER.load(schema)
    emitted = json.loads(EMITTER.emit(model))
    assert emitted["$schema"] == SCHEMA_URI and VALIDATOR.meta_errors(emitted, "2020-12") == []
    again = LOADER.load(EMITTER.emit(model))
    assert again == model and translation_log(again) == []
    for instance in ({}, {"n": 0}, {"n": 1}, {"n": 1, "t": ["a"]}, {"n": 1, "t": ["a", "b"]}, {"t": [1]}, {"t": []}, 5):
        assert VALIDATOR.is_valid(VALIDATOR.compile(emitted), instance) is VALIDATOR.is_valid(VALIDATOR.compile(schema), instance)


def test_draft_04_integer_is_the_one_verdict_translation_cannot_preserve() -> None:
    """Recorded: under draft-04 a float with a zero fraction is not an `integer`; from draft-06 on it is.

    Draft 2020-12 has no keyword for the draft-04 meaning, so the emitted form
    of a draft-04 schema accepts `1.0` where the original rejects it. Every
    other number gets the same verdict.
    """
    schema = {"$schema": D4, "type": "integer"}
    original, emitted = VALIDATOR.compile(schema), VALIDATOR.compile(json.loads(EMITTER.emit(LOADER.load(schema))))
    assert VALIDATOR.is_valid(original, 1.0) is False and VALIDATOR.is_valid(emitted, 1.0) is True
    for instance in (1, 0, -3, 2**70, 1.5, "1", None):
        assert VALIDATOR.is_valid(original, instance) is VALIDATOR.is_valid(emitted, instance)
    # The loader says where it could only approximate, and nowhere else.
    noted = LOADER.load({"$schema": D4, "type": "integer", "properties": {"a": {"type": ["null", "integer"]}, "b": {"type": "number"}, "integer": {}}, "enum": ["integer"]})
    assert noted.approximated == [("/properties/a/type", "type"), ("/type", "type")] and noted.fully_supported
    assert LOADER.load({"$schema": D6, "type": "integer"}).approximated == [] and LOADER.load({"type": "integer"}).approximated == []
    for draft in (D6, D7, D19):
        assert VALIDATOR.is_valid(VALIDATOR.compile({"$schema": draft, "type": "integer"}), 1.0) is True


# --- 15.11 the adapter's Schema_Model entry --------------------------------------------------


def test_a_model_and_its_emitted_document_convert_to_equal_roots() -> None:
    guarded = {key: value for key, value in EVERYTHING.items() if key not in ("$ref", "$defs")}  # `d` refers to itself unguarded
    for schema in (guarded, {"type": ["string"], "required": ["b", "a"], "enum": [2, 1.0, 1]}, True, {"$defs": {"t": {"items": {"$ref": "#/$defs/t"}}}}):
        model = LOADER.load(schema)
        assert adapter.to_root(model) == adapter.to_root(EMITTER.layout(model)[0]) == adapter.to_root(json.loads(EMITTER.emit(model)))
        assert adapter.model_from_root(adapter.to_root(model)) == model


def test_an_x_annotation_is_kept_through_the_kernel() -> None:
    model = LOADER.load({"type": "string", "x-latent-type": {"name": "email", "p": 0.5}, "properties": {"a": {"x-key": ["id"], "title": "t"}}})
    back = adapter.model_from_root(adapter.to_root(model))
    assert back == model and back.root.kw["x-latent-type"] == {"name": "email", "p": 0.5} and back.root.kw["properties"]["a"].kw["x-key"] == ["id"]


def test_a_model_the_kernel_cannot_hold_is_refused_with_a_pointer_into_the_emitted_document() -> None:
    cyclic = LOADER.load({"$defs": {"b": {"allOf": [{"$ref": "#/$defs/a"}]}, "a": {"not": {"$ref": "#/$defs/b"}}}})
    with pytest.raises(adapter.KernelUnsupported) as raised:
        adapter.to_root(cyclic)
    assert (raised.value.pointer, raised.value.construct) == ("/$defs/a", "$ref to #/$defs/b on an unguarded cycle")
    for schema, pointer, construct in (
        ({"properties": {"self": {"$ref": "#"}}}, "/properties/self/$ref", "$ref"),
        ({"items": {"$ref": "#/properties/a"}, "properties": {"a": {}}}, "/items/$ref", "$ref"),
    ):
        with pytest.raises(adapter.KernelUnsupported) as raised:
            adapter.to_root(LOADER.load(schema))
        assert (raised.value.pointer, raised.value.construct) == (pointer, construct)
    outside = SchemaModel(node_from_document({"anyOf": [{"multipleOf": 2}]}))
    with pytest.raises(adapter.KernelUnsupported) as raised:
        adapter.to_root(outside)
    assert (raised.value.pointer, raised.value.construct) == ("/anyOf/0/multipleOf", "multipleOf")
