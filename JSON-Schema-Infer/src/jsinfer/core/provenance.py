"""The Provenance_Record of a Constraint: who produced it, on what evidence, and how sure the Inferrer is.

Every record names its producer, its Support and its Confidence (Requirement
26.2). The producer is a registered Technique id, or one of two markers that
are not Technique ids: ``fallback:<decision point>`` when a Fallback_Behavior
produced the Constraint, and ``baseline:<rule>`` for the two Baseline_Rules
(``type`` and ``required``) that every run applies and no Technique serves
(26.13). Because a marker is not a Technique id, it is refused wherever a
Technique is named: in a ``FallbackInfo`` and in a ``CandidateScore``.

A record also holds, when they apply: the fallback indicator, the resolution
of the Decision_Point (method, selected candidate, every candidate with its
score), the cut-off that was applied and where it came from, the sample the
Constraint was derived from (26.4), and the relaxations the soundness loop
made to the Constraint (3.6).

``to_json`` and ``from_json`` are inverse. Fields are written in one fixed
order and a field a record does not hold is left out, so writing a loaded
record gives the same bytes.
"""

from __future__ import annotations

import math
from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import Any, Final

from jsinfer.config import registry, thresholds
from jsinfer.core.sampling import SampleInfo

FALLBACK_PREFIX: Final = "fallback:"
BASELINE_PREFIX: Final = "baseline:"
BASELINE_RULES: Final = ("type", "required")
FALLBACK_REASONS: Final = ("disabled", "missing-threshold", "missing-model", "withheld")
RESOLUTION_METHODS: Final = ("decision_model", "mdl", "priority", "fallback")
MDL_COMPARISON: Final = "MDL comparison"
DECISION_MODEL_COMPARISON: Final = "Decision_Model comparison"
MODEL_SELECTION_CRITERIA: Final = ("BIC",)
# How a relaxation was shown to accept every document accepted before it (Requirement 3 criterion 5).
MONOTONICITY: Final = ("widening-check", "next-pass")


def _is_int(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _is_number(value: object) -> bool:
    return isinstance(value, int | float) and not isinstance(value, bool) and math.isfinite(value)


def _require_technique(technique: object, where: str) -> None:
    if not isinstance(technique, str) or technique not in registry.TECHNIQUES:
        raise ValueError(f"{where} names a registered Technique, not {technique!r}")


def baseline_technique(rule: str) -> str:
    """The marker of a Baseline_Rule, ``baseline:type`` or ``baseline:required``."""
    if rule not in BASELINE_RULES:
        raise ValueError(f"{rule!r} is not a Baseline_Rule; the rules are {', '.join(BASELINE_RULES)}")
    return BASELINE_PREFIX + rule


def fallback_technique(kind: str) -> str:
    """The marker of the Fallback_Behavior of a Decision_Point kind, ``fallback:<kind>``."""
    if kind not in registry.decision_point_kinds():
        raise ValueError(f"{kind!r} is not a Decision_Point kind")
    return FALLBACK_PREFIX + kind


def is_technique_id(producer: str) -> bool:
    """Whether a record's producer is a Technique id, and not a fallback or baseline marker."""
    return producer in registry.TECHNIQUES


def laplace(consistent: int, total: int) -> float:
    """The rule of succession, ``(consistent + 1) / (total + 2)``: the Confidence of a Constraint with no alternative."""
    if not _is_int(consistent) or not _is_int(total) or not 0 <= consistent <= total:
        raise ValueError(f"the counts are integers with 0 <= consistent <= total, not {consistent!r} of {total!r}")
    return (consistent + 1) / (total + 2)


@dataclass(frozen=True)
class Support:
    """How many of the non-flagged Observations at the Constraint's Path are consistent with it."""

    consistent: int
    total: int
    ratio: float = field(init=False)

    def __post_init__(self) -> None:
        if not _is_int(self.consistent) or not _is_int(self.total):
            raise TypeError("the counts of a Support are integers")
        if not 0 <= self.consistent <= self.total:
            raise ValueError(f"a Support has 0 <= consistent <= total, not {self.consistent} of {self.total}")
        object.__setattr__(self, "ratio", self.consistent / self.total if self.total else 1.0)


@dataclass(frozen=True)
class CandidateScore:
    """One candidate of a Decision_Point: who proposed it, what it says, and its score when the method gives one."""

    technique: str | None  # None for the Fallback_Behavior's own outcome
    outcome: str
    score: float | None = None  # bits under MDL, a calibrated probability under a Decision_Model, else absent
    model_bits: float | None = None
    data_bits: float | None = None
    exception_bits: float | None = None
    n_rejected: int | None = None
    n_scored: int | None = None

    def __post_init__(self) -> None:
        if self.technique is not None:
            _require_technique(self.technique, "a candidate")
        if not isinstance(self.outcome, str):
            raise TypeError("a candidate's outcome is a string")
        for name in ("score", "model_bits", "data_bits", "exception_bits"):
            if getattr(self, name) is not None and not _is_number(getattr(self, name)):
                raise ValueError(f"a candidate's {name} is a finite number or absent, not {getattr(self, name)!r}")
        for name in ("n_rejected", "n_scored"):
            if getattr(self, name) is not None and (not _is_int(getattr(self, name)) or getattr(self, name) < 0):
                raise ValueError(f"a candidate's {name} is a non-negative integer or absent, not {getattr(self, name)!r}")


@dataclass(frozen=True)
class FallbackInfo:
    """A Technique that served the Decision_Point but was not in effect, and why."""

    technique: str
    reason: str

    def __post_init__(self) -> None:
        _require_technique(self.technique, "a fallback indicator")
        if self.reason not in FALLBACK_REASONS:
            raise ValueError(f"a fallback reason is one of {', '.join(FALLBACK_REASONS)}, not {self.reason!r}")


@dataclass(frozen=True)
class Resolution:
    """How a Decision_Point with two or more candidates was resolved (Requirement 26.3)."""

    method: str
    selected: str  # the outcome of the selected candidate
    candidates: tuple[CandidateScore, ...]

    def __post_init__(self) -> None:
        if self.method not in RESOLUTION_METHODS:
            raise ValueError(f"a resolution method is one of {', '.join(RESOLUTION_METHODS)}, not {self.method!r}")
        object.__setattr__(self, "candidates", tuple(self.candidates))
        if not all(isinstance(candidate, CandidateScore) for candidate in self.candidates):
            raise TypeError("the candidates of a resolution are CandidateScores")
        if self.selected not in [candidate.outcome for candidate in self.candidates]:
            raise ValueError(f"the selected outcome {self.selected!r} is not among the candidates")


@dataclass(frozen=True)
class Cutoff:
    """The cut-off a decision applied and its source (Requirement 20.7).

    ``source`` is "MDL comparison", "Decision_Model comparison", the name of a
    model-selection criterion, or the name of a registered Learned_Threshold.
    A threshold has a ``value``; a comparison has the compared ``scores``.
    Any other source is refused, so every recorded cut-off has one of the
    four sources.
    """

    source: str
    value: float | None = None
    scores: Mapping[str, float] | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.source, str) or not self.source:
            raise ValueError("a cut-off names its source")
        if self.source not in (MDL_COMPARISON, DECISION_MODEL_COMPARISON, *MODEL_SELECTION_CRITERIA) and self.source not in thresholds.THRESHOLDS:
            raise ValueError(
                f"the source of a cut-off is {MDL_COMPARISON!r}, {DECISION_MODEL_COMPARISON!r}, a model-selection criterion "
                f"({', '.join(MODEL_SELECTION_CRITERIA)}) or a registered Learned_Threshold, not {self.source!r}"
            )
        if (self.value is None) == (self.scores is None):
            raise ValueError("a cut-off holds a value or the compared scores, one of the two")
        if self.value is not None and not _is_number(self.value):
            raise ValueError(f"a cut-off value is a finite number, not {self.value!r}")
        if self.scores is not None:
            scores = {str(name): self.scores[name] for name in sorted(self.scores)}
            if not all(_is_number(score) for score in scores.values()):
                raise ValueError("the scores of a cut-off are finite numbers")
            object.__setattr__(self, "scores", scores)


@dataclass(frozen=True)
class RelaxationRecord:
    """One change the soundness loop made to a Constraint (Requirement 3 criterion 6)."""

    kind: str  # the relaxation applied, for example "widen-bound" or "remove"
    before: Any  # the Constraint's value before the change
    after: Any  # its value after the change; meaningless when `removed`
    documents: tuple[int, ...]  # the indices of the documents that triggered the change
    monotonicity: str  # "widening-check" or "next-pass": how the change was shown to accept what was accepted
    candidates: tuple[CandidateScore, ...] = ()  # the relaxations considered, with their scores
    removed: bool = False

    def __post_init__(self) -> None:
        if not isinstance(self.kind, str) or not self.kind:
            raise ValueError("a relaxation names its kind")
        if self.monotonicity not in MONOTONICITY:
            raise ValueError(f"monotonicity is established by one of {', '.join(MONOTONICITY)}, not {self.monotonicity!r}")
        documents = tuple(self.documents)
        if not all(_is_int(doc) and doc >= 0 for doc in documents):
            raise ValueError("the triggering documents are non-negative indices")
        object.__setattr__(self, "documents", tuple(sorted(set(documents))))
        object.__setattr__(self, "candidates", tuple(self.candidates))


@dataclass(frozen=True)
class ProvenanceRecord:
    """Everything recorded about one Constraint."""

    technique: str  # a Technique id, "fallback:<decision point>", or "baseline:<rule>"
    support: Support
    confidence: float
    fallback: FallbackInfo | None = None
    resolution: Resolution | None = None
    cutoff: Cutoff | None = None  # None: no cut-off was applied
    sample: SampleInfo | None = None
    changes: tuple[RelaxationRecord, ...] = ()
    details: Mapping[str, Any] = field(default_factory=dict)

    def __post_init__(self) -> None:
        producer = self.technique
        if not isinstance(producer, str):
            raise TypeError("the producer of a record is a string")
        if producer.startswith(BASELINE_PREFIX):
            baseline_technique(producer[len(BASELINE_PREFIX) :])
            if self.fallback is not None or self.resolution is not None:
                raise ValueError("a Baseline_Rule resolves no Decision_Point: its record has no fallback and no resolution")
        elif producer.startswith(FALLBACK_PREFIX):
            fallback_technique(producer[len(FALLBACK_PREFIX) :])
        else:
            _require_technique(producer, "a record")
        if not isinstance(self.support, Support):
            raise TypeError("the support of a record is a Support")
        if not _is_number(self.confidence) or not 0.0 <= self.confidence <= 1.0:
            raise ValueError(f"Confidence is a number in [0, 1], not {self.confidence!r}")
        object.__setattr__(self, "changes", tuple(self.changes))
        object.__setattr__(self, "details", {str(name): self.details[name] for name in sorted(self.details)})

    @classmethod
    def baseline(cls, rule: str, support: Support) -> ProvenanceRecord:
        """The record of a Constraint a Baseline_Rule produced: the Laplace Confidence, no fallback, no resolution."""
        return cls(baseline_technique(rule), support, laplace(support.consistent, support.total))

    def with_change(self, change: RelaxationRecord, support: Support | None = None) -> ProvenanceRecord:
        """The record after a relaxation: the change appended, and the Support recomputed when one is given."""
        return ProvenanceRecord(
            self.technique, self.support if support is None else support, self.confidence, self.fallback,
            self.resolution, self.cutoff, self.sample, (*self.changes, change), self.details,
        )  # fmt: skip


# ---------------------------------------------------------------------------
# JSON form
# ---------------------------------------------------------------------------


def _present(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    """The pairs whose value is held, in the order given."""
    return {name: value for name, value in pairs if value is not None}


def _candidate_json(candidate: CandidateScore) -> dict[str, Any]:
    return _present(
        [
            ("technique", candidate.technique), ("outcome", candidate.outcome), ("score", candidate.score),
            ("model_bits", candidate.model_bits), ("data_bits", candidate.data_bits),
            ("exception_bits", candidate.exception_bits), ("n_rejected", candidate.n_rejected), ("n_scored", candidate.n_scored),
        ]
    )  # fmt: skip


def _change_json(change: RelaxationRecord) -> dict[str, Any]:
    out: dict[str, Any] = {"kind": change.kind, "before": change.before}
    if change.removed:
        out["removed"] = True
    else:
        out["after"] = change.after
    out["documents"] = list(change.documents)
    out["monotonicity"] = change.monotonicity
    if change.candidates:
        out["candidates"] = [_candidate_json(candidate) for candidate in change.candidates]
    return out


def to_json(record: ProvenanceRecord) -> dict[str, Any]:
    """The JSON object of a record: fields in one fixed order, absent fields left out."""
    out: dict[str, Any] = {
        "technique": record.technique,
        "support": {"consistent": record.support.consistent, "total": record.support.total, "ratio": record.support.ratio},
        "confidence": record.confidence,
    }
    if record.fallback is not None:
        out["fallback"] = {"technique": record.fallback.technique, "reason": record.fallback.reason}
    if record.resolution is not None:
        out["resolution"] = {
            "method": record.resolution.method,
            "selected": record.resolution.selected,
            "candidates": [_candidate_json(candidate) for candidate in record.resolution.candidates],
        }
    if record.cutoff is not None:
        out["cutoff"] = _present([("source", record.cutoff.source), ("value", record.cutoff.value), ("scores", record.cutoff.scores)])
    if record.sample is not None:
        out["sample"] = {"sampled": record.sample.sampled, "total": record.sample.total}
    if record.changes:
        out["changes"] = [_change_json(change) for change in record.changes]
    if record.details:
        out["details"] = dict(record.details)
    return out


def _fields(obj: Any, what: str, required: tuple[str, ...], optional: tuple[str, ...] = ()) -> dict[str, Any]:
    if not isinstance(obj, dict):
        raise ValueError(f"{what} is an object, not {type(obj).__name__}")
    missing = [name for name in required if name not in obj]
    unknown = [name for name in obj if name not in required and name not in optional]
    if missing or unknown:
        raise ValueError(f"{what}: missing {missing}, unknown {unknown}")
    return obj


_CANDIDATE_OPTIONAL: Final = ("technique", "score", "model_bits", "data_bits", "exception_bits", "n_rejected", "n_scored")


def _candidate(obj: Any) -> CandidateScore:
    held = _fields(obj, "a candidate", ("outcome",), _CANDIDATE_OPTIONAL)
    return CandidateScore(held.get("technique"), held["outcome"], *(held.get(name) for name in _CANDIDATE_OPTIONAL[1:]))


def _change(obj: Any) -> RelaxationRecord:
    held = _fields(obj, "a relaxation", ("kind", "before", "documents", "monotonicity"), ("after", "removed", "candidates"))
    removed = held.get("removed", False)
    if removed is not True and "after" not in held:
        raise ValueError("a relaxation holds the Constraint after the change, or says it was removed")
    return RelaxationRecord(
        held["kind"], held["before"], held.get("after"), tuple(held["documents"]), held["monotonicity"],
        tuple(_candidate(candidate) for candidate in held.get("candidates", ())), removed is True,
    )  # fmt: skip


def from_json(obj: Any) -> ProvenanceRecord:
    """The record of a JSON object written by ``to_json``. ``ValueError`` or ``TypeError`` for anything else."""
    held = _fields(
        obj, "a Provenance_Record", ("technique", "support", "confidence"),
        ("fallback", "resolution", "cutoff", "sample", "changes", "details"),
    )  # fmt: skip
    counts = _fields(held["support"], "a Support", ("consistent", "total", "ratio"))
    support = Support(counts["consistent"], counts["total"])
    if counts["ratio"] != support.ratio:
        raise ValueError(f"the ratio of a Support is consistent / total, not {counts['ratio']!r}")
    fallback = resolution = cutoff = sample = None
    if "fallback" in held:
        fallback = FallbackInfo(**_fields(held["fallback"], "a fallback indicator", ("technique", "reason")))
    if "resolution" in held:
        parts = _fields(held["resolution"], "a resolution", ("method", "selected", "candidates"))
        resolution = Resolution(parts["method"], parts["selected"], tuple(_candidate(c) for c in parts["candidates"]))
    if "cutoff" in held:
        cutoff = Cutoff(**_fields(held["cutoff"], "a cut-off", ("source",), ("value", "scores")))
    if "sample" in held:
        sample = SampleInfo(**_fields(held["sample"], "a sample", ("sampled", "total")))
    changes = tuple(_change(change) for change in held.get("changes", ()))
    return ProvenanceRecord(
        held["technique"], support, held["confidence"], fallback, resolution, cutoff, sample, changes, held.get("details", {})
    )
