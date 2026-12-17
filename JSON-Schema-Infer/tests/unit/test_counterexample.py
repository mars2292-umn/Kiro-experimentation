"""The search for a value that one schema accepts and another rejects (task 65.4)."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from contextlib import suppress
from itertools import combinations, islice
from pathlib import Path
from typing import Any

import pytest

from jsinfer.core.determinism import rng
from jsinfer.io import counterexample
from jsinfer.io.counterexample import Counterexample, find_counterexample, proposals
from jsinfer.io.validator import CompileError, Validator
from jsinfer.kernel import adapter
from jsinfer.learn.synth_values import NoValue

SRC = Path(counterexample.__file__).resolve().parents[2]
VALIDATOR = Validator()
OBJECT = {"type": "object"}

# For each keyword a pair of schemas that differ by it: the second says more.
KEYWORDS: dict[str, tuple[Any, Any]] = {
    "type": ({"type": ["integer", "string"]}, {"type": "string"}),
    "enum": ({"type": "string"}, {"enum": ["red", "green"]}),
    "const": ({"enum": [1, 2]}, {"const": 1}),
    "format": ({"type": "string"}, {"type": "string", "format": "date"}),
    "pattern": ({"type": "string", "pattern": "^[a-z]+$"}, {"pattern": "^[a-m]+$"}),
    "minimum": ({"type": "integer", "minimum": 1000}, {"minimum": 1001}),
    "maximum": ({"type": "number", "maximum": 7.25}, {"maximum": 7.2}),
    "exclusiveMinimum": ({"minimum": 3}, {"exclusiveMinimum": 3}),
    "exclusiveMaximum": ({"type": "integer", "maximum": -40}, {"exclusiveMaximum": -40}),
    "minLength": ({"type": "string", "minLength": 40}, {"minLength": 41}),
    "maxLength": ({"type": "string", "maxLength": 100}, {"maxLength": 99}),
    "minItems": ({"type": "array"}, {"minItems": 1}),
    "maxItems": ({"type": "array", "items": {"type": "null"}, "minItems": 12}, {"maxItems": 12}),
    "uniqueItems": ({"type": "array", "items": {"type": "integer"}}, {"uniqueItems": True}),
    "items": ({"type": "array", "items": {"type": "number"}}, {"items": {"type": "integer"}}),
    "prefixItems": ({"type": "array"}, {"prefixItems": [True, {"type": "string"}]}),
    "contains": ({"type": "array", "items": {"enum": [1, 2, 3]}}, {"contains": {"const": 3}}),
    "properties": ({"type": "object", "required": ["a"]}, {"properties": {"a": {"type": "string"}}}),
    "patternProperties": (OBJECT, {"patternProperties": {"^x-[0-9]{3}$": {"type": "string"}}}),
    "additionalProperties": ({"type": "object", "properties": {"a": {"type": "integer"}}}, {"properties": {"a": True}, "additionalProperties": False}),
    "propertyNames": (OBJECT, {"propertyNames": {"maxLength": 3}}),
    "required": ({"type": "object", "properties": {"a": {"type": "integer"}, "b": {}}, "required": ["b"]}, {"required": ["a"]}),
    "dependentRequired": ({"type": "object", "properties": {"card": {"type": "string"}}}, {"dependentRequired": {"card": ["cvv"]}}),
    "minProperties": (OBJECT, {"minProperties": 1}),
    "maxProperties": (OBJECT, {"maxProperties": 3}),
    "anyOf": ({"type": ["integer", "string", "null"]}, {"anyOf": [{"type": "integer"}, {"type": "string", "minLength": 1}, {"type": "null"}]}),
    "oneOf": ({"type": "integer"}, {"oneOf": [{"type": "integer"}, {"const": 5}]}),
    "allOf": ({"type": "integer"}, {"allOf": [{"type": "number"}, {"maximum": 3}]}),
    "not": ({"type": "integer"}, {"not": {"const": 77}}),
    "if, then": ({"type": ["integer", "string"]}, {"if": {"type": "string"}, "then": {"maxLength": 2}}),
    "if, else": ({"type": ["integer", "string"]}, {"if": {"type": "string"}, "else": {"minimum": 0}}),
    "$ref": ({"type": "integer"}, {"$ref": "#/$defs/a~1b", "$defs": {"a/b": {"type": "integer", "maximum": 9}}}),
}  # fmt: skip
TREE = {"$ref": "#/$defs/t", "$defs": {"t": {"type": "object", "properties": {"kids": {"type": "array", "items": {"$ref": "#/$defs/t"}}}, "required": ["kids"]}}}


def is_one(a: Any, b: Any, value: Any) -> bool:
    return VALIDATOR.is_valid(VALIDATOR.compile(a), value) and not VALIDATOR.is_valid(VALIDATOR.compile(b), value)


@pytest.mark.parametrize("keyword", KEYWORDS)
def test_a_counterexample_is_found_for_each_keyword(keyword: str) -> None:
    a, b = KEYWORDS[keyword]
    found = find_counterexample(a, b, VALIDATOR, 2_000)
    assert found is not None and is_one(a, b, found.value)


def test_every_keyword_of_the_fragment_has_a_case() -> None:
    covered = {key for pair in KEYWORDS.values() for schema in pair for key in schema} - {"$defs"}
    assert covered == set(adapter._CONVERT)


def test_a_difference_below_several_levels_and_in_a_recursive_schema_is_found() -> None:
    deep = lambda leaf: {"type": "object", "properties": {"a": {"type": "array", "items": {"type": "object", "properties": {"b": leaf}, "required": ["b"]}}}}  # noqa: E731
    a, b = deep({"type": "integer"}), deep({"type": "integer", "maximum": 12_345})
    found = find_counterexample(a, b, VALIDATOR, 2_000)
    assert found is not None and is_one(a, b, found.value)
    shallow = {"type": "object", "properties": {"kids": {"items": {"properties": {"kids": {"maxItems": 0}}}}}}
    found = find_counterexample(TREE, shallow, VALIDATOR, 2_000)
    assert found is not None and is_one(TREE, shallow, found.value)


def test_none_is_returned_for_an_included_pair_and_for_a_left_schema_without_values() -> None:
    for a, b in (({"type": "integer"}, {"type": "number"}), (TREE, TREE), (False, {"type": "null"}), ({"enum": []}, False), ({"not": {}}, False)):
        assert find_counterexample(a, b, VALIDATOR, 500) is None


def test_null_can_be_the_counterexample() -> None:
    assert find_counterexample({"type": "null"}, {"type": "string"}, VALIDATOR, 64) == Counterexample(None)


def test_the_shortest_counterexample_of_the_batch_is_returned() -> None:
    found = find_counterexample(True, {"type": "integer"}, VALIDATOR, 64)
    assert found is not None and len(json.dumps(found.value)) == 2  # noqa: PLR2004 - "", [] or {}; nothing shorter is proposed


def test_a_proposal_only_the_validator_accepts_is_not_returned(monkeypatch: pytest.MonkeyPatch) -> None:
    a, b = {"type": "integer"}, {"type": "string"}
    asked = []

    def check(root: Any, value: Any, oracle: Any) -> Any:
        asked.append(adapter.from_json(value))
        return None  # the Kernel accepts everything, so nothing refutes

    monkeypatch.setattr(counterexample.adapter, "check", check)
    assert find_counterexample(a, b, VALIDATOR, 200) is None and asked
    monkeypatch.setattr(counterexample.adapter, "check", lambda *_: ("/type", ""))  # it rejects everything
    assert find_counterexample(a, b, VALIDATOR, 200) is None


def test_at_most_the_given_number_of_values_is_proposed(monkeypatch: pytest.MonkeyPatch) -> None:
    taken = 0

    def counted(*_: Any) -> Any:
        nonlocal taken
        while True:
            taken += 1
            yield 1

    monkeypatch.setattr(counterexample, "proposals", counted)
    for samples in (1, 64, 100):
        taken = 0
        assert find_counterexample(True, {"type": "integer"}, VALIDATOR, samples) is None and taken == samples


def test_what_either_schema_mentions_is_proposed() -> None:
    a = {"properties": {"a": {"enum": ["x", {"k": 1}]}}, "required": ["n"]}
    b = {"items": {"minimum": 41, "maxLength": 7}, "const": [3]}
    first = [json.dumps(value) for value in islice(proposals(a, b, VALIDATOR, rng(0, "test")), 80)]
    assert {'"x"', '{"k": 1}', "[3]", "40", "41", "42", "41.5", "null", "true", "false", "[]", "{}"} <= set(first)
    assert {json.dumps("a" * length) for length in (6, 7, 8)} <= set(first)


def test_listed_values_and_matches_of_a_pattern_are_among_what_is_mentioned() -> None:
    document = {"const": [3], "pattern": "^q[0-9]{5}$", "patternProperties": {"^x-[a-f]{4}$": {"enum": [{"k": 1}]}}}
    mentioned = counterexample._Mentioned((document, True), rng(0, "test"))
    assert [3] in mentioned.values and {"k": 1} in mentioned.values
    for pattern in ("q[0-9]{5}", "x-[a-f]{4}"):
        for held in (mentioned.values, mentioned.names):
            texts = [text for text in held if isinstance(text, str)]
            assert any(re.fullmatch(pattern, text) for text in texts) and any(re.fullmatch(f"z{pattern}", text) for text in texts)


def written(schema: Any, count: int = 60) -> list[Any]:
    """Values written along one schema, with no place changed; the attempts that end without a value are left out."""
    stream = rng(0, "test")
    writer = counterexample._Writer(counterexample._Mentioned((schema, True), stream), VALIDATOR, stream)
    values = []
    for _ in range(count):
        with suppress(NoValue):
            values.append(writer.value([counterexample._part(schema)]))
    return values


def accepted(schema: Any, values: list[Any]) -> float:
    return sum(VALIDATOR.is_valid(VALIDATOR.compile(schema), value) for value in values) / len(values)


@pytest.mark.parametrize(
    "schema",
    [
        {"type": "array", "contains": {"const": "needle"}, "items": {"type": "string"}},
        {"type": "array", "items": {"enum": [1, 2, 3, 4, 5, 6]}, "minItems": 3, "maxItems": 3, "uniqueItems": True},
        {"type": "object", "properties": {"a": {"type": "null"}, "b": {"type": "null"}}, "dependentRequired": {"a": ["b"], "b": ["c"], "c": ["d"]}},
    ],
    ids=["contains", "uniqueItems", "dependentRequired"],
)
def test_what_is_written_along_a_schema_meets_it(schema: Any) -> None:
    assert accepted(schema, written(schema)) > 0.9  # noqa: PLR2004 - without the keyword's own step less than two thirds do


def test_each_optional_member_is_left_out_and_put_in() -> None:
    schema = {"type": "object", "properties": {"a": {}, "b": {}, "c": {}}, "additionalProperties": False}
    assert {frozenset(value) for value in written(schema, 200)} == {frozenset(names) for size in range(4) for names in combinations("abc", size)}


def test_a_recursive_schema_ends() -> None:
    members = {name: {"$ref": "#/$defs/t"} for name in "abcd"}
    wide = {"$ref": "#/$defs/t", "$defs": {"t": {"type": "object", "properties": members}}}

    def depth(value: Any) -> int:
        return 1 + max(map(depth, value.values()), default=0) if isinstance(value, dict) else 0

    values = written(wide, 40)
    assert len(values) == 40 and 3 <= max(map(depth, values)) <= counterexample._LEAN_DEPTH + 2  # noqa: PLR2004 - none is given up
    endless = {"$ref": "#/$defs/t", "$defs": {"t": {"type": "object", "properties": {"a": {"$ref": "#/$defs/t"}}, "required": ["a"]}}}
    assert written(endless, 1) == []
    assert find_counterexample(endless, False, VALIDATOR, 100) is None


def test_a_reference_with_an_escaped_name_is_followed() -> None:
    schema = {"$ref": "#/$defs/a%20b", "$defs": {"a b": {"type": "string", "const": "here"}}}
    assert set(written(schema, 5)) == {"here"}


def test_an_edit_changes_one_place_and_never_the_value_it_was_given() -> None:
    stream = rng(0, "test")
    writer = counterexample._Writer(counterexample._Mentioned((True, True), stream), VALIDATOR, stream)
    value = {"a": [1, {"b": 2}], "c": "x"}
    before = json.dumps(value)
    edits = [writer.edited(value) for _ in range(200)]
    assert json.dumps(value) == before
    assert any(edit.get("c") == "x" and edit.get("a") != value["a"] for edit in edits if isinstance(edit, dict))


def test_proposals_hold_edited_values() -> None:
    a = {"type": "object", "properties": {"a": {"const": "only"}}, "required": ["a"], "additionalProperties": False}
    stream = rng(0, "test")
    known = len(counterexample._Mentioned((a, a), stream).values)
    later = list(islice(proposals(a, a, VALIDATOR, rng(0, "test")), known, known + 200))
    later = [value for value in later if value is not None]  # None stands for an attempt without a value
    assert 0.2 < accepted(a, later) < 0.9  # noqa: PLR2004 - three in five are changed


def test_a_schema_the_validator_cannot_compile_raises() -> None:
    with pytest.raises(CompileError):
        find_counterexample({"pattern": "("}, True, VALIDATOR, 10)


def test_the_result_does_not_depend_on_the_hash_seed() -> None:
    pairs = [list(KEYWORDS[keyword]) for keyword in ("patternProperties", "additionalProperties", "anyOf", "dependentRequired", "type")]
    script = (
        "import json, sys\nfrom jsinfer.io.counterexample import find_counterexample\nfrom jsinfer.io.validator import Validator\n"
        "print(json.dumps([list({'a', 'b', 'c', 'd'}), [find_counterexample(a, b, Validator(), 500).value for a, b in json.load(sys.stdin)]]))"
    )
    runs = []
    for seed in ("0", "1"):
        environment = {**os.environ, "PYTHONHASHSEED": seed, "PYTHONPATH": str(SRC)}
        done = subprocess.run([sys.executable, "-c", script], input=json.dumps(pairs), env=environment, capture_output=True, text=True, check=True)
        runs.append(json.loads(done.stdout))
    assert runs[0][0] != runs[1][0] and runs[0][1] == runs[1][1]
