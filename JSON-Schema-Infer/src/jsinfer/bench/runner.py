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

    [resources]                                      # any Resource_Parameter but `workers`
    "split.max_cutoff" = 0.9

A path is relative to the file. Whether a checkout, a Baseline or a file is there is not asked here but by the step
that uses it. The split proportions are numbers here; the split step checks that they are proportions.
"""

from __future__ import annotations

import os
import re
from collections.abc import Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Final

import tomli_w

from jsinfer.config import resources
from jsinfer.config.run_config import DEFAULT_BUNDLE, load_config_file
from jsinfer.config.tables import REQUIRED, RESOURCES_TABLE, Setting, accepts, flatten, is_names, resolve, table_of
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
        return BaselineSettings(**{**held, "args": tuple(held.get("args", ()))})

    @property
    def resources(self) -> dict[str, int | float]:
        """Every Resource_Parameter but ``workers``."""
        return table_of(self.settings, RESOURCES_TABLE)
