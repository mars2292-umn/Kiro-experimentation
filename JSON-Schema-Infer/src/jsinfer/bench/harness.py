"""The Evaluation_Harness: the benchmarks of a configuration (Requirements 30.7, 31, 33, 34.6).

``Harness.synthetic`` and ``Harness.real`` open the inputs the configuration names, which runs the leakage check
before anything else, and run the benchmark with the systems of the configuration. A system of the configuration
for which no adapter is built is recorded as unavailable, as one whose program is not installed.
"""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from jsinfer.bench.baselines.base import Availability, BaselineAdapter, BaselineInfo, Failure, RunOutcome, unavailable
from jsinfer.bench.baselines.base import NO_SCHEMA as NO_SCHEMA_KIND
from jsinfer.bench.baselines.inferrer import InferrerAdapter, default_configuration
from jsinfer.bench.baselines.jsonoid import jsonoid_adapters
from jsinfer.bench.baselines.naive import NaiveMergeAdapter
from jsinfer.bench.leakage import open_benchmark
from jsinfer.bench.real import run_real
from jsinfer.bench.runner import INFERRER, JSONOID, NAIVE_MERGE, RECG, BenchConfig, ResultSet
from jsinfer.bench.synthetic import run_synthetic
from jsinfer.config.resources import CERTIFY_MAX_DOCUMENTS, defaults

LABELS = {RECG: "ReCG"}


class NotBuilt:
    """A system of the configuration that has no adapter."""

    def __init__(self, name: str) -> None:
        self.name, self.label = name, LABELS.get(name, name)

    def available(self) -> Availability:
        return unavailable("no adapter is built for it")

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        return Failure(NO_SCHEMA_KIND, "no adapter is built for the system")

    def describe(self) -> BaselineInfo:
        return BaselineInfo("", (), {}, "")


def adapters_of(config: BenchConfig) -> list[BaselineAdapter]:
    """The systems of a configuration, in its order; the Inferrer under the default Run_Configuration (31.2)."""
    found: list[BaselineAdapter] = []
    for name in config.systems:
        if name == INFERRER:
            beside = config.base / config.model_bundle
            bundle = str(beside) if beside.is_dir() else config.model_bundle
            limit = int({**defaults(), **config.resources}[CERTIFY_MAX_DOCUMENTS])
            run_configuration = default_configuration(config.seed, bundle, config.workers)
            found.append(InferrerAdapter(run_configuration, cross_check=config.cross_check, certify_max_documents=limit, configuration="default"))
        elif name == NAIVE_MERGE:
            found.append(NaiveMergeAdapter())
        elif name == JSONOID:
            found += jsonoid_adapters(config.baseline(JSONOID), config.seed)
        else:
            found.append(NotBuilt(name))
    return found


class Harness:
    """Runs the benchmarks. ``adapters`` replaces the systems of the configuration, for a study or a test."""

    def __init__(self, adapters: Sequence[BaselineAdapter] | None = None) -> None:
        self._adapters = adapters

    def _systems(self, config: BenchConfig) -> Sequence[BaselineAdapter]:
        return self._adapters if self._adapters is not None else adapters_of(config)

    def synthetic(self, config: BenchConfig) -> ResultSet:
        """The synthetic round-trip benchmark. Raises ``LeakageError`` before any system runs."""
        return run_synthetic(open_benchmark(config), self._systems(config))

    def real(self, config: BenchConfig) -> ResultSet:
        """The real-data benchmark. Raises ``LeakageError`` before any system runs."""
        return run_real(open_benchmark(config), self._systems(config))
