"""Lists and Tuples (Requirement 7): the Tuple-or-List Judgment_Call of an array Path, and the node it gives.

``tuple_or_list`` judges whether position matters in the arrays at a Path.
It is resolved only when some non-flagged array there holds a non-flagged
element; a Path whose arrays are all empty resolves nothing and gets
neither ``items`` nor ``prefixItems``.

Array lengths count every element, flagged ones included, so a Tuple's
prefix spans the longest array and ``items: false`` never rejects a
non-flagged array. A position whose elements are all flagged has an empty
view, and its subschema is that of an empty view.

Array_Patterns (7.5 to 7.8, ``structure.array_grammar``)
    The *kind* of an element is its JSON type; at a List Path the object
    elements are further told apart by the Variant (or the Tagged_Union
    branch) the walk assigned them at the element Path: ``object#0``,
    ``object#1``, and ``object#rest`` for an object of no branch. At a Tuple
    Path the Variants are those of each position, and the objects are one
    kind. The kind sequence of an array is over its non-flagged elements,
    in order.

    An ``ArrayPattern`` has one of four forms:

    ========  ==========================  =================================
    form      text                        matches
    ========  ==========================  =================================
    tuple     ``string integer``          exactly that sequence
    repeat    ``string integer*``         the prefix, then the kind any
                                          number of times (``+``: at least
                                          once); the prefix may be empty
    group     ``(string integer)*``       the group any number of times
    choice    ``(integer|string)*``       any sequence of the kinds
    ========  ==========================  =================================

    The canonical order is the order of that table, then the text. The
    candidates of a Path are the exact tuple (when every array has the same
    sequence), the longest common prefix with the repeated kind of the
    remainder (the prefix without the repeated kind at its end), the
    repeated group a period check finds, and the choice over the kinds
    seen; those that do not match every array are dropped. The MDL_Scorer
    gives each its model bits, the size of the grammar as it is written in
    ``x-array-pattern``, and its data bits: the number of repetitions of
    each array, and for a choice which kind each element has. The lowest
    description length is selected, ties by the canonical order.

    A pattern is *expressible* when it is a repeat whose kinds can be told
    apart by the subschemas: no two of them are ``integer`` and ``number``
    (a number schema accepts an integer), two object kinds have subschemas
    the Kernel's disjointness check accepts, and, when the kind is required
    at least once, no prefix position holds a kind of its JSON type
    (``contains`` names the JSON type of the repeated kind). The candidate
    schema is then ``prefixItems`` with one subschema per prefix position,
    ``items`` with the subschema of the elements past the prefix, and
    ``contains`` for ``+``. It is checked with the Validator against every
    array of the Path, and compared with the schema of 7.2 to 7.4 by
    description length whatever the state of ``decide.mdl``, a tie going to
    the latter. A pattern that is not expressible is written beside the
    schema of 7.2 to 7.4 as ``x-array-pattern``.

    The step runs when the walk closes the Path, after the element views
    are analyzed: the Variants of the elements are known then, and both
    schemas are scored whole. The subschemas of the candidate that the
    schema of 7.2 to 7.4 does not have already are inferred by further
    walks; whichever schema is not selected is dropped with its records
    and its report entries. No candidate schema is built where an array
    holds a flagged element (the positions of the others are not those the
    Validator sees), inside the body of a recursive definition, or when
    inferring it flags an element; the reason is recorded.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import Support
from jsinfer.core.schema_model import ConstraintId, SchemaNode, walk
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.decide.support import tuple_support
from jsinfer.learn.features import featurize
from jsinfer.mdl.scorer import MDLScorer, Score, values_of
from jsinfer.structure.nodes import Built, Slot, type_record, typed
from jsinfer.values.inferrer import ValueInferrer

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "tuple_or_list"
LIST: Final = "list"
TUPLE: Final = "tuple"
EMPTY: Final = "empty"
NO_ELEMENT: Final = "no element was observed"


@dataclass
class ArrayOutcome:
    """How an array Path was classified."""

    kind: str  # LIST, TUPLE, or EMPTY when no non-flagged element was observed
    length: int  # the maximum array length, flagged elements counted
    decision: Decision | None  # None for EMPTY: no Judgment_Call was resolved
    details: Mapping[str, Any] = field(default_factory=dict)  # what the `type` record of the Path notes


def list_candidate() -> SchemaNode:
    """The List schema that is scored: one element schema."""
    return SchemaNode(kw={**typed(JType.ARRAY), "items": SchemaNode()})


def tuple_candidate(length: int) -> SchemaNode:
    """The Tuple schema that is scored: one schema per position up to the maximum length, and nothing after."""
    return SchemaNode(kw={**typed(JType.ARRAY), "prefixItems": [SchemaNode() for _ in range(length)], "items": SchemaNode(boolean=False)})


def _statistics(arrays: View, elements: View) -> dict[str, Any]:
    sizes, counts = view_stats(arrays).array_sizes
    return {
        "arrays": len(arrays), "elements": len(elements), "distinct_lengths": len(sizes),
        "maximum_length": int(sizes.max()), "modal_length_arrays": int(counts.max()),
    }  # fmt: skip


def tuple_or_list(view: View, ctx: InferenceContext) -> ArrayOutcome:
    """Classify the arrays of ``view`` as a List or a Tuple (7.1, 7.10, 7.11)."""
    arrays = view.of_type(JType.ARRAY)
    elements = arrays.elements()
    length = int(arrays.array("size").max()) if len(arrays) else 0
    if len(elements) == 0:
        return ArrayOutcome(EMPTY, length, None, {KIND: NO_ELEMENT})
    statistics = _statistics(arrays, elements)
    candidates = [
        Candidate(None, (0,), list_candidate(), LIST),
        Candidate(None, (1,), tuple_candidate(length), TUPLE, withheld=tuple_support(arrays, length)),
    ]
    engine = ctx.engine
    assert engine is not None
    decision = engine.resolve(DecisionPoint(KIND, view.path, statistics), candidates, arrays, lambda: featurize(KIND, arrays, candidates, ctx))
    return ArrayOutcome(decision.outcome, length, decision)


def array_node(view: View, outcome: ArrayOutcome, ctx: InferenceContext) -> Built:
    """The node of an array Path: a List's ``items``, a Tuple's ``prefixItems`` and ``items: false``, or neither.

    ``minItems`` and ``maxItems`` are decided over the element counts of
    the arrays (16.4).
    """
    arrays = view.of_type(JType.ARRAY)
    n = len(arrays)
    node = SchemaNode(kw=typed(JType.ARRAY))
    built = Built(node)
    built.record(node, "type", type_record(n, outcome.details))
    if outcome.decision is not None:
        record = outcome.decision.template.record(Support(n, n), details={"judgment": outcome.kind})
        if outcome.kind == TUPLE:
            node.kw["prefixItems"] = []
            for position in range(outcome.length):
                node.kw["prefixItems"].append(SchemaNode())
                built.slots.append(Slot(node, "prefixItems", position, arrays.elements(position)))
            built.record(node, "prefixItems", record)
            # The prefix spans the longest array, so no non-flagged array is longer than it (7.4).
            node.kw["items"] = SchemaNode(boolean=False)
            built.record(node, "items", record)
        else:
            node.kw["items"] = SchemaNode()
            built.slots.append(Slot(node, "items", None, arrays.elements()))
            built.record(node, "items", record)
    for bound in ValueInferrer().decide_array_bounds(arrays, ctx):
        if bound.limit is not None and bound.record is not None:
            node.kw[bound.keyword] = bound.limit
            built.record(node, bound.keyword, bound.record)
    return built


# ---------------------------------------------------------------------------
# Array_Patterns (7.5 to 7.8)
# ---------------------------------------------------------------------------

PATTERN_KIND: Final = "array_pattern"
TECHNIQUE: Final = "structure.array_grammar"
PLAIN: Final = "plain_array"
GRAMMAR: Final = "grammar"
ANNOTATION: Final = "x-array-pattern"

TUPLE_FORM, REPEAT, GROUP, CHOICE = "tuple", "repeat", "group", "choice"
_FORMS: Final = (TUPLE_FORM, REPEAT, GROUP, CHOICE)
VARIANT_MARK: Final = "#"
REST_VARIANT: Final = "rest"

Kinds = tuple[str, ...]


def kind_name(kind: int, variant: int | None = None) -> str:
    """The name of an element kind: the JSON type, and for an object of a Variant its index after ``#``."""
    name = JType(kind).name.lower()
    if variant is None:
        return name
    return f"{name}{VARIANT_MARK}{variant if variant >= 0 else REST_VARIANT}"


def json_type(kind: str) -> str:
    """The JSON type of a kind."""
    return kind.partition(VARIANT_MARK)[0]


@dataclass(frozen=True)
class ArrayPattern:
    """An ordered pattern over element kinds (see the module docstring)."""

    form: str
    prefix: Kinds = ()
    body: Kinds = ()
    """The repeated kind of a repeat, the kinds of a group in order, the kinds of a choice in code-point order."""
    at_least_once: bool = False
    """A repeat whose kind every array holds at least once past the prefix: ``K+``."""

    def __post_init__(self) -> None:
        ok = {
            TUPLE_FORM: not self.body and not self.at_least_once,
            REPEAT: len(self.body) == 1 and (not self.prefix or self.prefix[-1] != self.body[0]),
            GROUP: len(self.body) >= 2 and len(set(self.body)) >= 2 and not self.prefix and not self.at_least_once,  # noqa: PLR2004
            CHOICE: len(self.body) >= 2 and list(self.body) == sorted(set(self.body)) and not self.prefix and not self.at_least_once,  # noqa: PLR2004
        }.get(self.form)
        if not ok:
            raise ValueError(f"not an Array_Pattern: {self.form!r} with the prefix {self.prefix!r} and the body {self.body!r}")

    @property
    def text(self) -> str:
        """The canonical text form."""
        if self.form == TUPLE_FORM:
            return " ".join(self.prefix) or "()"
        if self.form == REPEAT:
            return " ".join((*self.prefix, self.body[0] + ("+" if self.at_least_once else "*")))
        return "(" + (" " if self.form == GROUP else "|").join(self.body) + ")*"

    @property
    def order(self) -> tuple[int, str]:
        """The canonical order: the form, then the text."""
        return (_FORMS.index(self.form), self.text)

    @property
    def kinds(self) -> Kinds:
        """Every element kind of the pattern, in code-point order."""
        return tuple(sorted({*self.prefix, *self.body}))

    def annotation(self) -> dict[str, Any]:
        """The value of ``x-array-pattern``: the text form, every element kind, the prefix, and the repetition."""
        held: dict[str, Any] = {"pattern": self.text, "form": self.form, "kinds": list(self.kinds), "prefix": list(self.prefix)}
        if self.form != TUPLE_FORM:
            held["repeat"] = {"kinds": list(self.body), "min": 1 if self.at_least_once else 0}
        return held

    @classmethod
    def from_annotation(cls, held: Mapping[str, Any]) -> ArrayPattern:
        """The pattern an ``x-array-pattern`` value holds."""
        repeat = held.get("repeat") or {}
        return cls(held["form"], tuple(held["prefix"]), tuple(repeat.get("kinds", ())), repeat.get("min", 0) == 1)


def matches(pattern: ArrayPattern, kinds: Sequence[str]) -> bool:
    """Whether a kind sequence matches the pattern. Total on every form."""
    sequence = tuple(kinds)
    if pattern.form == TUPLE_FORM:
        return sequence == pattern.prefix
    if pattern.form == REPEAT:
        prefix, rest = sequence[: len(pattern.prefix)], sequence[len(pattern.prefix) :]
        return prefix == pattern.prefix and all(kind == pattern.body[0] for kind in rest) and (len(rest) >= 1 or not pattern.at_least_once)
    if pattern.form == GROUP:
        period = len(pattern.body)
        return len(sequence) % period == 0 and sequence == pattern.body * (len(sequence) // period)
    return all(kind in pattern.body for kind in sequence)


def _common_prefix(sequences: Sequence[Kinds]) -> Kinds:
    first = sequences[0]
    length = 0
    while length < len(first) and all(len(one) > length and one[length] == first[length] for one in sequences):
        length += 1
    return first[:length]


def candidate_patterns(sequences: Collection[Kinds]) -> list[ArrayPattern]:
    """The candidate Array_Patterns of the kind sequences of a Path, each matching every one, in canonical order."""
    distinct = sorted(set(sequences))
    kinds = sorted({kind for one in distinct for kind in one})
    if not kinds:
        return []
    found: set[ArrayPattern] = set()
    if len(distinct) == 1:
        found.add(ArrayPattern(TUPLE_FORM, distinct[0]))
    common = _common_prefix(distinct)
    after = {kind for one in distinct for kind in one[len(common) :]}
    if len(after) <= 1:
        kind = next(iter(after)) if after else common[-1]
        prefix = common
        while prefix and prefix[-1] == kind:
            prefix = prefix[:-1]
        found.add(ArrayPattern(REPEAT, prefix, (kind,), all(len(one) > len(prefix) for one in distinct)))
    if len(kinds) >= 2:  # noqa: PLR2004
        found.add(ArrayPattern(CHOICE, body=tuple(kinds)))
        shortest = min((one for one in distinct if one), key=len)
        for period in range(2, len(shortest) + 1):
            group = shortest[:period]
            if len(set(group)) >= 2 and distinct != [group] and all(len(one) % period == 0 and one == group * (len(one) // period) for one in distinct):  # noqa: PLR2004
                found.add(ArrayPattern(GROUP, body=group))
                break
    return sorted((one for one in found if all(matches(one, sequence) for sequence in distinct)), key=lambda one: one.order)


def pattern_score(pattern: ArrayPattern, sequences: Mapping[Kinds, int], scorer: MDLScorer | None = None) -> Score:
    """The description length of the arrays' kind sequences under a pattern that matches them.

    ``sequences`` gives each distinct sequence with the number of arrays that have it. The model bits are the size
    of the grammar; the data bits code, for each array, how often the repeated part occurs, and for a choice the
    kind of each element.
    """
    coded = []
    for sequence, count in sorted(sequences.items()):
        if pattern.form == TUPLE_FORM:
            coded.append((count, None, 0, 1))
        elif pattern.form == REPEAT:
            coded.append((count, len(sequence) - len(pattern.prefix) - (1 if pattern.at_least_once else 0), 0, 1))
        elif pattern.form == GROUP:
            coded.append((count, len(sequence) // len(pattern.body), 0, 1))
        else:
            coded.append((count, len(sequence), len(sequence), len(pattern.body)))
    return (scorer or MDLScorer()).array_pattern(pattern.annotation(), coded)


@dataclass(frozen=True)
class PatternSelection:
    """The Array_Pattern of a Path, and every candidate with its description length, in canonical order."""

    pattern: ArrayPattern
    candidates: tuple[tuple[ArrayPattern, Score], ...]
    sequences: Mapping[Kinds, int]

    def report(self) -> list[dict[str, Any]]:
        return [
            {"pattern": one.text, "form": one.form, "description_length": score.total, "model_bits": score.model_bits, "data_bits": score.data_bits}
            for one, score in self.candidates
        ]  # fmt: skip


def kind_sequences(arrays: View, variants: Sequence[View] = ()) -> Counter[Kinds]:
    """The kind sequence of each array of the view, over its non-flagged elements in order; how many arrays have each.

    ``variants`` are the views of the object elements by Variant, when the element Path has two or more.
    """
    found: Counter[Kinds] = Counter()
    counted = 0
    told = len(variants) > 1
    for part in arrays.elements().parts:
        column = arrays.store.column(part.column)
        rows = part.rows
        parent, position, kinds = column.parent[rows].astype(np.int64), column.pos[rows].astype(np.int64), column.jtype[rows].astype(np.int64)
        variant = np.full(len(rows), -1, dtype=np.int64)
        if told:
            for index, held in enumerate(variants):
                for other in held.parts:
                    if other.column == part.column:
                        variant[np.isin(rows, other.rows)] = index
        order = np.lexsort((position, parent))
        parent, kinds, variant = parent[order], kinds[order], variant[order]
        names = [kind_name(kind, at if told and kind == int(JType.OBJECT) else None) for kind, at in zip(kinds.tolist(), variant.tolist(), strict=True)]
        bounds = [0, *(np.flatnonzero(np.diff(parent)) + 1).tolist(), len(names)] if names else [0]
        for start, stop in zip(bounds, bounds[1:], strict=False):
            found[tuple(names[start:stop])] += 1
            counted += 1
    if len(arrays) > counted:
        found[()] += len(arrays) - counted  # the empty arrays, and those whose elements are all flagged
    return found


def select_pattern(sequences: Mapping[Kinds, int], scorer: MDLScorer | None = None) -> PatternSelection | None:
    """The candidate with the lowest description length, ties by the canonical order; ``None`` without an element."""
    scored = [(one, pattern_score(one, sequences, scorer)) for one in candidate_patterns(list(sequences))]
    if not scored:
        return None
    pattern, _ = min(scored, key=lambda held: (held[1].total, held[0].order))
    return PatternSelection(pattern, tuple(scored), dict(sequences))


def array_pattern(view: View, ctx: InferenceContext, variants: Sequence[View] = ()) -> ArrayPattern | None:
    """The Array_Pattern of the arrays of a view (7.5); ``None`` when no non-flagged element is there."""
    found = select_pattern(kind_sequences(view.of_type(JType.ARRAY), variants), getattr(ctx, "scorer", None))
    return None if found is None else found.pattern


NOT_A_REPEAT: Final = "the pattern is not a fixed prefix followed by one repeated kind"
INTEGER_AND_NUMBER: Final = "the kinds integer and number are not told apart by their subschemas"
PREFIX_HOLDS_TYPE: Final = "a prefix position holds a kind of the JSON type that contains would name"
NOT_DISJOINT: Final = "the Kernel's disjointness check does not accept the subschemas of two object kinds"
FLAGGED_ELEMENT: Final = "an array holds a flagged element"
IN_A_DEFINITION: Final = "the Path is inside the body of a recursive definition"
FLAGGED_MEANWHILE: Final = "an element was flagged while the candidate was inferred"
REFUTED: Final = "the candidate rejects an array of the Path"
SAME_SCHEMA: Final = "the pattern is the schema of the Path"


def inexpressible(pattern: ArrayPattern) -> str | None:
    """Why a pattern cannot be written with ``prefixItems``, ``items`` and ``contains``, as far as its kinds say; ``None`` when it can."""
    if pattern.form != REPEAT:
        return NOT_A_REPEAT
    types = {json_type(kind) for kind in pattern.kinds}
    if {"integer", "number"} <= types:
        return INTEGER_AND_NUMBER
    if pattern.at_least_once and any(json_type(kind) == json_type(pattern.body[0]) for kind in pattern.prefix):
        return PREFIX_HOLDS_TYPE
    return None


def _subtree(node: SchemaNode) -> set[int]:
    return {below.nid for _, below in walk(node)}


def _document(node: SchemaNode) -> Any:
    from jsinfer.io.emit import SchemaEmitter  # noqa: PLC0415 - the emitter is no part of the analyzer's imports

    return SchemaEmitter().layout(node)[0]


def _array_part(holder: SchemaNode, **changed: Any) -> SchemaNode:
    """The array keywords of a node, as a node of its own that is scored on the arrays of the Path."""
    kept = {keyword: holder.kw[keyword] for keyword in ("prefixItems", "items", "contains", "minItems", "maxItems") if keyword in holder.kw}
    kept.update(changed)
    return SchemaNode(kw={**typed(JType.ARRAY), **{keyword: value for keyword, value in kept.items() if value is not None}})


def settle_pattern(
    built: Built, arrays: View, outcome: ArrayOutcome, below: Mapping[Slot, Built], ctx: InferenceContext, infer: Callable[[View], Built] | None,
) -> ArrayPattern | None:  # fmt: skip
    """Resolve the ``array_pattern`` Decision_Point of an array Path whose element views are analyzed (7.5 to 7.8).

    ``built`` holds the node of the Path with its slots, ``below`` what the walk inferred for each slot, and
    ``infer`` walks a view (``None`` where no further subschema may be inferred). The selected schema stands at
    the Path afterwards; the pattern selected is returned, ``None`` when the Path resolves nothing.
    """
    arrays = arrays.refreshed()
    elements = arrays.elements()
    slots = [slot for slot in built.slots if slot.keyword in ("items", "prefixItems") and slot in below]
    if len(elements) == 0 or not slots or outcome.decision is None:
        return None
    engine = ctx.engine
    assert engine is not None and ctx.in_effect is not None
    if not ctx.in_effect(TECHNIQUE, PATTERN_KIND)[0]:
        engine.resolve(DecisionPoint(PATTERN_KIND, arrays.path), [], arrays)  # the Fallback_Behavior, which records itself
        return None
    holder = slots[0].parent
    n = len(arrays)
    variants = below[slots[0]].variants if outcome.kind == LIST else ()
    selection = select_pattern(kind_sequences(arrays, variants), ctx.scorer)
    assert selection is not None  # an element is there
    pattern = selection.pattern
    why = inexpressible(pattern)
    details: dict[str, Any] = {"pattern": pattern.text, "patterns": selection.report(), "arrays": n, "judgment": outcome.kind}
    by_position = {slot.item: slot for slot in slots if slot.keyword == "prefixItems"}
    prefix = len(pattern.prefix)
    # The pattern is already what the schema of the Path says: one kind at a List, or the one sequence of a Tuple.
    same = (why is None and outcome.kind == LIST and prefix == 0 and not pattern.at_least_once) or (pattern.form == TUPLE_FORM and outcome.kind == TUPLE)
    if same:
        why = None
    unbuilt = None
    if why is None and not same:
        if int(arrays.array("size").sum()) != len(elements):
            unbuilt = FLAGGED_ELEMENT
        elif infer is None:
            unbuilt = IN_A_DEFINITION

    candidate: SchemaNode | None = None
    walked: list[Built] = []
    reused: list[Slot] = []
    contains: SchemaNode | None = None
    first = last = ctx.report.mark()
    if why is None and not same and unbuilt is None:
        assert infer is not None
        nodes: list[SchemaNode] = []
        for position in range(prefix):
            if position in by_position:
                reused.append(by_position[position])
                nodes.append(by_position[position].held())
            else:
                walked.append(infer(arrays.elements(position)))
                nodes.append(walked[-1].node)
        if outcome.kind == LIST and prefix == 0:
            reused.append(slots[0])
            items = slots[0].held()
        else:
            walked.append(infer(elements.subset(elements.array("pos") >= prefix) if prefix else elements))
            items = walked[-1].node
        last = ctx.report.mark()
        if len(arrays.refreshed().elements()) != len(elements):
            unbuilt = FLAGGED_MEANWHILE
        else:
            objects: dict[str, SchemaNode] = {}
            for kind, node in zip((*pattern.prefix, pattern.body[0]), (*nodes, items), strict=True):
                if VARIANT_MARK in kind:
                    objects.setdefault(kind, node)
            if len(objects) > 1:
                from jsinfer.io.emit import branch_keyword  # noqa: PLC0415

                if branch_keyword(list(objects.values())) != "oneOf":
                    why = NOT_DISJOINT
            if why is None:
                contains = SchemaNode(kw={"type": json_type(pattern.body[0])}) if pattern.at_least_once else None
                candidate = _array_part(holder, prefixItems=nodes or None, items=items, contains=contains)
                compiled = ctx.validator.compile(_document(candidate))
                refuted = sum(not ctx.validator.is_valid(compiled, value) for value in values_of(arrays))
                if refuted:
                    details["refuted"] = {"reason": REFUTED, "arrays": refuted}
                    candidate = None
    if why is not None:
        details["not_expressible"] = why
    elif same:
        details["candidate"] = SAME_SCHEMA
    elif unbuilt is not None:
        details["not_built"] = unbuilt

    plain = _array_part(holder)
    offered = [Candidate(None, (0,), plain, PLAIN)]
    if candidate is not None:
        offered.append(Candidate(TECHNIQUE, (1,), candidate, GRAMMAR))
    decision = engine.resolve(DecisionPoint(PATTERN_KIND, arrays.path, details), offered, arrays)
    lengths = dict(decision.cutoff.scores) if decision.cutoff is not None and decision.cutoff.scores else {}

    if decision.outcome != GRAMMAR or candidate is None:
        ctx.report.forget_between(first, last)  # what the walks of a candidate that is not emitted recorded
        if candidate is not None:
            rejected = {"pattern": pattern.text, "rejected": {"outcome": GRAMMAR, "schema": _document(candidate), "description_length": lengths.get(GRAMMAR)}}
            for keyword in ("prefixItems", "items"):
                at = ConstraintId(holder.nid, keyword)
                if at in built.records:
                    built.records[at] = replace(built.records[at], details={**built.records[at].details, PATTERN_KIND: rejected})
        if why is not None:
            holder.kw[ANNOTATION] = pattern.annotation()
            built.record(holder, ANNOTATION, decision.template.record(Support(n, n), details={"pattern": pattern.text, "not_expressible": why}))
        return pattern

    # The candidate is the schema of the Path: what the walk inferred for the positions it does not use is dropped.
    rejected = {"outcome": PLAIN, "schema": _document(plain), "description_length": lengths.get(PLAIN)}
    for slot in slots:
        if slot in reused:
            continue
        dropped = below[slot]
        gone = _subtree(dropped.node)
        for at in [at for at in built.records if at.nid in gone]:
            del built.records[at]
        for nid in gone:
            built.analyzed.pop(nid, None)
        built.definitions[:] = [one for one in built.definitions if all(one is not other for other in dropped.definitions)]
        if dropped.entries is not None:
            ctx.report.forget_between(*dropped.entries)
    for inferred in walked:
        built.records.update(inferred.records)
        built.analyzed.update(inferred.analyzed)
        built.definitions.extend(inferred.definitions)
    for keyword in ("prefixItems", "items", "contains"):
        holder.kw.pop(keyword, None)
        built.records.pop(ConstraintId(holder.nid, keyword), None)
        if keyword in candidate.kw:
            holder.kw[keyword] = candidate.kw[keyword]
            built.record(holder, keyword, decision.template.record(Support(n, n), details={"pattern": pattern.text, "judgment": outcome.kind, "rejected": rejected}))
    if contains is not None:
        built.record(contains, "type", type_record(n, {PATTERN_KIND: pattern.text}))
    return pattern
