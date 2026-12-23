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

        [weak_supervision]                           # off unless `enabled`; both manifests are needed when it is on
        enabled = true
        unlabeled_manifest = "unlabeled.json"        # {"collections": [{"id": "logs", "documents": "logs.jsonl"}, ...]}
        real_datasets_manifest = "real/manifest.json"
        slice_sizes = [10, 100]                      # besides each whole collection, slices of these many documents
        slices_per_size = 2

    A setting outside the tables ``techniques`` and ``resources`` is described by a ``TrainingSetting``; a task that needs a new one, or a
    new table, registers it with ``register_setting``.

A training run
    ``Trainer.run`` takes the stages of ``STAGES`` in order. Each works on one ``TrainingState``. The bundle is
    written by the last stage alone, so a run that fails leaves none, and the ``TrainingError`` names the stage.
    What is not produced is recorded with the reason, and the run goes on.

The Corpus_Index (24.1)
    The stage that builds it reads the schemas chosen of the training split and no other, counts their field
    definitions and the Constraints these declare, by the definition's name and by the names of its siblings
    (``corpus.index``), and writes two files whose bytes depend on their content alone: ``corpus/index.sqlite``
    and ``corpus/paths.jsonl``. With every Technique of the Corpus_Advisor off, the index is omitted.
    ``corpus.suggest_min_confidence`` is fitted with the other Learned_Thresholds, on what that index suggests for
    the fields of the validation-split collections to the suggesting Techniques that are on.

The Semantic_Type_Classifier (21.4 to 21.6, 21.9)
    Its stage makes a row of every field of the generated collections that was given a string
    (``learn.semantic_model.semantic_rows``), with the label the Synthetic_Generator recorded for the field, and
    fits the classifier to the rows of the training split. The calibration stage fits its sigmoids on the rows of
    the validation split and measures it there, and hands the model (``semantic_type``) and the mapping of its
    classes (``semantic_mapping``) to the bundle writer. Both are omitted, with one reason, when the Technique is
    off, when a split has no such field, or when the training split has one semantic type alone.
    ``semantic.min_probability`` is fitted with the other Learned_Thresholds, on what the calibrated classifier
    predicts for the fields of the validation-split collections.

Weak supervision (Requirement 23)
    ``[weak_supervision] enabled`` is how the weak supervision Technique is enabled in a training configuration.
    The stage of the Labeling_Function thresholds fits each ``lf.<id>.<name>`` on the validation-split examples of
    the kind of its function. The weak supervision stage reads the unlabeled collections (``read_unlabeled``:
    documents as the Ingestor parses them, in ``documents`` of an entry, one path or a list, relative to the manifest
    file), leaves out what the Evaluation_Harness is evaluated on, and records the Judgment_Calls of each collection
    and of seeded slices of it under the configuration of the oracle runs, with no label (``record_unlabeled``).
    ``weak_labels`` makes the vote matrix of a kind, fits the label model on it, and keeps as weak examples the
    rows with one most probable class. A kind with a weak example gets its label model in the Model_Bundle and a
    second Decision_Model, fitted to the training-split examples and the weak ones; both models of a kind are
    calibrated and measured on the same validation-split examples. ``labeling_statistics`` gives what the manifest
    says of each Labeling_Function.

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
import tempfile
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import asdict, dataclass, field, replace
from pathlib import Path as FilePath
from typing import TYPE_CHECKING, Any, Final, Protocol, TypeVar

import numpy as np

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, SchemaSplit, SplitFileError
from jsinfer.config import registry, resources, thresholds
from jsinfer.config.run_config import TECHNIQUES_PREFIX, ConfigError, InputOptions, RunConfiguration, load_config_file
from jsinfer.config.tables import REQUIRED, RESOURCES_TABLE, TECHNIQUES_TABLE, Setting, accepts, flatten, is_names, resolve, table_of
from jsinfer.core.determinism import canonical_bytes, digest, rng
from jsinfer.core.report import NoDocumentsError
from jsinfer.core.paths import ELEM, ELEM_STEP, KEY, MAPVAL_STEP, ROOT, Path, key_step
from jsinfer.core.workers import run_chunks, stopwatch
from jsinfer.decide.engine import Candidate, Decision, DecisionEngine, DecisionPoint
from jsinfer.io.ingest import Ingestor
from jsinfer.learn.bundle import (
    CORPUS_INDEX, CORPUS_PATHS, SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING, TECHNIQUE_OFF, BundleId, Omission, TrainingManifest, decision_model_artifact,
    write_bundle,
)  # fmt: skip
from jsinfer.corpus.index import CorpusIndex, IndexedSchema, index_bytes, indexed_schema, paths_bytes
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.learn.features import FEATURE_VERSION, feature_spec
from jsinfer.learn.label_model import DawidSkene
from jsinfer.learn.labeling_functions import LabelingFunction, functions_of, vote_matrix
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, JudgmentKind, Label
from jsinfer.learn.synth import GENERATOR_RANGES, Distribution, GeneratorConfig, TrainingData, generate_training_data
from jsinfer.learn.synth_values import split_for_training
from jsinfer.pipeline.infer import JsonlSource, run_pipeline

if TYPE_CHECKING:
    from jsinfer.bench.real import RealDatasets
    from jsinfer.core.views import View
    from jsinfer.decide.context import InferenceContext
    from jsinfer.learn.decision_models import DecisionModel
    from jsinfer.learn.fitting import ThresholdRecord
    from jsinfer.learn.semantic_model import SemanticRows
    from jsinfer.learn.synth import GeneratedCollection
    from jsinfer.values.semantic import SemanticModel

Labels = Mapping[tuple[Path, JudgmentKind], Label]

FEATURIZE_STAGE: Final = "featurization"
EMPTY_BUNDLE: Final = "bundles/empty"
UNKNOWN_LABEL: Final = "unknown-label"
NO_OBSERVATION: Final = "no-observation"
EXCLUSION_CAUSES: Final = (UNKNOWN_LABEL, NO_OBSERVATION)
TRAINING_SPLITS: Final = (TRAIN, VAL)


WEAK_SUPERVISION_TECHNIQUE: Final = "decide.weak_supervision"
ADVISOR_TECHNIQUES: Final = ("corpus.name_suggest", "corpus.cf_suggest", "corpus.nearest_schema")
SEMANTIC_TECHNIQUE: Final = "values.semantic_type"
SEMANTIC_ARTIFACTS: Final = (SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING)  # written together or not at all
"""The Techniques of the Corpus_Advisor: the Corpus_Index is built while one of them is on."""
CROSS_PATH_TECHNIQUES: Final = ("structure.shared_defs", "structure.recursion")
"""Off in every run the Trainer makes: their Judgment_Calls cross Paths and carry no planted label, and a merge
would move the calls of a Path off the Paths of the source schema."""


def model_technique(kind: JudgmentKind) -> str:
    """The Technique that asks the Decision_Model of a Judgment_Call kind."""
    (found,) = [technique for technique in registry.decision_point(kind).serving if technique.startswith("decide.dm_")]
    return found


def oracle_configuration(seed: int, settings: Mapping[str, int | float] | None = None) -> RunConfiguration:
    """The Run_Configuration of every inference run the Trainer makes.

    It uses no trained artifact and no Learned_Threshold, whatever the default Model_Bundle holds. The
    Decision_Model Techniques are off, and so are the two Techniques that work across Paths
    (``CROSS_PATH_TECHNIQUES``); every other one is at its default. ``settings`` are the
    Resource_Parameters of the training configuration, without ``workers``.
    """
    models = {TECHNIQUES_PREFIX + model_technique(kind): False for kind in JUDGMENT_CLASSES}
    across = dict.fromkeys((TECHNIQUES_PREFIX + technique for technique in CROSS_PATH_TECHNIQUES), False)
    return RunConfiguration.resolve({**(settings or {}), "seed": seed, "model_bundle": EMPTY_BUNDLE, resources.WORKERS: 1, **models, **across})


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
    try:
        return _recorded(collection.documents, labels, config)
    except Exception as error:
        raise FeaturizationError(collection.schema_id, collection.k, f"{type(error).__name__}: {error}") from error


def _recorded(documents: Sequence[bytes], labels: Labels | None, config: RunConfiguration) -> list[Example]:
    """The Judgment_Calls of one inference run on documents given as JSON texts, recorded by ``RecordingEngine``s."""
    engines: list[RecordingEngine] = []

    def recording(ctx: InferenceContext) -> RecordingEngine:
        engines.append(RecordingEngine(ctx, labels))
        return engines[-1]

    run_pipeline(JsonlSource(b"\n".join(documents)), config, engine_factory=recording)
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

TrainingSetting = Setting
"""One setting of a training configuration: its name, its default, and what is wrong with a value given."""

TRAINING_SETTINGS: dict[str, TrainingSetting] = {}
"""Every setting by name, but for those of the tables ``techniques`` and ``resources``: their registries have them."""


def register_setting(setting: TrainingSetting) -> None:
    table = setting.name.partition(".")[0]
    if setting.name in TRAINING_SETTINGS or table in (TECHNIQUES_TABLE, RESOURCES_TABLE):
        raise ValueError(f"the training setting {setting.name!r} is registered already")
    TRAINING_SETTINGS[setting.name] = setting


def _distribution(value: Mapping[str, Any]) -> Distribution:
    return Distribution(value["distribution"], {name: held for name, held in value.items() if name != "distribution"})


def _generator_setting(name: str, default: Distribution) -> TrainingSetting:
    low, high, integral = GENERATOR_RANGES[name]

    def problem(value: Any) -> str | None:
        if not isinstance(value, dict) or not isinstance(value.get("distribution"), str):
            return f'is {value!r}, not a table such as {{distribution = "constant", value = 1}}'
        return _distribution(value).problem(low, high, integral=integral)

    return TrainingSetting(f"generator.{name}", {"distribution": default.name, **default.params}, problem)


_a_path = accepts("a path", lambda value: isinstance(value, str) and value != "")
register_setting(TrainingSetting("inputs.corpus_manifest", REQUIRED, _a_path))
register_setting(TrainingSetting("inputs.schema_split", REQUIRED, _a_path))
register_setting(TrainingSetting("inputs.schemas", None, accepts("a list of one or more schema identifiers", is_names)))
register_setting(TrainingSetting("run.seed", 0, accepts("an integer >= 0", lambda value: type(value) is int and value >= 0)))
register_setting(TrainingSetting("run.workers", resources.spec(resources.WORKERS).default, resources.spec(resources.WORKERS).problem))
for _name in GENERATOR_RANGES:
    register_setting(_generator_setting(_name, getattr(GeneratorConfig(), _name)))


def _is_count(value: Any, least: int) -> bool:
    return type(value) is int and value >= least


register_setting(TrainingSetting("weak_supervision.enabled", False, accepts("true or false", lambda value: isinstance(value, bool))))
register_setting(TrainingSetting("weak_supervision.unlabeled_manifest", None, _a_path))
register_setting(TrainingSetting("weak_supervision.real_datasets_manifest", None, _a_path))
register_setting(TrainingSetting(
    "weak_supervision.slice_sizes", [], accepts("a list of integers >= 1", lambda value: isinstance(value, list) and all(_is_count(size, 1) for size in value))
))  # fmt: skip
register_setting(TrainingSetting("weak_supervision.slices_per_size", 0, accepts("an integer >= 0", lambda value: _is_count(value, 0))))


@dataclass(frozen=True)
class TrainingConfig:
    """Every setting of a training run. Building one validates it and fills in the defaults.

    Raises one ``ConfigError`` that names every offending setting.
    """

    settings: Mapping[str, Any]  # by name, `<table>.<key>`; what is not given is at its default
    base: FilePath = field(default=FilePath(), compare=False)  # what the paths are relative to

    def __post_init__(self) -> None:
        object.__setattr__(self, "settings", resolve(self.settings, TRAINING_SETTINGS, (TECHNIQUES_TABLE, RESOURCES_TABLE)))

    @classmethod
    def from_tables(cls, tables: Mapping[str, Any], base: FilePath | None = None) -> TrainingConfig:
        """The configuration of a parsed ``train.toml``."""
        return cls(flatten(tables), base if base is not None else FilePath())

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> TrainingConfig:
        """The configuration in a file. ``ConfigError`` when it cannot be read or is not valid."""
        return cls.from_tables(load_config_file(path), FilePath(path).parent)

    def _table(self, table: str) -> dict[str, Any]:
        return table_of(self.settings, table)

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

    @property
    def weak_supervision(self) -> bool:
        """Whether the weak supervision Technique is enabled in this training configuration (23.2, 23.4): by
        ``[weak_supervision] enabled``, unless the Technique is switched off in the table ``techniques``."""
        return self.settings["weak_supervision.enabled"] and self.techniques[WEAK_SUPERVISION_TECHNIQUE]

    def _file(self, name: str) -> FilePath | None:
        given = self.settings[name]
        return None if given is None else self.base / given

    @property
    def unlabeled_manifest(self) -> FilePath | None:
        return self._file("weak_supervision.unlabeled_manifest")

    @property
    def real_datasets_manifest(self) -> FilePath | None:
        return self._file("weak_supervision.real_datasets_manifest")

    @property
    def slice_sizes(self) -> list[int]:
        """The sizes of the slices drawn of each unlabeled collection, ascending, each once."""
        return sorted(set(self.settings["weak_supervision.slice_sizes"]))

    @property
    def slices_per_size(self) -> int:
        return self.settings["weak_supervision.slices_per_size"]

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
# Weak supervision
# ---------------------------------------------------------------------------

WHOLE: Final = "whole"  # the part of an unlabeled collection that is all of it
SLICE_PURPOSE: Final = "ws.slice"
NO_IDENTIFIER: Final = "has no identifier"
NO_LOCATION: Final = "gives no location of its documents: 'documents' is a path or a list of paths"
REPEATED: Final = "repeats the identifier of an earlier entry"
REAL_IDENTIFIER: Final = "has the identifier of a Real_Dataset"
UNREADABLE: Final = "its documents cannot be read"
NO_DOCUMENT: Final = "holds no parseable document"
ALL_REAL: Final = "every document of it is a document of a Real_Dataset"
NO_WEAK_EXAMPLE: Final = "weak supervision gave no weakly labeled example of the kind"
_NOT_READ: Final = ("the file cannot be read", "the directory cannot be read")  # how the Ingestor describes an input it could not open


def check_weak_supervision(cfg: TrainingConfig) -> None:
    """``TrainingError`` when weak supervision is enabled and one of its two manifest files is not given or cannot be
    read: without the Real_Dataset definitions the unlabeled collections cannot be told from what is evaluated on."""
    if not cfg.weak_supervision:
        return
    problems = []
    for name, file in (("unlabeled_manifest", cfg.unlabeled_manifest), ("real_datasets_manifest", cfg.real_datasets_manifest)):
        if file is None:
            problems.append(f"`weak_supervision.{name}` is not given")
            continue
        try:
            with file.open("rb"):
                pass
        except OSError as error:
            problems.append(f"`weak_supervision.{name}`, {file}, cannot be read: {error.strerror or error}")
    if problems:
        raise TrainingError(WEAK_SUPERVISION, "weak supervision is enabled and " + "; ".join(problems))


@dataclass(frozen=True, eq=False)
class Unlabeled:
    """An unlabeled Document_Collection that is given to the Weak_Supervision_Module."""

    id: str
    documents: tuple[bytes, ...]  # each as one line of JSON, in the order they were read


@dataclass(frozen=True, eq=False)
class UnlabeledRead:
    """What a manifest of unlabeled collections came to."""

    collections: tuple[Unlabeled, ...]  # in the order of the manifest
    excluded: tuple[tuple[str, str], ...]  # the identifier and the reason of each entry that is not used
    removed: int  # the documents left out of the collections because a Real_Dataset has them


def _parsed(files: Sequence[FilePath]) -> tuple[list[Any], str | None]:
    """The documents of some inputs as the Ingestor of an inference run reads them, or why there is none."""
    try:
        read = Ingestor(InputOptions()).ingest(list(files))
    except ConfigError as error:
        return [], f"{UNREADABLE}: {error}"
    except NoDocumentsError as error:
        errors = list(getattr(error, "errors", []))
        if errors and all(one.description.startswith(_NOT_READ) for one in errors):
            return [], f"{UNREADABLE}: {errors[0].description}"
        return [], NO_DOCUMENT
    return [read.store[index] for index in range(len(read.origins))], None


def real_document_keys(real: RealDatasets) -> frozenset[bytes]:
    """A key for each document and Negative_Document of the Real_Datasets, equal for equal JSON values (``1`` and
    ``1.0``, and objects whatever the order of their keys)."""
    from jsinfer.bench.synthetic import value_key  # noqa: PLC0415 - the benchmark imports the Trainer's modules

    return frozenset(value_key(value) for dataset in real.datasets for value in _parsed([*dataset.documents, *dataset.negatives])[0])


def read_unlabeled(manifest: FilePath, real: RealDatasets) -> UnlabeledRead:
    """Read the unlabeled collections a manifest file lists, without what the Real_Datasets hold (23.2, 23.6, 23.7).

    An entry is not used when it has no identifier or no location, repeats an identifier, has the identifier of a
    Real_Dataset, cannot be read, or holds no parseable document, or none that is not also a document of a
    Real_Dataset. ``ValueError`` for a file that is not a JSON object with a list ``collections``.
    """
    from jsinfer.bench.synthetic import value_key  # noqa: PLC0415 - as above
    from jsinfer.io.ingest import ParseFailure, parse_document  # noqa: PLC0415

    try:
        held = parse_document(manifest.read_bytes())[0]
    except ParseFailure as failure:
        raise ValueError(f"{manifest}: is not valid JSON: {failure}") from None
    if not isinstance(held, dict) or not isinstance(held.get("collections"), list):
        raise ValueError(f"{manifest}: has no list 'collections'")
    real_ids, real_keys = {dataset.id for dataset in real.datasets}, real_document_keys(real)
    kept: list[Unlabeled] = []
    excluded: list[tuple[str, str]] = []
    seen: set[str] = set()
    removed = 0
    for number, entry in enumerate(held["collections"]):
        identifier = entry.get("id") if isinstance(entry, dict) else None
        if not isinstance(identifier, str) or not identifier:
            excluded.append((f"collections[{number}]", NO_IDENTIFIER))
            continue
        if identifier in seen:
            excluded.append((identifier, REPEATED))
            continue
        seen.add(identifier)
        located = entry.get("documents")
        located = [located] if isinstance(located, str) else located
        if identifier in real_ids:
            excluded.append((identifier, REAL_IDENTIFIER))
        elif not isinstance(located, list) or not located or not all(isinstance(one, str) and one for one in located):
            excluded.append((identifier, NO_LOCATION))
        else:
            values, problem = _parsed([manifest.parent / one for one in located])
            own = [value for value in values if value_key(value) not in real_keys]
            removed += len(values) - len(own)
            if problem is not None or not own:
                excluded.append((identifier, problem or ALL_REAL))
            else:
                kept.append(Unlabeled(identifier, tuple(canonical_bytes(value) for value in own)))
    return UnlabeledRead(tuple(kept), tuple(excluded), removed)


def slices_of(collection: Unlabeled, sizes: Iterable[int], per_size: int, seed: int) -> list[tuple[str, tuple[bytes, ...]]]:
    """The parts of a collection that are recorded, each with its name: the whole, and ``per_size`` slices of each
    size, drawn without replacement and in the order of the documents. A size the collection does not exceed gives
    no slice: it would be the whole again."""
    parts, n = [(WHOLE, collection.documents)], len(collection.documents)
    for size in sorted(set(sizes)):
        for number in range(per_size if size < n else 0):
            rows = np.sort(rng(seed, SLICE_PURPOSE, collection.id, size, number).choice(n, size=size, replace=False))
            parts.append((f"{size}/{number}", tuple(collection.documents[row] for row in rows.tolist())))
    return parts


@dataclass(frozen=True, eq=False)
class Recorded:
    """The Judgment_Calls of one part of an unlabeled collection, in their order."""

    collection: str
    part: str
    examples: list[Example]


def _record_unit(unit: tuple[str, str, tuple[bytes, ...], RunConfiguration]) -> Recorded:
    identifier, part, documents, config = unit
    try:
        return Recorded(identifier, part, _recorded(documents, None, config))
    except Exception as error:
        raise RuntimeError(f"unlabeled collection {identifier!r}, part {part}: {type(error).__name__}: {error}") from error


def record_unlabeled(
    collections: Iterable[Unlabeled], sizes: Iterable[int], per_size: int, seed: int, workers: int, config: RunConfiguration
) -> list[Recorded]:  # fmt: skip
    """Run each part of each collection through the pipeline under ``config``, an ``oracle_configuration``, and keep
    the feature vector of every Judgment_Call with a candidate of both classes. No label is forced. The result does
    not depend on ``workers``."""
    sizes = list(sizes)
    units = [(collection.id, part, documents, config) for collection in collections for part, documents in slices_of(collection, sizes, per_size, seed)]
    return run_chunks(_record_unit, units, workers, WEAK_SUPERVISION)


def recorded_features(recorded: Iterable[Recorded], kind: JudgmentKind) -> np.ndarray:
    """The feature vectors recorded for a kind, a row each, in the order of the parts."""
    rows = [example.features for part in recorded for example in part.examples if example.kind == kind]
    return np.array(rows, dtype=np.float64).reshape(len(rows), feature_spec()["entries"][kind]["dimension"])


@dataclass(frozen=True, eq=False)
class WeakLabels:
    """The votes at the recorded Judgment_Calls of a kind, the label model fitted on them, and the weak examples."""

    kind: JudgmentKind
    votes: np.ndarray  # (recorded, functions), -1 for an abstention
    model: DawidSkene
    posteriors: np.ndarray  # (recorded, classes); NaN where every function abstained
    rows: np.ndarray  # the recorded Judgment_Calls that are weak examples
    features: np.ndarray  # of the weak examples
    targets: np.ndarray  # the most probable class of each
    weights: np.ndarray  # its probability

    def __len__(self) -> int:
        return len(self.rows)


def weak_labels(
    kind: JudgmentKind, features: np.ndarray, functions: Sequence[LabelingFunction], cuts: Mapping[str, float], max_iter: int, tol: float
) -> WeakLabels:  # fmt: skip
    """Vote with ``functions`` at each recorded Judgment_Call, fit one label model on all the rows, and keep as weak
    examples the rows with a probabilistic label whose highest probability one class alone has (23.3, 23.4)."""
    votes = vote_matrix(functions, features, cuts)
    model = DawidSkene(max_iter, tol).fit(votes, len(JUDGMENT_CLASSES[kind]))
    posteriors = model.predict_proba(votes)
    top = posteriors.max(axis=1) if len(posteriors) else np.zeros(0, dtype=np.float64)  # NaN where there is no label
    rows = np.flatnonzero((posteriors == top[:, None]).sum(axis=1) == 1)
    return WeakLabels(kind, votes, model, posteriors, rows, features[rows], posteriors[rows].argmax(axis=1).astype(np.int64), top[rows])


def _share(count: int, of: int) -> float | None:
    return count / of if of else None


def labeling_statistics(
    functions: Sequence[LabelingFunction], votes: np.ndarray | None, estimated: Sequence[float] | None, val_votes: np.ndarray, val_targets: np.ndarray
) -> list[dict[str, Any]]:  # fmt: skip
    """What the training manifest records of each Labeling_Function of one kind (23.5).

    ``votes`` are those at the recorded Judgment_Calls of the kind (a row each, a column per function, -1 for an
    abstention), None when none was recorded; ``estimated`` the accuracies of the fitted label model, None without
    one; ``val_votes`` and ``val_targets`` the votes and the labels at the labeled validation-split examples.

    coverage      the share of the recorded Judgment_Calls at which the function votes
    conflict      the share of those at which another function of the kind votes another outcome
    est_acc       the accuracy the label model estimates
    measured_acc  the share of its votes at the validation-split examples that are the label

    Each is None where it is not defined: no Judgment_Call recorded, no vote there, no label model, no vote at a
    labeled validation-split example.
    """
    held = np.asarray(votes if votes is not None else np.zeros((0, len(functions))), dtype=np.int64).reshape(-1, len(functions))
    val_votes = np.asarray(val_votes, dtype=np.int64).reshape(-1, len(functions))
    val_targets = np.asarray(val_targets, dtype=np.int64)
    rows = []
    for column, function in enumerate(functions):
        own, others = held[:, column], np.delete(held, column, axis=1)
        voted = own >= 0
        differs = ((others >= 0) & (others != own[:, None])).any(axis=1) & voted
        checked = val_votes[:, column] >= 0
        rows.append({
            "id": function.id, "kind": function.kind, "source": function.source,
            "coverage": _share(int(voted.sum()), len(held)), "conflict": _share(int(differs.sum()), int(voted.sum())),
            "est_acc": None if estimated is None else float(estimated[column]),
            "measured_acc": _share(int((val_votes[checked, column] == val_targets[checked]).sum()), int(checked.sum())),
        })  # fmt: skip
    return rows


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

LABELING_PREFIX: Final = thresholds.LABELING_PREFIX  # of the names of the Learned_Thresholds the Labeling_Functions read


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
    unlabeled: UnlabeledRead | None = None  # with weak supervision on
    indexed: list[IndexedSchema] | None = None  # what the Corpus_Index holds; None when it is not built
    weak: dict[JudgmentKind, WeakLabels] = field(default_factory=dict)  # for each kind with a recorded Judgment_Call
    models: dict[JudgmentKind, DecisionModel] = field(default_factory=dict)  # trained, not calibrated
    weak_models: dict[JudgmentKind, DecisionModel] = field(default_factory=dict)  # the weakly supervised ones, likewise
    semantic: tuple[SemanticModel, SemanticRows] | None = None  # the Semantic_Type_Classifier, not calibrated, and the rows of both splits
    labeling: list[dict[str, Any]] = field(default_factory=list)  # the statistics of the Labeling_Functions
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


class _Tagged(Protocol):
    """Examples that say the schema and the split of each."""

    schema_ids: tuple[str, ...]
    splits: tuple[str, ...]


Tagged = TypeVar("Tagged", bound=_Tagged)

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


def handed_to_a_fit(examples: Tagged, wanted: str, split: SchemaSplit) -> Tagged:
    """The examples, once each is known to be of the split ``wanted``, by its tag and by the Schema_Split (21.3).
    They are those of a Judgment_Call kind, or the rows of the Semantic_Type_Classifier."""
    for schema_id, tag in zip(examples.schema_ids, examples.splits, strict=True):
        if tag != wanted or split.split_of(schema_id) != wanted:
            raise ValueError(f"an example of schema {schema_id!r}, tagged {tag!r}, is handed to a fit on the split {wanted!r}")
    return examples


@stage(VERIFY)
def _verify(state: TrainingState) -> None:
    state.split, state.manifest = SchemaSplit.load(state.cfg.schema_split), CorpusManifest.load(state.cfg.corpus_manifest)
    supplied = verify_inputs(state.cfg, state.manifest, state.split)
    state.schemas = cap_schemas(supplied, int(state.cfg.resources[resources.TRAIN_MAX_SCHEMAS]), state.cfg.seed)


def index_schemas(manifest: CorpusManifest, split: SchemaSplit, schema_ids: Iterable[str], ref_depth: int, max_paths: int) -> list[IndexedSchema]:
    """What the Corpus_Index holds of each of the schemas, which are of the training split (24.1).

    A schema the Schema_Loader refuses is not indexed. Raises ``ValueError`` for a schema of another split.
    """
    sources = {entry.id: entry.source for entry in manifest.schemas}
    indexed = []
    for schema_id in sorted(set(schema_ids)):
        if split.split_of(schema_id) != TRAIN:
            raise ValueError(f"schema {schema_id!r} is of the split {split.split_of(schema_id)!r}; the Corpus_Index is built from the training split")
        try:
            model = load_schema(manifest.schema_bytes(schema_id))
        except (SchemaLoadError, SplitFileError):
            continue
        indexed.append(indexed_schema(schema_id, sources[schema_id], model, ref_depth, max_paths))
    return indexed


@stage(BUILD_INDEX)
def _build_index(state: TrainingState) -> None:
    cfg = state.cfg
    assert state.manifest is not None and state.split is not None
    if not any(cfg.techniques[technique] for technique in ADVISOR_TECHNIQUES):
        state.omissions.append(Omission(CORPUS_INDEX, TECHNIQUE_OFF))
        return
    depth, most = int(cfg.resources[resources.NEAREST_REF_DEPTH]), int(cfg.resources[resources.NEAREST_MAX_PATHS])
    state.indexed = index_schemas(state.manifest, state.split, state.schemas[TRAIN], depth, most)
    state.artifacts[CORPUS_INDEX], state.artifacts[CORPUS_PATHS] = index_bytes(state.indexed), paths_bytes(state.indexed)


@stage(GENERATE)
def _generate_collections(state: TrainingState) -> None:
    cfg = state.cfg
    state.data = generate_training_data(state.split, state.manifest, state.chosen, cfg.generator, cfg.seed, cfg.workers, cfg.resources)  # type: ignore[arg-type]


@stage(FEATURIZE)
def _featurize(state: TrainingState) -> None:
    state.examples = build_examples(state.data.collections, state.cfg.workers, oracle_configuration(state.cfg.seed, state.cfg.resources))  # type: ignore[union-attr]


@stage(FIT_LABELING)
def _fit_labeling_thresholds(state: TrainingState) -> None:
    from jsinfer.learn.fitting import fit_thresholds, labeling_validation  # noqa: PLC0415 - it imports the examples from here

    cfg, split = state.cfg, state.split
    assert split is not None and state.data is not None and state.examples is not None
    names = sorted(name for name in thresholds.THRESHOLDS if name.startswith(LABELING_PREFIX))
    if not cfg.weak_supervision:
        state.omissions += [Omission(name, TECHNIQUE_OFF) for name in names]
        return
    val = [collection for collection in state.data.collections if collection.split == VAL and split.split_of(collection.schema_id) == VAL]
    for examples in state.examples.kinds.values():
        handed_to_a_fit(examples.part(VAL), VAL, split)
    config = oracle_configuration(cfg.seed, cfg.resources)
    data = training_data_id(split, state.chosen, cfg.generator, cfg.seed, cfg.resources)
    built = {thresholds.LABELING_VOTES: labeling_validation(state.examples.kinds, val, config, data)}
    for name, found in fit_thresholds(val, config, data, names, built=built, gated=False).items():
        if isinstance(found, Omission):
            state.omissions.append(found)
        else:
            state.thresholds[name] = found


@stage(WEAK_SUPERVISION)
def _weak_supervision(state: TrainingState) -> None:
    from jsinfer.bench.real import load_real_datasets  # noqa: PLC0415 - the benchmark imports the Trainer's modules

    cfg = state.cfg
    artifacts = {kind: (f"label_model.{kind}", decision_model_artifact(kind, "weak")) for kind in JUDGMENT_CLASSES}
    if not cfg.weak_supervision:
        state.omissions += [Omission(name, TECHNIQUE_OFF) for names in artifacts.values() for name in names]
        return
    assert state.manifest is not None and cfg.unlabeled_manifest is not None
    state.unlabeled = read_unlabeled(cfg.unlabeled_manifest, load_real_datasets(cfg.real_datasets_manifest, state.manifest))
    config = oracle_configuration(cfg.seed, cfg.resources)
    recorded = record_unlabeled(state.unlabeled.collections, cfg.slice_sizes, cfg.slices_per_size, cfg.seed, cfg.workers, config)
    cuts = {name: held.value for name, held in state.thresholds.items() if name.startswith(LABELING_PREFIX)}
    limit, tolerance = int(cfg.resources[resources.DS_MAX_ITER]), float(cfg.resources[resources.DS_TOL])
    assert state.examples is not None and state.split is not None
    for kind, (label_model, weak_model) in artifacts.items():
        functions, features = functions_of(kind), recorded_features(recorded, kind)
        found = weak_labels(kind, features, functions, cuts, limit, tolerance) if len(features) else None
        if found is not None:
            state.weak[kind] = found
        if found is not None and len(found):
            state.artifacts[label_model] = found.model.to_json()
        else:
            # The weak model of a kind with weak examples is trained with the other models, or omitted there.
            state.omissions += [Omission(label_model, NO_WEAK_EXAMPLE), Omission(weak_model, NO_WEAK_EXAMPLE)]
        val = handed_to_a_fit(state.examples.kinds[kind].part(VAL), VAL, state.split)
        state.labeling += labeling_statistics(
            functions, None if found is None else found.votes, None if found is None else found.model.accuracies().tolist(),
            vote_matrix(functions, val.features, cuts), val.targets,
        )  # fmt: skip


@stage(TRAIN_MODELS)
def _train_models(state: TrainingState) -> None:
    from jsinfer.learn.decision_models import WeakExamples, train_decision_model  # noqa: PLC0415 - it imports the examples from here

    for kind, examples in state.examples.kinds.items():  # type: ignore[union-attr]
        labeled = state.weak.get(kind)
        weak = WeakExamples(labeled.features, labeled.targets, labeled.weights) if labeled is not None and len(labeled) else None
        if not state.cfg.techniques[model_technique(kind)]:
            state.omissions.append(Omission(decision_model_artifact(kind, "synthetic"), TECHNIQUE_OFF))
            state.omissions += [Omission(decision_model_artifact(kind, "weak"), TECHNIQUE_OFF)] if weak is not None else []
            continue
        handed_to_a_fit(examples.part(TRAIN), TRAIN, state.split)  # type: ignore[arg-type]
        # The weak examples join the training-split ones of the second model alone (23.4).
        fits = [(state.models, train_decision_model(kind, examples, state.cfg.seed))]
        if weak is not None:
            fits.append((state.weak_models, train_decision_model(kind, examples, state.cfg.seed, weak)))
        for models, found in fits:
            if isinstance(found, Omission):
                state.omissions.append(found)
            else:
                models[kind] = found


@stage(TRAIN_SEMANTIC)
def _train_semantic(state: TrainingState) -> None:
    from jsinfer.learn.semantic_model import semantic_rows, train_semantic_model  # noqa: PLC0415 - as above

    cfg = state.cfg
    assert state.data is not None and state.split is not None
    if not cfg.techniques[SEMANTIC_TECHNIQUE]:
        state.omissions += [Omission(name, TECHNIQUE_OFF) for name in SEMANTIC_ARTIFACTS]
        return
    # The fields of the generated collections, labeled by `semantic_label` when they were written (21.6).
    rows = semantic_rows(state.data.collections, cfg.seed, cfg.workers)
    handed_to_a_fit(rows.part(TRAIN), TRAIN, state.split)
    found = train_semantic_model(rows, cfg.seed)
    if isinstance(found, Omission):
        state.omissions += [replace(found, artifact=name) for name in SEMANTIC_ARTIFACTS]
    else:
        state.semantic = (found, rows)


@stage(CALIBRATE)
def _calibrate(state: TrainingState) -> None:
    from jsinfer.learn.decision_models import calibrate, validation_metrics  # noqa: PLC0415 - as above

    # Both models of a kind on the validation-split examples alone, so that they are measured on the same data.
    trained = [(kind, "synthetic", model) for kind, model in state.models.items()] + [(kind, "weak", model) for kind, model in state.weak_models.items()]
    for kind, trained_with, model in trained:
        val = handed_to_a_fit(state.examples.kinds[kind].part(VAL), VAL, state.split)  # type: ignore[union-attr, arg-type]
        found = calibrate(model, val)
        if isinstance(found, Omission):
            state.omissions.append(found)
            continue
        name = decision_model_artifact(kind, trained_with)
        state.artifacts[name] = found
        state.metrics[name] = asdict(validation_metrics(model, found, val, int(state.cfg.resources[resources.ECE_BINS])))
    if state.semantic is not None:
        from jsinfer.learn.semantic_model import calibrate_semantic, semantic_metrics  # noqa: PLC0415 - as above
        from jsinfer.values.semantic import MAPPING  # noqa: PLC0415

        plain, rows = state.semantic
        held = handed_to_a_fit(rows.part(VAL), VAL, state.split)  # type: ignore[arg-type]
        calibrated = calibrate_semantic(plain, held)
        state.artifacts[SEMANTIC_CLASSIFIER], state.artifacts[SEMANTIC_MAPPING] = calibrated, dict(MAPPING)
        state.metrics[SEMANTIC_CLASSIFIER] = asdict(semantic_metrics(plain, calibrated, held, int(state.cfg.resources[resources.ECE_BINS])))


@stage(FIT_THRESHOLDS)
def _fit_thresholds(state: TrainingState) -> None:
    from jsinfer.learn.fitting import fit_thresholds, semantic_validation, suggestion_validation  # noqa: PLC0415 - as above

    cfg, split = state.cfg, state.split
    assert split is not None and state.data is not None
    val = [collection for collection in state.data.collections if collection.split == VAL and split.split_of(collection.schema_id) == VAL]
    # The Trainer asks no Decision_Model here, whatever the configuration says of them.
    asked = [model_technique(kind) for kind in JUDGMENT_CLASSES]
    states = {TECHNIQUES_PREFIX + name: on for name, on in cfg.techniques.items() if name not in asked}
    config = oracle_configuration(cfg.seed, cfg.resources).with_flags(states)
    data = training_data_id(split, state.chosen, cfg.generator, cfg.seed, cfg.resources)
    names = [name for name in thresholds.THRESHOLDS if not name.startswith(LABELING_PREFIX)]
    built = {}
    if SEMANTIC_CLASSIFIER in state.artifacts and cfg.techniques[SEMANTIC_TECHNIQUE]:
        # What the calibrated classifier predicts for the fields of the validation-split collections.
        built[thresholds.SEMANTIC_F1] = semantic_validation(state.artifacts[SEMANTIC_CLASSIFIER], val, config, data)
    with tempfile.TemporaryDirectory(prefix="jsinfer-train-") as held:
        if state.indexed is not None and any(cfg.techniques[technique] for technique in thresholds.spec("corpus.suggest_min_confidence").readers):
            # The suggestions the validation-split fields would get from the index of the training split.
            file = FilePath(held) / "index.sqlite"
            file.write_bytes(state.artifacts[CORPUS_INDEX])
            index = CorpusIndex(file)
            built[thresholds.SUGGESTION_F1] = suggestion_validation(index, val, config, data)
            index.close()
        for name, found in fit_thresholds(val, config, data, names, built=built).items():
            if isinstance(found, Omission):
                state.omissions.append(found)
            else:
                state.thresholds[name] = found


@stage(WRITE_MANIFEST)
def _write_manifest(state: TrainingState) -> None:
    assert state.split is not None and state.data is not None and state.examples is not None
    excluded = {exclusion.schema_id: f"{exclusion.reason}: {exclusion.detail}" for exclusion in state.data.exclusions}
    unlabeled = state.unlabeled
    state.record = TrainingManifest(
        training_config=state.cfg.to_json(), seed=state.cfg.seed, schema_split={"id": state.split.id, "seed": state.split.seed},
        schemas={name: [schema_id for schema_id in ids if schema_id not in excluded] for name, ids in state.schemas.items()},
        excluded_schemas=[{"id": schema_id, "reason": reason} for schema_id, reason in excluded.items()],
        collections=[{"schema_id": one.schema_id, "k": one.k, "split": one.split, "sampled_params": one.params.to_json()} for one in state.data.collections],
        example_exclusions=state.examples.excluded, omitted_artifacts=[omission.to_json() for omission in state.omissions], metrics=state.metrics,
        unlabeled_collections=[collection.id for collection in unlabeled.collections] if unlabeled is not None else [],
        ws_excluded=[{"id": identifier, "reason": reason} for identifier, reason in unlabeled.excluded] if unlabeled is not None else [],
        ws_removed_docs=unlabeled.removed if unlabeled is not None else 0,
        labeling_functions=state.labeling,
        ws_examples={kind: len(state.weak[kind]) if kind in state.weak else 0 for kind in JUDGMENT_CLASSES} if unlabeled is not None else {},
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

        Raises a ``TrainingError`` naming the stage that failed, with its error as the cause; before any stage, one
        for weak supervision enabled without its manifest files. No Model_Bundle, whole or in part, is then in
        ``out_dir``.
        """
        check_weak_supervision(cfg)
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
