"""The primitive codes of the MDL_Scorer (task 19.1): each against values computed by hand."""

from __future__ import annotations

import itertools
import math
from fractions import Fraction

import pytest

from jsinfer.mdl.codes import BOUND, CAT, INTEGER_LIMITS, LN, LN0, LZ, NUM, STR, SUB, UNI, U, decimal_parts, decimal_places, exact, is_integral

C = math.log2(2.865064)
TAG = math.log2(7)


def close(a: float, b: float) -> bool:
    return math.isclose(a, b, rel_tol=1e-12, abs_tol=1e-12)


def test_ln_adds_the_positive_iterated_logarithms() -> None:
    assert LN(1) == C  # log2 1 = 0 is not a positive term
    assert LN(2) == C + 1  # log2 2 = 1, log2 1 = 0
    assert close(LN(4), C + 2 + 1)  # 2, then log2 2 = 1, then 0
    assert close(LN(16), C + 4 + 2 + 1)
    assert close(LN(3), C + math.log2(3) + math.log2(math.log2(3)))  # the next term is negative
    assert LN0(0) == LN(1) and LN0(15) == LN(16)
    assert math.isfinite(LN(10**400)) and LN(10**400) > LN(10**399)  # beyond any float
    for bad in (0, -1, 1.0, True):
        with pytest.raises(ValueError, match="LN"):
            LN(bad)  # type: ignore[arg-type]


def test_lz_uni_and_sub() -> None:
    assert LZ(0) == 1 + LN0(0) and LZ(-3) == LZ(3) == 1 + LN(4)
    assert UNI(0) == UNI(1) == 0.0 and UNI(2) == 1.0 and UNI(7) == TAG
    assert SUB(0, 7) == LN0(0) and SUB(7, 7) == LN0(7)
    assert close(SUB(2, 7), LN0(2) + math.log2(21))
    with pytest.raises(ValueError, match="subset size"):
        SUB(3, 2)


def test_cat_is_the_kt_code_of_the_counts() -> None:
    # One symbol of two: probability 1/2. Two equal symbols: 1/2 * 3/4. One of each: 1/2 * 1/4.
    assert close(CAT([1, 0]), 1.0)
    assert close(CAT([2, 0]), -math.log2(3 / 8))
    assert close(CAT([1, 1]), 3.0)
    # Three categories, sequence a a b: 1/3 * (3/2)/(5/2) * (1/2)/(7/2).
    assert close(CAT([2, 1, 0]), -math.log2((1 / 3) * (3 / 5) * (1 / 7)))
    assert CAT([]) == CAT([0, 0]) == CAT([5]) == 0.0  # nothing to code, or nothing to choose
    assert CAT([900, 100]) < 1000 * 0.5 < CAT([500, 500])  # a skewed sequence is cheaper than a bit a symbol
    with pytest.raises(ValueError, match="CAT"):
        CAT([1, -1])


def test_cat_does_not_depend_on_the_order_of_its_counts() -> None:
    counts = [3, 0, 17, 1, 1, 250, 4]
    results = {CAT(order) for order in itertools.islice(itertools.permutations(counts), 400)}
    assert len(results) == 1  # bit for bit
    assert CAT(iter(counts)) == CAT(tuple(counts))


def test_str_counts_utf8_bytes() -> None:
    assert STR("") == LN0(0)
    assert STR("abc") == LN0(3) + 24
    assert STR("é😀") == LN0(6) + 48


def test_decimal_forms() -> None:
    assert decimal_parts(0) == (0, 0) and decimal_parts(0.0) == (0, 0)
    assert decimal_parts(1500) == (15, 2) and decimal_parts(-2.5) == (-25, -1)
    assert decimal_parts(0.1) == (1, -1)  # the shortest form, not the 55 digits of the double
    assert decimal_parts(1e-7) == (1, -7) and decimal_parts(1e22) == (1, 22)
    assert decimal_parts(Fraction(1, 4)) == (25, -2) and decimal_parts(Fraction(1, 3)) == (3333333333333333, -16)
    assert decimal_places(2.5) == 1 and decimal_places(0.125) == 3 and decimal_places(40) == 0 and decimal_places(1e30) == 0
    assert is_integral(1.0) and is_integral(7) and not is_integral(0.5)
    assert exact(0.1) == Fraction(3602879701896397, 36028797018963968)  # exactly the double
    for bad in (True, "1", float("inf"), float("nan")):
        with pytest.raises(ValueError, match="Number_Value"):
            exact(bad)  # type: ignore[arg-type]


def test_num_and_bound() -> None:
    assert NUM(3) == LZ(3) and NUM(-3.0) == LZ(3) and NUM(10**30) == LZ(10**30)
    assert NUM(0.25) == LZ(25) + LZ(-2) and NUM(0.1) == LZ(1) + LZ(-1)
    flag = math.log2(3)
    assert BOUND(0) == BOUND(0.0) == flag
    assert BOUND(255) == flag + 4 and BOUND(-(2**63)) == flag + 4 and BOUND(2**64 - 1) == flag + 4
    assert BOUND(100) == flag + LZ(1) + LZ(2)  # a round number: cheaper than an integer limit
    assert BOUND(0.5) == flag + LZ(5) + LZ(-1)
    assert BOUND(1234567) > BOUND(1200000) > BOUND(1000000)
    assert len(INTEGER_LIMITS) == 13  # 16 limits, 0 four times


def test_the_universal_value_code() -> None:
    assert U(None) == TAG and U(True) == U(False) == TAG + 1
    assert U(7) == TAG + LZ(7) and U(1.5) == TAG + LZ(15) + LZ(-1) and U("ab") == TAG + LN0(2) + 16
    assert close(U([]), TAG + LN0(0)) and close(U({}), TAG + LN0(0))
    nested = [1, {"a": None, "b": ["é", []]}, True]
    expected = math.fsum([
        TAG + LN0(3),  # the array
        TAG + LZ(1),
        TAG + LN0(2), STR("a"), TAG, STR("b"),  # the object, its keys, null
        TAG + LN0(2), TAG + STR("é"), TAG + LN0(0),  # the inner array, its string, its empty array
        TAG + 1,
    ])  # fmt: skip
    assert close(U(nested), expected)
    assert U({"b": 1, "a": [2]}) == U({"a": [2], "b": 1})  # key order does not matter
    assert U((1, 2)) == U([1, 2])
    with pytest.raises(ValueError, match="JSON value"):
        U({1, 2})


@pytest.mark.parametrize("value", [0, 1, -1, 2**70, 0.1, -1e-300, 1e300, "", "x" * 1000, None, True, [], {}, [[[{"k": [1.5]}]]]])
def test_every_code_is_finite_and_non_negative(value: object) -> None:
    assert 0.0 <= U(value) < math.inf
    if isinstance(value, int | float) and not isinstance(value, bool):
        assert 0.0 <= NUM(value) < math.inf and 0.0 <= BOUND(value) < math.inf
