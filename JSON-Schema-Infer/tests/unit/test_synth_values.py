"""The scalar values of the Synthetic_Generator: Formats, declared values, the value index, constraints (task 31.8)."""

from __future__ import annotations

import re
from collections import Counter
from typing import Any

import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, SchemaSplit, SplitEntry
from jsinfer.core.determinism import rng
from jsinfer.core.jsonvalue import JType, jtype
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.io.validator import Validator
from jsinfer.learn.labels import PATTERN_TYPES, SEMANTIC_NAMES, SEMANTIC_TYPES, SchemaGraph, semantic_label
from jsinfer.learn.synth_values import (
    FORMAT_GENERATORS, SEMANTIC_GENERATORS, NoValue, ScalarSource, SplitRefusal, ValueIndex, build_value_index, sample_number, sample_pattern,
)  # fmt: skip
from jsinfer.values.formats import FORMATS

VALIDATOR = Validator()
SPLIT = SchemaSplit("s", 0, (SplitEntry("held", "h", HELDOUT), SplitEntry("one", "1", TRAIN), SplitEntry("two", "2", VAL)))


def model(document: Any) -> SchemaModel:
    return SchemaModel(node_from_document(document))


def draw(document: Any, kind: str | None = "string", name: str | None = None, index: ValueIndex | None = None, n: int = 200, skew: float = 0.0) -> list[Any]:
    """Values of a schema whose root is its one facet; each is checked against it."""
    schema = model(document)
    source = ScalarSource(SchemaGraph(schema), VALIDATOR, index or {})
    values = [source.value([schema.root], [schema.root], kind, name, skew, rng(0, "test", i)) for i in range(n)]
    compiled = VALIDATOR.compile(document)
    assert all(VALIDATOR.is_valid(compiled, value) for value in values)
    return values


@pytest.mark.parametrize("fmt", FORMATS)
def test_every_format_generator_gives_what_the_validator_accepts(fmt: str) -> None:
    drawn = [FORMAT_GENERATORS[fmt](rng(0, "test", fmt, i)) for i in range(400)]
    assert [text for text in drawn if not VALIDATOR.satisfies_format(fmt, text)] == []
    assert len(set(drawn)) > 300 and set(FORMAT_GENERATORS) == set(FORMATS)  # noqa: PLR2004


def test_the_sources_apply_in_order() -> None:
    index = {("contact",): ("from.index@example.org", "plain")}
    field = {"type": "string", "format": "email", "examples": ["own@example.org"], "minLength": 3}
    drawn = draw(field, name="contact", index=index)
    assert len(set(drawn)) > 190 and "own@example.org" not in drawn  # noqa: PLR2004 - (a)
    del field["format"]
    assert set(draw(field, name="contact", index=index)) == {"own@example.org"}  # (b), its own
    assert set(draw({**field, "default": "other"}, name="contact", index=index)) == {"own@example.org", "other"}
    del field["examples"]
    assert set(draw(field, name="contact", index=index)) == {"from.index@example.org", "plain"}  # (b), the index
    assert not set(draw(field, name="address", index=index)) & set(index["contact",])  # (d)
    assert not set(draw(field, name=None, index=index)) & set(index["contact",])


SHAPES = {
    "country-code": r"[A-Z]{2}", "currency": r"[A-Z]{3}", "phone": r"\+[1-9][0-9]{7,14}", "language-tag": r"[a-z]{2}(-[A-Z]{2})?",
    "hex-color": r"#([0-9a-f]{3}|[0-9A-F]{3}|[0-9a-f]{6}|[0-9A-F]{6})", "semver": r"(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}(-(alpha|beta|rc)\.[1-9])?",
}  # fmt: skip


def test_a_field_whose_name_has_a_semantic_type_gets_values_of_the_type() -> None:
    assert set(SEMANTIC_GENERATORS) == set(SEMANTIC_TYPES) and set(SHAPES) == set(PATTERN_TYPES)
    field = {"type": "string"}
    for parts, label in SEMANTIC_NAMES.items():
        name = "_".join(parts)
        assert semantic_label(model(field).root, name) == label
        drawn = draw(field, name=name, n=60)
        assert len(set(drawn)) > 15, name  # noqa: PLR2004
        for value in drawn:
            assert re.fullmatch(SHAPES[label], value) if label in SHAPES else VALIDATOR.satisfies_format(label, value), (name, value)


def test_the_type_of_a_name_comes_after_the_declared_values_and_before_the_constraints() -> None:
    codes = set(draw({"type": "string"}, name="country"))
    assert set(draw({"type": "string", "examples": ["Norway"]}, name="country")) == {"Norway"}
    assert set(draw({"type": "string"}, name="country", index={("country",): ("Chile",)})) == {"Chile"}
    # A declared Format is the type of the field, whatever its name.
    assert not set(draw({"type": "string", "format": "email"}, name="country")) & codes
    # Where no value of the type is allowed, the constraints make one; a type without strings has none of it.
    assert all(len(value) >= 5 for value in draw({"type": "string", "minLength": 5}, name="country"))  # noqa: PLR2004
    assert all(isinstance(value, int) for value in draw({}, "integer", name="country"))
    # Too short for the generator of its Format: still not a country code, though one is a hostname too.
    short = {"type": "string", "format": "hostname", "maxLength": 2}
    assert set(draw(short, name="country")) == set(draw(short, name="remark"))
    assert not set(draw({"type": "string"}, name="remark")) & codes


def test_a_declared_value_the_subschema_rejects_is_skipped() -> None:
    field = {"type": "string", "maxLength": 4, "examples": ["too long", "ok", 7], "default": "also too long"}
    index = {("code",): ("from the index", "abc", 12)}
    assert set(draw(field, name="code", index=index)) == {"ok"}
    # With none of its own left the index applies, and with none left there the constraints do.
    assert set(draw({**field, "examples": ["too long"]}, name="code", index=index)) == {"abc"}
    made = draw({**field, "examples": ["too long"]}, name="code", index={("code",): ("from the index", 12)})
    assert len(set(made)) > 100  # noqa: PLR2004
    # What a reference, a branch or `not` says counts as well.
    guarded = {"$ref": "#/$defs/short", "not": {"const": "ab"}, "examples": ["ab", "cd", "long"], "$defs": {"short": {"maxLength": 2}}}
    assert set(draw(guarded)) == {"cd"}


def test_a_format_no_value_can_have_gives_way_to_the_next_source() -> None:
    assert set(draw({"type": "string", "format": "email", "enum": ["none", "a@b.example"]})) == {"none", "a@b.example"} - {"none"}
    with pytest.raises(NoValue):
        draw({"type": "string", "format": "email", "enum": ["none"]}, n=1)


def test_a_chosen_type_limits_the_declared_values() -> None:
    field = {"type": ["string", "integer", "null"], "examples": ["a", 5]}
    assert set(draw(field, "string")) == {"a"} and set(draw(field, "integer")) == {5} and set(draw(field, "null")) == {None}
    assert set(draw({"examples": ["a", 5, None, [1]]}, None)) == {"a", 5, None}


def test_enum_values_follow_the_skew() -> None:
    field = {"enum": ["a", "b", "c", {"d": 1}]}
    even = Counter(map(str, draw(field, None, n=2000)))
    assert all(420 < count < 580 for count in even.values()) and len(even) == 4  # noqa: PLR2004
    skewed = Counter(map(str, draw(field, None, n=2000, skew=2.0)))
    # The weights are 1, 1/4, 1/9, 1/16, so the first has 70 % of the draws.
    assert 1330 < skewed["a"] < 1480 and skewed["a"] > skewed["b"] > skewed["c"] > skewed["{'d': 1}"] > 0  # noqa: PLR2004
    assert set(draw({"const": 4, "examples": [4, 5]}, None)) == {4}
    with pytest.raises(NoValue):
        draw({"type": "integer", "enum": ["a"]}, None, n=1)


def test_the_index_holds_the_declared_values_of_every_field() -> None:
    one = model({
        "properties": {
            "fullName": {"examples": ["B", "A"], "default": "C"}, "size": {"enum": [2, 1, 2.0, None, [3]]}, "note": {"const": "x"},
            "deep": {"items": {"properties": {"full-name": {"$ref": "#/$defs/name"}}}}},
        "$defs": {"name": {"anyOf": [{"examples": ["D"]}, True]}},
    })  # fmt: skip
    two = model({"properties": {"full_name": {"enum": ["A", "E"]}}})
    index = build_value_index({"two": two, "one": one}, SPLIT)
    assert index == {("full", "name"): ("A", "B", "C", "D", "E"), ("size",): (None, 1, 2)}
    assert build_value_index({"one": one}, SPLIT)["full", "name"] == ("A", "B", "C", "D")


def test_the_index_refuses_a_held_out_schema() -> None:
    with pytest.raises(SplitRefusal, match="'held' is a Held_Out_Schema"):
        build_value_index({"one": model({}), "held": model({})}, SPLIT)
    with pytest.raises(SplitRefusal, match="'three' is not in the Schema_Split 's'"):
        build_value_index({"three": model({})}, SPLIT)


@pytest.mark.parametrize(("constraints", "kind", "expected"), [
    ({"minimum": 3, "maximum": 5}, "integer", {3, 4, 5}),
    ({"exclusiveMinimum": 3, "exclusiveMaximum": 6, "minimum": 1}, "integer", {4, 5}),
    ({"minimum": 2.5, "maximum": 4.5}, "integer", {3, 4}),
    ({"multipleOf": 5, "minimum": -7, "maximum": 10}, "integer", {-5, 0, 5, 10}),
    ({"multipleOf": 1.5, "minimum": 1, "maximum": 7}, "integer", {3, 6}),
    ({"multipleOf": 0.5, "exclusiveMinimum": 0, "maximum": 1.5}, "number", {0.5, 1, 1.5}),
    ({"minimum": 1.23456789, "maximum": 1.23456789}, "number", {1.23456789}),
    ({"minimum": 2**70, "maximum": 2**70}, "integer", {2**70}),
    ({"minLength": 0, "maxLength": 0}, "string", {""}),
    ({}, "null", {None}),
    ({}, "boolean", {True, False}),
])  # fmt: skip
def test_the_constraints_bound_the_values_made(constraints: dict[str, Any], kind: str, expected: set[Any]) -> None:
    assert set(draw({"type": kind, **constraints}, kind)) == expected


def test_a_number_is_made_within_the_constraints_of_all_subschemas() -> None:
    # Not by rejection: each draw is right.
    def numbers(*documents: dict[str, Any], integral: bool) -> set[Any]:
        return {sample_number([node_from_document(document) for document in documents], rng(0, "test", i), integral=integral) for i in range(200)}

    assert numbers({"exclusiveMinimum": 3, "maximum": 9}, {"minimum": 3, "exclusiveMaximum": 6}, integral=True) == {4, 5}
    assert numbers({"exclusiveMinimum": 0, "multipleOf": 0.5}, {"exclusiveMaximum": 6, "multipleOf": 0.75}, integral=False) == {1.5, 3, 4.5}


def test_open_ended_constraints() -> None:
    assert min(draw({"minimum": 10}, "integer")) >= 10 and max(draw({"maximum": -10}, "integer")) <= -10  # noqa: PLR2004
    assert len(set(draw({"minimum": 10**40}, "integer"))) > 50  # noqa: PLR2004
    numbers = draw({"exclusiveMinimum": 0, "exclusiveMaximum": 1}, "number")
    assert all(jtype(number) is JType.NUMBER for number in numbers) and len(set(numbers)) > 50  # noqa: PLR2004
    assert {len(text) for text in draw({"minLength": 20, "maxLength": 22}, "string")} == {20, 21, 22}
    # A value that happens to be whole is written as an integer.
    assert all(type(number) is int for number in draw({"multipleOf": 2.0}, "number"))
    for impossible, kind in (({"minimum": 5, "maximum": 4}, "integer"), ({"minimum": 5, "maximum": 4}, "number"), ({"minLength": 3, "maxLength": 2}, "string")):
        with pytest.raises(NoValue):
            draw(impossible, kind, n=1)


@pytest.mark.parametrize("pattern", [
    r"^\d{3}-\w+$", r"^[A-Z]{2}\d{2}(?: ?\w{4}){2,3}$", r"^(a|bc|)d*?$", r"^[^\s@]+@[^\s@]+$", r"^\S+\D\W$", r"x+", r"^(?<y>[ab]c)-$", r"^([xy])\1$",
    r"^\/a\.b\-c$", r"^[一-鿿]{2}$", r"^\s$", r"^.$", r"^[^a]$", r"^$", r"^(?:v[1-9]){2}(?!x)", r"^(?=.*\d)[a-z\d]{4,8}$",
])  # fmt: skip
def test_strings_are_sampled_along_a_pattern(pattern: str) -> None:
    drawn = [text for i in range(100) if (text := sample_pattern(pattern, rng(0, "test", i))) is not None]
    assert len(drawn) == 100 and sum(VALIDATOR.matches_pattern(pattern, text) for text in drawn) > 70  # noqa: PLR2004 - a lookahead is left to the check
    draw({"pattern": pattern}, n=50)


def test_shorthands_mean_what_they_mean_in_ecma_262() -> None:
    drawn = "".join(sample_pattern(r"\d\w", rng(0, "test", i)) or "" for i in range(400))
    assert drawn.isascii() and len(set(drawn)) == 63  # noqa: PLR2004 - Python's own `\w` has thousands


def test_a_pattern_beyond_the_sampler_falls_back_to_rejection() -> None:
    assert sample_pattern(r"^\p{L}+$", rng(0, "test")) is None
    assert len(set(draw({"pattern": r"^\p{L}+$"}))) > 100  # noqa: PLR2004
    with pytest.raises(NoValue):
        draw({"pattern": r"^\p{Lu}{30}$"}, n=1)


def test_a_pattern_and_a_length_hold_together() -> None:
    assert {len(text) for text in draw({"pattern": "^[0-9a-f]+$", "minLength": 64, "maxLength": 64}, n=40)} == {64}
    assert {len(text) for text in draw({"pattern": "^id-[a-z]*$", "minLength": 24, "maxLength": 25}, n=40)} <= {24, 25}
