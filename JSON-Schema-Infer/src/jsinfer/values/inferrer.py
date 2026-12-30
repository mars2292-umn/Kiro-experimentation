"""The Value_Inferrer (Requirements 13 to 16): what the scalars of a Path are constrained to.

``ValueInferrer.infer_scalar`` runs, in this order:

1. the ``type`` Baseline_Rule;
2. the sources of string candidates: Latent_Types, Format detection, the
   Semantic_Type_Classifier (``semantic_source``: the Format or Pattern of
   the semantic type it predicts, when the calibrated probability is at
   least ``semantic.min_probability``; a prediction that gives no candidate
   is listed in the report with its probability, 13.7), then the accepted
   ``format`` and ``pattern`` suggestions of the Corpus_Advisor;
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
   lengths of the strings when no Format was selected;
8. the other accepted suggestions of the Corpus_Advisor (24.5, 24.7): each
   is resolved at the ``suggestion`` Decision_Point, against the Constraint
   of the same keyword when the steps above gave the Path one.

The Corpus_Advisor is asked once, before step 2, for the suggestions the
values of the view accept; a Path that ends in no object-key step has none.
Where a suggestion took part in the selection of step 4, every candidate
that was not selected is also listed as rejected in the report.

A string-candidate source is a function ``source(strings, ctx)`` from the
distinct strings of the Path, with their counts, to the candidates it
offers; it is asked only while its Technique is in effect.

Exceptions (17.2), while MDL exception encoding is in effect and the view is
of one column (``robust.outliers.exceptions_offered``):

- ``decide_type_exception``, which the walk calls before anything else is
  decided at a Path that holds two or more kinds of value: for each kind
  held by few enough of the values (``exceptions.max_share``), the candidate that flags the
  values of the kind competes with widening, both scored as Naive_Merge
  schemas. Integers and numbers are one kind here: an integer is a number,
  and their mix is no anomaly;
- in step 3, a candidate that rejects few enough of the strings is not
  left out: it is offered as a candidate that rejects those rows, beside
  the ones that reject nothing, or beside no Constraint when there are none;
- in step 7, the candidate of ``bounds`` that sets the most extreme number
  aside.

The rows of a selected candidate become Flagged_Items at once
(``robust.outliers.flag_rows``), and what is decided after it at the Path
is decided without them. ``ScalarNode.flagged`` tells the walk that its
view has lost rows.

``key_constraint`` does steps 2 to 4 and 6 for the keys of a Map Path, with
Format detection as the one source, and gives the Constraint the Map emits
under ``propertyNames``. ``decide_array_bounds`` and ``decide_map_bounds``
decide the size bounds of arrays and Maps for the Structure_Analyzer.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config.resources import PATTERNS_ATTEMPT_BUDGET
from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.paths import Path, render
from jsinfer.core.provenance import ProvenanceRecord, Support, laplace
from jsinfer.core.report import ReportBuilder
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import View
from jsinfer.corpus.advisor import STRING_KEYWORDS, CorpusAdvisor, Offer
from jsinfer.decide.engine import Candidate, DecisionEngine, DecisionPoint
from jsinfer.io.validator import CompileError
from jsinfer.decide.support import pattern_support
from jsinfer.robust.outliers import EXCEPTION_KIND, EXCEPTIONS, WIDEN, exceptions_fallback, exceptions_offered, few, flag_rows
from jsinfer.values import formats, induction, latent, semantic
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
    confidence: float | None = None  # of a suggestion or of a predicted semantic type: the Confidence its record keeps
    suggested: bool = False  # by the Corpus_Advisor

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


def semantic_source(path: Path) -> Source:
    """The source of the Semantic_Type_Classifier at a Path (13.5, 13.7).

    It offers the Format or Pattern that the classifier maps the predicted semantic type to, with the calibrated
    probability as its Confidence, when that probability is at least ``semantic.min_probability``. A prediction
    that maps to nothing, or whose probability is below the threshold, gives no candidate and is listed in the
    report with its probability.
    """

    def offered(strings: Strings, ctx: InferenceContext) -> list[StringCandidate]:
        classifier = semantic.classifier_of(ctx)
        least = float(ctx.thresholds.read(semantic.MIN_PROBABILITY))
        predicted, probability = classifier.predict_strings(strings, *semantic.names_of(path), render(path))
        mapped = classifier.constraint(predicted)
        if mapped is None or probability < least:
            reason = semantic.NO_CONSTRAINT if mapped is None else semantic.BELOW_THRESHOLD
            ctx.report.rejected(semantic.REPORT_KIND, path, predicted, reason, details={"technique": semantic.TECHNIQUE, "probability": probability, "threshold": least})
            return []
        return [StringCandidate(semantic.TECHNIQUE, *mapped, {"semantic_type": predicted, "probability": probability}, confidence=probability)]

    return offered


SOURCES: list[tuple[str, Source]] = [(latent.TECHNIQUE, latent_source), (formats.TECHNIQUE, format_source)]
"""The sources of string candidates that need no Path, each with its Technique, in the priority order of the Decision_Point."""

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
    flagged: bool = False  # rows of the view became Flagged_Items on the way


TYPE_STEP: Final = "type"
_KIND_OF: Final = np.array([int(JType.NUMBER) if kind is JType.INTEGER else int(kind) for kind in JType], dtype=np.int64)
"""By JType, the kind of value the type step tells apart: an integer is a number."""


def decide_type_exception(view: View, ctx: InferenceContext) -> View:
    """Flag-or-widen for the kinds of value at a Path (17.2); returns the view without the rows it flagged.

    Nothing is decided at a Path of one kind, and nothing when no kind is held by few enough of the values.
    While the Technique is not in effect the Fallback_Behavior, widen, is recorded where it would have decided.
    """
    from jsinfer.pipeline.naive_merge import naive_node  # the pipeline package imports this module

    kinds = _KIND_OF[view.array("jtype").astype(np.int64)]
    present, counts = np.unique(kinds, return_counts=True)
    if len(present) < 2:  # noqa: PLR2004
        return view
    if not exceptions_offered(view, ctx):
        exceptions_fallback(view, ctx, TYPE_STEP)
        return view
    rare = [(int(kind), int(count)) for kind, count in zip(present.tolist(), counts.tolist(), strict=True) if few(int(count), len(kinds), ctx)]
    if not rare:
        return view
    engine = ctx.engine
    assert engine is not None
    names = {kind: type_names([JType(kind)])[0] for kind in present.tolist()}
    candidates = [Candidate(EXCEPTIONS, (0,), naive_node(view), WIDEN)]
    for kind, _ in rare:
        candidates.append(Candidate(EXCEPTIONS, (1, kind), naive_node(view.subset(kinds != kind)), f"flag: {names[kind]}", rejects=np.flatnonzero(kinds == kind)))
    held = {names[kind]: int(count) for kind, count in zip(present.tolist(), counts.tolist(), strict=True)}
    decision = engine.resolve(DecisionPoint(EXCEPTION_KIND, view.path, {"step": TYPE_STEP, "values": held}), candidates, view)
    if len(decision.rejects):
        return flag_rows(view, decision.rejects, ctx, decision, loosened=["type"])
    return view


def suggestion_source(offers: Sequence[Offer]) -> list[tuple[str, Source]]:
    """The accepted Format and Pattern suggestions of a Path as sources of string candidates, one per suggesting Technique."""
    by_technique: dict[str, list[StringCandidate]] = {}
    for offer in offers:
        if offer.keyword in STRING_KEYWORDS:
            held = StringCandidate(offer.technique, offer.keyword, offer.value, confidence=offer.confidence, suggested=True)
            by_technique.setdefault(offer.technique, []).append(held)
    return [(technique, lambda strings, ctx, held=held: list(held)) for technique, held in by_technique.items()]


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


def _failing_rows(candidate: StringCandidate, view: View, ctx: InferenceContext) -> np.ndarray:
    """The positions of the string rows of ``view`` that the candidate rejects."""
    check = ctx.validator.satisfies_format if candidate.keyword == "format" else ctx.validator.matches_pattern
    ids = view.array("value")
    failing = [value_id for value_id in np.unique(ids).tolist() if not check(candidate.value, view.store.values[value_id])]
    return np.flatnonzero(np.isin(ids, failing))


def select_string_constraint(
    view: View, strings: Strings, ctx: InferenceContext, sources: list[tuple[str, Source]] | None = None, wrap: Wrap = _string_node
) -> tuple[StringCandidate, ProvenanceRecord] | None:
    """Withhold the candidates that reject a string, and select among the rest.

    ``view`` holds the rows the candidates are scored on: the string rows,
    or the objects of a Map Path when the strings are their keys.
    """
    return _select_string(view, strings, ctx, SOURCES if sources is None else sources, wrap, exceptions=False)[0]


def _select_string(
    view: View, strings: Strings, ctx: InferenceContext, sources: list[tuple[str, Source]], wrap: Wrap, *, exceptions: bool
) -> tuple[tuple[StringCandidate, ProvenanceRecord] | None, View]:
    """Steps 3 and 4, and the view the selection leaves: without the rows a selected candidate rejects.

    With ``exceptions``, ``view`` holds the string rows themselves, and a candidate that rejects few enough
    of them is offered as rejecting them (17.2).
    """
    engine = ctx.engine
    assert engine is not None
    survivors: list[StringCandidate] = []
    failing: list[tuple[StringCandidate, int]] = []
    for candidate in collect_candidates(strings, ctx, sources):
        rejected = rejected_count(candidate, strings, ctx)
        if rejected:
            failing.append((candidate, rejected))
        else:
            survivors.append(candidate)
    n = sum(strings.values())
    bearing = [candidate for candidate, rejected in failing if exceptions and few(rejected, n, ctx)]

    def left_out(selected: StringCandidate | None) -> None:
        for candidate, rejected in failing:
            if candidate is not selected:
                ctx.report.rejected(
                    candidate.keyword, view.path, candidate.value, REJECTS_STRINGS, details={"technique": candidate.technique, "rejected_strings": rejected, **candidate.details}
                )  # fmt: skip

    if not survivors and not bearing:
        left_out(None)
        if not any(ctx.in_effect(technique, KIND)[0] for technique, _ in sources) and sources is not KEY_SOURCES:  # type: ignore[misc]
            engine.resolve(DecisionPoint(KIND, view.path), [], view)  # the Fallback_Behavior: none
        return None, view
    offered = [Candidate(c.technique, (c.keyword, c.value), wrap({c.keyword: c.value}), c.label) for c in survivors]
    offered += [Candidate(c.technique, (c.keyword, c.value), wrap({c.keyword: c.value}), c.label, rejects=_failing_rows(c, view, ctx)) for c in bearing]
    if not survivors:
        offered.insert(0, Candidate(None, (), wrap({}), NONE))  # what the rejecting candidates compete with: no Constraint
    decision = engine.resolve(DecisionPoint(KIND, view.path), offered, view)
    selected = next((c for c in [*survivors, *bearing] if c.label == decision.outcome), None)
    left_out(selected)
    if any(c.suggested for c in survivors):
        # A suggestion was an alternative here: what was not selected is listed as rejected (24.7).
        for c in [*survivors, *bearing]:
            if c is not selected:
                CorpusAdvisor.not_selected(view.path, c.keyword, c.value, c.technique, c.confidence, ctx)
    if selected is None:
        return None, view
    if len(decision.rejects):
        view = flag_rows(view, decision.rejects, ctx, decision, loosened=[selected.keyword])
        n = len(view)
    details: dict[str, Any] = dict(selected.details)
    if selected.keyword == "pattern" and not in_fragment(selected.value):
        details["pattern_fragment"] = False
    record = decision.template.record(Support(n, n), details=details)
    if selected.confidence is not None:
        record = replace(record, confidence=selected.confidence)
    return (selected, record), view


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


def unrecorded(ctx: InferenceContext) -> InferenceContext:
    """The same context writing to a report of its own, for a decision that is tried and not kept.

    No candidate that rejects rows is built in it. It shares the run's ``FlagSet``, so a row flagged here
    would stay a Flagged_Item of the run while its report entry went to the report that is thrown away (17.5).
    """
    shadow = replace(ctx, report=ReportBuilder(), exceptions_off=True)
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

        exceptions = exceptions_offered(view, ctx)
        flagged = False
        offers = ctx.advisor.accepted(view, ctx) if ctx.advisor is not None else []
        string_rows = scalars.of_type(JType.STRING)
        strings = _strings(string_rows)
        latent_type: str | None = None
        selected: StringCandidate | None = None
        shared: dict[str, Any] = {}
        if strings:
            sources = [*SOURCES, (semantic.TECHNIQUE, semantic_source(view.path)), *suggestion_source(offers)]
            chosen, kept = _select_string(string_rows, strings, ctx, sources, _string_node, exceptions=exceptions)
            if kept is not string_rows:
                # The selected Format or Pattern set strings aside: what follows is decided without them.
                flagged, string_rows, scalars = True, kept, scalars.refreshed()
                strings = _strings(string_rows)
            n = len(string_rows)
            if ctx.in_effect(latent.TECHNIQUE, KIND)[0]:  # type: ignore[misc]
                latent_type = latent.latent_type(strings, ctx.validator)
            if latent_type is not None:
                kw[latent.ANNOTATION] = latent_type
                records[latent.ANNOTATION] = ProvenanceRecord(latent.TECHNIQUE, Support(n, n), laplace(n, n))
            if chosen is not None:
                selected = chosen[0]
                kw[selected.keyword], records[selected.keyword] = selected.value, chosen[1]
                shared[selected.keyword] = selected.value

        numbers = scalars.subset(np.isin(scalars.array("jtype"), (int(JType.INTEGER), int(JType.NUMBER))))

        def bounds(within: InferenceContext, exceptions: bool = False) -> list[BoundDecision]:
            """The bounds of the Path when it is not a Closed_Enum, decided and recorded in ``within``."""
            found: list[BoundDecision] = []
            if len(numbers):
                quantities = [view.store.values[value_id] for value_id in numbers.array("value").tolist()]
                found += decide_bounds(quantities, numbers.array("doc").tolist(), "number", within, path=view.path, exceptions=exceptions)
            if strings and not (selected is not None and selected.keyword == "format"):
                # Under a Pattern of the fragment the strings are coded by their decomposition, not by their length.
                coded = not (selected is not None and in_fragment(selected.value))
                lengths = string_rows.array("size").tolist()
                found += decide_bounds(lengths, string_rows.array("doc").tolist(), "length", within, path=view.path, coded=coded)
            return found

        def open_bounds() -> dict[str, Any]:
            # What the open Path would hold, found without recording: a Closed_Enum decides no bound.
            return {bound.keyword: bound.limit for bound in bounds(unrecorded(ctx)) if bound.limit is not None}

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
            for bound in bounds(ctx, exceptions):
                if bound.rejected:
                    flag_rows(numbers, bound.rejected, ctx, bound.decision, loosened=[bound.keyword])
                    flagged = True
                _apply(bound, kw, records)
        if offers:
            ctx.advisor.resolve(offers, kw, records, view.refreshed() if flagged else view, ctx)  # type: ignore[union-attr]
        if flagged:
            retyped = type_constraint(scalars.refreshed())
            assert retyped is not None  # a candidate that rejects rows leaves rows
            kw["type"], records["type"] = retyped
        return ScalarNode(SchemaNode(kw=kw), records, enum.closed, latent_type, flagged)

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
