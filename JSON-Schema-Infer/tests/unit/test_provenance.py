"""The Provenance_Record (task 11.7)."""

from __future__ import annotations

import math
from typing import Any

import pytest

from jsinfer.config import registry
from jsinfer.core.determinism import canonical_bytes, canonical_dumps
from jsinfer.core.provenance import (
    BASELINE_RULES,
    DECISION_MODEL_COMPARISON,
    FALLBACK_REASONS,
    MDL_COMPARISON,
    CandidateScore,
    Cutoff,
    FallbackInfo,
    ProvenanceRecord,
    RelaxationRecord,
    Resolution,
    Support,
    baseline_technique,
    fallback_technique,
    from_json,
    is_technique_id,
    laplace,
    to_json,
)
from jsinfer.core.sampling import SampleInfo

TECHNIQUE, OTHER = registry.technique_ids()[:2]
KIND = registry.decision_point_kinds()[0]

CANDIDATES = (
    CandidateScore(TECHNIQUE, "record", 120.5, model_bits=20.5, data_bits=90.0, exception_bits=10.0, n_rejected=2, n_scored=40),
    CandidateScore(OTHER, "map", 131.25),
    CandidateScore(None, "open", None),
)
CHANGE = RelaxationRecord("widen-bound", {"maximum": 5}, {"maximum": 9}, (7, 3, 7), "widening-check", CANDIDATES[:2])
REMOVAL = RelaxationRecord("remove", {"pattern": "^a"}, None, (4,), "widening-check", removed=True)
FULL = ProvenanceRecord(
    technique=TECHNIQUE,
    support=Support(38, 40),
    confidence=0.875,
    fallback=FallbackInfo(OTHER, "missing-model"),
    resolution=Resolution("mdl", "record", CANDIDATES),
    cutoff=Cutoff(MDL_COMPARISON, scores={"record": 120.5, "map": 131.25}),
    sample=SampleInfo(sampled=20, total=40),
    changes=(CHANGE, REMOVAL),
    details={"judgment": "merge", "expected": 3.5, "nested": {"b": [1, 2], "a": None}},
)
MINIMAL = ProvenanceRecord(TECHNIQUE, Support(0, 0), 0.5)


def test_support_has_the_ratio_of_its_counts() -> None:
    assert Support(3, 4).ratio == 0.75 and Support(0, 5).ratio == 0.0 and Support(5, 5).ratio == 1.0
    assert Support(0, 0).ratio == 1.0
    assert Support(3, 4) == Support(3, 4) and Support(1, 3).ratio == 1 / 3


@pytest.mark.parametrize(("consistent", "total"), [(5, 4), (-1, 4), (1, -1), (1, 0)])
def test_an_invalid_support_is_rejected(consistent: int, total: int) -> None:
    with pytest.raises(ValueError):
        Support(consistent, total)


@pytest.mark.parametrize("bad", [(1.0, 2), (1, 2.0), (True, 2), ("1", 2)])
def test_support_counts_are_integers(bad: tuple[Any, Any]) -> None:
    with pytest.raises(TypeError):
        Support(*bad)


def test_laplace_is_the_rule_of_succession() -> None:
    assert laplace(0, 0) == 0.5 and laplace(8, 8) == 0.9 and laplace(0, 8) == 0.1 and laplace(3, 4) == 4 / 6
    assert all(0 < laplace(c, t) < 1 for t in range(6) for c in range(t + 1))
    for bad in ((5, 4), (-1, 2), (1.0, 2), (True, 1)):
        with pytest.raises(ValueError):
            laplace(*bad)


@pytest.mark.parametrize("confidence", [-0.01, 1.01, math.nan, math.inf, "0.5", None, True])
def test_confidence_outside_the_unit_interval_is_rejected(confidence: Any) -> None:
    with pytest.raises((ValueError, TypeError)):
        ProvenanceRecord(TECHNIQUE, Support(1, 2), confidence)


def test_confidence_at_the_ends_of_the_interval_is_accepted() -> None:
    assert ProvenanceRecord(TECHNIQUE, Support(1, 2), 0).confidence == 0
    assert ProvenanceRecord(TECHNIQUE, Support(1, 2), 1.0).confidence == 1.0


def test_the_producer_is_a_technique_a_fallback_marker_or_a_baseline_marker() -> None:
    assert is_technique_id(TECHNIQUE) and not is_technique_id("baseline:type") and not is_technique_id(f"fallback:{KIND}")
    assert ProvenanceRecord(f"fallback:{KIND}", Support(1, 1), 1.0).technique == fallback_technique(KIND)
    for producer in ("no.such_technique", "", "baseline:enum", "fallback:no_such_kind", "baseline:", TECHNIQUE.upper()):
        with pytest.raises(ValueError):
            ProvenanceRecord(producer, Support(1, 1), 1.0)
    with pytest.raises(TypeError):
        ProvenanceRecord(None, Support(1, 1), 1.0)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        ProvenanceRecord(TECHNIQUE, (1, 1), 1.0)  # type: ignore[arg-type]


def test_a_baseline_record_has_the_laplace_confidence_and_no_fallback_or_resolution() -> None:
    assert BASELINE_RULES == ("type", "required")
    for rule in BASELINE_RULES:
        record = ProvenanceRecord.baseline(rule, Support(8, 8))
        assert record.technique == f"baseline:{rule}" == baseline_technique(rule) and record.confidence == 0.9
        assert record.fallback is None and record.resolution is None and record.cutoff is None and record.sample is None
        assert to_json(record) == {"technique": f"baseline:{rule}", "support": {"consistent": 8, "total": 8, "ratio": 1.0}, "confidence": 0.9}
    with pytest.raises(ValueError):
        ProvenanceRecord.baseline("enum", Support(1, 1))
    with pytest.raises(ValueError, match="no fallback and no resolution"):
        ProvenanceRecord("baseline:type", Support(1, 1), 0.5, fallback=FallbackInfo(TECHNIQUE, "disabled"))
    with pytest.raises(ValueError, match="no fallback and no resolution"):
        ProvenanceRecord("baseline:required", Support(1, 1), 0.5, resolution=Resolution("priority", "open", CANDIDATES))
    # A relaxation still appends to a baseline record.
    relaxed = ProvenanceRecord.baseline("type", Support(8, 8)).with_change(CHANGE, Support(9, 9))
    assert relaxed.changes == (CHANGE,) and relaxed.support == Support(9, 9) and relaxed.technique == "baseline:type"


def test_a_marker_is_not_a_technique_id_wherever_a_technique_is_named() -> None:
    for marker in ("baseline:type", f"fallback:{KIND}", "unknown.technique"):
        with pytest.raises(ValueError):
            FallbackInfo(marker, "disabled")
        with pytest.raises(ValueError):
            CandidateScore(marker, "record", 1.0)
    assert CandidateScore(None, "open").technique is None


def test_fallback_reasons_and_resolution_methods_are_checked() -> None:
    assert FALLBACK_REASONS == ("disabled", "missing-threshold", "missing-model", "withheld")
    for reason in FALLBACK_REASONS:
        assert FallbackInfo(TECHNIQUE, reason).reason == reason
    with pytest.raises(ValueError):
        FallbackInfo(TECHNIQUE, "broken")
    with pytest.raises(ValueError):
        Resolution("guess", "record", CANDIDATES)
    with pytest.raises(ValueError, match="not among the candidates"):
        Resolution("mdl", "tuple", CANDIDATES)
    assert Resolution("priority", "map", list(CANDIDATES)).candidates == CANDIDATES


def test_candidate_scores_are_finite_numbers_and_counts() -> None:
    for bad in ({"score": math.nan}, {"model_bits": math.inf}, {"n_rejected": -1}, {"n_scored": 1.5}, {"score": "1"}, {"n_scored": True}):
        with pytest.raises(ValueError):
            CandidateScore(TECHNIQUE, "record", **bad)
    with pytest.raises(TypeError):
        CandidateScore(TECHNIQUE, 3)  # type: ignore[arg-type]


def test_a_cutoff_holds_a_value_or_the_compared_scores() -> None:
    assert Cutoff(MDL_COMPARISON, scores={"b": 2.0, "a": 1.0}).scores == {"a": 1.0, "b": 2.0}
    assert list(Cutoff(MDL_COMPARISON, scores={"b": 2.0, "a": 1.0}).scores) == ["a", "b"]
    assert Cutoff(DECISION_MODEL_COMPARISON, value=0.5).value == 0.5
    for bad in ({}, {"value": 1.0, "scores": {"a": 1.0}}, {"value": math.nan}, {"scores": {"a": math.inf}}, {"value": "1"}):
        with pytest.raises(ValueError):
            Cutoff(MDL_COMPARISON, **bad)
    with pytest.raises(ValueError):
        Cutoff("", value=1.0)


def test_a_cutoff_has_one_of_the_four_sources(monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.config import thresholds
    from jsinfer.config.thresholds import ThresholdSpec

    assert Cutoff("BIC", scores={"k=1": 10.0, "k=2": 8.5}).source == "BIC"
    monkeypatch.setattr(thresholds, "THRESHOLDS", {})
    for source in ("AIC", "bic", "mdl comparison", "MDL comparison ", "lsh.keyset_jaccard", "values.bounds", "fallback:bound"):
        with pytest.raises(ValueError, match="the source of a cut-off is"):
            Cutoff(source, value=0.5)
    kind = registry.decision_point_kinds()[0]
    thresholds.register(ThresholdSpec("lsh.keyset_jaccard", registry.decision_point(kind).serving[0], kind, "f1", (0.0, 1.0)))
    held = Cutoff("lsh.keyset_jaccard", value=0.5)
    assert from_json(to_json(ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, cutoff=held))).cutoff == held


def test_a_relaxation_record_holds_the_change() -> None:
    assert CHANGE.documents == (3, 7) and CHANGE.candidates == CANDIDATES[:2] and not CHANGE.removed
    assert REMOVAL.removed and REMOVAL.documents == (4,)
    for bad in ({"monotonicity": "hope"}, {"kind": ""}, {"documents": (-1,)}, {"documents": (1.5,)}):
        with pytest.raises(ValueError):
            RelaxationRecord(**{"kind": "k", "before": 1, "after": 2, "documents": (1,), "monotonicity": "next-pass", **bad})


def test_records_are_frozen_and_details_are_in_key_order() -> None:
    with pytest.raises(AttributeError):
        FULL.confidence = 0.1  # type: ignore[misc]
    with pytest.raises(AttributeError):
        Support(1, 2).total = 3  # type: ignore[misc]
    assert list(FULL.details) == ["expected", "judgment", "nested"]


# --- JSON ------------------------------------------------------------------------------------

RECORDS = {
    "minimal": MINIMAL,
    "full": FULL,
    "baseline": ProvenanceRecord.baseline("required", Support(3, 9)),
    "fallback marker": ProvenanceRecord(f"fallback:{KIND}", Support(4, 4), 5 / 6, fallback=FallbackInfo(TECHNIQUE, "disabled")),
    "priority": ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, resolution=Resolution("priority", "open", CANDIDATES)),
    "threshold": ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, cutoff=Cutoff(DECISION_MODEL_COMPARISON, value=0.25)),
    "sample only": ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, sample=SampleInfo(sampled=1, total=3)),
    "changes only": ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, changes=(REMOVAL,)),
    "details only": ProvenanceRecord(TECHNIQUE, Support(2, 3), 0.6, details={"k": [1, {"z": 1}]}),
}


@pytest.mark.parametrize("name", RECORDS)
def test_json_round_trip(name: str) -> None:
    record = RECORDS[name]
    written = to_json(record)
    loaded = from_json(written)
    assert loaded == record
    assert canonical_dumps(to_json(loaded)) == canonical_dumps(written)
    assert canonical_bytes(to_json(loaded)) == canonical_bytes(written)
    canonical_dumps(written)  # every value is JSON


def test_fields_are_written_in_one_fixed_order_and_absent_ones_are_left_out() -> None:
    assert list(to_json(MINIMAL)) == ["technique", "support", "confidence"]
    written = to_json(FULL)
    assert list(written) == ["technique", "support", "confidence", "fallback", "resolution", "cutoff", "sample", "changes", "details"]
    assert list(written["support"]) == ["consistent", "total", "ratio"]
    assert list(written["resolution"]) == ["method", "selected", "candidates"]
    assert list(written["resolution"]["candidates"][0]) == [
        "technique", "outcome", "score", "model_bits", "data_bits", "exception_bits", "n_rejected", "n_scored",
    ]  # fmt: skip
    assert written["resolution"]["candidates"][1] == {"technique": OTHER, "outcome": "map", "score": 131.25}
    assert written["resolution"]["candidates"][2] == {"outcome": "open"}
    assert written["cutoff"] == {"source": MDL_COMPARISON, "scores": {"map": 131.25, "record": 120.5}}
    assert list(written["changes"][0]) == ["kind", "before", "after", "documents", "monotonicity", "candidates"]
    assert written["changes"][1] == {"kind": "remove", "before": {"pattern": "^a"}, "removed": True, "documents": [4], "monotonicity": "widening-check"}
    assert to_json(RECORDS["threshold"])["cutoff"] == {"source": DECISION_MODEL_COMPARISON, "value": 0.25}


@pytest.mark.parametrize(
    "change",
    [
        lambda o: o.pop("support"),
        lambda o: o.update(extra=1),
        lambda o: o["support"].update(ratio=0.5),
        lambda o: o["support"].update(consistent=99),
        lambda o: o.update(confidence=2),
        lambda o: o.update(technique="baseline:type"),
        lambda o: o["fallback"].update(reason="broken"),
        lambda o: o["resolution"].update(selected="tuple"),
        lambda o: o["resolution"]["candidates"][0].update(colour="red"),
        lambda o: o["cutoff"].update(value=1.0),
        lambda o: o["sample"].update(sampled=40),
        lambda o: o["changes"][0].pop("after"),
        lambda o: o["changes"][0].update(monotonicity="hope"),
    ],
)
def test_a_malformed_record_is_refused(change: Any) -> None:
    written = to_json(FULL)
    change(written)
    with pytest.raises((ValueError, TypeError)):
        from_json(written)
    for not_an_object in (None, [], "record", 3):
        with pytest.raises(ValueError):
            from_json(not_an_object)
