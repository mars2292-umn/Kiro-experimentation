"""The primitive codes of the MDL_Scorer: code lengths, in bits.

Each function returns the length of a code word, never the word. A length is
a finite, non-negative float. Where a code reads a number it takes the
Number_Value exactly, as an ``int``, a ``Fraction``, or the ``float`` the
Ingestor produced (read through its shortest decimal form), and never does
arithmetic on floats that could round: a comparison uses the exact value of
the double, and a code its shortest decimal form. A sum of several terms is a
``math.fsum``, so it does not depend on the order of the terms.

``LN``     Rissanen's universal code for a positive integer
``LN0``    the same for a non-negative integer, ``LN(n + 1)``
``LZ``     a sign bit and ``LN0`` of the magnitude
``UNI``    one of ``k`` equally likely choices
``SUB``    a subset of size ``r`` of ``p`` things
``CAT``    a sequence over ``k`` categories, by its counts alone (Krichevsky-Trofimov)
``STR``    a string, by its UTF-8 bytes
``NUM``    a number, by its shortest decimal form
``BOUND``  the limit of a bound keyword; 0 and round numbers are cheap
``U``      any JSON value, with no schema (the universal value code)
"""

from __future__ import annotations

import math
from collections.abc import Iterable
from decimal import Decimal
from fractions import Fraction
from typing import Any, Final

Number = int | float | Fraction

_LN_CONSTANT: Final = math.log2(2.865064)
_LGAMMA_HALF: Final = math.lgamma(0.5)
_LOG_2: Final = math.log(2.0)

INTEGER_LIMITS: Final = frozenset(
    limit for bits in (8, 16, 32, 64) for limit in (-(2 ** (bits - 1)), 2 ** (bits - 1) - 1, 0, 2**bits - 1)
)
"""The signed and unsigned 8, 16, 32 and 64-bit limits: the candidates of bound selection."""

N_INTEGER_LIMITS: Final = 16
N_BOUND_FAMILIES: Final = 3
N_JSON_TYPES: Final = 7


def _count(n: Any, least: int, name: str) -> int:
    if isinstance(n, bool) or not isinstance(n, int) or n < least:
        raise ValueError(f"{name} takes an integer of at least {least}, got {n!r}")
    return n


def LN(n: int) -> float:  # noqa: N802 - the names of the design
    """Rissanen's universal integer code for ``n >= 1``: ``log2 c + log2 n + log2 log2 n + ...``, positive terms only."""
    terms = [_LN_CONSTANT]
    term = math.log2(_count(n, 1, "LN"))  # exact for any int, however large
    while term > 0.0:
        terms.append(term)
        term = math.log2(term)
    return math.fsum(terms)


def LN0(n: int) -> float:  # noqa: N802
    """``LN(n + 1)``, for ``n >= 0``."""
    return LN(_count(n, 0, "LN0") + 1)


def LZ(z: int) -> float:  # noqa: N802
    """A sign bit and the magnitude: ``1 + LN0(|z|)``."""
    if isinstance(z, bool) or not isinstance(z, int):
        raise ValueError(f"LZ takes an integer, got {z!r}")
    return 1.0 + LN0(abs(z))


def UNI(k: int) -> float:  # noqa: N802
    """One of ``k`` equally likely choices: ``log2 k``, and 0 when there is at most one."""
    return math.log2(k) if _count(k, 0, "UNI") > 1 else 0.0


def SUB(r: int, p: int) -> float:  # noqa: N802
    """A subset of size ``r`` out of ``p``: its size, then which one."""
    if _count(r, 0, "SUB") > _count(p, 0, "SUB"):
        raise ValueError(f"SUB takes a subset size of at most the set size, got {r} of {p}")
    return math.fsum((LN0(r), math.log2(math.comb(p, r))))


def CAT(counts: Iterable[int]) -> float:  # noqa: N802
    """The Krichevsky-Trofimov code of a sequence over ``k`` categories, from how often each occurs.

    ``log2 G(n + k/2) - log2 G(k/2) - sum_i [log2 G(c_i + 1/2) - log2 G(1/2)]``
    with ``G`` the gamma function. A category that never occurs still counts
    towards ``k``. The counts are sorted first, so the result is the same,
    bit for bit, however they are listed.
    """
    listed = sorted(_count(c, 0, "CAT") for c in counts)
    k, n = len(listed), sum(listed)
    if k == 0 or n == 0:
        return 0.0
    terms = [math.lgamma(n + k / 2), -math.lgamma(k / 2)]
    for c in listed:
        terms += (-math.lgamma(c + 0.5), _LGAMMA_HALF)
    return max(0.0, math.fsum(terms) / _LOG_2)


def STR(s: str) -> float:  # noqa: N802
    """A string: the number ``b`` of its UTF-8 bytes, then the bytes, ``LN0(b) + 8b``."""
    b = len(s.encode("utf-8"))
    return LN0(b) + 8.0 * b


def exact(x: Number) -> Fraction:
    """The Number_Value of ``x`` as a fraction: a float stands for exactly the double it is, as in the Kernel."""
    if isinstance(x, bool) or not isinstance(x, int | float | Fraction):
        raise ValueError(f"a Number_Value is an int, a float or a Fraction, got {x!r}")
    if isinstance(x, float) and not math.isfinite(x):
        raise ValueError(f"a Number_Value is finite, got {x!r}")
    return Fraction(x)


def decimal_parts(x: Number) -> tuple[int, int]:
    """``(m, e)`` with ``x = m * 10**e`` and ``m`` holding no trailing zero; ``(0, 0)`` for zero.

    A float is read through its shortest decimal form, the one that parses
    back to it (``0.1``, not the 55 digits of the double), and so is a
    fraction with no finite decimal form (one third), through the nearest
    float.
    """
    value = exact(x)
    if value == 0:
        return 0, 0
    denominator = value.denominator
    for prime in (2, 5):
        while denominator % prime == 0:
            denominator //= prime
    if isinstance(x, float) or denominator != 1:
        value = Fraction(Decimal(repr(float(value))))
    exponent = 0
    while value.denominator != 1:
        value *= 10
        exponent -= 1
    m = value.numerator
    while m % 10 == 0:
        m //= 10
        exponent += 1
    return m, exponent


def decimal_places(x: Number) -> int:
    """The number of digits after the decimal point in the shortest decimal form of ``x``; 0 for an integer."""
    return max(0, -decimal_parts(x)[1])


def is_integral(x: Number) -> bool:
    """Whether the Number_Value is an integer (``1.0`` is)."""
    return exact(x).denominator == 1


def NUM(x: Number) -> float:  # noqa: N802
    """A number: ``LZ(x)`` for an integer, and ``LZ(m) + LZ(e)`` of the shortest decimal ``m * 10**e`` otherwise."""
    value = exact(x)
    if value.denominator == 1:
        return LZ(value.numerator)
    m, e = decimal_parts(x)
    return LZ(m) + LZ(e)


def BOUND(v: Number) -> float:  # noqa: N802
    """The limit of a bound: a ``UNI(3)`` family flag, then the cheapest family that holds ``v``.

    The families are zero (0 bits), the 16 integer limits (``UNI(16)``), and a
    decimal ``m * 10**e`` (``LZ(m) + LZ(e)``).
    """
    value = exact(v)
    if value == 0:
        return UNI(N_BOUND_FAMILIES)
    m, e = decimal_parts(v)
    family = LZ(m) + LZ(e)
    if value.denominator == 1 and value.numerator in INTEGER_LIMITS:
        family = min(family, UNI(N_INTEGER_LIMITS))
    return UNI(N_BOUND_FAMILIES) + family


def U(v: Any) -> float:  # noqa: N802
    """The universal value code: a ``UNI(7)`` type tag, then the value with no schema to help.

    null 0; boolean 1; number ``NUM``; string ``STR``; array ``LN0(len)`` and
    its elements; object ``LN0(#keys)`` and, per member, ``STR(key)`` and the
    value. The members of an object are added in code-point order of the
    keys, and an ``fsum`` does not depend on the order anyway.
    """
    terms: list[float] = []
    pending = [v]
    while pending:
        value = pending.pop()
        terms.append(UNI(N_JSON_TYPES))
        if value is None:
            continue
        if isinstance(value, bool):
            terms.append(1.0)
        elif isinstance(value, int | float | Fraction):
            terms.append(NUM(value))
        elif isinstance(value, str):
            terms.append(STR(value))
        elif isinstance(value, list | tuple):
            terms.append(LN0(len(value)))
            pending.extend(value)
        elif isinstance(value, dict):
            terms.append(LN0(len(value)))
            for key in sorted(value):
                terms.append(STR(key))
                pending.append(value[key])
        else:
            raise ValueError(f"U takes a JSON value, got {type(value).__name__}")
    return math.fsum(terms)
