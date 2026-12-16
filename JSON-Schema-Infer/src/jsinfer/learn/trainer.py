"""The Trainer: labeled examples from generated Document_Collections (Requirements 21.3, 21.8, 22.6, 22.10).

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
"""

from __future__ import annotations

from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import asdict, dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.bench.splits import TRAIN, VAL, SchemaSplit
from jsinfer.config import registry, resources
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.core.determinism import digest
from jsinfer.core.paths import ELEM, ELEM_STEP, KEY, MAPVAL_STEP, ROOT, Path, key_step
from jsinfer.core.workers import run_chunks
from jsinfer.decide.engine import Candidate, Decision, DecisionEngine, DecisionPoint
from jsinfer.learn.features import FEATURE_VERSION, feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, JudgmentKind, Label
from jsinfer.learn.synth_values import split_for_training
from jsinfer.pipeline.infer import JsonlSource, run_pipeline

if TYPE_CHECKING:
    from collections.abc import Callable

    from jsinfer.core.views import View
    from jsinfer.decide.context import InferenceContext
    from jsinfer.learn.synth import GeneratedCollection, GeneratorConfig

Labels = Mapping[tuple[Path, JudgmentKind], Label]

FEATURIZE_STAGE: Final = "featurization"
EMPTY_BUNDLE: Final = "bundles/empty"
UNKNOWN_LABEL: Final = "unknown-label"
NO_OBSERVATION: Final = "no-observation"
EXCLUSION_CAUSES: Final = (UNKNOWN_LABEL, NO_OBSERVATION)
TRAINING_SPLITS: Final = (TRAIN, VAL)


def oracle_configuration(seed: int) -> RunConfiguration:
    """The Run_Configuration of every inference run the Trainer makes.

    It uses no trained artifact and no Learned_Threshold, whatever the default Model_Bundle holds. The
    Decision_Model Techniques are off and every other one is at its default.
    """
    models = {technique for kind in JUDGMENT_CLASSES for technique in registry.decision_point(kind).serving if technique.startswith("decide.dm_")}
    return RunConfiguration.resolve(
        {"seed": seed, "model_bundle": EMPTY_BUNDLE, resources.WORKERS: 1, **{TECHNIQUES_PREFIX + technique: False for technique in sorted(models)}}
    )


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
