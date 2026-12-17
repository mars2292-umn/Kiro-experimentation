"""Counterexamples to an inclusion: a value one schema accepts and another rejects (Requirement 31.7).

``find_counterexample(a, b, oracle, samples)`` proposes values and returns one
that the Kernel's ``Check`` accepts for ``a`` and rejects for ``b``, or None.
Nothing is claimed about how the values are proposed, and None says nothing
about the two schemas. What is returned rests on ``Check`` alone (Kernel
theorem K1, ``Include.CounterexampleRefutes``): the Validator only sorts out
the many proposals that are none, because it is faster.

Where the values come from
    A value is written along ``a``, along ``b``, or along both at once, and up
    to two places of it are then changed. A scalar is drawn from its
    subschema or from what either schema mentions: every listed value, every
    bound and length with the numbers next to it, a string for every Format
    and Pattern. An array gets the lengths that lie at and next to a length or
    the end of a tuple of either schema. An object leaves optional fields out
    and gets names the other schema declares, or none does. Below a depth an
    object gets only what it needs, so a recursive schema ends.

The stream is named by the two schemas, so the same pair gets the same
answer on every run. Of the counterexamples in one batch the shortest is
returned.
"""

from __future__ import annotations

import copy
import math
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from fractions import Fraction
from typing import Any, Final
from urllib.parse import unquote

import numpy as np

from jsinfer.core.determinism import canonical_bytes, digest, rng, sorted_canonical_bytes
from jsinfer.core.jsonvalue import JType, canonical_value, jtype
from jsinfer.core.schema_model import BOUND_KEYWORDS, SchemaNode, node_from_document, walk
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.learn.synth_values import FORMAT_GENERATORS, NoValue, between, pick, sample_number, sample_pattern, sample_string, word

BATCH: Final = 64  # proposals made before the shortest counterexample among them is returned
_LEAN_DEPTH: Final = 4  # below this depth a value gets only what its subschema needs
_MAX_DEPTH: Final = 24
_MAX_SCHEMAS: Final = 200  # the subschemas of one value followed before the proposal is given up
_MAX_LENGTH: Final = 2_000  # longer strings and arrays are not proposed
_MAX_ELEMENTS: Final = 200
_LENGTHS: Final = ("minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties")
_KINDS: Final = ("null", "boolean", "integer", "number", "string", "array", "object")
_IMPLIED: Final = {
    "object": ("properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired", "minProperties", "maxProperties"),
    "array": ("items", "prefixItems", "contains", "minItems", "maxItems", "uniqueItems"),
    "string": ("minLength", "maxLength", "pattern", "format"),
    "number": ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"),
}  # fmt: skip
"""The type a subschema without ``type`` speaks of, by its keywords."""
_NEW_NAMES: Final = ("zz", "k1", "k2", "k3")


@dataclass(frozen=True)
class Counterexample:
    """A value the first schema accepts and the second rejects, by ``Check``. The value itself may be ``null``."""

    value: Any


Part = tuple[SchemaNode, Mapping[str, SchemaNode]]
"""A subschema and the ``$defs`` entries its references name."""


class _Mentioned:
    """What the two schemas mention: values, numbers, lengths, names and Patterns, each with its neighbours."""

    def __init__(self, documents: tuple[Any, Any], stream: np.random.Generator) -> None:
        nodes = [node for document in documents for _, node in walk(node_from_document(document))]
        numbers: set[Fraction] = {Fraction(0), Fraction(1), Fraction(-1), Fraction(1, 2)}
        counts, named, patterns, formats = {0, 1, 2}, set(_NEW_NAMES), set(), set()
        values: list[Any] = [None, True, False, [], {}, "", "a"]
        for node in nodes:
            kw = node.kw
            values += [*kw.get("enum", []), *([kw["const"]] if "const" in kw else [])]
            for keyword in BOUND_KEYWORDS:
                if keyword in _LENGTHS:
                    counts |= {int(kw[keyword]) + step for step in (-1, 0, 1)} if keyword in kw else set()
                elif keyword in kw:
                    held = Fraction(kw[keyword])
                    numbers |= {held, held - 1, held + 1, held - Fraction(1, 2), held + Fraction(1, 2), Fraction(math.floor(held)), Fraction(math.ceil(held))}
            counts |= {len(kw.get("prefixItems", [])), len(kw.get("prefixItems", [])) + 1}
            named |= {*kw.get("properties", {}), *kw.get("required", [])}
            named |= {name for key, needed in kw.get("dependentRequired", {}).items() for name in (key, *needed)}
            patterns |= {*kw.get("patternProperties", {}), *([kw["pattern"]] if "pattern" in kw else [])}
            formats |= {kw["format"]} if "format" in kw else set()
        self.patterns = sorted(patterns)
        matched = [made for pattern in self.patterns for made in (self.matching(pattern, stream) for _ in range(3)) if made is not None]
        matched += [longer for made in matched for longer in (f"z{made}", f"{made}z")]  # for a Pattern that is not anchored
        self.names = sorted(named.union(matched))
        self.counts = [count for count in sorted(counts) if 0 <= count <= _MAX_LENGTH]
        values += [_as_number(number) for number in sorted(numbers)]
        values += ["a" * count for count in self.counts]
        values += matched
        values += [FORMAT_GENERATORS[name](stream) for name in sorted(formats) if name in FORMAT_GENERATORS]
        self.values = list({_key(value): value for value in values}.values())
        self.by_kind: dict[str, list[Any]] = {kind: [] for kind in _KINDS}
        for value in self.values:
            for kind in _kinds_of(value):
                self.by_kind[kind].append(value)

    def matching(self, pattern: str, stream: np.random.Generator) -> str | None:
        try:
            return sample_pattern(pattern, stream)
        except NoValue:
            return None


def _key(value: Any) -> bytes:
    return sorted_canonical_bytes(canonical_value(value))


def _as_number(number: Fraction) -> int | float:
    return canonical_value(number.numerator if number.denominator == 1 else float(number))


def _kinds_of(value: Any) -> tuple[str, ...]:
    """The ``type`` names a value has."""
    held = jtype(value)
    names = {JType.NULL: ("null",), JType.BOOLEAN: ("boolean",), JType.INTEGER: ("integer", "number"), JType.NUMBER: ("number",)}
    return names.get(held) or {JType.STRING: ("string",), JType.ARRAY: ("array",), JType.OBJECT: ("object",)}[held]


class _Writer:
    """Writes values along subschemas. A value meets most of what they say, and the caller checks it."""

    def __init__(self, mentioned: _Mentioned, oracle: Any, stream: np.random.Generator) -> None:
        self.mentioned, self.oracle, self.stream = mentioned, oracle, stream

    def _chance(self, share: float) -> bool:
        return bool(self.stream.random() < share)

    def value(self, parts: list[Part], depth: int = 0) -> Any:
        """A value for all the subschemas at once; ``NoValue`` when none was found."""
        if depth > _MAX_DEPTH:
            raise NoValue
        facets = self._facets(parts)
        listed = [node.kw["enum"] if "enum" in node.kw else [node.kw["const"]] for node, _ in facets if "enum" in node.kw or "const" in node.kw]
        if listed:
            if not min(listed, key=len):
                raise NoValue
            return copy.deepcopy(pick(self.stream, min(listed, key=len)))
        kind = self._kind([node for node, _ in facets])
        if kind == "object":
            return self._object(facets, depth)
        if kind == "array":
            return self._array(facets, depth)
        if kind in ("null", "boolean"):
            return None if kind == "null" else self._chance(0.5)
        known = self.mentioned.by_kind[kind]
        if known and self._chance(0.3):
            return pick(self.stream, known)
        nodes = [node for node, _ in facets]
        if kind != "string":
            return sample_number(nodes, self.stream, integral=kind == "integer")
        formats = [node.kw["format"] for node in nodes if node.kw.get("format") in FORMAT_GENERATORS]
        return FORMAT_GENERATORS[formats[0]](self.stream) if formats else sample_string(nodes, self.stream, between(self.stream, 0, 3))

    def _facets(self, parts: list[Part]) -> list[Part]:
        """The schema objects the value has to meet, references followed and one branch chosen of each choice."""
        waiting, facets = list(parts), []
        for _ in range(_MAX_SCHEMAS):
            if not waiting:
                return facets
            node, defs = waiting.pop()
            if node.boolean is not None:
                if not node.boolean:
                    raise NoValue
                continue
            kw = node.kw
            facets.append((node, defs))
            if "$ref" in kw:
                waiting.append((defs[kw["$ref"]], defs))
            waiting += [(entry, defs) for entry in kw.get("allOf", [])]
            waiting += [(pick(self.stream, kw[keyword]), defs) for keyword in ("anyOf", "oneOf") if kw.get(keyword)]
            if "if" in kw:
                taken = [kw[keyword] for keyword in (("if", "then") if self._chance(0.5) else ("else",)) if keyword in kw]
                waiting += [(entry, defs) for entry in taken]
        raise NoValue

    def _kind(self, nodes: list[SchemaNode]) -> str:
        allowed = set(_KINDS)
        for node in nodes:
            held = node.kw.get("type", list(_KINDS))
            named = {held} if isinstance(held, str) else set(held)
            allowed &= named | ({"integer"} if "number" in named else set())
        if not allowed:
            raise NoValue
        spoken = [kind for kind in _KINDS if kind in allowed and any(keyword in node.kw for node in nodes for keyword in _IMPLIED.get(kind, ()))]
        return pick(self.stream, spoken if spoken and self._chance(0.8) else [kind for kind in _KINDS if kind in allowed])

    def _count(self, facets: list[Part], least: str, most: str, depth: int, floor: int = 0) -> tuple[int, int]:
        """A size within the limits, and the greatest size allowed."""
        low = max([floor, *(int(node.kw[least]) for node, _ in facets if least in node.kw)])
        high = min([max(low, _MAX_ELEMENTS), *(int(node.kw[most]) for node, _ in facets if most in node.kw)])
        if low > high or low > _MAX_ELEMENTS:
            raise NoValue
        if depth >= _LEAN_DEPTH:
            return low, high
        near = [count for count in self.mentioned.counts if low <= count <= high]
        return (pick(self.stream, near) if near and self._chance(0.5) else between(self.stream, low, min(high, low + 3))), high

    def _array(self, facets: list[Part], depth: int) -> list[Any]:
        ends = [len(node.kw.get("prefixItems", [])) for node, _ in facets if node.kw.get("items") is not None and node.kw["items"].boolean is False]
        count, high = self._count(facets, "minItems", "maxItems", depth)
        wanted = [(node.kw["contains"], defs) for node, defs in facets if "contains" in node.kw]
        count = min([max(count, min(len(wanted), high)), *ends])
        unique = any(node.kw.get("uniqueItems") for node, _ in facets)
        out: list[Any] = []
        for place in range(count):
            parts = [part for node, defs in facets for part in _element(node, defs, place)]
            if place >= count - len(wanted):
                parts.append(wanted[count - 1 - place])
            made = self.value(parts, depth + 1)
            for _ in range(5):
                if not unique or _key(made) not in map(_key, out):
                    break
                made = self.value(parts, depth + 1)
            out.append(made)
        return out

    def _object(self, facets: list[Part], depth: int) -> dict[str, Any]:
        needed = {name: None for node, _ in facets for name in node.kw.get("required", [])}
        declared = [name for node, _ in facets for name in node.kw.get("properties", {}) if name not in needed]
        least, high = self._count(facets, "minProperties", "maxProperties", _LEAN_DEPTH)
        share = 0.0 if depth >= _LEAN_DEPTH else pick(self.stream, (0.0, 0.5, 0.5, 1.0))
        names = dict.fromkeys([*needed, *(name for name in declared if self._chance(share))])
        open_ = all("additionalProperties" not in node.kw or node.kw["additionalProperties"].boolean is not False for node, _ in facets)
        spare = between(self.stream, 0, 2) if share and self._chance(0.4) else 0
        for _ in range(3 * (max(0, least - len(names)) + spare)):
            if len(names) < max(least, min(high, len(names) + spare)):
                names.setdefault(self._name(facets, open_, depth))
        for _ in range(len(names)):
            for node, _defs in facets:
                for key, more in node.kw.get("dependentRequired", {}).items():
                    names.update(dict.fromkeys(more) if key in names else {})
        out: dict[str, Any] = {}
        for name in names:
            if name in needed or len(out) < high:
                out[name] = self.value([part for node, defs in facets for part in self._member(node, defs, name)], depth + 1)
        return out

    def _name(self, facets: list[Part], open_: bool, depth: int) -> str:
        """A name for a further member: one a Pattern matches, one either schema mentions, or a new one."""
        patterns = [pattern for node, _ in facets for pattern in node.kw.get("patternProperties", {})]
        ruled = [(node.kw["propertyNames"], defs) for node, defs in facets if "propertyNames" in node.kw]
        if patterns and (not open_ or self._chance(0.4)):
            made = self.mentioned.matching(pick(self.stream, patterns), self.stream)
            if made is not None:
                return made
        if ruled and self._chance(0.6):
            made = self.value([*ruled, (SchemaNode(kw={"type": "string"}), {})], depth + 1)
            if isinstance(made, str):
                return made
        return pick(self.stream, self.mentioned.names) if self._chance(0.7) else word(self.stream, 1, 4)

    def _member(self, node: SchemaNode, defs: Mapping[str, SchemaNode], name: str) -> Iterator[Part]:
        """The subschemas a schema object gives the member ``name``."""
        held = [node.kw["properties"][name]] if name in node.kw.get("properties", {}) else []
        held += [entry for pattern, entry in node.kw.get("patternProperties", {}).items() if self.oracle.matches_pattern(pattern, name)]
        if not held and "additionalProperties" in node.kw:
            held = [node.kw["additionalProperties"]]
        return ((entry, defs) for entry in held)

    def edited(self, value: Any) -> Any:
        """The value with one place changed."""
        value = copy.deepcopy(value)
        holders = [(None, None), *_places(value)]
        holder, key = pick(self.stream, holders)
        held = value if holder is None else holder[key]
        new = self._changed(held)
        if holder is None:
            return new
        holder[key] = new
        return value

    def _changed(self, held: Any) -> Any:
        draw = between(self.stream, 0, 9)
        if isinstance(held, dict) and draw < 8:  # noqa: PLR2004 - eight times in ten the object stays one
            if held and draw < 4:  # noqa: PLR2004
                del held[pick(self.stream, list(held))]
            else:
                held[pick(self.stream, self.mentioned.names)] = copy.deepcopy(pick(self.stream, self.mentioned.values))
            return held
        if isinstance(held, list) and draw < 8:  # noqa: PLR2004
            if held and draw < 3:  # noqa: PLR2004
                held.pop()
            else:
                held.append(copy.deepcopy(pick(self.stream, held if held and draw < 5 else self.mentioned.values)))  # noqa: PLR2004
            return held
        known = self.mentioned.by_kind[_kinds_of(held)[-1]] if draw < 5 else []  # noqa: PLR2004
        return copy.deepcopy(pick(self.stream, known or self.mentioned.values))


def _element(node: SchemaNode, defs: Mapping[str, SchemaNode], place: int) -> Iterator[Part]:
    """The subschema an array's schema object gives the element at a place, if any."""
    prefix = node.kw.get("prefixItems", [])
    held = prefix[place] if place < len(prefix) else node.kw.get("items")
    if held is not None:
        yield held, defs


def _places(value: Any) -> Iterator[tuple[Any, Any]]:
    """Every member and element of a value, as the container and the key."""
    entries = value.items() if isinstance(value, dict) else enumerate(value) if isinstance(value, list) else ()
    for key, held in entries:
        yield value, key
        yield from _places(held)


def _part(document: Any) -> Part:
    """The root of a document whose references the Kernel has read, with its entries by the references that name them."""
    nodes = dict(walk(node_from_document(document)))
    references = {node.kw["$ref"] for node in nodes.values() if "$ref" in node.kw}
    return nodes[""], {reference: nodes[unquote(reference[1:])] for reference in sorted(references)}


def proposals(a: Any, b: Any, oracle: Any, stream: np.random.Generator) -> Iterator[Any]:
    """Values that may tell two schema documents apart: first every value they mention, then written ones without end."""
    mentioned = _Mentioned((a, b), stream)
    yield from mentioned.values
    writer = _Writer(mentioned, oracle, stream)
    ours, theirs = _part(a), _part(b)
    sources = ([ours], [ours], [ours], [ours, theirs], [ours, theirs], [theirs])
    while True:
        try:
            value = writer.value(pick(stream, sources))
        except NoValue:
            yield None  # a proposal all the same: the number of them is bounded
            continue
        for _ in range(pick(stream, (0, 0, 1, 1, 2))):
            value = writer.edited(value)
        yield value


def find_counterexample(a: Any, b: Any, oracle: Validator, samples: int) -> Counterexample | None:
    """A value that ``Check`` accepts for ``a`` and rejects for ``b``, or None when none was found.

    ``a`` and ``b`` are schema documents of the Kernel_Fragment; ``oracle`` answers for Formats and Patterns, and
    sorts the proposals. At most ``samples`` values are proposed. Raises ``CompileError`` for a schema the
    Validator cannot compile.
    """
    ours, theirs, answers = adapter.to_root(a), adapter.to_root(b), adapter.oracles(oracle)
    accepts, rejects = oracle.compile(a), oracle.compile(b)
    source = proposals(a, b, oracle, rng(0, "counterexample", digest(a), digest(b)))
    for start in range(0, samples, BATCH):
        batch = [next(source) for _ in range(min(BATCH, samples - start))]
        likely = [value for value in batch if oracle.is_valid(accepts, value) and not oracle.is_valid(rejects, value)]
        for value in sorted(likely, key=lambda value: (len(canonical_bytes(value)), canonical_bytes(value))):
            kernel_value = adapter.to_json(value)
            if adapter.check(ours, kernel_value, answers) is None and adapter.check(theirs, kernel_value, answers) is not None:
                return Counterexample(value)
    return None
