"""Scalar values for the Synthetic_Generator (Requirement 22.3).

A scalar value comes from the first of four sources that has one its
subschema accepts:

(a) a generator of the declared Format, one of the ten supported Formats;
(b) a declared value: the subschema's own ``enum``, else its own ``examples``
    and ``default``, else the values that fields with the same normalized name
    declare in other schemas, from a value index;
(c) for a string of a field that declares no supported Format, a value of the
    semantic type its name has in the table of ``learn.labels``: the field is
    labeled with that type, and a classifier that learns from it has to see
    such values, not arbitrary words;
(d) a value made from the type and the constraints.

"Accepts" is the Validator's verdict on the part of the subschema that speaks
of scalars, references followed. The type is chosen before the source, as a
branch is, so a source gives values of that type only.

``sample_pattern`` draws a string a regular expression matches. It walks the
parse tree of Python's ``re``, in which it reads ``\\d``, ``\\w`` and ``\\s`` as
ECMA-262 does, and leaves assertions to the check that follows.
"""

from __future__ import annotations

import datetime
import math
import re
import warnings
from collections.abc import Callable, Iterable, Mapping, Sequence
from fractions import Fraction
from functools import lru_cache
from typing import Any, Final, TypeAlias

import numpy as np

from jsinfer.bench.splits import HELDOUT, SchemaSplit
from jsinfer.core.determinism import code_point_sorted
from jsinfer.core.jsonvalue import JType, canonical_key, canonical_value, jtype, value_order
from jsinfer.core.schema_model import SchemaModel, SchemaNode
from jsinfer.corpus.normalize import normalize_name
from jsinfer.io.validator import Compiled, Validator
from jsinfer.learn.labels import SEMANTIC_NAMES, SchemaGraph
from jsinfer.values.formats import FORMATS

Stream: TypeAlias = np.random.Generator
ValueIndex: TypeAlias = Mapping[tuple[str, ...], tuple[Any, ...]]
"""The scalar values declared for each normalized field name, in canonical order."""

TRIES: Final = 100  # how often one source is asked for a value the subschema accepts

_LETTERS: Final = "abcdefghijklmnopqrstuvwxyz"
_DIGITS: Final = "0123456789"
_PRINTABLE: Final = "".join(map(chr, range(0x20, 0x7F)))
_WIDE: Final = 2**62  # a wider range of integers is cut to this many


class NoValue(Exception):
    """No value was found here; the attempt at the document goes on without it or is given up."""


class SplitRefusal(ValueError):
    """A schema the Synthetic_Generator must not read: a Held_Out_Schema, or one the Schema_Split does not list."""


def split_for_training(split: SchemaSplit, schema_id: str) -> str:
    """The split of a training-split or validation-split schema; ``SplitRefusal`` for any other."""
    held = split.split_of(schema_id)
    if held is None or held == HELDOUT:
        raise SplitRefusal(f"schema {schema_id!r} is {'not in' if held is None else 'a Held_Out_Schema of'} the Schema_Split {split.id!r}")
    return held


def pick(stream: Stream, values: Sequence[Any]) -> Any:
    return values[int(stream.integers(len(values)))]


def between(stream: Stream, low: int, high: int) -> int:
    """An integer of the range, both ends included."""
    return low + int(stream.integers(min(high - low, _WIDE), endpoint=True))


def word(stream: Stream, low: int = 3, high: int = 10, letters: str = _LETTERS) -> str:
    return "".join(letters[i] for i in stream.integers(len(letters), size=between(stream, low, high)))


# ---------------------------------------------------------------------------
# (a) The ten Formats
# ---------------------------------------------------------------------------


def _date(stream: Stream) -> str:
    return (datetime.date(1970, 1, 1) + datetime.timedelta(days=between(stream, 0, 24_000))).isoformat()


def _time(stream: Stream) -> str:
    fraction = pick(stream, ("", "", "." + word(stream, 1, 6, _DIGITS)))
    offset = pick(stream, ("Z", "Z", f"{pick(stream, '+-')}{between(stream, 0, 12):02}:{pick(stream, ('00', '30'))}"))
    return f"{between(stream, 0, 23):02}:{between(stream, 0, 59):02}:{between(stream, 0, 59):02}{fraction}{offset}"


def _duration(stream: Stream) -> str:
    # RFC 3339 allows neighbouring units only: hours and seconds need the minutes between them.
    if stream.random() < 0.1:  # noqa: PLR2004
        return f"P{between(stream, 1, 52)}W"

    def units(names: str) -> str:
        first = between(stream, 0, len(names) - 1)
        return "".join(f"{between(stream, 1, 30)}{name}" for name in names[first : between(stream, first, len(names) - 1) + 1])

    days, time = pick(stream, ((True, False), (False, True), (True, True)))
    return "P" + (units("YMD") if days else "") + ("T" + units("HMS") if time else "")


def _hostname(stream: Stream) -> str:
    labels = [word(stream) + pick(stream, ("", "", "-" + word(stream, 1, 4), str(between(stream, 1, 99)))) for _ in range(between(stream, 1, 2))]
    return ".".join([*labels, pick(stream, ("com", "org", "net", "io", "example"))])


def _email(stream: Stream) -> str:
    return f"{word(stream)}{pick(stream, ('', '', '.' + word(stream), str(between(stream, 1, 999))))}@{_hostname(stream)}"


def _ipv4(stream: Stream) -> str:
    return ".".join(str(between(stream, 0, 255)) for _ in range(4))


def _ipv6(stream: Stream) -> str:
    groups = [f"{between(stream, 0, 0xFFFF):x}" for _ in range(8)]
    if stream.random() < 0.5:  # noqa: PLR2004
        return ":".join(groups)
    head = between(stream, 1, 4)
    return ":".join(groups[:head]) + "::" + ":".join(groups[head : head + between(stream, 1, 2)])


def _uri(stream: Stream) -> str:
    path = "".join("/" + word(stream) for _ in range(between(stream, 0, 3)))
    query = pick(stream, ("", "", f"?{word(stream, 1, 5)}={between(stream, 0, 999)}"))
    return f"{pick(stream, ('https', 'https', 'http'))}://{_hostname(stream)}{path}{query}"


def _uuid(stream: Stream) -> str:
    digits = word(stream, 32, 32, "0123456789abcdef")
    return f"{digits[:8]}-{digits[8:12]}-4{digits[13:16]}-{pick(stream, '89ab')}{digits[17:20]}-{digits[20:]}"


FORMAT_GENERATORS: Final[dict[str, Callable[[Stream], str]]] = {
    "date-time": lambda stream: f"{_date(stream)}T{_time(stream)}", "date": _date, "time": _time, "duration": _duration,
    "email": _email, "hostname": _hostname, "ipv4": _ipv4, "ipv6": _ipv6, "uri": _uri, "uuid": _uuid,
}  # fmt: skip
# Formats outside the ten whose strings include those of one of them. They serve source (d).
_WIDER_FORMATS: Final = {"idn-email": "email", "idn-hostname": "hostname", "iri": "uri", "iri-reference": "uri", "uri-reference": "uri"}

# ---------------------------------------------------------------------------
# The semantic types that are no Format
# ---------------------------------------------------------------------------

_COUNTRIES: Final = (
    "AE", "AR", "AT", "AU", "BE", "BG", "BR", "CA", "CH", "CL", "CN", "CO", "CZ", "DE", "DK", "EE", "EG", "ES", "FI", "FR", "GB", "GR", "HR", "HU",
    "ID", "IE", "IL", "IN", "IS", "IT", "JP", "KE", "KR", "LT", "LU", "LV", "MA", "MX", "MY", "NG", "NL", "NO", "NZ", "PE", "PH", "PK", "PL", "PT",
    "RO", "RS", "SA", "SE", "SG", "SI", "SK", "TH", "TR", "TW", "UA", "US", "UY", "VN", "ZA",
)  # fmt: skip
"""Codes of ISO 3166-1 alpha-2."""
_CURRENCIES: Final = (
    "AED", "ARS", "AUD", "BGN", "BRL", "CAD", "CHF", "CLP", "CNY", "COP", "CZK", "DKK", "EGP", "EUR", "GBP", "HUF", "IDR", "ILS", "INR", "JPY",
    "KES", "KRW", "MXN", "MYR", "NGN", "NOK", "NZD", "PEN", "PHP", "PLN", "RON", "SAR", "SEK", "SGD", "THB", "TRY", "TWD", "UAH", "USD", "ZAR",
)  # fmt: skip
"""Codes of ISO 4217."""
_LANGUAGES: Final = (
    "ar", "bg", "cs", "da", "de", "el", "en", "es", "et", "fi", "fr", "he", "hi", "hr", "hu", "id", "it", "ja", "ko", "lt", "lv", "ms", "nl", "no",
    "pl", "pt", "ro", "ru", "sk", "sl", "sv", "th", "tr", "uk", "vi", "zh",
)  # fmt: skip
"""Codes of ISO 639-1."""


def _phone(stream: Stream) -> str:
    return f"+{between(stream, 1, 9)}{word(stream, 7, 13, _DIGITS)}"


def _language_tag(stream: Stream) -> str:
    return pick(stream, _LANGUAGES) + (f"-{pick(stream, _COUNTRIES)}" if stream.integers(2) else "")


def _hex_color(stream: Stream) -> str:
    length = pick(stream, (6, 6, 6, 3))
    return "#" + word(stream, length, length, pick(stream, ("0123456789abcdef", "0123456789ABCDEF")))


def _semver(stream: Stream) -> str:
    release = pick(stream, ("", "", "", "", f"-{pick(stream, ('alpha', 'beta', 'rc'))}.{between(stream, 1, 9)}"))
    return f"{between(stream, 0, 12)}.{between(stream, 0, 30)}.{between(stream, 0, 30)}{release}"


SEMANTIC_GENERATORS: Final[dict[str, Callable[[Stream], str]]] = {
    **FORMAT_GENERATORS,
    "country-code": lambda stream: pick(stream, _COUNTRIES), "currency": lambda stream: pick(stream, _CURRENCIES), "phone": _phone,
    "language-tag": _language_tag, "hex-color": _hex_color, "semver": _semver,
}  # fmt: skip
"""A generator for every semantic type of ``learn.labels.SEMANTIC_TYPES``."""


# ---------------------------------------------------------------------------
# Strings a regular expression matches
# ---------------------------------------------------------------------------

_op = re._constants  # type: ignore[attr-defined]
_CATEGORIES: Final = {
    _op.CATEGORY_DIGIT: _DIGITS, _op.CATEGORY_WORD: _LETTERS + _LETTERS.upper() + _DIGITS + "_",
    _op.CATEGORY_SPACE: "\t\n\v\f\r  ﻿  ",
}  # fmt: skip
_NEGATED: Final = {
    _op.CATEGORY_NOT_DIGIT: _op.CATEGORY_DIGIT, _op.CATEGORY_NOT_WORD: _op.CATEGORY_WORD, _op.CATEGORY_NOT_SPACE: _op.CATEGORY_SPACE,
}  # fmt: skip
_NAMED_GROUP: Final = re.compile(r"\(\?<(?![=!])")
_MORE: Final = 6  # the repetitions drawn beyond the fewest a repetition allows


class UnsupportedPattern(ValueError):
    """The sampler cannot draw from this regular expression."""


def _in_class(char: str, items: Iterable[tuple[Any, Any]]) -> bool:
    for op, held in items:
        if op is _op.LITERAL and ord(char) == held:
            return True
        if op is _op.RANGE and held[0] <= ord(char) <= held[1]:
            return True
        if op is _op.CATEGORY and (char in _CATEGORIES[held] if held in _CATEGORIES else char not in _CATEGORIES[_NEGATED[held]]):
            return True
    return False


def _class_characters(items: list[tuple[Any, Any]]) -> str:
    """Characters of a class to draw from: its printable ASCII ones, else some it names."""
    negated = bool(items) and items[0][0] is _op.NEGATE
    held = items[1:] if negated else items
    printable = "".join(char for char in _PRINTABLE if _in_class(char, held) is not negated)
    if printable or negated:
        return printable
    named = []
    for op, value in held:
        if op is _op.LITERAL:
            named.append(value)
        elif op is _op.RANGE:  # a shorthand has printable characters, so there is none here
            named += range(value[0], min(value[1], value[0] + 99) + 1)
    return "".join(chr(code) for code in named if not 0xD800 <= code <= 0xDFFF)  # noqa: PLR2004 - no lone surrogate


def _prepared(tree: Any) -> tuple[Any, ...]:
    """The parse tree of ``re`` as a sequence of tuples that ``_write`` reads."""
    nodes: list[Any] = []
    for op, held in tree:
        if op is _op.LITERAL:
            nodes.append(("char", _class_characters([(op, held)])))
        elif op is _op.NOT_LITERAL:
            nodes.append(("char", _class_characters([(_op.NEGATE, None), (_op.LITERAL, held)])))
        elif op is _op.ANY:
            nodes.append(("char", _PRINTABLE))
        elif op is _op.IN:
            nodes.append(("char", _class_characters(held)))
        elif op is _op.BRANCH:
            nodes.append(("branch", [_prepared(branch) for branch in held[1]]))
        elif op is _op.SUBPATTERN:
            nodes.append(("group", held[0], _prepared(held[3])))
        elif op is _op.ATOMIC_GROUP:
            nodes.append(("group", None, _prepared(held)))
        elif op in (_op.MAX_REPEAT, _op.MIN_REPEAT, _op.POSSESSIVE_REPEAT):
            nodes.append(("repeat", held[0], None if held[1] is _op.MAXREPEAT else held[1], _prepared(held[2])))
        elif op is _op.GROUPREF:
            nodes.append(("same", held))
        elif op not in (_op.AT, _op.ASSERT, _op.ASSERT_NOT):  # an assertion adds no character
            raise UnsupportedPattern(str(op))
    return tuple(nodes)


@lru_cache(maxsize=4096)
def _parsed(pattern: str) -> tuple[Any, ...] | None:
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")  # what Python may read differently in a later version
            return _prepared(re._parser.parse(_NAMED_GROUP.sub("(?P<", pattern)))  # type: ignore[attr-defined]
    except (re.error, UnsupportedPattern, OverflowError, RecursionError):
        return None


def _write(nodes: tuple[Any, ...], stream: Stream, exactly: int | None, limit: int, out: list[str], groups: dict[int, str]) -> None:
    for node in nodes:
        if len(out) > limit:
            raise NoValue
        if node[0] == "char":
            if not node[1]:
                raise NoValue
            out.append(pick(stream, node[1]))
        elif node[0] == "branch":
            _write(pick(stream, node[1]), stream, exactly, limit, out, groups)
        elif node[0] == "group":
            start = len(out)
            _write(node[2], stream, exactly, limit, out, groups)
            if node[1] is not None:
                groups[node[1]] = "".join(out[start:])
        elif node[0] == "same":
            out.extend(groups.get(node[1], ""))
        else:
            _, low, high, inner = node
            most = low + (_MORE if exactly is None else exactly)
            most = most if high is None else min(high, most)
            for _ in range(between(stream, low, most) if exactly is None else most):
                _write(inner, stream, exactly, limit, out, groups)


def sample_pattern(pattern: str, stream: Stream, exactly: int | None = None) -> str | None:
    """A string written along the regular expression, or None for an expression the sampler cannot read.

    Assertions, anchors among them, are not looked at, so the caller checks the string. With ``exactly``, each
    repetition has that many rounds above its fewest, as far as it allows, and a number drawn otherwise. Raises
    ``NoValue`` when a class has no character, or the string gets very long.
    """
    tree = _parsed(pattern)
    if tree is None:
        return None
    out: list[str] = []
    _write(tree, stream, exactly, 10_000, out, {})
    return "".join(out)


# ---------------------------------------------------------------------------
# (b) The value index
# ---------------------------------------------------------------------------


def _is_scalar(value: Any) -> bool:
    return not isinstance(value, dict | list)


def _declared(nodes: Iterable[SchemaNode], keywords: Iterable[str]) -> list[Any]:
    """The values the nodes list under the keywords, each once, in the order they are written."""
    found: dict[Any, Any] = {}
    for node in nodes:
        for keyword in keywords:
            if keyword in node.kw:
                held = node.kw[keyword]
                for value in held if keyword in ("examples", "enum") else [held]:
                    canonical = canonical_value(value)
                    found.setdefault(canonical_key(canonical) if _is_scalar(canonical) else value_order(canonical), canonical)
    return list(found.values())


def build_value_index(schemas: Mapping[str, SchemaModel], split: SchemaSplit) -> ValueIndex:
    """The scalar ``examples``, ``default`` and ``enum`` values of every field of the schemas, by normalized field name.

    A field's values are those of its subschema and of the subschemas that speak of the same value. Raises
    ``SplitRefusal`` for a Held_Out_Schema and for a schema the Schema_Split does not list.
    """
    found: dict[tuple[str, ...], dict[Any, Any]] = {}
    for schema_id in code_point_sorted(schemas):
        split_for_training(split, schema_id)
        graph = SchemaGraph(schemas[schema_id])
        for _, node in schemas[schema_id].nodes():
            for name, child in node.kw.get("properties", {}).items():
                for value in _declared(graph.about(child), ("examples", "default", "enum")):
                    if _is_scalar(value):
                        found.setdefault(normalize_name(name), {})[canonical_key(value)] = value
    return {name: tuple(sorted(found[name].values(), key=value_order)) for name in sorted(found)}


# ---------------------------------------------------------------------------
# (c) Values from the type and the constraints
# ---------------------------------------------------------------------------


def _limits(nodes: Iterable[SchemaNode]) -> tuple[Fraction | None, Fraction | None, bool, bool]:
    """The tightest numeric bounds, and whether each is excluded."""
    lows = [(Fraction(node.kw[keyword]), keyword == "exclusiveMinimum") for node in nodes for keyword in ("minimum", "exclusiveMinimum") if keyword in node.kw]
    highs = [(Fraction(node.kw[keyword]), keyword == "maximum") for node in nodes for keyword in ("maximum", "exclusiveMaximum") if keyword in node.kw]
    low, above = max(lows, default=(None, False))
    high, included = min(highs, default=(None, True))
    return low, high, above, not included


def _step(nodes: Iterable[SchemaNode], integral: bool) -> Fraction | None:
    """The number whose multiples satisfy every ``multipleOf``, integers only when asked for."""
    step = Fraction(1) if integral else None
    for node in nodes:
        if "multipleOf" in node.kw:
            held = Fraction(repr(node.kw["multipleOf"]))  # the decimal as it is written
            step = held if step is None else Fraction(math.lcm(step.numerator, held.numerator), math.gcd(step.denominator, held.denominator))
    return step


def sample_number(nodes: Sequence[SchemaNode], stream: Stream, *, integral: bool) -> int | float:
    """A number within the bounds that is a multiple of every ``multipleOf``; ``NoValue`` when there is none."""
    low, high, above, below = _limits(nodes)
    step = _step(nodes, integral)
    scale = 10 ** between(stream, 1, 5) * (step or 1)
    if low is None:
        low = Fraction(0) if high is None or high > 0 else high - scale
    if high is None:
        high = low + scale
    for digits in (0,) if step else (between(stream, 1, 3), 6, 12):
        unit = step or Fraction(1, 10**digits)
        first, last = math.ceil(low / unit), math.floor(high / unit)
        first += above and first * unit == low
        last -= below and last * unit == high
        if first <= last:
            number = between(stream, first, last) * unit
            return int(number) if number.denominator == 1 else float(number)
    if step or low > high:
        raise NoValue
    return canonical_value(float(low + (high - low) * Fraction(stream.random())))


def _lengths(nodes: Iterable[SchemaNode]) -> tuple[int, int | None]:
    low = max((int(node.kw["minLength"]) for node in nodes if "minLength" in node.kw), default=0)
    return low, min((int(node.kw["maxLength"]) for node in nodes if "maxLength" in node.kw), default=None)


def sample_string(nodes: Sequence[SchemaNode], stream: Stream, attempt: int = 0) -> str:
    """A string made from the pattern, the wider Format or the lengths; the caller checks it.

    Under a pattern and a least length, every other attempt has its repetitions fill that length, then one
    character less each time, for what else the pattern writes. A pattern the sampler cannot read leaves random
    text to be tried.
    """
    low, high = _lengths(nodes)
    patterns = [node.kw["pattern"] for node in nodes if "pattern" in node.kw]
    if patterns:
        drawn = sample_pattern(pick(stream, patterns), stream, max(0, low - attempt // 2) if low and attempt % 2 else None)
        if drawn is not None:
            return drawn
    formats = [_WIDER_FORMATS[node.kw["format"]] for node in nodes if node.kw.get("format") in _WIDER_FORMATS]
    if formats:
        return FORMAT_GENERATORS[formats[0]](stream)
    first = low if low > 0 else 0 if high == 0 else min(3, 3 if high is None else high)
    last = max(first + 4, 12) if high is None else min(high, max(first + 4, 12))
    if first > last:
        raise NoValue
    return word(stream, first, last, _PRINTABLE if patterns and attempt % 2 else _LETTERS)


# ---------------------------------------------------------------------------
# The sources in their order
# ---------------------------------------------------------------------------

# What a scalar can violate, besides the keywords that hold subschemas of the same value. A view keeps these.
_SCALAR_KEYWORDS: Final = (
    "type", "enum", "const", "format", "pattern", "minLength", "maxLength",
    "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf",
)  # fmt: skip
_KIND_OF: Final = {
    JType.NULL: "null", JType.BOOLEAN: "boolean", JType.INTEGER: "integer", JType.NUMBER: "number",
    JType.STRING: "string", JType.ARRAY: "array", JType.OBJECT: "object",
}  # fmt: skip
SCALAR_KINDS: Final = ("null", "boolean", "integer", "number", "string")


class ScalarSource:
    """Draws the scalar values of one schema."""

    def __init__(self, graph: SchemaGraph, validator: Validator, index: ValueIndex) -> None:
        self._graph = graph
        self._validator = validator
        self._index = index
        self._views: dict[tuple[int, ...], Compiled] = {}
        self._pools: dict[Any, list[Any]] = {}

    def accepts(self, nodes: Sequence[SchemaNode], value: Any) -> bool:
        """Whether every node accepts a scalar value. What the nodes say of members and elements is not looked at."""
        if not nodes:
            return True
        key = tuple(node.nid for node in nodes)
        if key not in self._views:
            self._views[key] = self._validator.compile(self._scalar_view(nodes))
        return self._validator.is_valid(self._views[key], value)

    def _scalar_view(self, nodes: Sequence[SchemaNode]) -> dict[str, Any]:
        targets: dict[int, int] = {}  # node id -> number under `$defs`
        waiting: list[SchemaNode] = []

        def view(node: SchemaNode) -> Any:
            if node.boolean is not None:
                return node.boolean
            held = {keyword: node.kw[keyword] for keyword in _SCALAR_KEYWORDS if keyword in node.kw}
            for keyword in ("anyOf", "oneOf", "allOf"):
                if keyword in node.kw:
                    held[keyword] = [view(child) for child in node.kw[keyword]]
            for keyword in ("not", "if", "then", "else"):
                if keyword in node.kw:
                    held[keyword] = view(node.kw[keyword])
            target = self._graph.target(node)
            if target is not None:
                if target.nid not in targets:
                    targets[target.nid] = len(targets)
                    waiting.append(target)
                held["$ref"] = f"#/$defs/{targets[target.nid]}"
            return held

        document = {"allOf": [view(node) for node in nodes], "$defs": {}}
        for number, target in enumerate(waiting):  # grows while it is read
            document["$defs"][str(number)] = view(target)
        return document

    def value(self, nodes: Sequence[SchemaNode], facets: Sequence[SchemaNode], kind: str | None, name: str | None, skew: float, stream: Stream) -> Any:
        """A value of the type ``kind`` (None: of any) from the first source that has one; ``NoValue`` when none has.

        ``nodes`` are the subschemas of the value, ``facets`` the same with references followed and branches chosen,
        and ``name`` is the name of the field that holds the value, if a field does. Only a listed value is ever an
        array or an object.
        """
        if kind in (None, "string"):
            for fmt in (node.kw["format"] for node in facets if node.kw.get("format") in FORMATS):
                drawn = self._accepted(nodes, lambda _: FORMAT_GENERATORS[fmt](stream), tries=10)  # noqa: B023 - used at once
                if drawn:
                    return drawn[0]
        listed = any("enum" in node.kw or "const" in node.kw for node in facets)
        pool = self._pool(nodes, facets, kind, ("enum", "const") if listed else ("examples", "default"))
        if listed:
            if not pool:
                raise NoValue
            weights = np.cumsum(np.arange(1, len(pool) + 1, dtype=np.float64) ** -skew)
            return pool[min(int(np.searchsorted(weights, stream.random() * weights[-1], side="right")), len(pool) - 1)]
        pool = pool or self._indexed(nodes, kind, name)
        if pool:
            return pick(stream, pool)
        chosen = kind or pick(stream, SCALAR_KINDS)
        if chosen == "string" and name is not None and not any(node.kw.get("format") in FORMATS for node in facets):
            named = SEMANTIC_NAMES.get(normalize_name(name))
            drawn = self._accepted(nodes, lambda _: SEMANTIC_GENERATORS[named](stream), tries=10) if named is not None else []
            if drawn:
                return drawn[0]
        drawn = self._accepted(nodes, lambda attempt: self._made(facets, chosen, stream, attempt), tries=TRIES)
        if not drawn:
            raise NoValue
        return drawn[0]

    def _accepted(self, nodes: Sequence[SchemaNode], draw: Callable[[int], Any], tries: int) -> list[Any]:
        """The first drawn value the nodes accept, in a list; an empty list after ``tries`` draws."""
        for attempt in range(tries):
            try:
                value = draw(attempt)
            except NoValue:
                continue
            if self.accepts(nodes, value):
                return [value]
        return []

    def _pool(self, nodes: Sequence[SchemaNode], facets: Sequence[SchemaNode], kind: str | None, keywords: tuple[str, ...]) -> list[Any]:
        key = (tuple(node.nid for node in nodes), tuple(node.nid for node in facets), kind, keywords)
        if key not in self._pools:
            structured = keywords[0] == "enum"
            self._pools[key] = [value for value in _declared(facets, keywords) if (structured or _is_scalar(value)) and self._fits(nodes, kind, value)]
        return self._pools[key]

    def _indexed(self, nodes: Sequence[SchemaNode], kind: str | None, name: str | None) -> list[Any]:
        if name is None:
            return []
        key = (tuple(node.nid for node in nodes), kind, name)
        if key not in self._pools:
            self._pools[key] = [value for value in self._index.get(normalize_name(name), ()) if self._fits(nodes, kind, value)]
        return self._pools[key]

    def _fits(self, nodes: Sequence[SchemaNode], kind: str | None, value: Any) -> bool:
        held = _KIND_OF[jtype(value)]
        return (kind is None or held == kind or (kind == "number" and held == "integer")) and self.accepts(nodes, value)

    def _made(self, facets: Sequence[SchemaNode], kind: str, stream: Stream, attempt: int) -> Any:
        if kind == "null":
            return None
        if kind == "boolean":
            return bool(stream.integers(2))
        if kind == "string":
            return sample_string(facets, stream, attempt)
        try:
            return sample_number(facets, stream, integral=kind == "integer")
        except OverflowError:  # a number no binary64 value holds
            raise NoValue from None

