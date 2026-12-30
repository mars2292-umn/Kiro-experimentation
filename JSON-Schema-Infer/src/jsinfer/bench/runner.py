"""The Evaluation_Harness's configuration, ``bench.toml`` (Requirements 30 to 35).

``BenchConfig`` holds every setting of a benchmark by name, ``<table>.<key>``::

    [run]
    seed = 0
    workers = 8
    model_bundle = "bundles/default"
    out = "results"
    systems = ["inferrer", "naive_merge", "jsonoid", "recg"]

    [corpus]
    manifest = "corpus/manifest.json"                # written by the corpus loader
    split = "split.json"                             # written by the split step
    schemastore = "checkouts/schemastore"            # a checkout needs its pinned revision
    schemastore_revision = "0500f757..."
    jsonschemabench = "checkouts/jsonschemabench-data"
    jsonschemabench_revision = "5bd0f464..."

    [data]
    real_datasets = "datasets/manifest.json"
    training_sizes = [10, 100, 1000]
    heldout_documents = 1000
    folds = 5

    [certify]
    cross_check = true

    [baselines.jsonoid]                              # for each Baseline what it runs, all of it optional
    jar = "checkouts/jsonoid.jar"                    # or `executable`
    sha256 = "b99ca8b9..."
    release = "v0.40.1"                              # the release the jar is pinned to
    java = "checkouts/jre/bin/java"                  # the Java runtime; `java` on the search path without it
    draft = "draft-07"                               # of an output without `$schema`
    args = ["--max-examples", "0"]

    [baselines.jsonoid.variants.simple-open]         # a variant is a system of its own, `jsonoid-simple-open`
    label = "JSONoid (Simple, open objects)"
    args = ["--prop", "Simple", "--additional-properties"]

    [baselines.recg]                                 # without `command`, the reimplementation runs
    command = ["recg", "--in", "{input}", "--out", "{output}"]
    release = "4f1c2ab"                              # the version or commit of the official implementation
    runtime = "g++ 13.2"                             # the version of what executes it

    [robustness]
    rates = [0.01, 0.05, 0.1]                        # the contamination rates of the robustness study

    [resources]                                      # any Resource_Parameter but `workers`
    "split.max_cutoff" = 0.9

A path is relative to the file. Whether a checkout, a Baseline or a file is there is not asked here but by the step
that uses it. The split proportions are numbers here; the split step checks that they are proportions.

The second half of the module is what every benchmark shares (Requirements 31.13, 34.2, 34.3, 34.7, 34.8, 35.7,
35.12): the ``Result`` of one system on one dataset under one configuration, and ``run_combination``, which runs an
adapter on a file of documents and evaluates the schema it returns. A metric of a result is a number, ``None`` for
undefined (a zero denominator), or ``Missing`` with one of four reasons. A run without a schema has every metric
missing, with the reason the run ended for.

A result is written to ``<out>/<key>.json``, through a temporary file that is renamed, and holds ``"complete":
true``; its completion marker ``<out>/<key>.done`` is written after it. The key is a digest of the system, the
dataset with its Dataset_Group, training size, fold and contamination rate, the configuration, the seed, the
stamp of the system (``bench/resume.py``: its label and description, the ``jsinfer`` sources, the Model_Bundle),
and the inputs of the run (the file of documents, what the schema is evaluated with, the excluded schemas).
``run_combination`` runs nothing for a key whose result is stored. A system that cannot be started has nothing
written: its results are made in memory by ``unavailable_result``.

``[robustness] rates`` gives the contamination rates of the robustness study, each strictly between 0 and 1.
"""

from __future__ import annotations

import hashlib
import inspect
import json
import os
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Final

import tomli_w

from jsinfer.config import resources
from jsinfer.config.run_config import DEFAULT_BUNDLE, load_config_file
from jsinfer.bench.baselines.base import (
    ERROR_EXIT, TIMEOUT, BaselineAdapter, BaselineInfo, Certification, Failure, RunOutcome, Schema, Timeout, Translation, UnavailableSystem,
)  # fmt: skip
from jsinfer.bench.metrics import Unavailable, Value
from jsinfer.config.tables import REQUIRED, RESOURCES_TABLE, Setting, accepts, flatten, is_names, resolve, table_of
from jsinfer.core.determinism import digest
from jsinfer.io.validator import DRAFTS

INFERRER, NAIVE_MERGE, JSONOID, RECG = "inferrer", "naive_merge", "jsonoid", "recg"
BASELINES: Final = (NAIVE_MERGE, JSONOID, RECG)
SYSTEMS: Final = (INFERRER, *BASELINES)
CHECKOUTS: Final = ("schemastore", "jsonschemabench")

_SHA256: Final = re.compile(r"[0-9a-f]{64}")


def _is_text(value: Any) -> bool:
    return isinstance(value, str) and value != ""


def _is_count(value: Any, least: int = 1) -> bool:
    return type(value) is int and value >= least


def _distinct(value: list[Any]) -> bool:
    return len(set(value)) == len(value)


_VARIANT_NAME: Final = re.compile(r"[a-z0-9][a-z0-9_-]*")
_is_arguments = accepts("a list of strings", lambda value: isinstance(value, list) and all(isinstance(one, str) for one in value))


def _variants_problem(value: Any) -> str | None:
    if not isinstance(value, dict):
        return f"is {value!r}, not a table of variants"
    problems = []
    for name, held in value.items():
        if _VARIANT_NAME.fullmatch(name) is None:
            problems.append(f"the variant name {name!r} is not lowercase letters, digits, '-' and '_'")
        elif not isinstance(held, dict) or any(key not in ("label", "args") for key in held):
            problems.append(f"the variant {name!r} is not a table of 'label' and 'args'")
        elif ("label" in held and not _is_text(held["label"])) or _is_arguments(held.get("args", [])) is not None:
            problems.append(f"the variant {name!r} needs a non-empty 'label' and a list of strings as 'args'")
    return "; ".join(problems) or None


_BASELINE_KEYS: Final = {
    "release": accepts("a release name", _is_text),
    "java": accepts("a path or a command", _is_text),
    "variants": _variants_problem,
    "executable": accepts("a path", _is_text),
    "jar": accepts("a path", _is_text),
    "sha256": accepts("a SHA-256 of 64 lowercase hexadecimal digits", lambda value: isinstance(value, str) and _SHA256.fullmatch(value) is not None),
    "draft": accepts(f"one of {', '.join(DRAFTS)}", lambda value: isinstance(value, str) and value in DRAFTS),
    "args": _is_arguments,
    "command": accepts("a list of one or more strings, the program first", lambda value: isinstance(value, list) and value != [] and all(map(_is_text, value))),
    "runtime": accepts("the version of a runtime", _is_text),
}


def _baseline_problem(value: Any) -> str | None:
    if not isinstance(value, dict):
        return f"is {value!r}, not a table"
    problems = [f"{key!r} {problem(value[key])}" for key, problem in sorted(_BASELINE_KEYS.items()) if key in value and problem(value[key]) is not None]
    problems += [f"{key!r} is no setting of a Baseline" for key in value if key not in _BASELINE_KEYS]
    if "executable" in value and "jar" in value:
        problems.append("holds both 'executable' and 'jar'")
    return "; ".join(problems) or None


def _systems_problem(value: Any) -> str | None:
    if not is_names(value) or not _distinct(value):
        return f"is {value!r}, not a list of one or more distinct system names"
    unknown = [name for name in value if name not in SYSTEMS]
    return f"names the unknown system {', '.join(map(repr, unknown))}; the systems are {', '.join(SYSTEMS)}" if unknown else None


DEFAULT_RATES: Final = (0.01, 0.05, 0.1)
"""The contamination rates of the robustness study when the configuration names none."""


def _rates_problem(value: Any) -> str | None:
    if not isinstance(value, list) or value == []:
        return f"is {value!r}, not a list of one or more contamination rates"
    outside = [rate for rate in value if isinstance(rate, bool) or not isinstance(rate, int | float) or not 0 < rate < 1]
    if outside:
        return f"holds {', '.join(map(repr, outside))}: a contamination rate is a number strictly between 0 and 1"
    return None if _distinct([float(rate) for rate in value]) else f"is {value!r}, which names a rate twice"


_a_path = accepts("a path", _is_text)
BENCH_SETTINGS: Final[dict[str, Setting]] = {
    setting.name: setting
    for setting in (
        Setting("run.seed", 0, accepts("an integer >= 0", lambda value: _is_count(value, 0))),
        Setting("run.workers", resources.spec(resources.WORKERS).default, resources.spec(resources.WORKERS).problem),
        Setting("run.model_bundle", DEFAULT_BUNDLE, accepts("a non-empty string", _is_text)),
        Setting("run.out", "results", _a_path),
        Setting("run.systems", list(SYSTEMS), _systems_problem),
        Setting("corpus.manifest", "corpus/manifest.json", _a_path),
        Setting("corpus.split", "split.json", _a_path),
        *(Setting(f"corpus.{name}", None, _a_path) for name in CHECKOUTS),
        *(Setting(f"corpus.{name}_revision", None, accepts("a revision", _is_text)) for name in CHECKOUTS),
        Setting("data.real_datasets", None, _a_path),
        Setting(
            "data.training_sizes", [10, 100, 1_000],
            accepts("a list of one or more distinct integers >= 1", lambda value: isinstance(value, list) and value != [] and all(map(_is_count, value)) and _distinct(value)),
        ),
        Setting("data.heldout_documents", 1_000, accepts("an integer >= 1", _is_count)),
        Setting("data.folds", 5, accepts("an integer >= 2", lambda value: _is_count(value, 2))),
        Setting("certify.cross_check", True, accepts("true or false", lambda value: isinstance(value, bool))),
        *(Setting(f"baselines.{name}", {}, _baseline_problem) for name in BASELINES),
        Setting("robustness.rates", list(DEFAULT_RATES), _rates_problem),
    )
}  # fmt: skip
"""Every setting by name, but for the Resource_Parameters: their registry has them."""


@dataclass(frozen=True)
class Checkout:
    """A local copy of a corpus source and the revision it has to be at."""

    path: Path
    revision: str


@dataclass(frozen=True)
class Variant:
    """A configured variant of a Baseline: a system of its own, run with further arguments."""

    name: str
    label: str | None = None
    args: tuple[str, ...] = ()


@dataclass(frozen=True)
class BaselineSettings:
    """What ``bench.toml`` says of one Baseline."""

    executable: Path | None = None
    jar: Path | None = None
    sha256: str | None = None
    draft: str | None = None  # of an output that declares none
    args: tuple[str, ...] = ()
    release: str | None = None  # the release a jar is pinned to
    java: str | None = None  # the Java runtime: a path, or a command on the search path
    variants: tuple[Variant, ...] = ()  # in code-point order of their names
    command: tuple[str, ...] = ()  # the whole command of a Baseline, `{input}` and `{output}` standing for the two files
    runtime: str | None = None  # the version of what executes the command


def _given(settings: Mapping[str, Any]) -> dict[str, Any]:
    return {name: value for name, value in settings.items() if value is not None}


@dataclass(frozen=True)
class BenchConfig:
    """Every setting of a benchmark. Building one validates it and fills in the defaults.

    Raises one ``ConfigError`` that names every offending setting.
    """

    settings: Mapping[str, Any] = field(default_factory=dict)  # by name, `<table>.<key>`; what is not given is at its default
    base: Path = field(default=Path(), compare=False)  # what the paths are relative to

    def __post_init__(self) -> None:
        # A checkout without its revision is not pinned, and a revision pins nothing without its checkout.
        specs = dict(BENCH_SETTINGS)
        for name in CHECKOUTS:
            for one, other in ((f"corpus.{name}", f"corpus.{name}_revision"), (f"corpus.{name}_revision", f"corpus.{name}")):
                if self.settings.get(one) is not None:
                    specs[other] = Setting(other, REQUIRED, specs[other].problem)
        object.__setattr__(self, "settings", resolve(_given(self.settings), specs, (RESOURCES_TABLE,)))

    @classmethod
    def from_tables(cls, tables: Mapping[str, Any], base: Path | None = None) -> BenchConfig:
        """The configuration of a parsed ``bench.toml``."""
        return cls(flatten(tables), base if base is not None else Path())

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> BenchConfig:
        """The configuration in a file. ``ConfigError`` when it cannot be read or is not valid."""
        return cls.from_tables(load_config_file(path), Path(path).parent)

    def to_toml(self) -> str:
        """A ``bench.toml`` that gives this configuration: every setting that has a value, the paths as they were given."""
        held = _given(self.settings)
        return tomli_w.dumps({table: table_of(held, table) for table in sorted({name.partition(".")[0] for name in held})})

    def _path(self, name: str) -> Path | None:
        held = self.settings[name]
        return None if held is None else self.base / held

    @property
    def seed(self) -> int:
        return self.settings["run.seed"]

    @property
    def workers(self) -> int:
        return self.settings["run.workers"]

    @property
    def model_bundle(self) -> str:
        return self.settings["run.model_bundle"]

    @property
    def out(self) -> Path:
        return self.base / self.settings["run.out"]

    @property
    def systems(self) -> tuple[str, ...]:
        return tuple(self.settings["run.systems"])

    @property
    def corpus_manifest(self) -> Path:
        return self.base / self.settings["corpus.manifest"]

    @property
    def schema_split(self) -> Path:
        return self.base / self.settings["corpus.split"]

    def checkout(self, source: str) -> Checkout | None:
        """The checkout of ``schemastore`` or ``jsonschemabench``; None when the file names none."""
        path = self._path(f"corpus.{source}")
        return None if path is None else Checkout(path, self.settings[f"corpus.{source}_revision"])

    @property
    def real_datasets(self) -> Path | None:
        return self._path("data.real_datasets")

    @property
    def training_sizes(self) -> tuple[int, ...]:
        return tuple(self.settings["data.training_sizes"])

    @property
    def heldout_documents(self) -> int:
        return self.settings["data.heldout_documents"]

    @property
    def folds(self) -> int:
        return self.settings["data.folds"]

    @property
    def cross_check(self) -> bool:
        return self.settings["certify.cross_check"]

    def baseline(self, name: str) -> BaselineSettings:
        held = dict(self.settings[f"baselines.{name}"])
        held |= {key: self.base / held[key] for key in ("executable", "jar") if key in held}
        if "/" in held.get("java", "") or os.sep in held.get("java", ""):  # a path, not a command
            held["java"] = str(self.base / held["java"])
        variants = held.get("variants", {})
        held["variants"] = tuple(Variant(name, variants[name].get("label"), tuple(variants[name].get("args", ()))) for name in sorted(variants))
        return BaselineSettings(**{**held, "args": tuple(held.get("args", ())), "command": tuple(held.get("command", ()))})

    @property
    def robustness_rates(self) -> tuple[float, ...]:
        """The contamination rates of the robustness study, in the order given."""
        return tuple(float(rate) for rate in self.settings["robustness.rates"])

    @property
    def resources(self) -> dict[str, int | float]:
        """Every Resource_Parameter but ``workers``."""
        return table_of(self.settings, RESOURCES_TABLE)


# ---------------------------------------------------------------------------
# Results
# ---------------------------------------------------------------------------

SCHEMA: Final = "schema"
UNAVAILABLE: Final = "unavailable"
ERROR: Final = "error"
NOT_COMPUTABLE: Final = "metric not computable"
MISSING_REASONS: Final = (UNAVAILABLE, TIMEOUT, ERROR, NOT_COMPUTABLE)
"""Why a metric has no value (35.12). ``timeout`` is also the outcome and the failure kind of such a run."""

RUNTIME: Final = "runtime_s"
PEAK_MEMORY: Final = "peak_memory_mb"
COST_METRICS: Final = (RUNTIME, PEAK_MEMORY)
"""The two metrics ``run_combination`` takes from the measurement of the run (34.3, 35.7)."""

RUNS_DIRECTORY: Final = "runs"
FORMAT: Final = 1


@dataclass(frozen=True)
class Missing:
    """A metric without a value, and why."""

    reason: str
    detail: str = ""
    """The failure kind of the run, why the system is unavailable, or why the metric could not be computed."""

    def __post_init__(self) -> None:
        if self.reason not in MISSING_REASONS:
            raise ValueError(f"{self.reason!r} is no reason for a missing metric; the reasons are {', '.join(MISSING_REASONS)}")


MetricValue = float | None | Missing
"""A number, undefined (``None``), or missing with the reason."""


@dataclass(frozen=True)
class Combination:
    """What a system is run on: one Document_Collection of a dataset."""

    dataset: str
    """The identifier of the Held_Out_Schema or the Real_Dataset."""
    group: str
    """The Dataset_Group the result is aggregated in."""
    seed: int
    training_size: int | None = None
    fold: int | None = None
    contamination: float | None = None
    """The contamination rate of the collection, in the robustness study."""


@dataclass(frozen=True)
class Evaluation:
    """What the evaluation of a returned schema gives: the metrics by name, and what else is stored with the result."""

    metrics: Mapping[str, Value]
    details: Mapping[str, Any] = field(default_factory=dict)
    """JSON values, as the inclusion relation with its counterexamples."""


@dataclass(frozen=True)
class Result:
    """One system on one dataset under one configuration."""

    system: str
    label: str
    combination: Combination
    configuration: str
    """The identifier of the Run_Configuration."""
    outcome: str
    """``schema``, ``timeout``, ``unavailable``, or the failure kind."""
    metrics: Mapping[str, MetricValue]
    detail: str = ""
    """What the failure was, or why the system is unavailable."""
    info: BaselineInfo | None = None
    translation: Translation | None = None
    repairs: tuple[str, ...] = ()
    certification: Certification | None = None
    seconds: float | None = None
    peak_rss_mb: float | None = None
    exit_status: int | None = None
    stderr: str = ""
    schema: Any = None
    """The draft 2020-12 schema the metrics were computed for."""
    details: Mapping[str, Any] = field(default_factory=dict)
    stamp: str = ""
    """The stamp of the system the result is of (``bench/resume.py``); a part of the key."""
    inputs: str = ""
    """The digest of what the run read and what its schema was evaluated with (``inputs_digest``); a part of the key."""

    @property
    def key(self) -> str:
        return result_key(self.system, self.combination, self.configuration, self.stamp, self.inputs)

    def to_json(self) -> dict[str, Any]:
        """The JSON object of the results file; ``complete`` is its last member."""
        return {
            "format": FORMAT, "key": self.key, "stamp": self.stamp, "inputs": self.inputs, "system": self.system, "label": self.label,
            **asdict(self.combination), "configuration": self.configuration, "outcome": self.outcome, "detail": self.detail,
            "info": None if self.info is None else {**asdict(self.info), "arguments": list(self.info.arguments), "options": dict(self.info.options)},
            "translation": None if self.translation is None else _plain(asdict(self.translation)),
            "repairs": list(self.repairs),
            "certification": None if self.certification is None else asdict(self.certification),
            "seconds": self.seconds, "peak_rss_mb": self.peak_rss_mb, "exit_status": self.exit_status, "stderr": self.stderr,
            "metrics": {name: _metric_json(value) for name, value in self.metrics.items()},
            "details": dict(self.details), "schema": self.schema, "complete": True,
        }  # fmt: skip


def _plain(value: Any) -> Any:
    """Tuples as lists, all the way down."""
    if isinstance(value, Mapping):
        return {name: _plain(held) for name, held in value.items()}
    return [_plain(held) for held in value] if isinstance(value, list | tuple) else value


def _metric_json(value: MetricValue) -> dict[str, Any]:
    if isinstance(value, Missing):
        return {"missing": value.reason, "detail": value.detail}
    return {"undefined": True} if value is None else {"value": value}


def result_key(system: str, combination: Combination, configuration: str, stamp: str = "", inputs: str = "") -> str:
    """The name of a result's file, the resume key: a digest of the system, the dataset, the configuration, the seed, the stamp, and the inputs."""
    held = [system, combination.dataset, combination.group, combination.training_size, combination.fold, configuration, combination.seed]
    held += [None if combination.contamination is None else repr(float(combination.contamination)), stamp]
    return digest([*held, inputs] if inputs else held)[:32]


def evaluation_digest(*parts: Any) -> str:
    """The digest of what a schema is evaluated with: JSON values, as the truth, the documents, and the settings read."""
    return digest(list(parts))


def inputs_digest(docs_jsonl: Path, evaluated: str, exclude_ids: Sequence[str]) -> str:
    """The digest of the inputs of a run: the bytes of the file the system reads, what its schema is evaluated with, and the excluded schemas."""
    return digest([hashlib.sha256(docs_jsonl.read_bytes()).hexdigest(), evaluated, list(exclude_ids)])


def result_file(out: Path, key: str) -> Path:
    return out / f"{key}.json"


def write_result(out: Path, result: Result) -> Path:
    """Write a result where a restart looks for it. A file that is there is complete: it was renamed into place."""
    out.mkdir(parents=True, exist_ok=True)
    target = result_file(out, result.key)
    partial = target.with_name(target.name + ".tmp")
    partial.write_text(json.dumps(result.to_json(), ensure_ascii=False, allow_nan=False, indent=1) + "\n", encoding="utf-8")
    os.replace(partial, target)
    return target


def _all_missing(names: Sequence[str], reason: str, detail: str) -> dict[str, MetricValue]:
    return dict.fromkeys(names, Missing(reason, detail))


def metric_names(names: Sequence[str]) -> tuple[str, ...]:
    """The metrics of a result: those of the evaluation, then the two of the run's cost."""
    return (*(name for name in names if name not in COST_METRICS), *COST_METRICS)


def configuration_of(adapter: BaselineAdapter) -> str:
    """The identifier of the configuration a system runs under: the adapter's ``configuration``, or ``default``."""
    return str(getattr(adapter, "configuration", "default"))


def unavailable_result(system: UnavailableSystem, combination: Combination, names: Sequence[str], configuration: str = "default") -> Result:
    """The result of a system that cannot be started: nothing ran, and every metric is missing for that reason (34.6)."""
    return Result(
        system.name, system.label, combination, configuration, UNAVAILABLE, _all_missing(metric_names(names), UNAVAILABLE, system.reason), system.reason
    )


def _run(adapter: BaselineAdapter, docs_jsonl: Path, directory: Path, timeout_s: float, exclude_ids: Sequence[str]) -> RunOutcome:
    try:
        if "exclude_ids" in inspect.signature(adapter.run).parameters:
            return adapter.run(docs_jsonl, directory, timeout_s, exclude_ids=tuple(exclude_ids))  # type: ignore[call-arg]
        return adapter.run(docs_jsonl, directory, timeout_s)
    except OSError as error:  # the program went away after the probe, or the run's directory cannot be written
        return Failure(ERROR_EXIT, f"the run could not be started: {type(error).__name__}: {error}")


def run_combination(
    adapter: BaselineAdapter, docs_jsonl: Path, combination: Combination, out: Path, timeout_s: float,
    evaluate: Callable[[Schema], Evaluation], names: Sequence[str], exclude_ids: Sequence[str] = (), evaluated: str = "",
) -> Result:  # fmt: skip
    """Run one system on a file of documents, evaluate the schema it returns, and write the result.

    ``docs_jsonl`` is written once by the caller, so every system reads the same documents in the same order
    (34.2). ``evaluate`` is the same function for every system of a dataset: the same Positive_Documents,
    Negative_Documents and Validator. ``names`` are the metrics it gives; one it leaves out, or gives as
    ``Unavailable``, is missing as not computable. ``exclude_ids`` reaches an adapter whose ``run`` takes it.

    A timeout or a failure is a result like any other, with every metric missing (31.13): nothing is raised for
    it, and the caller goes on with the next combination.

    Nothing runs when the result of the combination is stored (35.9): the stored one is returned. What an
    interrupted run left of it is removed first otherwise. The result returned is the one the store reads back.

    A stored result is that of the combination only when it was made from the same inputs, so the key holds
    their digest: the bytes of ``docs_jsonl``, ``exclude_ids``, and ``evaluated``, by which the caller names what
    ``evaluate`` reads beside the returned schema and that file (``evaluation_digest`` of the truth, the
    Positive_Documents and Negative_Documents, and the settings). Another number of held-out documents or of
    folds, another mutation setting, or an edited dataset then reuses no stored result.
    """
    from jsinfer.bench.resume import ResultStore, stamp_of  # it imports this module

    configuration = configuration_of(adapter)
    info = adapter.describe()
    stamp = stamp_of(adapter, info)
    inputs = inputs_digest(docs_jsonl, evaluated, exclude_ids)
    key = result_key(adapter.name, combination, configuration, stamp, inputs)
    store = ResultStore(out)
    stored = store.load(key)
    if stored is not None:
        return stored
    store.discard(key)
    outcome = _run(adapter, docs_jsonl, out / RUNS_DIRECTORY / key, timeout_s, exclude_ids)
    names = metric_names(names)
    cost = outcome.measurement
    given: dict[str, Any] = {
        "info": info, "seconds": None if cost is None else cost.seconds, "peak_rss_mb": None if cost is None else cost.peak_rss_mb, "stamp": stamp,
        "inputs": inputs,
    }  # fmt: skip
    if isinstance(outcome, Timeout):
        detail = f"the run was ended after {outcome.timeout_s:g} seconds"
        result = Result(adapter.name, adapter.label, combination, configuration, TIMEOUT, _all_missing(names, TIMEOUT, TIMEOUT), detail, stderr=outcome.stderr, **given)
    elif isinstance(outcome, Failure):
        result = Result(
            adapter.name, adapter.label, combination, configuration, outcome.kind, _all_missing(names, ERROR, outcome.kind), outcome.detail,
            repairs=outcome.repairs, certification=outcome.certification, exit_status=outcome.exit_status, stderr=outcome.stderr, **given,
        )  # fmt: skip
    else:
        evaluation = evaluate(outcome)
        computed: dict[str, Value] = {**evaluation.metrics}
        if cost is not None:
            computed |= {RUNTIME: cost.seconds, PEAK_MEMORY: cost.peak_rss_mb}
        metrics: dict[str, MetricValue] = {}
        for name in names:
            value = computed.get(name, Unavailable("it was not computed"))
            metrics[name] = Missing(NOT_COMPUTABLE, value.reason) if isinstance(value, Unavailable) else value
        result = Result(
            adapter.name, adapter.label, combination, configuration, SCHEMA, metrics, translation=outcome.translation, repairs=outcome.repairs,
            certification=outcome.certification, schema=outcome.schema, details=evaluation.details, **given,
        )  # fmt: skip
    return store.store(result)


@dataclass(frozen=True)
class Excluded:
    """A Held_Out_Schema or Real_Dataset a benchmark leaves out, or one document of a Real_Dataset."""

    id: str
    reason: str
    detail: str = ""
    document: str = ""
    """The identifier of the document, for one left out of a Real_Dataset."""


@dataclass(frozen=True)
class ResultSet:
    """What a benchmark gives."""

    results: tuple[Result, ...]
    """One per system and dataset of a Dataset_Group, the unavailable systems included."""
    unavailable: tuple[UnavailableSystem, ...] = ()
    excluded: tuple[Excluded, ...] = ()
    datasets: Mapping[str, Mapping[str, Any]] = field(default_factory=dict)
    """What is recorded for each dataset that was evaluated, by its identifier, as JSON values."""
    runs: tuple[Result, ...] = ()
    """Every stored run when the results are made of several, as the folds of a Real_Dataset."""
