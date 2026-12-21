"""The Dawid-Skene label model (task 49.3)."""

from __future__ import annotations

import json
from pathlib import Path

import numpy as np
import pytest

from jsinfer.config import resources
from jsinfer.learn.label_model import ABSTAIN, DawidSkene


def planted(n: int, accuracies: list[float], abstain: float, seed: int = 3, prior: float = 0.6) -> tuple[np.ndarray, np.ndarray]:
    """Votes of functions that are right with the given probabilities, and the classes they were drawn for."""
    stream = np.random.default_rng(seed)
    truth = (stream.random(n) < prior).astype(np.int64)
    votes = np.stack([np.where(stream.random(n) < accuracy, truth, 1 - truth) for accuracy in accuracies], axis=1)
    votes[stream.random(votes.shape) < abstain] = ABSTAIN
    return votes, truth


def test_the_posteriors_recover_the_planted_classes() -> None:
    votes, truth = planted(2000, [0.9, 0.85, 0.8, 0.6], abstain=0.2)
    model = DawidSkene().fit(votes, 2)
    found = model.predict_proba(votes)
    voted = (votes >= 0).any(axis=1)
    assert np.isnan(found[~voted]).all() and (~voted).any()
    assert ((found[voted] >= 0) & (found[voted] <= 1)).all() and np.allclose(found[voted].sum(axis=1), 1.0, atol=1e-12)
    majority = ((votes == 1).sum(axis=1) > (votes == 0).sum(axis=1)).astype(np.int64)
    agreement, by_majority = (found[voted].argmax(axis=1) == truth[voted]).mean(), (majority[voted] == truth[voted]).mean()
    assert agreement > 0.88 and agreement >= by_majority  # noqa: PLR2004
    # The estimated accuracies are those planted, in their order.
    assert np.allclose(model.accuracies(), [0.9, 0.85, 0.8, 0.6], atol=0.04)
    assert model.converged and 1 < model.n_iter < model.max_iter and model.priors[1] == pytest.approx(0.6, abs=0.04)


def test_three_classes_and_a_function_with_a_bias() -> None:
    stream = np.random.default_rng(5)
    truth = stream.integers(0, 3, 1500)
    good = [np.where(stream.random(1500) < 0.85, truth, stream.integers(0, 3, 1500)) for _ in range(3)]
    always = np.zeros(1500, dtype=np.int64)  # says class 0 of everything
    votes = np.stack([*good, always], axis=1)
    model = DawidSkene().fit(votes, 3)
    assert (model.predict_proba(votes).argmax(axis=1) == truth).mean() > 0.9  # noqa: PLR2004
    assert model.confusions.shape == (4, 3, 3) and np.allclose(model.confusions.sum(axis=2), 1.0)
    assert np.all(model.confusions[3][:, 0] > 0.98)  # noqa: PLR2004


def test_one_function_and_no_vote_at_all_do_not_raise() -> None:
    single = np.array([[0], [1], [1], [ABSTAIN], [0]])
    model = DawidSkene().fit(single, 2)
    found = model.predict_proba(single)
    assert found[[0, 1, 2, 4]].argmax(axis=1).tolist() == [0, 1, 1, 0] and np.isnan(found[3]).all()

    silent = np.full((4, 3), ABSTAIN)
    model = DawidSkene().fit(silent, 2)
    assert np.isnan(model.predict_proba(silent)).all() and model.priors.tolist() == [0.5, 0.5] and np.all(model.confusions == 0.5)  # noqa: PLR2004
    assert model.accuracies().tolist() == [0.5] * 3 and model.log_likelihood == 0.0
    # A vote it has seen nothing of still gets a label.
    assert model.predict_proba(np.array([[1, ABSTAIN, ABSTAIN]])).tolist() == [[0.5, 0.5]]

    empty = DawidSkene().fit(np.zeros((0, 2), dtype=np.int64), 2)
    assert empty.predict_proba(np.zeros((0, 2), dtype=np.int64)).shape == (0, 2)
    assert DawidSkene().fit(np.zeros((3, 0), dtype=np.int64), 2).predict_proba(np.zeros((3, 0), dtype=np.int64)).tolist() != [[0.5, 0.5]] * 3  # all NaN


def test_it_reads_the_votes_and_nothing_else() -> None:
    votes, _ = planted(300, [0.9, 0.7, 0.7], abstain=0.3)
    first, second = DawidSkene().fit(votes, 2), DawidSkene().fit(votes.copy(), 2)
    assert first == second and first.to_bytes() == second.to_bytes() and first.predict_proba(votes).tobytes() == second.predict_proba(votes).tobytes()
    # The rows without a vote take no part in the fit.
    padded = np.concatenate([votes, np.full((50, 3), ABSTAIN)])
    assert DawidSkene().fit(padded, 2).to_bytes() == DawidSkene().fit(votes[(votes >= 0).any(axis=1)], 2).to_bytes()


def test_the_iteration_cap_and_the_tolerance_stop_the_fit() -> None:
    votes, _ = planted(500, [0.8, 0.7, 0.65], abstain=0.1)
    capped = DawidSkene(max_iter=2, tol=1e-12).fit(votes, 2)
    assert (capped.n_iter, capped.converged) == (2, False)
    loose, tight = DawidSkene(tol=10.0).fit(votes, 2), DawidSkene(max_iter=5000, tol=1e-6).fit(votes, 2)
    assert loose.converged and tight.converged and loose.n_iter == 2 < tight.n_iter  # noqa: PLR2004
    assert tight.log_likelihood >= loose.log_likelihood
    for wrong in ({"max_iter": 0}, {"max_iter": True}, {"tol": 0.0}, {"tol": float("nan")}):
        with pytest.raises(ValueError, match="max_iter|tol"):
            DawidSkene(**wrong)  # type: ignore[arg-type]


def test_a_saved_model_predicts_the_same(tmp_path: Path) -> None:
    votes, _ = planted(400, [0.9, 0.75, 0.6], abstain=0.25)
    model = DawidSkene(max_iter=50, tol=1e-8).fit(votes, 2)
    file = tmp_path / "label_model.closed_or_open_enum.json"
    model.save(file)
    read = DawidSkene.load(file)
    assert read == model and read.predict_proba(votes).tobytes() == model.predict_proba(votes).tobytes()
    assert (read.max_iter, read.tol, read.n_iter, read.converged, read.log_likelihood) == (50, 1e-8, model.n_iter, model.converged, model.log_likelihood)
    held = json.loads(file.read_bytes())  # plain JSON
    assert held["model"] == "dawid-skene" and held["n_classes"] == 2 and len(held["confusions"]) == 3 and file.read_bytes() == model.to_bytes()  # noqa: PLR2004
    with pytest.raises(ValueError, match="label model"):
        DawidSkene.from_json({"model": "other"})
    with pytest.raises(ValueError, match="not a label model"):
        DawidSkene.from_json({"model": "dawid-skene"})


def test_what_is_no_vote_matrix_is_refused() -> None:
    model = DawidSkene()
    for wrong in (np.array([0, 1]), np.array([[0.5, 1.0]]), np.array([[2, 0]]), np.array([[-2, 0]])):
        with pytest.raises(ValueError, match="vote"):
            model.fit(wrong, 2)
    with pytest.raises(ValueError, match="n_classes"):
        model.fit(np.array([[0]]), 1)
    with pytest.raises(ValueError, match="not fitted"):
        DawidSkene().predict_proba(np.array([[0]]))
    with pytest.raises(ValueError, match="fitted on 2"):
        DawidSkene().fit(np.array([[0, 1]]), 2).predict_proba(np.array([[0]]))


def test_the_two_resource_parameters() -> None:
    assert (resources.spec(resources.DS_MAX_ITER).default, resources.spec(resources.DS_TOL).default) == (100, 1e-6)
    assert resources.spec(resources.DS_MAX_ITER).problem(0) is not None and resources.spec(resources.DS_TOL).problem(0.0) is not None
    assert resources.spec(resources.DS_MAX_ITER).problem(1) is None and resources.spec(resources.DS_TOL).problem(1e-9) is None
