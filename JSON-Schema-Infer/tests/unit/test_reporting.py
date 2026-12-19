"""The aggregates, the results files and the summary tables (tasks 40.1 to 40.3)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench import bootstrap, reporting
from jsinfer.bench.baselines.base import BaselineInfo, Certification, Translation, UnavailableSystem
from jsinfer.bench.metrics import NO_NEGATIVES
from jsinfer.bench.reporting import (
    CERTIFICATION_TITLE, COST_TITLE, DATASETS_TITLE, INCLUSION_TITLE, NO_VALUE, NOT_APPLICABLE, NOT_AVAILABLE, OPERATOR_TITLE, PAIRED_TITLE,
    PRIMARY_TITLE, REAL_EXCLUDED_TITLE, SIZE_GROUP_TITLE, SYNTHETIC_TITLE, UNDEFINED, AggregateRow, PairedRow, Report, build_report, cell_text,
    csv_text, json_text, latex, latex_text, markdown, read_csv, read_json, sheets, tables, write_report,
)  # fmt: skip
from jsinfer.bench.runner import Combination, Excluded, Missing, Result, ResultSet
from jsinfer.bench.studies import Ablation
from jsinfer.config.run_config import RunConfiguration
from jsinfer.learn.mutations import OPERATOR_NAMES

SEED, RESAMPLES = 3, 200
INFO = BaselineInfo("1.2.3", ("--seed", "0"), {"draft": "2020-12"}, "CPython 3.14")
TIMED_OUT = Missing("timeout", "timeout")
FAILED = Missing("error", "error exit")
ABSENT = Missing("unavailable", "not installed")
NOT_LOADED = Missing("metric not computable", "the schema cannot be loaded")
NO_NEGATIVE = Missing("metric not computable", NO_NEGATIVES)


def result(system: str, dataset: str, group: str = "synthetic-10", outcome: str = "schema", configuration: str = "default", label: str | None = None, **given: Any) -> Result:
    """A result; ``given`` are its metrics, and the fields of a ``Result`` when the name is one."""
    fields = {name: given.pop(name) for name in ("detail", "details", "certification", "translation", "repairs", "info", "fold") if name in given}
    size = int(group.rpartition("-")[2]) if group.startswith("synthetic-") else None
    combination = Combination(dataset, group, SEED, training_size=size, fold=fields.pop("fold", None))
    return Result(system, label or system, combination, configuration, outcome, given, **{"info": INFO, **fields})


def aggregate(report: Report, system: str, metric: str, group: str = "synthetic-10", configuration: str = "default") -> AggregateRow:
    (row,) = [row for row in report.aggregates if (row.group, row.unit.key, row.metric) == (group, (system, configuration), metric)]
    return row


def paired(report: Report, system: str, metric: str, group: str = "synthetic-10", configuration: str = "default") -> PairedRow:
    (row,) = [row for row in report.paired if (row.group, row.unit.key, row.metric) == (group, (system, configuration), metric)]
    return row


def synthetic(*results: Result, **more: Any) -> ResultSet:
    return ResultSet(tuple(results), **more)


# ---------------------------------------------------------------------------
# 40.1
# ---------------------------------------------------------------------------


def test_undefined_and_missing_values_are_left_out_of_the_mean_and_counted() -> None:
    found = synthetic(
        result("inferrer", "d1", recall=1.0),
        result("inferrer", "d2", recall=0.5),
        result("inferrer", "d3", recall=None),
        result("inferrer", "d4", outcome="error exit", recall=FAILED),
        result("inferrer", "d5", recall=NOT_LOADED),
        result("inferrer", "d6", outcome="timeout", recall=TIMED_OUT),
        result("inferrer", "d7", outcome="invalid output", recall=Missing("error", "invalid output")),
    )
    report = build_report(SEED, RESAMPLES, synthetic=found)
    row = aggregate(report, "inferrer", "recall")
    expected = bootstrap.mean_ci([1.0, 0.5], RESAMPLES, bootstrap.stream(SEED, "recall", "synthetic-10", "inferrer"))
    assert (row.mean, row.count, row.lower, row.upper) == (0.75, 2, expected.lower, expected.upper) and 0.5 <= row.lower <= row.upper <= 1.0
    assert (row.undefined, row.missing, row.not_available, row.results) == (1, 4, 0, 7)
    assert (row.timeouts, row.failures, row.missing_combinations) == (1, 2, 3)
    assert row.cells() == {
        "group": "synthetic-10", "system": "inferrer", "configuration": "default", "label": "inferrer", "status": "available", "detail": "",
        "metric": "recall", "mean": 0.75, "count": 2, "interval_lower": expected.lower, "interval_upper": expected.upper, "undefined": 1, "missing": 4,
        "not_available": 0, "results": 7, "timeouts": 1, "failures": 2, "missing_combinations": 3,
    }  # fmt: skip
    # The interval is that of the seed and of nothing else that is reported.
    assert aggregate(build_report(SEED, RESAMPLES, synthetic=synthetic(*found.results[:2])), "inferrer", "recall").lower == row.lower
    assert aggregate(build_report(SEED + 1, RESAMPLES, synthetic=found), "inferrer", "recall").mean == 0.75
    assert report.groups == ("synthetic-10",) and [unit.name for unit in report.units] == ["inferrer"] and report.paired == ()


def test_a_pair_is_dropped_when_one_side_returned_no_schema() -> None:
    mine = [result("inferrer", f"d{at}", recall=value, size=10.0) for at, value in enumerate((0.9, 0.8, 0.7, 0.6, 0.5))]
    theirs = [
        result("base", "d0", recall=0.5, size=4.0),
        result("base", "d1", outcome="timeout", recall=TIMED_OUT, size=TIMED_OUT),
        result("base", "d2", recall=0.3, size=None),
        result("base", "d3", recall=0.25, size=6.0),
        result("base", "d4", outcome="error exit", recall=0.0, size=0.0),  # a failed run has no value, whatever is written for it
        result("base", "d5", recall=0.0, size=0.0),
    ]
    mine.append(result("inferrer", "d5", outcome="certification failed", recall=1.0, size=100.0))  # and so on the side of the Inferrer
    report = build_report(SEED, RESAMPLES, synthetic=synthetic(*(one for pair in zip(mine, theirs, strict=True) for one in pair)))
    row = paired(report, "base", "recall")
    assert row.pairs == 3 and row.mean_difference == pytest.approx((0.4 + 0.4 + 0.35) / 3) and row.lower <= row.mean_difference <= row.upper
    assert row.p_value == 0.0 and row.lower > 0  # every resample has the Inferrer ahead
    assert row.technique == "" and row.disabled == ()
    expected = bootstrap.paired_test([0.9, 0.7, 0.6], [0.5, 0.3, 0.25], RESAMPLES, bootstrap.stream(SEED, "recall", "synthetic-10", "inferrer against base"))
    assert (row.lower, row.upper) == (expected.lower, expected.upper)
    size = paired(report, "base", "size")
    assert (size.pairs, size.mean_difference) == (2, 5.0)
    assert [(row.unit.system, row.metric) for row in report.paired] == [("base", "recall"), ("base", "size")]
    assert aggregate(report, "base", "recall").count == 4 and aggregate(report, "base", "recall").mean == pytest.approx(1.05 / 4)
    assert (aggregate(report, "inferrer", "recall").count, aggregate(report, "inferrer", "recall").failures) == (5, 1)
    assert (aggregate(report, "base", "recall").timeouts, aggregate(report, "base", "recall").failures) == (1, 1)
    # Without the Inferrer under the default Run_Configuration there is nothing to compare with.
    assert build_report(SEED, RESAMPLES, synthetic=synthetic(*theirs)).paired == ()


def test_one_contributing_dataset_has_a_mean_and_no_interval() -> None:
    found = synthetic(
        result("inferrer", "d1", recall=0.25), result("base", "d1", recall=0.5),
        result("inferrer", "d2", recall=None), result("base", "d2", recall=1.0),
    )  # fmt: skip
    report = build_report(SEED, RESAMPLES, synthetic=found)
    row = aggregate(report, "inferrer", "recall")
    assert (row.mean, row.count, row.lower, row.upper, row.undefined) == (0.25, 1, None, None, 1)
    assert (row.cells()["interval_lower"], row.cells()["interval_upper"]) == (NO_VALUE, NO_VALUE)
    test = paired(report, "base", "recall")
    assert (test.pairs, test.mean_difference, test.lower, test.upper, test.p_value) == (1, -0.25, None, None, None)
    assert test.cells()["p_value"] == NO_VALUE and test.cells()["mean_difference"] == -0.25
    nothing = aggregate(build_report(SEED, RESAMPLES, synthetic=synthetic(result("inferrer", "d1", recall=None))), "inferrer", "recall")
    assert (nothing.mean, nothing.count, nothing.cells()["mean"]) == (None, 0, NO_VALUE)


RECORDS = {
    "small": {"n": 2, "folds": 2, "excluded_documents": 0, "negatives": "generated", "negative_documents": 7, "no_negatives": "", "size_group": "2"},
    "bare": {"n": 4, "folds": 4, "excluded_documents": 3, "negatives": "none", "negative_documents": 0, "no_negatives": "no operator applies", "size_group": "3 to 5"},
    "wide": {"n": 5, "folds": 5, "excluded_documents": 1, "negatives": "supplied", "negative_documents": 2, "no_negatives": "", "size_group": "3 to 5"},
}  # fmt: skip


def real_set() -> ResultSet:
    results = [
        result("inferrer", "small", "real", recall=1.0, negative_rejection=0.5, harmonic=2 / 3),
        result("base", "small", "real", recall=0.5, negative_rejection=1.0, harmonic=2 / 3),
        result("inferrer", "bare", "real", recall=0.75, negative_rejection=NO_NEGATIVE, harmonic=NO_NEGATIVE),
        result("base", "bare", "real", recall=0.25, negative_rejection=NO_NEGATIVE, harmonic=NO_NEGATIVE),
        result("inferrer", "wide", "real", recall=0.5, negative_rejection=1.0, harmonic=2 / 3),
        result("base", "wide", "real", outcome="timeout", detail="fold 1: too slow", recall=TIMED_OUT, negative_rejection=TIMED_OUT, harmonic=TIMED_OUT),
    ]
    excluded = (Excluded("gone", "the documents cannot be read"), Excluded("wide", "parse failure", "", "wide.jsonl:3"), Excluded("one", "fewer than 2 positive documents remain", "1 remain"))
    return ResultSet(tuple(results), excluded=excluded, datasets=RECORDS)


def test_a_dataset_without_negative_documents_contributes_its_recall_only() -> None:
    report = build_report(SEED, RESAMPLES, real=real_set())
    assert report.groups == ("real", "real, 2 documents", "real, 3 to 5 documents")
    recall, rejection = aggregate(report, "inferrer", "recall", "real"), aggregate(report, "inferrer", "negative_rejection", "real")
    assert (recall.mean, recall.count, recall.not_available, recall.missing) == (0.75, 3, 0, 0)
    assert (rejection.mean, rejection.count, rejection.not_available, rejection.missing, rejection.undefined) == (0.75, 2, 1, 0, 0)
    harmonic = aggregate(report, "base", "harmonic", "real")
    assert (harmonic.count, harmonic.not_available, harmonic.missing, harmonic.timeouts, harmonic.missing_combinations) == (1, 1, 1, 1, 1)
    assert (paired(report, "base", "recall", "real").pairs, paired(report, "base", "negative_rejection", "real").pairs) == (2, 1)
    # The size groups hold the datasets of their size, and nothing else.
    assert aggregate(report, "inferrer", "recall", "real, 2 documents").results == 1
    middle = aggregate(report, "inferrer", "negative_rejection", "real, 3 to 5 documents")
    assert (middle.results, middle.count, middle.not_available, middle.mean) == (2, 1, 1, 1.0)
    assert paired(report, "base", "recall", "real, 3 to 5 documents").pairs == 1
    rows = {(row["system"], row["dataset"]): row for row in report.per_dataset.rows}
    assert len(rows) == 6 == len(report.per_dataset.rows)  # exactly one result per system and Real_Dataset
    assert rows["inferrer", "bare"]["negative_rejection"] == NOT_AVAILABLE and rows["inferrer", "bare"]["recall"] == 0.75
    assert rows["base", "wide"]["harmonic"] == "missing: timeout" and rows["base", "wide"]["status"] == "timeout" and rows["base", "wide"]["detail"] == "fold 1: too slow"
    assert {name: rows["inferrer", "bare"][name] for name in ("n", "folds", "excluded_documents", "negatives", "size_group")} == {"n": 4, "folds": 4, "excluded_documents": 3, "negatives": "none", "size_group": "3 to 5"}
    assert [(row.dataset, row.n, row.folds, row.excluded_documents, row.negatives, row.no_negatives, row.size_group) for row in report.datasets] == [
        ("small", 2, 2, 0, "generated", "", "2"), ("bare", 4, 4, 3, "none", "no operator applies", "3 to 5"), ("wide", 5, 5, 1, "supplied", "", "3 to 5"),
    ]  # fmt: skip
    assert [(row.benchmark, row.id, row.document, row.reason) for row in report.excluded] == [
        ("real", "gone", "", "the documents cannot be read"), ("real", "wide", "wide.jsonl:3", "parse failure"), ("real", "one", "", "fewer than 2 positive documents remain"),
    ]  # fmt: skip


def certification(state: str, differences: int | str = "not checked", seconds: float = 0.0) -> Certification:
    return Certification(state, 10, 1, differences, seconds, "verdict-difference" if state == "failed" else "")


def test_the_certification_counts_of_a_group() -> None:
    found = synthetic(
        result("inferrer", "d1", certification=certification("certified", seconds=0.5), recall=1.0),
        result("inferrer", "d2", certification=certification("certified", 0, 0.25), recall=1.0),
        result("inferrer", "d3", outcome="certification failed", certification=certification("failed", 3, 1.0), recall=FAILED),
        result("inferrer", "d4", certification=certification("skipped"), recall=1.0),
        result("inferrer", "d5", outcome="error exit", recall=FAILED),
        result("base", "d1", recall=1.0),
        result("inferrer", "d1", "synthetic-100", certification=certification("certified", seconds=2.0), recall=1.0),
    )
    report = build_report(SEED, RESAMPLES, synthetic=found)
    first, second = report.certification
    assert (first.group, first.unit.system, first.runs, first.certified, first.failed, first.skipped, first.verdict_differences, first.seconds) == ("synthetic-10", "inferrer", 5, 2, 1, 1, 3, 1.75)
    # No run was cross-checked: that is reported as such, and never as no difference.
    assert (second.group, second.runs, second.certified, second.failed, second.skipped, second.verdict_differences, second.seconds) == ("synthetic-100", 1, 1, 0, 0, "not checked", 2.0)
    assert second.cells()["verdict_differences"] == "not checked" and first.cells()["verdict_differences"] == 3
    rows = {(row["dataset"], row["group"], row["system"]): row for row in report.per_schema.rows}
    assert [rows["d3", "synthetic-10", "inferrer"][name] for name in ("certified", "certification_failed", "certification_skipped", "verdict_differences", "certification_seconds")] == [0, 1, 0, 3, 1.0]
    assert rows["d1", "synthetic-100", "inferrer"]["verdict_differences"] == "not checked" and rows["d1", "synthetic-10", "base"]["certified"] == ""
    assert rows["d5", "synthetic-10", "inferrer"]["certified"] == ""


def test_the_certification_of_a_real_dataset_counts_its_folds() -> None:
    runs = [result("inferrer", "small", "real", fold=fold, certification=certification("certified", seconds=0.5), repairs=(f"/p{fold}",), translation=Translation("draft-07" if fold else "2020-12", bool(fold), (("definitions", "/definitions", "/$defs"),), (("/x", "dependencies"),)), recall=1.0) for fold in range(2)]
    runs.append(result("base", "small", "real", fold=0, recall=1.0))
    results = [
        result("inferrer", "small", "real", details={"folds": [run.key for run in runs[:2]]}, recall=1.0),
        result("base", "small", "real", details={"folds": [runs[2].key]}, recall=1.0),
    ]
    report = build_report(SEED, RESAMPLES, real=ResultSet(tuple(results), datasets=RECORDS, runs=tuple(runs)))
    assert [(row.group, row.unit.system, row.runs, row.certified, row.seconds) for row in report.certification] == [("real", "inferrer", 2, 2, 1.0), ("real, 2 documents", "inferrer", 2, 2, 1.0)]
    mine, theirs = report.per_dataset.rows
    assert (mine["certified"], mine["certification_seconds"], mine["source_draft"], mine["draft_from_configuration"]) == (2, 1.0, "2020-12, draft-07", "yes")
    assert json.loads(mine["repairs"]) == ["/p0", "/p1"] and json.loads(mine["translated"]) == [["definitions", "/definitions", "/$defs"]]
    assert json.loads(mine["unsupported"]) == [["/x", "dependencies"]]
    assert (theirs["certified"], theirs["source_draft"], theirs["repairs"]) == ("", "", "[]")
    assert (mine["version"], json.loads(mine["arguments"]), json.loads(mine["options"]), mine["runtime"]) == ("1.2.3", ["--seed", "0"], {"draft": "2020-12"}, "CPython 3.14")


def test_every_statistic_has_a_stream_of_its_own() -> None:
    values = {"inferrer": (0.1, 0.35, 0.5, 0.72, 0.9, 1.0, 0.2), "base": (0.6, 0.05, 0.45, 0.3, 0.95, 0.15, 0.8)}
    results = [
        result(system, f"d{at}", group, recall=value, size=1 - value)
        for group in ("synthetic-10", "synthetic-200") for at in range(7) for system, held in values.items() for value in [held[at]]
    ]  # fmt: skip
    report = build_report(SEED, RESAMPLES, synthetic=synthetic(*results))
    intervals = set()
    for group in ("synthetic-10", "synthetic-200"):
        for metric, sign in (("recall", 1), ("size", -1)):
            for system, held in values.items():
                kept = [value if sign > 0 else 1 - value for value in held]
                expected = bootstrap.mean_ci(kept, RESAMPLES, bootstrap.stream(SEED, metric, group, system))
                row = aggregate(report, system, metric, group)
                assert (row.lower, row.upper) == (expected.lower, expected.upper), (group, metric, system)
                intervals.add((row.lower, row.upper) if sign > 0 else (1 - row.upper, 1 - row.lower))
            mine, theirs = ([value if sign > 0 else 1 - value for value in values[system]] for system in ("inferrer", "base"))
            test = bootstrap.paired_test(mine, theirs, RESAMPLES, bootstrap.stream(SEED, metric, group, "inferrer against base"))
            row = paired(report, "base", metric, group)
            assert (row.lower, row.upper, row.p_value, row.pairs) == (test.lower, test.upper, test.p_value, 7), (group, metric)
    assert len(intervals) > 4  # the same values under another metric, group or system are resampled anew


def test_the_groups_are_in_the_order_of_the_summary_whatever_the_order_of_the_results() -> None:
    schemas = synthetic(result("inferrer", "d1", "synthetic-200", recall=1.0), result("inferrer", "d1", "synthetic-10", recall=1.0), result("inferrer", "d1", "synthetic-1000", recall=1.0))
    records = {"big": {**RECORDS["small"], "size_group": "more than 30"}, "wide": RECORDS["wide"], "mid": {**RECORDS["small"], "size_group": "11 to 30"}, "small": RECORDS["small"]}
    real = ResultSet(tuple(result("inferrer", id, "real", recall=1.0) for id in records), datasets=records)
    report = build_report(SEED, RESAMPLES, schemas, real)
    assert report.groups == (
        "real", "real, 2 documents", "real, 3 to 5 documents", "real, 11 to 30 documents", "real, more than 30 documents", "synthetic-10", "synthetic-200", "synthetic-1000",
    )  # fmt: skip
    titles = [table.title for table in tables(report)]
    assert titles[:5] == [PRIMARY_TITLE, *(f"{SIZE_GROUP_TITLE}: {size}" for size in ("2 documents", "3 to 5 documents", "11 to 30 documents", "more than 30 documents"))]
    assert [title for title in titles if title.startswith(SYNTHETIC_TITLE)] == [f"{SYNTHETIC_TITLE}: training size {size}" for size in (10, 200, 1000)]
    # A report of one benchmark has no table of the other.
    only_real, only_synthetic = [table.title for table in tables(build_report(SEED, RESAMPLES, real=real))], [table.title for table in tables(build_report(SEED, RESAMPLES, schemas))]
    assert DATASETS_TITLE in only_real and REAL_EXCLUDED_TITLE in only_real and reporting.SYNTHETIC_EXCLUDED_TITLE not in only_real
    assert reporting.SYNTHETIC_EXCLUDED_TITLE in only_synthetic and DATASETS_TITLE not in only_synthetic and REAL_EXCLUDED_TITLE not in only_synthetic


def test_a_certified_system_other_than_the_reference_has_its_row_and_an_unread_schema_its_note() -> None:
    unread = Translation("draft-04", False, not_loaded="the schema has a cycle")
    found = synthetic(
        result("inferrer", "d1", recall=1.0),
        result("inferrer", "d1", configuration="tuned", certification=certification("certified", 0, 0.5), translation=unread, recall=1.0),
        result("base", "d1", translation=Translation("2020-12", False), recall=1.0),
    )
    report = build_report(SEED, RESAMPLES, synthetic=found)
    assert [(row.unit.name, row.runs, row.certified, row.verdict_differences) for row in report.certification] == [("inferrer", 1, 0, "not checked"), ("inferrer [tuned]", 1, 1, 0)]
    plain, tuned, other = report.per_schema.rows
    assert (tuned["unsupported"], tuned["source_draft"], tuned["draft_from_configuration"], tuned["translated"]) == ("not known: the schema has a cycle", "draft-04", "no", "[]")
    assert (other["unsupported"], other["source_draft"], plain["unsupported"]) == ("[]", "2020-12", "")


def counts(**given: tuple[int, int]) -> dict[str, dict[str, int]]:
    return {name: {"produced": given.get(name, (0, 0))[0], "rejected": given.get(name, (0, 0))[1]} for name in OPERATOR_NAMES}


def test_the_rejection_rate_of_each_operator_and_the_inclusion_relations() -> None:
    first, second, unused = OPERATOR_NAMES[:3]
    included = {"relation": "subset", "inferred_in_truth": {"answer": "yes"}, "truth_in_inferred": {"answer": "no"}}
    outside = {"relation": "unsupported", "cause": "fragment", "document": "truth", "construct": "multipleOf", "pointer": "/x", "detail": ""}
    broken = {"relation": "unsupported", "cause": "error", "document": "", "construct": "", "pointer": "", "detail": "boom"}
    found = synthetic(
        result("inferrer", "d1", details={"operators": counts(**{first: (4, 3), second: (2, 2)}), "inclusion": included}, recall=1.0),
        result("inferrer", "d2", details={"operators": counts(**{first: (6, 3)}), "inclusion": outside}, recall=1.0),
        result("inferrer", "d3", details={"operators": counts(**{first: (1, 1)}), "inclusion": {**outside, "document": "inferred"}}, recall=1.0),
        result("inferrer", "d4", details={"operators": counts(), "inclusion": broken}, recall=1.0),
        result("inferrer", "d5", details={"operators": counts(), "inclusion": {"relation": "undecided"}}, recall=1.0),
        result("base", "d1", outcome="error exit", recall=FAILED),
        result("base", "d2", details={"operators": counts(**{first: (6, 6)}), "inclusion": {"relation": "equivalent"}}, recall=1.0),
        result("inferrer", "d6", outcome="error exit", recall=FAILED),  # no system returned a schema for it: what was produced is in its record alone
        datasets={
            "d1": {"negatives_by_operator": {name: {first: 4, second: 2}.get(name, 0) for name in OPERATOR_NAMES}}, "d2": {"negatives_by_operator": {first: 6}},
            "d6": {"negatives_by_operator": {first: 5}},
        },
    )
    report = build_report(SEED, RESAMPLES, synthetic=found)
    rows = {(row.unit.system, row.operator): row for row in report.operators}
    assert len(report.operators) == 2 * len(OPERATOR_NAMES)
    # d3 has no record of its own: what its results say was produced is counted.
    assert (rows["inferrer", first].produced, rows["inferrer", first].judged, rows["inferrer", first].rejected, rows["inferrer", first].rate) == (16, 11, 7, 7 / 11)
    assert (rows["inferrer", second].produced, rows["inferrer", second].rate) == (2, 1.0)
    assert (rows["inferrer", unused].produced, rows["inferrer", unused].rate, rows["inferrer", unused].cells()["rejection_rate"]) == (0, NOT_APPLICABLE, NOT_APPLICABLE)
    # A system is judged on the Negative_Documents of the schemas it returned a schema for.
    assert (rows["base", first].produced, rows["base", first].judged, rows["base", first].rejected, rows["base", first].rate) == (16, 6, 6, 1.0)
    assert (rows["base", second].produced, rows["base", second].judged, rows["base", second].rate) == (2, 0, NO_VALUE)

    relations = {(row.unit.system, row.relation, row.cause): row for row in report.inclusion}
    assert [(row.relation, row.cause, row.count, row.pairs) for row in report.inclusion if row.unit.system == "inferrer"] == [
        ("equivalent", "", 0, 5), ("subset", "", 1, 5), ("superset", "", 0, 5), ("incomparable", "", 0, 5), ("undecided", "", 1, 5), ("unsupported", "", 3, 5),
        ("unsupported", "error", 1, 5), ("unsupported", "fragment: multipleOf", 2, 5),
    ]  # fmt: skip
    assert relations["inferrer", "unsupported", ""].share == 0.6 and relations["inferrer", "unsupported", "fragment: multipleOf"].cells()["share"] == 0.4
    assert (relations["base", "equivalent", ""].count, relations["base", "equivalent", ""].pairs, relations["base", "equivalent", ""].share) == (1, 1, 1.0)
    schema = {(row["system"], row["dataset"]): row for row in report.per_schema.rows}
    assert (schema["inferrer", "d2"]["inclusion"], schema["base", "d1"]["inclusion"], schema["inferrer", "d1"]["training_size"]) == ("unsupported", "", 10)


def test_an_ablation_reports_the_ablated_minus_the_default_configuration() -> None:
    config = RunConfiguration.resolve()
    ablations = [Ablation("decide.mdl", ("decide.mdl", "structure.hybrid_record_map"), config), Ablation("values.enums", ("values.enums",), config)]
    found = synthetic(
        result("inferrer", "d1", recall=0.75, certification=certification("certified")), result("inferrer", "d2", recall=0.5),
        result("inferrer", "d1", configuration="without decide.mdl", label="jsinfer without decide.mdl", recall=0.5),
        result("inferrer", "d2", configuration="without decide.mdl", label="jsinfer without decide.mdl", recall=0.0),
        result("inferrer", "d1", configuration="without values.enums", label="jsinfer without values.enums", recall=0.75),
        result("inferrer", "d2", configuration="without values.enums", label="jsinfer without values.enums", outcome="timeout", recall=TIMED_OUT),
    )  # fmt: skip
    report = build_report(SEED, RESAMPLES, synthetic=found, ablation=ablations)
    assert report.ablation and [unit.name for unit in report.units] == ["inferrer", "inferrer [without decide.mdl]", "inferrer [without values.enums]"]
    row = paired(report, "inferrer", "recall", configuration="without decide.mdl")
    assert (row.pairs, row.mean_difference, row.technique, row.disabled) == (2, -0.375, "decide.mdl", ("decide.mdl", "structure.hybrid_record_map"))
    assert row.upper < 0 and row.p_value == 0.0
    assert row.cells()["ablated_technique"] == "decide.mdl" and row.cells()["disabled_techniques"] == "decide.mdl structure.hybrid_record_map"
    assert paired(report, "inferrer", "recall", configuration="without values.enums").pairs == 1
    assert aggregate(report, "inferrer", "recall", configuration="without decide.mdl").mean == 0.25 and report.certification == ()
    rows = {(row["configuration"], row["dataset"]): row for row in report.per_schema.rows}
    assert (rows["default", "d1"]["ablated_technique"], rows["default", "d1"]["disabled_techniques"]) == ("", "")
    assert rows["without decide.mdl", "d2"]["disabled_techniques"] == "decide.mdl structure.hybrid_record_map" and rows["without values.enums", "d2"]["ablated_technique"] == "values.enums"
    (table,) = [table for table in tables(report) if table.title.startswith(reporting.ABLATION_TITLE)]
    assert table.rows[0][:3] == ("decide.mdl", "decide.mdl, structure.hybrid_record_map", "recall") and table.rows[0][3] == "-0.375"
    assert not any(table.title.startswith(PAIRED_TITLE) for table in tables(report))


# ---------------------------------------------------------------------------
# 40.2
# ---------------------------------------------------------------------------


def both() -> Report:
    first = OPERATOR_NAMES[0]
    absent = UnavailableSystem("absent", "absent_system & 50% #1", "not installed")
    schemas = synthetic(
        result("inferrer", "d_1", recall=0.1 + 0.2, harmonic=None, details={"operators": counts(**{first: (3, 1)}), "inclusion": {"relation": "subset"}}, certification=certification("certified")),
        result("base", "d_1", outcome="timeout", recall=TIMED_OUT, harmonic=TIMED_OUT),
        result("absent", "d_1", outcome="unavailable", label=absent.label, detail=absent.reason, info=None, recall=ABSENT, harmonic=ABSENT),
        result("inferrer", "d_1", "synthetic-200", recall=1.0, harmonic=1e-7),
        result("base", "d_1", "synthetic-200", recall=NOT_LOADED, harmonic=5.0),
        result("absent", "d_1", "synthetic-200", outcome="unavailable", label=absent.label, detail=absent.reason, info=None, recall=ABSENT, harmonic=ABSENT),
        unavailable=(absent,), excluded=(Excluded("odd", "excluded from synthetic generation", "is partially supported"),),
    )  # fmt: skip
    real = real_set()
    added = tuple(result("absent", id, "real", outcome="unavailable", label=absent.label, detail=absent.reason, info=None, recall=ABSENT) for id in RECORDS)
    return build_report(SEED, RESAMPLES, synthetic=schemas, real=ResultSet((*real.results, *added), (absent,), real.excluded, real.datasets))


def test_the_csv_and_the_json_file_of_a_sheet_hold_the_same_values(tmp_path: Path) -> None:
    report = both()
    written = write_report(tmp_path / "out", report)
    names = ["per-dataset", "per-schema", "aggregates", "paired", "operators", "inclusion", "certification", "datasets", "excluded"]
    assert [path.name for path in written] == [f"{name}.{kind}" for name in names for kind in ("csv", "json")] + ["summary.md", "summary.tex"]
    assert sorted(path.name for path in (tmp_path / "out").iterdir()) == sorted(path.name for path in written)  # and no file is left half written
    for sheet in sheets(report):
        from_csv, from_json = read_csv(tmp_path / "out" / f"{sheet.name}.csv"), read_json(tmp_path / "out" / f"{sheet.name}.json")
        assert from_csv == from_json == [{column: cell_text(row[column]) for column in sheet.columns} for row in sheet.rows], sheet.name
        assert list(from_csv[0]) == list(sheet.columns) and json.loads(json_text(sheet))["columns"] == list(sheet.columns)
    schema = {(row["system"], row["group"]): row for row in read_csv(tmp_path / "out" / "per-schema.csv")}
    held = json.loads((tmp_path / "out" / "per-schema.json").read_text(encoding="utf-8"))["rows"]
    # A number has one text, and a value that is no number is one of the literal values.
    assert schema["inferrer", "synthetic-10"]["recall"] == "0.30000000000000004" and held[0]["recall"] == 0.1 + 0.2
    assert schema["inferrer", "synthetic-200"]["harmonic"] == "1e-07" and schema["inferrer", "synthetic-200"]["recall"] == "1.0"
    assert schema["inferrer", "synthetic-10"]["harmonic"] == UNDEFINED and schema["base", "synthetic-10"]["recall"] == "missing: timeout"
    assert schema["base", "synthetic-200"]["recall"] == "missing: metric not computable" and schema["absent", "synthetic-10"]["recall"] == "missing: unavailable"
    assert schema["inferrer", "synthetic-10"]["seed"] == "3" and held[0]["seed"] == 3 and schema["inferrer", "synthetic-10"]["configuration"] == "default"
    assert {row["rejection_rate"] for row in read_csv(tmp_path / "out" / "operators.csv")} >= {NOT_APPLICABLE, NO_VALUE, "0.3333333333333333"}
    assert NOT_AVAILABLE in {row["negative_rejection"] for row in read_json(tmp_path / "out" / "per-dataset.json")}
    assert {"not checked"} == {row["verdict_differences"] for row in read_csv(tmp_path / "out" / "certification.csv") if row["status"] == "available"}
    assert len({UNDEFINED, "missing: timeout", NOT_APPLICABLE, NOT_AVAILABLE, NO_VALUE, "not checked"}) == 6
    # Written again, a file is replaced.
    (tmp_path / "out" / "aggregates.csv").write_text("old", encoding="utf-8")
    assert write_report(tmp_path / "out", report) == written and (tmp_path / "out" / "aggregates.csv").read_text(encoding="utf-8") == csv_text(sheets(report)[2])


def test_an_unavailable_system_is_in_every_results_file() -> None:
    for sheet in sheets(both()):
        if "system" not in sheet.columns:
            assert sheet.name in ("datasets", "excluded")
            continue
        rows = [row for row in sheet.rows if row["system"] == "absent"]
        assert rows and all((row["status"], row["detail"], row["label"]) == ("unavailable", "not installed", "absent_system & 50% #1") for row in rows), sheet.name
    # Also when nothing was run, and so no result names it.
    empty = build_report(SEED, RESAMPLES, synthetic=ResultSet((), (UnavailableSystem("absent", "Absent", "no Java runtime"),)))
    assert [unit.status for unit in empty.units] == ["unavailable"] and empty.groups == ()
    for sheet in sheets(empty):
        if "system" in sheet.columns:
            assert [(row["system"], row["configuration"], row["status"], row["detail"]) for row in sheet.rows] == [("absent", "default", "unavailable", "no Java runtime")], sheet.name
            assert all(row[column] == "" for row in sheet.rows for column in sheet.columns if column not in ("system", "configuration", "label", "status", "detail"))
    assert [sheet.name for sheet in sheets(empty)] == ["per-schema", "aggregates", "paired", "operators", "inclusion", "certification", "datasets", "excluded"]


@pytest.mark.parametrize("value", [True, None, float("nan"), float("inf"), ("a",)])
def test_what_is_no_cell_is_refused(value: Any) -> None:
    with pytest.raises((TypeError, ValueError)):
        cell_text(value)
    with pytest.raises((TypeError, ValueError)):
        json_text(reporting.Sheet("x", ("a",), ({"a": value},)))


def test_the_text_of_a_cell() -> None:
    assert [cell_text(value) for value in (3, 3.0, -0.0, 1e22, 10**30, "3", "", "a,b\n\"c\"")] == ["3", "3.0", "-0.0", "1e+22", "1" + "0" * 30, "3", "", "a,b\n\"c\""]
    sheet = reporting.Sheet("x", ("a", "b"), ({"a": "a,b\n\"c\" \r\n d", "b": 2.5}, {"a": " lead", "b": "é\u2028"}))
    assert csv_text(sheet) == 'a,b\n"a,b\n""c"" \r\n d",2.5\n lead,é\u2028\n'


# ---------------------------------------------------------------------------
# 40.3
# ---------------------------------------------------------------------------


def test_the_tables_of_the_real_datasets_come_first_in_both_formats() -> None:
    report = both()
    found = tables(report)
    titles = [table.title for table in found]
    assert titles[:3] == [PRIMARY_TITLE, f"{SIZE_GROUP_TITLE}: 2 documents", f"{SIZE_GROUP_TITLE}: 3 to 5 documents"]
    assert titles[3:5] == [DATASETS_TITLE, REAL_EXCLUDED_TITLE]
    first = titles.index(f"{SYNTHETIC_TITLE}: training size 10")
    assert titles[first : first + 2] == [f"{SYNTHETIC_TITLE}: training size 10", f"{SYNTHETIC_TITLE}: training size 200"]
    real = [COST_TITLE, f"{PAIRED_TITLE}", f"{COST_TITLE}: 2 documents", f"{PAIRED_TITLE}: 2 documents", f"{COST_TITLE}: 3 to 5 documents"]
    assert all(title.startswith(("Real_Dataset", COST_TITLE, PAIRED_TITLE, CERTIFICATION_TITLE)) for title in titles[:first]) and not any("training size" in title for title in titles[:first])
    assert [title for title in titles[5:first] if title in real] == [title for title in real if title in titles] and PAIRED_TITLE in titles[5:first]
    assert all("training size" in title or title.startswith("Held_Out_Schemas") for title in titles[first:])
    assert [title for title in titles[first:] if title.endswith("training size 10")][1:] == [f"{name}: training size 10" for name in (OPERATOR_TITLE, INCLUSION_TITLE, PAIRED_TITLE, CERTIFICATION_TITLE)]
    assert "(primary comparison)" in PRIMARY_TITLE and "(primary comparison)" in SIZE_GROUP_TITLE and "primary" not in SYNTHETIC_TITLE
    for text, mark in ((markdown(found), "## {}\n"), (latex(found), "\\caption{{{}}}\\\\\n")):
        places = [text.index(mark.format(latex_text(title) if "caption" in mark else title)) for title in titles]
        assert places == sorted(places) and len(set(places)) == len(places)
        assert text.count("## " if "caption" not in mark else "\\begin{longtable}") == len(titles)


def test_the_tables_show_the_counts_and_the_unavailable_system() -> None:
    report = both()
    found = {table.title: table for table in tables(report)}
    primary = found[PRIMARY_TITLE]
    assert primary.columns == ("System", "Metric", "Mean", "95% interval", "Contributing", "Undefined", "Missing", "Not available", "Timeouts", "Failures", "Missing combinations")
    rows = {(row[0], row[1]): row for row in primary.rows}
    assert rows["inferrer", "negative_rejection"][2:] == ("0.75", rows["inferrer", "negative_rejection"][3], "2", "0", "0", "1", "0", "0", "0")
    assert rows["inferrer", "negative_rejection"][3].startswith("[") and rows["base", "harmonic"][2:] == ("0.6667", NO_VALUE, "1", "0", "1", "1", "1", "0", "1")
    marked = ("absent_system & 50% #1", "unavailable (not installed)")
    for table in found.values():
        if table.columns[0] in ("Real_Dataset", "Reason"):
            assert table.note == "absent_system & 50% #1 is unavailable (not installed)."
        else:
            assert table.rows[-1][:2] == marked and set(table.rows[-1][2:]) == {""} and len(table.rows[-1]) == len(table.columns), table.title
            assert [row[0] for row in table.rows].count(marked[0]) == 1
    assert found[DATASETS_TITLE].rows[1] == ("bare", "4", "4", "3", "none (no operator applies)", "3 to 5")
    assert found[REAL_EXCLUDED_TITLE].rows == (("fewer than 2 positive documents remain", "1"), ("the documents cannot be read", "1"))
    assert found[reporting.SYNTHETIC_EXCLUDED_TITLE].rows == (("excluded from synthetic generation", "1"),)
    assert found[f"{CERTIFICATION_TITLE}: training size 10"].rows[0] == ("inferrer", "1", "1", "0", "0", "not checked", "0.000")
    # The Inferrer has its row also where no run of it has a record: that none was certified is then visible.
    assert found[CERTIFICATION_TITLE].rows[0] == ("inferrer", "3", "0", "0", "0", "not checked", "0.000") and len(found[CERTIFICATION_TITLE].rows) == 2
    inclusion = found[f"{INCLUSION_TITLE}: training size 10"]
    assert inclusion.columns == ("System", "Pairs", "Equivalent", "Subset", "Superset", "Incomparable", "Undecided", "Unsupported", "Unsupported, by cause")
    assert inclusion.rows[0] == ("inferrer", "1", "0 (0.0%)", "1 (100.0%)", "0 (0.0%)", "0 (0.0%)", "0 (0.0%)", "0 (0.0%)", "")
    operators = found[f"{OPERATOR_TITLE}: training size 10"]
    assert operators.rows[0] == ("inferrer", OPERATOR_NAMES[0], "3", "3", "1", "0.3333") and operators.rows[1][2:] == ("0", "0", "0", NOT_APPLICABLE)
    text = markdown(list(found.values()))
    assert "| absent_system & 50% #1 | unavailable (not installed) |" in text and f"## {PRIMARY_TITLE}\n\n| System | Metric |" in text
    assert "|" + " --- |" * 11 + "\n| inferrer | recall | 0.75 |" in text


def test_latex_escapes_labels_and_identifiers() -> None:
    assert latex_text("a_b & 50% #1 $x$ {y} ~z ^w \\v [u] <t> |s|") == (
        r"a\_b \& 50\% \#1 \$x\$ \{y\} \textasciitilde{}z \textasciicircum{}w \textbackslash{}v {[}u{]} \textless{}t\textgreater{} \textbar{}s\textbar{}"
    )
    assert latex_text(" two\nlines\t here ") == "two lines here"
    report = both()
    text = latex(tables(report))
    assert r"absent\_system \& 50\% \#1 & unavailable (not installed) & " in text and "absent_system" not in text
    assert r"\noindent absent\_system \& 50\% \#1 is unavailable (not installed).\par" in text
    assert text.startswith("% The tables need \\usepackage{longtable}.\n") and text.count("\\begin{longtable}") == text.count("\\end{longtable}")
    assert "\\begin{longtable}{lllllllllll}\n\\caption{Real\\_Dataset results (primary comparison)}\\\\\n\\hline\nSystem & Metric & Mean & 95\\% interval & " in text
    assert "inferrer & negative\\_rejection & 0.75 & {[}" in text
    datasets = build_report(SEED, RESAMPLES, real=ResultSet((result("inferrer", "data_set#1|x", "real", recall=1.0),), datasets={"data_set#1|x": RECORDS["small"]}))
    assert "data\\_set\\#1\\textbar{}x & 2 & 2 & 0 & generated & 2 \\\\" in latex(tables(datasets))
    assert "| data_set#1\\|x | 2 | 2 | 0 | generated | 2 |" in markdown(tables(datasets))
