"""The Decision_Models: one classifier per Judgment_Call kind (Requirements 21.3, 21.4, 21.5, 21.9, 22.10, 22.11).

``train_decision_model`` fits a gradient-boosted classifier to the training-split examples of a kind. Where there is
nothing to learn from, it returns an ``Omission`` with the reason and the examples per class, and the Model_Bundle
goes without the model.

``calibrate`` fits a sigmoid to the scores the model gives the validation-split examples, so that its probabilities are
how often it is right. The calibrated model is the one a Model_Bundle holds and the Inferrer asks. One that gives
every validation-split example the same class has learned nothing that tells the two apart: it is omitted too, and a
run decides by description length.
``validation_metrics`` compares the two on the same examples.

With ``weak`` examples, ``train_decision_model`` fits the weakly supervised model of the kind: the same estimator,
on the training-split examples at weight 1 and the weak ones at the probability of their label (23.4). It is
calibrated and measured like the other, on the validation-split examples alone.

Fitting and predicting run on one OpenMP thread, so a model and its probabilities are the same on every machine with
the same packages, whatever the number of cores.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from sklearn.calibration import CalibratedClassifierCV
from sklearn.ensemble import HistGradientBoostingClassifier
from sklearn.frozen import FrozenEstimator
from sklearn.metrics import f1_score

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.config.resources import ECE_BINS, defaults
from jsinfer.core.determinism import rng
from jsinfer.core.workers import single_threaded
from jsinfer.learn.bundle import SYNTHETIC_AND_WEAK, Omission, decision_model_artifact
from jsinfer.learn.features import FEATURE_VERSION
from jsinfer.learn.labels import JUDGMENT_CLASSES, JudgmentKind

if TYPE_CHECKING:
    from jsinfer.learn.trainer import KindExamples

SYNTHETIC: Final = "synthetic"
FIT_PURPOSE: Final = "decision_model.fit"
NO_TRAINING_EXAMPLE: Final = "the training split has no labeled example of the kind"
NO_VALIDATION_EXAMPLE: Final = "the validation split has no labeled example of the kind"
ONE_CLASS: Final = "the training split has no example of one of the two classes"
ONE_ANSWER: Final = "the calibrated model gives every example of the validation split the same class"
ONE_VALIDATION_CLASS: Final = "the validation split has no example of one of the two classes, so the model cannot be calibrated"


@dataclass(frozen=True, eq=False)
class DecisionModel:
    """The probabilities of the two classes of a Judgment_Call kind, from its feature vector."""

    kind: JudgmentKind
    trained_with: str  # ``synthetic``, or ``synthetic+weak``
    feature_version: str
    classifier: Any  # fitted to the targets 0 and 1, the places of the classes in the class order of the kind

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        """One row per row of ``x``, one column per class, in the class order of the kind."""
        with single_threaded():
            return np.asarray(self.classifier.predict_proba(np.atleast_2d(x)), dtype=np.float64)

    @property
    def artifact(self) -> str:
        """Its name in a Model_Bundle."""
        return decision_model_artifact(self.kind, self.trained_with)


@dataclass(frozen=True, eq=False)
class WeakExamples:
    """The weakly labeled examples of a kind: a row each, its class by its place in the class order, and its weight."""

    features: np.ndarray
    targets: np.ndarray
    weights: np.ndarray  # the probability the label model gives the class, in (0, 1]

    def __len__(self) -> int:
        return len(self.targets)


def train_decision_model(kind: JudgmentKind, examples: KindExamples, seed: int, weak: WeakExamples | None = None) -> DecisionModel | Omission:
    """The Decision_Model of a kind, fitted to the training-split examples only, or why there is none.

    With ``weak``, the weakly supervised one: the weak examples join the training-split examples, which weigh 1
    each. The counts of the classes are then of both together, and so is what is asked of them. The seed of the fit
    and the settings of the estimator are those of the synthetic-only model.
    """
    if examples.kind != kind:
        raise ValueError(f"the examples are of {examples.kind}, not of {kind}")
    train, classes = examples.part(TRAIN), JUDGMENT_CLASSES[kind]
    features, targets, weights = train.features, train.targets, None
    if weak is not None:
        if weak.features.shape != (len(weak), train.features.shape[1]) or len(weak.weights) != len(weak):
            raise ValueError(f"the weak examples of {kind} are not rows of {train.features.shape[1]} features with a class and a weight each")
        features, targets = np.concatenate([train.features, weak.features]), np.concatenate([train.targets, weak.targets])
        weights = np.concatenate([np.ones(len(train), dtype=np.float64), np.asarray(weak.weights, dtype=np.float64)])
    counts = {name: int((targets == place).sum()) for place, name in enumerate(classes)}
    if len(targets) == 0:
        reason = NO_TRAINING_EXAMPLE
    elif any(counts[name] == 0 for name in classes):
        reason = ONE_CLASS
    elif len(examples.part(VAL)) == 0:
        reason = NO_VALIDATION_EXAMPLE
    else:
        state = int(rng(seed, FIT_PURPOSE, kind).integers(0, 2**32))
        with single_threaded():
            estimator = HistGradientBoostingClassifier(random_state=state, early_stopping=False)
            classifier = estimator.fit(features, targets) if weights is None else estimator.fit(features, targets, sample_weight=weights)
        return DecisionModel(kind, SYNTHETIC if weak is None else SYNTHETIC_AND_WEAK, FEATURE_VERSION, classifier)
    return Omission(decision_model_artifact(kind, SYNTHETIC if weak is None else SYNTHETIC_AND_WEAK), reason, counts)


def _validation(examples: KindExamples, kind: JudgmentKind) -> KindExamples:
    if examples.kind != kind or any(split != VAL for split in examples.splits):
        raise ValueError(f"the model of {kind} is calibrated and measured on validation-split examples of that kind only")
    return examples


def calibrate(model: DecisionModel, val_examples: KindExamples) -> DecisionModel | Omission:
    """The model with its probabilities calibrated on the validation-split examples, or why there is none.

    The classifier itself is not fitted again. Raises ``ValueError`` for an example of another split or kind.
    """
    val = _validation(val_examples, model.kind)
    counts = val.class_counts()
    if min(counts.values()) == 0:
        return Omission(model.artifact, ONE_VALIDATION_CLASS, counts)
    rows = np.arange(len(val))
    with single_threaded():
        # One fold of everything: a frozen model is the same in every fold, and the default five would need five
        # examples of each class.
        calibrated = CalibratedClassifierCV(FrozenEstimator(model.classifier), method="sigmoid", cv=[(rows, rows)], ensemble=False)
        found = replace(model, classifier=calibrated.fit(val.features, val.targets))
    if len(np.unique(found.predict_proba(val.features).argmax(axis=1))) == 1:
        return Omission(model.artifact, ONE_ANSWER, counts)
    return found


def expected_calibration_error(probabilities: np.ndarray, targets: np.ndarray, bins: int) -> float:
    """How far confidence and accuracy are apart: the mean over ``bins`` equal bins of the confidence, weighted by count.

    ``probabilities`` has a row per example and a column per class; ``targets`` are the true columns. The confidence
    of a row is its highest probability, and the row is right when that is the true class. A bin holds its lower
    end, and the last one 1 as well. 0 without examples.
    """
    if len(targets) == 0:
        return 0.0
    confidence, right = probabilities.max(axis=1), probabilities.argmax(axis=1) == targets
    held = np.minimum((confidence * bins).astype(np.int64), bins - 1)
    gaps = [abs(math.fsum(confidence[held == b].tolist()) - int(right[held == b].sum())) for b in np.unique(held).tolist()]
    return math.fsum(gaps) / len(targets)


@dataclass(frozen=True)
class ModelMetrics:
    """What the training manifest records of a Decision_Model, all on the validation split."""

    n_val: int
    acc: float  # of the calibrated model, like the next
    macro_f1: float
    ece_before: float
    ece_after: float


def validation_metrics(before: DecisionModel, after: DecisionModel, val_examples: KindExamples, bins: int | None = None) -> ModelMetrics:
    """The metrics of a Decision_Model; ``bins`` is the Resource_Parameter ``ece.bins``, its default when not given."""
    val = _validation(val_examples, after.kind)
    if len(val) == 0:
        raise ValueError(f"the model of {after.kind} cannot be measured without validation-split examples")
    bins = int(defaults()[ECE_BINS]) if bins is None else bins
    plain, calibrated = before.predict_proba(val.features), after.predict_proba(val.features)
    found = calibrated.argmax(axis=1)
    return ModelMetrics(
        len(val), float((found == val.targets).mean()), float(f1_score(val.targets, found, labels=[0, 1], average="macro", zero_division=0)),
        expected_calibration_error(plain, val.targets, bins), expected_calibration_error(calibrated, val.targets, bins),
    )  # fmt: skip
