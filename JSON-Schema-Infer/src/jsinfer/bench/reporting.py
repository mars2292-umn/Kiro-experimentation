"""Aggregated results, the results files, and the summary tables (Requirements 31.13, 31.14, 32.8, 33.6, 33.9, 33.10, 34.6, 34.9, 35.1, 35.2, 35.8, 35.12, 38.7).

``build_report`` turns the results of the synthetic and the real-data benchmark into rows:

- one row per system and Held_Out_Schema and training size, and one per system and Real_Dataset;
- per metric, system and Dataset_Group the mean over the schemas or datasets that have a value, how many
  contributed, the bootstrap interval, and beside it how many values were undefined, missing, or not available, and
  how many of the system's runs in the group timed out or failed;
- per metric, Dataset_Group and other system the paired test against the Inferrer under the default
  Run_Configuration, over the schemas or datasets for which both returned a schema and both have a value;
- per system and Mutation_Operator the Negative_Documents produced and the fraction rejected;
- per system the inclusion relations found, and per Dataset_Group the certification of the Inferrer's runs.

A Dataset_Group is the synthetic results at one training size, the Real_Dataset results, or the Real_Datasets of one
size group. A system is told apart by its name and its Run_Configuration, so that the configurations of an ablation
study are systems of their own.

``write_report`` writes every sheet of rows as CSV and as JSON, and the summary tables as Markdown and as LaTeX.
Both files of a sheet are made from the same rows. A number is written the same way in both, as Python's shortest
text that reads back to the same number, and what is no number is one of the literal values below. Every file is
written beside its place and renamed into it.
"""

from __future__ import annotations

import csv
import io
import json
import math
import os
from collections import Counter
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Final

from jsinfer.bench import bootstrap
from jsinfer.bench.baselines.base import CERTIFICATION_FAILED_STATE, CERTIFICATION_SKIPPED, CERTIFIED, NOT_CHECKED, TIMEOUT, Certification, Translation
from jsinfer.bench.metrics import NO_NEGATIVES
from jsinfer.bench.real import LARGEST_GROUP, REAL_GROUP, SIZE_GROUPS
from jsinfer.bench.runner import ERROR, INFERRER, NOT_COMPUTABLE, PEAK_MEMORY, RUNTIME, SCHEMA, UNAVAILABLE, MetricValue, Missing, Result, ResultSet
from jsinfer.bench.synthetic import DESCRIPTION_LENGTH, HARMONIC, INCLUSION, NEGATIVE_REJECTION, OPERATORS, RECALL, SCHEMA_SIZE, UNDECIDED, UNSUPPORTED
from jsinfer.learn.mutations import OPERATOR_NAMES

if TYPE_CHECKING:
    from jsinfer.bench.studies import Ablation

# ---------------------------------------------------------------------------
# The values of a cell that are no number
# ---------------------------------------------------------------------------

UNDEFINED: Final = "undefined"
"""A metric whose denominator is zero (31.14)."""
MISSING_PREFIX: Final = "missing: "
"""Followed by the reason: unavailable, timeout, error, or metric not computable (35.12)."""
NOT_APPLICABLE: Final = "not applicable"
"""The rejection rate of a Mutation_Operator that produced no Negative_Document (32.8)."""
NOT_AVAILABLE: Final = "not available"
"""The negative rejection rate and the harmonic mean of a Real_Dataset without Negative_Documents (33.9)."""
NO_VALUE: Final = "not computable"
"""A mean no value contributes to, and an interval or a test with fewer than two (35.1, 35.2)."""
AVAILABLE: Final = "available"

DEFAULT_CONFIGURATION: Final = "default"

Cell = int | float | str
"""What a sheet holds: a number, or text."""


def cell_text(value: Cell) -> str:
    """The one text of a cell, which both files of a sheet hold."""
    if isinstance(value, bool) or not isinstance(value, int | float | str):
        raise TypeError(f"{value!r} is no cell of a results file")
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError(f"{value!r} is no number of a results file")
        return repr(value)
    return str(value) if isinstance(value, int) else value


def not_available(value: MetricValue) -> bool:
    """Whether a metric has no value because the Real_Dataset has no Negative_Documents."""
    return isinstance(value, Missing) and value.reason == NOT_COMPUTABLE and value.detail == NO_NEGATIVES


def metric_cell(value: MetricValue) -> Cell:
    if isinstance(value, Missing):
        return NOT_AVAILABLE if not_available(value) else MISSING_PREFIX + value.reason
    return UNDEFINED if value is None else float(value)


def _json(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True, default=str)


def _or(value: float | None, otherwise: str = NO_VALUE) -> Cell:
    return otherwise if value is None else value


# ---------------------------------------------------------------------------
# Systems and Dataset_Groups
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Unit:
    """A system under one Run_Configuration."""

    system: str
    configuration: str
    label: str
    reason: str = ""
    """Why it is unavailable; empty for one that ran."""

    @property
    def key(self) -> tuple[str, str]:
        return (self.system, self.configuration)

    @property
    def name(self) -> str:
        return self.system if self.configuration == DEFAULT_CONFIGURATION else f"{self.system} [{self.configuration}]"

    @property
    def status(self) -> str:
        return UNAVAILABLE if self.reason else AVAILABLE


REFERENCE: Final = (INFERRER, DEFAULT_CONFIGURATION)
"""The system every other one is compared with."""

_SYNTHETIC_PREFIX: Final = "synthetic-"


def size_group_name(size_group: str) -> str:
    """The Dataset_Group of the Real_Datasets of one size group (33.10)."""
    return f"{REAL_GROUP}, {size_group} documents"


_SIZE_GROUP_NAMES: Final = tuple(size_group_name(name) for name in (*(name for _, name in SIZE_GROUPS), LARGEST_GROUP))


def is_real(group: str) -> bool:
    return group == REAL_GROUP or group in _SIZE_GROUP_NAMES


def _rank(group: str) -> tuple[int, int, str]:
    """Real_Datasets first, then their size groups from the smallest, then the synthetic groups by training size."""
    if group == REAL_GROUP:
        return (0, 0, "")
    if group in _SIZE_GROUP_NAMES:
        return (0, 1 + _SIZE_GROUP_NAMES.index(group), "")
    size = group.removeprefix(_SYNTHETIC_PREFIX)
    if group.startswith(_SYNTHETIC_PREFIX) and size.isdecimal():
        return (1, int(size), "")
    return (2, 0, group)


def _group_label(group: str) -> str:
    if group == REAL_GROUP:
        return ""
    if group in _SIZE_GROUP_NAMES:
        return group.removeprefix(f"{REAL_GROUP}, ")
    return f"training size {group.removeprefix(_SYNTHETIC_PREFIX)}" if _rank(group)[0] == 1 else group


def groups_of(result: Result, datasets: Mapping[str, Mapping[str, Any]]) -> tuple[str, ...]:
    """The Dataset_Groups a result is aggregated in: its own, and for a Real_Dataset also its size group."""
    group = result.combination.group
    size_group = datasets.get(result.combination.dataset, {}).get("size_group") if group == REAL_GROUP else None
    return (group,) if size_group is None else (group, size_group_name(size_group))


# ---------------------------------------------------------------------------
# The rows
# ---------------------------------------------------------------------------


def _unit_cells(unit: Unit) -> dict[str, Cell]:
    return {"system": unit.system, "configuration": unit.configuration, "label": unit.label, "status": unit.status, "detail": unit.reason}


_UNIT_COLUMNS: Final = ("system", "configuration", "label", "status", "detail")


@dataclass(frozen=True)
class AggregateRow:
    """One metric of one system over one Dataset_Group (35.1, 31.13, 31.14, 34.9, 35.12)."""

    group: str
    unit: Unit
    metric: str
    mean: float | None
    """Over the values that are numbers; ``None`` when there is none."""
    count: int
    lower: float | None
    upper: float | None
    """The 95% percentile bootstrap interval; ``None`` with fewer than two contributing values."""
    undefined: int
    missing: int
    not_available: int
    results: int
    """The schemas or datasets of the group the system has a result for."""
    timeouts: int
    failures: int
    missing_combinations: int
    """The results of the system in the group that have no schema: unavailable, timed out, or failed."""

    COLUMNS = (
        "group", *_UNIT_COLUMNS, "metric", "mean", "count", "interval_lower", "interval_upper", "undefined", "missing", "not_available",
        "results", "timeouts", "failures", "missing_combinations",
    )  # fmt: skip

    def cells(self) -> dict[str, Cell]:
        return {
            "group": self.group, **_unit_cells(self.unit), "metric": self.metric, "mean": _or(self.mean), "count": self.count,
            "interval_lower": _or(self.lower), "interval_upper": _or(self.upper), "undefined": self.undefined, "missing": self.missing,
            "not_available": self.not_available, "results": self.results, "timeouts": self.timeouts, "failures": self.failures,
            "missing_combinations": self.missing_combinations,
        }  # fmt: skip


@dataclass(frozen=True)
class PairedRow:
    """The paired test of one system against the reference, for one metric and Dataset_Group (35.2, 35.3)."""

    group: str
    unit: Unit
    metric: str
    mean_difference: float | None
    """Reference minus the system; in an ablation study the ablated configuration minus the default."""
    lower: float | None
    upper: float | None
    p_value: float | None
    pairs: int
    technique: str = ""
    """In an ablation study, the Technique the configuration ablates."""
    disabled: tuple[str, ...] = ()
    """And every Technique it disables."""

    COLUMNS = (
        "group", *_UNIT_COLUMNS, "metric", "mean_difference", "interval_lower", "interval_upper", "p_value", "pairs", "ablated_technique",
        "disabled_techniques",
    )  # fmt: skip

    def cells(self) -> dict[str, Cell]:
        return {
            "group": self.group, **_unit_cells(self.unit), "metric": self.metric, "mean_difference": _or(self.mean_difference),
            "interval_lower": _or(self.lower), "interval_upper": _or(self.upper), "p_value": _or(self.p_value), "pairs": self.pairs,
            "ablated_technique": self.technique, "disabled_techniques": " ".join(self.disabled),
        }  # fmt: skip


@dataclass(frozen=True)
class OperatorRow:
    """One Mutation_Operator for one system and Dataset_Group (32.8)."""

    group: str
    unit: Unit
    operator: str
    produced: int
    """The Negative_Documents the operator produced for the schemas of the group."""
    judged: int
    """Those of the schemas the system returned a schema for."""
    rejected: int

    COLUMNS = ("group", *_UNIT_COLUMNS, "operator", "produced", "judged", "rejected", "rejection_rate")

    @property
    def rate(self) -> Cell:
        if not self.produced:
            return NOT_APPLICABLE
        return self.rejected / self.judged if self.judged else NO_VALUE

    def cells(self) -> dict[str, Cell]:
        return {
            "group": self.group, **_unit_cells(self.unit), "operator": self.operator, "produced": self.produced, "judged": self.judged,
            "rejected": self.rejected, "rejection_rate": self.rate,
        }  # fmt: skip


RELATIONS: Final = ("equivalent", "subset", "superset", "incomparable", UNDECIDED, UNSUPPORTED)


@dataclass(frozen=True)
class InclusionRow:
    """How often one inclusion relation was found for the schemas a system returned in a Dataset_Group (31.7, 31.8)."""

    group: str
    unit: Unit
    relation: str
    cause: str
    """For ``unsupported``, one cause; empty in the row of the relation as a whole."""
    count: int
    pairs: int
    """The pairs of an inferred schema and its ground truth that were compared."""

    COLUMNS = ("group", *_UNIT_COLUMNS, "relation", "cause", "count", "pairs", "share")

    @property
    def share(self) -> float | None:
        return self.count / self.pairs if self.pairs else None

    def cells(self) -> dict[str, Cell]:
        return {
            "group": self.group, **_unit_cells(self.unit), "relation": self.relation, "cause": self.cause, "count": self.count,
            "pairs": self.pairs, "share": _or(self.share),
        }  # fmt: skip


@dataclass(frozen=True)
class CertificationRow:
    """The certification of a system's runs in one Dataset_Group (38.7)."""

    group: str
    unit: Unit
    runs: int
    certified: int
    failed: int
    skipped: int
    verdict_differences: int | str
    """Between the Validator and the Kernel; ``not checked`` when no run was cross-checked, which is not 0."""
    seconds: float

    COLUMNS = ("group", *_UNIT_COLUMNS, "runs", "certified", "failed", "skipped", "verdict_differences", "certification_seconds")

    def cells(self) -> dict[str, Cell]:
        return {
            "group": self.group, **_unit_cells(self.unit), "runs": self.runs, "certified": self.certified, "failed": self.failed,
            "skipped": self.skipped, "verdict_differences": self.verdict_differences, "certification_seconds": self.seconds,
        }  # fmt: skip


@dataclass(frozen=True)
class DatasetRow:
    """What is reported for each Real_Dataset that was evaluated (33.6)."""

    dataset: str
    n: int
    folds: int
    excluded_documents: int
    negatives: str
    """``supplied``, ``generated`` or ``none``."""
    negative_documents: int
    no_negatives: str
    size_group: str

    COLUMNS = ("dataset", "n", "folds", "excluded_documents", "negatives", "negative_documents", "no_negatives", "size_group")

    def cells(self) -> dict[str, Cell]:
        return {name: getattr(self, name) for name in self.COLUMNS}


@dataclass(frozen=True)
class ExclusionRow:
    """A Real_Dataset, a document of one, or a Held_Out_Schema that was left out, and why."""

    benchmark: str
    """``real`` or ``synthetic``."""
    id: str
    document: str
    reason: str
    detail: str

    COLUMNS = ("benchmark", "id", "document", "reason", "detail")

    def cells(self) -> dict[str, Cell]:
        return {name: getattr(self, name) for name in self.COLUMNS}


@dataclass(frozen=True)
class Sheet:
    """The rows of one results file."""

    name: str
    columns: tuple[str, ...]
    rows: tuple[Mapping[str, Cell], ...]


@dataclass(frozen=True)
class Report:
    """Everything that is written for a benchmark."""

    units: tuple[Unit, ...]
    """The systems in the order they were run, the unavailable ones among them."""
    groups: tuple[str, ...]
    """The Dataset_Groups that have a result, in the order of the summary."""
    per_schema: Sheet | None
    """One row per system, Held_Out_Schema and training size; ``None`` without a synthetic benchmark."""
    per_dataset: Sheet | None
    """One row per system and Real_Dataset; ``None`` without a real-data benchmark."""
    aggregates: tuple[AggregateRow, ...]
    paired: tuple[PairedRow, ...]
    operators: tuple[OperatorRow, ...]
    inclusion: tuple[InclusionRow, ...]
    certification: tuple[CertificationRow, ...]
    datasets: tuple[DatasetRow, ...]
    excluded: tuple[ExclusionRow, ...]
    ablation: bool = False
    """The systems are the configurations of an ablation study, and a difference is ablated minus default."""

    @property
    def unavailable(self) -> tuple[Unit, ...]:
        return tuple(unit for unit in self.units if unit.reason)


# ---------------------------------------------------------------------------
# 40.1 Aggregation
# ---------------------------------------------------------------------------


def _key(result: Result) -> tuple[str, str]:
    return (result.system, result.configuration)


def _units(sets: Sequence[ResultSet]) -> tuple[Unit, ...]:
    found: dict[tuple[str, str], Unit] = {}
    for results in sets:
        for result in results.results:
            known = found.get(_key(result))
            if known is None or (result.outcome == UNAVAILABLE and not known.reason):  # unavailable in one benchmark is unavailable
                found[_key(result)] = Unit(result.system, result.configuration, result.label, result.detail if result.outcome == UNAVAILABLE else "")
    for results in sets:  # a benchmark without a dataset has no result that names its unavailable systems
        for system in results.unavailable:
            if all(unit.system != system.name for unit in found.values()):
                found[(system.name, DEFAULT_CONFIGURATION)] = Unit(system.name, DEFAULT_CONFIGURATION, system.label, system.reason)
    return tuple(found.values())


def _names(results: Iterable[Result]) -> tuple[str, ...]:
    """The metrics of some results, in the order they first appear."""
    return tuple(dict.fromkeys(name for result in results for name in result.metrics))


_NOT_COMPUTED: Final = Missing(NOT_COMPUTABLE, "it was not computed")


def value_of(result: Result, metric: str) -> MetricValue:
    """The value a result has for a metric. A run that returned no schema has none, whatever is recorded for it (34.9)."""
    value = result.metrics.get(metric, _NOT_COMPUTED)
    if result.outcome == SCHEMA or isinstance(value, Missing):
        return value
    return Missing(result.outcome, result.detail) if result.outcome in (TIMEOUT, UNAVAILABLE) else Missing(ERROR, result.outcome)


def _aggregate(group: str, unit: Unit, metric: str, results: Sequence[Result], seed: int, resamples: int) -> AggregateRow:
    values = [value_of(result, metric) for result in results]
    numbers = [value for value in values if isinstance(value, int | float)]
    absent = sum(not_available(value) for value in values)
    found = bootstrap.mean_ci(numbers, resamples, bootstrap.stream(seed, metric, group, unit.name))
    return AggregateRow(
        group, unit, metric, found.mean, found.count, found.lower, found.upper,
        undefined=sum(value is None for value in values), missing=sum(isinstance(value, Missing) for value in values) - absent, not_available=absent,
        results=len(results), timeouts=sum(result.outcome == TIMEOUT for result in results),
        failures=sum(result.outcome not in (SCHEMA, TIMEOUT, UNAVAILABLE) for result in results),
        missing_combinations=sum(result.outcome != SCHEMA for result in results),
    )  # fmt: skip


def _paired(
    group: str, unit: Unit, metric: str, reference: Sequence[Result], other: Sequence[Result], seed: int, resamples: int, ablated: Ablation | None,
) -> PairedRow:  # fmt: skip
    """The test over the schemas or datasets both systems returned a schema for (34.9)."""
    theirs = {result.combination.dataset: result for result in other if result.outcome == SCHEMA}
    first, second = [], []
    for result in reference:
        if result.outcome == SCHEMA and result.combination.dataset in theirs:
            first.append(result.metrics.get(metric, _NOT_COMPUTED))
            second.append(theirs[result.combination.dataset].metrics.get(metric, _NOT_COMPUTED))
    generator = bootstrap.stream(seed, metric, group, f"{INFERRER} against {unit.name}")
    found = bootstrap.paired_test(second, first, resamples, generator) if ablated is not None else bootstrap.paired_test(first, second, resamples, generator)
    technique, disabled = ("", ()) if ablated is None else (ablated.technique, ablated.disabled)
    return PairedRow(group, unit, metric, found.mean_difference, found.lower, found.upper, found.p_value, found.pairs, technique, disabled)


def _operators(group: str, unit: Unit, results: Sequence[Result], produced: Mapping[str, int]) -> list[OperatorRow]:
    judged, rejected = dict.fromkeys(produced, 0), dict.fromkeys(produced, 0)
    for result in results:
        for name, counts in result.details.get(OPERATORS, {}).items():
            judged[name] = judged.get(name, 0) + counts["produced"]
            rejected[name] = rejected.get(name, 0) + counts["rejected"]
    return [OperatorRow(group, unit, name, produced[name], judged[name], rejected[name]) for name in produced]


def _produced(results: Sequence[Result], datasets: Mapping[str, Mapping[str, Any]]) -> dict[str, int] | None:
    """What each Mutation_Operator produced for the schemas of a group; ``None`` for a group without such a record."""
    by_dataset: dict[str, Mapping[str, int]] = {}
    for result in results:
        dataset = result.combination.dataset
        recorded = datasets.get(dataset, {}).get("negatives_by_operator")
        if recorded is None and OPERATORS in result.details:
            recorded = {name: counts["produced"] for name, counts in result.details[OPERATORS].items()}
        if recorded is not None:
            by_dataset.setdefault(dataset, recorded)
    if not by_dataset:
        return None
    names = (*OPERATOR_NAMES, *sorted({name for held in by_dataset.values() for name in held} - set(OPERATOR_NAMES)))
    return {name: sum(held.get(name, 0) for held in by_dataset.values()) for name in names}


def _cause(inclusion: Mapping[str, Any]) -> str:
    construct = inclusion.get("construct") or ""
    return f"{inclusion.get('cause', '')}: {construct}" if construct else str(inclusion.get("cause", ""))


def _inclusion(group: str, unit: Unit, results: Sequence[Result]) -> list[InclusionRow]:
    compared = [result.details[INCLUSION] for result in results if INCLUSION in result.details]
    relations = Counter(str(one.get("relation")) for one in compared)
    causes = Counter(_cause(one) for one in compared if one.get("relation") == UNSUPPORTED)
    names = (*RELATIONS, *sorted(set(relations) - set(RELATIONS)))
    rows = [InclusionRow(group, unit, name, "", relations[name], len(compared)) for name in names]
    return rows + [InclusionRow(group, unit, UNSUPPORTED, cause, causes[cause], len(compared)) for cause in sorted(causes)]


@dataclass(frozen=True)
class Certified:
    """What the certification records of some runs add up to."""

    certified: int
    failed: int
    skipped: int
    verdict_differences: int | str
    seconds: float


def certified_of(records: Sequence[Certification]) -> Certified:
    states = Counter(record.state for record in records)
    counted = [record.verdict_differences for record in records if isinstance(record.verdict_differences, int)]
    differences: int | str = sum(counted) if counted else NOT_CHECKED  # no run was cross-checked: that is not 0 differences
    seconds = math.fsum(record.seconds for record in records)
    return Certified(states[CERTIFIED], states[CERTIFICATION_FAILED_STATE], states[CERTIFICATION_SKIPPED], differences, seconds)


def _certification(group: str, unit: Unit, runs: Sequence[Result]) -> CertificationRow:
    found = certified_of([run.certification for run in runs if run.certification is not None])
    return CertificationRow(group, unit, len(runs), found.certified, found.failed, found.skipped, found.verdict_differences, found.seconds)


def _grouped(results: Iterable[Result], datasets: Mapping[str, Mapping[str, Any]]) -> dict[str, dict[tuple[str, str], list[Result]]]:
    """The results by Dataset_Group and system, in the order given."""
    found: dict[str, dict[tuple[str, str], list[Result]]] = {}
    for result in results:
        for group in groups_of(result, datasets):
            found.setdefault(group, {}).setdefault(_key(result), []).append(result)
    return found


# ---------------------------------------------------------------------------
# One row per result
# ---------------------------------------------------------------------------

_INFO_COLUMNS: Final = (
    "version", "arguments", "options", "runtime", "source_draft", "draft_from_configuration", "translated", "unsupported", "repairs", "certified",
    "certification_failed", "certification_skipped", "verdict_differences", "certification_seconds",
)  # fmt: skip
_ABLATION_COLUMNS: Final = ("ablated_technique", "disabled_techniques")
_SCHEMA_COLUMNS: Final = ("training_size", "inclusion")
_DATASET_COLUMNS: Final = ("n", "folds", "excluded_documents", "negatives", "size_group")


def _translation_cells(translations: Sequence[Translation]) -> dict[str, Cell]:
    if not translations:
        return dict.fromkeys(("source_draft", "draft_from_configuration", "translated", "unsupported"), "")
    unsupported: Cell = _json(sorted({tuple(one) for held in translations for one in held.unsupported}))
    unread = sorted({held.not_loaded for held in translations if held.not_loaded})
    if unread:
        unsupported = "not known: " + "; ".join(unread)
    return {
        "source_draft": ", ".join(sorted({held.source_draft for held in translations})),
        "draft_from_configuration": "yes" if any(held.draft_from_configuration for held in translations) else "no",
        "translated": _json(sorted({tuple(one) for held in translations for one in held.translated})),
        "unsupported": unsupported,
    }  # fmt: skip


def _result_row(result: Result, runs: Sequence[Result], extra: Mapping[str, Cell], metrics: Sequence[str]) -> dict[str, Cell]:
    """The row of a result; ``runs`` are the stored runs it is made of, itself when it is one."""
    combination, info = result.combination, result.info
    row: dict[str, Cell] = {
        "system": result.system, "configuration": result.configuration, "label": result.label, "status": result.outcome, "detail": result.detail,
        "seed": combination.seed, "dataset": combination.dataset, "group": combination.group, **extra,
        "version": "" if info is None else info.version, "arguments": "" if info is None else _json(list(info.arguments)),
        "options": "" if info is None else _json(dict(info.options)), "runtime": "" if info is None else info.runtime,
        **_translation_cells([run.translation for run in runs if run.translation is not None]),
        "repairs": _json(sorted({pointer for run in runs for pointer in run.repairs})),
    }  # fmt: skip
    records = [run.certification for run in runs if run.certification is not None]
    found = certified_of(records)
    counts: tuple[Cell, ...] = (found.certified, found.failed, found.skipped, found.verdict_differences, found.seconds) if records else ("",) * 5
    row |= dict(zip(_INFO_COLUMNS[-5:], counts, strict=True))
    row |= {name: metric_cell(value_of(result, name)) for name in metrics}
    return row


def _result_sheet(name: str, results: ResultSet, own: Sequence[str], ablations: Mapping[str, Ablation]) -> Sheet:
    stored = {run.key: run for run in results.runs}
    metrics = _names(results.results)
    rows = []
    for result in results.results:
        recorded = results.datasets.get(result.combination.dataset, {})
        extra: dict[str, Cell]
        if own == _SCHEMA_COLUMNS:
            size = result.combination.training_size
            extra = {"training_size": "" if size is None else size, "inclusion": str(result.details.get(INCLUSION, {}).get("relation", ""))}
        else:
            extra = {column: recorded.get(column, "") for column in own}
        if ablations:
            ablated = ablations.get(result.configuration)
            extra |= {"ablated_technique": "" if ablated is None else ablated.technique, "disabled_techniques": "" if ablated is None else " ".join(ablated.disabled)}
        runs = [stored[key] for key in result.details.get("folds", ()) if key in stored] if results.runs else [result]
        rows.append(_result_row(result, runs, extra, metrics))
    columns = (*_UNIT_COLUMNS, "seed", "dataset", "group", *own, *(_ABLATION_COLUMNS if ablations else ()), *_INFO_COLUMNS, *metrics)
    return Sheet(name, columns, tuple(rows))


PER_SCHEMA: Final = "per-schema"
PER_DATASET: Final = "per-dataset"
REAL: Final = "real"
SYNTHETIC: Final = "synthetic"


def build_report(
    seed: int, resamples: int, synthetic: ResultSet | None = None, real: ResultSet | None = None, ablation: Sequence[Ablation] = (),
) -> Report:  # fmt: skip
    """The rows of a benchmark's results. ``ablation`` are the configurations of an ablation study the results are of.

    ``seed`` and ``resamples`` are those of the bootstrap: every interval and test draws from a stream of its own,
    so a number does not depend on what else is reported.
    """
    sets = [results for results in (real, synthetic) if results is not None]
    ablations = {one.identifier: one for one in ablation}
    units = _units(sets)
    by_key = {unit.key: unit for unit in units}
    aggregates: list[AggregateRow] = []
    paired: list[PairedRow] = []
    operators: list[OperatorRow] = []
    inclusion: list[InclusionRow] = []
    certification: list[CertificationRow] = []
    groups: list[str] = []
    for results in sets:
        grouped = _grouped(results.results, results.datasets)
        runs = _grouped(results.runs or results.results, results.datasets)
        for group in sorted(grouped, key=_rank):
            groups.append(group)
            of_group = [result for held in grouped[group].values() for result in held]
            metrics = _names(of_group)
            produced = _produced(of_group, results.datasets)
            compared = any(INCLUSION in result.details for result in of_group)
            for key, held in grouped[group].items():
                unit = by_key[key]
                aggregates += [_aggregate(group, unit, metric, held, seed, resamples) for metric in metrics]
                if key != REFERENCE and REFERENCE in grouped[group]:
                    reference = grouped[group][REFERENCE]
                    paired += [_paired(group, unit, metric, reference, held, seed, resamples, ablations.get(unit.configuration)) for metric in metrics]
                if produced is not None:
                    operators += _operators(group, unit, held, produced)
                if compared:
                    inclusion += _inclusion(group, unit, held)
                of_unit = runs.get(group, {}).get(key, [])
                if not ablation and not unit.reason and (key == REFERENCE or any(run.certification is not None for run in of_unit)):
                    certification.append(_certification(group, unit, of_unit))
    datasets = () if real is None else tuple(
        DatasetRow(id, held["n"], held["folds"], held["excluded_documents"], held["negatives"], held["negative_documents"], held["no_negatives"], held["size_group"])
        for id, held in real.datasets.items()
    )  # fmt: skip
    excluded = [ExclusionRow(name, one.id, one.document, one.reason, one.detail) for name, held in ((REAL, real), (SYNTHETIC, synthetic)) if held is not None for one in held.excluded]
    return Report(
        units, tuple(sorted(groups, key=_rank)),
        None if synthetic is None else _result_sheet(PER_SCHEMA, synthetic, _SCHEMA_COLUMNS, ablations),
        None if real is None else _result_sheet(PER_DATASET, real, _DATASET_COLUMNS, ablations),
        tuple(aggregates), tuple(paired), tuple(operators), tuple(inclusion), tuple(certification), datasets, tuple(excluded), bool(ablation),
    )  # fmt: skip


# ---------------------------------------------------------------------------
# 40.2 The CSV and JSON results files
# ---------------------------------------------------------------------------


def _with_unavailable(sheet: Sheet, units: Sequence[Unit]) -> Sheet:
    """The sheet with a row for every unavailable system it does not name: such a system is in every file (34.6)."""
    if "system" not in sheet.columns:
        return sheet
    named = {(row["system"], row["configuration"]) for row in sheet.rows if row["status"] == UNAVAILABLE}
    added = [{**dict.fromkeys(sheet.columns, ""), **_unit_cells(unit)} for unit in units if unit.reason and unit.key not in named]
    return Sheet(sheet.name, sheet.columns, (*sheet.rows, *added))


def sheets(report: Report) -> list[Sheet]:
    """Every results file of a report, by its name."""
    found = [sheet for sheet in (report.per_dataset, report.per_schema) if sheet is not None]
    typed: tuple[tuple[str, Any, Sequence[Any]], ...] = (
        ("aggregates", AggregateRow, report.aggregates), ("paired", PairedRow, report.paired), ("operators", OperatorRow, report.operators),
        ("inclusion", InclusionRow, report.inclusion), ("certification", CertificationRow, report.certification),
        ("datasets", DatasetRow, report.datasets), ("excluded", ExclusionRow, report.excluded),
    )  # fmt: skip
    found += [Sheet(name, kind.COLUMNS, tuple(row.cells() for row in rows)) for name, kind, rows in typed]
    return [_with_unavailable(sheet, report.units) for sheet in found]


def csv_text(sheet: Sheet) -> str:
    target = io.StringIO()
    writer = csv.writer(target, lineterminator="\n")
    writer.writerow(sheet.columns)
    writer.writerows([cell_text(row[column]) for column in sheet.columns] for row in sheet.rows)
    return target.getvalue()


def json_text(sheet: Sheet) -> str:
    for row in sheet.rows:
        for column in sheet.columns:
            cell_text(row[column])  # refuses what is no cell
    held = {"columns": list(sheet.columns), "rows": [{column: row[column] for column in sheet.columns} for row in sheet.rows]}
    return json.dumps(held, ensure_ascii=False, allow_nan=False, indent=1) + "\n"


def parse_csv(text: str) -> list[dict[str, str]]:
    """The rows of the CSV text of a sheet, every cell as its text."""
    return list(csv.DictReader(io.StringIO(text, newline="")))


def parse_json(text: str) -> list[dict[str, str]]:
    """The rows of the JSON text of a sheet, every cell as its text: a number as it is written."""
    held = json.loads(text, parse_float=str, parse_int=str)
    return [{column: row[column] for column in held["columns"]} for row in held["rows"]]


def read_csv(path: str | os.PathLike[str]) -> list[dict[str, str]]:
    """The rows of a CSV results file."""
    with open(path, encoding="utf-8", newline="") as source:
        return parse_csv(source.read())


def read_json(path: str | os.PathLike[str]) -> list[dict[str, str]]:
    """The rows of a JSON results file."""
    return parse_json(Path(path).read_text(encoding="utf-8"))


def write_text(path: Path, text: str) -> Path:
    """Write a file beside its place and rename it into it; one that is there is replaced."""
    path.parent.mkdir(parents=True, exist_ok=True)
    partial = path.with_name(path.name + ".tmp")
    with open(partial, "w", encoding="utf-8", newline="") as target:
        target.write(text)
    os.replace(partial, path)
    return path


# ---------------------------------------------------------------------------
# 40.3 The summary tables
# ---------------------------------------------------------------------------

PRIMARY_TITLE: Final = "Real_Dataset results (primary comparison)"
SIZE_GROUP_TITLE: Final = "Real_Dataset results by size group (primary comparison)"
SYNTHETIC_TITLE: Final = "Synthetic round-trip results"
DATASETS_TITLE: Final = "Real_Datasets evaluated"
REAL_EXCLUDED_TITLE: Final = "Real_Datasets excluded, by reason"
SYNTHETIC_EXCLUDED_TITLE: Final = "Held_Out_Schemas excluded from the synthetic benchmark, by reason"
OPERATOR_TITLE: Final = "Rejection rate per Mutation_Operator"
JUDGMENT_TITLE: Final = "Judgment_Call accuracy per kind"
CONSTRAINT_TITLE: Final = "Constraint precision and recall per kind"
INCLUSION_TITLE: Final = "Inclusion relation and its coverage"
COST_TITLE: Final = "Runtime, peak memory, schema size and description length"
PAIRED_TITLE: Final = "Paired comparison: the Inferrer minus the system"
ABLATION_TITLE: Final = "Ablation: the ablated minus the default Run_Configuration"
CERTIFICATION_TITLE: Final = "Certification of the Inferrer's runs"

HEADLINE: Final = (RECALL, NEGATIVE_REJECTION, HARMONIC)
COST: Final = (RUNTIME, PEAK_MEMORY, SCHEMA_SIZE, DESCRIPTION_LENGTH)
SUMMARY_MARKDOWN: Final = "summary.md"
SUMMARY_LATEX: Final = "summary.tex"


@dataclass(frozen=True)
class Table:
    """A summary table, which is rendered in Markdown and in LaTeX."""

    title: str
    columns: tuple[str, ...]
    rows: tuple[tuple[str, ...], ...]
    note: str = ""


def _number(value: float | None) -> str:
    return NO_VALUE if value is None else f"{value:.4g}"


def _interval(lower: float | None, upper: float | None) -> str:
    return NO_VALUE if lower is None or upper is None else f"[{lower:.4g}, {upper:.4g}]"


def _share(count: int, pairs: int) -> str:
    return f"{count} ({count / pairs:.1%})" if pairs else f"{count}"


def _titled(title: str, group: str) -> str:
    label = _group_label(group)
    return f"{title}: {label}" if label else title


def _absent(report: Report, width: int) -> list[tuple[str, ...]]:
    """The rows that mark the unavailable systems (34.6)."""
    return [(unit.label, f"{UNAVAILABLE} ({unit.reason})", *("",) * (width - 2)) for unit in report.unavailable]


_AGGREGATE_COLUMNS: Final = (
    "System", "Metric", "Mean", "95% interval", "Contributing", "Undefined", "Missing", "Not available", "Timeouts", "Failures", "Missing combinations",
)  # fmt: skip


def _aggregate_table(title: str, report: Report, group: str, wanted: Sequence[str] | str) -> Table | None:
    """The aggregates of some metrics of a group: those named, or those whose name starts as ``wanted``."""
    chosen = [row for row in report.aggregates if row.group == group and (row.metric.startswith(wanted) if isinstance(wanted, str) else row.metric in wanted)]
    if not chosen:
        return None
    rows = [
        (row.unit.label, row.metric, _number(row.mean), _interval(row.lower, row.upper), str(row.count), str(row.undefined), str(row.missing),
         str(row.not_available), str(row.timeouts), str(row.failures), str(row.missing_combinations))
        for row in chosen if not row.unit.reason
    ]  # fmt: skip
    return Table(_titled(title, group), _AGGREGATE_COLUMNS, (*rows, *_absent(report, len(_AGGREGATE_COLUMNS))))


def _paired_table(report: Report, group: str) -> Table | None:
    chosen = [row for row in report.paired if row.group == group]
    if not chosen:
        return None
    if report.ablation:
        columns: tuple[str, ...] = ("Ablated Technique", "Disabled Techniques", "Metric", "Mean difference", "95% interval", "p-value", "Pairs")
        rows: list[tuple[str, ...]] = [
            (row.technique, ", ".join(row.disabled), row.metric, _number(row.mean_difference), _interval(row.lower, row.upper), _number(row.p_value), str(row.pairs))
            for row in chosen if not row.unit.reason
        ]  # fmt: skip
        return Table(_titled(ABLATION_TITLE, group), columns, (*rows, *_absent(report, len(columns))))
    columns = ("System", "Metric", "Mean difference", "95% interval", "p-value", "Pairs")
    rows = [
        (row.unit.label, row.metric, _number(row.mean_difference), _interval(row.lower, row.upper), _number(row.p_value), str(row.pairs))
        for row in chosen if not row.unit.reason
    ]  # fmt: skip
    return Table(_titled(PAIRED_TITLE, group), columns, (*rows, *_absent(report, len(columns))))


def _operator_table(report: Report, group: str) -> Table | None:
    chosen = [row for row in report.operators if row.group == group]
    if not chosen:
        return None
    columns = ("System", "Mutation_Operator", "Produced", "Judged", "Rejected", "Rejection rate")
    rows = [
        (row.unit.label, row.operator, str(row.produced), str(row.judged), str(row.rejected), row.rate if isinstance(row.rate, str) else _number(row.rate))
        for row in chosen if not row.unit.reason
    ]  # fmt: skip
    return Table(_titled(OPERATOR_TITLE, group), columns, (*rows, *_absent(report, len(columns))))


def _inclusion_table(report: Report, group: str) -> Table | None:
    chosen = [row for row in report.inclusion if row.group == group]
    if not chosen:
        return None
    columns = ("System", "Pairs", *(name.capitalize() for name in RELATIONS), "Unsupported, by cause")
    rows = []
    for unit in report.units:
        own = [row for row in chosen if row.unit == unit]
        if unit.reason or not own:
            continue
        counts = {row.relation: row for row in own if not row.cause}
        causes = "; ".join(f"{row.cause}: {_share(row.count, row.pairs)}" for row in own if row.cause)
        rows.append((unit.label, str(own[0].pairs), *(_share(counts[name].count, counts[name].pairs) for name in RELATIONS), causes))
    return Table(_titled(INCLUSION_TITLE, group), columns, (*rows, *_absent(report, len(columns))))


def _certification_table(report: Report, group: str) -> Table | None:
    chosen = [row for row in report.certification if row.group == group]
    if not chosen:
        return None
    columns = ("System", "Runs", "Certified", "Failed", "Skipped", "Verdict differences", "Certification seconds")
    rows = [
        (row.unit.label, str(row.runs), str(row.certified), str(row.failed), str(row.skipped), str(row.verdict_differences), f"{row.seconds:.3f}")
        for row in chosen
    ]  # fmt: skip
    return Table(_titled(CERTIFICATION_TITLE, group), columns, (*rows, *_absent(report, len(columns))))


def _unavailable_note(report: Report) -> str:
    return " ".join(f"{unit.label} is {UNAVAILABLE} ({unit.reason})." for unit in report.unavailable)


def _datasets_tables(report: Report) -> list[Table]:
    columns = ("Real_Dataset", "n", "Folds", "Documents excluded", "Negative_Documents", "Size group")
    rows = [
        (row.dataset, str(row.n), str(row.folds), str(row.excluded_documents), row.negatives + (f" ({row.no_negatives})" if row.no_negatives else ""), row.size_group)
        for row in report.datasets
    ]  # fmt: skip
    return [Table(DATASETS_TITLE, columns, tuple(rows), _unavailable_note(report)), _excluded_table(report, REAL, REAL_EXCLUDED_TITLE, "Real_Datasets")]


def _excluded_table(report: Report, benchmark: str, title: str, what: str) -> Table:
    reasons = Counter(row.reason for row in report.excluded if row.benchmark == benchmark and not row.document)
    return Table(title, ("Reason", what), tuple((reason, str(count)) for reason, count in sorted(reasons.items())), _unavailable_note(report))


def tables(report: Report) -> list[Table]:
    """The summary tables in their order: those of the Real_Datasets, the primary comparison first and then one per
    size group, before those of the synthetic benchmark, one per training size (33.6, 33.10)."""
    real = [group for group in report.groups if is_real(group)]
    synthetic = [group for group in report.groups if not is_real(group)]
    found: list[Table | None] = []
    found += [_aggregate_table(PRIMARY_TITLE if group == REAL_GROUP else SIZE_GROUP_TITLE, report, group, HEADLINE) for group in real]
    if report.per_dataset is not None:
        found += _datasets_tables(report)
    for group in real:
        found += [_aggregate_table(COST_TITLE, report, group, COST), _paired_table(report, group), _certification_table(report, group)]
    found += [_aggregate_table(SYNTHETIC_TITLE, report, group, HEADLINE) for group in synthetic]
    if report.per_schema is not None:
        found.append(_excluded_table(report, SYNTHETIC, SYNTHETIC_EXCLUDED_TITLE, "Held_Out_Schemas"))
    for group in synthetic:
        found += [
            _operator_table(report, group), _aggregate_table(JUDGMENT_TITLE, report, group, "judgment."),
            _aggregate_table(CONSTRAINT_TITLE, report, group, "constraint_"), _inclusion_table(report, group),
            _aggregate_table(COST_TITLE, report, group, COST), _paired_table(report, group), _certification_table(report, group),
        ]  # fmt: skip
    return [table for table in found if table is not None]


def _markdown_cell(text: str) -> str:
    return " ".join(text.replace("\\", "\\\\").replace("|", "\\|").split())


def markdown(found: Sequence[Table]) -> str:
    parts = []
    for table in found:
        lines = [f"## {' '.join(table.title.split())}", ""]
        if table.note:
            lines += [" ".join(table.note.split()), ""]
        lines.append("| " + " | ".join(map(_markdown_cell, table.columns)) + " |")
        lines.append("|" + " --- |" * len(table.columns))
        lines += ["| " + " | ".join(map(_markdown_cell, row)) + " |" for row in table.rows]
        parts.append("\n".join(lines) + "\n")
    return "\n".join(parts)


_LATEX: Final = {
    "\\": r"\textbackslash{}", "&": r"\&", "%": r"\%", "$": r"\$", "#": r"\#", "_": r"\_", "{": r"\{", "}": r"\}", "~": r"\textasciitilde{}",
    "^": r"\textasciicircum{}", "[": "{[}", "]": "{]}", "<": r"\textless{}", ">": r"\textgreater{}", "|": r"\textbar{}",
}  # fmt: skip


def latex_text(text: str) -> str:
    """Text as LaTeX prints it: every character that LaTeX reads as a command is written out."""
    return "".join(_LATEX.get(character, character) for character in " ".join(text.split()))


def latex(found: Sequence[Table]) -> str:
    parts = ["% The tables need \\usepackage{longtable}.\n"]
    for table in found:
        lines = [f"\\begin{{longtable}}{{{'l' * len(table.columns)}}}", f"\\caption{{{latex_text(table.title)}}}\\\\", "\\hline"]
        lines += [" & ".join(map(latex_text, table.columns)) + " \\\\", "\\hline", "\\endhead"]
        lines += [" & ".join(map(latex_text, row)) + " \\\\" for row in table.rows]
        lines += ["\\hline", "\\end{longtable}"]
        if table.note:
            lines.append(f"\\noindent {latex_text(table.note)}\\par")
        parts.append("\n".join(lines) + "\n")
    return "\n".join(parts)


def write_study(directory: str | os.PathLike[str], found: Sequence[Sheet], summary: Sequence[Table]) -> list[Path]:
    """Write the results files of a study as CSV and JSON and its summary tables as Markdown and LaTeX; the files written, in order."""
    target = Path(directory)
    written = []
    for sheet in found:
        written.append(write_text(target / f"{sheet.name}.csv", csv_text(sheet)))
        written.append(write_text(target / f"{sheet.name}.json", json_text(sheet)))
    written.append(write_text(target / SUMMARY_MARKDOWN, markdown(summary)))
    written.append(write_text(target / SUMMARY_LATEX, latex(summary)))
    return written


def write_report(directory: str | os.PathLike[str], report: Report) -> list[Path]:
    """Write every results file as CSV and JSON and the summary as Markdown and LaTeX; the files written, in order."""
    target = Path(directory)
    written = []
    for sheet in sheets(report):
        written.append(write_text(target / f"{sheet.name}.csv", csv_text(sheet)))
        written.append(write_text(target / f"{sheet.name}.json", json_text(sheet)))
    found = tables(report)
    written.append(write_text(target / SUMMARY_MARKDOWN, markdown(found)))
    written.append(write_text(target / SUMMARY_LATEX, latex(found)))
    return written
