"""Training and calibrating one Decision_Model per Judgment_Call kind (tasks 32.5 and 32.6)."""

from __future__ import annotations

import joblib
import numpy as np
import pytest
from sklearn.base import BaseEstimator, ClassifierMixin
from threadpoolctl import threadpool_info

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.learn import decision_models
from jsinfer.learn.decision_models import (
    NO_TRAINING_EXAMPLE, NO_VALIDATION_EXAMPLE, ONE_ANSWER, ONE_CLASS, ONE_VALIDATION_CLASS, DecisionModel, Omission, calibrate, expected_calibration_error,
    train_decision_model, validation_metrics,
)  # fmt: skip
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


def test_calibrating_uses_one_thread() -> None:
    seen: set[int] = set()

    class Watched(Says):
        def predict_proba(self, x):  # noqa: ANN001, ANN202
            seen.update(pool["num_threads"] for pool in threadpool_info())
            return super().predict_proba(x)

    calibrate(DecisionModel(KIND, "synthetic", FEATURE_VERSION, Watched()), validation([0.2, 0.8], [0, 1]))
    assert seen == {1}


def test_examples_of_another_kind_are_refused() -> None:
    with pytest.raises(ValueError, match="of tuple_or_list, not of merge_or_split"):
        train_decision_model("merge_or_split", examples(BOTH, ["list"]), 0)


# --- calibration and the metrics ----------------------------------------------------------------------


class Says(ClassifierMixin, BaseEstimator):
    """A classifier whose probability of class 1 is the first feature."""

    def __init__(self) -> None:
        self.classes_ = np.array([0, 1])

    def fit(self, x, y):  # noqa: ANN001, ANN201
        raise AssertionError("a trained classifier is not fitted again")

    def predict_proba(self, x):  # noqa: ANN001, ANN201
        return np.column_stack([1 - x[:, 0], x[:, 0]])

    def predict(self, x):  # noqa: ANN001, ANN201
        return self.predict_proba(x).argmax(axis=1)


def validation(confidences: list[float], targets: list[int], split: str = VAL) -> KindExamples:
    labels = tuple(("tuple", "list")[target] for target in targets)
    n = len(targets)
    return KindExamples(KIND, np.array([[c, 0.0] for c in confidences]).reshape(n, 2), labels, (split,) * n, ("s",) * n, (0,) * n)


def test_the_calibration_error_is_the_weighted_gap_of_the_bins_that_hold_something() -> None:
    """Four bins of which the highest probability of two classes can reach the last two; by hand."""
    first = np.array([0.6, 0.7, 0.3, 0.1, 1.0, 0.25])  # confidences 0.6 0.7 0.7 | 0.9 1.0 0.75
    probabilities = np.column_stack([first, 1 - first])
    targets = np.array([0, 1, 1, 1, 1, 1])  # right: yes no yes | yes no yes
    lower, upper = abs(2.0 / 3 - 2 / 3), abs((0.9 + 1.0 + 0.75) / 3 - 2 / 3)
    assert expected_calibration_error(probabilities, targets, 4) == pytest.approx(lower / 2 + upper / 2)
    assert expected_calibration_error(probabilities, targets, 1) == pytest.approx(4.65 / 6 - 4 / 6)
    assert expected_calibration_error(np.array([[0.5, 0.5]]), np.array([0]), 15) == 0.5  # equal probabilities name the first class
    assert expected_calibration_error(np.array([[1.0, 0.0]] * 4), np.zeros(4, dtype=int), 15) == 0.0
    assert expected_calibration_error(np.empty((0, 2)), np.empty(0, dtype=int), 15) == 0.0


def test_a_calibrated_model_gives_the_probability_of_being_right() -> None:
    """A classifier that says 0.99 and is right three times in four."""
    val = validation([0.99] * 40 + [0.01] * 40, [1] * 30 + [0] * 10 + [0] * 30 + [1] * 10)
    before = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says())
    after = calibrate(before, val)
    assert isinstance(after, DecisionModel) and (after.kind, after.trained_with, after.feature_version) == (KIND, "synthetic", FEATURE_VERSION)
    found = after.predict_proba(np.array([[0.99, 0], [0.01, 0], [0.5, 0], [0.0, 0], [1.0, 0]]))
    assert np.allclose(found[:2], [[0.25, 0.75], [0.75, 0.25]], atol=0.03)
    assert found.min() >= 0 and found.max() <= 1 and np.allclose(found.sum(axis=1), 1)
    metrics = validation_metrics(before, after, val)
    assert (metrics.n_val, metrics.acc, metrics.macro_f1) == (80, 0.75, pytest.approx(0.75))
    assert metrics.ece_before == pytest.approx(0.24) and metrics.ece_after < 0.03


def test_the_accuracy_and_the_f1_are_those_of_the_calibrated_model() -> None:
    """The classifier has the classes the wrong way round, and calibration turns them."""
    val = validation([0.8] * 10 + [0.2] * 30, [0] * 9 + [1] + [1] * 27 + [0] * 3)
    before = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says())
    metrics = validation_metrics(before, calibrate(before, val), val, bins=1)  # type: ignore[arg-type]
    f1 = [2 * 9 / (10 + 12), 2 * 27 / (30 + 28)]
    assert metrics.acc == 0.9 and metrics.macro_f1 == pytest.approx(sum(f1) / 2)
    assert metrics.ece_before == pytest.approx(0.8 - 0.1)


def test_few_examples_of_a_class_are_enough_to_calibrate() -> None:
    before = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says())
    assert isinstance(calibrate(before, validation([0.1, 0.9], [0, 1])), DecisionModel)


@pytest.mark.parametrize(("targets", "counts"), [([0, 0], {"tuple": 2, "list": 0}), ([1], {"tuple": 0, "list": 1}), ([], {"tuple": 0, "list": 0})])
def test_one_class_in_the_validation_split_omits_the_model(targets: list[int], counts: dict[str, int]) -> None:
    before = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says())
    found = calibrate(before, validation([0.5] * len(targets), targets))
    assert found == Omission("dm.tuple_or_list.synthetic", ONE_VALIDATION_CLASS, counts)


def test_a_calibrated_model_that_gives_one_class_only_is_omitted() -> None:
    before = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says())
    # It says the same of every example, so calibration leaves the share of the more frequent class.
    found = calibrate(before, validation([0.5] * 8, [0] * 6 + [1] * 2))
    assert found == Omission("dm.tuple_or_list.synthetic", ONE_ANSWER, {"tuple": 6, "list": 2})
    # What counts is the calibrated model: this one tells the two apart, but `tuple` stays the likelier class on both sides.
    leaning = validation([0.2] * 10 + [0.8] * 10, [0] * 10 + [0] * 6 + [1] * 4)
    assert len(set(before.predict_proba(leaning.features).argmax(axis=1))) == 2  # noqa: PLR2004
    assert calibrate(before, leaning) == Omission("dm.tuple_or_list.synthetic", ONE_ANSWER, {"tuple": 16, "list": 4})
    # One example given the other class is enough to keep a model.
    assert isinstance(calibrate(before, validation([0.0] * 20 + [1.0], [0] * 20 + [1])), DecisionModel)


def test_only_validation_examples_calibrate_and_measure() -> None:
    before, val = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says()), validation([0.2, 0.8], [0, 1])
    after = calibrate(before, val)
    assert isinstance(after, DecisionModel)
    for given in (validation([0.2, 0.8], [0, 1], TRAIN), examples(["tuple", "list"], ["tuple", "list"])):
        with pytest.raises(ValueError, match="validation-split examples"):
            calibrate(before, given)
        with pytest.raises(ValueError, match="validation-split examples"):
            validation_metrics(before, after, given)
    with pytest.raises(ValueError, match="validation-split examples"):
        calibrate(DecisionModel("merge_or_split", "synthetic", FEATURE_VERSION, Says()), val)
    with pytest.raises(ValueError, match="without validation-split examples"):
        validation_metrics(before, after, validation([], []))


def test_the_bins_come_from_the_resource_parameter(monkeypatch) -> None:
    seen = []
    monkeypatch.setattr(decision_models, "expected_calibration_error", lambda p, t, bins: seen.append(bins) or 0.0)
    before, val = DecisionModel(KIND, "synthetic", FEATURE_VERSION, Says()), validation([0.2, 0.8], [0, 1])
    validation_metrics(before, before, val)
    validation_metrics(before, before, val, 4)
    assert seen == [15, 15, 4, 4]


def test_a_trained_model_survives_calibration_and_its_file(tmp_path) -> None:
    held = examples(BOTH, BOTH, noise=4)
    model = train_decision_model(KIND, held, 0)
    assert isinstance(model, DecisionModel)
    after = calibrate(model, held.part(VAL))
    joblib.dump(after, tmp_path / "model.joblib")
    read, probe = joblib.load(tmp_path / "model.joblib"), np.random.default_rng(2).uniform(-0.5, 1.5, (50, 2))
    assert read.predict_proba(probe).tobytes() == after.predict_proba(probe).tobytes()
    assert (after.predict_proba(probe).argmax(axis=1) == model.predict_proba(probe).argmax(axis=1)).mean() > 0.9
