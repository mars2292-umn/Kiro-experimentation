"""The Evaluation_Harness: the benchmarks of a configuration (Requirements 30.7, 31, 33, 34.6).

``Harness.synthetic``, ``Harness.real``, ``Harness.ablation``, ``Harness.robustness`` and ``Harness.calibration`` open the inputs the configuration names, which runs the leakage check
before anything else, and run the benchmark with the systems of the configuration. A system of the configuration
for which no adapter is built is recorded as unavailable, as one whose program is not installed.
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from pathlib import Path

from jsinfer.bench.baselines.base import Availability, BaselineAdapter, BaselineInfo, Failure, RunOutcome, unavailable
from jsinfer.bench.baselines.base import NO_SCHEMA as NO_SCHEMA_KIND
from jsinfer.bench.baselines.inferrer import InferrerAdapter, default_configuration
from jsinfer.bench.baselines.jsonoid import jsonoid_adapters
from jsinfer.bench.baselines.naive import NaiveMergeAdapter
from jsinfer.bench.baselines.recg import RecgAdapter
from jsinfer.bench.leakage import open_benchmark
from jsinfer.bench.real import run_real
from jsinfer.bench.runner import INFERRER, JSONOID, NAIVE_MERGE, RECG, BenchConfig, ResultSet
from jsinfer.bench.studies import Ablation, AblationRun, Calibration, RobustnessRun, ablation_configs, bins_of, calibration_of, run_robustness
from jsinfer.bench.synthetic import run_synthetic
from jsinfer.config.resources import CERTIFY_MAX_DOCUMENTS, defaults
from jsinfer.config.run_config import ConfigError, RunConfiguration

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


def default_run_configuration(config: BenchConfig) -> RunConfiguration:
    """The default Run_Configuration with the seed, the Model_Bundle and the workers of the benchmark."""
    beside = config.base / config.model_bundle
    return default_configuration(config.seed, str(beside) if beside.is_dir() else config.model_bundle, config.workers)


def adapters_of(config: BenchConfig) -> list[BaselineAdapter]:
    """The systems of a configuration, in its order; the Inferrer under the default Run_Configuration (31.2)."""
    found: list[BaselineAdapter] = []
    for name in config.systems:
        if name == INFERRER:
            limit = int({**defaults(), **config.resources}[CERTIFY_MAX_DOCUMENTS])
            run_configuration = default_run_configuration(config)
            found.append(InferrerAdapter(run_configuration, cross_check=config.cross_check, certify_max_documents=limit, configuration="default"))
        elif name == NAIVE_MERGE:
            found.append(NaiveMergeAdapter())
        elif name == JSONOID:
            found += jsonoid_adapters(config.baseline(JSONOID), config.seed)
        elif name == RECG:
            found.append(RecgAdapter(config.baseline(RECG), config.seed))
        else:
            found.append(NotBuilt(name))
    return found


def ablated_inferrer(config: RunConfiguration, ablated: Ablation | None) -> BaselineAdapter:
    """The Inferrer of an ablation study under one Run_Configuration. Its runs are not certified (38.5 is for the two benchmarks)."""
    if ablated is None:
        return InferrerAdapter(config, certify=None, configuration="default")
    return InferrerAdapter(config, label=f"jsinfer without {ablated.technique}", certify=None, configuration=ablated.identifier)


class Harness:
    """Runs the benchmarks.

    ``adapters`` replaces the systems of the configuration, for a test. ``inferrer`` makes the system of an ablation
    study from a Run_Configuration and the ablation it is of, ``None`` for the default one.
    """

    def __init__(
        self, adapters: Sequence[BaselineAdapter] | None = None, inferrer: Callable[[RunConfiguration, Ablation | None], BaselineAdapter] = ablated_inferrer,
    ) -> None:  # fmt: skip
        self._adapters = adapters
        self._inferrer = inferrer

    def _systems(self, config: BenchConfig) -> Sequence[BaselineAdapter]:
        return self._adapters if self._adapters is not None else adapters_of(config)

    def synthetic(self, config: BenchConfig) -> ResultSet:
        """The synthetic round-trip benchmark. Raises ``LeakageError`` before any system runs."""
        return run_synthetic(open_benchmark(config), self._systems(config))

    def real(self, config: BenchConfig) -> ResultSet:
        """The real-data benchmark. Raises ``LeakageError`` before any system runs."""
        return run_real(open_benchmark(config), self._systems(config))

    def ablation(self, config: BenchConfig) -> AblationRun:
        """The ablation study: the Inferrer under the default and every ablated Run_Configuration, on the Document_Collections
        of both benchmarks with the same seed (35.3). Raises ``LeakageError`` before any run."""
        benchmark = open_benchmark(config)
        default = default_run_configuration(config)
        found = ablation_configs(default)
        systems = [self._inferrer(default, None), *(self._inferrer(one.config, one) for one in found)]
        return AblationRun(found, run_synthetic(benchmark, systems), run_real(benchmark, systems))

    def robustness(self, config: BenchConfig) -> RobustnessRun:
        """The robustness study: every system on the training collections of the synthetic benchmark, uncontaminated and
        with corrupted documents at each configured rate (35.4). Raises ``LeakageError`` before any run."""
        return run_robustness(open_benchmark(config), self._systems(config))

    def calibration(self, config: BenchConfig) -> Calibration:
        """The calibration study: the Inferrer's runs of the synthetic benchmark, and the reliability of the Confidence of
        the Constraints they emit (35.6). Raises ``LeakageError`` before any run, and ``ConfigError`` without the Inferrer."""
        inferrers = [adapter for adapter in self._systems(config) if adapter.name == INFERRER]
        if not inferrers:
            raise ConfigError("the calibration study needs the system 'inferrer' in run.systems")
        return calibration_of(run_synthetic(open_benchmark(config), inferrers), bins_of(config.resources))
