"""The robustness and calibration studies on hand-built inputs (tasks 53.3 and 53.5; Requirements 35.4, 35.6)."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench import metrics, reporting, studies
from jsinfer.bench.runner import DEFAULT_RATES, BenchConfig, Combination, Result, ResultSet
from jsinfer.bench.studies import ALL_KINDS, calibration_of, calibration_sheets, calibration_tables, contaminate, corrupted_count, reliability
from jsinfer.bench.synthetic import CALIBRATION, judged
from jsinfer.config.run_config import ConfigError
from jsinfer.core.determinism import canonical_bytes
from jsinfer.io.load import load_schema

# ---------------------------------------------------------------------------
# Calibration
# ---------------------------------------------------------------------------

HAND = [(0.0, False), (0.05, True), (0.25, False), (0.25, True), (0.3, True), (0.999, True), (1.0, True), (1.0, False)]


def test_the_bins_of_hand_built_constraints() -> None:
    found = reliability(HAND, 4)
    assert [(one.index, one.lower, one.upper, one.count) for one in found.bins] == [(0, 0.0, 0.25, 2), (1, 0.25, 0.5, 3), (2, 0.5, 0.75, 0), (3, 0.75, 1.0, 3)]
    # A bin holds its lower end; a Confidence of exactly 1 is in the last bin; an empty bin has a count of 0 and no values.
    assert [one.mean_confidence for one in found.bins] == [0.025, pytest.approx(0.8 / 3), None, pytest.approx(2.999 / 3)]
    assert [one.fraction_correct for one in found.bins] == [0.5, pytest.approx(2 / 3), None, pytest.approx(2 / 3)]
    # The count-weighted mean of |mean Confidence − fraction correct| over the non-empty bins.
    by_hand = (2 * abs(0.025 - 0.5) + 3 * abs(0.8 / 3 - 2 / 3) + 3 * abs(2.999 / 3 - 2 / 3)) / 8
    assert found.ece == pytest.approx(by_hand) and (found.constraints, found.correct) == (8, 5)


def test_the_edges_of_the_reliability_data() -> None:
    empty = reliability([], 15)
    assert empty.ece is None and [one.count for one in empty.bins] == [0] * 15 and empty.bins[-1].upper == 1.0
    assert reliability([(1.0, True)] * 3, 10).ece == 0.0 and reliability([(1.0, False)], 10).ece == 1.0 and reliability([(0.3, False)], 1).bins[0].count == 1
    for bad in ([(1.5, True)], [(-0.1, True)]):
        with pytest.raises(ValueError, match="Confidence"):
            reliability(bad, 10)
    with pytest.raises(ValueError, match="bins"):
        reliability(HAND, 0)


INFERRED = {
    "type": "object",
    "required": ["id", "extra"],
    "properties": {
        "id": {"type": "integer", "minimum": 0},
        "extra": {"type": "string", "format": "date"},
        "state": {"enum": ["new", "paid"]},
    },
}
TRUTH = {
    "type": "object",
    "required": ["id"],
    "properties": {"id": {"type": "integer", "minimum": 0}, "extra": {"type": "string"}, "state": {"enum": ["new", "paid"]}},
}
CONFIDENCES = {"/required/0": 0.9, "/required/1": 0.6, "/properties/id/minimum": 0.8, "/properties/extra/format": 0.2, "/type": 1.0}


def test_the_constraints_of_a_schema_with_their_confidence_and_correctness() -> None:
    found = metrics.judged_constraints(load_schema(INFERRED), load_schema(TRUTH), CONFIDENCES)
    # The Closed_Enum has no record and is in no bin; `type` is none of the seven kinds.
    assert found.constraints == (("bound", 0.8, True), ("format", 0.2, False), ("required", 0.6, False), ("required", 0.9, True)) and found.without_record == 1


def explanation(confidences: dict[str, float]) -> dict[str, Any]:
    record = {"technique": "baseline:required", "support": {"count": 1, "total": 1}, "confidence": 0.0}
    return {"format": 1, "records": {pointer: {**record, "confidence": confidence} for pointer, confidence in confidences.items()}}


def result(system: str, dataset: str, details: dict[str, Any], outcome: str = "schema") -> Result:
    return Result(system, system, Combination(dataset, "synthetic-8", 0, training_size=8), "default", outcome, {}, details=details)


def test_the_calibration_of_the_inferrers_results_and_its_files(tmp_path: Path) -> None:
    held = {"constraints": [["required", 0.9, True], ["required", 0.6, False], ["bound", 0.8, True], ["format", 0.2, False]], "without_record": 1}
    results = ResultSet((
        result("inferrer", "d1", {CALIBRATION: held}), result("inferrer", "d2", {CALIBRATION: {"constraints": [["required", 1.0, True]], "without_record": 0}}),
        result("inferrer", "d3", {}), result("inferrer", "d4", {}, "timeout"), result("naive_merge", "d1", {CALIBRATION: held}),
    ))  # fmt: skip
    found = calibration_of(results, 5)
    assert (found.runs, found.without_confidences, found.without_record) == (2, 1, 1) and list(found.curves) == [ALL_KINDS, *metrics.CONSTRAINT_KINDS]
    everything, required = found.curves[ALL_KINDS], found.curves["required"]
    assert [one.count for one in everything.bins] == [0, 1, 0, 1, 3] and [one.count for one in required.bins] == [0, 0, 0, 1, 2]
    assert everything.ece == pytest.approx((abs(0.2 - 0) + abs(0.6 - 0) + abs(0.9 + 0.8 + 1.0 - 3)) / 5) and found.curves["exclusion"].ece is None
    # The files: the bin rows and the errors, CSV and JSON with identical values.
    written = reporting.write_study(tmp_path, calibration_sheets(found), calibration_tables(found))
    assert [path.name for path in written] == ["bins.csv", "bins.json", "calibration.csv", "calibration.json", "summary.md", "summary.tex"]
    for name in ("bins", "calibration"):
        assert reporting.read_csv(tmp_path / f"{name}.csv") == reporting.read_json(tmp_path / f"{name}.json")
    bins, errors = reporting.read_csv(tmp_path / "bins.csv"), reporting.read_csv(tmp_path / "calibration.csv")
    assert len(bins) == 5 * 8 and bins[0] == {"kind": "all", "bin": "0", "lower": "0.0", "upper": "0.2", "count": "0", "mean_confidence": "not computable", "fraction_correct": "not computable"}
    assert bins[4]["count"] == "3" and float(bins[4]["fraction_correct"]) == 1.0 and bins[4]["upper"] == "1.0"
    assert float(errors[0]["expected_calibration_error"]) == everything.ece and errors[0]["constraints"] == "5" and errors[6]["expected_calibration_error"] == "not computable"
    assert studies.CALIBRATION_TITLE in (tmp_path / "summary.md").read_text(encoding="utf-8")


def test_what_a_run_with_an_explanation_file_stores() -> None:
    inferred, truth = load_schema(INFERRED), load_schema(TRUTH)
    assert judged(inferred, truth, None) is None and judged(inferred, truth, {"format": 99, "records": {}}) is None and judged(inferred, truth, "{ not json") is None
    assert judged(inferred, truth, {"format": 1, "records": {}}) == {"constraints": [], "without_record": 5}


# ---------------------------------------------------------------------------
# Robustness
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(("rate", "n", "count"), [(0.1, 9, 1), (0.1, 90, 10), (0.1, 100, 11), (0.5, 8, 8), (0.2, 8, 2), (0.01, 10, 1), (0.25, 10, 3), (0.2, 10, 3), (0.2, 6, 2)])
def test_the_count_of_corrupted_documents(rate: float, n: int, count: int) -> None:
    assert corrupted_count(rate, n) == count  # r·n/(1 − r) to the nearest integer, a half upward, and at least 1


def test_a_rate_outside_the_open_interval_is_refused_before_any_run(tmp_path: Path) -> None:
    for rate in (0.0, 1.0):
        with pytest.raises(ValueError, match="strictly between 0 and 1"):
            corrupted_count(rate, 10)
    assert BenchConfig.from_tables({}, tmp_path).robustness_rates == DEFAULT_RATES
    assert BenchConfig.from_tables({"robustness": {"rates": [0.3, 0.05]}}, tmp_path).robustness_rates == (0.3, 0.05)
    for bad in ([0.1, 0], [1], [1.5], [-0.1], ["0.1"], [True], [], 0.1, [0.1, 0.1]):
        with pytest.raises(ConfigError, match="robustness.rates"):
            BenchConfig.from_tables({"robustness": {"rates": bad}}, tmp_path)


def test_contamination_is_seeded_and_skipped_without_enough_documents() -> None:
    training = [canonical_bytes({"id": at}) for at in range(8)]
    pool = [{"id": str(at)} for at in range(5)]
    made = contaminate(training, pool, 0.2, "orders", 7)
    assert made is not None and (made.added, len(made.documents), made.realized) == (2, 10, 0.2)
    assert contaminate(training, pool, 0.2, "orders", 7) == made and contaminate(training, pool, 0.5, "orders", 7) is None
    others = {contaminate(training, pool, 0.2, dataset, seed).documents for dataset in ("orders", "people") for seed in range(6)}  # type: ignore[union-attr]
    assert len(others) > 1


def at(schema: Any) -> Any:
    return load_schema({"type": "object", "properties": {"a": schema}})


@pytest.mark.parametrize(
    ("clean", "contaminated", "count"),
    [
        ({"type": "integer", "minimum": 0, "maximum": 9}, {"type": "integer", "minimum": 0, "maximum": 9}, 0),
        ({"type": "integer", "minimum": 0, "maximum": 9}, {"type": "integer", "minimum": -1, "maximum": 10}, 2),  # two widened bounds
        ({"type": "integer", "minimum": 0, "maximum": 9}, {"type": "integer", "minimum": 1, "maximum": 8}, 0),  # tightened
        ({"type": "integer", "minimum": 0}, {"type": "integer"}, 1),  # absent
        ({"type": "integer"}, {"type": ["integer", "string"]}, 1),  # an added JSON type
        ({"type": "integer"}, {"anyOf": [{"type": "integer"}, {"type": "null"}]}, 1),  # the same, as a union
        ({"type": ["integer", "string"]}, {"type": "string"}, 0),
        ({"enum": ["a", "b"]}, {"enum": ["a", "b", "c"]}, 1),  # an added `enum` member
        ({"enum": ["a", "b"]}, {"enum": ["b"]}, 0),
        ({"const": "a"}, {"enum": ["a", "b"]}, 1),
        ({"type": "string", "format": "date", "minLength": 2}, {"type": "string", "minLength": 1}, 2),
        ({"type": "object", "required": ["x", "y"], "additionalProperties": False}, {"type": "object", "required": ["y"]}, 2),
        ({"type": "object", "required": ["x"], "properties": {"x": {"type": "integer"}}}, {"type": "object", "required": ["x"], "properties": {"x": {}}}, 1),
    ],
)  # fmt: skip
def test_the_loosened_constraints_of_two_schemas(clean: Any, contaminated: Any, count: int) -> None:
    found, total = metrics.loosened(at(clean), at(contaminated))
    assert found == count and total == len(metrics.entries(at(clean))) and metrics.loosened(at(clean), at(clean))[0] == 0
