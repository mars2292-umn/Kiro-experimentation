"""The studies of the Evaluation_Harness: ablation, robustness and calibration (Requirements 35.3, 35.4, 35.6, 35.10).

An ablation study runs the Inferrer under the default Run_Configuration and under one ablated Run_Configuration per
Technique the default enables. An ablated configuration disables its Technique and, so that it is a valid
configuration, every enabled Technique that would be left without a prerequisite, and so on until none is: the
whole set is recorded with the configuration and with every result of it.


The robustness study runs every system on the training Document_Collections of the synthetic benchmark with
corrupted documents added. For a contamination rate r and a collection of n documents it adds c documents, c being
r·n/(1 − r) rounded to the nearest integer (a half upward) and at least 1, so that they are the fraction r of
the result as nearly as whole documents allow; the realized fraction c/(n + c) is recorded. The corrupted
documents are Negative_Documents of the ground truth made by the Mutation_Operators under seeds of the study's
own, without any that equals, as a JSON value, a Negative_Document the schemas are measured with, and without
repetitions. They are drawn, and their positions in the file are drawn, from ``rng(seed, "robustness", dataset,
repr(rate))``. A combination for which fewer than c such documents exist is skipped with the reason. The
contaminated run is evaluated with the Positive_Documents and Negative_Documents of the uncontaminated run of the
same system, and the two are compared: the change in recall, the change in the negative rejection rate, and the
number of Constraints of the uncontaminated schema the contaminated one loosens (``metrics.loosened``).

The calibration study takes the Inferrer's results of the synthetic benchmark. Every such result holds each
Constraint of the seven kinds the schema states with its Confidence, from the run's explanation file, and whether
the ground truth has it (``metrics.judged_constraints``). The Constraints are put in ``ece.bins`` bins of equal
width on [0, 1], a bin holding its lower end and the last one 1 as well, and the expected calibration error is
computed with the function the Trainer's metrics use.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.bench import metrics
from jsinfer.bench.baselines.base import BaselineAdapter, Schema, UnavailableSystem, probe
from jsinfer.bench.reporting import MISSING_PREFIX, NO_VALUE, UNDEFINED, Cell, Sheet, Table
from jsinfer.bench.runner import (
    INFERRER, SCHEMA, Combination, Evaluation, Excluded, MetricValue, Missing, Result, ResultSet, configuration_of, run_combination, unavailable_result,
)  # fmt: skip
from jsinfer.bench.splits import HELDOUT
from jsinfer.bench.synthetic import (
    CALIBRATION, METRICS, NEGATIVE_REJECTION, NOT_GENERATED, RECALL, SyntheticData, data_directory, evaluate, evaluated_with, group_members, group_of, prepare, value_key,
    write_documents,
)  # fmt: skip
from jsinfer.config.resources import ECE_BINS, RUN_TIMEOUT_S, defaults
from jsinfer.core.determinism import canonical_bytes, rng
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.subschema import SubschemaChecker
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.decision_models import expected_calibration_error
from jsinfer.learn.mutations import negatives
from jsinfer.learn.synth import SyntheticGenerator

if TYPE_CHECKING:
    from jsinfer.bench.leakage import Benchmark
from jsinfer.config import registry as technique_registry
from jsinfer.config.registry import TechniqueSpec
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration


def disabled_set(technique: str, states: Mapping[str, bool], registry: Mapping[str, TechniqueSpec]) -> tuple[str, ...]:
    """What disabling one Technique disables: itself, and every enabled Technique that loses a prerequisite, to a fixed point.

    ``states`` says which Techniques are enabled. The result is in registry order.
    """
    disabled = {technique}
    changed = True
    while changed:
        changed = False
        for spec in registry.values():
            if states.get(spec.id, False) and spec.id not in disabled and not disabled.isdisjoint(spec.prerequisites):
                disabled.add(spec.id)
                changed = True
    return tuple(id for id in registry if id in disabled)


def ablation_sets(states: Mapping[str, bool], registry: Mapping[str, TechniqueSpec]) -> dict[str, tuple[str, ...]]:
    """For each enabled Technique, in registry order, the Techniques its ablated configuration disables."""
    return {id: disabled_set(id, states, registry) for id in registry if states.get(id, False)}


@dataclass(frozen=True)
class Ablation:
    """One ablated Run_Configuration."""

    technique: str
    """The Technique it ablates."""
    disabled: tuple[str, ...]
    """Every Technique it disables that the default enables, the ablated one among them."""
    config: RunConfiguration

    @property
    def identifier(self) -> str:
        """The identifier of the configuration in results."""
        return f"without {self.technique}"


def ablation_configs(default: RunConfiguration, registry: Mapping[str, TechniqueSpec] | None = None) -> tuple[Ablation, ...]:
    """One ablated Run_Configuration for each Technique ``default`` enables, in registry order.

    ``registry`` is the registry of the Techniques, which is also the one a Run_Configuration is checked against.
    """
    registry = technique_registry.TECHNIQUES if registry is None else registry
    found = ablation_sets(default.techniques, registry)
    return tuple(Ablation(id, off, default.with_flags({TECHNIQUES_PREFIX + other: False for other in off})) for id, off in found.items())


@dataclass(frozen=True)
class AblationRun:
    """What an ablation study gives: the configurations, and the results of both benchmarks under each."""

    configurations: tuple[Ablation, ...]
    synthetic: ResultSet
    real: ResultSet


# ---------------------------------------------------------------------------
# 53.3 The robustness study
# ---------------------------------------------------------------------------

POOL_ROUNDS: Final = 16
"""How many times the Mutation_Operators are run, each under a seed of its own, for the corrupted documents of a schema."""
TOO_FEW: Final = "too few corrupted documents"
CONTAMINATION: Final = "contamination"
"""In the details of a contaminated result: the rate, the documents added, the documents of the file, the realized fraction."""


def corrupted_count(rate: float, documents: int) -> int:
    """The corrupted documents added to a collection: rate·n/(1 − rate), to the nearest integer and at least 1."""
    if not 0 < rate < 1:
        raise ValueError(f"a contamination rate is strictly between 0 and 1, not {rate!r}")
    return max(1, math.floor(rate * documents / (1 - rate) + 0.5))


def contamination_pool(candidates: Sequence[Any], measurement: Sequence[Any]) -> list[Any]:
    """The candidates that may be added to a collection, in their order: each JSON value once, and none that is a measurement Negative_Document."""
    seen = set(map(value_key, measurement))
    found = []
    for candidate in candidates:
        key = value_key(candidate)
        if key not in seen:
            seen.add(key)
            found.append(candidate)
    return found


@dataclass(frozen=True)
class Contaminated:
    """A training collection with corrupted documents added."""

    documents: tuple[bytes, ...]
    positions: tuple[int, ...]
    """Where the corrupted documents are in ``documents``, ascending."""
    corrupted: tuple[Any, ...]
    """The corrupted documents, in the order of their positions."""
    rate: float

    @property
    def added(self) -> int:
        return len(self.positions)

    @property
    def realized(self) -> float:
        """The fraction of the collection that is corrupted."""
        return self.added / len(self.documents)


@dataclass(frozen=True)
class Skipped:
    """A combination, or a whole dataset, the robustness study does not run."""

    dataset: str
    reason: str
    detail: str = ""
    training_size: int | None = None
    rate: float | None = None


def contaminate(training: Sequence[bytes], pool: Sequence[Any], rate: float, dataset: str, seed: int) -> Contaminated | None:
    """The collection with ``corrupted_count`` documents of the pool at seeded positions; ``None`` when the pool has fewer.

    The same for the same seed, dataset, rate, collection and pool. The documents of the collection keep their order.
    """
    count = corrupted_count(rate, len(training))
    if len(pool) < count:
        return None
    stream = rng(seed, "robustness", dataset, repr(float(rate)))
    chosen = [pool[index] for index in stream.choice(len(pool), size=count, replace=False).tolist()]
    positions = sorted(stream.choice(len(training) + count, size=count, replace=False).tolist())
    documents: list[bytes] = []
    clean, corrupted, taken = iter(training), iter(chosen), set(positions)
    for index in range(len(training) + count):
        documents.append(canonical_bytes(next(corrupted)) if index in taken else next(clean))
    return Contaminated(tuple(documents), tuple(positions), tuple(chosen), float(rate))


def corrupted_documents(data: SyntheticData, seed: int, needed: int, resources: Mapping[str, Any], generator: SyntheticGenerator, validator: Validator) -> list[Any]:
    """Negative_Documents of a ground truth for contamination: the Mutation_Operators run under further seeds until there are enough."""
    measurement = [negative.document for negative in data.negatives.negatives]
    candidates: list[Any] = []
    pool: list[Any] = []
    for attempt in range(POOL_ROUNDS):
        if len(pool) >= needed:
            break
        derived = int(rng(seed, "robustness.pool", data.schema_id, attempt).integers(1, 2**31 - 1))
        try:
            candidates += [negative.document for negative in negatives(data.truth, data.schema_id, derived, resources, generator, validator).negatives]
        except (CompileError, RecursionError):
            break
        pool = contamination_pool(candidates, measurement)
    return pool


def _loosened(clean: Result | None, contaminated: Result, resources: Mapping[str, Any]) -> tuple[int, int] | None:
    if clean is None or clean.outcome != SCHEMA or contaminated.outcome != SCHEMA:
        return None
    try:
        return metrics.loosened(load_schema(clean.schema), load_schema(contaminated.schema), resources)
    except (SchemaLoadError, RecursionError, KeyError):
        return None


def _cell(value: MetricValue | None) -> Cell:
    if isinstance(value, Missing):
        return MISSING_PREFIX + value.reason
    return UNDEFINED if value is None else value


def _number(result: Result, metric: str) -> float | None:
    value = result.metrics.get(metric)
    return float(value) if isinstance(value, int | float) and not isinstance(value, bool) else None


def _change(clean: Result, contaminated: Result, metric: str) -> float | None:
    before, after = _number(clean, metric), _number(contaminated, metric)
    return None if before is None or after is None else after - before


@dataclass(frozen=True)
class RobustnessRow:
    """One system on one contaminated collection, beside its run on the uncontaminated one."""

    clean: Result
    contaminated: Result
    added: int
    documents: int
    loosened: tuple[int, int] | None
    """The Constraints loosened and the Constraints of the uncontaminated schema; ``None`` when a run gave no schema that loads."""

    COLUMNS = (
        "system", "configuration", "label", "dataset", "training_size", "rate", "added", "documents", "realized_fraction", "status", "clean_status",
        "recall", "clean_recall", "recall_change", "negative_rejection", "clean_negative_rejection", "negative_rejection_change", "clean_constraints",
        "loosened_constraints",
    )  # fmt: skip

    def change(self, metric: str) -> float | None:
        return _change(self.clean, self.contaminated, metric)

    def cells(self) -> dict[str, Cell]:
        one, other, at = self.contaminated, self.clean, self.contaminated.combination
        change = {metric: NO_VALUE if self.change(metric) is None else self.change(metric) for metric in (RECALL, NEGATIVE_REJECTION)}
        return {
            "system": one.system, "configuration": one.configuration, "label": one.label, "dataset": at.dataset, "training_size": at.training_size or 0,
            "rate": at.contamination or 0.0, "added": self.added, "documents": self.documents, "realized_fraction": self.added / self.documents,
            "status": one.outcome, "clean_status": other.outcome,
            "recall": _cell(one.metrics.get(RECALL)), "clean_recall": _cell(other.metrics.get(RECALL)), "recall_change": change[RECALL],  # type: ignore[dict-item]
            "negative_rejection": _cell(one.metrics.get(NEGATIVE_REJECTION)), "clean_negative_rejection": _cell(other.metrics.get(NEGATIVE_REJECTION)),
            "negative_rejection_change": change[NEGATIVE_REJECTION],  # type: ignore[dict-item]
            "clean_constraints": NO_VALUE if self.loosened is None else self.loosened[1], "loosened_constraints": NO_VALUE if self.loosened is None else self.loosened[0],
        }  # fmt: skip


@dataclass(frozen=True)
class RobustnessRun:
    """What the robustness study gives."""

    rows: tuple[RobustnessRow, ...]
    skipped: tuple[Skipped, ...]
    unavailable: tuple[UnavailableSystem, ...]
    clean: ResultSet
    """The uncontaminated runs, which are those of the synthetic benchmark."""


def _mean(values: Sequence[float]) -> Cell:
    return math.fsum(values) / len(values) if values else NO_VALUE


AGGREGATE_COLUMNS: Final = (
    "system", "configuration", "label", "training_size", "rate", "runs", "compared", "mean_realized_fraction", "mean_recall_change",
    "mean_negative_rejection_change", "mean_loosened_constraints", "loosened_constraints",
)  # fmt: skip
SKIPPED_COLUMNS: Final = ("dataset", "training_size", "rate", "reason", "detail")
ROBUSTNESS_TITLE: Final = "Robustness: the contaminated minus the uncontaminated run"
SKIPPED_TITLE: Final = "Robustness: combinations not run"


def robustness_sheets(run: RobustnessRun) -> list[Sheet]:
    """The results files of the study: every run, the aggregate per system, training size and rate, what was skipped, and the systems that did not run."""
    grouped: dict[tuple[str, str, str, int, float], list[RobustnessRow]] = {}
    for row in run.rows:
        at = row.contaminated.combination
        grouped.setdefault((row.contaminated.system, row.contaminated.configuration, row.contaminated.label, at.training_size or 0, at.contamination or 0.0), []).append(row)
    aggregate = []
    for (system, configuration, label, size, rate), rows in grouped.items():
        counted = [row.loosened[0] for row in rows if row.loosened is not None]
        aggregate.append({
            "system": system, "configuration": configuration, "label": label, "training_size": size, "rate": rate, "runs": len(rows),
            "compared": sum(row.change(RECALL) is not None for row in rows), "mean_realized_fraction": _mean([row.added / row.documents for row in rows]),
            "mean_recall_change": _mean([change for row in rows if (change := row.change(RECALL)) is not None]),
            "mean_negative_rejection_change": _mean([change for row in rows if (change := row.change(NEGATIVE_REJECTION)) is not None]),
            "mean_loosened_constraints": _mean([float(count) for count in counted]), "loosened_constraints": sum(counted) if counted else NO_VALUE,
        })  # fmt: skip
    skipped = [
        {"dataset": one.dataset, "training_size": one.training_size if one.training_size is not None else "", "rate": one.rate if one.rate is not None else "",
         "reason": one.reason, "detail": one.detail}
        for one in run.skipped
    ]  # fmt: skip
    absent = [{"system": one.name, "label": one.label, "reason": one.reason} for one in run.unavailable]
    return [
        Sheet("runs", RobustnessRow.COLUMNS, tuple(row.cells() for row in run.rows)), Sheet("aggregates", AGGREGATE_COLUMNS, tuple(aggregate)),
        Sheet("skipped", SKIPPED_COLUMNS, tuple(skipped)), Sheet("unavailable", ("system", "label", "reason"), tuple(absent)),
    ]  # fmt: skip


def _shown(value: Cell) -> str:
    return f"{value:.4g}" if isinstance(value, float) else str(value)


def robustness_tables(run: RobustnessRun) -> list[Table]:
    """The summary of the study: the aggregate table, and the combinations that were not run."""
    _, aggregate, skipped, _ = robustness_sheets(run)
    columns = ("System", "Training size", "Rate", "Runs", "Compared", "Realized fraction", "Recall change", "Negative rejection change", "Loosened Constraints (mean)", "Loosened Constraints (total)")
    names = ("label", "training_size", "rate", "runs", "compared", "mean_realized_fraction", "mean_recall_change", "mean_negative_rejection_change", "mean_loosened_constraints", "loosened_constraints")
    note = "A change is the mean over the Held_Out_Schemas for which both runs have the metric. "
    note += "".join(f"{one.label} did not run: {one.reason}. " for one in run.unavailable)
    found = [Table(ROBUSTNESS_TITLE, columns, tuple(tuple(_shown(row[name]) for name in names) for row in aggregate.rows), note)]
    if skipped.rows:
        found.append(Table(SKIPPED_TITLE, ("Dataset", "Training size", "Rate", "Reason", "Detail"), tuple(tuple(_shown(row[name]) for name in SKIPPED_COLUMNS) for row in skipped.rows)))
    return found


Prepare = Callable[[str], SyntheticData | Excluded]
Pool = Callable[[SyntheticData, int], Sequence[Any]]


def run_robustness(benchmark: Benchmark, adapters: Sequence[BaselineAdapter], prepared: Prepare | None = None, pool: Pool | None = None) -> RobustnessRun:
    """The robustness study of the inputs a ``Benchmark`` holds, with the contamination rates of its configuration.

    ``prepared`` is as in ``run_synthetic``. ``pool`` gives the corrupted documents of a schema, at least as many
    as asked for when there are; by default ``corrupted_documents``, and it is cut down to ``contamination_pool``
    in either case.
    """
    config = benchmark.config
    settings, rates = config.resources, config.robustness_rates
    validator, checker = Validator(), SubschemaChecker()
    generator = SyntheticGenerator(resources=settings)
    missing = {system.name: system for system in probe(adapters)}
    excluded = {entry.id: entry.reason for entry in benchmark.split.synthetic_exclusions}
    timeout = float({**defaults(), **settings}[RUN_TIMEOUT_S])

    def default(schema_id: str) -> SyntheticData | Excluded:
        return prepare(benchmark.corpus.schema_bytes(schema_id), schema_id, config.seed, config.training_sizes, config.heldout_documents, settings, generator, validator)

    def default_pool(data: SyntheticData, needed: int) -> Sequence[Any]:
        return corrupted_documents(data, config.seed, needed, settings, generator, validator)

    rows: list[RobustnessRow] = []
    skipped: list[Skipped] = []
    clean_results: list[Result] = []
    for schema_id in benchmark.split.ids(HELDOUT):
        if schema_id in excluded:
            skipped.append(Skipped(schema_id, NOT_GENERATED, excluded[schema_id]))
            continue
        data = (prepared or default)(schema_id)
        if isinstance(data, Excluded):
            skipped.append(Skipped(schema_id, data.reason, data.detail))
            continue
        members = group_members(benchmark.split, schema_id)
        needed = max(corrupted_count(rate, size) for rate in rates for size in config.training_sizes)
        measurement = [negative.document for negative in data.negatives.negatives]
        candidates = contamination_pool((pool or default_pool)(data, needed), measurement)
        directory = data_directory(config.out, schema_id)
        evaluated = evaluated_with(data, settings)
        for size in config.training_sizes:
            docs = write_documents(directory / f"train-{size}.jsonl", data.training[size])

            def judged(returned: Schema, data: SyntheticData = data, docs: Path = docs) -> Evaluation:
                return evaluate(data, returned, docs, settings, validator, checker)

            clean: dict[tuple[str, str], Result] = {}
            for adapter in adapters:
                combination = Combination(schema_id, group_of(size), config.seed, training_size=size)
                if adapter.name in missing:
                    result = unavailable_result(UnavailableSystem(adapter.name, adapter.label, missing[adapter.name].reason), combination, METRICS, configuration_of(adapter))
                else:
                    result = run_combination(adapter, docs, combination, config.out, timeout, judged, METRICS, members, evaluated)
                clean[adapter.name, configuration_of(adapter)] = result
                clean_results.append(result)
            for rate in rates:
                made = contaminate(data.training[size], candidates, rate, schema_id, config.seed)
                if made is None:
                    detail = f"{corrupted_count(rate, size)} are needed and {len(candidates)} that are no measurement Negative_Document exist"
                    skipped.append(Skipped(schema_id, TOO_FEW, detail, size, rate))
                    continue
                mixed = write_documents(directory / f"train-{size}-contaminated-{rate!r}.jsonl", made.documents)
                combination = Combination(schema_id, group_of(size), config.seed, training_size=size, contamination=rate)

                def judged_mixed(returned: Schema, data: SyntheticData = data, mixed: Path = mixed, made: Contaminated = made) -> Evaluation:
                    found = evaluate(data, returned, mixed, settings, validator, checker)
                    record = {"rate": made.rate, "added": made.added, "documents": len(made.documents), "realized_fraction": made.realized}
                    return Evaluation(found.metrics, {**found.details, CONTAMINATION: record})

                for adapter in adapters:
                    if adapter.name in missing:
                        continue  # the system is named as unavailable; it has no run to compare
                    result = run_combination(adapter, mixed, combination, config.out, timeout, judged_mixed, METRICS, members, evaluated)
                    before = clean[adapter.name, configuration_of(adapter)]
                    rows.append(RobustnessRow(before, result, made.added, len(made.documents), _loosened(before, result, settings)))
    return RobustnessRun(tuple(rows), tuple(skipped), tuple(missing.values()), ResultSet(tuple(clean_results), tuple(missing.values())))


# ---------------------------------------------------------------------------
# 53.5 The calibration study
# ---------------------------------------------------------------------------

ALL_KINDS: Final = "all"


@dataclass(frozen=True)
class Bin:
    """One bin of a reliability curve."""

    index: int
    lower: float
    upper: float
    count: int
    mean_confidence: float | None
    fraction_correct: float | None
    """Both ``None`` for a bin that holds no Constraint."""


@dataclass(frozen=True)
class Reliability:
    """The reliability curve of a set of Constraints and their expected calibration error."""

    bins: tuple[Bin, ...]
    ece: float | None
    """``None`` without a Constraint."""
    constraints: int
    correct: int


def reliability(judged: Sequence[tuple[float, bool]], bins: int) -> Reliability:
    """The reliability data of Constraints given as their Confidence and whether they are correct.

    The bins are of equal width on [0, 1]; a bin holds its lower end, and the last one holds 1. The expected
    calibration error is the mean over the non-empty bins, weighted by their counts, of the absolute difference of
    the mean Confidence and the fraction correct, computed by ``expected_calibration_error`` of the Trainer's
    metrics: each Constraint is a row whose one class has the Confidence as its probability, and whose true class is
    that one exactly when the Constraint is correct.
    """
    if not isinstance(bins, int) or bins < 1:
        raise ValueError(f"the number of bins is an integer >= 1, not {bins!r}")
    if any(not 0 <= confidence <= 1 for confidence, _ in judged):
        raise ValueError("a Confidence is in [0, 1]")
    held: list[list[tuple[float, bool]]] = [[] for _ in range(bins)]
    for confidence, correct in judged:
        held[min(int(confidence * bins), bins - 1)].append((confidence, bool(correct)))
    found = []
    for index, members in enumerate(held):
        mean = math.fsum(confidence for confidence, _ in members) / len(members) if members else None
        share = sum(correct for _, correct in members) / len(members) if members else None
        found.append(Bin(index, index / bins, (index + 1) / bins, len(members), mean, share))
    ece = None
    if judged:
        probabilities = np.array([[confidence] for confidence, _ in judged], dtype=np.float64)
        ece = float(expected_calibration_error(probabilities, np.array([0 if correct else 1 for _, correct in judged]), bins))
    return Reliability(tuple(found), ece, len(judged), sum(bool(correct) for _, correct in judged))


@dataclass(frozen=True)
class Calibration:
    """What the calibration study gives."""

    curves: Mapping[str, Reliability]
    """By Constraint kind, ``all`` first: the reliability data of the Constraints of every run together."""
    runs: int
    """The Inferrer's runs that returned a schema with its Confidences."""
    without_confidences: int
    """Its runs that returned a schema without an explanation file that reads."""
    without_record: int
    """Constraints of the seven kinds that have no Provenance_Record, which are in no bin."""
    results: ResultSet


def calibration_of(results: ResultSet, bins: int) -> Calibration:
    """The calibration of the Inferrer under the default Run_Configuration, from its results of the synthetic benchmark."""
    judged: list[tuple[str, float, bool]] = []
    runs = bare = unrecorded = 0
    for result in results.results:
        if result.system != INFERRER or result.outcome != SCHEMA:
            continue
        held = result.details.get(CALIBRATION)
        if held is None:
            bare += 1
            continue
        runs += 1
        unrecorded += int(held["without_record"])
        judged += [(str(kind), float(confidence), bool(correct)) for kind, confidence, correct in held["constraints"]]
    curves = {ALL_KINDS: reliability([(confidence, correct) for _, confidence, correct in judged], bins)}
    for kind in metrics.CONSTRAINT_KINDS:
        curves[kind] = reliability([(confidence, correct) for one, confidence, correct in judged if one == kind], bins)
    return Calibration(curves, runs, bare, unrecorded, results)


BIN_COLUMNS: Final = ("kind", "bin", "lower", "upper", "count", "mean_confidence", "fraction_correct")
ECE_COLUMNS: Final = ("kind", "bins", "constraints", "correct", "expected_calibration_error", "runs", "runs_without_confidences", "constraints_without_record")
CALIBRATION_TITLE: Final = "Calibration of the Confidence of emitted Constraints"
RELIABILITY_TITLE: Final = "Reliability curve: all Constraint kinds"


def _or(value: float | None) -> Cell:
    return NO_VALUE if value is None else value


def calibration_sheets(found: Calibration) -> list[Sheet]:
    """The results files of the study: the bins of every reliability curve, and the expected calibration errors."""
    rows = [
        {"kind": kind, "bin": one.index, "lower": one.lower, "upper": one.upper, "count": one.count, "mean_confidence": _or(one.mean_confidence),
         "fraction_correct": _or(one.fraction_correct)}
        for kind, curve in found.curves.items() for one in curve.bins
    ]  # fmt: skip
    errors = [
        {"kind": kind, "bins": len(curve.bins), "constraints": curve.constraints, "correct": curve.correct, "expected_calibration_error": _or(curve.ece),
         "runs": found.runs, "runs_without_confidences": found.without_confidences, "constraints_without_record": found.without_record}
        for kind, curve in found.curves.items()
    ]  # fmt: skip
    return [Sheet("bins", BIN_COLUMNS, tuple(rows)), Sheet("calibration", ECE_COLUMNS, tuple(errors))]


def calibration_tables(found: Calibration) -> list[Table]:
    bins, errors = calibration_sheets(found)
    note = f"{found.runs} runs of the Inferrer with Confidences; {found.without_confidences} without; {found.without_record} Constraints without a Provenance_Record are in no bin."
    return [
        Table(CALIBRATION_TITLE, ("Kind", "Constraints", "Correct", "Expected calibration error"),
              tuple((str(row["kind"]), _shown(row["constraints"]), _shown(row["correct"]), _shown(row["expected_calibration_error"])) for row in errors.rows), note),
        Table(RELIABILITY_TITLE, ("Bin", "From", "To", "Constraints", "Mean Confidence", "Fraction correct"),
              tuple(tuple(_shown(row[name]) for name in BIN_COLUMNS[1:]) for row in bins.rows if row["kind"] == ALL_KINDS)),
    ]  # fmt: skip


def bins_of(resources: Mapping[str, Any]) -> int:
    return int({**defaults(), **resources}[ECE_BINS])
