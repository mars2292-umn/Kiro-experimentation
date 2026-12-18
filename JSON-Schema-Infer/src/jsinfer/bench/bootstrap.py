"""Bootstrap confidence intervals and the paired bootstrap test (Requirements 35.1, 35.2).

A sample holds one value per Held_Out_Schema or Real_Dataset. A value that
is no finite number, ``None`` for undefined or a record of why it is
missing, does not contribute, and the count of those that do is reported
with every result.

The interval is the 95% percentile interval: the sample is drawn from again
with replacement, as many times as ``bootstrap.resamples`` says, and the
interval runs from the 2.5th to the 97.5th percentile of the resampled
means. The paired test draws pairs, so both values of a schema stay
together, and its two-sided p-value is ``min(1, 2·min(P*(Δ ≤ 0), P*(Δ ≥ 0)))``
over the resampled mean differences Δ.

With fewer than two values, or pairs, there is nothing to resample: the
interval and the p-value are ``None`` and the result says it is not
computable. The mean of one value is still given.

Each statistic draws from a stream of its own, ``stream(seed, metric, group,
system)``, so that an interval does not depend on which statistics were
computed before it.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any, Final

import numpy as np

from jsinfer.core.determinism import rng

PURPOSE: Final = "bootstrap"
LEVEL: Final = 0.95


def stream(seed: int, metric: str, group: str, system: str) -> np.random.Generator:
    """The stream of one reported statistic: ``rng("bootstrap", metric, group, system)`` under the run's seed."""
    return rng(seed, PURPOSE, metric, group, system)


def _defined(value: Any) -> bool:
    return isinstance(value, int | float) and not isinstance(value, bool) and math.isfinite(value)


def _mean(values: Sequence[float]) -> float:
    """The mean, kept between the least and the greatest value whatever the rounding."""
    return min(max(math.fsum(values) / len(values), min(values)), max(values))


def _resampled_means(values: Sequence[float], resamples: int, generator: np.random.Generator) -> np.ndarray:
    """The mean of each resample of the values, drawn with replacement, in the order drawn."""
    if isinstance(resamples, bool) or not isinstance(resamples, int) or resamples < 1:
        raise ValueError(f"the number of resamples is a positive integer, not {resamples!r}")
    held = np.asarray(values, dtype=np.float64)
    means = np.empty(resamples, dtype=np.float64)
    for index in range(resamples):  # one draw of n indices per resample: the stream is read the same way for any n
        means[index] = held[generator.integers(0, len(held), size=len(held))].mean()
    # The mean of equal values is that value: a constant sample has an interval of no width.
    return np.clip(means, held.min(), held.max())


def _interval(means: np.ndarray) -> tuple[float, float]:
    low, high = np.quantile(means, [(1 - LEVEL) / 2, (1 + LEVEL) / 2])
    return float(low), float(high)


@dataclass(frozen=True)
class MeanCI:
    """The mean of a sample with its 95% percentile bootstrap confidence interval (35.1)."""

    mean: float | None
    """``None`` when no value contributes."""
    count: int
    """The values that contribute."""
    lower: float | None
    upper: float | None
    computable: bool
    """False with fewer than two contributing values: the interval is then ``None``."""


def mean_ci(values: Sequence[Any], resamples: int, generator: np.random.Generator) -> MeanCI:
    """The mean of the defined values, their count, and the interval over ``resamples`` seeded resamples."""
    held = [float(value) for value in values if _defined(value)]
    if len(held) < 2:  # noqa: PLR2004
        return MeanCI(held[0] if held else None, len(held), None, None, False)
    lower, upper = _interval(_resampled_means(held, resamples, generator))
    return MeanCI(_mean(held), len(held), lower, upper, True)


@dataclass(frozen=True)
class PairedTest:
    """The paired bootstrap test of two systems over the schemas or datasets both have a value for (35.2)."""

    mean_difference: float | None
    """First minus second, the mean over the pairs; ``None`` without a pair."""
    pairs: int
    lower: float | None
    upper: float | None
    p_value: float | None
    computable: bool
    """False with fewer than two pairs: the interval and the p-value are then ``None``."""


def paired_test(a: Sequence[Any], b: Sequence[Any], resamples: int, generator: np.random.Generator) -> PairedTest:
    """The mean difference of ``a`` and ``b``, its interval, and the two-sided p-value, from resampling pairs.

    ``a[i]`` and ``b[i]`` are the values of two systems for the same schema or dataset. A pair counts when both
    are defined.
    """
    if len(a) != len(b):
        raise ValueError(f"the two samples are not paired: {len(a)} values and {len(b)}")
    differences = [float(first) - float(second) for first, second in zip(a, b, strict=True) if _defined(first) and _defined(second)]
    if len(differences) < 2:  # noqa: PLR2004
        return PairedTest(differences[0] if differences else None, len(differences), None, None, None, False)
    means = _resampled_means(differences, resamples, generator)
    lower, upper = _interval(means)
    at_most, at_least = float((means <= 0).mean()), float((means >= 0).mean())
    return PairedTest(_mean(differences), len(differences), lower, upper, min(1.0, 2 * min(at_most, at_least)), True)
