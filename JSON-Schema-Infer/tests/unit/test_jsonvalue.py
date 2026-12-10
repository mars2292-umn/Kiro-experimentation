"""The JSON value model: types, equality, the canonical representative, and order (task 11.2)."""

from __future__ import annotations

import itertools
import json

import numpy as np
import pytest

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import (
    JType,
    canonical_key,
    canonical_value,
    code_points,
    jtype,
    type_names,
    value_order,
)

BIG = 2**70


def test_jtype_ranks_are_the_ones_the_design_fixes() -> None:
    assert [(t.name, int(t)) for t in JType] == [
        ("NULL", 0),
        ("BOOLEAN", 1),
        ("INTEGER", 2),
        ("NUMBER", 3),
        ("STRING", 4),
        ("ARRAY", 5),
        ("OBJECT", 6),
    ]


@pytest.mark.parametrize(
    ("literal", "expected"),
    [
        ("null", JType.NULL),
        ("true", JType.BOOLEAN),
        ("false", JType.BOOLEAN),
        ("1", JType.INTEGER),
        ("1.0", JType.INTEGER),
        ("1e3", JType.INTEGER),
        ("-0.0", JType.INTEGER),
        ("1180591620717411303424", JType.INTEGER),  # 2^70
        ("1e300", JType.INTEGER),
        ("0.1", JType.NUMBER),
        ("-2.5", JType.NUMBER),
        ("1e-3", JType.NUMBER),
        ('"1"', JType.STRING),
        ("[]", JType.ARRAY),
        ("{}", JType.OBJECT),
    ],
)
def test_jtype_classifies_a_parsed_literal(literal: str, expected: JType) -> None:
    assert jtype(json.loads(literal)) is expected


def test_booleans_are_never_numbers() -> None:
    assert jtype(True) is JType.BOOLEAN
    assert jtype(False) is JType.BOOLEAN
    assert canonical_key(True) != canonical_key(1)
    assert canonical_key(False) != canonical_key(0)
    assert canonical_key(False) != canonical_key(0.0)
    assert canonical_value(True) is True


@pytest.mark.parametrize("literal", ["1e400", "-1e400", "NaN", "Infinity", "-Infinity"])
@pytest.mark.parametrize("function", [jtype, canonical_key, canonical_value, value_order])
def test_non_finite_numbers_are_rejected_not_classified(function, literal: str) -> None:
    value = json.loads(literal)
    with pytest.raises(ValueError):
        function(value)
    with pytest.raises(ValueError):
        canonical_value({"a": [value]})


@pytest.mark.parametrize("value", [(1, 2), {1}, b"x", 1 + 0j, object()])
def test_a_value_that_is_not_json_is_a_type_error(value: object) -> None:
    with pytest.raises(TypeError):
        jtype(value)


def test_integral_numbers_share_a_key_however_they_were_written() -> None:
    assert canonical_key(1) == canonical_key(1.0) == (JType.INTEGER, 1)
    assert canonical_key(1000) == canonical_key(json.loads("1e3"))
    assert canonical_key(0) == canonical_key(-0.0) == canonical_key(0.0)
    assert type(canonical_key(1.0)[1]) is int
    assert type(canonical_key(-0.0)[1]) is int


def test_scalars_of_different_types_never_share_a_key() -> None:
    scalars = [None, False, True, 0, 1, 0.5, "", "1", "true", "null"]
    keys = [canonical_key(s) for s in scalars]
    for (i, a), (j, b) in itertools.combinations(enumerate(keys), 2):
        assert a != b, (scalars[i], scalars[j])


def test_big_integers_compare_exactly_not_through_float() -> None:
    # 2^70 + 1 rounds to the float 2^70, so a float comparison would call them equal.
    assert float(BIG + 1) == float(BIG)
    assert canonical_key(BIG) == canonical_key(float(BIG)) == (JType.INTEGER, BIG)
    assert canonical_key(BIG + 1) != canonical_key(BIG)
    assert canonical_key(BIG + 1) != canonical_key(float(BIG))
    assert value_order(BIG) < value_order(BIG + 1)
    assert value_order(float(BIG)) < value_order(BIG + 1)
    assert canonical_value(float(BIG)) == BIG and type(canonical_value(float(BIG))) is int
    assert canonical_value(BIG + 1) == BIG + 1


def test_a_non_integral_number_keeps_its_binary64_value() -> None:
    assert canonical_key(0.1) == (JType.NUMBER, 0.1)
    assert canonical_key(0.1) != canonical_key(0.1 + 2**-56)
    assert canonical_key(0.1) != canonical_key(0)
    assert canonical_value(0.1) == 0.1 and type(canonical_value(0.1)) is float
    # 0.1 + 0.2 is a different binary64 value from 0.3.
    assert canonical_key(0.1 + 0.2) != canonical_key(0.3)


def test_canonical_key_takes_scalars_only() -> None:
    with pytest.raises(TypeError):
        canonical_key([1])  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        canonical_key({"a": 1})  # type: ignore[arg-type]


def test_canonical_value_turns_integral_floats_into_ints_at_every_depth() -> None:
    value = {"a": [1.0, 1e3, -0.0, 0.5, {"b": 2.0}], "c": 3.0, "d": "1.0", "e": None, "f": True}
    result = canonical_value(value)
    assert canonical_bytes(result) == (
        b'{"a":[1,1000,0,0.5,{"b":2}],"c":3,"d":"1.0","e":null,"f":true}'
    )
    # The input is left as it was.
    assert type(value["c"]) is float and type(value["a"][0]) is float


def test_canonical_bytes_of_equal_objects_do_not_depend_on_insertion_order() -> None:
    a = {"b": 1, "a": {"y": 2.0, "x": [1.0]}, "é": 0, "Z": 0}
    b = {"Z": 0.0, "é": 0, "a": {"x": [1], "y": 2}, "b": 1.0}
    assert canonical_bytes(a) != canonical_bytes(b)
    assert canonical_bytes(canonical_value(a)) == canonical_bytes(canonical_value(b))
    assert list(canonical_value(a)) == ["Z", "a", "b", "é"]
    assert list(canonical_value(a)["a"]) == ["x", "y"]


def test_object_keys_are_ordered_by_code_point_not_by_utf16_unit() -> None:
    # U+FF5E sorts after U+1F600 by UTF-16 unit and before it by code point.
    keys = ["\U0001f600", "～", "a"]
    assert list(canonical_value(dict.fromkeys(keys, 0))) == ["a", "～", "\U0001f600"]


def test_an_object_with_a_key_that_is_not_a_string_is_rejected() -> None:
    with pytest.raises(TypeError):
        canonical_value({1: "x"})


def test_value_order_sorts_by_type_rank_then_value() -> None:
    values = [{"a": 1}, [2], "b", 0.5, 10, None, True, "B", -1.5, 2.0, False, [1, 5], {"a": 0}, -3, ""]
    # Numbers are one type here: integral and non-integral values interleave by value.
    expected = [None, False, True, -3, -1.5, 0.5, 2.0, 10, "", "B", "b", [1, 5], [2], {"a": 0}, {"a": 1}]
    assert sorted(values, key=value_order) == expected
    assert sorted(reversed(values), key=value_order) == expected


def test_numbers_sort_by_value_whether_or_not_they_are_integral() -> None:
    assert sorted([2, 1.5, 1, 0.5], key=value_order) == [0.5, 1, 1.5, 2]
    assert sorted([2**70, 2.0**70 + 2.0**20, 2**70 - 1], key=value_order) == [2**70 - 1, 2**70, 2.0**70 + 2.0**20]
    assert value_order(1) == value_order(1.0) and value_order(1) != value_order(1.5)


def test_value_order_is_strict_exactly_where_canonical_keys_differ() -> None:
    scalars = [None, False, True, 0, -0.0, 1, 1.0, BIG, float(BIG), BIG + 1, 0.1, 0.5, "", "1", "a"]
    for a, b in itertools.product(scalars, repeat=2):
        same_key = canonical_key(a) == canonical_key(b)
        assert (value_order(a) == value_order(b)) is same_key, (a, b)
        assert (value_order(a) < value_order(b) or value_order(b) < value_order(a)) is not same_key


def test_value_order_of_containers_ignores_spelling_and_key_order() -> None:
    assert value_order([1.0, {"b": 1, "a": 2}]) == value_order([1, {"a": 2.0, "b": 1}])
    assert value_order({"b": 1, "a": 2}) == (JType.OBJECT, b'{"a":2,"b":1}')
    assert value_order([1, 2]) != value_order([2, 1])


def test_value_order_puts_strings_in_code_point_order() -> None:
    assert sorted(["\U0001f600", "～", "z"], key=value_order) == ["z", "～", "\U0001f600"]


def test_type_names_lists_number_only_for_mixed_integers_and_non_integral_numbers() -> None:
    observed = {jtype(v) for v in (1, 1.0, 0.1, 2**70)}
    assert observed == {JType.INTEGER, JType.NUMBER}
    assert type_names(observed) == ["number"]


def test_type_names_lists_integer_when_every_number_is_integral() -> None:
    observed = {jtype(json.loads(text)) for text in ("1", "1.0", "1e3", "-0.0")}
    assert type_names(observed) == ["integer"]
    assert type_names({JType.NUMBER}) == ["number"]


def test_type_names_follows_the_fixed_order_whatever_the_input_order() -> None:
    every = ["null", "boolean", "number", "string", "array", "object"]
    assert type_names(set(JType)) == every
    assert type_names(list(reversed(JType))) == every
    assert type_names({JType.OBJECT, JType.STRING, JType.INTEGER, JType.NULL}) == [
        "null",
        "integer",
        "string",
        "object",
    ]
    assert type_names(set()) == []


def test_type_names_rejects_what_is_not_a_jtype() -> None:
    with pytest.raises(ValueError):
        type_names({7})  # type: ignore[arg-type]
    with pytest.raises(ValueError):
        type_names({"integer"})  # type: ignore[arg-type]


def test_code_points_counts_an_astral_character_once() -> None:
    assert code_points("") == 0
    assert code_points("abc") == 3
    assert code_points("\U0001f600") == 1
    assert len("\U0001f600".encode("utf-16-le")) // 2 == 2
    # A combining sequence is two code points although it displays as one character.
    assert code_points("é") == 2


def test_number_subclasses_give_plain_python_numbers() -> None:
    # numpy's float64 is a float subclass; the key and the written value hold builtin types.
    class Count(int):
        pass

    assert type(canonical_key(np.float64(0.5))[1]) is float
    assert type(canonical_key(np.float64(2.0))[1]) is int
    assert type(canonical_key(Count(3))[1]) is int
    assert type(canonical_value([np.float64(0.5)])[0]) is float
    assert type(canonical_value({"a": Count(3)})["a"]) is int


def test_value_order_of_a_scalar_that_is_not_a_non_integral_number_is_its_canonical_key() -> None:
    for scalar in (None, True, 1.0, -0.0, float(BIG), "a"):
        assert value_order(scalar) == canonical_key(scalar)
        assert type(value_order(scalar)[1]) is type(canonical_key(scalar)[1])
    assert type(value_order(1.0)[1]) is int
    # A non-integral number takes the rank of the integers, so that numbers interleave.
    for scalar in (np.float64(0.5), 0.1):
        assert value_order(scalar) == (JType.INTEGER, float(scalar))
        assert canonical_key(scalar) == (JType.NUMBER, float(scalar))


def test_value_order_keys_of_containers_are_equal_exactly_for_equal_values() -> None:
    values = [[1], [1.0], [1, 1], [[1]], {"a": 1.0}, {"a": 1}, {"a": [1]}, [], {}]
    assert len({value_order(v) for v in values}) == 7
    # An array and an object never share a key, even when both are empty.
    assert value_order([]) < value_order({})


def test_value_order_rejects_what_is_not_json_inside_a_container() -> None:
    with pytest.raises(TypeError):
        value_order([{1: 2}])
    with pytest.raises(TypeError):
        value_order([(1, 2)])


def test_type_names_reads_the_ranks_of_a_uint8_column() -> None:
    column = np.array([4, 2, 0, 2], dtype=np.uint8)
    assert type_names(column) == ["null", "integer", "string"]
    assert type_names(np.array([3, 2], dtype=np.uint8)) == ["number"]
