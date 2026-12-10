"""The JSON value model: types, equality, the canonical representative, and order.

A JSON value here is what the parsers produce: ``None``, ``bool``, ``int``,
``float``, ``str``, ``list``, and ``dict`` with string keys. This module says
what such a value *is* for the rest of the tool:

Types
    ``jtype`` classifies a value. A number is INTEGER when its Number_Value
    has a zero fractional part, however it was written (``1``, ``1.0``,
    ``1e3``, ``-0.0``), and NUMBER otherwise (Requirement 13.2). A boolean is
    never a number, although Python's ``bool`` is an ``int``.

Equality
    ``canonical_key`` is JSON Schema instance equality on scalars, which is
    also ``enum`` equality: same type and same content, with numbers compared
    by Number_Value. An integer of any size is kept exactly; a non-integral
    literal is the binary64 value the parser produced.

Representative and order
    ``canonical_value`` is the form that is written out, and ``value_order``
    is the sort key that fixes the order of ``enum`` lists and of interned
    scalar ids, so neither depends on the order values were seen in
    (Requirement 2.7 compares those lists as sets; the emitter needs one
    order to write).

Numbers are never compared through a lossy conversion: an integral float is
turned into the ``int`` it denotes exactly, and after that integers are only
compared with integers and non-integral floats with non-integral floats.
NaN and the infinities (what a parser makes of ``1e400``) are not JSON values
and are rejected with ``ValueError``.
"""

from __future__ import annotations

import math
from collections.abc import Collection
from enum import IntEnum
from typing import Any, Final, TypeAlias

from jsinfer.core.determinism import canonical_bytes, code_point_sorted


class JType(IntEnum):
    """The type of a JSON value. The integer is the type rank used in every ordering."""

    NULL = 0
    BOOLEAN = 1
    INTEGER = 2
    NUMBER = 3
    STRING = 4
    ARRAY = 5
    OBJECT = 6


Scalar: TypeAlias = None | bool | int | float | str
"""A JSON value that is not an array or an object."""

CanonicalKey: TypeAlias = tuple[JType, None | bool | int | float | str]
"""What ``canonical_key`` returns: equal exactly when the two scalars are equal as JSON."""

OrderKey: TypeAlias = tuple[JType, None | bool | int | float | str | bytes]
"""What ``value_order`` returns: a sort key over all JSON values."""

_TYPE_NAMES: Final[dict[JType, str]] = {
    JType.NULL: "null",
    JType.BOOLEAN: "boolean",
    JType.INTEGER: "integer",
    JType.NUMBER: "number",
    JType.STRING: "string",
    JType.ARRAY: "array",
    JType.OBJECT: "object",
}

_ALL_TYPES: Final[frozenset[JType]] = frozenset(JType)


def _finite(x: float) -> float:
    """The float itself, or ValueError for NaN and the infinities, which are not JSON."""
    if not math.isfinite(x):
        raise ValueError(f"{x!r} is not a JSON number")
    return x


def jtype(value: Any) -> JType:
    """The JType of a JSON value; INTEGER for every number with a zero fractional part."""
    if value is None:
        return JType.NULL
    # bool before int: True is an int to isinstance, and a boolean is never a number.
    if isinstance(value, bool):
        return JType.BOOLEAN
    if isinstance(value, int):
        return JType.INTEGER
    if isinstance(value, float):
        return JType.INTEGER if _finite(value).is_integer() else JType.NUMBER
    if isinstance(value, str):
        return JType.STRING
    if isinstance(value, list):
        return JType.ARRAY
    if isinstance(value, dict):
        return JType.OBJECT
    raise TypeError(f"{type(value).__name__} is not a JSON value")


def _scalar_key(value: Any, kind: JType) -> CanonicalKey:
    """The key of a scalar whose JType is already known."""
    if kind is JType.INTEGER:
        # int() of an integral float is exact; int() of an int subclass gives a plain int.
        return (kind, int(value))
    if kind is JType.NUMBER:
        return (kind, float(value))
    return (kind, value)


def canonical_key(scalar: Scalar) -> CanonicalKey:
    """The equality key of a scalar: ``(type rank, value)``, an integral number as an ``int``.

    Two scalars have the same key exactly when they are equal as JSON Schema
    instances, which is ``enum`` equality: ``1``, ``1.0``, and ``1e0`` share a
    key; ``true`` and ``1`` do not, and neither do ``"1"`` and ``1``. Numbers
    are compared by Number_Value, so ``2**70`` and ``2**70 + 1`` differ
    although they round to the same float.
    """
    kind = jtype(scalar)
    if kind in (JType.ARRAY, JType.OBJECT):
        raise TypeError(f"canonical_key takes a scalar, not {_TYPE_NAMES[kind]}")
    return _scalar_key(scalar, kind)


def canonical_value(value: Any) -> Any:
    """The representative of a value that is written out.

    An integral float becomes the ``int`` it denotes, recursively through
    arrays and objects. An object becomes a new dict whose keys are in
    code-point order, so the canonical bytes of two equal objects are equal
    whatever order their keys were inserted in. The input is not changed.
    """
    kind = jtype(value)
    if kind is JType.ARRAY:
        return [canonical_value(item) for item in value]
    if kind is JType.OBJECT:
        for key in value:
            if not isinstance(key, str):
                raise TypeError(f"an object key is a str, not {type(key).__name__}")
        return {key: canonical_value(value[key]) for key in code_point_sorted(value)}
    return _scalar_key(value, kind)[1]


def value_order(value: Any) -> OrderKey:
    """The sort key that orders any two JSON values: type rank (numbers as one type), then value.

    For a scalar this is its ``canonical_key``, so two scalars sort as equal
    exactly when they are equal as JSON; strings are in code-point order.
    Arrays and objects are ordered by the canonical bytes of their
    ``canonical_value``. All numbers share one rank here and sort by
    Number_Value, so ``0.5, 1, 1.5, 2`` is written in that order; an integral
    and a non-integral number are never equal, so this stays consistent with
    ``canonical_key``.
    """
    kind = jtype(value)
    if kind in (JType.ARRAY, JType.OBJECT):
        return (kind, canonical_bytes(canonical_value(value)))
    if kind is JType.NUMBER:
        # Python compares an int with a float exactly, so mixed keys order by value.
        return (JType.INTEGER, float(value))
    return _scalar_key(value, kind)


def type_names(jtypes: Collection[JType]) -> list[str]:
    """The ``type`` list for a set of observed JTypes, in the fixed order of the ranks.

    Numbers are listed as ``integer`` when every observed number is INTEGER
    and as ``number`` otherwise, never both (Requirements 13.1 and 13.2).
    """
    observed = frozenset(jtypes)
    if not observed <= _ALL_TYPES:
        raise ValueError("type_names takes JType members only")
    names: list[str] = []
    for kind in JType:
        if kind not in observed:
            continue
        if kind is JType.INTEGER and JType.NUMBER in observed:
            # `number` accepts the integral values too.
            continue
        names.append(_TYPE_NAMES[kind])
    return names


def code_points(s: str) -> int:
    """The length of a string in Unicode code points, as `minLength` and `maxLength` count it."""
    # A Python str is a sequence of code points, so an astral character counts once.
    return len(s)
