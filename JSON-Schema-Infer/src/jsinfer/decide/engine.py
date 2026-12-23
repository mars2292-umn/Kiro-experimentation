"""The DecisionEngine: how every Decision_Point with candidates is resolved, and what is recorded about it.

``resolve`` applies four steps in order and stops at the first that selects:

1. **Decision_Model.** At a Judgment_Call kind whose ``decide.dm_*``
   Technique is in effect, the calibrated probabilities of the two classes
   decide; equal probabilities are broken by description length.
2. **MDL.** While ``decide.mdl`` is enabled, or always at a kind marked
   ``always_mdl``, the candidate with the lowest description length wins.
   Ties go to the widening candidate, then by the kind's mandated tie rule,
   then to fewer model bits, then by the registry priority of the producing
   Techniques, then by ``order_key``.
3. **Priority.** Otherwise, among the candidates Techniques produced, the
   one of the Technique first in the kind's priority order wins.
4. **Fallback_Behavior.** Otherwise the kind's constant outcome applies.

Before any step, a candidate is left out when its Technique is not in
effect, when it is withheld by Document_Support, or when it would reject
rows while ``robust.mdl_exceptions`` is not enabled. After step 1 or 3 has
selected a widening candidate W, the exception-bearing candidates are
compared with it in bits, and the best of them replaces W only when its
description length is strictly lower.

Candidates
    A candidate names the Technique that produced it, or ``None`` when the
    analyzer itself offers it, as it does the two outcomes of a
    Judgment_Call (Record and Map, closed and open, ...). Such a candidate
    is never dropped for a disabled Technique and takes no part in the
    priority step. ``order_key`` is the documented candidate order: a tuple
    built from the outcome's canonical value, comparable among the
    candidates of one Decision_Point.

What is recorded
    One entry in the report's ``decisions`` (kind, Path, method, every
    candidate with its score, the cut-off, the details), and, in the
    returned ``Decision``, a template of the Provenance_Record for every
    Constraint the selected candidate produces.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from fractions import Fraction
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.determinism import canonical_dumps
from jsinfer.core.jsonvalue import canonical_value
from jsinfer.core.paths import Path
from jsinfer.core.provenance import (
    DECISION_MODEL_COMPARISON,
    MDL_COMPARISON,
    CandidateScore,
    Cutoff,
    FallbackInfo,
    ProvenanceRecord,
    Resolution,
    Support,
    fallback_technique,
    laplace,
    to_json,
)
from jsinfer.core.sampling import SampleInfo
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import View
from jsinfer.decide.context import DISABLED, JUDGMENT_MODEL, MISSING_MODEL, WEAK_SUPERVISION, weak_supervision_on
from jsinfer.learn.bundle import decision_model_artifact
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.mdl.codes import exact
from jsinfer.mdl.scorer import Score
from jsinfer.values import patterns

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

MDL_TECHNIQUE: Final = "decide.mdl"
EXCEPTIONS_TECHNIQUE: Final = "robust.mdl_exceptions"
WITHHELD: Final = "withheld"
_DM_PREFIX: Final = "decide.dm_"


class DecisionError(RuntimeError):
    """The engine was called in a way no caller should call it: an internal error."""


@dataclass(frozen=True)
class DecisionPoint:
    """A place where the Inferrer chooses: its kind, its Path, and what the caller wants in the report entry.

    ``details`` may hold what a tie rule reads: ``extreme``, the observed
    extreme of a ``bound`` Decision_Point. ``absent`` names the serving
    Technique whose step the Decision_Point is, where that Technique is not in
    effect while another serving one is: the Fallback_Behavior's indicator
    then names it, and not the first serving Technique.
    """

    kind: str
    path: Path
    details: Mapping[str, Any] = field(default_factory=dict)
    absent: str | None = None


@dataclass(frozen=True, eq=False)
class Candidate:
    """One outcome offered at a Decision_Point."""

    technique: str | None  # the producing Technique, or None for an outcome the analyzer offers itself
    order_key: tuple[Any, ...]  # the documented candidate order
    node: SchemaNode | None  # the partial schema that expresses the outcome
    outcome: Any  # "record" or "map", a grouping, a bound's limit, ...
    rejects: Sequence[int] | np.ndarray = ()  # the rows it would reject: an exception-bearing candidate
    withheld: Mapping[str, Any] | None = None  # the facts of Document_Support when it refuses the candidate
    score: Score | None = None  # a precomputed score
    cutoff: Cutoff | None = None  # the producing Technique's own cut-off, recorded when the priority step selects it
    groups: np.ndarray | None = None  # for the outcome `split`: the candidate Variant of each object of the view

    @property
    def label(self) -> str:
        """The outcome as the records name it: the string itself, or the canonical JSON of any other value."""
        return self.outcome if isinstance(self.outcome, str) else canonical_dumps(canonical_value(self.outcome)).decode("utf-8").strip()

    @property
    def bears_exceptions(self) -> bool:
        return len(self.rejects) > 0


@dataclass(frozen=True)
class RecordTemplate:
    """The Provenance_Record of a decision, short of what only the Constraint has: its Support, sample and details."""

    technique: str  # a Technique id or "fallback:<decision point>"
    confidence: float | None  # None: the Laplace default of the record's Support
    fallback: FallbackInfo | None
    resolution: Resolution
    cutoff: Cutoff | None

    def record(self, support: Support, *, sample: SampleInfo | None = None, details: Mapping[str, Any] | None = None) -> ProvenanceRecord:
        confidence = self.confidence if self.confidence is not None else laplace(support.consistent, support.total)
        return ProvenanceRecord(self.technique, support, confidence, self.fallback, self.resolution, self.cutoff, sample, (), details or {})


@dataclass(frozen=True)
class Decision:
    """What ``DecisionEngine.resolve`` returns."""

    resolution: Resolution
    outcome: Any  # the selected outcome: a candidate's, or the constant of the Fallback_Behavior
    selected: Candidate | None  # None when the Fallback_Behavior's outcome is none of the candidates
    confidence: float | None  # None: the Laplace default of the record's Support
    cutoff: Cutoff | None
    fallback: FallbackInfo | None
    rejects: Sequence[int] | np.ndarray  # the rows a winning exception-bearing candidate rejects
    template: RecordTemplate
    details: Mapping[str, Any]

    @property
    def method(self) -> str:
        return self.resolution.method


# --- the mandated tie rules ----------------------------------------------------------------------
# Each gives a candidate a key; among candidates of equal description length the lowest key wins.


def _tie_outcome(preferred: str) -> Callable[[Candidate, DecisionPoint], Any]:
    def rule(candidate: Candidate, dp: DecisionPoint) -> Any:
        return 0 if candidate.outcome == preferred else 1

    return rule


def tie_no_pattern_then_fewer_subpatterns(candidate: Candidate, dp: DecisionPoint) -> Any:
    """No Pattern first; among Patterns, the one with fewer alternatives."""
    source = candidate.node.kw.get("pattern") if candidate.node is not None and candidate.node.boolean is None else None
    if not isinstance(source, str):
        return (0, 0)
    ast = patterns.parse_pattern(source)
    return (1, len(patterns.alternatives(ast)) if ast is not None else math.inf)


def tie_nearest_observed_extreme(candidate: Candidate, dp: DecisionPoint) -> Any:
    """The limit nearest the observed extreme (``dp.details["extreme"]``); omitting the bound counts as farthest."""
    limit = candidate.outcome
    if isinstance(limit, bool) or not isinstance(limit, int | float | Fraction):
        return (1, 0)
    return (0, abs(exact(limit) - exact(dp.details["extreme"])))


def tie_smallest_name(candidate: Candidate, dp: DecisionPoint) -> Any:
    """The property whose name comes first in code-point order."""
    return candidate.label


def tie_widening(candidate: Candidate, dp: DecisionPoint) -> Any:
    return 1 if candidate.bears_exceptions else 0


TIE_RULES: Final[dict[str, Callable[[Candidate, DecisionPoint], Any]]] = {
    "record": _tie_outcome("record"),
    "list": _tie_outcome("list"),
    "plain_array": _tie_outcome("plain_array"),
    "no_pattern_then_fewer_subpatterns": tie_no_pattern_then_fewer_subpatterns,
    "open": _tie_outcome("open"),
    "nearest_observed_extreme": tie_nearest_observed_extreme,
    "smallest_name": tie_smallest_name,
    "widening": tie_widening,
    "inline": _tie_outcome("inline"),
}
"""The function behind each tie-rule name of the registry."""


def mdl_posterior(lengths: Sequence[float], selected: int) -> float:
    """``2^-DL(c) / sum 2^-DL(c')`` for the selected candidate, computed relative to the minimum so it cannot underflow."""
    least = min(lengths)
    return 2.0 ** -(lengths[selected] - least) / math.fsum(2.0 ** -(length - least) for length in lengths)


class DecisionEngine:
    """Resolves Decision_Points for one run."""

    def __init__(self, ctx: InferenceContext) -> None:
        self.ctx = ctx

    # --- what is in effect -----------------------------------------------------------------------

    def _state(self, technique: str, kind: str) -> tuple[bool, str | None]:
        """Whether a Technique is in effect at a kind; at a kind it does not serve, whether it is enabled."""
        if technique in self.ctx.registry.decision_point(kind).serving:
            return self.ctx.in_effect(technique, kind)  # type: ignore[misc]
        enabled = self.ctx.enabled(technique)
        return enabled, None if enabled else DISABLED

    def _score(self, candidate: Candidate, view: View) -> Score:
        if candidate.score is not None:
            return candidate.score
        if candidate.node is None:
            raise DecisionError(f"candidate {candidate.label!r} has neither a node nor a score to compare by description length")
        return self.ctx.scorer.score(candidate.node, view)  # type: ignore[union-attr]

    # --- resolve ---------------------------------------------------------------------------------

    def resolve(self, dp: DecisionPoint, candidates: Sequence[Candidate], view: View, features: Callable[[], np.ndarray] | None = None) -> Decision:
        """Resolve one Decision_Point; the entry is written to the report and the ``Decision`` returned."""
        spec = self.ctx.registry.decision_point(dp.kind)
        labels = [candidate.label for candidate in candidates]
        if len(set(labels)) != len(labels):
            raise DecisionError(f"two candidates of {dp.kind} at one Path have the same outcome: {sorted(labels)}")
        details: dict[str, Any] = dict(dp.details)
        withheld = sorted((c for c in candidates if c.withheld is not None), key=lambda c: c.label)
        if withheld:
            details[WITHHELD] = [{"outcome": c.label, **({"technique": c.technique} if c.technique else {}), "facts": dict(c.withheld)} for c in withheld]  # type: ignore[arg-type]
        exceptions_on = self._state(EXCEPTIONS_TECHNIQUE, dp.kind)[0]
        offered = [
            c for c in candidates
            if c.withheld is None and (c.technique is None or self._state(c.technique, dp.kind)[0]) and (exceptions_on or not c.bears_exceptions)
        ]  # fmt: skip
        offered.sort(key=lambda c: (self._rank(spec, c), c.order_key, c.label))
        scores: dict[int, Score] = {}

        def scored(candidate: Candidate) -> Score:
            if id(candidate) not in scores:
                scores[id(candidate)] = self._score(candidate, view)
            return scores[id(candidate)]

        mdl_on, mdl_reason = self._state(MDL_TECHNIQUE, dp.kind)
        model_technique = next((t for t in spec.serving if t.startswith(_DM_PREFIX)), None)
        model_state = self._state(model_technique, dp.kind) if model_technique else (False, None)
        # What a decision made without the kind's Decision_Model says about it.
        beside_model = FallbackInfo(model_technique, model_state[1]) if model_technique and not model_state[0] and not withheld else None  # type: ignore[arg-type]

        outcome: _Outcome | None = None
        compared = False  # whether the exception-bearing candidates have competed in bits already
        if model_technique and model_state[0] and not withheld and offered:
            outcome = self._model_step(dp, offered, features, scored, model_technique)
        if outcome is None and offered and (mdl_on or spec.always_mdl) and not spec.cutoff_only:
            outcome, compared = self._mdl_step(dp, spec, offered, scored, beside_model), True
            passed = [c for c in offered if c.technique is not None and c.cutoff is not None] if spec.cutoff_selects else []
            if passed and outcome.selected.technique is None:
                # Description length does not select the Technique's candidate, and its own cut-off does (11.4). The
                # resolution compares no scores; the caller puts the lengths into the details of the Decision_Point.
                entries = tuple(CandidateScore(c.technique, c.label) for c in offered)
                outcome = _Outcome("priority", passed[0], entries, None, passed[0].cutoff, None, passed[0].technique)  # type: ignore[arg-type]
        if outcome is None and any(c.technique is not None for c in offered):
            outcome = self._priority_step(dp, spec, offered, mdl_reason)
        # The winner of the Decision_Model step (also when equal probabilities were broken in bits between the two
        # classes) or of the priority step has not met the exception-bearing candidates yet.
        if outcome is not None and not compared and not outcome.selected.bears_exceptions:
            outcome = self._exception_check(dp, spec, outcome, offered, scored, details)
        if outcome is None:
            return self._fallback_step(dp, spec, offered, view, details, bool(withheld))
        return self._finish(dp, outcome, details)

    @staticmethod
    def _rank(spec: Any, candidate: Candidate) -> int:
        """The place of the candidate's Technique in the kind's priority order; after all of them when it has none."""
        return spec.serving.index(candidate.technique) if candidate.technique in spec.serving else len(spec.serving)

    def _mdl_key(self, dp: DecisionPoint, spec: Any, candidate: Candidate, score: Score) -> tuple[Any, ...]:
        mandated = TIE_RULES[spec.tie_rule](candidate, dp) if spec.tie_rule else 0
        return (score.total, tie_widening(candidate, dp), mandated, score.model_bits, self._rank(spec, candidate), candidate.order_key, candidate.label)

    @staticmethod
    def _mdl_entries(pool: Sequence[Candidate], scored: Callable[[Candidate], Score]) -> tuple[CandidateScore, ...]:
        return tuple(
            CandidateScore(c.technique, c.label, scored(c).total, scored(c).model_bits, scored(c).data_bits, scored(c).exception_bits, scored(c).n_rejected, scored(c).n_scored)
            for c in pool
        )  # fmt: skip

    def _comparer(self, kind: str, spec: Any) -> str:
        """The producer of an outcome the analyzer offered itself and description length selected.

        It is ``decide.mdl`` where that serves the kind. Elsewhere the comparison is part of the Technique that does
        (15.6: the enum estimation), whatever the state of ``decide.mdl``. With none in effect the outcome is to emit
        nothing, and no Constraint takes the name.
        """
        if MDL_TECHNIQUE in spec.serving:
            return MDL_TECHNIQUE
        others = [technique for technique in spec.serving if not technique.startswith(_DM_PREFIX) and self._state(technique, kind)[0]]
        return others[0] if others else MDL_TECHNIQUE

    def _by_description_length(
        self, dp: DecisionPoint, spec: Any, pool: Sequence[Candidate], scored: Callable[[Candidate], Score], fallback: FallbackInfo | None
    ) -> _Outcome:
        selected = min(pool, key=lambda c: self._mdl_key(dp, spec, c, scored(c)))
        lengths = [scored(c).total for c in pool]
        confidence = mdl_posterior(lengths, pool.index(selected))  # type: ignore[arg-type]
        cutoff = Cutoff(MDL_COMPARISON, scores={c.label: scored(c).total for c in pool})
        return _Outcome("mdl", selected, self._mdl_entries(pool, scored), confidence, cutoff, fallback, selected.technique or self._comparer(dp.kind, spec))

    def _mdl_step(self, dp: DecisionPoint, spec: Any, offered: list[Candidate], scored: Callable[[Candidate], Score], fallback: FallbackInfo | None) -> _Outcome:
        return self._by_description_length(dp, spec, offered, scored, fallback)

    def _priority_step(self, dp: DecisionPoint, spec: Any, offered: list[Candidate], mdl_reason: str | None) -> _Outcome:
        # `offered` is in priority order, then `order_key`, the analyzer's own candidates last. The step selects a
        # widening candidate when there is one, a Technique's before the analyzer's, so that the exception check
        # which follows has a widening winner to compare the exception-bearing candidates with.
        widening = [c for c in offered if not c.bears_exceptions]
        selected = widening[0] if widening else offered[0]
        entries = tuple(CandidateScore(c.technique, c.label) for c in offered)
        # Selecting among several without comparing them in bits is the Fallback_Behavior of `decide.mdl`.
        fallback = FallbackInfo(MDL_TECHNIQUE, mdl_reason or DISABLED) if len(offered) >= 2 else None
        return _Outcome("priority", selected, entries, None, selected.cutoff, fallback, selected.technique or EXCEPTIONS_TECHNIQUE)

    def _model_step(
        self, dp: DecisionPoint, offered: list[Candidate], features: Callable[[], np.ndarray] | None,
        scored: Callable[[Candidate], Score], technique: str,
    ) -> _Outcome:  # fmt: skip
        classes = JUDGMENT_CLASSES[dp.kind]
        widening = [c for c in offered if not c.bears_exceptions]
        by_class = {c.outcome: c for c in widening if c.outcome in classes}
        if len(widening) != 2 or len(by_class) != 2:
            raise DecisionError(f"the Decision_Model step of {dp.kind} takes one candidate per class {classes}, got {sorted(c.label for c in widening)}")
        if features is None:
            raise DecisionError(f"the Decision_Model step of {dp.kind} needs the features of the Decision_Point")
        bundle, config = self.ctx.bundle, self.ctx.config
        weak_on = weak_supervision_on(config)
        weak = bundle.decision_model(dp.kind, "weak") if weak_on else None
        if weak:
            model, artifact, fallback = weak, decision_model_artifact(dp.kind, "weak"), None
        else:
            model, artifact = bundle.decision_model(dp.kind, "synthetic"), decision_model_artifact(dp.kind, "synthetic")
            # The synthetic-only model is the Fallback_Behavior of the `judgment_model` Decision_Point.
            fallback = FallbackInfo(WEAK_SUPERVISION, MISSING_MODEL if weak_on else DISABLED)
        first, second = (float(p) for p in np.asarray(model.predict_proba(np.asarray(features()).reshape(1, -1)), dtype=float).reshape(-1)[:2])
        probabilities = {classes[0]: first, classes[1]: second}
        extra = {"decision_model": artifact, JUDGMENT_MODEL: "weak" if weak else "synthetic"}
        if first == second:
            # Equal probabilities: the MDL_Scorer decides between the two classes, whatever the state of `decide.mdl`.
            spec = self.ctx.registry.decision_point(dp.kind)
            tied = self._by_description_length(dp, spec, [by_class[name] for name in classes], scored, fallback)
            return _Outcome(tied.method, tied.selected, tied.entries, tied.confidence, tied.cutoff, fallback, technique, {**extra, "probabilities": probabilities})
        selected = by_class[classes[0] if first > second else classes[1]]
        entries = tuple(CandidateScore(c.technique, c.label, probabilities[c.outcome]) for c in (by_class[name] for name in classes))
        cutoff = Cutoff(DECISION_MODEL_COMPARISON, scores=probabilities)
        return _Outcome("decision_model", selected, entries, probabilities[selected.outcome], cutoff, fallback, technique, extra)

    def _exception_check(
        self, dp: DecisionPoint, spec: Any, outcome: _Outcome, offered: list[Candidate], scored: Callable[[Candidate], Score], details: dict[str, Any]
    ) -> _Outcome:
        """Compare the widening winner of the Decision_Model or priority step, in bits, with the exception-bearing candidates."""
        bearing = [c for c in offered if c.bears_exceptions]
        if not bearing:
            return outcome
        winner = outcome.selected
        best = min(bearing, key=lambda c: (scored(c).total, TIE_RULES[spec.tie_rule](c, dp) if spec.tie_rule else 0, scored(c).model_bits, c.order_key, c.label))
        pool = [winner, *bearing]
        if scored(best).total < scored(winner).total:
            lengths = [scored(c).total for c in pool]
            cutoff = Cutoff(MDL_COMPARISON, scores={c.label: scored(c).total for c in pool})
            return _Outcome(
                "mdl", best, self._mdl_entries(pool, scored), mdl_posterior(lengths, pool.index(best)), cutoff, outcome.fallback,
                best.technique or EXCEPTIONS_TECHNIQUE, outcome.extra,
            )  # fmt: skip
        details["exception_check"] = {c.label: scored(c).total for c in pool}
        return outcome

    def _fallback_step(self, dp: DecisionPoint, spec: Any, offered: list[Candidate], view: View, details: dict[str, Any], withheld: bool) -> Decision:
        constant = spec.fallback(view)
        selected = next((c for c in offered if c.outcome == constant), None)
        entries = tuple(CandidateScore(c.technique, c.label) for c in offered)
        if selected is None:
            entries = (*entries, CandidateScore(None, constant))
        first = dp.absent or spec.serving[0]
        reason = WITHHELD if withheld else self._state(first, dp.kind)[1]
        # No indicator when the first serving Technique is in effect and simply offered nothing.
        fallback = FallbackInfo(first, reason) if reason is not None else None
        return self._record(dp, Resolution("fallback", constant, entries), constant, selected, None, None, fallback, (), fallback_technique(dp.kind), details)

    def _finish(self, dp: DecisionPoint, outcome: _Outcome, details: dict[str, Any]) -> Decision:
        details.update(outcome.extra)
        selected = outcome.selected
        resolution = Resolution(outcome.method, selected.label, outcome.entries)
        return self._record(dp, resolution, selected.outcome, selected, outcome.confidence, outcome.cutoff, outcome.fallback, selected.rejects, outcome.producer, details)

    def _record(
        self, dp: DecisionPoint, resolution: Resolution, outcome: Any, selected: Candidate | None, confidence: float | None, cutoff: Cutoff | None,
        fallback: FallbackInfo | None, rejects: Any, producer: str, details: dict[str, Any],
    ) -> Decision:  # fmt: skip
        template = RecordTemplate(producer, confidence, fallback, resolution, cutoff)
        # The report entry: the fields of the record that do not depend on a Constraint, in the record's JSON form.
        written = to_json(ProvenanceRecord(producer, Support(0, 0), confidence if confidence is not None else 0.5, fallback, resolution, cutoff))
        entry_details = dict(details)
        if fallback is not None:
            entry_details["fallback"] = written["fallback"]
        if confidence is not None:
            entry_details["confidence"] = confidence
        self.ctx.report.decision(
            dp.kind, dp.path, resolution.method, resolution.selected, written["resolution"]["candidates"],
            cutoff=written.get("cutoff"), details=entry_details,
        )  # fmt: skip
        return Decision(resolution, outcome, selected, confidence, cutoff, fallback, rejects, template, details)


@dataclass(frozen=True)
class _Outcome:
    """What a step selected, before it is recorded."""

    method: str
    selected: Candidate
    entries: tuple[CandidateScore, ...]
    confidence: float | None
    cutoff: Cutoff | None
    fallback: FallbackInfo | None
    producer: str
    extra: Mapping[str, Any] = field(default_factory=dict)
