"""The adapter: JSON values, schema documents, oracles, and the entry points (tasks 7.3 and 7.4)."""

from __future__ import annotations

import math
import re
from typing import Any

import _dafny
import pytest

import jsinfer.kernel._generated.Json as Json
from jsinfer.kernel import adapter
from jsinfer.kernel.adapter import KernelRefused, KernelUnsupported
from tests.conftest import REPO_ROOT

BIG = 10**100 + 7

# ---------------------------------------------------------------------------
# JSON values (7.3)
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    "value",
    [None, True, False, 0, -1, BIG, -BIG, 0.5, -2.75, 1e-320, 5e-324, "", "a b \n", "é😀\U0010ffff"]
    + [[], {}, [1, [2, [3, {"k": []}]]], {"b": 1, "a": {"d": None, "c": [True]}}],
)
def test_a_value_comes_back_identical(value: Any) -> None:
    back = adapter.from_json(adapter.to_json(value))
    assert back == value and type(back) is type(value)


def test_numbers_are_exact_and_compare_by_number_value() -> None:
    one = adapter.to_json(1)
    assert adapter.to_json(1.0) == one and adapter.to_json(True) != one
    assert adapter.to_json(-0.0) == adapter.to_json(0) == adapter.to_json(0.0)
    assert adapter.to_json(1e3) == adapter.to_json(1000)
    assert adapter.to_json(0.1) != adapter.to_json(0.1 + 2**-56)
    assert adapter.to_json(0.1).n == _dafny.BigRational(3602879701896397, 36028797018963968)
    assert adapter.to_json(BIG).n == _dafny.BigRational(BIG, 1)
    for value, expected in ((1.0, 1), (-0.0, 0), (1e3, 1000), (2.0**70, 2**70), (1.7976931348623157e308, int(1.7976931348623157e308))):
        back = adapter.from_json(adapter.to_json(value))
        assert back == expected and type(back) is int
    assert math.copysign(1, adapter.from_json(adapter.to_json(-0.0))) == 1


def test_a_boolean_is_not_a_number() -> None:
    assert adapter.to_json(True) == Json.Json_Bool(True) and adapter.to_json(False) == Json.Json_Bool(False)
    assert adapter.from_json(adapter.to_json(True)) is True


def test_a_string_is_a_sequence_of_scalar_values() -> None:
    held = adapter.to_json("a😀\U0010ffff")
    assert len(held.s) == 3
    assert [ord(c) for c in held.s.Elements] == [0x61, 0x1F600, 0x10FFFF]


def test_object_members_are_sorted_by_key_in_code_point_order() -> None:
    # U+FF5E sorts before U+1F600 by code point and after it by UTF-16 code unit.
    keys = ["😀", "～", "b", "a", "B", "", "aa"]
    held = adapter.to_json({key: None for key in keys})
    assert [adapter._str(key) for key, _ in held.members.Elements] == ["", "B", "a", "aa", "b", "～", "😀"]
    assert adapter.to_json({"b": 1, "a": 2}) == adapter.to_json({"a": 2, "b": 1})
    assert adapter._K.WellFormedValue(held) is True


@pytest.mark.parametrize(
    "value",
    [math.nan, math.inf, -math.inf, (1, 2), {1, 2}, b"a", object(), {1: "a"}, {"a": {None: 1}}, [math.nan], "\ud800", {"\udfff": 1}],
    ids=repr,
)
def test_a_value_outside_json_raises_type_error(value: Any) -> None:
    with pytest.raises(TypeError):
        adapter.to_json(value)


def test_conversion_works_at_the_ingestors_nesting_depth_and_beyond() -> None:
    for depth in (13, 200):
        value: Any = 1.5
        for level in range(depth):
            value = [value] if level % 2 else {"k": value, "j": [level]}
        assert adapter.from_json(adapter.to_json(value)) == value


# ---------------------------------------------------------------------------
# Schema documents (7.4)
# ---------------------------------------------------------------------------

EVERYTHING = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "$id": "https://example.test/s",
    "title": "t",
    "description": "d",
    "default": {"b": 1, "a": [1.5]},
    "examples": [1, "a"],
    "deprecated": False,
    "readOnly": True,
    "writeOnly": False,
    "$comment": "c",
    "x-provenance": {"k": [1]},
    "type": ["object", "null"],
    "properties": {
        "b": {"type": "string", "minLength": 1, "maxLength": 9, "format": "date", "pattern": "^a$"},
        "a": {"$ref": "#/$defs/n~1m~0"},
    },
    "required": ["b", "a"],
    "additionalProperties": False,
    "patternProperties": {"^x": True, "^[a-c]+$": {"title": "inner"}},
    "propertyNames": {"maxLength": 5},
    "items": {"type": "integer", "minimum": 0, "maximum": 1.5, "exclusiveMinimum": -1, "exclusiveMaximum": BIG},
    "prefixItems": [True, {"const": {"b": 1, "a": 2}}],
    "contains": {"enum": [1, "a", None, {"z": 1, "y": 2}]},
    "minItems": 0,
    "maxItems": 3,
    "minProperties": 0,
    "maxProperties": 9,
    "uniqueItems": True,
    "anyOf": [{}],
    "oneOf": [{"type": "null"}, False],
    "allOf": [True],
    "not": False,
    "if": {},
    "then": {"const": None},
    "else": {"const": 0},
    "dependentRequired": {"b": ["a"], "a": []},
    "$defs": {"n/m~": {"type": "array", "items": {"$ref": "#/$defs/n~1m~0"}}, "other": True},
}


def test_a_document_with_every_keyword_comes_back_equal() -> None:
    root = adapter.to_root(EVERYTHING)
    assert adapter.from_root(root) == EVERYTHING
    assert adapter.to_root(adapter.from_root(root)) == root


@pytest.mark.parametrize("schema", [True, False, {}, {"type": "null"}, {"$defs": {"a": False}}])
def test_small_documents_come_back_equal(schema: Any) -> None:
    assert adapter.from_root(adapter.to_root(schema)) == schema


def test_what_the_round_trip_normalizes() -> None:
    assert adapter.from_root(adapter.to_root({"type": ["string"]})) == {"type": "string"}
    assert adapter.from_root(adapter.to_root({"$defs": {}})) == {}
    assert adapter.from_root(adapter.to_root({"minLength": 2.0, "minimum": 1.0})) == {"minLength": 2, "minimum": 1}
    assert adapter.from_root(adapter.to_root({"required": ["b", "a"]})) == {"required": ["b", "a"]}


def test_values_inside_enum_and_const_are_sorted_by_key() -> None:
    root = adapter.to_root({"const": {"b": 1, "a": 2}, "enum": [{"d": 1, "c": 2}]})
    assert adapter.to_root({"const": {"a": 2, "b": 1}, "enum": [{"c": 2, "d": 1}]}) == root
    assert adapter._K.WellFormedRoot(root) is True


@pytest.mark.parametrize(
    ("schema", "pointer", "construct"),
    [
        # a keyword outside the Kernel_Fragment
        ({"multipleOf": 2}, "/multipleOf", "multipleOf"),
        ({"properties": {"a": {"unevaluatedProperties": False}}}, "/properties/a/unevaluatedProperties", "unevaluatedProperties"),
        ({"markdownDescription": "m"}, "/markdownDescription", "markdownDescription"),
        ({"allOf": [True, {"minContains": 1}]}, "/allOf/1/minContains", "minContains"),
        # a reference of another form, or to a missing entry
        ({"$ref": "#"}, "/$ref", "$ref"),
        ({"$ref": "#/properties/a", "properties": {"a": True}}, "/$ref", "$ref"),
        ({"$ref": "https://example.test/s"}, "/$ref", "$ref"),
        ({"$ref": "#/$defs/a/items", "$defs": {"a": {"items": True}}}, "/$ref", "$ref"),
        ({"items": {"$ref": "#/$defs/gone"}, "$defs": {"a": True}}, "/items/$ref", "$ref"),
        ({"$defs": {"a": {"$ref": "#/$defs/gone"}}}, "/$defs/a/$ref", "$ref"),
        # `$defs`, `$schema`, `$id` below the root
        ({"items": {"$defs": {}}}, "/items/$defs", "$defs"),
        ({"not": {"$schema": "x"}}, "/not/$schema", "$schema"),
        ({"$defs": {"a": {"$id": "x"}}}, "/$defs/a/$id", "$id"),
        # a value of the wrong shape for its keyword
        ({"type": 3}, "/type", "type"),
        ({"type": ["string", 3]}, "/type", "type"),
        ({"type": "float"}, "/type", "type"),
        ({"type": []}, "/type", "type"),
        ({"type": ["null", "null"]}, "/type", "type"),
        ({"properties": []}, "/properties", "properties"),
        ({"properties": {"a/b": 3}}, "/properties/a~1b", "schema"),
        ({"required": "a"}, "/required", "required"),
        ({"required": ["a", "a"]}, "/required", "required"),
        ({"items": [True]}, "/items", "schema"),
        ({"prefixItems": []}, "/prefixItems", "prefixItems"),
        ({"anyOf": []}, "/anyOf", "anyOf"),
        ({"oneOf": {}}, "/oneOf", "oneOf"),
        ({"enum": 1}, "/enum", "enum"),
        ({"enum": [math.nan]}, "/enum", "enum"),
        ({"const": math.inf}, "/const", "const"),
        ({"format": 1}, "/format", "format"),
        ({"pattern": ["a"]}, "/pattern", "pattern"),
        ({"minimum": "1"}, "/minimum", "minimum"),
        ({"maximum": True}, "/maximum", "maximum"),
        ({"minLength": -1}, "/minLength", "minLength"),
        ({"maxItems": 1.5}, "/maxItems", "maxItems"),
        ({"minProperties": True}, "/minProperties", "minProperties"),
        ({"uniqueItems": 1}, "/uniqueItems", "uniqueItems"),
        ({"dependentRequired": {"a": "b"}}, "/dependentRequired", "dependentRequired"),
        ({"dependentRequired": {"a": ["b", "b"]}}, "/dependentRequired", "dependentRequired"),
        ({"title": math.nan}, "/title", "title"),
        ({"$defs": []}, "/$defs", "$defs"),
        ({"$defs": {"a": 1}}, "/$defs/a", "schema"),
        (3, "", "schema"),
        (None, "", "schema"),
        # not Guarded: a reference on the cycle is named
        ({"$defs": {"a": {"$ref": "#/$defs/a"}}}, "/$defs/a", "$ref to #/$defs/a on an unguarded cycle"),
        (
            {"$defs": {"a": {"$ref": "#/$defs/b"}, "b": {"allOf": [{"$ref": "#/$defs/c"}]}, "c": {"not": {"$ref": "#/$defs/b"}}}},
            "/$defs/b",
            "$ref to #/$defs/c on an unguarded cycle",
        ),
    ],
)
def test_kernel_unsupported_names_the_pointer_and_the_construct(schema: Any, pointer: str, construct: str) -> None:
    with pytest.raises(KernelUnsupported) as raised:
        adapter.to_root(schema)
    assert (raised.value.pointer, raised.value.construct) == (pointer, construct)
    assert construct in str(raised.value)


def test_a_reference_is_a_uri_reference_with_its_fragment_percent_encoded() -> None:
    schema = {"$ref": "#/$defs/%C3%A9%20x~1y%22", "$defs": {'é x/y"': {"type": "null"}}}
    root = adapter.to_root(schema)
    assert adapter.from_root(root) == schema
    assert adapter.check(root, adapter.to_json(1), adapter.oracles(Recorder())) == ("/$defs/é x~1y\"/type", "")
    # An unusual but valid encoding is read; it is written back in the usual one.
    assert adapter.from_root(adapter.to_root({"$ref": "#/$defs/%61", "$defs": {"a": True}})) == {"$ref": "#/$defs/a", "$defs": {"a": True}}
    for bad in ("#/$defs/é x~1y", "#/$defs/a b", "#/$defs/%C3", "#/$defs/%ZZ", "#/$defs/a%2Fb", "#/$defs/%FF", '#/$defs/"'):
        with pytest.raises(KernelUnsupported) as raised:
            adapter.to_root({"$ref": bad, "$defs": {"é x/y": True, "a b": True, "a/b": True, '"': True}})
        assert (raised.value.pointer, raised.value.construct) == ("/$ref", "$ref")


def test_a_guarded_cycle_is_supported() -> None:
    schema = {"$ref": "#/$defs/tree", "$defs": {"tree": {"properties": {"kids": {"items": {"$ref": "#/$defs/tree"}}}}}}
    assert adapter.from_root(adapter.to_root(schema)) == schema


class Recorder:
    def __init__(self, fail: bool = False) -> None:
        self.calls: list[tuple[str, str, str]] = []
        self.fail = fail

    def satisfies_format(self, fmt: str, text: str) -> bool:
        self.calls.append(("format", fmt, text))
        if self.fail:
            raise RuntimeError("no verdict")
        return text == "good"

    def matches_pattern(self, pattern: str, text: str) -> bool:
        self.calls.append(("pattern", pattern, text))
        return text.startswith(pattern)


def test_an_oracle_is_asked_once_per_distinct_pair_of_arguments() -> None:
    source = Recorder()
    oracle = adapter.oracles(source)
    root = adapter.to_root({"items": {"format": "date", "pattern": "g"}})
    value = adapter.to_json(["good", "good", "good"])
    assert adapter.check(root, value, oracle) is None
    assert adapter.check(root, value, oracle) is None
    assert source.calls == [("format", "date", "good"), ("pattern", "g", "good")]
    assert adapter.check(root, adapter.to_json(["good", "bad"]), oracle) == ("/items/format", "/1")
    assert source.calls[2:] == [("format", "date", "bad")]
    # The same strings under the other oracle, or in the other order, are other pairs.
    assert adapter.check(adapter.to_root({"format": "good"}), adapter.to_json("date"), oracle) == ("/format", "")
    assert source.calls[3:] == [("format", "good", "date")]


def test_an_oracle_exception_passes_through_and_is_not_kept() -> None:
    source = Recorder(fail=True)
    oracle = adapter.oracles(source)
    root, value = adapter.to_root({"format": "date"}), adapter.to_json("good")
    for _ in range(2):
        with pytest.raises(RuntimeError, match="no verdict"):
            adapter.check(root, value, oracle)
    assert source.calls == [("format", "date", "good")] * 2
    source.fail = False
    assert adapter.check(root, value, oracle) is None
    assert adapter.check(root, value, oracle) is None
    assert len(source.calls) == 3


def test_an_oracle_answer_that_is_not_a_boolean_is_refused() -> None:
    class Loose:
        def satisfies_format(self, fmt: str, text: str) -> Any:
            return 1

        matches_pattern = satisfies_format

    with pytest.raises(TypeError):
        adapter.check(adapter.to_root({"format": "date"}), adapter.to_json("a"), adapter.oracles(Loose()))


MIXED = {
    "type": "object",
    "properties": {"a": {"type": "string", "minLength": 1}},
    "oneOf": [{"required": ["a"]}, {"maxProperties": 0}],
    "not": {"minProperties": 5},
    "if": {"required": ["b"]},
    "then": {"maxProperties": 3},
    "$defs": {"plain": {"minimum": 0}, "negated": {"minimum": 0}},
    "allOf": [{"$ref": "#/$defs/plain"}, {"not": {"$ref": "#/$defs/negated"}}],
}


@pytest.mark.parametrize(
    ("pointer", "answer"),
    [
        ("/type", True),
        ("/properties/a/minLength", True),
        ("/properties/a/type", True),
        ("/then/maxProperties", True),
        ("/$defs/plain/minimum", True),
        ("/allOf/0/$ref", True),
        ("/oneOf/0/required/0", False),
        ("/oneOf/1/maxProperties", False),
        ("/not/minProperties", False),
        ("/if/required/0", False),
        ("/allOf/1/not/$ref", False),
        # an entry referred to from inside a `not`
        ("/$defs/negated/minimum", False),
    ],
)
def test_is_monotone(pointer: str, answer: bool) -> None:
    root = adapter.to_root(MIXED)
    assert adapter.is_monotone(root, pointer) is answer
    removed = adapter.remove_at(root, pointer)
    assert adapter.keyword_count(removed) == adapter.keyword_count(root) - 1
    if answer:
        assert adapter.widens(root, removed) is True


def test_strip_removes_a_title_and_keeps_format() -> None:
    schema = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "t",
        "format": "date",
        "x-note": 1,
        "properties": {"a": {"description": "d", "format": "email", "default": 1}},
        "$defs": {"e": {"$comment": "c", "minimum": 0}},
    }
    stripped = adapter.strip(adapter.to_root(schema))
    assert adapter.from_root(stripped) == {
        "format": "date",
        "properties": {"a": {"format": "email"}},
        "$defs": {"e": {"minimum": 0}},
    }
    assert adapter.strip(stripped) == stripped


def test_a_declared_error_value_raises_kernel_refused() -> None:
    root = adapter.to_root({"type": "string"})
    for call in (lambda: adapter.remove_at(root, "/minLength"), lambda: adapter.is_monotone(root, "/properties/a")):
        with pytest.raises(KernelRefused) as raised:
            call()
        assert raised.value.error == "BadPointer" and str(raised.value) == "BadPointer"
    assert adapter.join(root, root) == root
    with pytest.raises(KernelRefused) as raised:
        adapter.join(root, adapter.to_root({"minLength": 1}))
    assert raised.value.error == "NotNaive"
    with pytest.raises(KernelRefused) as raised:
        adapter.join(adapter.to_root({"type": "null", "$defs": {"a": True}}), adapter.naive_of(adapter.to_json(None)))
    assert raised.value.error == "NotNaive"
    with pytest.raises(ValueError, match="JSON Pointer"):
        adapter.remove_at(root, "type")


def test_pointers_are_escaped_both_ways() -> None:
    root = adapter.to_root({"properties": {"a/b~c": {"type": "null"}}})
    assert adapter.check(root, adapter.to_json({"a/b~c": 1}), adapter.oracles(Recorder())) == (
        "/properties/a~1b~0c/type",
        "/a~1b~0c",
    )
    assert adapter.from_root(adapter.remove_at(root, "/properties/a~1b~0c/type")) == {"properties": {"a/b~c": {}}}


def test_the_adapter_is_one_short_module_and_the_only_importer_of_the_compiled_kernel() -> None:
    source = REPO_ROOT / "src" / "jsinfer"
    assert len((source / "kernel" / "adapter.py").read_text(encoding="utf-8").splitlines()) < 300
    importers = [
        path.relative_to(source).as_posix()
        for path in sorted(source.rglob("*.py"))
        if "_generated" not in path.parts
        and re.search(r"^\s*(?:import|from)\s+\S*_generated", path.read_text(encoding="utf-8"), re.MULTILINE)
    ]
    assert importers == ["kernel/adapter.py"]
