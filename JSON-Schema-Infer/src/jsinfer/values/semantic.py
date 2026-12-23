"""The Semantic_Type_Classifier (Requirements 13.5, 13.7, 13.9, 21.10).

A semantic type is what the strings of a scalar Path are: one of the ten
Formats, one of the types below that a Pattern describes, or ``none``. The
classifier predicts it from the strings and from the names of the field and
of the field around it (``learn.features.semantic_features``), and
``MAPPING`` gives the Format or Pattern of each type:

==============  =============================================================
country-code    two upper-case letters (ISO 3166-1 alpha-2)
currency        three upper-case letters (ISO 4217)
phone           ``+``, a digit from 1 to 9, and 1 to 14 digits (E.164)
language-tag    two or three lower-case letters, then up to two subtags of
                two to eight letters and digits, each after ``-``
hex-color       ``#`` and three or six hexadecimal digits
semver          three runs of digits between dots, then optionally ``-`` and
                a pre-release, then optionally ``+`` and a build, each of
                letters, digits, ``.`` and ``-``
==============  =============================================================

A Pattern is wider than its standard where the standard needs a list (the
codes in use) or a rule the Pattern_Fragment writes only with a group (no
leading zero in a number of a version). Every Pattern is a top-level
alternation of literals, classes and repeated classes, the form under which
the MDL_Scorer codes a string part by part.

A Model_Bundle holds the classifier as two artifacts: the model
(``SemanticModel``, a fitted classifier with its calibration) and the mapping
the Trainer wrote beside it. ``SemanticTypeClassifier`` puts them together
for a run. A run reads the mapping of its bundle, not ``MAPPING``, so a
prediction means what it meant when the model was trained.

Calibration (21.4). ``SemanticModel.predict_proba`` passes the probability
the classifier gives each class through the sigmoid fitted for that class,
``1 / (1 + exp(A * f + B))`` over the log-odds ``f`` of the probability, and
divides each row by its sum: sigmoid scaling of each class against the rest.
``platt`` fits ``A`` and ``B`` to Platt's targets by Newton's method with
backtracking (Lin, Lin and Weng, 2007). A class with no validation-split
example is fitted to no positive, so its probability becomes small.

The candidate of a Path is made by ``values.inferrer.semantic_source``.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.paths import KEY, Path, render
from jsinfer.core.workers import single_threaded
from jsinfer.io.validator import Validator
from jsinfer.learn.features import SEMANTIC_CLASSES, semantic_features
from jsinfer.learn.labels import NO_SEMANTIC_TYPE
from jsinfer.values.formats import FORMATS
from jsinfer.values.patterns import ALNUM, DIGIT, LOWER, UPPER, Alt, CharClass, Concat, Lit, print_pattern, repeat

if TYPE_CHECKING:
    from jsinfer.core.views import View
    from jsinfer.decide.context import InferenceContext

TECHNIQUE: Final = "values.semantic_type"
MIN_PROBABILITY: Final = "semantic.min_probability"
SAMPLE_PURPOSE: Final = "semantic.sample"  # the stream that samples the strings of a Path
REPORT_KIND: Final = "semantic_type"  # of the entry of a prediction that gave no candidate (13.7)
BELOW_THRESHOLD: Final = f"the probability is below {MIN_PROBABILITY}"
NO_CONSTRAINT: Final = "the semantic type maps to no Format or Pattern"

Mapped = Mapping[str, str] | None
"""What a semantic type maps to: ``{"format": name}``, ``{"pattern": source}``, or nothing."""

_HEX: Final = CharClass(("0", "9"), ("A", "F"), ("a", "f"))
_SUBTAG: Final = (Lit("-"), repeat(ALNUM, 2, 8))
_LANGUAGE: Final = repeat(LOWER, 2, 3)
_LABEL: Final = repeat(CharClass(("0", "9"), ("A", "Z"), ("a", "z"), ".", "-"), 1, None)
_CORE: Final = (repeat(DIGIT, 1, None), Lit("."), repeat(DIGIT, 1, None), Lit("."), repeat(DIGIT, 1, None))
_PRE_RELEASE: Final = (Lit("-"), _LABEL)
_BUILD: Final = (Lit("+"), _LABEL)

PATTERNS: Final = {
    "country-code": print_pattern(repeat(UPPER, 2, 2)),
    "currency": print_pattern(repeat(UPPER, 3, 3)),
    "phone": print_pattern(Concat((Lit("+"), CharClass(("1", "9")), repeat(DIGIT, 1, 14)))),
    "language-tag": print_pattern(Alt((_LANGUAGE, Concat((_LANGUAGE, *_SUBTAG)), Concat((_LANGUAGE, *_SUBTAG, *_SUBTAG))))),
    "hex-color": print_pattern(Alt((Concat((Lit("#"), repeat(_HEX, 3, 3))), Concat((Lit("#"), repeat(_HEX, 6, 6)))))),
    "semver": print_pattern(Alt((Concat(_CORE), Concat((*_CORE, *_PRE_RELEASE)), Concat((*_CORE, *_BUILD)), Concat((*_CORE, *_PRE_RELEASE, *_BUILD))))),
}  # fmt: skip
"""The Pattern of each semantic type that is no Format."""

MAPPING: Final[dict[str, Mapped]] = {
    **{name: {"format": name} for name in FORMATS}, **{name: {"pattern": source} for name, source in PATTERNS.items()}, NO_SEMANTIC_TYPE: None,
}  # fmt: skip
"""The Format or Pattern of every class: what the Trainer writes to ``models/semantic_mapping.json``."""

if tuple(MAPPING) != SEMANTIC_CLASSES:
    raise RuntimeError("the mapping of the Semantic_Type_Classifier names other classes than its featurizer's entry")


# ---------------------------------------------------------------------------
# The model
# ---------------------------------------------------------------------------

_CLIP: Final = 1e-12  # a probability is kept this far from 0 and 1 before its log-odds are taken
_NEWTON_STEPS: Final = 100
_SMALLEST_STEP: Final = 1e-10
_RIDGE: Final = 1e-12  # keeps the Hessian of the fit positive definite


def _sigmoid(a: float, b: float, scores: np.ndarray) -> np.ndarray:
    """``1 / (1 + exp(a * score + b))``, without overflow."""
    z = a * scores + b
    out = np.empty_like(z, dtype=np.float64)
    low = z < 0
    out[low] = 1.0 / (1.0 + np.exp(z[low]))
    out[~low] = np.exp(-z[~low]) / (1.0 + np.exp(-z[~low]))
    return out


def _loss(a: float, b: float, scores: np.ndarray, targets: np.ndarray) -> float:
    z = a * scores + b
    return float(np.sum(np.where(z >= 0, targets * z + np.log1p(np.exp(-np.abs(z))), (targets - 1.0) * z + np.log1p(np.exp(-np.abs(z))))))


def platt(scores: np.ndarray, positive: np.ndarray) -> tuple[float, float]:
    """``A`` and ``B`` of the sigmoid ``1 / (1 + exp(A * score + B))`` fitted to tell the positive rows from the others.

    The targets are Platt's, ``(n+ + 1) / (n+ + 2)`` for a positive row and ``1 / (n- + 2)`` for another, so the
    fit is finite when the scores separate the two, and when there is no row of one of them.
    """
    scores, positive = np.asarray(scores, dtype=np.float64), np.asarray(positive, dtype=bool)
    yes, no = int(positive.sum()), int((~positive).sum())
    targets = np.where(positive, (yes + 1.0) / (yes + 2.0), 1.0 / (no + 2.0))
    a, b = 0.0, math.log((no + 1.0) / (yes + 1.0))
    loss = _loss(a, b, scores, targets)
    for _ in range(_NEWTON_STEPS):
        p = _sigmoid(a, b, scores)
        d2, d1 = p * (1.0 - p), targets - p
        h11, h22, h21 = _RIDGE + float(np.sum(scores * scores * d2)), _RIDGE + float(np.sum(d2)), float(np.sum(scores * d2))
        g1, g2 = float(np.sum(scores * d1)), float(np.sum(d1))
        if abs(g1) < 1e-5 and abs(g2) < 1e-5:  # noqa: PLR2004 - the stopping rule of the reference
            break
        det = h11 * h22 - h21 * h21
        da, db = -(h22 * g1 - h21 * g2) / det, -(-h21 * g1 + h11 * g2) / det
        slope, step = g1 * da + g2 * db, 1.0
        while step >= _SMALLEST_STEP:
            tried = _loss(a + step * da, b + step * db, scores, targets)
            if tried < loss + 1e-4 * step * slope:
                a, b, loss = a + step * da, b + step * db, tried
                break
            step /= 2.0
        else:
            break  # no step lowers the loss: the fit is as good as it gets
    return a, b


@dataclass(frozen=True, eq=False)
class SemanticModel:
    """The probabilities of the semantic types, from the feature vector of a Path."""

    classes: tuple[str, ...]  # the semantic types of the columns: those the training split has an example of
    feature_version: str
    classifier: Any  # fitted to the places of the classes
    sigmoids: tuple[tuple[float, float], ...] | None = None  # by class, A and B of its sigmoid; None before calibration

    def uncalibrated(self, x: np.ndarray) -> np.ndarray:
        """What the classifier itself gives: one row per row of ``x``, one column per class."""
        with single_threaded():
            return np.asarray(self.classifier.predict_proba(np.atleast_2d(x)), dtype=np.float64)

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        """One row per row of ``x``, one column per class, each row summing to 1; calibrated once the model is."""
        found = self.uncalibrated(x)
        if self.sigmoids is None:
            return found
        scaled = np.column_stack([_sigmoid(a, b, log_odds(found[:, place])) for place, (a, b) in enumerate(self.sigmoids)])
        sums = scaled.sum(axis=1, keepdims=True)
        return np.where(sums > 0, scaled / np.where(sums > 0, sums, 1.0), 1.0 / len(self.classes))


def log_odds(probabilities: np.ndarray) -> np.ndarray:
    """What a sigmoid of the model is fitted over and applied to."""
    kept = np.clip(probabilities, _CLIP, 1.0 - _CLIP)
    return np.log(kept) - np.log1p(-kept)


# ---------------------------------------------------------------------------
# The classifier of a run
# ---------------------------------------------------------------------------


def names_of(path: Path) -> tuple[str | None, str | None]:
    """The field of a Path, its last key step, and the field around it; ``None`` where there is none."""
    names = [step.key for step in path if step.kind == KEY]
    return (names[-1] if names else None), (names[-2] if len(names) > 1 else None)


class SemanticTypeClassifier:
    """A model, the mapping of its classes, and what the features are computed with."""

    def __init__(self, model: Any, mapping: Mapping[str, Mapped], validator: Validator, rng: Callable[..., np.random.Generator]) -> None:
        self.model = model  # with `classes` and `predict_proba`
        self.mapping = mapping
        self._validator = validator
        self._rng = rng  # rng(purpose, *keys), under the seed of the run

    def predict_strings(self, strings: Mapping[str, int], name: str | None, parent: str | None, *key: Any) -> tuple[str, float]:
        """The most probable semantic type of the strings, each given with its count, and its calibrated probability.

        ``key`` tells the place from every other one: the strings are sampled from the stream of the place.
        Of two types with the same probability the first in the order of the classes is given.
        """
        features = semantic_features(strings, name, parent, self._validator, lambda: self._rng(SAMPLE_PURPOSE, *key))
        row = np.asarray(self.model.predict_proba(features), dtype=np.float64).reshape(-1)
        place = int(np.argmax(row))
        return str(self.model.classes[place]), float(row[place])

    def predict(self, view: View, name: str | None, parent: str | None) -> tuple[str, float]:
        """The semantic type of the strings of ``view``, the non-flagged string rows of a scalar Path, and its probability."""
        ids, counts = np.unique(view.array("value"), return_counts=True)
        strings = {view.store.values[value_id]: count for value_id, count in zip(ids.tolist(), counts.tolist(), strict=True)}
        return self.predict_strings(strings, name, parent, render(view.path))

    def constraint(self, semantic_type: str) -> tuple[str, str] | None:
        """The Format or Pattern of a semantic type as ``(keyword, value)``, or ``None`` when it maps to nothing."""
        mapped = self.mapping.get(semantic_type)
        return None if mapped is None else next(iter(mapped.items()))


def classifier_of(ctx: InferenceContext) -> SemanticTypeClassifier:
    """The classifier of a run's Model_Bundle. Asked only while the Technique is in effect, which says the bundle
    holds the model and the mapping."""
    return SemanticTypeClassifier(ctx.bundle.semantic_classifier(), ctx.bundle.semantic_mapping(), ctx.validator, ctx.rng)
