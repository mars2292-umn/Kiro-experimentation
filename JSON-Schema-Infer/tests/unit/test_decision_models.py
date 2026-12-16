"""Training one Decision_Model per Judgment_Call kind (task 32.5)."""

from __future__ import annotations

import numpy as np
import pytest
from threadpoolctl import threadpool_info

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.learn import decision_models
from jsinfer.learn.decision_models import NO_TRAINING_EXAMPLE, NO_VALIDATION_EXAMPLE, ONE_CLASS, DecisionModel, Omission, train_decision_model
from jsinfer.learn.features import FEATURE_VERSION
from jsinfer.learn.trainer import KindExamples

KIND = "tuple_or_list"  # class order: tuple, list, which is not the order of the alphabet


def examples(train: list[str], val: list[str], *, value: dict[str, float] | None = None, noise: int = 0) -> KindExamples:
    """Two features: the first tells the classes apart, the second is noise."""
    held, labels = value or {"tuple": 0.0, "list": 1.0}, (*train, *val)
    stream = np.random.default_rng(noise)
    rows = np.array([[held[label] + stream.uniform(-0.3, 0.3), stream.uniform()] for label in labels]).reshape(len(labels), 2)
    return KindExamples(KIND, rows, labels, (TRAIN,) * len(train) + (VAL,) * len(val), ("s",) * len(labels), (0,) * len(labels))


BOTH = ["tuple", "list", "list"] * 40


def test_a_separable_set_is_learned() -> None:
    model = train_decision_model(KIND, examples(BOTH, ["tuple"]), 0)
    assert isinstance(model, DecisionModel) and (model.kind, model.trained_with, model.feature_version) == (KIND, "synthetic", FEATURE_VERSION)
    found = model.predict_proba(np.array([[0.0, 0.5], [1.0, 0.5]]))
    assert found.shape == (2, 2) and np.allclose(found.sum(axis=1), 1) and found[0, 0] > 0.95 and found[1, 1] > 0.95  # columns: tuple, list
    assert model.predict_proba(np.array([0.0, 0.5])).tolist() == found[:1].tolist()


def test_only_training_examples_are_fitted_to() -> None:
    """The validation examples say the opposite, and there are more of them."""
    against = examples([], BOTH * 5, value={"tuple": 1.0, "list": 0.0})
    held = examples(BOTH, [])
    mixed = KindExamples(
        KIND, np.concatenate([against.features, held.features]), against.labels + held.labels, against.splits + held.splits,
        against.schema_ids + held.schema_ids, against.collections + held.collections,
    )  # fmt: skip
    model, alone = train_decision_model(KIND, mixed, 0), train_decision_model(KIND, examples(BOTH, ["list"]), 0)
    probe = np.random.default_rng(1).uniform(-0.5, 1.5, (50, 2))
    assert model.predict_proba(probe).tolist() == alone.predict_proba(probe).tolist()


@pytest.mark.parametrize(
    ("train", "val", "reason", "counts"),
    [
        (["list"] * 5, ["list", "tuple"], ONE_CLASS, {"tuple": 0, "list": 5}), (["tuple"] * 3, [], ONE_CLASS, {"tuple": 3, "list": 0}),
        (["tuple", "list", "list"], [], NO_VALIDATION_EXAMPLE, {"tuple": 1, "list": 2}), ([], ["tuple", "list"], NO_TRAINING_EXAMPLE, {"tuple": 0, "list": 0}),
        ([], [], NO_TRAINING_EXAMPLE, {"tuple": 0, "list": 0}),
    ],
)  # fmt: skip
def test_a_model_that_cannot_be_trained_is_omitted(train: list[str], val: list[str], reason: str, counts: dict[str, int]) -> None:
    assert train_decision_model(KIND, examples(train, val), 0) == Omission("dm.tuple_or_list.synthetic", reason, counts)


def test_the_same_seed_gives_the_same_probabilities() -> None:
    held, probe = examples(BOTH, ["list"], noise=3), np.random.default_rng(2).uniform(-0.5, 1.5, (200, 2))
    first, second = (train_decision_model(KIND, held, 5).predict_proba(probe) for _ in range(2))
    assert first.tobytes() == second.tobytes()


def test_the_classifier_gets_a_state_of_its_own_and_no_early_stopping() -> None:
    held = examples(BOTH, ["list"])
    first, again, other = (train_decision_model(KIND, held, seed).classifier.get_params() for seed in (5, 5, 6))
    assert first["random_state"] == again["random_state"] != other["random_state"] and first["early_stopping"] is False


def test_fitting_and_predicting_use_one_thread(monkeypatch) -> None:
    seen: list[int] = []

    class Watched(decision_models.HistGradientBoostingClassifier):
        def fit(self, *given):  # noqa: ANN002, ANN202
            seen.extend(pool["num_threads"] for pool in threadpool_info())
            return super().fit(*given)

        def predict_proba(self, x):  # noqa: ANN001, ANN202
            seen.extend(pool["num_threads"] for pool in threadpool_info())
            return super().predict_proba(x)

    monkeypatch.setattr(decision_models, "HistGradientBoostingClassifier", Watched)
    model = train_decision_model(KIND, examples(BOTH, ["list"]), 0)
    trained = len(seen)
    model.predict_proba(np.zeros((1, 2)))
    assert 0 < trained < len(seen) and set(seen) == {1}


def test_examples_of_another_kind_are_refused() -> None:
    with pytest.raises(ValueError, match="of tuple_or_list, not of merge_or_split"):
        train_decision_model("merge_or_split", examples(BOTH, ["list"]), 0)
