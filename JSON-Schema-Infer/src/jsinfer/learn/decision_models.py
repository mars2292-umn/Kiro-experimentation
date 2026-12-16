"""The Decision_Models: one classifier per Judgment_Call kind (Requirements 21.3, 21.9, 22.10, 22.11).

``train_decision_model`` fits a gradient-boosted classifier to the training-split examples of a kind. Where there is
nothing to learn from, it returns an ``Omission`` with the reason and the examples per class, and the Model_Bundle
goes without the model.

Fitting and predicting run on one OpenMP thread, so a model and its probabilities are the same on every machine with
the same packages, whatever the number of cores.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from sklearn.ensemble import HistGradientBoostingClassifier

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.core.determinism import rng
from jsinfer.core.workers import single_threaded
from jsinfer.learn.bundle import decision_model_artifact
from jsinfer.learn.features import FEATURE_VERSION
from jsinfer.learn.labels import JUDGMENT_CLASSES, JudgmentKind, Label

if TYPE_CHECKING:
    from jsinfer.learn.trainer import KindExamples

SYNTHETIC: Final = "synthetic"
FIT_PURPOSE: Final = "decision_model.fit"
NO_TRAINING_EXAMPLE: Final = "the training split has no labeled example of the kind"
NO_VALIDATION_EXAMPLE: Final = "the validation split has no labeled example of the kind"
ONE_CLASS: Final = "the training split has no example of one of the two classes"


@dataclass(frozen=True)
class Omission:
    """An artifact the Model_Bundle goes without, as the training manifest records it."""

    artifact: str
    reason: str
    class_counts: Mapping[Label, int] | None = None  # of the training-split examples; None where it does not apply


@dataclass(frozen=True, eq=False)
class DecisionModel:
    """The probabilities of the two classes of a Judgment_Call kind, from its feature vector."""

    kind: JudgmentKind
    trained_with: str  # ``synthetic``
    feature_version: str
    classifier: Any  # fitted to the targets 0 and 1, the places of the classes in the class order of the kind

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        """One row per row of ``x``, one column per class, in the class order of the kind."""
        with single_threaded():
            return np.asarray(self.classifier.predict_proba(np.atleast_2d(x)), dtype=np.float64)


def train_decision_model(kind: JudgmentKind, examples: KindExamples, seed: int) -> DecisionModel | Omission:
    """The Decision_Model of a kind, fitted to the training-split examples only, or why there is none."""
    if examples.kind != kind:
        raise ValueError(f"the examples are of {examples.kind}, not of {kind}")
    train = examples.part(TRAIN)
    counts = train.class_counts()
    if len(train) == 0:
        reason = NO_TRAINING_EXAMPLE
    elif any(counts[name] == 0 for name in JUDGMENT_CLASSES[kind]):
        reason = ONE_CLASS
    elif len(examples.part(VAL)) == 0:
        reason = NO_VALIDATION_EXAMPLE
    else:
        state = int(rng(seed, FIT_PURPOSE, kind).integers(0, 2**32))
        with single_threaded():
            classifier = HistGradientBoostingClassifier(random_state=state, early_stopping=False).fit(train.features, train.targets)
        return DecisionModel(kind, SYNTHETIC, FEATURE_VERSION, classifier)
    return Omission(decision_model_artifact(kind, SYNTHETIC), reason, counts)
