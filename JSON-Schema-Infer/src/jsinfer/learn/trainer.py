"""The Trainer: from the schemas of a Schema_Split to a Model_Bundle (Requirements 20.8, 21, 22.1, 22.6, 22.10).

Featurization
    ``featurize_collection`` infers a schema from a generated collection with the pipeline every run uses, and
    records at each Judgment_Call the vector ``learn.features.featurize`` gives there, through the callable the
    Inferrer hands to its DecisionEngine. The ``RecordingEngine`` also decides: where the source schema has a label
    for the Judgment_Call and the outcome is offered, that outcome is taken, else the one of description length.
    The Paths below a decision are therefore those of the source schema as far as it tells, and the examples are
    the ones a run would meet that had decided well so far.

Examples
    A Judgment_Call gives an example when a candidate of both classes is offered. One that Document_Support
    withholds gives none: the Inferrer asks no Decision_Model there. The label is that of the schema Path the
    inferred Path stands for (``align``). ``build_examples`` leaves out, and counts, the examples whose label is
    unknown; it also counts the labels of the schema at Paths no document reached.

Splits
    An example has the split of its source schema and no other. ``KindExamples.part`` is the way to the rows of one
    split; a collection without a split, or of a Held_Out_Schema, is refused.

The training configuration
    ``TrainingConfig`` holds the settings of a ``train.toml`` by name, ``<table>.<key>``::

        [inputs]
        corpus_manifest = "corpus/manifest.json"     # relative to this file
        schema_split = "corpus/split.json"
        schemas = ["a", "b"]                         # left out: every training-split and validation-split schema

        [run]
        seed = 0
        workers = 8

        [generator]                                  # a distribution for each field of GeneratorConfig
        size = {distribution = "uniform", low = 1, high = 40}

        [techniques]                                 # an artifact whose Technique is off is omitted
        "variants.dbscan" = false

        [resources]                                  # any Resource_Parameter but `workers`
        "synth.collections_per_schema" = 3

    A setting outside the last two tables is described by a ``TrainingSetting``; a task that needs a new one, or a
    new table, registers it with ``register_setting``.

A training run
    ``Trainer.run`` takes the stages of ``STAGES`` in order. Each works on one ``TrainingState``. The bundle is
    written by the last stage alone, so a run that fails leaves none, and the ``TrainingError`` names the stage.
    What is not produced is recorded with the reason, and the run goes on.

Caps (29.9)
    What a run costs is bounded by settings alone: ``train.max_schemas`` schemas, ``synth.collections_per_schema``
    collections of each, the upper end of the distribution ``generator.size`` documents in each, and for one schema
    ``synth.max_schema_nodes`` values, in documents that grow only to ``synth.max_nodes`` values and take at most
    ``synth.doc_attempts`` attempts. The examples are the Judgment_Calls of those collections. A Learned_Threshold is
    fitted by trying at most ``train.grid_steps`` + 3 values. ``run_counts`` gives what a run came to. The counts and
    the seconds of the stages go to the observer of the run, not into the manifest, which equal runs share.
"""

from __future__ import annotations

import os
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import asdict, dataclass, field
from pathlib import Path as FilePath
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, SchemaSplit, SplitFileError
from jsinfer.config import registry, resources, thresholds
from jsinfer.config.run_config import FILE, TECHNIQUES_PREFIX, ConfigError, Problem, RunConfiguration, default_settings, load_config_file, problems_of
from jsinfer.core.determinism import digest, rng
from jsinfer.core.paths import ELEM, ELEM_STEP, KEY, MAPVAL_STEP, ROOT, Path, key_step
from jsinfer.core.workers import run_chunks, stopwatch
from jsinfer.decide.engine import Candidate, Decision, DecisionEngine, DecisionPoint
from jsinfer.learn.bundle import (
    CORPUS_INDEX, SEMANTIC_CLASSIFIER, TECHNIQUE_OFF, BundleId, Omission, TrainingManifest, decision_model_artifact, write_bundle,
)  # fmt: skip
from jsinfer.learn.features import FEATURE_VERSION, feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, JudgmentKind, Label
from jsinfer.learn.synth import GENERATOR_RANGES, Distribution, GeneratorConfig, TrainingData, generate_training_data
from jsinfer.learn.synth_values import split_for_training
from jsinfer.pipeline.infer import JsonlSource, run_pipeline

if TYPE_CHECKING:
    from jsinfer.core.views import View
    from jsinfer.decide.context import InferenceContext
    from jsinfer.learn.decision_models import DecisionModel
    from jsinfer.learn.fitting import ThresholdRecord
    from jsinfer.learn.synth import GeneratedCollection

Labels = Mapping[tuple[Path, JudgmentKind], Label]

FEATURIZE_STAGE: Final = "featurization"
EMPTY_BUNDLE: Final = "bundles/empty"
UNKNOWN_LABEL: Final = "unknown-label"
NO_OBSERVATION: Final = "no-observation"
EXCLUSION_CAUSES: Final = (UNKNOWN_LABEL, NO_OBSERVATION)
TRAINING_SPLITS: Final = (TRAIN, VAL)


def model_technique(kind: JudgmentKind) -> str:
    """The Technique that asks the Decision_Model of a Judgment_Call kind."""
    (found,) = [technique for technique in registry.decision_point(kind).serving if technique.startswith("decide.dm_")]
    return found


def oracle_configuration(seed: int, settings: Mapping[str, int | float] | None = None) -> RunConfiguration:
    """The Run_Configuration of every inference run the Trainer makes.

    It uses no trained artifact and no Learned_Threshold, whatever the default Model_Bundle holds. The
    Decision_Model Techniques are off and every other one is at its default. ``settings`` are the
    Resource_Parameters of the training configuration, without ``workers``.
    """
    models = {TECHNIQUES_PREFIX + model_technique(kind): False for kind in JUDGMENT_CLASSES}
    return RunConfiguration.resolve({**(settings or {}), "seed": seed, "model_bundle": EMPTY_BUNDLE, resources.WORKERS: 1, **models})


# ---------------------------------------------------------------------------
# Inferred Paths and schema Paths
# ---------------------------------------------------------------------------


def schema_paths(labels: Labels) -> frozenset[Path]:
    """The Paths of the schema the labels were derived from: each has an entry for every kind."""
    return frozenset(path for path, _ in labels)


def _member(paths: Collection[Path], path: Path, name: str) -> Path | None:
    """Where the schema describes member ``name`` of an object at ``path``: as a field, else as one of the further members."""
    return next((below for below in ((*path, key_step(name)), (*path, MAPVAL_STEP)) if below in paths), None)


def align(paths: Collection[Path], path: Path) -> Path | None:
    """The schema Path an inferred Path stands for, among the ``paths`` ``derive_labels`` found; None without one.

    A key the schema does not list as a field is one of its further members: below a Map that was inferred to be a
    Record, ``.a`` stands for ``{*}``. The other way round there is no one field that ``{*}`` stands for.
    """
    found: Path | None = ROOT
    for step in path:
        if step.kind == KEY:
            found = _member(paths, found, step.key)  # type: ignore[arg-type]
        else:
            below = (*found, ELEM_STEP if step.kind == ELEM else MAPVAL_STEP)  # type: ignore[misc]
            found = below if below in paths else None
        if found is None:
            return None
    return found


def observed_values(paths: Collection[Path], values: Iterable[Any]) -> dict[Path, list[Any]]:
    """What the documents hold at each schema Path, in document order; a Path without a value has no entry."""
    reached: dict[Path, list[Any]] = {}

    def visit(path: Path, value: Any) -> None:
        reached.setdefault(path, []).append(value)
        if isinstance(value, dict):
            for name, member in value.items():
                below = _member(paths, path, name)
                if below is not None:
                    visit(below, member)
        elif isinstance(value, list) and (*path, ELEM_STEP) in paths:
            for element in value:
                visit((*path, ELEM_STEP), element)

    for value in values:
        visit(ROOT, value)
    return reached


def observed_paths(paths: Collection[Path], values: Iterable[Any]) -> set[Path]:
    """The schema Paths at which some document has a value."""
    return set(observed_values(paths, values))


# ---------------------------------------------------------------------------
# One collection
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Example:
    """What was recorded at one Judgment_Call."""

    kind: JudgmentKind
    path: Path  # the inferred one
    label: Label  # ``unknown`` when the source schema has none there
    features: np.ndarray


class RecordingEngine(DecisionEngine):
    """A DecisionEngine that keeps an example of each Judgment_Call and takes the labeled outcome where there is one.

    Without ``labels`` it decides as the DecisionEngine does, and every example is ``unknown``.
    """

    def __init__(self, ctx: InferenceContext, labels: Labels | None = None) -> None:
        super().__init__(ctx)
        self.examples: list[Example] = []
        self._labels = labels or {}
        self._paths = schema_paths(self._labels)

    def _label(self, dp: DecisionPoint) -> Label:
        return self._labels.get((align(self._paths, dp.path), dp.kind), UNKNOWN)  # type: ignore[arg-type]

    def resolve(self, dp: DecisionPoint, candidates: Sequence[Candidate], view: View, features: Callable[[], np.ndarray] | None = None) -> Decision:
        classes = JUDGMENT_CLASSES.get(dp.kind)
        if classes is None or features is None:
            return super().resolve(dp, candidates, view, features)
        label = self._label(dp)
        offered = {c.outcome: c for c in candidates if c.withheld is None and not c.bears_exceptions}
        if all(name in offered for name in classes) and all(c.withheld is None for c in candidates):
            self.examples.append(Example(dp.kind, dp.path, label, features()))
        return super().resolve(dp, [offered[label]] if label in offered else candidates, view, features)


class FeaturizationError(RuntimeError):
    """The inference run on a generated collection failed. It names the schema and the number of the collection."""

    def __init__(self, schema_id: str, k: int, reason: str) -> None:
        super().__init__(schema_id, k, reason)
        self.schema_id, self.k, self.reason = schema_id, k, reason

    def __str__(self) -> str:
        return f"schema {self.schema_id}, collection {self.k}: {self.reason}"


def featurize_collection(collection: GeneratedCollection, labels: Labels, config: RunConfiguration) -> list[Example]:
    """The examples of one collection, in the order of the Judgment_Calls.

    ``config`` is an ``oracle_configuration``. The run is complete, the soundness stage included, and what it
    emits is dropped. Raises ``FeaturizationError`` when it fails.
    """
    engines: list[RecordingEngine] = []

    def recording(ctx: InferenceContext) -> RecordingEngine:
        engines.append(RecordingEngine(ctx, labels))
        return engines[-1]

    try:
        run_pipeline(JsonlSource(b"\n".join(collection.documents)), config, engine_factory=recording)
    except Exception as error:
        raise FeaturizationError(collection.schema_id, collection.k, f"{type(error).__name__}: {error}") from error
    return [example for engine in engines for example in engine.examples]


# ---------------------------------------------------------------------------
# The examples of a training run
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class KindExamples:
    """The labeled examples of one Judgment_Call kind: one row per example, in the order of the collections."""

    kind: JudgmentKind
    features: np.ndarray  # (examples, features)
    labels: tuple[Label, ...]
    splits: tuple[str, ...]  # of the source schemas
    schema_ids: tuple[str, ...]
    collections: tuple[int, ...]  # the number of the collection among those of its schema

    def __len__(self) -> int:
        return len(self.labels)

    @property
    def targets(self) -> np.ndarray:
        """The class of each example, by its place in the class order of the kind."""
        return np.array([JUDGMENT_CLASSES[self.kind].index(label) for label in self.labels], dtype=np.int64)

    def class_counts(self) -> dict[Label, int]:
        return {name: self.labels.count(name) for name in JUDGMENT_CLASSES[self.kind]}

    def part(self, split: str) -> KindExamples:
        """The examples of the schemas of one split."""
        rows = [row for row, held in enumerate(self.splits) if held == split]

        def of(column: Sequence[Any]) -> tuple[Any, ...]:
            return tuple(column[row] for row in rows)

        return KindExamples(self.kind, self.features[rows], of(self.labels), of(self.splits), of(self.schema_ids), of(self.collections))


@dataclass(frozen=True, eq=False)
class ExampleSet:
    """Every labeled example, and how many were left out."""

    kinds: Mapping[JudgmentKind, KindExamples]  # an entry for each kind
    excluded: Mapping[JudgmentKind, Mapping[str, int]] = field(default_factory=dict)  # by kind and cause, zeros included


@dataclass(frozen=True, eq=False)
class _Featurized:
    """The examples of one collection, and the labels of its schema that no document bears out."""

    examples: list[Example]
    unobserved: dict[JudgmentKind, int]


def _featurize_unit(unit: tuple[GeneratedCollection, RunConfiguration]) -> _Featurized:
    collection, config = unit
    examples = featurize_collection(collection, collection.labels, config)
    seen = observed_paths(schema_paths(collection.labels), collection.values())
    absent = [kind for (path, kind), label in collection.labels.items() if label != UNKNOWN and path not in seen]
    return _Featurized(examples, {kind: absent.count(kind) for kind in JUDGMENT_CLASSES})


def build_examples(collections: Iterable[GeneratedCollection], workers: int, config: RunConfiguration) -> ExampleSet:
    """Featurize every collection under ``config`` and keep the labeled examples.

    The result does not depend on ``workers``. Raises ``ValueError`` for a collection of neither the training nor
    the validation split before any is featurized, and a ``StageError`` whose cause is the ``FeaturizationError``
    of the first run that failed.
    """
    held = list(collections)
    for collection in held:
        if collection.split not in TRAINING_SPLITS:
            raise ValueError(f"schema {collection.schema_id} is of the split {collection.split!r}; examples come from {' and '.join(TRAINING_SPLITS)}")
    done = run_chunks(_featurize_unit, [(collection, config) for collection in held], workers, FEATURIZE_STAGE)
    entries, kinds, excluded = feature_spec()["entries"], {}, {}
    for kind in JUDGMENT_CLASSES:
        found = [(collection, example) for collection, result in zip(held, done, strict=True) for example in result.examples if example.kind == kind]
        labeled = [(collection, example) for collection, example in found if example.label != UNKNOWN]
        kinds[kind] = KindExamples(
            kind, np.array([example.features for _, example in labeled], dtype=np.float64).reshape(len(labeled), entries[kind]["dimension"]),
            tuple(example.label for _, example in labeled), tuple(str(collection.split) for collection, _ in labeled),
            tuple(collection.schema_id for collection, _ in labeled), tuple(collection.k for collection, _ in labeled),
        )  # fmt: skip
        excluded[kind] = {UNKNOWN_LABEL: len(found) - len(labeled), NO_OBSERVATION: sum(result.unobserved[kind] for result in done)}
    return ExampleSet(kinds, excluded)


def training_data_id(split: SchemaSplit, schema_ids: Iterable[str], cfg: GeneratorConfig, seed: int, settings: Mapping[str, Any] | None = None) -> str:
    """The identifier of the Training_Data of a run: a digest of everything the examples are a function of.

    That is the Schema_Split and the schemas used of each split, the generator configuration and its ``synth.*``
    Resource_Parameters (the defaults where ``settings`` is silent), the featurizer version, and the seed. Raises
    ``SplitRefusal`` for a Held_Out_Schema and for a schema the Schema_Split does not list.
    """
    held = {**resources.defaults(), **(settings or {})}
    split_of = {schema_id: split_for_training(split, schema_id) for schema_id in sorted(set(schema_ids))}
    return digest({
        "schema_split": split.id, "schemas": {name: [schema_id for schema_id, given in split_of.items() if given == name] for name in TRAINING_SPLITS},
        "generator": asdict(cfg), "resources": {name: held[name] for name in sorted(held) if name.startswith("synth.")},
        "features": FEATURE_VERSION, "seed": seed,
    })  # fmt: skip


# ---------------------------------------------------------------------------
# The training configuration
# ---------------------------------------------------------------------------

REQUIRED: Final = object()
"""The default of a setting that has none."""

TECHNIQUES_TABLE, RESOURCES_TABLE = "techniques", "resources"


@dataclass(frozen=True)
class TrainingSetting:
    """One setting of a training configuration."""

    name: str  # `<table>.<key>`
    default: Any  # as it would stand in the file; None for a setting that is absent
    problem: Callable[[Any], str | None]  # why a value given is not one of the setting


TRAINING_SETTINGS: dict[str, TrainingSetting] = {}
"""Every setting by name, but for those of the tables ``techniques`` and ``resources``: their registries have them."""


def register_setting(setting: TrainingSetting) -> None:
    table = setting.name.partition(".")[0]
    if setting.name in TRAINING_SETTINGS or table in (TECHNIQUES_TABLE, RESOURCES_TABLE):
        raise ValueError(f"the training setting {setting.name!r} is registered already")
    TRAINING_SETTINGS[setting.name] = setting


def _accepts(accepted: str, test: Callable[[Any], bool]) -> Callable[[Any], str | None]:
    return lambda value: None if test(value) else f"is {value!r}, not {accepted}"


def _names(value: Any) -> bool:
    return isinstance(value, list) and value != [] and all(isinstance(name, str) and name for name in value)


def _distribution(value: Mapping[str, Any]) -> Distribution:
    return Distribution(value["distribution"], {name: held for name, held in value.items() if name != "distribution"})


def _generator_setting(name: str, default: Distribution) -> TrainingSetting:
    low, high, integral = GENERATOR_RANGES[name]

    def problem(value: Any) -> str | None:
        if not isinstance(value, dict) or not isinstance(value.get("distribution"), str):
            return f'is {value!r}, not a table such as {{distribution = "constant", value = 1}}'
        return _distribution(value).problem(low, high, integral=integral)

    return TrainingSetting(f"generator.{name}", {"distribution": default.name, **default.params}, problem)


_a_path = _accepts("a path", lambda value: isinstance(value, str) and value != "")
register_setting(TrainingSetting("inputs.corpus_manifest", REQUIRED, _a_path))
register_setting(TrainingSetting("inputs.schema_split", REQUIRED, _a_path))
register_setting(TrainingSetting("inputs.schemas", None, _accepts("a list of one or more schema identifiers", _names)))
register_setting(TrainingSetting("run.seed", 0, _accepts("an integer >= 0", lambda value: type(value) is int and value >= 0)))
register_setting(TrainingSetting("run.workers", resources.spec(resources.WORKERS).default, resources.spec(resources.WORKERS).problem))
for _name in GENERATOR_RANGES:
    register_setting(_generator_setting(_name, getattr(GeneratorConfig(), _name)))


def _registry_problems(given: Mapping[str, Any]) -> list[Problem]:
    """What is wrong with the Techniques and Resource_Parameters given, by the checks a Run_Configuration makes."""
    prefix, problems, held = f"{RESOURCES_TABLE}.", [], {}
    for name, value in given.items():
        bare = name.removeprefix(prefix)
        if not name.startswith(prefix):
            held[name] = value
        elif bare in resources.RESOURCES and bare != resources.WORKERS:
            held[bare] = value
        else:
            problems.append(Problem((name,), (FILE,), "unknown setting"))
    return problems + problems_of({**default_settings(), **held}, dict.fromkeys(held, FILE))


@dataclass(frozen=True)
class TrainingConfig:
    """Every setting of a training run. Building one validates it and fills in the defaults.

    Raises one ``ConfigError`` that names every offending setting.
    """

    settings: Mapping[str, Any]  # by name, `<table>.<key>`; what is not given is at its default
    base: FilePath = field(default=FilePath(), compare=False)  # what the paths are relative to

    def __post_init__(self) -> None:
        given = dict(self.settings)
        tables = {TECHNIQUES_TABLE, RESOURCES_TABLE, *(name.partition(".")[0] for name in TRAINING_SETTINGS)}
        in_registries, problems = {}, []
        for name in sorted(given):
            table = name.partition(".")[0]
            if table not in tables:
                problems.append(Problem((name,), (FILE,), f"unknown table; the tables are {', '.join(sorted(tables))}"))
            elif table in (TECHNIQUES_TABLE, RESOURCES_TABLE):
                in_registries[name] = given[name]
            elif name not in TRAINING_SETTINGS:
                problems.append(Problem((name,), (FILE,), "unknown setting"))
            elif (problem := TRAINING_SETTINGS[name].problem(given[name])) is not None:
                problems.append(Problem((name,), (FILE,), problem))
        problems += [Problem((name,), (FILE,), "is missing") for name, one in sorted(TRAINING_SETTINGS.items()) if one.default is REQUIRED and name not in given]
        problems += _registry_problems(in_registries)
        if problems:
            raise ConfigError(problems)
        held = {name: one.default for name, one in TRAINING_SETTINGS.items()}
        held |= {TECHNIQUES_PREFIX + name: spec.default_enabled for name, spec in registry.TECHNIQUES.items()}
        held |= {f"{RESOURCES_TABLE}.{name}": default for name, default in resources.defaults().items() if name != resources.WORKERS}
        held |= given
        object.__setattr__(self, "settings", {name: held[name] for name in sorted(held)})

    @classmethod
    def from_tables(cls, tables: Mapping[str, Any], base: FilePath | None = None) -> TrainingConfig:
        """The configuration of a parsed ``train.toml``."""
        # A top-level key that is no table is reported as one that is not known.
        settings = {}
        for table, content in tables.items():
            settings |= {f"{table}.{key}": value for key, value in content.items()} if isinstance(content, dict) else {table: content}
        return cls(settings, base if base is not None else FilePath())

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> TrainingConfig:
        """The configuration in a file. ``ConfigError`` when it cannot be read or is not valid."""
        return cls.from_tables(load_config_file(path), FilePath(path).parent)

    def _table(self, table: str) -> dict[str, Any]:
        return {name[len(table) + 1 :]: value for name, value in self.settings.items() if name.startswith(f"{table}.")}

    @property
    def seed(self) -> int:
        return self.settings["run.seed"]

    @property
    def workers(self) -> int:
        return self.settings["run.workers"]

    @property
    def corpus_manifest(self) -> FilePath:
        return self.base / self.settings["inputs.corpus_manifest"]

    @property
    def schema_split(self) -> FilePath:
        return self.base / self.settings["inputs.schema_split"]

    @property
    def schemas(self) -> list[str] | None:
        """The schemas to train on; None for every one of the training and the validation split."""
        return self.settings["inputs.schemas"]

    @property
    def generator(self) -> GeneratorConfig:
        return GeneratorConfig(**{name: _distribution(value) for name, value in self._table("generator").items()})

    @property
    def techniques(self) -> dict[str, bool]:
        """Whether each registered Technique is on."""
        return self._table(TECHNIQUES_TABLE)

    @property
    def resources(self) -> dict[str, int | float]:
        """Every Resource_Parameter but ``workers``."""
        return self._table(RESOURCES_TABLE)

    def to_json(self) -> dict[str, dict[str, Any]]:
        """Every setting, by table and key. The paths are as they were given."""
        return {table: self._table(table) for table in sorted({name.partition(".")[0] for name in self.settings})}


# ---------------------------------------------------------------------------
# The schemas of a run
# ---------------------------------------------------------------------------


class TrainingError(RuntimeError):
    """A training run that failed: the stage, what went wrong, and the offending schemas if it is about schemas."""

    def __init__(self, stage: str, reason: str, schema_ids: Sequence[str] = ()) -> None:
        super().__init__(stage, reason, tuple(schema_ids))
        self.stage, self.reason, self.schema_ids = stage, reason, tuple(schema_ids)

    def __str__(self) -> str:
        return f"training failed in the stage {self.stage!r}: {self.reason}"


def verify_inputs(cfg: TrainingConfig, manifest: CorpusManifest, split: SchemaSplit) -> dict[str, list[str]]:
    """The identifiers of the schemas supplied, by split, in order.

    Raises one ``TrainingError`` listing every schema that is held out, is not in the Schema_Split, or cannot be
    read through the corpus manifest.
    """
    supplied = sorted(set(cfg.schemas)) if cfg.schemas is not None else sorted(schema_id for name in TRAINING_SPLITS for schema_id in split.ids(name))
    listed, offending = frozenset(manifest.ids()), {}
    for schema_id in supplied:
        held = split.split_of(schema_id)
        if held is None:
            offending[schema_id] = f"is not in the Schema_Split {split.id}"
        elif held == HELDOUT:
            offending[schema_id] = f"is held out by the Schema_Split {split.id}"
        elif schema_id not in listed:
            offending[schema_id] = "is not in the corpus manifest"
        else:
            try:
                manifest.schema_bytes(schema_id)
            except SplitFileError as error:
                offending[schema_id] = f"cannot be used: {error}"
    if offending:
        raise TrainingError(VERIFY, "; ".join(f"schema {schema_id!r} {reason}" for schema_id, reason in offending.items()), list(offending))
    return {name: [schema_id for schema_id in supplied if split.split_of(schema_id) == name] for name in TRAINING_SPLITS}


def cap_schemas(supplied: Mapping[str, Sequence[str]], most: int, seed: int) -> dict[str, list[str]]:
    """At most ``most`` of the schemas supplied, each split reduced in proportion to its size.

    The places left over by rounding down go to the larger remainder, to the training split on a tie. A split that
    has schemas keeps one if ``most`` allows it: without a validation-split schema no model could be calibrated.
    """
    sizes = {name: len(supplied[name]) for name in TRAINING_SPLITS}
    total = sum(sizes.values())
    if total <= most:
        return {name: list(supplied[name]) for name in TRAINING_SPLITS}
    (first, second) = TRAINING_SPLITS
    share = (2 * most * sizes[first] + total) // (2 * total)  # rounded to the nearest, up on a tie
    if most > 1 and sizes[first] and sizes[second]:
        share = min(max(share, 1), most - 1)
    places = {first: share, second: most - share}
    chosen = {}
    for name in TRAINING_SPLITS:
        picked = rng(seed, "train.subset", name).choice(sizes[name], size=places[name], replace=False) if places[name] else []
        chosen[name] = [sorted(supplied[name])[at] for at in sorted(int(at) for at in picked)]
    return chosen


# ---------------------------------------------------------------------------
# The training run
# ---------------------------------------------------------------------------

VERIFY: Final = "verify the inputs"
BUILD_INDEX: Final = "build the Corpus_Index"
GENERATE: Final = "generate collections"
FEATURIZE: Final = "featurize"
FIT_LABELING: Final = "fit the Labeling_Function thresholds"
WEAK_SUPERVISION: Final = "run weak supervision"
TRAIN_MODELS: Final = "train the Decision_Models"
TRAIN_SEMANTIC: Final = "train the Semantic_Type_Classifier"
CALIBRATE: Final = "calibrate"
FIT_THRESHOLDS: Final = "fit the Learned_Thresholds"
WRITE_MANIFEST: Final = "write the metrics and the manifest"
WRITE_BUNDLE: Final = "write the Model_Bundle"

LABELING_PREFIX: Final = "lf."  # of the names of the Learned_Thresholds the Labeling_Functions read


@dataclass
class TrainingState:
    """What the stages of one training run hand on."""

    cfg: TrainingConfig
    out_dir: FilePath
    split: SchemaSplit | None = None
    manifest: CorpusManifest | None = None
    schemas: dict[str, list[str]] = field(default_factory=dict)  # the identifiers chosen, by split
    data: TrainingData | None = None
    examples: ExampleSet | None = None
    models: dict[JudgmentKind, DecisionModel] = field(default_factory=dict)  # trained, not calibrated
    artifacts: dict[str, Any] = field(default_factory=dict)  # what the Model_Bundle is to hold, by name
    thresholds: dict[str, ThresholdRecord] = field(default_factory=dict)
    metrics: dict[str, dict[str, Any]] = field(default_factory=dict)  # by the name of the model
    omissions: list[Omission] = field(default_factory=list)
    record: TrainingManifest | None = None
    bundle_id: BundleId = ""

    @property
    def chosen(self) -> list[str]:
        return sorted(schema_id for ids in self.schemas.values() for schema_id in ids)

    def without(self, techniques: Iterable[str], artifacts: Iterable[str]) -> None:
        """The stage of artifacts whose Techniques are not built yet: they are off, and the artifacts omitted."""
        built = [technique for technique in techniques if self.cfg.techniques[technique]]
        if built:
            raise NotImplementedError(f"Technique {built[0]} is registered as implemented and the Trainer has no stage for it")
        self.omissions += [Omission(artifact, TECHNIQUE_OFF) for artifact in artifacts]


Stage = Callable[[TrainingState], None]
STAGES: dict[str, Stage] = {}
"""The stages of a training run by name, in the order they are taken."""


def stage(name: str) -> Callable[[Stage], Stage]:
    """Register the next stage."""

    def register(run: Stage) -> Stage:
        if name in STAGES:
            raise ValueError(f"the stage {name!r} is registered twice")
        STAGES[name] = run
        return run

    return register


def handed_to_a_fit(examples: KindExamples, wanted: str, split: SchemaSplit) -> KindExamples:
    """The examples, once each is known to be of the split ``wanted``, by its tag and by the Schema_Split (21.3)."""
    for schema_id, tag in zip(examples.schema_ids, examples.splits, strict=True):
        if tag != wanted or split.split_of(schema_id) != wanted:
            raise ValueError(f"an example of schema {schema_id!r}, tagged {tag!r}, is handed to a fit on the split {wanted!r}")
    return examples


@stage(VERIFY)
def _verify(state: TrainingState) -> None:
    state.split, state.manifest = SchemaSplit.load(state.cfg.schema_split), CorpusManifest.load(state.cfg.corpus_manifest)
    supplied = verify_inputs(state.cfg, state.manifest, state.split)
    state.schemas = cap_schemas(supplied, int(state.cfg.resources[resources.TRAIN_MAX_SCHEMAS]), state.cfg.seed)


@stage(BUILD_INDEX)
def _build_index(state: TrainingState) -> None:
    state.without(("corpus.name_suggest", "corpus.cf_suggest", "corpus.nearest_schema"), (CORPUS_INDEX,))


@stage(GENERATE)
def _generate_collections(state: TrainingState) -> None:
    cfg = state.cfg
    state.data = generate_training_data(state.split, state.manifest, state.chosen, cfg.generator, cfg.seed, cfg.workers, cfg.resources)  # type: ignore[arg-type]


@stage(FEATURIZE)
def _featurize(state: TrainingState) -> None:
    state.examples = build_examples(state.data.collections, state.cfg.workers, oracle_configuration(state.cfg.seed, state.cfg.resources))  # type: ignore[union-attr]


@stage(FIT_LABELING)
def _fit_labeling_thresholds(state: TrainingState) -> None:
    state.without(("decide.weak_supervision",), (name for name in thresholds.THRESHOLDS if name.startswith(LABELING_PREFIX)))


@stage(WEAK_SUPERVISION)
def _weak_supervision(state: TrainingState) -> None:
    state.without(("decide.weak_supervision",), (name for kind in JUDGMENT_CLASSES for name in (f"label_model.{kind}", decision_model_artifact(kind, "weak"))))


@stage(TRAIN_MODELS)
def _train_models(state: TrainingState) -> None:
    from jsinfer.learn.decision_models import train_decision_model  # noqa: PLC0415 - it imports the examples from here

    for kind, examples in state.examples.kinds.items():  # type: ignore[union-attr]
        if not state.cfg.techniques[model_technique(kind)]:
            state.omissions.append(Omission(decision_model_artifact(kind, "synthetic"), TECHNIQUE_OFF))
            continue
        handed_to_a_fit(examples.part(TRAIN), TRAIN, state.split)  # type: ignore[arg-type]
        found = train_decision_model(kind, examples, state.cfg.seed)
        if isinstance(found, Omission):
            state.omissions.append(found)
        else:
            state.models[kind] = found


@stage(TRAIN_SEMANTIC)
def _train_semantic(state: TrainingState) -> None:
    state.without(("values.semantic_type",), (SEMANTIC_CLASSIFIER,))


@stage(CALIBRATE)
def _calibrate(state: TrainingState) -> None:
    from jsinfer.learn.decision_models import calibrate, validation_metrics  # noqa: PLC0415 - as above

    for kind, model in state.models.items():
        val = handed_to_a_fit(state.examples.kinds[kind].part(VAL), VAL, state.split)  # type: ignore[union-attr, arg-type]
        found = calibrate(model, val)
        if isinstance(found, Omission):
            state.omissions.append(found)
            continue
        name = decision_model_artifact(kind, "synthetic")
        state.artifacts[name] = found
        state.metrics[name] = asdict(validation_metrics(model, found, val, int(state.cfg.resources[resources.ECE_BINS])))


@stage(FIT_THRESHOLDS)
def _fit_thresholds(state: TrainingState) -> None:
    from jsinfer.learn.fitting import fit_thresholds  # noqa: PLC0415 - as above

    cfg, split = state.cfg, state.split
    assert split is not None and state.data is not None
    val = [collection for collection in state.data.collections if collection.split == VAL and split.split_of(collection.schema_id) == VAL]
    # The Trainer asks no Decision_Model here, whatever the configuration says of them.
    asked = [model_technique(kind) for kind in JUDGMENT_CLASSES]
    states = {TECHNIQUES_PREFIX + name: on for name, on in cfg.techniques.items() if name not in asked}
    config = oracle_configuration(cfg.seed, cfg.resources).with_flags(states)
    data = training_data_id(split, state.chosen, cfg.generator, cfg.seed, cfg.resources)
    names = [name for name in thresholds.THRESHOLDS if not name.startswith(LABELING_PREFIX)]
    for name, found in fit_thresholds(val, config, data, names).items():
        if isinstance(found, Omission):
            state.omissions.append(found)
        else:
            state.thresholds[name] = found


@stage(WRITE_MANIFEST)
def _write_manifest(state: TrainingState) -> None:
    assert state.split is not None and state.data is not None and state.examples is not None
    excluded = {exclusion.schema_id: f"{exclusion.reason}: {exclusion.detail}" for exclusion in state.data.exclusions}
    state.record = TrainingManifest(
        training_config=state.cfg.to_json(), seed=state.cfg.seed, schema_split={"id": state.split.id, "seed": state.split.seed},
        schemas={name: [schema_id for schema_id in ids if schema_id not in excluded] for name, ids in state.schemas.items()},
        excluded_schemas=[{"id": schema_id, "reason": reason} for schema_id, reason in excluded.items()],
        collections=[{"schema_id": one.schema_id, "k": one.k, "split": one.split, "sampled_params": one.params.to_json()} for one in state.data.collections],
        example_exclusions=state.examples.excluded, omitted_artifacts=[omission.to_json() for omission in state.omissions], metrics=state.metrics,
    )  # fmt: skip


@stage(WRITE_BUNDLE)
def _write_bundle(state: TrainingState) -> None:
    assert state.record is not None
    state.bundle_id = write_bundle(state.out_dir, state.artifacts, state.thresholds.values(), state.record)


def run_counts(state: TrainingState) -> dict[str, int]:
    """What the cost of a finished run comes from, by name."""
    assert state.data is not None and state.examples is not None
    return {
        "schemas used": len(state.chosen) - len(state.data.exclusions),
        "collections": len(state.data.collections),
        "documents": sum(len(collection.documents) for collection in state.data.collections),
        "values generated": sum(state.data.written.values()),
        **{f"examples of {kind}": len(examples) for kind, examples in state.examples.kinds.items()},
    }


Observer = Callable[[str, float, TrainingState], None]
"""Called after every stage with its name, the wall-clock seconds it took, and the state it left."""


class Trainer:
    """Makes Model_Bundles. It holds no state."""

    def run(self, cfg: TrainingConfig, out_dir: str | os.PathLike[str], observer: Observer | None = None) -> BundleId:
        """Train under ``cfg`` and write the Model_Bundle ``out_dir/<identifier>``; returns the identifier.

        Raises a ``TrainingError`` naming the stage that failed, with its error as the cause. No Model_Bundle, whole
        or in part, is then in ``out_dir``.
        """
        state = TrainingState(cfg, FilePath(out_dir))
        for name, run in STAGES.items():
            try:
                with stopwatch() as watch:
                    run(state)
            except TrainingError:
                raise
            except Exception as error:
                raise TrainingError(name, f"{type(error).__name__}: {error}") from error
            if observer is not None:
                observer(name, watch.seconds, state)
        return state.bundle_id
