"""Property 58: Results serialization and aggregation (Requirements 34.9, 35.8, 35.12).

Result sets of several systems over the Held_Out_Schemas of two training sizes and over Real_Datasets of several
size groups, with numbers, undefined values, values missing for each reason, timeouts, failures, and unavailable
systems, under arbitrary labels and identifiers:

- the CSV text and the JSON text of every results file hold the same rows of the same values, and those are the
  rows of the report;
- the mean of a metric for a system and a Dataset_Group is over the results that returned a schema and have a
  number; what is undefined, missing, or not available is left out and counted, and so are the timeouts and the
  failures of the system in the group;
- the paired comparison of a system with the Inferrer is over exactly the datasets for which both returned a schema
  and both have a number.
"""

from __future__ import annotations

import math
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.baselines.base import FAILURE_KINDS, TIMEOUT, UnavailableSystem
from jsinfer.bench.metrics import NO_NEGATIVES
from jsinfer.bench.real import LARGEST_GROUP, SIZE_GROUPS
from jsinfer.bench.reporting import build_report, cell_text, csv_text, groups_of, json_text, parse_csv, parse_json, sheets, size_group_name
from jsinfer.bench.runner import Combination, Missing, Result, ResultSet

METRICS = ("recall", "negative_rejection")
FAILURES = tuple(kind for kind in FAILURE_KINDS if kind != TIMEOUT)
SIZES = (*(name for _, name in SIZE_GROUPS), LARGEST_GROUP)
texts = st.text(st.characters(exclude_categories=("Cs",), exclude_characters="\x00"), max_size=8)
numbers = st.one_of(st.floats(0, 1), st.floats(-1e9, 1e9, allow_nan=False), st.integers(-3, 3).map(float))
values = st.one_of(numbers, st.none(), st.just(Missing("metric not computable", "the schema cannot be loaded")), st.just(Missing("metric not computable", NO_NEGATIVES)))


@st.composite
def result_sets(draw: st.DrawFn, real: bool) -> ResultSet:
    names = ["inferrer", *draw(st.lists(st.sampled_from(["naive_merge", "jsonoid", "recg", "other"]), unique=True, max_size=3))]
    labels = {name: draw(texts) for name in names}
    absent = {name: draw(texts.filter(bool)) for name in names if draw(st.integers(0, 5)) == 0}
    datasets = draw(st.lists(texts, unique=True, max_size=5))
    groups = ["real"] if real else draw(st.lists(st.sampled_from(["synthetic-10", "synthetic-100"]), unique=True, min_size=1))
    record = {"n": 2, "folds": 2, "excluded_documents": 0, "negatives": "generated", "negative_documents": 1, "no_negatives": ""}
    recorded = {dataset: {**record, "size_group": draw(st.sampled_from(SIZES))} for dataset in datasets} if real else {}
    results = []
    for group in groups:
        for dataset in datasets:
            for name in names:
                combination = Combination(dataset, group, 0, training_size=None if real else int(group.rpartition("-")[2]))
                if name in absent:
                    reason: Any = Missing("unavailable", absent[name])
                    results.append(Result(name, labels[name], combination, "default", "unavailable", dict.fromkeys(METRICS, reason), absent[name]))
                    continue
                outcome = draw(st.sampled_from(["schema", "schema", "schema", TIMEOUT, *FAILURES]))
                if outcome == "schema":
                    metrics: dict[str, Any] = {metric: draw(values) for metric in METRICS}
                else:
                    metrics = dict.fromkeys(METRICS, Missing(TIMEOUT, TIMEOUT) if outcome == TIMEOUT else Missing("error", outcome))
                results.append(Result(name, labels[name], combination, "default", outcome, metrics, draw(texts)))
    return ResultSet(tuple(results), tuple(UnavailableSystem(name, labels[name], reason) for name, reason in absent.items()), datasets=recorded)


def number(value: Any) -> bool:
    return isinstance(value, float)


# Feature: json-schema-inference, Property 58: Results serialization and aggregation
@given(result_sets(real=False), result_sets(real=True), st.integers(0, 50), st.integers(1, 20))
def test_the_files_agree_and_the_aggregates_count_what_they_leave_out(synthetic: ResultSet, real: ResultSet, seed: int, resamples: int) -> None:
    report = build_report(seed, resamples, synthetic, real)

    # The CSV and the JSON text of a sheet hold the same values.
    for sheet in sheets(report):
        expected = [{column: cell_text(row[column]) for column in sheet.columns} for row in sheet.rows]
        assert parse_csv(csv_text(sheet)) == expected == parse_json(json_text(sheet)), sheet.name
    for found, sheet in ((synthetic, report.per_schema), (real, report.per_dataset)):
        assert sheet is not None and len(sheet.rows) == len(found.results)
        assert [(row["system"], row["dataset"], row["group"], row["status"]) for row in sheet.rows] == [(one.system, one.combination.dataset, one.combination.group, one.outcome) for one in found.results]

    members: dict[tuple[str, str], list[Result]] = {}
    for found in (real, synthetic):
        for one in found.results:
            for group in groups_of(one, found.datasets):
                members.setdefault((group, one.system), []).append(one)
    assert sorted({row.group for row in report.aggregates}) == sorted({group for group, _ in members}) == sorted(report.groups)
    assert len(report.aggregates) == len(members) * len(METRICS)
    for row in report.aggregates:
        own = members[row.group, row.unit.system]
        held = [one.metrics[row.metric] for one in own]
        kept = [value for value in held if number(value)]
        assert all(one.outcome == "schema" for one in own if number(one.metrics[row.metric]))  # no timeout and no failure is in a mean
        assert row.count == len(kept) and row.results == len(own)
        assert (row.mean is None) == (not kept) and (row.mean is None or math.isclose(row.mean, math.fsum(kept) / len(kept), rel_tol=1e-9, abs_tol=1e-9))
        assert (row.lower is None) == (len(kept) < 2) == (row.upper is None) and (row.lower is None or min(kept) <= row.lower <= row.upper <= max(kept))
        absent = sum(isinstance(value, Missing) and value.detail == NO_NEGATIVES for value in held)
        assert (row.undefined, row.not_available) == (sum(value is None for value in held), absent)
        assert row.missing == sum(isinstance(value, Missing) for value in held) - absent
        assert row.count + row.undefined + row.missing + row.not_available == len(own)
        assert row.timeouts == sum(one.outcome == TIMEOUT for one in own) and row.failures == sum(one.outcome in FAILURES for one in own)
        assert row.missing_combinations == sum(one.outcome != "schema" for one in own) >= row.timeouts + row.failures
        assert row.missing >= row.missing_combinations
        assert (row.unit.status == "unavailable") == any(one.outcome == "unavailable" for found in (real, synthetic) for one in found.results if one.system == row.unit.system)

    # A pair counts when both systems returned a schema and both have a number.
    others = {(group, system) for group, system in members if system != "inferrer" and (group, "inferrer") in members}
    assert {(row.group, row.unit.system) for row in report.paired} == others and len(report.paired) == len(others) * len(METRICS)
    for test in report.paired:
        mine = {one.combination.dataset: one for one in members[test.group, "inferrer"]}
        differences = []
        for one in members[test.group, test.unit.system]:
            first, second = mine[one.combination.dataset].metrics[test.metric], one.metrics[test.metric]
            if mine[one.combination.dataset].outcome == "schema" == one.outcome and number(first) and number(second):
                differences.append(first - second)
        assert test.pairs == len(differences) and (test.p_value is None) == (len(differences) < 2)
        assert (test.mean_difference is None) == (not differences)
        assert test.mean_difference is None or math.isclose(test.mean_difference, math.fsum(differences) / len(differences), rel_tol=1e-9, abs_tol=1e-6)

    # An unavailable system is in every file that names systems, and the size groups hold each Real_Dataset once.
    for sheet in sheets(report):
        if "system" in sheet.columns:
            assert {unit.system for unit in report.unavailable} <= {row["system"] for row in sheet.rows if row["status"] == "unavailable"}
    for name in SIZES:
        inside = [dataset for dataset, held in real.datasets.items() if held["size_group"] == name]
        assert all(len(members[size_group_name(name), system]) == len(inside) for group, system in members if group == size_group_name(name))
        assert (size_group_name(name) in report.groups) == bool(inside)
