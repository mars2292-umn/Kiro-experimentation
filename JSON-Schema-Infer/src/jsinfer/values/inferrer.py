"""The Value_Inferrer (Requirements 13 to 16): what the scalars of a Path are constrained to.

``ValueInferrer.infer_scalar`` runs, in this order:

1. the ``type`` Baseline_Rule;
2. the sources of string candidates (Latent_Types and Format detection
   here; the Semantic_Type_Classifier and corpus suggestions register as
   further sources in their own tasks);
3. withholding: a candidate Format or Pattern that rejects a non-flagged
   string under the Validator is left out, and recorded in the report;
4. selection: the surviving candidate with the lowest description length is
   the only Format or Pattern of the Path, the others are the alternatives
   listed in its record;
5. the Closed-or-Open-Enum Judgment_Call. Its open candidate is the Path as
   it would be emitted open: the type, the selected Format or Pattern, and
   the bounds of step 7, which are found for it without being recorded;
6. pattern induction, when the Path has no selected Format or Pattern and is
   not a Closed_Enum: the candidates of ``induction.induce``, the ones
   Document_Support withholds left out, compete in bits with emitting no
   Pattern;
7. bounds, when the Path is not a Closed_Enum: ``minimum`` and ``maximum``
   over the numbers, ``minLength`` and ``maxLength`` over the code-point
   lengths of the strings when no Format was selected.

A string-candidate source is a function ``source(strings, ctx)`` from the
distinct strings of the Path, with their counts, to the candidates it
offers; it is asked only while its Technique is in effect.

``key_constraint`` does steps 2 to 4 and 6 for the keys of a Map Path, with
Format detection as the one source, and gives the Constraint the Map emits
under ``propertyNames``. ``decide_array_bounds`` and ``decide_map_bounds``
decide the size bounds of arrays and Maps for the Structure_Analyzer.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config.resources import PATTERNS_ATTEMPT_BUDGET
from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import ProvenanceRecord, Support, laplace
from jsinfer.core.report import ReportBuilder
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, DecisionEngine, DecisionPoint
from jsinfer.io.validator import CompileError
from jsinfer.decide.support import pattern_support
from jsinfer.values import formats, induction, latent
from jsinfer.values.bounds import BoundDecision, decide_bounds
from jsinfer.values.enums import EnumDecision, decide_enum
from jsinfer.values.patterns import in_fragment
from jsinfer.values.types import scalars_of, type_constraint

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "string_constraint"
REJECTS_STRINGS: Final = induction.REJECTS_STRINGS
NONE: Final = "none"
BY_INDUCTION: Final = "pattern induction"


@dataclass(frozen=True)
class StringCandidate:
    """A Format or Pattern a Technique offers for the strings of a Path."""

    technique: str
    keyword: str  # "format" or "pattern"
    value: str
    details: Mapping[str, Any] = field(default_factory=dict)

    @property
    def label(self) -> str:
        return f"{self.keyword}: {self.value}"


Strings = Mapping[str, int]
"""The distinct strings of a Path with their counts."""

Source = Callable[[Strings, "InferenceContext"], list[StringCandidate]]


def latent_source(strings: Strings, ctx: InferenceContext) -> list[StringCandidate]:
    """The candidate of the Path's Latent_Type, when it has one."""
    found = latent.latent_type(strings, ctx.validator)
    if found is None:
        return []
    keyword, value = latent.constraint_of(found)
    return [StringCandidate(latent.TECHNIQUE, keyword, value, {"latent_type": found})]


def format_source(strings: Strings, ctx: InferenceContext) -> list[StringCandidate]:
    """One candidate for each Format that some string satisfies."""
    masks = formats.format_masks(strings, ctx.validator)
    return [StringCandidate(formats.TECHNIQUE, "format", name) for name in formats.format_candidates(masks)]


SOURCES: list[tuple[str, Source]] = [(latent.TECHNIQUE, latent_source), (formats.TECHNIQUE, format_source)]
"""The sources of string candidates, each with its Technique, in the priority order of the Decision_Point."""

KEY_SOURCES: list[tuple[str, Source]] = [(formats.TECHNIQUE, format_source)]
"""The sources of candidates for the keys of a Map Path."""

Wrap = Callable[[Mapping[str, Any]], SchemaNode]
"""The schema a candidate is scored as, given the keywords of a string Constraint (none for no Constraint)."""


def _string_node(kw: Mapping[str, Any]) -> SchemaNode:
    return SchemaNode(kw={"type": ["string"], **kw})


def _map_node(kw: Mapping[str, Any]) -> SchemaNode:
    """A Map whose keys are under the Constraint: the scorer codes each key under ``propertyNames`` when it is there."""
    names = {"propertyNames": SchemaNode(kw=dict(kw))} if kw else {}
    return SchemaNode(kw={"type": ["object"], "additionalProperties": SchemaNode(), **names})


@dataclass
class ScalarNode:
    """What ``infer_scalar`` found at a Path."""

    node: SchemaNode  # the Constraints on the scalars; `{}` when the view holds no scalar
    records: dict[str, ProvenanceRecord]  # the record of each keyword of `node`
    closed_enum: bool = False  # the walk gives a Closed_Enum a branch of its own beside arrays or objects
    latent_type: str | None = None


def collect_candidates(strings: Strings, ctx: InferenceContext, sources: list[tuple[str, Source]]) -> list[StringCandidate]:
    """The candidates of the sources whose Technique is in effect; a Constraint two of them offer is the first one's."""
    found: dict[tuple[str, str], StringCandidate] = {}
    for technique, source in sources:
        if ctx.in_effect(technique, KIND)[0]:  # type: ignore[misc]
            for candidate in source(strings, ctx):
                found.setdefault((candidate.keyword, candidate.value), candidate)
    return list(found.values())


def rejected_count(candidate: StringCandidate, strings: Strings, ctx: InferenceContext) -> int:
    """How many of the strings (with their counts) the candidate rejects under the Validator, formats asserted.

    A Pattern the Validator cannot compile has no verdict and counts as
    rejecting every string.
    """
    check = ctx.validator.satisfies_format if candidate.keyword == "format" else ctx.validator.matches_pattern
    try:
        return sum(count for text, count in strings.items() if not check(candidate.value, text))
    except CompileError:
        return sum(strings.values())


def select_string_constraint(
    view: View, strings: Strings, ctx: InferenceContext, sources: list[tuple[str, Source]] | None = None, wrap: Wrap = _string_node
) -> tuple[StringCandidate, ProvenanceRecord] | None:
    """Withhold the candidates that reject a string, and select among the rest.

    ``view`` holds the rows the candidates are scored on: the string rows,
    or the objects of a Map Path when the strings are their keys.
    """
    engine = ctx.engine
    assert engine is not None
    sources = SOURCES if sources is None else sources
    survivors: list[StringCandidate] = []
    for candidate in collect_candidates(strings, ctx, sources):
        rejected = rejected_count(candidate, strings, ctx)
        if rejected:
            ctx.report.rejected(
                candidate.keyword, view.path, candidate.value, REJECTS_STRINGS, details={"technique": candidate.technique, "rejected_strings": rejected, **candidate.details}
            )  # fmt: skip
        else:
            survivors.append(candidate)
    if not survivors:
        if not any(ctx.in_effect(technique, KIND)[0] for technique, _ in sources) and sources is not KEY_SOURCES:  # type: ignore[misc]
            engine.resolve(DecisionPoint(KIND, view.path), [], view)  # the Fallback_Behavior: none
        return None
    offered = [Candidate(c.technique, (c.keyword, c.value), wrap({c.keyword: c.value}), c.label) for c in survivors]
    decision = engine.resolve(DecisionPoint(KIND, view.path), offered, view)
    selected = next(c for c in survivors if c.label == decision.outcome)
    details: dict[str, Any] = dict(selected.details)
    if selected.keyword == "pattern" and not in_fragment(selected.value):
        details["pattern_fragment"] = False
    n = sum(strings.values())
    return selected, decision.template.record(Support(n, n), details=details)


def select_induced_pattern(
    view: View, strings: Strings, held: View | Mapping[int, Collection[str]], ctx: InferenceContext, *,
    wrap: Wrap = _string_node, unconstrained: Mapping[str, Any] | None = None, only_step: bool = False,
) -> tuple[StringCandidate, ProvenanceRecord] | None:  # fmt: skip
    """Pattern induction at a Path: induce, check, withhold by Document_Support, and select against no Pattern.

    ``view`` holds the rows the candidates are scored on and ``held`` the
    strings by document (the view of the string rows, or the keys of each
    document). ``unconstrained`` is what the no-Pattern candidate holds
    beside its type: the length bounds the Path would get without a Pattern.

    While ``values.pattern`` is not in effect nothing is induced, and the
    entry of the decision records the Fallback_Behavior with the Technique
    and the reason. With no serving Technique in effect at all, the entry is
    the one of the kind's Fallback_Behavior: the selection of step 4 wrote
    it already, unless this is the ``only_step`` at the Path.
    """
    engine = ctx.engine
    assert engine is not None
    if not ctx.in_effect(induction.TECHNIQUE, KIND)[0]:  # type: ignore[misc]
        serving = ctx.registry.decision_point(KIND).serving
        # With no serving Technique in effect the indicator names the first of them, as at every Decision_Point.
        absent = induction.TECHNIQUE if any(ctx.in_effect(technique, KIND)[0] for technique in serving) else None  # type: ignore[misc]
        if absent is not None or only_step:
            engine.resolve(DecisionPoint(KIND, view.path, {"step": BY_INDUCTION}, absent), [], view)
        return None
    induced_here = induction.induce(strings, ctx, view.path)
    withheld = pattern_support(held, induced_here.candidates, ctx) if induced_here.candidates else {}
    offered = [Candidate(None, (0,), wrap(dict(unconstrained or {})), NONE)]
    for index, induced in enumerate(induced_here.candidates):
        candidate = StringCandidate(induction.TECHNIQUE, "pattern", induced.pattern)
        offered.append(Candidate(induction.TECHNIQUE, (1, index), wrap({"pattern": induced.pattern}), candidate.label, withheld=withheld[induced.pattern]))
    budget = int(ctx.resources.value(PATTERNS_ATTEMPT_BUDGET))
    decision = engine.resolve(DecisionPoint(KIND, view.path, {"step": BY_INDUCTION, **induced_here.details(budget)}), offered, view)
    if decision.selected is None or decision.outcome == NONE:
        return None
    selected = induced_here.candidates[offered.index(decision.selected) - 1]
    n = sum(strings.values())
    details = {"pattern_fragment": True, "rung": selected.rung.to_json(), "sub_patterns": selected.alternatives}
    return StringCandidate(induction.TECHNIQUE, "pattern", selected.pattern, details), decision.template.record(Support(n, n), sample=induced_here.sample, details=details)


def _apply(bound: BoundDecision, kw: dict[str, Any], records: dict[str, ProvenanceRecord]) -> None:
    if bound.limit is not None and bound.record is not None:
        kw[bound.keyword], records[bound.keyword] = bound.limit, bound.record


def _unrecorded(ctx: InferenceContext) -> InferenceContext:
    """The same context writing to a report of its own, for a decision that is tried and not kept."""
    shadow = replace(ctx, report=ReportBuilder())
    shadow.engine = DecisionEngine(shadow)
    return shadow


def _strings(view: View) -> dict[str, int]:
    ids, counts = np.unique(view.array("value"), return_counts=True)
    return {view.store.values[value_id]: count for value_id, count in zip(ids.tolist(), counts.tolist(), strict=True)}


class ValueInferrer:
    """Infers the Constraints of scalar values, and the size bounds of arrays and Maps."""

    def infer_scalar(self, view: View, ctx: InferenceContext) -> ScalarNode:
        """The Constraints on the scalar rows of ``view``."""
        scalars = scalars_of(view)
        typed = type_constraint(scalars)
        if typed is None:
            return ScalarNode(SchemaNode(), {})
        kw: dict[str, Any] = {"type": typed[0]}
        records: dict[str, ProvenanceRecord] = {"type": typed[1]}

        string_rows = scalars.of_type(JType.STRING)
        strings = _strings(string_rows)
        latent_type: str | None = None
        selected: StringCandidate | None = None
        shared: dict[str, Any] = {}
        if strings:
            n = len(string_rows)
            if ctx.in_effect(latent.TECHNIQUE, KIND)[0]:  # type: ignore[misc]
                latent_type = latent.latent_type(strings, ctx.validator)
            if latent_type is not None:
                kw[latent.ANNOTATION] = latent_type
                records[latent.ANNOTATION] = ProvenanceRecord(latent.TECHNIQUE, Support(n, n), laplace(n, n))
            chosen = select_string_constraint(string_rows, strings, ctx)
            if chosen is not None:
                selected = chosen[0]
                kw[selected.keyword], records[selected.keyword] = selected.value, chosen[1]
                shared[selected.keyword] = selected.value

        numbers = scalars.subset(np.isin(scalars.array("jtype"), (int(JType.INTEGER), int(JType.NUMBER))))

        def bounds(within: InferenceContext) -> list[BoundDecision]:
            """The bounds of the Path when it is not a Closed_Enum, decided and recorded in ``within``."""
            found: list[BoundDecision] = []
            if len(numbers):
                quantities = [view.store.values[value_id] for value_id in numbers.array("value").tolist()]
                found += decide_bounds(quantities, numbers.array("doc").tolist(), "number", within, path=view.path)
            if strings and not (selected is not None and selected.keyword == "format"):
                # Under a Pattern of the fragment the strings are coded by their decomposition, not by their length.
                coded = not (selected is not None and in_fragment(selected.value))
                lengths = string_rows.array("size").tolist()
                found += decide_bounds(lengths, string_rows.array("doc").tolist(), "length", within, path=view.path, coded=coded)
            return found

        def open_bounds() -> dict[str, Any]:
            # What the open Path would hold, found without recording: a Closed_Enum decides no bound.
            return {bound.keyword: bound.limit for bound in bounds(_unrecorded(ctx)) if bound.limit is not None}

        enum: EnumDecision = decide_enum(scalars, typed[0], ctx, shared=shared, open_bounds=open_bounds)
        if enum.closed and enum.keyword is not None and enum.record is not None:
            kw[enum.keyword], records[enum.keyword] = enum.value, enum.record
        else:
            if strings and selected is None:
                lengths = {keyword: limit for keyword, limit in open_bounds().items() if keyword in ("minLength", "maxLength")}
                chosen = select_induced_pattern(string_rows, strings, string_rows, ctx, unconstrained=lengths)
                if chosen is not None:
                    selected = chosen[0]
                    kw[selected.keyword], records[selected.keyword] = selected.value, chosen[1]
            for bound in bounds(ctx):
                _apply(bound, kw, records)
        return ScalarNode(SchemaNode(kw=kw), records, enum.closed, latent_type)

    def key_constraint(self, view: View, ctx: InferenceContext) -> tuple[StringCandidate, ProvenanceRecord] | None:
        """The Format or Pattern of the keys of the non-flagged objects of a Map Path, with its record, or ``None``.

        ``view`` holds the objects. A key Format is found as for values
        while ``values.format`` is enabled; without one, and while
        ``values.pattern`` is enabled, a Pattern is induced from the keys.
        Every key of every object satisfies what is returned under the
        Validator. The Support of the record counts the keys.
        """
        objects = view.of_type(JType.OBJECT)
        members = objects.child_map()
        ids, counts = np.unique(members.array("key"), return_counts=True)
        keys = {view.store.keys[key_id]: count for key_id, count in zip(ids.tolist(), counts.tolist(), strict=True)}
        if not keys:
            return None
        chosen = select_string_constraint(objects, keys, ctx, KEY_SOURCES, _map_node)
        if chosen is not None:
            return chosen
        held: dict[int, set[str]] = {}
        for doc, key_id in zip(members.array("doc").tolist(), members.array("key").tolist(), strict=True):
            held.setdefault(doc, set()).add(view.store.keys[key_id])
        return select_induced_pattern(objects, keys, held, ctx, wrap=_map_node, only_step=True)

    @staticmethod
    def _sizes(view: View, kind: JType, family: str, ctx: InferenceContext) -> tuple[BoundDecision, BoundDecision]:
        rows = view.of_type(kind)
        return decide_bounds(rows.array("size").tolist(), rows.array("doc").tolist(), family, ctx, path=view.path)

    def decide_array_bounds(self, view: View, ctx: InferenceContext) -> tuple[BoundDecision, BoundDecision]:
        """``minItems`` and ``maxItems`` over the element counts of the arrays in the view."""
        return self._sizes(view, JType.ARRAY, "items", ctx)

    def decide_map_bounds(self, view: View, ctx: InferenceContext) -> tuple[BoundDecision, BoundDecision]:
        """``minProperties`` and ``maxProperties`` over the key counts of the objects of a Map Path."""
        return self._sizes(view, JType.OBJECT, "properties", ctx)
