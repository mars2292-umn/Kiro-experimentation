"""Training the Semantic_Type_Classifier (Requirements 21.3 to 21.6, 21.9).

``semantic_rows`` makes one row of each field of the generated collections that was given a string: the feature
vector of its strings (``learn.features.semantic_features``, the function a run calls too) and the label
``semantic_label`` gave the field. The rows come from ``semantic_examples``; nothing is labeled here.

``train_semantic_model`` fits a gradient-boosted classifier to the rows of the training split. Its classes are the
semantic types those rows have, in the order of ``SEMANTIC_CLASSES``: a type with no training row cannot be
predicted. Where there is nothing to learn from it returns an ``Omission`` with the reason, and the Model_Bundle goes
without the classifier and without its mapping.

``calibrate_semantic`` fits the sigmoid of each class on the rows of the validation split
(``values.semantic.platt``); the classifier is not fitted again. A row whose type the model does not have counts
against every class. ``semantic_metrics`` compares the model before and after on the same rows.

Fitting and predicting run on one OpenMP thread, as for the Decision_Models.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from sklearn.ensemble import HistGradientBoostingClassifier
from sklearn.metrics import f1_score

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.config.resources import ECE_BINS, defaults
from jsinfer.core.determinism import rng
from jsinfer.core.workers import run_chunks, single_threaded
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import SEMANTIC_CLASSIFIER, Omission
from jsinfer.learn.decision_models import ModelMetrics, expected_calibration_error
from jsinfer.learn.features import SEMANTIC, SEMANTIC_CLASSES, SEMANTIC_VERSION, feature_spec, semantic_features
from jsinfer.learn.labels import semantic_examples
from jsinfer.values.semantic import SAMPLE_PURPOSE, SemanticModel, log_odds, platt

if TYPE_CHECKING:
    from jsinfer.learn.synth import GeneratedCollection

ROWS_STAGE: Final = "featurization of the semantic types"
FIT_PURPOSE: Final = "semantic_model.fit"
NO_TRAINING_ROW: Final = "the training split has no field with a string value"
NO_VALIDATION_ROW: Final = "the validation split has no field with a string value"
ONE_TYPE: Final = "the fields of the training split are of one semantic type alone"


@dataclass(frozen=True, eq=False)
class SemanticRows:
    """The labeled fields: one row per field with a string, in the order of the collections and of their fields."""

    features: np.ndarray  # (rows, features)
    labels: tuple[str, ...]  # the semantic type of each field, `none` included
    splits: tuple[str, ...]  # of the source schemas
    schema_ids: tuple[str, ...]

    def __len__(self) -> int:
        return len(self.labels)

    def class_counts(self) -> dict[str, int]:
        """The rows of each semantic type that has one."""
        counts = Counter(self.labels)
        return {name: counts[name] for name in SEMANTIC_CLASSES if counts[name]}

    def part(self, split: str) -> SemanticRows:
        """The rows of the schemas of one split."""
        rows = [row for row, held in enumerate(self.splits) if held == split]

        def of(column: Sequence[Any]) -> tuple[Any, ...]:
            return tuple(column[row] for row in rows)

        return SemanticRows(self.features[rows], of(self.labels), of(self.splits), of(self.schema_ids))


def field_strings(values: Iterable[Any]) -> Counter[str]:
    """The strings among the values generated for a field, each with its count."""
    return Counter(value for value in values if isinstance(value, str))


def _rows_unit(unit: tuple[GeneratedCollection, int]) -> list[tuple[np.ndarray, str]]:
    collection, seed = unit
    validator, found = Validator(), []
    for field, (values, name, parent, label, _) in zip(collection.fields, semantic_examples([collection]), strict=True):
        strings = field_strings(values)
        if strings:
            key = (collection.schema_id, collection.k, field.pointer)
            found.append((semantic_features(strings, name, parent, validator, lambda key=key: rng(seed, SAMPLE_PURPOSE, *key)), label))  # type: ignore[misc]
    return found


def semantic_rows(collections: Iterable[GeneratedCollection], seed: int, workers: int) -> SemanticRows:
    """The row of every field of the collections that was given a string. The result does not depend on ``workers``."""
    held = list(collections)
    done = run_chunks(_rows_unit, [(collection, seed) for collection in held], workers, ROWS_STAGE)
    rows = [(collection, features, label) for collection, found in zip(held, done, strict=True) for features, label in found]
    width = feature_spec()["entries"][SEMANTIC]["dimension"]
    return SemanticRows(
        np.array([features for _, features, _ in rows], dtype=np.float64).reshape(len(rows), width), tuple(label for _, _, label in rows),
        tuple(str(collection.split) for collection, _, _ in rows), tuple(collection.schema_id for collection, _, _ in rows),
    )  # fmt: skip


def train_semantic_model(rows: SemanticRows, seed: int) -> SemanticModel | Omission:
    """The classifier fitted to the rows of the training split only, not calibrated yet, or why there is none."""
    train, val = rows.part(TRAIN), rows.part(VAL)
    classes = tuple(name for name in SEMANTIC_CLASSES if name in set(train.labels))
    if len(train) == 0:
        return Omission(SEMANTIC_CLASSIFIER, NO_TRAINING_ROW)
    if len(val) == 0:
        return Omission(SEMANTIC_CLASSIFIER, NO_VALIDATION_ROW)
    if len(classes) == 1:
        return Omission(SEMANTIC_CLASSIFIER, ONE_TYPE, train.class_counts())
    targets = np.array([classes.index(label) for label in train.labels], dtype=np.int64)
    state = int(rng(seed, FIT_PURPOSE).integers(0, 2**32))
    with single_threaded():
        classifier = HistGradientBoostingClassifier(random_state=state, early_stopping=False).fit(train.features, targets)
    return SemanticModel(classes, SEMANTIC_VERSION, classifier)


def _validation(rows: SemanticRows) -> SemanticRows:
    if len(rows) == 0 or any(split != VAL for split in rows.splits):
        raise ValueError("the Semantic_Type_Classifier is calibrated and measured on rows of the validation split, and on one at least")
    return rows


def _targets(model: SemanticModel, rows: SemanticRows) -> np.ndarray:
    """The column of each row's semantic type, -1 for a type the model does not have."""
    return np.array([model.classes.index(label) if label in model.classes else -1 for label in rows.labels], dtype=np.int64)


def calibrate_semantic(model: SemanticModel, val_rows: SemanticRows) -> SemanticModel:
    """The model with the sigmoid of each class fitted on the rows of the validation split.

    Raises ``ValueError`` for a row of another split, and without a row.
    """
    val = _validation(val_rows)
    scores, targets = log_odds(model.uncalibrated(val.features)), _targets(model, val)
    return replace(model, sigmoids=tuple(platt(scores[:, place], targets == place) for place in range(len(model.classes))))


def semantic_metrics(before: SemanticModel, after: SemanticModel, val_rows: SemanticRows, bins: int | None = None) -> ModelMetrics:
    """What the training manifest records of the classifier, all on the validation split; ``bins`` is ``ece.bins``."""
    val = _validation(val_rows)
    bins = int(defaults()[ECE_BINS]) if bins is None else bins
    targets = _targets(after, val)
    plain, calibrated = before.predict_proba(val.features), after.predict_proba(val.features)
    found = calibrated.argmax(axis=1)
    return ModelMetrics(
        len(val), float((found == targets).mean()), float(f1_score(targets, found, average="macro", zero_division=0)),
        expected_calibration_error(plain, targets, bins), expected_calibration_error(calibrated, targets, bins),
    )  # fmt: skip
