"""The MDL_Scorer (tasks 19.2 to 19.5): model bits, data bits, exceptions, local scoring."""

from __future__ import annotations

import math
from typing import Any

import numpy as np
import pytest

from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaNode, node_from_document, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.mdl.codes import BOUND, CAT, LN0, LZ, STR, SUB, UNI, U
from jsinfer.mdl.scorer import ENCODING_CONSTANTS, FORMAT_ALPHABETS, KEYWORDS, MDLScorer, Score, universal_bits, values_of
from jsinfer.pipeline.naive_merge import naive_node

W = UNI(len(KEYWORDS))  # what naming one keyword costs
TAG = UNI(7)
SCORER = MDLScorer()
N = node_from_document


def view(documents: list[Any], chunk: int = 3) -> View:
    return root_view(build_store(documents, chunk), FlagSet())


def close(a: float, b: float) -> bool:
    return math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-9)


def data(schema: Any, documents: list[Any]) -> tuple[float, float, int]:
    return SCORER.data_bits(N(schema), view(documents))


def node_bits(*keyword_costs: float) -> float:
    return math.fsum((LN0(len(keyword_costs)), *(W + cost for cost in keyword_costs)))


# --- the values of a view ------------------------------------------------------------------------

DOCS: list[Any] = [{"id": 1, "tags": ["x", ["y", {"z": None}]]}, [1.5, True], {}, [], "s", 2**70, None, {"a": {"b": {"c": [1]}}}]


def test_a_views_values_and_their_universal_cost() -> None:
    root = view(DOCS)
    assert values_of(root) == DOCS
    assert close(universal_bits(root), math.fsum(U(document) for document in DOCS))
    members = root.child_map()
    assert sorted(map(repr, values_of(members))) == sorted(map(repr, [1, ["x", ["y", {"z": None}]], {"b": {"c": [1]}}]))
    assert universal_bits(root.subset(np.zeros(len(DOCS), dtype=bool))) == 0.0


# --- 19.2 model bits -----------------------------------------------------------------------------

RE = "^(?:[0-9]{2,4}-(?:ab)+|x)$(?!\\n)"
M_RE = math.fsum([
    LN0(2),  # two alternatives
    LN0(3), 2 + UNI(5) + LN0(2) + LN0(2), 2 + 8, 2 + (LN0(1) + LN0(2) + (2 + 8) + (2 + 8)) + LN0(1) + 1,  # [0-9]{2,4}, "-", (?:ab)+
    LN0(1), 2 + 8,  # "x"
])  # fmt: skip


@pytest.mark.parametrize(
    ("schema", "expected"),
    [
        ({}, LN0(0)),
        (True, 1.0),
        (False, 1.0),
        ({"type": "string"}, node_bits(SUB(1, 7))),
        ({"type": ["integer", "null"]}, node_bits(SUB(2, 7))),
        ({"properties": {"ab": {}, "é": True}}, node_bits(LN0(2) + STR("ab") + STR("é") + LN0(0) + 1)),
        ({"properties": {"a": {}, "b": {}, "c": {}}, "required": ["a", "c"]}, node_bits(LN0(3) + 3 * (STR("a") + LN0(0)), SUB(2, 3))),
        ({"additionalProperties": False}, LN0(0) + 1),  # closing is one bit, and no keyword
        ({"type": "object", "additionalProperties": False}, node_bits(SUB(1, 7)) + 1),
        ({"additionalProperties": True}, node_bits(1.0)),
        ({"additionalProperties": {"type": "null"}}, node_bits(1 + node_bits(SUB(1, 7)))),
        ({"items": True}, node_bits(1.0)),
        ({"items": {}}, node_bits(1 + LN0(0))),
        ({"patternProperties": {RE: False}}, node_bits(LN0(1) + M_RE + 1)),
        ({"propertyNames": {"type": "string"}}, node_bits(node_bits(SUB(1, 7)))),
        ({"contains": True}, node_bits(1.0)),
        ({"not": {}}, node_bits(LN0(0))),
        ({"prefixItems": [{}, False]}, node_bits(LN0(2) + LN0(0) + 1)),
        ({"enum": [1, "a", None]}, node_bits(LN0(3) + U(1) + U("a") + U(None))),
        ({"const": {"k": [1]}}, node_bits(U({"k": [1]}))),
        ({"format": "uuid"}, node_bits(UNI(10))),
        ({"pattern": RE}, node_bits(M_RE)),
        ({"pattern": "^a.*"}, node_bits(STR("^a.*"))),  # outside the fragment: its text
        ({"minimum": 0, "maxLength": 255, "exclusiveMaximum": 1.5}, node_bits(BOUND(0), BOUND(255), BOUND(1.5))),
        ({"uniqueItems": True}, node_bits(0.0)),
        ({"anyOf": [{}, {"type": "null"}]}, node_bits(LN0(2) + LN0(0) + node_bits(SUB(1, 7)))),
        ({"oneOf": [True]}, node_bits(LN0(1) + 1)),
        (
            {"properties": {"a": {}, "b": {}, "c": {}}, "dependentRequired": {"a": ["b", "c"], "b": ["a"]}},
            node_bits(LN0(3) + 3 * (STR("a") + LN0(0)), LN0(2) + (UNI(3) + SUB(2, 2)) + (UNI(3) + SUB(1, 2))),
        ),
        ({"$defs": {"x": {}, "y": True}, "$ref": "#/$defs/x"}, node_bits(LN0(2) + LN0(0) + 1, UNI(2))),
        ({"x-latent-type": "integer"}, node_bits(UNI(6))),
        ({"x-array-pattern": "(a b)*"}, node_bits(U("(a b)*"))),
        ({"x-key": True}, node_bits(0.0)),
        # What is no part of the candidate costs nothing and is not counted.
        ({"type": "string", "x-provenance": {"a": [1, 2, 3]}, "title": "t", "$schema": "s", "$comment": "c"}, node_bits(SUB(1, 7))),
    ],
    ids=repr,
)
def test_model_bits_of_each_keyword(schema: Any, expected: float) -> None:
    assert close(SCORER.model_bits(N(schema)), expected)


def test_model_bits_of_a_nested_record() -> None:
    schema = {"type": "object", "properties": {"id": {"type": "integer"}, "tags": {"type": "array", "items": {"type": "string"}}}, "required": ["id"]}
    leaf = node_bits(SUB(1, 7))
    tags = node_bits(SUB(1, 7), 1 + leaf)
    assert close(SCORER.model_bits(N(schema)), node_bits(SUB(1, 7), LN0(2) + STR("id") + leaf + STR("tags") + tags, SUB(1, 2)))


def test_model_bits_do_not_depend_on_the_order_keywords_were_added() -> None:
    one = SchemaNode(kw={"type": ["string", "null"], "enum": ["a", None, "b"], "maxLength": 3})
    other = SchemaNode(kw={"maxLength": 3, "enum": ["b", "a", None], "type": ["null", "string"]})
    assert SCORER.model_bits(one) == SCORER.model_bits(other)
    record = {"properties": {"a": {"type": "null"}, "b": {}}, "required": ["a", "b"], "type": "object"}
    reordered = {"type": "object", "required": ["b", "a"], "properties": {"b": {}, "a": {"type": "null"}}}
    assert SCORER.model_bits(N(record)) == SCORER.model_bits(N(reordered))


def test_a_reference_costs_the_choice_among_the_definitions_of_the_root() -> None:
    root = N({"$defs": {"a": {}, "b": {}, "c": {}, "d": {}}, "items": {"$ref": "#/$defs/a"}})
    assert close(SCORER.model_bits(root.kw["items"], root=root), node_bits(UNI(4)))
    assert close(SCORER.model_bits(root.kw["items"]), node_bits(0.0))  # no root, no definitions to choose among


def test_the_encoding_constants_are_listed_with_their_source() -> None:
    assert ENCODING_CONSTANTS["keyword_vocabulary"][0] == len(KEYWORDS) == len(set(KEYWORDS))
    assert all(source.startswith(("design", "plan")) for _, source in ENCODING_CONSTANTS.values())
    assert ENCODING_CONSTANTS["boolean_schema"] == (1.0, ENCODING_CONSTANTS["boolean_schema"][1]) and "plan" in ENCODING_CONSTANTS["boolean_schema"][1]
    assert FORMAT_ALPHABETS["uuid"] == 17 and FORMAT_ALPHABETS["date"] == 16 and FORMAT_ALPHABETS["email"] == 64 and len(FORMAT_ALPHABETS) == 10


# --- 19.3 scalars --------------------------------------------------------------------------------


def test_integers_with_and_without_bounds() -> None:
    values = [3, 3, 7, 10, -2]
    flag = 1.0  # the exception flag of the node
    assert data({"type": "integer"}, values) == (pytest.approx(flag + math.fsum(LZ(v) for v in values)), 1.0, 0)
    assert data({"type": "integer", "minimum": -2, "maximum": 13}, values)[0] == pytest.approx(flag + 5 * UNI(16))
    assert data({"type": "integer", "minimum": -5}, values)[0] == pytest.approx(flag + math.fsum(LN0(v + 5) for v in values))
    assert data({"type": "integer", "maximum": 10}, values)[0] == pytest.approx(flag + math.fsum(LN0(10 - v) for v in values))
    # An exclusive bound shifts the range by 1: the integers from -2 to 12.
    assert data({"type": "integer", "exclusiveMinimum": -3, "exclusiveMaximum": 13}, values)[0] == pytest.approx(flag + 5 * UNI(15))
    assert data({"type": "integer", "minimum": -2.5, "maximum": 13.5}, values)[0] == pytest.approx(flag + 5 * UNI(16))
    # `1.0` is the integer 1.
    assert data({"type": "integer"}, [1.0, 1]) == data({"type": "integer"}, [1, 1])


def test_numbers_code_their_decimal_places_and_then_the_range_or_the_digits() -> None:
    values = [0.5, 0.25, 3, 0.5]
    unbounded = math.fsum([2 * (LN0(1) + LZ(5)), LN0(2) + LZ(25), LN0(0) + LZ(3)])
    assert data({"type": "number"}, values)[0] == pytest.approx(1 + unbounded)
    bounded = math.fsum([2 * (LN0(1) + UNI(41)), LN0(2) + UNI(401), LN0(0) + UNI(5)])  # (4 - 0) * 10^d + 1 values
    assert data({"type": "number", "minimum": 0, "maximum": 4}, values)[0] == pytest.approx(1 + bounded)
    # With `integer` listed too, the integer is coded as one, and the type choice is paid.
    both = data({"type": ["integer", "number"]}, values)[0]
    assert both == pytest.approx(1 + CAT([1, 3]) + LZ(3) + math.fsum([2 * (LN0(1) + LZ(5)), LN0(2) + LZ(25)]))


def test_booleans_nulls_and_the_type_choice() -> None:
    values = [True, True, False, None, None, None]
    assert data({"type": ["boolean", "null"]}, values)[0] == pytest.approx(1 + CAT([3, 3]) + CAT([2, 1]))
    assert data({"type": "null"}, [None] * 9) == (1.0, 1.0, 0)
    # With no `type`, the choice is among all seven.
    assert data({}, values)[0] == pytest.approx(1 + CAT([3, 3, 0, 0, 0, 0, 0]) + CAT([2, 1]))


def test_strings_by_length_and_characters() -> None:
    values = ["ab", "é😀x", "", "ab"]
    lengths, utf8 = [2, 3, 0, 2], [2, 7, 0, 2]
    assert data({"type": "string"}, values)[0] == pytest.approx(1 + math.fsum(LN0(n) + 8 * b for n, b in zip(lengths, utf8, strict=True)))
    assert data({"type": "string", "minLength": 0, "maxLength": 3}, values)[0] == pytest.approx(1 + 4 * UNI(4) + 8 * sum(utf8))
    assert data({"type": "string", "maxLength": 7}, values)[0] == pytest.approx(1 + 4 * UNI(8) + 8 * sum(utf8))
    ids = ["123e4567-e89b-12d3-a456-426614174000"] * 2
    assert data({"type": "string", "format": "uuid"}, ids)[0] == pytest.approx(1 + 2 * (LN0(36) + 36 * math.log2(17)))
    assert data({"type": "string", "format": "uuid", "minLength": 36, "maxLength": 36}, ids)[0] == pytest.approx(1 + 2 * 36 * math.log2(17))
    # A Format with no alphabet in the table is coded like any string.
    assert data({"type": "string", "format": "regex"}, ["a+"])[0] == pytest.approx(1 + LN0(2) + 16)


def test_strings_under_a_pattern_are_coded_by_their_decomposition() -> None:
    pattern = "^(?:[0-9]{2,4}-[a-z]+|x)$(?!\\n)"
    values = ["12-ab", "1234-q", "x"]
    first = UNI(2) + (UNI(3) + 2 * math.log2(10)) + 0 + (LN0(1) + 2 * math.log2(26))
    second = UNI(2) + (UNI(3) + 4 * math.log2(10)) + 0 + (LN0(0) + math.log2(26))
    third = UNI(2)
    assert data({"type": "string", "pattern": pattern}, values) == (pytest.approx(1 + first + second + third), 1.0, 0)
    # A repeated literal costs its count; a repeated group is coded by its text.
    assert data({"pattern": "^(?:(?:a){0,3})$(?!\\n)", "type": "string"}, ["aa"])[0] == pytest.approx(1 + UNI(1) + UNI(4))
    assert data({"pattern": "^(?:(?:ab|c)*)$(?!\\n)", "type": "string"}, ["abc"])[0] == pytest.approx(1 + UNI(1) + LN0(3) + 24)
    # A Pattern outside the fragment only rejects: the Validator decides it, and the string is coded plainly.
    assert data({"type": "string", "pattern": "^a"}, ["ab", "ba"]) == (pytest.approx(1 + CAT([1, 1]) + U("ba") + LN0(2) + 16), pytest.approx(1 + CAT([1, 1]) + U("ba")), 1)


def test_a_candidate_that_rejects_two_values() -> None:
    values = [1, 2, 3, "four", 5.5, 6]
    total, exceptions, rejected = data({"type": "integer", "maximum": 5}, values)
    # "four" and 5.5 are not integers and 6 is above the maximum.
    assert rejected == 3
    assert exceptions == pytest.approx(1 + CAT([3, 3]) + U("four") + U(5.5) + U(6))
    assert total == pytest.approx(exceptions + math.fsum(LN0(5 - v) for v in (1, 2, 3)))
    # Every kind of scalar rejection.
    for schema, rejects in [
        ({"type": "string", "minLength": 2}, ["a"]), ({"type": "string", "maxLength": 1}, ["ab"]), ({"format": "date"}, ["2024-13-01"]),
        ({"pattern": "^(?:[0-9]+)$(?!\\n)"}, ["12a", "1\n"]), ({"minimum": 2}, [1, 1.5]), ({"exclusiveMinimum": 2}, [2]),
        ({"exclusiveMaximum": 2}, [2, 2.5]), ({"enum": [1, "a"]}, [True, 1.5, "b", None]), ({"const": None}, [False, 0, ""]),
    ]:  # fmt: skip
        assert data(schema, rejects)[2] == len(rejects), schema
        assert data(schema, rejects)[1] == pytest.approx(1 + CAT([0, len(rejects)]) + math.fsum(U(v) for v in rejects)), schema
    # A bound on numbers says nothing about a string, and `format` nothing about a number.
    assert data({"minimum": 5, "format": "date"}, ["2024-01-01", 7])[2] == 0


def test_const_and_enum_replace_the_value_code() -> None:
    assert data({"const": "only"}, ["only"] * 50) == (1.0, 1.0, 0)  # 0 bits a value
    assert data({"enum": ["a", "b", 3]}, ["a", "a", "b", 3.0, "a"])[0] == pytest.approx(1 + CAT([3, 1, 1]))
    assert data({"enum": ["a", "b", "never"]}, ["a", "b"])[0] == pytest.approx(1 + CAT([1, 1, 0]))  # an unused member is still a category
    assert data({"type": "string", "enum": ["a", "b"]}, ["a", "b"])[0] == pytest.approx(1 + CAT([1, 1]))  # no type choice on top
    assert data({"enum": [[1, {"k": None}], {}]}, [[1.0, {"k": None}], {}, {}, []])[2] == 1  # arrays and objects as members


def test_the_schema_false_rejects_every_row_and_an_empty_view_costs_nothing() -> None:
    assert data(False, [1, "a"]) == (pytest.approx(1 + CAT([0, 2]) + U(1) + U("a")),) * 2 + (2,)
    root = view([1, 2])
    assert SCORER.data_bits(N({"type": "string"}), root.subset(np.zeros(2, dtype=bool))) == (0.0, 0.0, 0)


# --- 19.4 arrays, Records, Maps, branches ----------------------------------------------------------


def test_a_list_codes_its_length_and_its_elements() -> None:
    arrays = [[1, 2], [], [3]]
    elements = 1 + LZ(1) + LZ(2) + LZ(3)
    assert data({"type": "array", "items": {"type": "integer"}}, arrays)[0] == pytest.approx(1 + LN0(2) + LN0(0) + LN0(1) + elements)
    assert data({"type": "array", "items": {"type": "integer"}, "minItems": 0, "maxItems": 3}, arrays)[0] == pytest.approx(1 + 3 * UNI(4) + elements)
    assert data({"type": "array", "items": {"type": "integer"}, "minItems": 1}, arrays)[2] == 1  # [] is too short
    # `contains` and `uniqueItems` only reject.
    base = data({"type": "array", "items": {"type": "integer"}}, [[1, 2], [3]])[0]
    assert data({"type": "array", "items": {"type": "integer"}, "uniqueItems": True, "contains": {"minimum": 0}}, [[1, 2], [3]])[0] == pytest.approx(base)
    assert data({"type": "array", "uniqueItems": True}, [[1, 1.0], [1, 2]])[2] == 1
    assert data({"type": "array", "contains": {"type": "string"}}, [[1], ["a", 1]])[2] == 1


def test_a_tuple_with_a_longer_array() -> None:
    arrays = [[1, "a"], [2, "b", None]]
    schema = {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "string"}], "items": False}
    total, exceptions, rejected = data(schema, arrays)
    # The element past the prefix is an exception: the array itself is still coded.
    assert rejected == 1
    past = 1 + CAT([0, 1]) + U(None)
    assert exceptions == pytest.approx(1 + 1 + 1 + past)  # the flags of the array node and the two positions
    assert total == pytest.approx(exceptions + LN0(2) + LN0(3) + LZ(1) + LZ(2) + 2 * (LN0(1) + 8))
    # With a subschema for the rest, the element is coded under it.
    open_rest = {**schema, "items": {"type": "null"}}
    assert data(open_rest, arrays) == (pytest.approx(1 + 1 + 1 + 1 + LN0(2) + LN0(3) + LZ(1) + LZ(2) + 2 * (LN0(1) + 8)), 4.0, 0)


def test_a_closed_record_with_one_unknown_key() -> None:
    objects = [{"a": 1}, {"a": 2, "zz": [True]}, {}]
    schema = {"type": "object", "properties": {"a": {"type": "integer"}}, "additionalProperties": False}
    total, exceptions, rejected = data(schema, objects)
    assert rejected == 1
    unknown = STR("zz") + 1 + CAT([0, 1]) + U([True])
    assert exceptions == pytest.approx(1 + 1 + unknown)  # the flags of the Record and of `a`, then the member
    assert total == pytest.approx(exceptions + CAT([2, 1]) + LZ(1) + LZ(2))
    # Without the unknown key the closed Record pays nothing for extras.
    assert data(schema, [{"a": 1}, {"a": 2}, {}]) == (pytest.approx(1 + 1 + CAT([2, 1]) + LZ(1) + LZ(2)), 2.0, 0)


def test_an_open_record_with_extras() -> None:
    objects = [{"a": 1}, {"a": 2, "zz": [True], "y": None}, {"a": 3}]
    schema = {"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}
    extras = CAT([2, 1]) + LN0(2) + STR("zz") + U([True]) + STR("y") + U(None)
    assert data(schema, objects) == (pytest.approx(1 + 1 + LZ(1) + LZ(2) + LZ(3) + extras), 2.0, 0)
    # No extras at all: the flag alone, CAT(n, 0).
    assert data(schema, [{"a": 1}, {"a": 2}, {"a": 3}])[0] == pytest.approx(1 + 1 + LZ(1) + LZ(2) + LZ(3) + CAT([3, 0]))
    # A subschema for the extras codes their values; a missing required key rejects the object.
    typed = {**schema, "additionalProperties": {"type": "null"}}
    assert data(typed, [{"a": 1, "y": None}])[0] == pytest.approx(1 + 1 + LZ(1) + CAT([0, 1]) + LN0(1) + STR("y") + 1)
    assert data(schema, [{"b": 1}, {"a": 1}])[2] == 1


def test_a_map_with_and_without_max_properties() -> None:
    objects = [{"k1": 1, "k2": 2}, {"k3": 3}, {}]
    keys = STR("k1") + STR("k2") + STR("k3")
    values = 1 + LZ(1) + LZ(2) + LZ(3)
    schema = {"type": "object", "additionalProperties": {"type": "integer"}}
    assert data(schema, objects) == (pytest.approx(1 + LN0(2) + LN0(1) + LN0(0) + keys + values), 2.0, 0)
    assert data({**schema, "maxProperties": 3}, objects)[0] == pytest.approx(1 + 3 * UNI(4) + keys + values)
    assert data({**schema, "minProperties": 1}, objects)[2] == 1
    # Keys under `propertyNames` are coded as strings under it.
    named = {**schema, "propertyNames": {"pattern": "^(?:k[0-9])$(?!\\n)"}}
    assert data(named, objects)[0] == pytest.approx(1 + LN0(2) + LN0(1) + LN0(0) + 3 * math.log2(10) + values)
    assert data(named, [{"k1": 1}, {"other": 1}])[2] == 1  # an object with a key the names refuse is rejected
    # `patternProperties` governs the members whose keys match.
    by_pattern = {"type": "object", "patternProperties": {"^(?:k[0-9])$(?!\\n)": {"type": "integer"}}, "additionalProperties": False}
    assert data(by_pattern, [{"k1": 1}, {"k2": 2, "zz": 0}])[2] == 1


def test_a_key_under_pattern_properties_is_coded_by_its_pattern_and_its_value_by_the_patterns_schema() -> None:
    # A partitioned object: a field beside Map entries. An entry's key costs its decomposition under the Pattern (one digit)
    # where the same key under `additionalProperties` costs the string, and its value is coded under the Pattern's schema.
    objects = [{"a": 1, "k1": 1}, {"a": 2, "k2": 2, "k3": 3}, {"a": 3}]
    fields = {"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}
    rest = {**fields, "additionalProperties": {"type": "integer"}}
    by_pattern = {**fields, "patternProperties": {"^(?:k[0-9])$(?!\\n)": {"type": "integer"}}}
    assert data(rest, objects)[2] == data(by_pattern, objects)[2] == 0
    assert data(rest, objects)[0] - data(by_pattern, objects)[0] == pytest.approx(STR("k1") + STR("k2") + STR("k3") - 3 * math.log2(10))
    # The value schema of the Pattern is the one that judges an entry; a key no Pattern matches is still coded as a string.
    assert data({**fields, "patternProperties": {"^(?:k[0-9])$(?!\\n)": {"type": "string"}}}, objects)[2] == 3  # the three entry values
    other = [{"a": 1, "zz": 1}]
    assert data(by_pattern, other) == data(fields, other)


def test_presence_terms_with_rules_and_field_groups() -> None:
    objects = [{"a": 1, "b": 1, "c": 1}, {"a": 1, "b": 1}, {"c": 1}, {}, {"d": 1, "c": 1}]
    root = view(objects)
    names = ["a", "b", "c", "d"]
    plain = CAT([2, 3]) + CAT([2, 3]) + CAT([3, 2]) + CAT([1, 4])
    assert SCORER.presence_bits(root, [], None, names) == pytest.approx(plain)
    assert SCORER.presence_bits(root, [], None) == pytest.approx(plain)  # by default, the keys that occur
    assert SCORER.presence_bits(root, ["c"], None, names) == pytest.approx(plain - CAT([3, 2]))
    # d -> c: `c` is coded only on the four objects without `d`.
    assert SCORER.presence_bits(root, [], {"d": ["c"]}, names) == pytest.approx(CAT([2, 3]) + CAT([2, 3]) + CAT([2, 2]) + CAT([1, 4]))
    # a <-> b is a Field_Group: one term for the two.
    assert SCORER.presence_bits(root, [], {"a": ["b"], "b": ["a"]}, names) == pytest.approx(CAT([2, 3]) + CAT([3, 2]) + CAT([1, 4]))
    # A property that never occurs still costs CAT(0, n).
    assert SCORER.presence_bits(root, [], None, ["a", "never"]) == pytest.approx(CAT([2, 3]) + CAT([0, 5]))


def test_the_bits_of_a_factorization_of_a_presence_matrix() -> None:
    # No factor: each key is coded as an optional property is.
    assert SCORER.factor_bits(4, 10, [], [(3, 7), (5, 5)]) == pytest.approx(CAT([3, 7]) + CAT([5, 5]))
    objects = [{"a": 1, "b": 1, "c": 1}, {"a": 1, "b": 1}, {"c": 1}, {}, {"d": 1, "c": 1}]
    assert SCORER.factor_bits(4, 5, [], [(2, 3), (2, 3), (3, 2), (1, 4)]) == pytest.approx(SCORER.presence_bits(view(objects), []))
    # A factor of two of the four keys that three of the ten objects have: its key set, its objects, and what it leaves of each key.
    with_factor = SCORER.factor_bits(4, 10, [(2, 3)], [(0, 7), (2, 5)])
    assert with_factor == pytest.approx(SUB(2, 4) + CAT([3, 7]) + CAT([0, 7]) + CAT([2, 5]))
    # The order of the factors and of the keys changes nothing, to the bit.
    assert SCORER.factor_bits(6, 9, [(2, 3), (3, 4)], [(0, 6), (1, 5), (4, 2)]) == SCORER.factor_bits(6, 9, [(3, 4), (2, 3)], [(4, 2), (0, 6), (1, 5)])
    assert SCORER.factor_bits(3, 0, [], []) == 0.0


def test_presence_bits_are_what_full_scoring_charges() -> None:
    objects = [{"a": 1, "b": 1, "c": 1}, {"a": 1, "b": 1}, {"c": 1}, {}, {"d": 1, "c": 1}]
    root = view(objects)
    properties = {name: {"const": 1} for name in "abcd"}  # 0 bits a value, 1 flag bit a property
    for required, rules in [([], None), (["c"], None), ([], {"d": ["c"]}), ([], {"a": ["b"], "b": ["a"]})]:
        schema: dict[str, Any] = {"type": "object", "properties": properties, "additionalProperties": False, "required": required}
        if rules:
            schema["dependentRequired"] = rules
        total, _, rejected = SCORER.data_bits(N(schema), root)
        accepted = root if not required else root.subset(np.array(["c" in o for o in objects]))
        other = 1 + 4 + (CAT([len(accepted), len(root) - len(accepted)]) + sum(U(o) for o in objects if "c" not in o) if required else 0)
        assert total == pytest.approx(other + SCORER.presence_bits(accepted, required, rules, list("abcd"))), (required, rules)
        assert rejected == len(root) - len(accepted)


def test_branches_by_the_callers_assignment_and_by_the_cheapest_accepting_branch() -> None:
    values = [1, 2, "a", None, 3]
    node = N({"anyOf": [{"type": "integer"}, {"type": ["string", "integer"]}]})
    root = view(values)
    by_cost = SCORER.data_bits(node, root)
    # An integer is cheaper under the first branch (no type choice); `null` has no branch.
    integers = 1 + LZ(1) + LZ(2) + LZ(3)
    strings = 1 + CAT([0, 1]) + LN0(1) + 8
    assert by_cost[2] == 1
    assert by_cost[0] == pytest.approx(1 + CAT([4, 1]) + U(None) + CAT([3, 1]) + integers + strings)
    given = np.array([1, 0, 1, -1, 0])
    assigned = SCORER.data_bits(node, root, assignments={node.nid: given})
    second = 1 + CAT([1, 1]) + LZ(1) + LN0(1) + 8
    assert assigned[0] == pytest.approx(1 + CAT([4, 1]) + U(None) + CAT([2, 2]) + (1 + LZ(2) + LZ(3)) + second)
    with pytest.raises(ValueError, match="one branch index per row"):
        SCORER.data_bits(node, root, assignments={node.nid: np.array([0, 1])})
    # `oneOf` is scored the same way.
    assert SCORER.data_bits(N({"oneOf": node_to_document(node)["anyOf"]}), root) == by_cost


def test_keywords_without_a_code_act_as_checks() -> None:
    assert data({"not": {"type": "null"}}, [None, 1])[2] == 1
    assert data({"allOf": [{"minimum": 2}, {"maximum": 3}]}, [1, 2, 3, 4])[2] == 2
    assert data({"if": {"type": "integer"}, "then": {"minimum": 0}, "else": False}, [1, -1, "a"])[2] == 2
    root = N({"$defs": {"small": {"maximum": 3}}, "type": "integer", "$ref": "#/$defs/small"})
    assert SCORER.data_bits(root, view([1, 5]))[2] == 1  # a reference beside other keywords is a check
    only = N({"$defs": {"small": {"type": "integer", "maximum": 3}}, "items": {"$ref": "#/$defs/small"}})
    assert SCORER.data_bits(only, view([[1, 5]])) == SCORER.data_bits(N({"items": {"type": "integer", "maximum": 3}}), view([[1, 5]]))


def test_flagged_rows_are_not_scored() -> None:
    documents = [{"a": 1}, {"a": "bad"}, {"a": 2}]
    store, flags = build_store(documents, 2), FlagSet()
    flags.flag_document(1)
    score = SCORER.score(N({"type": "object", "properties": {"a": {"type": "integer"}}}), root_view(store, flags))
    assert score.n_scored == 2 and score.n_rejected == 0


# --- 19.5 score ------------------------------------------------------------------------------------


def test_score_adds_model_and_data_bits() -> None:
    node = N({"type": "integer", "maximum": 5})
    score = SCORER.score(node, view([1, 2, 3, "four", 5.5, 6]))
    total, exceptions, rejected = SCORER.data_bits(node, view([1, 2, 3, "four", 5.5, 6]))
    assert score == Score(SCORER.model_bits(node), total, exceptions, rejected, 6)
    assert score.total == math.fsum((score.model_bits, score.data_bits)) and score.exception_bits <= score.data_bits


def test_local_scoring_spells_out_implied_children_with_naive_merge() -> None:
    documents = [{"id": 1, "tags": ["x"]}, {"id": 2, "tags": []}, {"id": 3, "tags": ["y", "z"]}]
    root = view(documents)
    implied = N({"type": "object", "properties": {"id": {}, "tags": {}}, "required": ["id", "tags"]})
    spelled = N({"type": "object", "properties": {"id": {"type": ["integer"]}, "tags": {"type": ["array"], "items": {"type": ["string"]}}}, "required": ["id", "tags"]})
    assert node_to_document(naive_node(root.child_key("tags"))) == {"type": ["array"], "items": {"type": ["string"]}}
    assert SCORER.score(implied, root) == SCORER.score(spelled, root)
    # `true` means anything and is left alone; so is `{}` when the node is scored as it is.
    anything = N({"type": "object", "properties": {"id": True, "tags": True}, "required": ["id", "tags"]})
    assert SCORER.score(anything, root).data_bits == SCORER.data_bits(implied, root)[0]
    assert SCORER.score(anything, root).data_bits > SCORER.score(implied, root).data_bits
    # Elements and Map values are implied the same way.
    assert SCORER.score(N({"type": "array", "items": {}}), view([[1, 2], [3]])) == SCORER.score(N({"type": "array", "items": {"type": ["integer"]}}), view([[1, 2], [3]]))
    assert SCORER.score(N({"type": "object", "additionalProperties": {}}), view([{"a": "x"}])) == SCORER.score(
        N({"type": "object", "additionalProperties": {"type": ["string"]}}), view([{"a": "x"}])
    )


def test_expected_exception_bits_is_the_good_turing_charge() -> None:
    values = view(["a", "a", "b", "longer", 7])
    singletons = values.subset(np.array([False, False, True, True, True]))
    mean = (U("b") + U("longer") + U(7)) / 3
    assert SCORER.expected_exception_bits(3, singletons) == pytest.approx(3 * mean)
    assert SCORER.expected_exception_bits(0, singletons) == 0.0
    assert SCORER.expected_exception_bits(2, values.subset(np.zeros(5, dtype=bool))) == 0.0
    with pytest.raises(ValueError, match="count"):
        SCORER.expected_exception_bits(-1, singletons)


# --- the five Judgment_Call comparisons of the design ----------------------------------------------


def record_candidate(keys: list[str], required: list[str]) -> SchemaNode:
    return N({"type": "object", "properties": {key: {} for key in keys}, "required": required})


MAP = {"type": "object", "additionalProperties": {}}


def test_record_or_map() -> None:
    fixed = [{"id": i, "name": f"n{i}", "active": i % 2 == 0} for i in range(40)]
    root = view(fixed)
    assert SCORER.score(record_candidate(["active", "id", "name"], ["active", "id", "name"]), root).total < SCORER.score(N(MAP), root).total
    # Keys that are data: every object has its own.
    keyed = [{f"user{i}_{j}": i + j for j in range(3)} for i in range(40)]
    root = view(keyed)
    every = sorted({key for document in keyed for key in document})
    assert SCORER.score(N(MAP), root).total < SCORER.score(record_candidate(every, []), root).total


def closed_and_open(documents: list[Any]) -> tuple[float, float]:
    """The two description lengths of the Closed-or-Open-Record decision (design, Judgment-call table)."""
    root = view(documents)
    counts: dict[str, int] = {}
    for document in documents:
        for key in document:
            counts[key] = counts.get(key, 0) + 1
    keys = sorted(counts)
    open_node = record_candidate(keys, [])
    closed_node = N({**node_to_document(open_node), "additionalProperties": False})
    open_score = SCORER.score(open_node, root)
    singles = [key for key in keys if counts[key] == 1]
    members = root.child_map()
    singleton_rows = members.subset(np.isin(members.array("key"), [root.store.key_id(key) for key in singles]))
    closed_score = SCORER.score(closed_node, root)
    assert closed_score.model_bits == pytest.approx(open_score.model_bits + 1)  # the closed candidate's one extra model bit
    return closed_score.total + SCORER.expected_exception_bits(len(singles), singleton_rows), open_score.total


def test_closed_or_open_record() -> None:
    stable = [{"a": i, "b": str(i)} for i in range(60)]
    closed, opened = closed_and_open(stable)
    assert closed < opened  # one model bit against the extras flag CAT(n, 0)
    # Many keys seen once: more unseen keys are to be expected, and closing is charged for them.
    growing = [{"a": i, f"extra{i}": i} for i in range(60)]
    closed, opened = closed_and_open(growing)
    assert opened < closed


def test_tuple_or_list() -> None:
    pairs = [[i, f"s{i}"] for i in range(40)]
    root = view(pairs)
    tuple_node = N({"type": "array", "prefixItems": [{}, {}], "items": False})
    list_node = N({"type": "array", "items": {}})
    assert SCORER.score(tuple_node, root).total < SCORER.score(list_node, root).total
    # Arrays of one kind and many lengths: the Tuple names every position and gains nothing.
    runs = [list(range(i % 9)) for i in range(40)]
    root = view(runs)
    longest = N({"type": "array", "prefixItems": [{}] * 8, "items": False})
    assert SCORER.score(list_node, root).total < SCORER.score(longest, root).total


def enum_candidates(values: list[Any]) -> tuple[float, float]:
    root = view(values)
    distinct = sorted(set(values))
    closed = SCORER.score(N({"enum": distinct}), root)
    singles = [value for value in distinct if values.count(value) == 1]
    singleton_rows = root.subset(np.array([value in singles for value in values]))
    return closed.total + SCORER.expected_exception_bits(len(singles), singleton_rows), SCORER.score(N({"type": "string"}), root).total


def test_closed_or_open_enum() -> None:
    closed, opened = enum_candidates(["red", "green", "blue"] * 30)
    assert closed < opened
    closed, opened = enum_candidates([f"name-{i}" for i in range(90)])  # every value a singleton
    assert opened < closed


def test_merge_or_split() -> None:
    circles = [{"kind": "circle", "radius": i} for i in range(30)]
    squares = [{"kind": "square", "side": i, "label": f"s{i}"} for i in range(30)]
    root = view(circles + squares)
    merged = record_candidate(["kind", "label", "radius", "side"], ["kind"])
    split = N({"anyOf": [node_to_document(record_candidate(["kind", "radius"], ["kind", "radius"])), node_to_document(record_candidate(["kind", "label", "side"], ["kind", "label", "side"]))]})
    groups = np.array([0] * 30 + [1] * 30)
    assert SCORER.score(split, root, assignments={split.nid: groups}).total < SCORER.score(merged, root).total
    # The same documents with no assignment: each goes to its cheapest accepting branch, which is its group.
    assert SCORER.score(split, root).total == SCORER.score(split, root, assignments={split.nid: groups}).total
    # One shape split in two arbitrary halves costs the second branch and the choice for nothing.
    same = view(circles * 2)
    halves = N({"anyOf": [node_to_document(record_candidate(["kind", "radius"], ["kind", "radius"]))] * 2})
    assert SCORER.score(record_candidate(["kind", "radius"], ["kind", "radius"]), same).total < SCORER.score(halves, same, assignments={halves.nid: groups}).total


def test_scores_do_not_depend_on_document_order_or_chunking() -> None:
    documents = [{"id": i, "tags": ["x"] * (i % 3), "note": None if i % 4 else "n"} for i in range(25)] + [[1, "a"], "s", 3.5]
    node = N({"type": "object", "properties": {"id": {"type": "integer", "minimum": 3}, "tags": {}}, "required": ["id"], "additionalProperties": False})
    first = SCORER.score(node, view(documents, chunk=4))
    assert first.n_rejected > 0
    assert SCORER.score(node, view(documents[::-1], chunk=7)) == first
    assert SCORER.score(node, view(documents[5:] + documents[:5], chunk=100)) == first


# --- the score of a bound candidate on its quantities (task 21.9) --------------------------------


def test_a_quantity_score_codes_integers_as_the_node_would() -> None:
    quantities = [(3, 2), (7, 1), (120, 1)]
    for low, high in ((None, None), (0, None), (3, 120), (None, 127)):
        kw = {keyword: limit for keyword, limit in (("minimum", low), ("maximum", high)) if limit is not None}
        score = SCORER.quantity_score("number", quantities, low, high)
        assert close(score.model_bits, SCORER.model_bits(N(kw))) and score.n_scored == 4 and score.exception_bits == 0.0
        assert close(score.data_bits, SCORER._integer_bits(N(kw), quantities))
    assert close(SCORER.quantity_score("number", quantities, 3, 120).data_bits, 4 * UNI(118))
    assert close(SCORER.quantity_score("number", [(1.0, 2), (4, 1)], 0).data_bits, 2 * LN0(1) + LN0(4))  # integral floats are integers


def test_a_quantity_score_codes_non_integral_numbers_and_counts() -> None:
    numbers = [(0.5, 3), (0.25, 1)]
    assert close(SCORER.quantity_score("number", numbers, 0, 1).data_bits, SCORER._number_bits(N({"minimum": 0, "maximum": 1}), numbers))
    # One limit alone: the distance from it in units of the value's last decimal place.
    assert close(SCORER.quantity_score("number", numbers, 0).data_bits, 3 * (LN0(1) + LN0(5)) + LN0(2) + LN0(25))
    assert close(SCORER.quantity_score("number", numbers, 0.25).data_bits, 3 * (LN0(1) + LN0(2)) + LN0(2) + LN0(0))
    assert close(SCORER.quantity_score("number", numbers, None, 1).data_bits, 3 * (LN0(1) + LN0(5)) + LN0(2) + LN0(75))
    assert close(SCORER.quantity_score("number", numbers).data_bits, 3 * (LN0(1) + LZ(5)) + LN0(2) + LZ(25))
    assert SCORER.quantity_score("number", numbers, 0).data_bits < SCORER.quantity_score("number", numbers).data_bits
    # The double 0.1 is a little above 1/10: the value 0.1 is at distance 0 from it, never a negative one.
    assert close(SCORER.quantity_score("number", [(0.1, 1), (0.7, 1)], 0.1).data_bits, 2 * LN0(1) + LN0(0) + LN0(5))
    sizes = [(2, 5), (4, 1)]
    for family, (low_keyword, high_keyword) in (("length", ("minLength", "maxLength")), ("items", ("minItems", "maxItems")), ("properties", ("minProperties", "maxProperties"))):
        score = SCORER.quantity_score(family, sizes, 2, 4)
        assert close(score.data_bits, 6 * UNI(3)) and close(score.model_bits, SCORER.model_bits(N({low_keyword: 2, high_keyword: 4})))
        assert close(SCORER.quantity_score(family, sizes, 2).data_bits, 5 * LN0(0) + LN0(2))
        assert close(SCORER.quantity_score(family, sizes).data_bits, 5 * LN0(2) + LN0(4))
    uncoded = SCORER.quantity_score(None, sizes, 2, 4)
    assert uncoded.data_bits == 0.0 and close(uncoded.model_bits, SCORER.model_bits(N({"minLength": 2, "maxLength": 4})))
    with pytest.raises(ValueError, match="a quantity family is one of"):
        SCORER.quantity_score("size", sizes)


def test_the_cheapest_branch_of_rows_scored_together_is_that_of_each_row_scored_alone() -> None:
    import random

    from jsinfer.mdl.scorer import _Context, _Tally

    random_ = random.Random(8)
    node = N({"anyOf": [
        {"type": "object", "properties": {"kind": {"const": "p"}, "n": {"type": "integer", "maximum": 50}}, "required": ["kind", "n"]},
        {"type": "object", "properties": {"kind": {"const": "q"}, "list": {"type": "array", "items": {"anyOf": [{"type": "integer"}, {"type": "string", "maxLength": 2}]}}}, "required": ["kind"]},
        {"type": "object", "properties": {"n": {"type": "integer"}}, "required": ["n"], "additionalProperties": False},
        {"type": ["integer", "string"]},
        {"type": "integer", "minimum": 3},
        False,
    ]})  # fmt: skip

    def value() -> Any:
        return random_.choice([
            {"kind": "p", "n": random_.randrange(100)},  # the first branch, or none above 50
            {"kind": "q", "list": [random_.choice([1, "ab", "abc", None]) for _ in range(random_.randrange(3))]},  # a value below may reject
            {"n": random_.randrange(100)}, {"n": "x"}, {"kind": "p"}, random_.randrange(8), "text", None, [1],
        ])  # fmt: skip

    for size in (1, 7, 300):
        rows = view([value() for _ in range(size)])
        context = _Context(node, {}, local=False)
        branches = node.kw["anyOf"]
        expected = []
        for row in range(len(rows)):  # the definition: each row alone under each branch
            mask = np.zeros(len(rows), dtype=bool)
            mask[row] = True
            best = (math.inf, -1)
            for index, branch in enumerate(branches):
                tally = _Tally()
                SCORER._data(branch, rows.subset(mask), tally, context)
                if tally.rejected == 0:
                    best = min(best, (math.fsum(tally.data), index))
            expected.append(best[1])
        assert SCORER._cheapest_branches(branches, rows, context).tolist() == expected
        assert size < 300 or set(expected) == {-1, 0, 1, 2, 3, 4}  # noqa: PLR2004
