"""The Subschema_Checker: how the values two schemas accept relate (Requirements 31.7 and 31.8).

``SubschemaChecker.relation(inferred, truth)`` asks jsonsubschema two
questions, whether the inferred schema is a subschema of the truth and whether
the truth is one of the inferred schema, and maps the two answers to one of
four relations. jsinfer does not import jsonsubschema: every question is asked
in a child process of its own, which is killed when it takes too long.

What is refused
    jsonsubschema knows draft-04 and ignores what it does not know, so a
    schema is scanned first. A keyword outside the supported list, and a use
    of a supported keyword that jsonsubschema refuses or is known to decide
    wrongly, makes the result ``Unsupported`` with the cause ``keywords``. Some
    uses are decided wrongly only against certain others, so the two schemas
    are then walked together (``uncompared_uses``). After a finding no
    question is asked then. The list is strict: a schema is not shortened to
    what is supported, because the relation would be that of another schema.

What is asked
    Both documents must be schemas of draft 2020-12. ``to_draft_04`` writes
    them in the shape of draft-04 with the same meaning.

What an answer is worth
    The answers are jsonsubschema's. "Does not hold" includes "could not
    show it". No verdict the pipeline acts on comes from here.
"""

from __future__ import annotations

import contextlib
import json
import os
import signal
import subprocess
import sys
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from enum import StrEnum
from functools import partial
from itertools import product
from typing import Any, Final
from urllib.parse import quote, unquote

import numpy as np
from scipy.sparse import coo_array
from scipy.sparse.csgraph import connected_components

from jsinfer.config import resources
from jsinfer.core.jsonvalue import value_order
from jsinfer.core.schema_model import (
    ANNOTATION_KEYWORDS,
    SUBSCHEMA_DICT_KEYWORDS,
    SUBSCHEMA_KEYWORDS,
    SUBSCHEMA_LIST_KEYWORDS,
    SchemaNode,
    join_pointer,
    node_from_document,
    walk,
)
from jsinfer.io.validator import META_SCHEMAS, Validator, declared_draft

KEYWORDS, ERROR, TIMEOUT, UNAVAILABLE = "keywords", "error", "timeout", "unavailable"
CAUSES: Final = (KEYWORDS, ERROR, TIMEOUT, UNAVAILABLE)

_NUMBER_BOUNDS: Final = ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum")
_NUMERIC: Final = (*_NUMBER_BOUNDS, "multipleOf")
_ARRAY: Final = ("items", "prefixItems", "minItems", "maxItems", "uniqueItems")
_OBJECT: Final = ("properties", "patternProperties", "additionalProperties", "required", "minProperties", "maxProperties")
_LENGTHS: Final = ("minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties")
SUPPORTED: Final = frozenset(
    {"type", "enum", "const", "allOf", "anyOf", "oneOf", "not", "minLength", "maxLength", "pattern", "$defs", "$ref", *_NUMERIC, *_ARRAY, *_OBJECT}
)
"""The supported keywords. Annotation and ``x-`` keywords say nothing about a value and are left out of a check."""
_COMBINING: Final = ("allOf", "anyOf", "oneOf", "not", "$ref", "$defs")
_LOST: Final = {
    "array": _ARRAY, "object": _OBJECT, "number": ("exclusiveMinimum", "exclusiveMaximum", "multipleOf"), "string": ("pattern",),
}  # fmt: skip
"""What jsonsubschema forgets, by the type it speaks of, when it makes one schema of two that a value must both satisfy."""
_ROOT_ONLY: Final = ("$schema", "$id")
_EARLIER: Final = {"definitions": "$defs", "dependencies": "dependentRequired and dependentSchemas", "additionalItems": "items"}
_IGNORED: Final = "jsonsubschema does not check it"

Schema = dict[str, Any] | bool


class Relation(StrEnum):
    """How the values the inferred schema accepts relate to those the truth accepts."""

    EQUIVALENT = "equivalent"
    SUBSET = "subset"  # only inferred in truth
    SUPERSET = "superset"  # only truth in inferred
    INCOMPARABLE = "incomparable"


@dataclass(frozen=True, order=True)
class KeywordUse:
    """One use of a keyword that keeps the schemas from being compared."""

    document: str  # "inferred" or "truth"
    pointer: str  # the JSON Pointer of the schema object that holds it
    keyword: str
    reason: str


@dataclass(frozen=True)
class Unsupported:
    """No relation, and why: one of ``CAUSES``, with the uses found (``keywords``) or the message (the others)."""

    cause: str
    detail: str = ""
    uses: tuple[KeywordUse, ...] = ()

    @property
    def keywords(self) -> tuple[str, ...]:
        """The keywords of the uses, each once, in code-point order."""
        return tuple(sorted({use.keyword for use in self.uses}))


@dataclass(frozen=True)
class CheckFailure:
    """A check that gave no answer: ``error``, ``timeout`` or ``unavailable``."""

    cause: str
    detail: str = ""


Runner = Callable[[dict[str, Any], dict[str, Any], float], bool | CheckFailure]
"""``runner(lhs, rhs, timeout_s)``: whether the draft-04 schema ``lhs`` is a subschema of ``rhs``."""


# ---------------------------------------------------------------------------
# The scan
# ---------------------------------------------------------------------------


def _numbers(values: Iterable[Any]) -> bool:
    return any(isinstance(value, int | float) and not isinstance(value, bool) for value in values)


def _types(node: SchemaNode) -> list[Any] | None:
    held = node.kw.get("type")
    return held if isinstance(held, list) else None if held is None else [held]


def _values(node: SchemaNode) -> list[Any] | None:
    """The values an ``enum`` or a ``const`` names, or None."""
    if "const" in node.kw:
        return [node.kw["const"]]
    held = node.kw.get("enum")
    return held if isinstance(held, list) else None


class _Scan:
    """The uses in one document that cannot be compared. Malformed keywords are left to the meta-schema check."""

    def __init__(self, document: Schema, name: str) -> None:
        self.name = name
        self.nodes = dict(walk(node_from_document(document)))
        self.places = {node.nid: pointer for pointer, node in self.nodes.items()}
        self.targets = {
            pointer: self._target(node.kw["$ref"]) for pointer, node in self.nodes.items() if isinstance(node.kw.get("$ref"), str)
        }
        self.found: list[KeywordUse] = []

    def _target(self, reference: str) -> str | None:
        """The pointer of the schema a local reference names, or None."""
        if reference != "#" and not reference.startswith("#/"):
            return None
        pointer = unquote(reference[1:])
        return pointer if pointer in self.nodes else None

    def _recursive(self) -> list[str]:
        """The schema objects whose ``$ref`` lies on a cycle of references and containment."""
        number = {pointer: index for index, pointer in enumerate(self.nodes)}
        edges = [(number[pointer], number[self.places[child.nid]]) for pointer, node in self.nodes.items() for _, child in node.children()]
        edges += [(number[pointer], number[target]) for pointer, target in self.targets.items() if target is not None]
        if not edges:
            return []
        rows, columns = np.array(edges).T
        graph = coo_array((np.ones(len(edges)), (rows, columns)), shape=(len(number), len(number)))
        _, part = connected_components(graph, directed=True, connection="strong")
        return [pointer for pointer, target in self.targets.items() if target is not None and part[number[pointer]] == part[number[target]]]

    def _in_place(self, pointer: str, keywords: tuple[str, ...] = ("allOf", "anyOf", "oneOf", "not")) -> list[SchemaNode]:
        """A schema object and every one applied to the same value through it, references included."""
        seen, todo = {pointer: self.nodes[pointer]}, [pointer]
        while todo:
            here = todo.pop()
            below = [self.places[child.nid] for tokens, child in self.nodes[here].children() if tokens[0] in keywords]
            target = self.targets.get(here)
            for place in [*below, *([target] if target is not None else [])]:
                if place not in seen:
                    seen[place] = self.nodes[place]
                    todo.append(place)
        return list(seen.values())

    def _all_hold(self, pointer: str, ask: Callable[[SchemaNode], bool], trail: tuple[str, ...] = ()) -> bool:
        """Whether every value the schema accepts has a property that ``ask`` finds in one schema object."""
        node = self.nodes[pointer]
        if node.boolean is not None:
            return not node.boolean  # `false` accepts nothing
        if pointer in trail:
            return False
        trail = (*trail, pointer)
        target = self.targets.get(pointer)
        if ask(node) or (target is not None and self._all_hold(target, ask, trail)):
            return True
        branches: dict[str, list[bool]] = {}
        for tokens, child in node.children():
            if tokens[0] in ("allOf", "anyOf", "oneOf"):
                branches.setdefault(tokens[0], []).append(self._all_hold(self.places[child.nid], ask, trail))
        return any(branches.get("allOf", [])) or any(all(branches[keyword]) for keyword in ("anyOf", "oneOf") if keyword in branches)

    def _accepts(self, pointer: str, kind: str) -> bool:
        """Whether the schema may accept a value of the type; False only when no such value can pass."""
        return not self._all_hold(pointer, lambda node: _excludes(node, kind))

    def _combined(self, pointer: str, node: SchemaNode) -> list[tuple[str, str]]:
        """The types whose keywords get lost where several schemas apply to one value, each with one such keyword."""
        parts: list[tuple[Callable[[str], bool], list[SchemaNode]]] = []  # what each accepts, and the schema objects it consists of

        def several(places: list[str]) -> tuple[Callable[[str], bool], list[SchemaNode]]:
            return lambda kind: any(self._accepts(place, kind) for place in places), [held for place in places for held in self._in_place(place)]

        if any(keyword in SUPPORTED and keyword not in _COMBINING for keyword in node.kw):
            parts.append((lambda kind: not _excludes(node, kind), [node]))
        below: dict[str, list[str]] = {}
        for tokens, child in node.children():
            if tokens[0] in _COMBINING and tokens[0] != "$defs":
                below.setdefault(tokens[0], []).append(self.places[child.nid])
        parts += [several([place]) for place in below.get("allOf", []) if not self._says_nothing(place)]
        parts += [several(below[keyword]) for keyword in ("anyOf", "oneOf") if keyword in below]
        if "not" in below:
            parts.append((lambda kind: True, []))
        target = self.targets.get(pointer)
        if target is not None and not self._says_nothing(target):
            parts.append(several([target]))
        return _lost(parts)

    def _says_nothing(self, pointer: str) -> bool:
        node = self.nodes[pointer]
        return node.boolean is True or (node.boolean is None and not any(keyword in SUPPORTED and keyword != "$defs" for keyword in node.kw))

    def _use(self, pointer: str, keyword: str, reason: str) -> None:
        self.found.append(KeywordUse(self.name, pointer, keyword, reason))

    def _negation(self, pointer: str) -> str | None:
        """Why a ``not`` over the schema at ``pointer`` cannot be decided, or None."""
        nodes = self._in_place(pointer)
        structured = sorted({keyword for node in nodes for keyword in node.kw if keyword in (*_ARRAY, *_OBJECT)})
        if structured:
            return f"a not over {', '.join(structured)} is refused by jsonsubschema"
        if any(
            {"number", "integer"} & {name for name in _types(node) or () if isinstance(name, str)}
            or any(keyword in _NUMERIC for keyword in node.kw) or _numbers(_values(node) or ())
            for node in nodes
        ):  # fmt: skip
            return "a not over a numeric type is decided wrongly by jsonsubschema"
        return None

    def _check_use(self, pointer: str, node: SchemaNode, keyword: str, value: Any) -> None:
        if keyword in ("enum", "const"):
            values = [value] if keyword == "const" else value if isinstance(value, list) else []
            if any(isinstance(member, list | dict) for member in values):
                self._use(pointer, keyword, "a value that is an array or an object is refused by jsonsubschema")
            if (True in _booleans(values)) != (False in _booleans(values)):
                self._use(pointer, keyword, "a list with one of the two booleans is taken for both by jsonsubschema")
        elif keyword == "not" and isinstance(value, SchemaNode):
            reason = self._negation(self.places[value.nid])
            if reason is not None:
                self._use(pointer, keyword, reason)
        elif keyword == "oneOf" and isinstance(value, list) and len(value) > 1:
            branches = [self.places[child.nid] for child in value if isinstance(child, SchemaNode)]
            if sum(self._accepts(branch, "number") for branch in branches) > 1:
                self._use(pointer, keyword, "two branches that accept numbers are told apart by a not over a numeric type, which jsonsubschema gets wrong")
            # Each branch is combined with the negations of the others, which accept the other types whole.
            negated: tuple[Callable[[str], bool], list[SchemaNode]] = (lambda kind: kind != "string", [])
            for kind, lost in _lost([negated, *((partial(self._accepts, branch), self._in_place(branch)) for branch in branches)]):
                self._use(pointer, keyword, f"jsonsubschema loses {lost} of a schema that accepts the type {kind} when it tells the branches apart")
        elif keyword == "pattern" and isinstance(value, str):
            if "minLength" in node.kw or "maxLength" in node.kw:
                self._use(pointer, keyword, "a length beside a Pattern is not always compared by jsonsubschema")
            if _misread(value):
                self._use(pointer, keyword, "an alternation outside a group, or an anchor inside the Pattern, is misread by jsonsubschema")
        elif keyword == "prefixItems":
            closing = node.kw.get("items")
            if not (isinstance(closing, SchemaNode) and closing.boolean is False):
                self._use(pointer, keyword, "the items after a longer prefix are not compared by jsonsubschema")
        elif keyword == "maxProperties":
            names = [len(held) for held in (node.kw.get("properties"), node.kw.get("patternProperties")) if isinstance(held, dict)]
            if value != 0 and value in (*names, sum(names)):
                self._use(pointer, keyword, "a limit equal to the number of names listed is taken for a closed Record by jsonsubschema")
        elif keyword == "multipleOf":
            if any(other in node.kw for other in ("maximum", "exclusiveMaximum")):
                self._use(pointer, keyword, "beside an upper bound it can be taken for a schema that accepts nothing by jsonsubschema")
        elif keyword == "uniqueItems" and value is True:
            elements = [child for tokens, child in node.children() if tokens[0] in ("items", "prefixItems")]
            if "items" not in node.kw or any(self._accepts(self.places[child.nid], kind) for child in elements for kind in ("array", "object")):
                self._use(pointer, keyword, "the items are not known to be scalars")

    def may_accept_nothing(self, pointer: str) -> bool:
        """Whether jsonsubschema may take the schema for one that accepts nothing. False only when it accepts a value and shows it plainly."""
        nodes = self._in_place(pointer)
        if any("not" in node.kw or (_values(node) is not None and len(node.kw) > 1) for node in nodes):
            return True
        return all(self._all_hold(pointer, partial(_excludes, kind=kind)) for kind in _KINDS)

    def holders(self, pointer: str, kind: str) -> list[tuple[str, SchemaNode]]:
        """The schema objects applied to the same value that accept the type, each with its pointer."""
        return [(self.places[node.nid], node) for node in self._in_place(pointer) if node.boolean is None and not _excludes(node, kind)]

    def child(self, node: SchemaNode, *tokens: str) -> str | None:
        """The pointer of a schema right below a schema object, or None."""
        pointer = join_pointer(self.places[node.nid], *tokens)
        return pointer if pointer in self.nodes else None

    def says_nothing(self, pointer: str | None) -> bool:
        return pointer is None or self._says_nothing(pointer)

    def uses(self) -> list[KeywordUse]:
        for pointer, node in self.nodes.items():
            for kind, lost in self._combined(pointer, node):
                combining = [keyword for keyword in ("$ref", "allOf", "anyOf", "oneOf", "not") if keyword in node.kw][0]
                self._use(pointer, combining, f"jsonsubschema loses {lost} where two schemas that accept the type {kind} apply to one value")
            for keyword, value in node.kw.items():
                if keyword == "$schema" and not pointer and isinstance(value, str) and declared_draft(node.kw) != "2020-12":
                    self._use(pointer, keyword, "the schema declares another dialect than draft 2020-12")
                elif keyword in _ROOT_ONLY:
                    if pointer:
                        self._use(pointer, keyword, "it stands below the root")
                elif keyword in _EARLIER:
                    self._use(pointer, keyword, f"a keyword of an earlier draft; draft 2020-12 has {_EARLIER[keyword]}")
                elif keyword in SUPPORTED:
                    self._check_use(pointer, node, keyword, value)
                elif keyword not in ANNOTATION_KEYWORDS and not keyword.startswith("x-"):
                    self._use(pointer, keyword, _IGNORED)
        for pointer, target in self.targets.items():
            if target is None:
                self._use(pointer, "$ref", "it does not name a schema of this document by a JSON Pointer")
        for pointer in self._recursive():
            self._use(pointer, "$ref", "it is recursive")
        return sorted(set(self.found))


def _booleans(values: list[Any]) -> list[bool]:
    return [value for value in values if isinstance(value, bool)]


_KINDS: Final = {"null": type(None), "boolean": bool, "string": str, "number": int | float, "array": list, "object": dict}


def _is_of(value: Any, kind: str) -> bool:
    return _numbers([value]) if kind == "number" else isinstance(value, _KINDS[kind])


def _excludes(node: SchemaNode, kind: str) -> bool:
    """Whether the ``type``, ``enum`` or ``const`` of one schema object leaves out every value of a type (``number`` for both numeric ones)."""
    types, values = _types(node), _values(node)
    if values is not None and not any(_is_of(value, kind) for value in values):
        return True
    named = {kind, "integer"} if kind == "number" else {kind}
    return types is not None and not named & {name for name in types if isinstance(name, str)}


def _lost(parts: Sequence[tuple[Callable[[str], bool], list[SchemaNode]]]) -> list[tuple[str, str]]:
    """The types two of the parts accept while one of these has a keyword that gets lost, each with the first such keyword.

    The strings of an ``enum`` count as a Pattern, which is what jsonsubschema makes of them.
    """
    found = []
    for kind, keywords in _LOST.items():
        accepting = [nodes for accepts, nodes in parts if accepts(kind)]
        held = sorted({keyword for nodes in accepting for node in nodes for keyword in node.kw if keyword in keywords})
        if kind == "string" and any(isinstance(value, str) for nodes in accepting for node in nodes for value in _values(node) or ()):
            held.append("enum")
        if len(accepting) > 1 and held:
            found.append((kind, held[0]))
    return found


def _misread(pattern: str) -> bool:
    """Whether a Pattern has an alternation outside every group, or an anchor anywhere but at its two ends."""
    depth, inside, at = 0, False, 0
    while at < len(pattern):
        character = pattern[at]
        if character == "\\":
            at += 2
            continue
        if inside:
            inside = character != "]"
        elif character == "[":
            inside = True
        elif character in "()":
            depth += 1 if character == "(" else -1
        elif (character == "|" and depth == 0) or (character == "^" and at > 0) or (character == "$" and at < len(pattern) - 1):
            return True
        at += 1
    return False


def unsupported_uses(document: Schema, name: str = "inferred") -> list[KeywordUse]:
    """Every use in a schema document that keeps it from being compared, in order. ``name`` says which document it is."""
    return _Scan(document, name).uses()


def _uncompared(one: SchemaNode, other: SchemaNode, ours: _Scan, theirs: _Scan) -> tuple[str, str] | None:
    """Why jsonsubschema would leave out a part of two object schemas it compares: the keyword of ``one`` and the reason, or None.

    It never holds the schema of ``additionalProperties`` against a property only the other schema lists, nor against an
    ``additionalProperties`` that accepts nothing, and it compares two Patterns only where one covers the other.
    """
    names, others = (set(node.kw.get("properties", ())) for node in (one, other))
    patterns, other_patterns = (set(node.kw.get("patternProperties", ())) for node in (one, other))
    if patterns and (patterns != other_patterns or names != others):
        return "patternProperties", "jsonsubschema compares property Patterns only with the same Patterns beside the same properties"
    rest, other_rest = ours.child(one, "additionalProperties"), theirs.child(other, "additionalProperties")
    if rest is None or ours.says_nothing(rest) or ours.nodes[rest].boolean is False:
        return None
    if others - names:
        return "additionalProperties", "jsonsubschema does not compare it with the properties only the other schema lists"
    if other_rest is not None and theirs.may_accept_nothing(other_rest):
        return "additionalProperties", "jsonsubschema does not compare it with an additionalProperties that accepts nothing"
    return None


def uncompared_uses(inferred: Schema, truth: Schema) -> list[KeywordUse]:
    """The uses that keep two schemas, each supported by itself, from being compared with each other, in order.

    The schemas are walked together, so that only schema objects that can apply to the same part of a value are held
    against each other.
    """
    ours, theirs = _Scan(inferred, "inferred"), _Scan(truth, "truth")
    found: set[KeywordUse] = set()
    seen, todo = {("", "")}, [("", "")]

    def meet(one: str | None, other: str | None) -> None:
        if one is not None and other is not None and (one, other) not in seen:
            seen.add((one, other))
            todo.append((one, other))

    while todo:
        here, there = todo.pop()
        for (place, one), (opposite, other) in product(ours.holders(here, "object"), theirs.holders(there, "object")):
            for why, name, pointer in (
                (_uncompared(one, other, ours, theirs), ours.name, place),
                (_uncompared(other, one, theirs, ours), theirs.name, opposite),
            ):
                if why is not None:
                    found.add(KeywordUse(name, pointer, *why))
            rest = ours.child(one, "additionalProperties"), theirs.child(other, "additionalProperties")
            meet(*rest)
            for key in sorted({*one.kw.get("properties", ()), *other.kw.get("properties", ())}):
                meet(ours.child(one, "properties", key) or rest[0], theirs.child(other, "properties", key) or rest[1])
            for key in one.kw.get("patternProperties", ()):
                meet(ours.child(one, "patternProperties", key), theirs.child(other, "patternProperties", key))
        for (_, one), (_, other) in product(ours.holders(here, "array"), theirs.holders(there, "array")):
            for at in range(1 + max(len(node.kw.get("prefixItems", ())) for node in (one, other))):
                meet(*(scan.child(node, "prefixItems", str(at)) or scan.child(node, "items") for scan, node in ((ours, one), (theirs, other))))
    return sorted(found)


# ---------------------------------------------------------------------------
# The shim
# ---------------------------------------------------------------------------

NOTHING: Final[Mapping[str, Any]] = {"not": {}}
"""The draft-04 form of ``false``."""


def _plain(number: Any) -> Any:
    """An integer for a number with a zero fraction: draft 2020-12 tells ``1.0`` and ``1`` apart nowhere, draft-04 does."""
    return int(number) if isinstance(number, float) and number.is_integer() else number


def _enum(values: list[Any]) -> dict[str, Any]:
    """The schema of a list of scalars. Booleans and numbers are kept in two lists: jsonsubschema takes ``true`` for ``1``."""
    distinct = list({value_order(value): _plain(value) for value in values}.values())
    if not distinct:
        return dict(NOTHING)
    numbers = [value for value in distinct if _numbers([value])]
    if not numbers or not _booleans(distinct):
        return {"enum": distinct}
    return {"anyOf": [{"enum": numbers}, {"enum": [value for value in distinct if not _numbers([value])]}]}


class _Shim:
    def __init__(self) -> None:
        self.moved: dict[str, str] = {}  # the pointer of a schema in the source -> its pointer in the result
        self.references: list[tuple[dict[str, Any], str]] = []

    def convert(self, schema: Schema, source: str, target: str) -> dict[str, Any]:
        self.moved[source] = target
        if isinstance(schema, bool):
            return {} if schema else dict(NOTHING)
        kept = {key: value for key, value in schema.items() if key in SUPPORTED}
        out: dict[str, Any] = {}
        beside: list[dict[str, Any]] = []  # what must be a schema of its own, as entries of an `allOf`
        for keyword, value in kept.items():
            if keyword == "$ref":
                reference: dict[str, Any] = {}
                self.references.append((reference, unquote(value[1:])))
                if len(kept) == 1:
                    return reference
                beside.append(reference)
            elif keyword in ("enum", "const"):
                held = _enum([value] if keyword == "const" else value)
                if "enum" in held and "enum" not in out:
                    out.update(held)
                else:
                    beside.append(held)
            elif keyword == "$defs":
                out["definitions"] = self._each(value, join_pointer(source, "$defs"), join_pointer(target, "definitions"))
            elif keyword == "prefixItems":
                out["items"] = self._list(value, join_pointer(source, keyword), join_pointer(target, "items"))
            elif keyword == "items":
                name = "additionalItems" if "prefixItems" in kept else "items"
                out[name] = self.convert(value, join_pointer(source, keyword), join_pointer(target, name))
            elif keyword in SUBSCHEMA_KEYWORDS:
                out[keyword] = self.convert(value, join_pointer(source, keyword), join_pointer(target, keyword))
            elif keyword in SUBSCHEMA_LIST_KEYWORDS:
                out[keyword] = self._list(value, join_pointer(source, keyword), join_pointer(target, keyword))
            elif keyword in SUBSCHEMA_DICT_KEYWORDS:
                out[keyword] = self._each(value, join_pointer(source, keyword), join_pointer(target, keyword))
            elif keyword in _LENGTHS or keyword == "multipleOf":
                out[keyword] = _plain(value)
            elif keyword not in _NUMBER_BOUNDS and value != [] and not (keyword == "uniqueItems" and value is False):
                out[keyword] = value  # an empty `required` and `uniqueItems: false` say nothing, and draft-04 refuses the first
        out.update(_bounds(kept, "minimum", "exclusiveMinimum", max))
        out.update(_bounds(kept, "maximum", "exclusiveMaximum", min))
        if beside:
            out["allOf"] = [*out.get("allOf", []), *beside]
        return out

    def _list(self, schemas: list[Schema], source: str, target: str) -> list[dict[str, Any]]:
        return [self.convert(schema, join_pointer(source, str(i)), join_pointer(target, str(i))) for i, schema in enumerate(schemas)]

    def _each(self, schemas: dict[str, Schema], source: str, target: str) -> dict[str, Any]:
        return {name: self.convert(schema, join_pointer(source, name), join_pointer(target, name)) for name, schema in schemas.items()}


def _bounds(kept: Mapping[str, Any], inclusive: str, exclusive: str, tighter: Callable[[Any, Any], Any]) -> dict[str, Any]:
    """The tighter of an inclusive and an exclusive bound, the exclusive one when they are equal, with draft-04's flag."""
    if exclusive not in kept:
        return {inclusive: _plain(kept[inclusive])} if inclusive in kept else {}
    limit = kept[exclusive]
    if inclusive in kept and kept[inclusive] != limit and tighter(kept[inclusive], limit) == kept[inclusive]:
        return {inclusive: _plain(kept[inclusive])}
    return {inclusive: _plain(limit), exclusive: True}


def to_draft_04(document: Schema) -> dict[str, Any]:
    """A draft 2020-12 schema whose uses are all supported, in the shape of draft-04 and with the same meaning."""
    shim = _Shim()
    out = shim.convert(document, "", "")
    for reference, source in shim.references:
        reference["$ref"] = "#" + quote(shim.moved[source], safe="/~!$&'()*+,;=:@")
    return {"$schema": META_SCHEMAS["draft-04"], **out}


# ---------------------------------------------------------------------------
# The checks
# ---------------------------------------------------------------------------

_CHILD: Final = """
import json, os, sys
answer = os.fdopen(os.dup(1), "w")
os.dup2(2, 1)  # jsonsubschema prints; only the answer goes to standard output
def say(cause, detail):
    answer.write(json.dumps([cause, detail]))
    answer.flush()
    os._exit(0)
try:
    from jsonsubschema import isSubschema
except ImportError as error:
    say("unavailable", f"jsonsubschema cannot be imported: {error}")
try:
    sys.setrecursionlimit(10_000)
    lhs, rhs = json.load(sys.stdin)
    held = isSubschema(lhs, rhs)
except BaseException as error:
    say("error", f"{type(error).__name__}: {error}"[:500])
say("answer", held is True)
"""


class SubprocessRunner:
    """Runs each check in a fresh child process of ``python``, by default the interpreter that runs jsinfer."""

    def __init__(self, python: str | None = None) -> None:
        self.python = python if python is not None else sys.executable

    def __call__(self, lhs: dict[str, Any], rhs: dict[str, Any], timeout_s: float) -> bool | CheckFailure:
        # jsonsubschema iterates sets, so the hash seed is fixed. The session is the child's own, so that all of it can be killed.
        environment = {**os.environ, "PYTHONHASHSEED": "0"}
        try:
            child = subprocess.Popen(
                [self.python or "", "-P", "-c", _CHILD], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=environment,
                start_new_session=True,
            )  # fmt: skip
        except OSError as error:
            return CheckFailure(UNAVAILABLE, f"{self.python or 'the interpreter'} cannot start: {error.strerror or error}")
        try:
            out, _ = child.communicate(json.dumps([lhs, rhs]).encode(), timeout=timeout_s)
        except subprocess.TimeoutExpired:
            return CheckFailure(TIMEOUT, f"the check took longer than {timeout_s:g} s")
        finally:
            _kill(child)
        try:
            cause, detail = json.loads(out)
        except ValueError:
            return CheckFailure(ERROR, f"the check ended without an answer, with status {child.returncode}")
        return bool(detail) if cause == "answer" else CheckFailure(cause, detail)


def _kill(child: subprocess.Popen[bytes]) -> None:
    """End a child and whatever it started, and collect it. A child that has been collected is left alone."""
    if child.returncode is None:
        with contextlib.suppress(ProcessLookupError, PermissionError):
            if os.name == "posix":
                os.killpg(child.pid, signal.SIGKILL)  # the child leads its process group
            else:
                child.kill()
        child.communicate()


_RELATIONS: Final = {
    (True, True): Relation.EQUIVALENT, (True, False): Relation.SUBSET, (False, True): Relation.SUPERSET, (False, False): Relation.INCOMPARABLE,
}  # fmt: skip


class SubschemaChecker:
    """Compares two schemas. ``runner`` makes one inclusion check (default: a child process per check)."""

    def __init__(self, runner: Runner | None = None, validator: Validator | None = None) -> None:
        self._runner: Runner = runner if runner is not None else SubprocessRunner()
        self._validator = validator if validator is not None else Validator()

    def relation(self, inferred: Schema, truth: Schema, timeout_s: float | None = None) -> Relation | Unsupported:
        """The relation of two draft 2020-12 schema documents, or why there is none.

        ``timeout_s`` is the limit of one check, by default that of the Resource_Parameter
        ``subschema.timeout_s``; ``ValueError`` for a value that parameter refuses.
        """
        limit = resources.spec(resources.SUBSCHEMA_TIMEOUT)
        timeout_s = limit.default if timeout_s is None else timeout_s
        if limit.problem(timeout_s) is not None:
            raise ValueError(f"timeout_s {limit.problem(timeout_s)}")
        documents = {"inferred": inferred, "truth": truth}
        for name, document in documents.items():
            if not isinstance(document, bool | dict):
                return Unsupported(ERROR, f"{name}: a schema is an object or a boolean, not {type(document).__name__}")
        uses = [use for name, document in documents.items() for use in unsupported_uses(document, name)]
        if uses:
            return Unsupported(KEYWORDS, uses=tuple(uses))
        for name, document in documents.items():
            problems = self._validator.meta_errors(document)
            if problems:
                return Unsupported(ERROR, f"{name}: not a draft 2020-12 schema: {problems[0]}")
        uses = uncompared_uses(inferred, truth)
        if uses:
            return Unsupported(KEYWORDS, uses=tuple(uses))
        ours, theirs = to_draft_04(inferred), to_draft_04(truth)
        answers = []
        for lhs, rhs in ((ours, theirs), (theirs, ours)):
            held = self._runner(lhs, rhs, timeout_s)
            if isinstance(held, CheckFailure):
                return Unsupported(held.cause, held.detail)
            answers.append(bool(held))
        return _RELATIONS[answers[0], answers[1]]
