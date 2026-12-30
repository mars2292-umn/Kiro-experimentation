"""The MDL_Scorer: the description length, in bits, of a candidate schema node and the Observations of a view.

``DL = model bits + data bits``. The model bits code the node; the data bits
code the view's rows given the node, and include the exception bits, what
the rows the node rejects cost (Requirement 19 criteria 1 and 2). The
encoding is the one of the design's Key Algorithms, built from the
primitive codes of ``mdl.codes``.

How a view is coded
    At a node, the rows the node itself rejects are set apart and coded
    whole with the universal value code: ``EXC = 1 + [CAT(|A|, |R|) + sum
    U(v_r)]``, the bracket only when some row is rejected. A row is rejected
    here by ``type``, ``enum``/``const``, ``format``, ``pattern``, a bound, a
    missing required or dependent key, a key ``propertyNames`` refuses, and
    by ``contains``, ``uniqueItems``, ``not``, ``allOf`` and
    ``if``/``then``/``else``, which act only as checks, as does a ``$ref``
    that stands beside other keywords (a node that is only a ``$ref`` is
    scored as its target; a ``$ref`` to ``#`` beside other keywords is not
    checked). On a node with branches or an ``enum``, the node's own
    ``properties``, ``items`` and the like are checks too, because its rows
    are coded by branch or by member. The accepted rows are
    coded by type and value, and the members and elements of accepted
    objects and arrays are coded under the subschemas, which may reject them
    in turn. A member under an unknown key of a closed Record, and an element
    past the prefix under ``items: false``, are coded under the schema
    ``false``: every one is an exception.

Order independence (criterion 6)
    Every term is computed from counts and multisets: how many rows have
    each type, each interned value, each length, each key. A per-value cost
    is multiplied by its count, and terms are added with ``math.fsum``. The
    same node and the same multiset of rows therefore give the same bits,
    bit for bit, in any row order, chunking, or worker count.

Local scoring
    ``score`` replaces an empty schema object ``{}`` at a child position
    (a property, ``additionalProperties``, ``items``, an entry of
    ``prefixItems``) with the Naive_Merge schema of the Observations there,
    and counts it in the model bits: ``{}`` in a candidate means "not
    spelled out". ``true`` means anything, and is left alone.
    ``model_bits`` and ``data_bits`` take the node as it is.
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from fractions import Fraction
from typing import Any, Final

import numpy as np

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import JType, canonical_value
from jsinfer.core.schema_model import BOUND_KEYWORDS, SchemaNode, definition_name, node_to_document
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View, member_positions
from jsinfer.io.validator import CompileError, Validator
from jsinfer.mdl.codes import BOUND, CAT, LN0, LZ, N_JSON_TYPES, NUM, STR, SUB, UNI, U, decimal_parts, exact, is_integral
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.values import patterns

# --- encoding constants ------------------------------------------------------------------------

KEYWORDS: Final = (
    "type", "enum", "const", "format", "pattern", *BOUND_KEYWORDS, "uniqueItems",
    "properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired",
    "prefixItems", "items", "contains", "anyOf", "oneOf", "allOf", "not", "if", "then", "else", "$ref", "$defs",
    "x-latent-type", "x-array-pattern", "x-key", "x-references", "x-functional-dependency",
)  # fmt: skip
"""The supported keyword vocabulary: what a node's keyword is one of. Its size is ``|KW|``."""

UNCOSTED_KEYWORDS: Final = frozenset(
    {"$schema", "$id", "$comment", "x-provenance", "title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly"}
)
"""Keywords that are no part of the candidate: identification, comments, and the Provenance_Records."""

FORMAT_ALPHABETS: Final[dict[str, int]] = {
    "date-time": 16, "date": 16, "time": 16, "duration": 16,
    "uuid": 17,
    "email": 64, "hostname": 64, "uri": 64,
    "ipv4": 11, "ipv6": 24,
}  # fmt: skip
"""The alphabet size ``|S_f|`` a character of a string of each Format is coded with."""

ENCODING_CONSTANTS: Final[dict[str, tuple[Any, str]]] = {
    "keyword_vocabulary": (len(KEYWORDS), "design: |KW|, the size of KEYWORDS"),
    "formats": (10, "design: UNI(10) for a `format`"),
    "latent_types": (6, "design: UNI(6) for `x-latent-type`"),
    "named_classes": (5, "design: UNI(5) for a class of a Pattern"),
    "token_kinds": (4, "design: UNI(#token kinds); the kinds are literal, class, repetition, group"),
    "format_alphabets.date-time,date,time,duration": (16, "design"),
    "format_alphabets.uuid": (17, "design"),
    "format_alphabets.email,hostname,uri": (64, "design"),
    "format_alphabets.ipv4": (11, "plan: the design gives no size; ten digits and the dot"),
    "format_alphabets.ipv6": (24, "plan: the design gives no size; hex digits in both cases, the colon and the dot"),
    "closed_record": (1.0, "design: `additionalProperties: false` is one model bit, with no keyword cost (decided 2026-12-11)"),
    "boolean_schema": (1.0, "plan: the design gives no cost for `true`/`false` outside `additionalProperties` and `items`"),
    "other_class_range": (16.0, "plan: a class that is not one of the five named ones costs LN0(#ranges) + 16 bits a range"),
    "x_annotation": (0.0, "plan: the design says `constant` for other `x-` annotations"),
    "group_token_characters": (8.0, "plan: a string's part under a repeated group or an alternation costs LN0(len) + 8 bits a byte"),
}
"""Every fixed number of the encoding, with where it comes from. The ``plan`` ones are choices made where the
design is silent, to be confirmed with the user at the milestone checkpoint. None is a decision cut-off."""

_BOOLEAN_SCHEMA_BITS: Final = 1.0
_TYPE_ORDER: Final = ("null", "boolean", "integer", "number", "string", "array", "object")
_CHECK_ONLY: Final = ("contains", "uniqueItems", "not", "allOf", "if", "then", "else", "$ref")
_STRUCTURAL: Final = ("properties", "patternProperties", "additionalProperties", "prefixItems", "items")
_KEY_KEYWORDS: Final = frozenset({"type", "enum", "const", "minLength", "maxLength", "format", "pattern"}) | UNCOSTED_KEYWORDS
_TRUE: Final = SchemaNode(boolean=True)
_FALSE: Final = SchemaNode(boolean=False)
_NAMED: Final = frozenset(patterns.NAMED_CLASSES)


QUANTITY_KEYWORDS: Final = {
    "number": ("minimum", "maximum"),
    "length": ("minLength", "maxLength"),
    "items": ("minItems", "maxItems"),
    "properties": ("minProperties", "maxProperties"),
}
"""The families of quantities a bound is decided over, each with its two keywords."""


@dataclass(frozen=True)
class Score:
    """What a candidate costs on a view. ``data_bits`` includes ``exception_bits``."""

    model_bits: float
    data_bits: float
    exception_bits: float
    n_rejected: int
    n_scored: int

    @property
    def total(self) -> float:
        return math.fsum((self.model_bits, self.data_bits))


# --- the values of a view ----------------------------------------------------------------------


def _single(view: View, index: int) -> View:
    return View(view.path, (view.parts[index],), view.store, view.flags, view.epoch)


def values_of(view: View) -> list[Any]:
    """The JSON value of each row of the view, part after part. Flagged members and elements are left out."""
    store, out = view.store, []
    for index, part in enumerate(view.parts):
        column = store.column(part.column)
        kinds, ids = column.jtype[part.rows].tolist(), column.value[part.rows].tolist()
        values: list[Any] = [
            {} if kind == JType.OBJECT else [] if kind == JType.ARRAY else store.values[value] for kind, value in zip(kinds, ids, strict=True)
        ]
        single = _single(view, index)
        for children, is_member in ((single.child_map(), True), (single.elements(), False)):
            if len(children) == 0:
                continue
            below = values_of(children)
            at = 0
            for child in children.parts:
                child_column = store.column(child.column)
                parents = np.searchsorted(part.rows, child_column.parent[child.rows]).tolist()
                keys = child_column.key[child.rows].tolist()
                for parent, key in zip(parents, keys, strict=True):
                    if is_member:
                        values[parent][store.keys[key]] = below[at]
                    else:
                        values[parent].append(below[at])
                    at += 1
        out.extend(values)
    return out


def _scalar_body(value: Any) -> float:
    """``U`` of a scalar without its type tag."""
    if value is None:
        return 0.0
    if isinstance(value, bool):
        return 1.0
    return STR(value) if isinstance(value, str) else NUM(value)


def _universal(view: View, terms: list[float]) -> None:
    if len(view) == 0:
        return
    stats, store = view_stats(view), view.store
    terms.append(len(view) * UNI(N_JSON_TYPES))
    for value, count in zip(*(part.tolist() for part in stats.value_counts), strict=True):
        terms.append(count * _scalar_body(store.values[value]))
    for sizes in (stats.array_sizes, stats.object_sizes):
        terms.extend(count * LN0(size) for size, count in zip(*(part.tolist() for part in sizes), strict=True))
    if stats.type_counts[JType.ARRAY]:
        _universal(view.elements(), terms)
    if stats.n_objects:
        members = view.child_map()
        key_ids, counts = np.unique(members.array("key"), return_counts=True)
        terms.extend(count * STR(store.keys[key]) for key, count in zip(key_ids.tolist(), counts.tolist(), strict=True))
        _universal(members, terms)


def universal_bits(view: View) -> float:
    """The sum of ``U(v)`` over the rows of the view, from the view's statistics."""
    terms: list[float] = []
    _universal(view, terms)
    return math.fsum(terms)


# --- small helpers -----------------------------------------------------------------------------


def _types(node: SchemaNode) -> tuple[str, ...] | None:
    """The listed types in canonical order, or ``None`` when the node has no ``type``."""
    listed = node.kw.get("type")
    if listed is None:
        return None
    given = {listed} if isinstance(listed, str) else set(listed)
    return tuple(name for name in _TYPE_ORDER if name in given)


def _category(kind: int, listed: tuple[str, ...]) -> str | None:
    """The listed type a row of JType ``kind`` is coded as, or ``None`` when no listed type holds it."""
    name = _TYPE_ORDER[kind]
    if name in listed:
        return name
    return "number" if name == "integer" and "number" in listed else None


def _count_bits(value: int, low: int, high: int | None) -> float:
    """A count (a length, a size) between its bounds: uniform with both, ``LN0`` above the lower one otherwise."""
    return UNI(max(high - low + 1, 1)) if high is not None else LN0(max(value - low, 0))


def _count_bounds(node: SchemaNode, low_keyword: str, high_keyword: str) -> tuple[int, int | None]:
    low, high = node.kw.get(low_keyword), node.kw.get(high_keyword)
    return (0 if low is None else max(0, math.ceil(exact(low)))), (None if high is None else math.floor(exact(high)))


def _number_bounds(node: SchemaNode) -> tuple[Fraction | None, bool, Fraction | None, bool]:
    """The tightest lower and upper limit of the node, each with whether it is exclusive."""
    low: tuple[Fraction, bool] | None = None
    high: tuple[Fraction, bool] | None = None
    for keyword, exclusive in (("minimum", False), ("exclusiveMinimum", True)):
        if isinstance(node.kw.get(keyword), int | float | Fraction) and not isinstance(node.kw[keyword], bool):
            limit = (exact(node.kw[keyword]), exclusive)
            low = limit if low is None or limit > low else low
    for keyword, exclusive in (("maximum", False), ("exclusiveMaximum", True)):
        if isinstance(node.kw.get(keyword), int | float | Fraction) and not isinstance(node.kw[keyword], bool):
            limit = (exact(node.kw[keyword]), exclusive)
            high = limit if high is None or (limit[0], not limit[1]) < (high[0], not high[1]) else high
    return (low[0] if low else None, bool(low and low[1]), high[0] if high else None, bool(high and high[1]))


def _integer_bounds(node: SchemaNode) -> tuple[int | None, int | None]:
    """The least and greatest integer the node's bounds allow; an exclusive bound shifts the range by 1."""
    low, low_exclusive, high, high_exclusive = _number_bounds(node)
    least = None if low is None else (math.floor(low) + 1 if low_exclusive else math.ceil(low))
    greatest = None if high is None else (math.ceil(high) - 1 if high_exclusive else math.floor(high))
    return least, greatest


def _class_size(node: patterns.CharClass) -> int:
    return sum(ord(high) - ord(low) + 1 for low, high in node.ranges)


def _members(node: SchemaNode) -> list[Any] | None:
    """The values ``enum`` or ``const`` allows, or ``None`` when the node has neither."""
    if "const" in node.kw:
        return [node.kw["const"]]
    listed = node.kw.get("enum")
    return list(listed) if isinstance(listed, list) else None


def _value_key(value: Any) -> bytes:
    return canonical_bytes(canonical_value(value))


def _implications(rules: Mapping[str, Sequence[str]] | None) -> dict[str, tuple[str, ...]]:
    if not isinstance(rules, Mapping):
        return {}
    return {name: tuple(sorted(set(needed))) for name, needed in sorted(rules.items()) if isinstance(needed, list | tuple)}


class _Tally:
    """The terms of one scoring pass."""

    def __init__(self) -> None:
        self.data: list[float] = []
        self.exceptions: list[float] = []
        self.rejected = 0

    def add(self, bits: float) -> None:
        self.data.append(bits)

    def exception(self, bits: float, rejected: int = 0) -> None:
        self.data.append(bits)
        self.exceptions.append(bits)
        self.rejected += rejected


class MDLScorer:
    """Scores candidate nodes. One per run is enough; Format and Pattern verdicts are remembered by its Validator."""

    def __init__(self, validator: Validator | None = None) -> None:
        self.validator = validator if validator is not None else Validator()
        self._asts: dict[str, patterns.Ast | None] = {}

    # --- the public surface --------------------------------------------------------------------

    def score(self, node: SchemaNode, view: View, *, root: SchemaNode | None = None, assignments: Mapping[int, np.ndarray] | None = None) -> Score:
        """The description length of ``node`` on ``view``, with local scoring.

        ``root`` is the node local ``$ref``s resolve in (default: ``node``).
        ``assignments`` gives, for an ``anyOf``/``oneOf`` node by its ``nid``,
        the branch index of each row of the view that reaches it (-1 for
        none); without one, a row goes to its cheapest accepting branch.
        """
        tally = _Tally()
        spelled = self._data(node, view, tally, _Context(root if root is not None else node, assignments or {}, local=True))
        return Score(self.model_bits(spelled, root=root), math.fsum(tally.data), math.fsum(tally.exceptions), tally.rejected, len(view))

    def data_bits(
        self, node: SchemaNode, view: View, *, root: SchemaNode | None = None, assignments: Mapping[int, np.ndarray] | None = None
    ) -> tuple[float, float, int]:
        """``(data bits, exception bits, rejected Observations)`` of the view under the node as it is."""
        tally = _Tally()
        self._data(node, view, tally, _Context(root if root is not None else node, assignments or {}, local=False))
        return math.fsum(tally.data), math.fsum(tally.exceptions), tally.rejected

    def array_pattern(self, grammar: Any, coded: Sequence[tuple[int, int | None, int, int]]) -> Score:
        """The description length of the element-kind sequences of the arrays at a Path under an Array_Pattern (7.5).

        ``grammar`` is the pattern as ``x-array-pattern`` holds it: its model bits are its size as written, the
        row of that keyword in the model-bit table. ``coded`` gives, for each distinct kind sequence, the arrays
        that have it, how often the repeated part of the pattern occurs in it (``None`` where the pattern repeats
        nothing), and the elements whose kind is one of how many alternatives. The pattern matches every array, so
        there are no exception bits.
        """
        arrays = sum(count for count, _, _, _ in coded)
        data = math.fsum(count * ((0.0 if repetitions is None else LN0(repetitions)) + chosen * UNI(alternatives)) for count, repetitions, chosen, alternatives in sorted(coded, key=repr))
        return Score(U(grammar), data, 0.0, 0, arrays)

    def presence_bits(
        self, view: View, required: Sequence[str], rules: Mapping[str, Sequence[str]] | None = None, properties: Sequence[str] | None = None
    ) -> float:
        """The presence terms of a Record over the objects of the view.

        ``properties`` are the Record's property names (default: every key
        the objects hold). A required property costs nothing and any other
        ``CAT(present, absent)``; the consequent of a ``dependentRequired``
        rule is coded only on the objects without its antecedents; and the
        properties of a Field_Group, which require each other, are coded
        once. This equals what full scoring charges when no object breaks
        ``required`` or a rule.
        """
        objects = view.of_type(JType.OBJECT)
        stats = view_stats(objects)
        names = sorted(properties) if properties is not None else [view.store.keys[key] for key in stats.key_ids.tolist()]
        return self._presence(objects, names, set(required), _implications(rules))

    def exclusion_bits(self, view: View, members: Sequence[Sequence[str]]) -> tuple[float, float]:
        """The presence terms of the members of an Exclusion_Rule over the objects of the view: coded jointly, and each alone.

        A member is a field or the fields of a Field_Group, and is present in
        an object that holds one of its fields. No object holds two members,
        so one ``CAT`` over (no member, member 1, ..., member k) says which
        member each object holds: the first number. The second is what the
        members cost without the rule, one ``CAT(present, absent)`` each.
        """
        objects = view.of_type(JType.OBJECT)
        stats, store, n = view_stats(objects), objects.store, len(objects)
        held = np.zeros(n, dtype=np.int64)
        counts = []
        for member in members:
            present = np.zeros(n, dtype=bool)
            for name in member:
                present |= stats.key_presence(store.key_id(name))
            held += present
            counts.append(int(present.sum()))
        if n and int(held.max()) > 1:
            raise ValueError("an object holds two members: they are not exclusive")
        joint = CAT((n - sum(counts), *counts))
        return joint, math.fsum(CAT((count, n - count)) for count in counts)

    def factor_bits(self, keys: int, objects: int, factors: Sequence[tuple[int, int]], residual: Sequence[tuple[int, int]]) -> float:
        """The description length of a Boolean factorization of an object-by-key presence matrix (6.4).

        The matrix has ``objects`` rows and ``keys`` columns. ``factors``
        gives, for each factor, how many keys it has and how many objects
        hold all of them: the key set costs ``SUB(size, keys)`` and which
        objects have the factor ``CAT(with, without)``. ``residual`` gives,
        for each key, the objects that hold it under no factor and the
        objects that do not hold it, coded as ``CAT`` of the two; an object
        that holds the key under a factor is not coded again. With no
        factor this is what the keys cost as optional properties in
        ``presence_bits``. The sum does not depend on the order of either
        list.
        """
        terms = []
        for size, using in factors:
            terms += (SUB(size, keys), CAT((using, objects - using)))
        terms += [CAT((left, absent)) for left, absent in residual]
        return math.fsum(terms)

    def tree_bits(self, testable: Sequence[int], leaves: Sequence[Sequence[int]], n_features: int) -> float:
        """The description length of a decision tree over categorical features.

        ``testable`` holds, for each split, how many values of its feature
        may be tested, and ``leaves`` the target class counts of each leaf.
        A split costs one bit to say that it is one, ``UNI(#features)`` and
        ``UNI(#testable values)``; a leaf costs one bit and ``CAT`` of its
        class counts. The sum does not depend on the order of either list.
        """
        terms = [1.0 + UNI(n_features) + UNI(count) for count in testable]
        terms += [1.0 + CAT(counts) for counts in leaves]
        return math.fsum(terms)

    def expected_exception_bits(self, f1: int, singleton_rows: View) -> float:
        """``f1`` times the mean universal cost of the singleton rows: the Good-Turing charge of a closed candidate.

        ``singleton_rows`` holds the Observations seen once (the singleton
        values of an enum, or the members under singleton keys of a Record)
        and ``f1`` is how many unseen ones to expect, the Good-Turing count.
        The mean ``EXC`` of one such row is taken as its ``U(v)``.
        """
        if f1 < 0:
            raise ValueError(f"f1 is a count, got {f1}")
        if f1 == 0 or len(singleton_rows) == 0:
            return 0.0
        return f1 * (universal_bits(singleton_rows) / len(singleton_rows))

    def quantity_score(self, family: str | None, quantities: Sequence[tuple[Any, int]], low: Any = None, high: Any = None) -> Score:
        """What a bound candidate costs on the quantities it is decided over.

        ``quantities`` are the distinct quantities with their counts, and
        ``low`` and ``high`` the limits in force (``None`` for a side with no
        bound). ``family`` says how a quantity is coded: ``"number"`` for the
        numbers of a Path (as integers when every one is integral), and
        ``"length"``, ``"items"`` or ``"properties"`` for counts. ``None``
        means the bounds change nothing in the code of the values (the
        lengths of strings decomposed under a Pattern), so the data cost 0.
        The model bits are those of a node holding the bound keywords alone:
        what the rest of the node costs is the same for every candidate.
        """
        if family not in QUANTITY_KEYWORDS and family is not None:
            raise ValueError(f"a quantity family is one of {', '.join(QUANTITY_KEYWORDS)}, not {family!r}")
        low_keyword, high_keyword = QUANTITY_KEYWORDS[family or "length"]
        node = SchemaNode(kw={keyword: limit for keyword, limit in ((low_keyword, low), (high_keyword, high)) if limit is not None})
        n = sum(count for _, count in quantities)
        if family is None:
            data = 0.0
        elif family != "number":
            least, greatest = _count_bounds(node, low_keyword, high_keyword)
            data = math.fsum(count * _count_bits(size, least, greatest) for size, count in quantities)
        elif all(is_integral(value) for value, _ in quantities):
            data = self._integer_bits(node, [(exact(value).numerator, count) for value, count in quantities])
        else:
            data = self._number_bits(node, list(quantities))
        return Score(self.model_bits(node), data, 0.0, 0, n)

    # --- model bits ----------------------------------------------------------------------------

    def model_bits(self, node: SchemaNode, *, root: SchemaNode | None = None) -> float:
        """The bits to write the node: ``LN0(#kw) + sum [UNI(|KW|) + M_kw]``. A boolean schema costs 1 bit, and
        ``additionalProperties: false`` costs 1 bit and is not one of the counted keywords."""
        root = root if root is not None else node
        defs = root.kw.get("$defs") if root.boolean is None else None
        return self._model(node, len(defs) if isinstance(defs, dict) else 0)

    def _model(self, node: SchemaNode, n_defs: int) -> float:
        if node.boolean is not None:
            return _BOOLEAN_SCHEMA_BITS
        closed = isinstance(node.kw.get("additionalProperties"), SchemaNode) and node.kw["additionalProperties"].boolean is False
        keywords = sorted(keyword for keyword in node.kw if keyword not in UNCOSTED_KEYWORDS and not (closed and keyword == "additionalProperties"))
        names = self._property_universe(node)
        # Closing a Record is a yes-or-no property of the node, not a keyword chosen from the vocabulary: one bit.
        terms = [LN0(len(keywords)), float(ENCODING_CONSTANTS["closed_record"][0]) if closed else 0.0]
        for keyword in keywords:
            terms.append(UNI(len(KEYWORDS)))
            terms.append(self._keyword_model(keyword, node.kw[keyword], names, n_defs))
        return math.fsum(terms)

    @staticmethod
    def _property_universe(node: SchemaNode) -> int:
        """``p``: how many property names ``required`` and ``dependentRequired`` choose among."""
        universe = set(node.kw.get("properties") or ())
        universe.update(name for name in node.kw.get("required") or () if isinstance(name, str))
        for name, needed in _implications(node.kw.get("dependentRequired")).items():
            universe.add(name)
            universe.update(needed)
        return len(universe)

    def _keyword_model(self, keyword: str, value: Any, p: int, n_defs: int) -> float:  # noqa: PLR0911, PLR0912
        sub = self._model
        if keyword == "type":
            return SUB(len({value} if isinstance(value, str) else set(value)), N_JSON_TYPES)
        if keyword in ("properties", "$defs"):
            names = 0.0 if keyword == "$defs" else math.fsum(STR(name) for name in sorted(value))
            return math.fsum((LN0(len(value)), names, *(sub(value[name], n_defs) for name in sorted(value))))
        if keyword == "required":
            return SUB(len(set(value)), p)
        if keyword in ("additionalProperties", "items"):
            return 1.0 + (sub(value, n_defs) if value.boolean is None else 0.0)
        if keyword == "patternProperties":
            return math.fsum((LN0(len(value)), *(self._pattern_model(source) + sub(value[source], n_defs) for source in sorted(value))))
        if keyword in ("propertyNames", "contains", "not", "if", "then", "else"):
            return sub(value, n_defs)
        if keyword in ("prefixItems", "anyOf", "oneOf", "allOf"):
            return math.fsum((LN0(len(value)), *(sub(branch, n_defs) for branch in value)))
        if keyword == "enum":
            return math.fsum((LN0(len(value)), *sorted(U(member) for member in value)))
        if keyword == "const":
            return U(value)
        if keyword == "format":
            return UNI(ENCODING_CONSTANTS["formats"][0])
        if keyword == "pattern":
            return self._pattern_model(value)
        if keyword in BOUND_KEYWORDS:
            return BOUND(value)
        if keyword == "dependentRequired":
            rules = _implications(value)
            return math.fsum((LN0(len(rules)), *(UNI(p) + SUB(len(needed), max(p - 1, len(needed))) for needed in rules.values())))
        if keyword == "$ref":
            return UNI(n_defs)
        if keyword == "x-latent-type":
            return UNI(ENCODING_CONSTANTS["latent_types"][0])
        if keyword == "x-array-pattern":
            return U(value)  # the size of the grammar as it is written
        return float(ENCODING_CONSTANTS["x_annotation"][0])  # `uniqueItems`, and every other annotation

    def _ast(self, source: Any) -> patterns.Ast | None:
        if not isinstance(source, str):
            return None
        if source not in self._asts:
            self._asts[source] = patterns.parse_pattern(source)
        return self._asts[source]

    def _pattern_model(self, source: Any) -> float:
        """``M_re``: the bits of a Pattern of the fragment, by its AST; any other Pattern costs its text."""
        ast = self._ast(source)
        if ast is None:
            return STR(source if isinstance(source, str) else str(source))
        return self._regex_model(ast)

    def regex_bits(self, ast: patterns.Ast) -> float:
        """``M_re`` of a safe-regex AST."""
        return self._regex_model(ast)

    def run_bits(self, token: patterns.Ast, run: int) -> float:
        """The bits of a run of ``run`` characters under a literal, a class, or a repetition of a class."""
        return self._run_bits(token, "0" * run)

    def pattern_bits(self, source: str, strings: Mapping[str, int]) -> float:
        """The description length of the strings, each with its count, under a Pattern alone: ``M_re`` and the character code."""
        node = SchemaNode(kw={"pattern": source})
        return math.fsum((self._pattern_model(source), *(count * self._string_bits(node, text) for text, count in strings.items())))

    def _regex_model(self, ast: patterns.Ast) -> float:
        choices = patterns.alternatives(ast)
        terms = [LN0(len(choices))]
        for choice in choices:
            parts = patterns.tokens(choice)
            terms.append(LN0(len(parts)))
            terms.extend(UNI(ENCODING_CONSTANTS["token_kinds"][0]) + self._token_model(part) for part in parts)
        return math.fsum(terms)

    def _token_model(self, token: patterns.Ast) -> float:
        if isinstance(token, patterns.Lit):
            return 8.0 * len(token.char.encode("utf-8"))
        if isinstance(token, patterns.CharClass):
            if token in _NAMED:
                return UNI(ENCODING_CONSTANTS["named_classes"][0])
            return LN0(len(token.ranges)) + ENCODING_CONSTANTS["other_class_range"][0] * len(token.ranges)
        if isinstance(token, patterns.Repeat):
            inner = token.inner
            single = isinstance(inner, patterns.Concat) and len(inner.parts) == 1 and isinstance(inner.parts[0], patterns.Lit)
            operand = self._token_model(inner.parts[0] if single else inner) if single or isinstance(inner, patterns.CharClass) else self._regex_model(inner)
            return operand + LN0(token.min) + (1.0 if token.max is None else LN0(token.max - token.min))
        return self._regex_model(token)  # an alternation group

    # --- data bits -----------------------------------------------------------------------------

    def _resolve(self, node: SchemaNode, context: _Context) -> SchemaNode:
        seen = 0
        # `$defs` beside a `$ref` holds the definitions and constrains nothing: a root that is a reference is its target.
        while node.boolean is None and isinstance(node.kw.get("$ref"), str) and UNCOSTED_KEYWORDS.issuperset(set(node.kw) - {"$ref", "$defs"}) and seen < 64:
            target, seen = node.kw["$ref"], seen + 1
            defs = context.root.kw.get("$defs") if context.root.boolean is None else None
            if target == "#":
                node = context.root
            elif isinstance(defs, dict) and definition_name(target) in defs:
                node = defs[definition_name(target)]
            else:
                return _TRUE  # a reference the scorer cannot follow constrains nothing here
        return node

    def _implied(self, sub: SchemaNode | None, view: View, context: _Context) -> SchemaNode | None:
        """Local scoring: an empty schema object at a child position stands for the Naive_Merge schema there."""
        if context.local and sub is not None and sub.boolean is None and not sub.kw:
            return naive_node(view)
        return sub

    def _data(self, node: SchemaNode, view: View, tally: _Tally, context: _Context) -> SchemaNode:  # noqa: PLR0912
        """Add the terms of ``view`` under ``node`` to the tally; return the node with implied children spelled out."""
        n = len(view)
        if n == 0:
            return node
        target = self._resolve(node, context)
        if target.boolean is False:
            tally.exception(1.0)
            tally.exception(math.fsum((CAT((0, n)), universal_bits(view))), n)
            return node
        if target.boolean is True:
            target = SchemaNode()
        branches = target.kw.get("anyOf") if isinstance(target.kw.get("anyOf"), list) else target.kw.get("oneOf")
        accepted, assignment = self._accepted(target, view, context, branches if isinstance(branches, list) else None)
        rejected = n - int(accepted.sum())
        tally.exception(1.0)
        if rejected:
            tally.exception(math.fsum((CAT((n - rejected, rejected)), universal_bits(view.subset(~accepted)))), rejected)
            view = view.subset(accepted)
            assignment = None if assignment is None else assignment[accepted]
            if len(view) == 0:
                return node
        changed: dict[str, Any] = {}
        if assignment is not None:
            tally.add(CAT(np.bincount(assignment, minlength=len(branches)).tolist()))
            changed["anyOf" if isinstance(target.kw.get("anyOf"), list) else "oneOf"] = [
                self._data(branch, view.subset(assignment == index), tally, context) for index, branch in enumerate(branches)
            ]
        elif (members := _members(target)) is not None:
            tally.add(CAT(self._member_counts(view, members)))
        else:
            self._typed(target, view, tally, context, changed)
        if target is node and _differs(target, changed):
            return SchemaNode(kw={**target.kw, **changed})
        return node

    def _typed(self, node: SchemaNode, view: View, tally: _Tally, context: _Context, changed: dict[str, Any]) -> None:
        """The type choice of the accepted rows, then each type's own code."""
        listed = _types(node) or _TYPE_ORDER
        kinds = view.array("jtype")
        counts = dict.fromkeys(listed, 0)
        for kind, count in enumerate(np.bincount(kinds, minlength=len(JType)).tolist()):
            if count:
                counts[_category(kind, listed)] += count  # type: ignore[index]  # an accepted row has a category
        tally.add(CAT(counts.values()))
        store, ids = view.store, view.array("value")
        values, value_counts = np.unique(ids[ids >= 0], return_counts=True)
        integers: list[tuple[int, int]] = []
        numbers: list[tuple[Any, int]] = []
        strings: list[tuple[str, int]] = []
        booleans = [0, 0]
        for value_id, count in zip(values.tolist(), value_counts.tolist(), strict=True):
            value = store.values[value_id]
            if isinstance(value, bool):
                booleans[int(value)] += count
            elif isinstance(value, str):
                strings.append((value, count))
            elif isinstance(value, int) and "integer" in listed:
                integers.append((value, count))
            elif value is not None:
                numbers.append((value, count))
        if sum(booleans):
            tally.add(CAT(booleans))
        if integers:
            tally.add(self._integer_bits(node, integers))
        if numbers:
            tally.add(self._number_bits(node, numbers))
        if strings:
            tally.add(math.fsum(count * self._string_bits(node, text) for text, count in strings))
        if counts.get("array"):
            self._arrays(node, view.of_type(JType.ARRAY), tally, context, changed)
        if counts.get("object"):
            self._objects(node, view.of_type(JType.OBJECT), tally, context, changed)

    # --- which rows a node accepts -------------------------------------------------------------

    def _accepted(self, node: SchemaNode, view: View, context: _Context, branches: list[SchemaNode] | None) -> tuple[np.ndarray, np.ndarray | None]:
        """Which rows the node's own keywords accept, and the branch of each row when the node has branches."""
        store, n = view.store, len(view)
        kinds, ids, sizes = view.array("jtype"), view.array("value"), view.array("size")
        accepted = np.ones(n, dtype=bool)
        listed = _types(node)
        if listed is not None:
            accepted &= np.array([_category(kind, listed) is not None for kind in range(len(JType))], dtype=bool)[kinds]
        members = _members(node)
        if members is not None:
            accepted &= self._member_index(view, members) >= 0
        # Scalars: one verdict per distinct value.
        scalar_ids = np.unique(ids[ids >= 0])
        if len(scalar_ids) and self._constrains_scalars(node):
            verdicts = np.array([self._scalar_ok(node, store.values[value]) for value in scalar_ids.tolist()], dtype=bool)
            at = np.searchsorted(scalar_ids, np.where(ids >= 0, ids, scalar_ids[0]))
            accepted &= np.where(ids >= 0, verdicts[at], True)
        # Arrays and objects: their sizes, then their keys.
        for kind, low_keyword, high_keyword in ((JType.ARRAY, "minItems", "maxItems"), (JType.OBJECT, "minProperties", "maxProperties")):
            low, high = _count_bounds(node, low_keyword, high_keyword)
            if low or high is not None:
                accepted &= (kinds != int(kind)) | ((sizes >= low) & (sizes <= (high if high is not None else np.iinfo(np.int64).max)))
        is_object = kinds == int(JType.OBJECT)
        if is_object.any():
            accepted[is_object] &= self._objects_ok(node, view.of_type(JType.OBJECT))
        # Keywords with no code of their own: the Validator's verdict on the value.
        checks = {keyword: node.kw[keyword] for keyword in _CHECK_ONLY if keyword in node.kw}
        if branches is not None or members is not None:
            # The rows are coded by branch or by member, so the node's own subschemas only check them.
            checks.update((keyword, node.kw[keyword]) for keyword in _STRUCTURAL if keyword in node.kw)
        if checks:
            accepted &= self._checked(checks, view, context)
        assignment = None
        if branches is not None:
            given = context.assignments.get(node.nid)
            if given is not None:
                assignment = np.asarray(given, dtype=np.int64)
                if assignment.shape != (n,) or assignment.max(initial=-1) >= len(branches):
                    raise ValueError(f"the assignment of an anyOf node has one branch index per row ({n}), each below {len(branches)}")
            else:
                assignment = self._cheapest_branches(branches, view, context)
            accepted &= assignment >= 0
        return accepted, assignment

    @staticmethod
    def _constrains_scalars(node: SchemaNode) -> bool:
        return any(keyword in node.kw for keyword in ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "minLength", "maxLength", "format", "pattern"))

    def _scalar_ok(self, node: SchemaNode, value: Any) -> bool:
        """Whether the bounds, ``format`` and ``pattern`` of the node allow a scalar (``type`` and ``enum`` are checked apart)."""
        if isinstance(value, str):
            low, high = _count_bounds(node, "minLength", "maxLength")
            if len(value) < low or (high is not None and len(value) > high):
                return False
            if isinstance(node.kw.get("format"), str) and not self.validator.satisfies_format(node.kw["format"], value):
                return False
            source = node.kw.get("pattern")
            if isinstance(source, str):
                ast = self._ast(source)
                if ast is not None:
                    return patterns.match(ast, value) is not None
                try:
                    return self.validator.matches_pattern(source, value)
                except CompileError:
                    return True  # a Pattern with no verdict excludes nothing
            return True
        if isinstance(value, bool) or value is None:
            return True
        low, low_exclusive, high, high_exclusive = _number_bounds(node)
        number = exact(value)
        if low is not None and (number < low or (low_exclusive and number == low)):
            return False
        return not (high is not None and (number > high or (high_exclusive and number == high)))

    def _member_index(self, view: View, members: list[Any]) -> np.ndarray:
        """For each row, the index of the ``enum`` member it equals, or -1."""
        store, ids = view.store, view.array("value")
        index = np.full(len(view), -1, dtype=np.int64)
        containers: dict[bytes, int] = {}
        for position, member in enumerate(members):
            if isinstance(member, list | dict):
                containers.setdefault(_value_key(member), position)
            else:
                value_id = store.value_id(member)
                if value_id >= 0:
                    index[(ids == value_id) & (index < 0)] = position
        if containers:
            rows = np.flatnonzero(ids < 0)
            if len(rows):
                mask = np.zeros(len(view), dtype=bool)
                mask[rows] = True
                for row, value in zip(rows.tolist(), values_of(view.subset(mask)), strict=True):
                    index[row] = containers.get(_value_key(value), -1)
        return index

    def _member_counts(self, view: View, members: list[Any]) -> list[int]:
        index = self._member_index(view, members)
        return np.bincount(index[index >= 0], minlength=len(members)).tolist()

    def _objects_ok(self, node: SchemaNode, objects: View) -> np.ndarray:
        """Which objects hold what ``required`` and ``dependentRequired`` ask for and only keys ``propertyNames`` allows."""
        stats, store = view_stats(objects), objects.store
        ok = np.ones(len(objects), dtype=bool)
        present: dict[str, np.ndarray] = {}

        def has(name: str) -> np.ndarray:
            if name not in present:
                present[name] = stats.key_presence(store.key_id(name))
            return present[name]

        for name in sorted({name for name in node.kw.get("required") or () if isinstance(name, str)}):
            ok &= has(name)
        for name, needed in _implications(node.kw.get("dependentRequired")).items():
            for consequent in needed:
                ok &= ~has(name) | has(consequent)
        names = node.kw.get("propertyNames")
        if isinstance(names, SchemaNode):
            for key in stats.key_ids.tolist():
                if not self._key_ok(names, store.keys[key]):
                    ok &= ~stats.key_presence(key)
        return ok

    def _key_ok(self, names: SchemaNode, key: str) -> bool:
        if names.boolean is not None:
            return names.boolean
        if not _KEY_KEYWORDS.issuperset(names.kw):
            try:  # a keyword the scorer has no check for: the Validator's verdict on the key
                return self.validator.is_valid(self.validator.compile(node_to_document(names), "2020-12"), key)
            except CompileError:
                return True
        listed, members = _types(names), _members(names)
        if listed is not None and "string" not in listed:
            return False
        if members is not None and key not in [member for member in members if isinstance(member, str)]:
            return False
        return self._scalar_ok(names, key)

    def _checked(self, checks: dict[str, Any], view: View, context: _Context) -> np.ndarray:
        if checks.get("$ref") == "#":
            checks = {keyword: value for keyword, value in checks.items() if keyword != "$ref"}  # not checked: see the module text
            if not checks:
                return np.ones(len(view), dtype=bool)
        document = node_to_document(SchemaNode(kw=dict(checks)))
        defs = context.root.kw.get("$defs") if context.root.boolean is None else None
        if isinstance(defs, dict) and defs:
            document["$defs"] = node_to_document(SchemaNode(kw={"$defs": defs}))["$defs"]
        try:
            compiled = self.validator.compile(document, "2020-12")
        except CompileError:
            return np.ones(len(view), dtype=bool)  # no verdict: the keywords exclude nothing
        return np.array([self.validator.is_valid(compiled, value) for value in values_of(view)], dtype=bool)

    def _cheapest_branches(self, branches: list[SchemaNode], view: View, context: _Context) -> np.ndarray:
        """For each row, the accepting branch that codes the row alone in the fewest bits (the first on a tie), or -1.

        A branch accepts a row when nothing under it rejects the row or a value below it. Its own keywords are
        asked first, once for all rows. The rows that one branch alone may accept are that branch's or nobody's,
        so they are scored together: when nothing is rejected they are all its rows, and otherwise the halves are
        asked in turn. Only a row that several branches may accept is coded alone under each of them, which is
        what every row cost before and made a schema with ``anyOf`` and no given assignment slow to score.
        """
        n = len(view)
        quiet = _Context(context.root, context.assignments, local=False)
        assignment = np.full(n, -1, dtype=np.int64)
        may = np.zeros((len(branches), n), dtype=bool)
        for index, branch in enumerate(branches):
            target = self._resolve(branch, quiet)
            if target.boolean is False:
                continue
            if target.boolean is True:
                target = SchemaNode()
            inner = target.kw.get("anyOf") if isinstance(target.kw.get("anyOf"), list) else target.kw.get("oneOf")
            may[index] = self._accepted(target, view, quiet, inner if isinstance(inner, list) else None)[0]
        candidates = may.sum(axis=0)

        def clean(branch: SchemaNode, rows: np.ndarray) -> bool:
            mask = np.zeros(n, dtype=bool)
            mask[rows] = True
            tally = _Tally()
            self._data(branch, view.subset(mask), tally, quiet)
            return tally.rejected == 0

        for index, branch in enumerate(branches):
            pending = [np.flatnonzero(may[index] & (candidates == 1))]
            while pending:
                rows = pending.pop()
                if len(rows) == 0:
                    continue
                if clean(branch, rows):
                    assignment[rows] = index
                elif len(rows) > 1:
                    pending += [rows[: len(rows) // 2], rows[len(rows) // 2 :]]
        ids, kinds = view.array("value"), view.array("jtype")
        known: dict[tuple[int, int], int] = {}
        for row in np.flatnonzero(candidates > 1).tolist():
            key = (int(kinds[row]), int(ids[row]))
            if ids[row] >= 0 and key in known:
                assignment[row] = known[key]
                continue
            mask = np.zeros(n, dtype=bool)
            mask[row] = True
            alone, best = view.subset(mask), (math.inf, -1)
            for index in np.flatnonzero(may[:, row]).tolist():
                tally = _Tally()
                self._data(branches[index], alone, tally, quiet)
                if tally.rejected == 0:
                    best = min(best, (math.fsum(tally.data), index))
            assignment[row] = best[1]
            if ids[row] >= 0:
                known[key] = best[1]
        return assignment

    # --- scalars -------------------------------------------------------------------------------

    @staticmethod
    def _integer_bits(node: SchemaNode, values: list[tuple[int, int]]) -> float:
        low, high = _integer_bounds(node)
        if low is not None and high is not None:
            return sum(count for _, count in values) * UNI(high - low + 1)
        if low is not None:
            return math.fsum(count * LN0(value - low) for value, count in values)
        if high is not None:
            return math.fsum(count * LN0(high - value) for value, count in values)
        return math.fsum(count * LZ(value) for value, count in values)

    @staticmethod
    def _number_bits(node: SchemaNode, values: list[tuple[Any, int]]) -> float:
        low, _, high, _ = _number_bounds(node)
        terms = []
        for value, count in values:
            mantissa, exponent = decimal_parts(value)
            places = max(0, -exponent)
            scale = 10**places
            decimal = Fraction(mantissa) * Fraction(10) ** exponent  # the value as its shortest decimal says it
            if low is not None and high is not None:
                body = UNI(math.floor((high - low) * scale) + 1)
            elif low is not None:
                # One limit alone: the distance from it in units of the last decimal place, as for an integer.
                body = LN0(max(0, math.floor((decimal - low) * scale)))
            elif high is not None:
                body = LN0(max(0, math.floor((high - decimal) * scale)))
            else:
                body = LZ(mantissa * 10 ** (exponent + places))
            terms.append(count * (LN0(places) + body))
        return math.fsum(terms)

    def _string_bits(self, node: SchemaNode, text: str) -> float:
        """One string under the node: its Pattern decomposition, or its length and its characters."""
        ast = self._ast(node.kw.get("pattern"))
        decomposition = patterns.match(ast, text) if ast is not None else None
        if ast is not None and decomposition is not None:
            choices = patterns.alternatives(ast)
            terms, at = [UNI(len(choices))], 0
            for token, run in zip(patterns.tokens(choices[decomposition.alternative]), decomposition.runs, strict=True):
                terms.append(self._run_bits(token, text[at : at + run]))
                at += run
            return math.fsum(terms)
        low, high = _count_bounds(node, "minLength", "maxLength")
        alphabet = FORMAT_ALPHABETS.get(node.kw.get("format")) if isinstance(node.kw.get("format"), str) else None
        characters = len(text) * math.log2(alphabet) if alphabet else 8.0 * len(text.encode("utf-8"))
        return _count_bits(len(text), low, high) + characters

    @staticmethod
    def _run_bits(token: patterns.Ast, part: str) -> float:
        if isinstance(token, patterns.Lit):
            return 0.0
        if isinstance(token, patterns.CharClass):
            return math.log2(_class_size(token))
        if isinstance(token, patterns.Repeat):
            inner = token.inner
            count = UNI(token.max - token.min + 1) if token.max is not None else LN0(len(part) - token.min)
            if isinstance(inner, patterns.CharClass):
                return count + len(part) * math.log2(_class_size(inner))
            if isinstance(inner, patterns.Concat) and len(inner.parts) == 1 and isinstance(inner.parts[0], patterns.Lit):
                return count
        # A repeated group or an alternation: the decomposition does not reach inside it.
        return LN0(len(part)) + ENCODING_CONSTANTS["group_token_characters"][0] * len(part.encode("utf-8"))

    # --- arrays --------------------------------------------------------------------------------

    def _arrays(self, node: SchemaNode, arrays: View, tally: _Tally, context: _Context, changed: dict[str, Any]) -> None:
        low, high = _count_bounds(node, "minItems", "maxItems")
        stats = view_stats(arrays)
        tally.add(math.fsum(count * _count_bits(size, low, high) for size, count in zip(*(part.tolist() for part in stats.array_sizes), strict=True)))
        prefix = node.kw.get("prefixItems") if isinstance(node.kw.get("prefixItems"), list) else []
        if prefix:
            changed["prefixItems"] = []
            for position, sub in enumerate(prefix):
                at = arrays.elements(position)
                changed["prefixItems"].append(self._data(self._implied(sub, at, context), at, tally, context))
        rest = arrays.elements()
        if prefix:
            rest = rest.subset(rest.array("pos") >= len(prefix))
        items = self._implied(node.kw.get("items"), rest, context)
        spelled = self._data(items if isinstance(items, SchemaNode) else _TRUE, rest, tally, context)
        if isinstance(items, SchemaNode):
            changed["items"] = spelled

    # --- objects -------------------------------------------------------------------------------

    def _presence(self, objects: View, names: Sequence[str], required: set[str], rules: dict[str, tuple[str, ...]]) -> float:
        """The presence terms of the properties ``names`` over the objects (all of them accepted)."""
        stats, store = view_stats(objects), objects.store
        wanted = set(names)
        present = {name: stats.key_presence(store.key_id(name)) for name in sorted(wanted)}
        # Field_Groups: properties that require each other are present together.
        group = {name: name for name in sorted(wanted)}

        def find(name: str) -> str:
            while group[name] != name:
                name = group[name]
            return name

        for name, needed in rules.items():
            for consequent in needed:
                if name in wanted and consequent in wanted and name in rules.get(consequent, ()):
                    first, second = sorted((find(name), find(consequent)))
                    group[second] = first
        terms = []
        for leader in sorted({find(name) for name in sorted(wanted)}):
            members = [name for name in sorted(wanted) if find(name) == leader]
            if required.intersection(members):
                continue
            outside = sorted(name for name, needed in rules.items() if name in wanted and name not in members and set(needed).intersection(members))
            free = np.ones(len(objects), dtype=bool)
            for antecedent in outside:
                free &= ~present[antecedent]
            here = present[leader]
            for name in members[1:]:
                here = here | present[name]
            terms.append(CAT((int((here & free).sum()), int((~here & free).sum()))))
        return math.fsum(terms)

    def _objects(self, node: SchemaNode, objects: View, tally: _Tally, context: _Context, changed: dict[str, Any]) -> None:  # noqa: PLR0912, PLR0915
        store = objects.store
        properties = node.kw.get("properties") if isinstance(node.kw.get("properties"), dict) else {}
        names = sorted(properties)
        if names:
            required = {name for name in node.kw.get("required") or () if isinstance(name, str)}
            tally.add(self._presence(objects, names, required, _implications(node.kw.get("dependentRequired"))))
            changed["properties"] = {}
            for name in names:
                child = objects.child_key(name)
                changed["properties"][name] = self._data(self._implied(properties[name], child, context), child, tally, context)
        # The members under keys that are not properties.
        members = objects.child_map()
        keys = members.array("key")
        known = np.array(sorted(store.key_id(name) for name in names), dtype=np.int64)
        other = ~np.isin(keys, known)
        extras = members.subset(other)
        extra_keys = keys[other]
        additional = node.kw.get("additionalProperties")
        by_pattern = node.kw.get("patternProperties") if isinstance(node.kw.get("patternProperties"), dict) else {}
        governing = np.full(len(extras), -1, dtype=np.int64)  # the patternProperties entry of each extra member, or -1
        sources = sorted(by_pattern)
        coders = [SchemaNode(kw={"pattern": source}) for source in sources]
        governed: dict[int, int] = {}  # by key id: the entry whose Pattern matches the key
        for key in np.unique(extra_keys).tolist():
            for index, coder in enumerate(coders):
                if self._scalar_ok(coder, store.keys[key]):
                    governing[extra_keys == key] = index
                    governed[key] = index
                    break
        closed = isinstance(additional, SchemaNode) and additional.boolean is False
        unknown = (governing < 0) if closed else np.zeros(len(extras), dtype=bool)
        if unknown.any():
            # A closed Record: every member under an unknown key is an exception, coded with its key.
            unknown_keys, counts = np.unique(extra_keys[unknown], return_counts=True)
            tally.exception(math.fsum(count * STR(store.keys[key]) for key, count in zip(unknown_keys.tolist(), counts.tolist(), strict=True)))
            self._data(_FALSE, extras.subset(unknown), tally, context)
        free = extras.subset(~unknown)
        free_keys, free_governing = extra_keys[~unknown], governing[~unknown]
        if closed and not sources:
            return
        # How many free members each object has.
        positions = member_positions(objects, free)
        per_object = np.bincount(positions, minlength=len(objects))
        if names:
            with_extras = int((per_object > 0).sum())
            tally.add(CAT((len(objects) - with_extras, with_extras)))
            sizes, counts = np.unique(per_object[per_object > 0], return_counts=True)
            tally.add(math.fsum(count * LN0(size) for size, count in zip(sizes.tolist(), counts.tolist(), strict=True)))
        else:
            low, high = _count_bounds(node, "minProperties", "maxProperties")
            sizes, counts = np.unique(per_object, return_counts=True)
            tally.add(math.fsum(count * _count_bits(size, low, high) for size, count in zip(sizes.tolist(), counts.tolist(), strict=True)))
        # Their keys: a key a `patternProperties` Pattern matches under that Pattern's string code, the others as
        # strings under `propertyNames`, or by STR.
        key_ids, counts = np.unique(free_keys, return_counts=True)
        key_schema = node.kw.get("propertyNames") if isinstance(node.kw.get("propertyNames"), SchemaNode) else None
        tally.add(math.fsum(
            count * (self._string_bits(coders[governed[key]], store.keys[key]) if key in governed else self._key_bits(key_schema, store.keys[key]))
            for key, count in zip(key_ids.tolist(), counts.tolist(), strict=True)
        ))  # fmt: skip
        # Their values: under the governing subschema, or with the universal code when there is none.
        if sources:
            changed["patternProperties"] = dict(by_pattern)
            for index, source in enumerate(sources):
                under = free.subset(free_governing == index)
                changed["patternProperties"][source] = self._data(self._implied(by_pattern[source], under, context), under, tally, context)
        rest = free.subset(free_governing < 0)
        if isinstance(additional, SchemaNode) and additional.boolean is None:
            changed["additionalProperties"] = self._data(self._implied(additional, rest, context), rest, tally, context)
        else:
            tally.add(universal_bits(rest))

    def _key_bits(self, names: SchemaNode | None, key: str) -> float:
        if names is None or names.boolean is not None:
            return STR(key)
        members = _members(names)
        return UNI(len(members)) if members is not None else self._string_bits(names, key)


@dataclass(frozen=True)
class _Context:
    """What one scoring pass carries down: where references resolve, the callers' branch assignments, local scoring."""

    root: SchemaNode
    assignments: Mapping[int, np.ndarray]
    local: bool


def _differs(node: SchemaNode, changed: dict[str, Any]) -> bool:
    """Whether a rebuilt child differs, by identity, from the one the node holds."""
    for keyword, value in changed.items():
        held = node.kw.get(keyword)
        if isinstance(value, list):
            if any(a is not b for a, b in zip(value, held, strict=True)):
                return True
        elif isinstance(value, dict):
            if any(value[name] is not held[name] for name in value):
                return True
        elif value is not held:
            return True
    return False
