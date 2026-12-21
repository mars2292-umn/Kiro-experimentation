"""The label model of weak supervision: Dawid-Skene over the votes of the Labeling_Functions (Requirement 23.3).

The model
    An example has one of ``n_classes`` classes, which nobody tells. Each function has a confusion matrix: row ``c``
    is the distribution of its votes on examples of class ``c``, over the classes, given that it votes. An
    abstention says nothing of the class. The classes have a prior.

The fit
    EM on the examples at which some function votes. It starts from the majority vote: the share of the votes of an
    example each class has. A step estimates the prior and the confusion matrices from the current posteriors, with
    one added to every count (Laplace), and then the posteriors from them. It stops when the log-likelihood changes
    by ``tol`` or less, or after ``max_iter`` steps. No label is an input.

Determinism
    Nothing is drawn. The functions and the classes are taken in their order, the sums over examples are numpy sums
    of arrays in the order of the rows, and the log-likelihood is a ``math.fsum``. Equal vote matrices give equal
    models.

``predict_proba`` gives a row of NaN for an example at which every function abstains: there is no probabilistic
label there.
"""

from __future__ import annotations

import json
import math
import os
from pathlib import Path
from typing import Any

import numpy as np

from jsinfer.core.determinism import sorted_canonical_bytes

ABSTAIN = -1


class DawidSkene:
    """A Dawid-Skene model. ``fit`` returns it fitted; before that it predicts nothing."""

    def __init__(self, max_iter: int = 100, tol: float = 1e-6) -> None:
        if isinstance(max_iter, bool) or not isinstance(max_iter, int) or max_iter < 1:
            raise ValueError(f"max_iter is an integer >= 1, not {max_iter!r}")
        if isinstance(tol, bool) or not isinstance(tol, int | float) or not (math.isfinite(tol) and tol > 0):
            raise ValueError(f"tol is a number > 0, not {tol!r}")
        self.max_iter, self.tol = max_iter, float(tol)
        self.n_classes = 0
        self.priors = np.zeros(0, dtype=np.float64)  # (classes,)
        self.confusions = np.zeros((0, 0, 0), dtype=np.float64)  # (functions, classes, votes)
        self.n_iter = 0
        self.log_likelihood = 0.0  # of the examples with a vote, at the last step
        self.converged = False

    # -- the fit ---------------------------------------------------------------------------------

    def _votes(self, votes: Any, n_classes: int) -> np.ndarray:
        held = np.asarray(votes)
        if held.ndim != 2 or (held.size and not np.issubdtype(held.dtype, np.integer)):  # noqa: PLR2004
            raise ValueError("a vote matrix has a row for each example and a column for each Labeling_Function, of integers")
        held = held.astype(np.int64)
        if held.size and (held.min() < ABSTAIN or held.max() >= n_classes):
            raise ValueError(f"a vote is a class from 0 to {n_classes - 1}, or {ABSTAIN} for an abstention")
        return held

    def _posteriors(self, votes: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        """Of rows that each hold a vote: the probability of each class, and the log-likelihood of each row."""
        joint = np.tile(np.log(self.priors), (len(votes), 1))
        logs = np.log(self.confusions)
        for function in range(votes.shape[1]):
            column = votes[:, function]
            voted = column >= 0
            joint[voted] += logs[function][:, column[voted]].T
        top = joint.max(axis=1, keepdims=True) if len(joint) else joint[:, :1]
        scaled = np.exp(joint - top)
        total = scaled.sum(axis=1, keepdims=True)
        return scaled / total, (top + np.log(total))[:, 0]

    def _estimate(self, votes: np.ndarray, posteriors: np.ndarray) -> None:
        classes = self.n_classes
        self.priors = (posteriors.sum(axis=0) + 1.0) / (len(votes) + classes)
        confusions = np.empty((votes.shape[1], classes, classes), dtype=np.float64)
        for function in range(votes.shape[1]):
            column = votes[:, function]
            for vote in range(classes):
                confusions[function, :, vote] = posteriors[column == vote].sum(axis=0) + 1.0
            confusions[function] /= confusions[function].sum(axis=1, keepdims=True)
        self.confusions = confusions

    def fit(self, L: Any, n_classes: int) -> DawidSkene:  # noqa: N803 - the name of the design
        """Fit on a vote matrix: examples by Labeling_Functions, a class index or -1 for an abstention."""
        if isinstance(n_classes, bool) or not isinstance(n_classes, int) or n_classes < 2:  # noqa: PLR2004
            raise ValueError(f"n_classes is an integer >= 2, not {n_classes!r}")
        votes = self._votes(L, n_classes)
        self.n_classes = n_classes
        votes = votes[(votes >= 0).any(axis=1)]
        counts = np.stack([(votes == vote).sum(axis=1) for vote in range(n_classes)], axis=1).astype(np.float64)
        posteriors = counts / counts.sum(axis=1, keepdims=True) if len(votes) else counts
        previous, self.converged, self.n_iter = None, False, 0
        for step in range(1, self.max_iter + 1):
            self._estimate(votes, posteriors)
            posteriors, rows = self._posteriors(votes)
            self.log_likelihood, self.n_iter = math.fsum(rows.tolist()), step
            if previous is not None and abs(self.log_likelihood - previous) <= self.tol:
                self.converged = True
                break
            previous = self.log_likelihood
        return self

    # -- what it gives -----------------------------------------------------------------------------

    def _fitted(self) -> None:
        if not self.n_classes:
            raise ValueError("the label model is not fitted")

    def predict_proba(self, L: Any) -> np.ndarray:  # noqa: N803
        """A row per example: the probability of each class, summing to 1; NaN where every function abstains."""
        self._fitted()
        votes = self._votes(L, self.n_classes)
        if votes.shape[1] != len(self.confusions):
            raise ValueError(f"the label model was fitted on {len(self.confusions)} Labeling_Functions, not {votes.shape[1]}")
        found = np.full((len(votes), self.n_classes), np.nan, dtype=np.float64)
        voted = (votes >= 0).any(axis=1)
        found[voted] = self._posteriors(votes[voted])[0]
        return found

    def accuracies(self) -> np.ndarray:
        """The estimated accuracy of each function: the diagonal of its confusion matrix, weighted by the prior."""
        self._fitted()
        return np.array([float(self.priors @ np.diag(confusion)) for confusion in self.confusions], dtype=np.float64)

    # -- as JSON -----------------------------------------------------------------------------------

    def to_json(self) -> dict[str, Any]:
        self._fitted()
        return {
            "model": "dawid-skene", "n_classes": self.n_classes, "max_iter": self.max_iter, "tol": self.tol, "priors": self.priors.tolist(),
            "confusions": self.confusions.tolist(), "n_iter": self.n_iter, "log_likelihood": self.log_likelihood, "converged": self.converged,
        }  # fmt: skip

    @classmethod
    def from_json(cls, held: Any) -> DawidSkene:
        """The model ``to_json`` wrote. ``ValueError`` for anything else."""
        try:
            if held["model"] != "dawid-skene":
                raise ValueError(f"the label model is {held['model']!r}")
            model = cls(held["max_iter"], held["tol"])
            classes = model.n_classes = int(held["n_classes"])
            model.priors = np.array(held["priors"], dtype=np.float64).reshape(classes)
            model.confusions = np.array(held["confusions"], dtype=np.float64).reshape(-1, classes, classes)
            model.n_iter, model.log_likelihood, model.converged = int(held["n_iter"]), float(held["log_likelihood"]), bool(held["converged"])
        except (KeyError, TypeError) as error:
            raise ValueError(f"not a label model: {type(error).__name__}: {error}") from None
        return model

    def to_bytes(self) -> bytes:
        """The file ``models/label_model.<kind>.json``: plain JSON, the same bytes for equal models."""
        return sorted_canonical_bytes(self.to_json()) + b"\n"

    def save(self, path: str | os.PathLike[str]) -> None:
        Path(path).write_bytes(self.to_bytes())

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> DawidSkene:
        return cls.from_json(json.loads(Path(path).read_bytes()))

    def __eq__(self, other: object) -> bool:
        return isinstance(other, DawidSkene) and self.to_bytes() == other.to_bytes() if self.n_classes else self is other

    __hash__ = None  # type: ignore[assignment]
