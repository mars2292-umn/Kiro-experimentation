"""The compiled Kernel, called at its public surface (task 7.2).

Values are built with the adapter where they are well-formed. The malformed
ones are built by hand from the compiled types, because the adapter cannot
produce them: they show that every entry point answers a bad input with a
declared error value and raises nothing.
"""

from __future__ import annotations

from typing import Any

import _dafny
import pytest

import jsinfer.kernel._generated.Api as Api
import jsinfer.kernel._generated.Json as Json
import jsinfer.kernel._generated.Schema as Schema
from jsinfer.kernel import adapter

K = Api.default__


class Stub:
    """A Format holds for strings that start with "ok"; a Pattern matches the strings that contain it."""

    def satisfies_format(self, fmt: str, text: str) -> bool:
        return text.startswith("ok")

    def matches_pattern(self, pattern: str, text: str) -> bool:
        return pattern in text


ORACLES = adapter.oracles(Stub())

RECURSIVE = {"items": {"$ref": "#/$defs/t"}, "$defs": {"t": {"type": "array", "items": {"$ref": "#/$defs/t"}}}}
CONDITIONAL = {"if": {"type": "string"}, "then": {"minLength": 1}, "else": {"type": "null"}}

# One schema per keyword: a value it accepts, a value it rejects, and the
# pointers the rejection names (the failing keyword in the document, then the
# failing part of the value).
KEYWORD_CASES: list[tuple[Any, Any, Any, tuple[str, str]]] = [
    ({"type": "string"}, "a", 1, ("/type", "")),
    ({"type": ["integer", "null"]}, 2.0, 2.5, ("/type", "")),
    ({"properties": {"a": {"type": "string"}}}, {"a": "x"}, {"a": 1}, ("/properties/a/type", "/a")),
    ({"required": ["a"]}, {"a": 1}, {}, ("/required", "")),
    ({"properties": {"a": True}, "additionalProperties": False}, {"a": 1}, {"a": 1, "b": 2}, ("/additionalProperties", "/b")),
    ({"patternProperties": {"x": {"type": "null"}}}, {"ax": None, "b": 1}, {"ax": 1}, ("/patternProperties/x/type", "/ax")),
    ({"propertyNames": {"maxLength": 1}}, {"a": 1}, {"ab": 1}, ("/propertyNames", "")),
    ({"items": {"type": "integer"}}, [1, 2.0], [1, "a"], ("/items/type", "/1")),
    ({"prefixItems": [{"type": "string"}, {"type": "null"}]}, ["a", None, 3], ["a", 1], ("/prefixItems/1/type", "/1")),
    ({"contains": {"const": 1}}, [0, 1], [0], ("/contains", "")),
    ({"enum": [1, "a", {"k": [1.0]}]}, {"k": [1]}, 2, ("/enum", "")),
    ({"const": 1}, 1.0, True, ("/const", "")),
    ({"format": "date"}, "ok1", "bad", ("/format", "")),
    ({"pattern": "b"}, "abc", "xyz", ("/pattern", "")),
    ({"minimum": 1}, 1, 0.5, ("/minimum", "")),
    ({"maximum": 1}, 1, 1.5, ("/maximum", "")),
    ({"exclusiveMinimum": 1}, 2, 1, ("/exclusiveMinimum", "")),
    ({"exclusiveMaximum": 1}, 0, 1, ("/exclusiveMaximum", "")),
    ({"minLength": 2}, "😀😀", "😀", ("/minLength", "")),
    ({"maxLength": 1}, "😀", "ab", ("/maxLength", "")),
    ({"minItems": 1}, [1], [], ("/minItems", "")),
    ({"maxItems": 1}, [1], [1, 2], ("/maxItems", "")),
    ({"minProperties": 1}, {"a": 1}, {}, ("/minProperties", "")),
    ({"maxProperties": 1}, {"a": 1}, {"a": 1, "b": 2}, ("/maxProperties", "")),
    ({"uniqueItems": True}, [1, "1", [1]], [1, 1.0], ("/uniqueItems", "")),
    ({"anyOf": [{"type": "string"}, {"type": "null"}]}, None, 1, ("/anyOf", "")),
    ({"oneOf": [{"type": "number"}, {"type": "integer"}]}, 1.5, 1, ("/oneOf", "")),
    ({"allOf": [{"type": "number"}, {"minimum": 1}]}, 1, 0, ("/allOf/1/minimum", "")),
    ({"not": {"type": "null"}}, 1, None, ("/not", "")),
    (CONDITIONAL, "a", "", ("/then/minLength", "")),
    (CONDITIONAL, None, 1, ("/else/type", "")),
    ({"dependentRequired": {"a": ["b"]}}, {"a": 1, "b": 2}, {"a": 1}, ("/dependentRequired", "")),
    ({"$ref": "#/$defs/s", "$defs": {"s": {"type": "string"}}}, "a", 1, ("/$defs/s/type", "")),
    (RECURSIVE, [[], [[]]], [[1]], ("/$defs/t/type", "/0/0")),
]


def keyword_id(case: tuple[Any, Any, Any, tuple[str, str]]) -> str:
    return case[3][0].rsplit("/", 1)[-1] + "-" + next(iter(case[0]))


@pytest.mark.parametrize("case", KEYWORD_CASES, ids=keyword_id)
def test_check_accepts_and_rejects_one_example_per_keyword(case: tuple[Any, Any, Any, tuple[str, str]]) -> None:
    schema, accepted, rejected, pointers = case
    root = adapter.to_root(schema)
    assert adapter.check(root, adapter.to_json(accepted), ORACLES) is None
    assert adapter.check(root, adapter.to_json(rejected), ORACLES) == pointers


def test_every_keyword_of_the_fragment_has_a_case() -> None:
    covered = {key for schema, *_ in KEYWORD_CASES for key in schema} | {"$defs"}
    assert covered >= set(adapter._CONVERT) | {"$defs"}


def test_check_of_the_boolean_schemas() -> None:
    for value in (None, 1, "a", [], {}):
        assert adapter.check(adapter.to_root(True), adapter.to_json(value), ORACLES) is None
        assert adapter.check(adapter.to_root(False), adapter.to_json(value), ORACLES) == ("", "")


def test_check_all_answers_for_each_value_what_check_answers() -> None:
    values = [json for _, accepted, rejected, _ in KEYWORD_CASES for json in (accepted, rejected)]
    converted = [adapter.to_json(value) for value in values]
    for schema in [case[0] for case in KEYWORD_CASES] + [True, False]:
        root = adapter.to_root(schema)
        verdicts = [K.Check(root, value, ORACLES).value for value in converted]
        together = [result.value for result in K.CheckAll(root, _dafny.SeqWithoutIsStrInference(converted), ORACLES).value.Elements]
        assert together == verdicts and [v.is_Accept for v in verdicts] == [a is None for a in adapter.check_all(root, converted, ORACLES)]
    assert adapter.check_all(adapter.to_root(True), [], ORACLES) == []
    many = adapter.check_all(adapter.to_root({"maximum": 9}), [adapter.to_json(i) for i in range(5000)], ORACLES)
    assert many[:10] == [None] * 10 and many[10:] == [("/maximum", "")] * 4990


def test_check_reports_the_first_failure_in_the_fixed_order() -> None:
    root = adapter.to_root({"type": "string", "minLength": 3, "pattern": "z"})
    assert adapter.check(root, adapter.to_json("ab"), ORACLES) == ("/pattern", "")
    assert adapter.check(root, adapter.to_json(7), ORACLES) == ("/type", "")


def test_join_of_two_examples() -> None:
    first = adapter.naive_of(adapter.to_json({"a": 1, "b": [1, "x"]}))
    second = adapter.naive_of(adapter.to_json({"a": 1.5, "c": None}))
    assert adapter.from_root(first) == {
        "type": "object",
        "properties": {"a": {"type": "integer"}, "b": {"type": "array", "items": {"type": ["integer", "string"]}}},
        "required": ["a", "b"],
    }
    joined = adapter.join(first, second)
    assert adapter.from_root(joined) == {
        "type": "object",
        "properties": {
            "a": {"type": "number"},
            "b": {"type": "array", "items": {"type": ["integer", "string"]}},
            "c": {"type": "null"},
        },
        "required": ["a"],
    }
    assert adapter.join(second, first) == joined
    assert adapter.join(joined, first) == joined
    for value in ({"a": 1, "b": [1, "x"]}, {"a": 1.5, "c": None}):
        assert adapter.check(joined, adapter.to_json(value), ORACLES) is None


def test_join_of_an_empty_array_and_a_filled_one() -> None:
    empty, filled = (adapter.naive_of(adapter.to_json(value)) for value in ([], [None]))
    assert adapter.from_root(empty) == {"type": "array"}
    assert adapter.from_root(adapter.join(empty, filled)) == {"type": "array", "items": {"type": "null"}}


@pytest.mark.parametrize(
    ("old", "new", "answer"),
    [
        ({"minimum": 5}, {"minimum": 3}, True),
        ({"minimum": 3}, {"minimum": 5}, False),
        ({"type": "string", "maxLength": 3}, {"type": "string"}, True),
        ({"type": "string"}, {"type": "string", "maxLength": 3}, False),
        ({"type": "string"}, {"type": ["string", "null"]}, True),
        ({"const": 1}, {"enum": [1, 2]}, True),
        ({"enum": [1, 2]}, {"const": 1}, False),
        ({"oneOf": [{"type": "string"}, {"minLength": 1}]}, {"anyOf": [{"type": "string"}, {"minLength": 1}]}, True),
        ({"not": {"minimum": 5}}, {"not": {"minimum": 3}}, False),
        ({"required": ["a", "b"]}, {"required": ["a"]}, True),
        (False, {"type": "null"}, True),
        (True, False, False),
        (RECURSIVE, RECURSIVE, True),
    ],
)
def test_widens_yes_and_no(old: Any, new: Any, answer: bool) -> None:
    assert adapter.widens(adapter.to_root(old), adapter.to_root(new)) is answer


def test_keyword_count_and_removal() -> None:
    root = adapter.to_root({"type": "string", "minLength": 1, "required": ["a", "b"], "not": {"maxLength": 9}})
    assert adapter.keyword_count(root) == 6
    smaller = adapter.remove_at(root, "/minLength")
    assert adapter.from_root(smaller) == {"type": "string", "required": ["a", "b"], "not": {"maxLength": 9}}
    assert adapter.keyword_count(smaller) == 5
    assert adapter.widens(root, smaller) is True


# ---------------------------------------------------------------------------
# Declared error values
# ---------------------------------------------------------------------------


def text(value: str) -> Any:
    return _dafny.SeqWithoutIsStrInference(map(_dafny.CodePoint, value))


EMPTY = Schema.default__.EmptyKeywords
ANYTHING = Schema.Root_Root(Schema.Schema_True(), _dafny.Map({}))
# `minLength: -1`
NEGATIVE = Schema.Root_Root(Schema.Schema_Node(EMPTY._replace(minLength=Schema.Option_Some(-1))), _dafny.Map({}))
# An entry that refers to itself outside every guard.
LOOP = Schema.Root_Root(
    Schema.Schema_True(), _dafny.Map({text("a"): Schema.Schema_Node(EMPTY._replace(ref=Schema.Option_Some(text("a"))))})
)
# A reference to an entry the document does not hold.
DANGLING = Schema.Root_Root(Schema.Schema_Node(EMPTY._replace(ref=Schema.Option_Some(text("gone")))), _dafny.Map({}))
# An object with its keys out of order, and one with a key twice.
UNSORTED = Json.Json_Obj(_dafny.SeqWithoutIsStrInference([(text("b"), Json.Json_Null()), (text("a"), Json.Json_Null())]))
REPEATED = Json.Json_Obj(_dafny.SeqWithoutIsStrInference([(text("a"), Json.Json_Null()), (text("a"), Json.Json_Null())]))
NULL = Json.Json_Null()
POINTER = _dafny.SeqWithoutIsStrInference([text("minLength")])


def error(result: Any) -> str:
    assert result.is_Err, result
    return type(result.error).__name__.removeprefix("Error_")


def test_the_declared_error_values_are_these_five() -> None:
    names = sorted(type(value).__name__ for value in Api.Error.AllSingletonConstructors)
    assert names == ["Error_BadPointer", "Error_NotGuarded", "Error_NotNaive", "Error_NotWellFormed", "Error_Refused"]


def test_not_well_formed_is_returned_for_a_malformed_document_or_value() -> None:
    assert K.WellFormedRoot(NEGATIVE) is False and K.WellFormedKeywords(NEGATIVE.schema.keywords) is False
    assert K.WellFormedValue(UNSORTED) is False and K.WellFormedValue(REPEATED) is False
    assert error(K.Guard(NEGATIVE)) == "NotWellFormed"
    assert error(K.Check(NEGATIVE, NULL, ORACLES)) == "NotWellFormed"
    assert error(K.Check(ANYTHING, UNSORTED, ORACLES)) == "NotWellFormed"
    assert error(K.Check(ANYTHING, REPEATED, ORACLES)) == "NotWellFormed"
    assert error(K.CheckAll(NEGATIVE, _dafny.SeqWithoutIsStrInference([NULL]), ORACLES)) == "NotWellFormed"
    accepted, refused = K.CheckAll(ANYTHING, _dafny.SeqWithoutIsStrInference([NULL, UNSORTED]), ORACLES).value.Elements
    assert accepted.value.is_Accept and error(refused) == "NotWellFormed"
    assert error(K.NaiveOf(UNSORTED)) == "NotWellFormed"
    assert error(K.Widens(NEGATIVE, ANYTHING)) == "NotWellFormed"
    assert error(K.Widens(ANYTHING, NEGATIVE)) == "NotWellFormed"
    assert error(K.KeywordCount(NEGATIVE)) == "NotWellFormed"
    assert error(K.RemoveAt(NEGATIVE, POINTER)) == "NotWellFormed"
    assert error(K.IsMonotone(NEGATIVE, POINTER)) == "NotWellFormed"
    assert error(K.Strip(NEGATIVE)) == "NotWellFormed"
    assert error(K.Canon(NEGATIVE)) == "NotWellFormed"
    assert error(K.Fold(NEGATIVE, POINTER, text("n"))) == "NotWellFormed"
    assert error(K.Unfold(NEGATIVE, POINTER)) == "NotWellFormed"


@pytest.mark.parametrize("root", [LOOP, DANGLING], ids=["cycle", "missing entry"])
def test_not_guarded_is_returned_for_a_cycle_or_a_missing_entry(root: Any) -> None:
    assert K.WellFormedRoot(root) is True
    assert error(K.Guard(root)) == "NotGuarded"
    assert error(K.Check(root, NULL, ORACLES)) == "NotGuarded"
    assert error(K.CheckAll(root, _dafny.SeqWithoutIsStrInference([]), ORACLES)) == "NotGuarded"
    assert error(K.Widens(root, ANYTHING)) == "NotGuarded"
    assert error(K.Widens(ANYTHING, root)) == "NotGuarded"
    assert error(K.KeywordCount(root)) == "NotGuarded"
    assert error(K.RemoveAt(root, POINTER)) == "NotGuarded"
    assert error(K.IsMonotone(root, POINTER)) == "NotGuarded"
    assert error(K.Strip(root)) == "NotGuarded"
    assert error(K.Canon(root)) == "NotGuarded"
    assert error(K.Fold(root, POINTER, text("n"))) == "NotGuarded"
    assert error(K.Unfold(root, POINTER)) == "NotGuarded"


@pytest.mark.parametrize("pointer", ["/minLength", "", "/properties", "/properties/a", "/anyOf/7/type", "/$defs/x/type", "/type/0"])
def test_bad_pointer_is_returned_for_a_pointer_that_names_no_removable_keyword(pointer: str) -> None:
    root = adapter.to_root({"type": "string", "properties": {"a": True}, "anyOf": [{"type": "null"}]})
    tokens = adapter._tokens(pointer)
    assert error(K.RemoveAt(root, tokens)) == "BadPointer"
    assert error(K.IsMonotone(root, tokens)) == "BadPointer"


def test_not_naive_is_returned_for_a_schema_join_is_not_defined_on() -> None:
    naive = K.NaiveOf(NULL).value
    for other in (Schema.Schema_True(), Schema.Schema_False(), NEGATIVE.schema, adapter.to_root({"type": "null", "title": "t"}).schema):
        assert error(K.Join(naive, other)) == "NotNaive"
        assert error(K.Join(other, naive)) == "NotNaive"
    assert K.Join(naive, naive).is_Ok


def test_unguarded_refs_names_the_entries_referred_to_outside_a_guard() -> None:
    root = adapter.to_root({"$defs": {"a": {"allOf": [{"$ref": "#/$defs/b"}], "items": {"$ref": "#/$defs/a"}}, "b": True}})
    assert sorted(adapter._str(name) for name in K.UnguardedRefs(root, text("a"))) == ["b"]
    assert len(K.UnguardedRefs(root, text("b"))) == 0
    assert len(K.UnguardedRefs(root, text("missing"))) == 0


def test_the_kernel_has_a_version() -> None:
    assert adapter.VERSION == "0.3.0"
