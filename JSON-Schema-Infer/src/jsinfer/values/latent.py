"""Latent_Types: what the strings of a Path encode (Requirement 13.3).

One recognizer table decides the Latent_Type of a string. The first row
that recognizes the string gives its type:

=========== ==========================================================
boolean     ``true`` or ``false``
integer     ``-?(0|[1-9][0-9]*)``: no sign ``+``, no leading zero
decimal     the integer grammar, then ``.`` and one or more digits
date-time   the Validator's ``date-time`` Format
date        the Validator's ``date`` Format
time        the Validator's ``time`` Format
=========== ==========================================================

A leading zero keeps a string out of the numbers, so that zip codes and
zero-padded identifiers are not read as integers.

When every string of a Path has the same Latent_Type, the Path has it; a
mix of integer and decimal strings is decimal. The candidate Constraint is
the Format for the three time types, and otherwise a Pattern of the
Pattern_Fragment that is the grammar of the table, so it matches every
string of the type.
"""

from __future__ import annotations

import re
from collections.abc import Iterable
from typing import Final

from jsinfer.io.validator import Validator
from jsinfer.values.patterns import DIGIT, Alt, CharClass, Concat, Lit, literal, print_pattern, repeat

TECHNIQUE: Final = "values.latent_type"
ANNOTATION: Final = "x-latent-type"
BOOLEAN, INTEGER, DECIMAL, DATE_TIME, DATE, TIME = "boolean", "integer", "decimal", "date-time", "date", "time"
LATENT_TYPES: Final = (INTEGER, DECIMAL, BOOLEAN, DATE, DATE_TIME, TIME)
FORMAT_TYPES: Final = (DATE_TIME, DATE, TIME)  # the Latent_Types that are Formats, in the order they are tried

_INTEGER_RE: Final = re.compile(r"-?(?:0|[1-9][0-9]*)", re.ASCII)
_DECIMAL_RE: Final = re.compile(r"-?(?:0|[1-9][0-9]*)\.[0-9]+", re.ASCII)

_SIGN: Final = repeat(Lit("-"), 0, 1)
_ZERO: Final = (_SIGN, Lit("0"))
_NONZERO: Final = (_SIGN, CharClass(("1", "9")), repeat(DIGIT, 0, None))
_FRACTION: Final = (Lit("."), repeat(DIGIT, 1, None))
# Each grammar is written as top-level alternatives of literals, classes and repeated classes, with no group
# inside: that is the form the MDL_Scorer decomposes a string under, digit by digit.
_INTEGER_AST: Final = Alt((Concat(_ZERO), Concat(_NONZERO)))
PATTERNS: Final = {
    BOOLEAN: print_pattern(Alt((literal("true"), literal("false")))),
    INTEGER: print_pattern(_INTEGER_AST),
    # The decimal Pattern takes the integers too: a Path of mixed integer and decimal strings is decimal.
    DECIMAL: print_pattern(Alt((Concat(_ZERO), Concat(_NONZERO), Concat((*_ZERO, *_FRACTION)), Concat((*_NONZERO, *_FRACTION))))),
}
"""The Pattern of each Latent_Type that is not a Format."""


def classify(text: str, validator: Validator) -> str | None:
    """The Latent_Type one string encodes, or ``None``."""
    if text in ("true", "false"):
        return BOOLEAN
    if _INTEGER_RE.fullmatch(text):
        return INTEGER
    if _DECIMAL_RE.fullmatch(text):
        return DECIMAL
    for name in FORMAT_TYPES:
        if validator.satisfies_format(name, text):
            return name
    return None


def latent_type(strings: Iterable[str], validator: Validator) -> str | None:
    """The Latent_Type every one of the strings encodes, or ``None`` (also when there is no string)."""
    found: set[str] = set()
    for text in strings:
        kind = classify(text, validator)
        if kind is None:
            return None
        found.add(kind)
    if found and found <= {INTEGER, DECIMAL}:
        return DECIMAL if DECIMAL in found else INTEGER
    return min(found) if len(found) == 1 else None


def constraint_of(latent: str) -> tuple[str, str]:
    """The candidate Constraint of a Latent_Type: ``("format", name)`` or ``("pattern", source)``."""
    return ("format", latent) if latent in FORMAT_TYPES else ("pattern", PATTERNS[latent])
