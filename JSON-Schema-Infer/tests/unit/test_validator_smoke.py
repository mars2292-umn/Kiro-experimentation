"""How jsonschema-rs treats the numbers and strings the tool relies on (Requirements 29.3 and 1.6, task 14.3).

The first group confirms what the pipeline depends on: Python integers of any
size are instances, and they are compared exactly. The second group records
what the library does with two values the Ingestor never lets through, so
that a change in a later version of the library is noticed.
"""

from __future__ import annotations

import math
from typing import Any

import pytest

from jsinfer.io.validator import Validator

BIG = 2**70
V = Validator()


def valid(schema: Any, instance: Any) -> bool:
    return V.is_valid(V.compile(schema), instance)


def test_integers_beyond_64_bits_are_instances() -> None:
    for number in (2**63, 2**64, BIG, -(2**63) - 1, -BIG, 10**100):
        assert valid({"type": "integer"}, number) and valid({"type": "number"}, number)
        assert not valid({"type": "string"}, number)
        assert valid({"type": "array", "items": {"type": "integer"}}, [number, {"n": number}][:1])


@pytest.mark.parametrize(
    ("schema", "accepted", "rejected"),
    [
        ({"minimum": BIG}, [BIG, BIG + 1, 10**100], [BIG - 1, 0, -BIG]),
        ({"maximum": BIG}, [BIG, BIG - 1, -(10**100)], [BIG + 1, 10**100]),
        ({"exclusiveMinimum": BIG}, [BIG + 1], [BIG, BIG - 1]),
        ({"exclusiveMaximum": BIG}, [BIG - 1], [BIG, BIG + 1]),
        ({"const": BIG}, [BIG, float(BIG)], [BIG + 1, BIG - 1, str(BIG)]),
        ({"enum": [BIG, BIG + 2]}, [BIG, BIG + 2], [BIG + 1, BIG + 3]),
        ({"const": BIG + 1}, [BIG + 1], [BIG, BIG + 2, float(BIG)]),
        ({"minimum": 2**53 + 1}, [2**53 + 1, 2**53 + 2], [2**53, float(2**53)]),
        ({"maximum": 0.1}, [0, -BIG], [1, BIG]),
        ({"minimum": 0.5}, [1, BIG], [0, -BIG]),
    ],
)
def test_big_integers_are_compared_exactly(schema: Any, accepted: list[Any], rejected: list[Any]) -> None:
    assert [valid(schema, instance) for instance in accepted] == [True] * len(accepted)
    assert [valid(schema, instance) for instance in rejected] == [False] * len(rejected)


def test_numbers_are_equal_by_value_and_distinct_big_integers_are_distinct() -> None:
    assert valid({"const": 1}, 1.0) and valid({"enum": [1.0]}, 1) and not valid({"const": 1}, True)
    assert not valid({"uniqueItems": True}, [1, 1.0]) and valid({"uniqueItems": True}, [1, True])
    assert valid({"uniqueItems": True}, [BIG, BIG + 1]) and not valid({"uniqueItems": True}, [BIG, BIG])
    assert valid({"type": "integer"}, 1.0) and valid({"type": "integer"}, 1e300) and not valid({"type": "integer"}, 1.5)


def test_string_lengths_are_counted_in_code_points() -> None:
    assert valid({"minLength": 2, "maxLength": 2}, "😀😀") and not valid({"maxLength": 1}, "😀😀") and valid({"maxLength": 1}, "😀")


# --- recorded behaviour on values the Ingestor refuses ---------------------------------------


def test_a_non_finite_float_has_no_json_type_to_the_library() -> None:
    """Recorded: an infinity (what a float from an overflowing literal is) and NaN are of no JSON type.

    They are not of type `number`, nor of any other type, and no numeric
    bound applies to them: `minimum` and `maximum` both accept them. The
    Ingestor refuses such a literal as a parse failure, so no instance the
    pipeline validates holds one.
    """
    every_type = ["null", "boolean", "integer", "number", "string", "array", "object"]
    for value in (math.inf, -math.inf, math.nan):
        assert valid({"type": every_type}, value) is False
        assert all(valid({"type": name}, value) is False for name in every_type)
        assert valid({}, value) is True and valid(True, value) is True
        assert valid({"minimum": 0}, value) is True and valid({"maximum": 0}, value) is True
        assert valid({"const": 1}, value) is False and valid({"enum": [None]}, value) is False


def test_how_the_library_treats_a_string_with_an_unpaired_surrogate() -> None:
    """Recorded: a top-level string with an unpaired surrogate raises; inside a container it is taken as a string.

    No verdict on such a value is relied on: the Ingestor refuses the string
    as a parse failure.
    """
    for schema in ({"type": "string"}, {}, True, {"minLength": 1}):
        with pytest.raises(UnicodeEncodeError):
            valid(schema, "\ud800")
    assert valid({"items": {"type": "string"}}, ["\ud83d"]) is True and valid({"items": {"minLength": 2}}, ["\ud83d"]) is False
    assert valid({"type": "object"}, {"a": "x\udfff"}) is True and valid({"type": "object"}, {"\ud800": 1}) is True
    assert valid({"properties": {"a": {"type": "string"}}}, {"a": "x\udfff"}) is True
