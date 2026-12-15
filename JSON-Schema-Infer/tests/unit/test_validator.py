"""The Validator (tasks 14.1 and 14.2) and the Kernel's oracles wired to it (task 14.4)."""

from __future__ import annotations

import pickle
from typing import Any

import pytest
from hypothesis import assume, given

from jsinfer.core.workers import run_chunks
from jsinfer.io.validator import (
    DRAFTS, META_SCHEMAS, CompileError, ErrorInfo, Validator, _evaluated_errors, _holds_empty_name, declared_draft, keyword_location,
)  # fmt: skip
from jsinfer.kernel import adapter
from tests.conformance import ConformanceCount, assert_verdicts_agree
from tests.strategies import kernel_models_with_values


@pytest.fixture
def validator() -> Validator:
    return Validator()


# --- 14.1 ------------------------------------------------------------------------------------


@pytest.mark.parametrize("draft", DRAFTS)
def test_format_is_asserted_under_every_draft(validator: Validator, draft: str) -> None:
    compiled = validator.compile({"format": "date"}, draft)
    assert compiled.draft == draft
    assert validator.is_valid(compiled, "2024-02-29") is True and validator.is_valid(compiled, "2023-02-29") is False
    assert validator.is_valid(compiled, 7) is True  # a Format constrains strings only
    declared = validator.compile({"$schema": META_SCHEMAS[draft], "format": "ipv4"})
    assert declared.draft == draft and validator.is_valid(declared, "1.2.3.4") and not validator.is_valid(declared, "1.2.3")


def test_the_draft_is_the_one_passed_in_then_the_declared_one_then_2020_12(validator: Validator) -> None:
    draft4 = {"$schema": "http://json-schema.org/draft-04/schema#", "minimum": 1, "exclusiveMinimum": True}
    assert validator.compile(draft4).draft == "draft-04" and not validator.is_valid(validator.compile(draft4), 1)
    assert validator.compile({"type": "null"}).draft == "2020-12"
    assert validator.compile({"$schema": META_SCHEMAS["draft-07"]}, "2019-09").draft == "2019-09"
    assert declared_draft({"$schema": "http://json-schema.org/draft-07/schema"}) == "draft-07"
    assert declared_draft({"$schema": "https://example.test/mine"}) is None and declared_draft(True) is None
    # Array-form `items` is a tuple in draft-07 and not a schema in 2020-12.
    tuple_form = {"items": [{"type": "string"}]}
    assert not validator.is_valid(validator.compile(tuple_form, "draft-07"), [1])
    with pytest.raises(CompileError):
        validator.compile(tuple_form, "2020-12")
    with pytest.raises(ValueError, match="not a supported draft"):
        validator.compile({}, "draft-03")


def test_compiled_validators_are_cached_by_the_digest_of_the_schema(validator: Validator) -> None:
    first = validator.compile({"type": "object", "required": ["a"]})
    assert validator.compile({"required": ["a"], "type": "object"}) is first  # key order does not change the digest
    assert validator.compile({"type": "object", "required": ["b"]}) is not first
    assert validator.compile({"type": "object", "required": ["a"]}, "draft-07") is not first
    assert len(first.digest) == 64 and validator.compile(True) is validator.compile(True)
    assert validator.is_valid(validator.compile(True), 1) and not validator.is_valid(validator.compile(False), 1)


@pytest.mark.parametrize(
    "schema",
    [{"pattern": "("}, {"patternProperties": {"[": True}}, {"$ref": "#/$defs/missing"}, {"type": "nope"}, {"minLength": -1}, {"properties": {"a": {"pattern": "(?P<n"}}},
     {"const": float("nan")}],  # fmt: skip
    ids=["pattern", "patternProperties", "unresolved $ref", "type", "minLength", "nested pattern", "not JSON"],
)
def test_a_schema_that_cannot_be_compiled_raises_compile_error(validator: Validator, schema: Any) -> None:
    for _ in range(2):  # the failure is not cached as a compiled schema
        with pytest.raises(CompileError) as raised:
            validator.compile(schema)
        assert raised.value.schema == schema and raised.value.failure and raised.value.schema_digest in str(raised.value)
    assert isinstance(raised.value, ValueError)


def _verdicts(unit: tuple[Any, list[Any]]) -> list[bool]:
    compiled, instances = unit
    return [Validator().is_valid(compiled, instance) for instance in instances]


def test_a_compiled_schema_is_rebuilt_in_a_worker(validator: Validator) -> None:
    compiled = validator.compile({"type": "integer", "minimum": 2})
    copy = pickle.loads(pickle.dumps(compiled))
    assert copy._validator is None and copy.digest == compiled.digest and copy.schema == compiled.schema
    assert validator.is_valid(copy, 2) and not validator.is_valid(copy, 1) and copy._validator is not None
    units = [(compiled, [1, 2, 2.0, "x"]), (compiled, [3.5, 10**30])]
    for workers in (1, 2):
        assert run_chunks(_verdicts, units, workers, "test") == [[False, True, True, False], [False, True]]


@pytest.mark.parametrize("draft", DRAFTS)
def test_meta_validation_of_a_valid_and_an_invalid_schema(validator: Validator, draft: str) -> None:
    assert validator.meta_errors({"type": "object", "properties": {"a": {"type": ["string", "null"]}}}, draft) == []
    assert validator.meta_errors({}, draft) == []
    (problem,) = validator.meta_errors({"properties": {"a": {"type": "strin"}}}, draft)
    assert problem.startswith("/properties/a/type: ")
    (problem,) = validator.meta_errors({"minLength": -1}, draft)
    assert problem.startswith("/minLength: ")
    assert validator.meta_errors(3, draft) == ["a schema is an object or a boolean, not int"]
    # A schema is judged by the draft asked for, whatever it declares.
    boolean_exclusive = {"minimum": 1, "exclusiveMinimum": True, "$schema": META_SCHEMAS["2020-12"]}
    assert (validator.meta_errors(boolean_exclusive, draft) == []) == (draft == "draft-04")
    assert (validator.meta_errors(True, draft) == []) == (draft != "draft-04")


def test_meta_validation_refuses_an_unknown_draft(validator: Validator) -> None:
    with pytest.raises(ValueError, match="not a supported draft"):
        validator.meta_errors({}, "draft-03")
    assert validator.meta_errors({"type": "null"}) == []


FORMAT_TABLE = [
    ("date", "2024-02-29", True), ("date", "2024-02-30", False), ("date-time", "2024-01-01T00:00:00Z", True), ("date-time", "2024-01-01", False),
    ("email", "a@b.example", True), ("email", "not an email", False), ("uuid", "123e4567-e89b-12d3-a456-426614174000", True), ("uuid", "123", False),
    ("ipv4", "127.0.0.1", True), ("ipv4", "256.0.0.1", False), ("ipv6", "::1", True), ("ipv6", "1.2.3.4", False), ("uri", "https://example.test/a", True),
    ("uri", "not a uri", False), ("hostname", "example.test", True), ("time", "12:00:00Z", True), ("time", "noon", False), ("made-up", "anything", True),
    ("date", "", False), ("made-up", "", True),
]  # fmt: skip
PATTERN_TABLE = [
    ("^a", "abc", True), ("^a", "bac", False), ("b$", "ab", True), ("b", "abc", True), ("^[0-9]+$", "123", True), ("^[0-9]+$", "12a", False),
    ("", "anything", True), ("^$", "", True), ("^$", "x", False), ("é", "café", True), ("^.$", "😀", True), ("^(?:a|b)$", "b", True), ("^(?:a|b)$", "ab", False),
    ("\\d", "x1", True), ("\\p{L}", "é", True), ("\\p{L}", "1", False),
]  # fmt: skip


def test_formats_and_patterns_are_answered_through_compiled_validators(validator: Validator) -> None:
    for fmt, text, expected in FORMAT_TABLE:
        assert validator.satisfies_format(fmt, text) is expected, (fmt, text)
        assert validator.is_valid(validator.compile({"format": fmt}), text) is expected
    for pattern, text, expected in PATTERN_TABLE:
        assert validator.matches_pattern(pattern, text) is expected, (pattern, text)
        assert validator.is_valid(validator.compile({"pattern": pattern}), text) is expected


def test_answers_are_memoized_per_distinct_string(validator: Validator, monkeypatch) -> None:
    calls: list[Any] = []
    real = Validator.is_valid
    monkeypatch.setattr(Validator, "is_valid", lambda self, compiled, instance: calls.append(instance) or real(self, compiled, instance))
    assert [validator.satisfies_format("date", "2024-01-01") for _ in range(3)] == [True] * 3
    assert [validator.matches_pattern("^a", "abc") for _ in range(3)] == [True] * 3
    assert validator.matches_pattern("date", "2024-01-01") is False  # the same strings under the other keyword are another question
    assert calls == ["2024-01-01", "abc", "2024-01-01"]


# --- 14.2 ------------------------------------------------------------------------------------

NESTED = {
    "type": "object",
    "properties": {
        "name": {"type": "string", "minLength": 2},
        "tags": {"type": "array", "items": {"type": "string", "pattern": "^[a-z]+$"}},
        "kind": {"anyOf": [{"const": "a"}, {"type": "integer", "minimum": 5}]},
        "one": {"$ref": "#/$defs/positive"},
        "two": {"$ref": "#/$defs/wrapped"},
        "a/b~c": {"type": "null"},
    },
    "required": ["name"],
    "$defs": {
        "positive": {"type": "number", "exclusiveMinimum": 0},
        "wrapped": {"allOf": [{"$ref": "#/$defs/positive"}, {"maximum": 10}]},
        "é x": {"type": "boolean"},
    },
}


@pytest.mark.parametrize(
    ("instance", "expected"),
    [
        ({"name": "a"}, [("/properties/name/minLength", "/name")]),
        ({"name": 7}, [("/properties/name/type", "/name")]),
        ({"name": "ab", "tags": ["ok", "No", 3]}, [("/properties/tags/items/pattern", "/tags/1"), ("/properties/tags/items/type", "/tags/2")]),
        ({"name": "ab", "kind": 3}, [("/properties/kind/anyOf", "/kind")]),
        ({"name": "ab", "one": -1}, [("/$defs/positive/exclusiveMinimum", "/one")]),
        ({"name": "ab", "one": "x"}, [("/$defs/positive/type", "/one")]),
        ({"name": "ab", "two": 0}, [("/$defs/positive/exclusiveMinimum", "/two")]),
        ({"name": "ab", "two": 11}, [("/$defs/wrapped/allOf/1/maximum", "/two")]),
        ({"name": "ab", "a/b~c": 1}, [("/properties/a~1b~0c/type", "/a~1b~0c")]),
        ({}, [("/required", "")]),
        ([], [("/type", "")]),
        ({"name": "a", "one": 0, "two": 99}, [("/$defs/positive/exclusiveMinimum", "/one"), ("/$defs/wrapped/allOf/1/maximum", "/two"), ("/properties/name/minLength", "/name")]),
    ],
    ids=["properties", "type under properties", "items", "anyOf branch", "one $ref hop", "one hop, type", "two $ref hops", "after a hop", "escaped", "required",
         "root", "several, in order"],  # fmt: skip
)
def test_errors_name_absolute_keyword_locations_in_canonical_order(validator: Validator, instance: Any, expected: list[tuple[str, str]]) -> None:
    compiled = validator.compile(NESTED)
    found = validator.errors(compiled, instance)
    assert [(error.keyword_location, error.instance_location) for error in found] == expected
    assert all(isinstance(error, ErrorInfo) and error.message for error in found)
    assert found == sorted(found, key=lambda e: (e.keyword_location, e.instance_location))
    assert validator.is_valid(compiled, instance) is False
    for error in found:  # each location is a keyword of the schema document
        node: Any = NESTED
        for token in error.keyword_location.split("/")[1:]:
            token = token.replace("~1", "/").replace("~0", "~")
            node = node[int(token)] if isinstance(node, list) else node[token]


def test_an_accepted_instance_has_no_errors(validator: Validator) -> None:
    compiled = validator.compile(NESTED)
    instance = {"name": "ab", "tags": ["x"], "kind": "a", "one": 1, "two": 2, "a/b~c": None}
    assert validator.errors(compiled, instance) == [] and validator.is_valid(compiled, instance)


def test_an_evaluation_path_is_converted_by_following_each_reference() -> None:
    assert keyword_location(NESTED, ["properties", "two", "$ref", "allOf", 0, "$ref", "exclusiveMinimum"]) == "/$defs/positive/exclusiveMinimum"
    assert keyword_location(NESTED, ["properties", "one", "$ref", "type"]) == "/$defs/positive/type"
    assert keyword_location(NESTED, ["properties", "name", "minLength"]) == "/properties/name/minLength"
    assert keyword_location(NESTED, []) == ""
    recursive = {"properties": {"next": {"$ref": "#"}, "v": {"type": "null"}}}
    assert keyword_location(recursive, ["properties", "next", "$ref", "properties", "next", "$ref", "properties", "v", "type"]) == "/properties/v/type"
    encoded = {"$ref": "#/$defs/%C3%A9%20x", "$defs": NESTED["$defs"]}
    assert keyword_location(encoded, ["$ref", "type"]) == "/$defs/é x/type"
    # A property that happens to be named `$ref` is not a reference.
    named = {"properties": {"$ref": {"type": "null"}}}
    assert keyword_location(named, ["properties", "$ref", "type"]) == "/properties/$ref/type"


def test_the_conversion_agrees_with_the_location_the_library_reports(validator: Validator) -> None:
    compiled = validator.compile(NESTED)
    for instance in ({"name": "ab", "two": 0}, {"name": "ab", "two": 11, "one": "x"}, {"name": 1, "tags": [1]}):
        ours = sorted(error.keyword_location for error in validator.errors(compiled, instance))
        theirs = sorted("".join("/" + str(t) for t in error.schema_path) for error in compiled.validator.iter_errors(instance))
        assert ours == theirs


def test_an_empty_name_is_kept_in_the_locations(validator: Validator) -> None:
    """jsonschema-rs 0.61.2 leaves an empty reference token out of every error path; its evaluation output keeps it."""
    compiled = validator.compile({"properties": {"": {"type": "string"}}})
    (theirs,) = compiled.validator.iter_errors({"": 1})
    assert theirs.schema_path == ["properties", "type"] and theirs.instance_path == []  # the defect this works around
    (error,) = validator.errors(compiled, {"": 1})
    assert (error.keyword_location, error.instance_location) == ("/properties//type", "/")
    for schema, instance, expected in (
        ({"patternProperties": {"": False}}, {"q": 2}, [("/patternProperties/", "/q")]),
        ({"properties": {"": {"$ref": "#/$defs/d"}}, "$defs": {"d": {"maximum": 1}}}, {"": 2}, [("/$defs/d/maximum", "/")]),
        ({"anyOf": [False]}, {"": 1}, [("/anyOf", "")]), ({"not": {}}, {"": 1}, [("/not", "")]),
        ({"if": {"type": "object"}, "then": {"maxProperties": 0}}, {"": 1}, [("/then/maxProperties", "")]),
        ({"items": {"contains": {"type": "null"}}}, [[{"": 1}]], [("/items/contains", "/0")]), ({"not": False}, {"": 1}, []),
    ):  # fmt: skip
        compiled = validator.compile(schema)
        assert [(error.keyword_location, error.instance_location) for error in validator.errors(compiled, instance)] == expected


@given(kernel_models_with_values())
def test_both_sources_of_the_locations_agree_without_an_empty_name(case: Any) -> None:
    """The evaluation output gives the locations of the error list wherever the error list is right."""
    _, document, value, _ = case
    assume(not _holds_empty_name(document) and not _holds_empty_name(value))
    held = Validator()
    try:
        compiled = held.compile(document)
    except CompileError:
        assume(False)
    evaluated = {(keyword_location(document, path), place) for path, place, _ in _evaluated_errors(compiled, value)}
    assert evaluated == {(error.keyword_location, error.instance_location) for error in held.errors(compiled, value)}


# --- 14.4 ------------------------------------------------------------------------------------


def test_the_oracles_answer_what_the_validator_answers(validator: Validator) -> None:
    oracle = adapter.oracles(validator)
    for fmt, text, expected in FORMAT_TABLE:
        root, value = adapter.to_root({"format": fmt}), adapter.to_json(text)
        assert (adapter.check(root, value, oracle) is None) is expected is validator.satisfies_format(fmt, text)
    for pattern, text, expected in PATTERN_TABLE:
        root, value = adapter.to_root({"pattern": pattern}), adapter.to_json(text)
        assert (adapter.check(root, value, oracle) is None) is expected is validator.matches_pattern(pattern, text)
        keyed = adapter.to_root({"patternProperties": {pattern: False}})
        assert (adapter.check(keyed, adapter.to_json({text: 1}), oracle) is not None) is expected


def test_an_uncompilable_pattern_raises_compile_error_on_every_call(validator: Validator) -> None:
    oracle = adapter.oracles(validator)
    root, value = adapter.to_root({"pattern": "("}), adapter.to_json("x")
    for _ in range(3):
        with pytest.raises(CompileError):
            adapter.check(root, value, oracle)
        with pytest.raises(CompileError):
            validator.matches_pattern("(", "x")
    # Nothing was stored as an accept or a reject, and other Patterns are still answered.
    assert adapter.check(adapter.to_root({"pattern": "x"}), value, oracle) is None
    assert adapter.check(root, adapter.to_json(1), oracle) is None  # a Pattern constrains strings only; the oracle is not asked


# --- the conformance helper ------------------------------------------------------------------


def test_the_conformance_helper_counts_checks_and_skips(validator: Validator) -> None:
    count = ConformanceCount()
    assert assert_verdicts_agree(NESTED, [{"name": "ab"}, {"name": "a"}, 3, {"name": "ab", "two": 0}], validator, count=count) is True
    assert (count.schemas, count.values, count.accepted, count.rejected, count.skipped) == (1, 4, 1, 3, 0)
    assert assert_verdicts_agree({"multipleOf": 2}, [1], validator, count=count) is False
    assert assert_verdicts_agree({"$ref": "#"}, [1], validator, count=count) is False
    assert assert_verdicts_agree({"pattern": "("}, ["x"], validator, count=count) is False
    assert (count.schemas, count.skipped, count.uncompilable) == (1, 2, 1) and count.skipped_constructs == {"$ref": 1, "multipleOf": 1}
    assert "2 schemas outside what the Kernel holds were skipped ($ref x1, multipleOf x1)" in count.report()
    for schema in ({"multipleOf": 2}, {"pattern": "("}):
        with pytest.raises(AssertionError, match="an emitted schema"):
            assert_verdicts_agree(schema, [1], validator, emitted=True, count=count)


def test_the_conformance_helper_fails_on_a_difference(validator: Validator) -> None:
    class Lying(Validator):
        def is_valid(self, compiled: Any, instance: Any) -> bool:
            return instance != 5 and super().is_valid(compiled, instance)

    with pytest.raises(AssertionError) as raised:
        assert_verdicts_agree({"type": "integer"}, [1, 5], Lying(), count=ConformanceCount())
    message = str(raised.value)
    assert "the Kernel and the Validator disagree" in message and '{"type": "integer"}' in message
    assert "value:     5" in message and "Kernel:    accept" in message and "Validator: reject" in message

    class Elsewhere(Validator):
        def errors(self, compiled: Any, instance: Any) -> list[ErrorInfo]:
            return [ErrorInfo("/somewhere/else", "")]

    with pytest.raises(AssertionError, match="rejects at a keyword the Validator does not report"):
        assert_verdicts_agree({"type": "integer"}, ["x"], Elsewhere(), count=ConformanceCount())
