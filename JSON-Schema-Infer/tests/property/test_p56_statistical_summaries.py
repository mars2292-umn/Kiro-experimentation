"""Property 56: Statistical summaries (Requirements 21.5, 35.1, 35.2, 35.6).

Samples of per-dataset values with missing entries, paired samples, seeds
and resample counts:

- the confidence interval has lower ≤ upper, lies within the range of the
  values, and is the same in a second run;
- with fewer than two values, or pairs, it is marked not computable;
- the mean difference of the paired test is the mean of the pairwise
  differences, its p-value lies in [0, 1], and swapping the samples mirrors
  the result.

For confidence and correctness pairs, the expected calibration error is the
count-weighted mean of |mean confidence − accuracy| over equal-width bins.
The reference fills every bin, the empty ones with count zero, which add
nothing.
"""

from __future__ import annotations

import math
from typing import Any

import numpy as np
import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.bootstrap import mean_ci, paired_test, stream
from jsinfer.learn.decision_models import expected_calibration_error

entries = st.none() | st.floats(0, 1) | st.sampled_from([0.0, 1.0, 0.5])
samples = st.lists(entries, max_size=9)
seeds = st.integers(0, 2**32)
counts = st.sampled_from([1, 20, 60])


# Feature: json-schema-inference, Property 56: Statistical summaries
@given(samples, seeds, counts)
def test_the_interval_is_ordered_within_the_values_and_reproducible(values: list[Any], seed: int, resamples: int) -> None:
    found = mean_ci(values, resamples, stream(seed, "recall", "group", "system"))
    numbers = [value for value in values if value is not None]
    assert found.count == len(numbers) and found.computable == (len(numbers) >= 2)
    if not numbers:
        assert (found.mean, found.lower, found.upper) == (None, None, None)
        return
    assert found.mean == pytest.approx(math.fsum(numbers) / len(numbers)) and min(numbers) <= found.mean <= max(numbers)
    if not found.computable:
        assert found.lower is None and found.upper is None
        return
    assert min(numbers) <= found.lower <= found.upper <= max(numbers)
    assert mean_ci(values, resamples, stream(seed, "recall", "group", "system")) == found
    assert mean_ci(numbers, resamples, stream(seed, "recall", "group", "system")) == found  # a missing entry changes nothing
    if len(set(numbers)) == 1:
        assert found.lower == found.upper == found.mean == numbers[0]


@given(st.lists(st.tuples(entries, entries), max_size=9), seeds, counts)
def test_the_paired_test_is_over_the_pairs_both_have_a_value_for(pairs: list[tuple[Any, Any]], seed: int, resamples: int) -> None:
    a, b = [first for first, _ in pairs], [second for _, second in pairs]
    found = paired_test(a, b, resamples, stream(seed, "recall", "group", "baseline"))
    differences = [first - second for first, second in pairs if first is not None and second is not None]
    assert found.pairs == len(differences) and found.computable == (len(differences) >= 2)
    if not differences:
        assert found.mean_difference is None
    else:
        assert found.mean_difference == pytest.approx(math.fsum(differences) / len(differences), abs=1e-12)
    if not found.computable:
        assert (found.lower, found.upper, found.p_value) == (None, None, None)
        return
    assert 0.0 <= found.p_value <= 1.0
    assert min(differences) <= found.lower <= found.upper <= max(differences)
    if min(differences) > 0 or max(differences) < 0:
        assert found.p_value == 0.0
    if all(difference == 0 for difference in differences):
        assert found.p_value == 1.0
    assert paired_test(a, b, resamples, stream(seed, "recall", "group", "baseline")) == found
    mirrored = paired_test(b, a, resamples, stream(seed, "recall", "group", "baseline"))
    assert mirrored.p_value == found.p_value and mirrored.pairs == found.pairs
    assert mirrored.mean_difference == pytest.approx(-found.mean_difference, abs=1e-12)
    assert mirrored.lower == pytest.approx(-found.upper, abs=1e-12) and mirrored.upper == pytest.approx(-found.lower, abs=1e-12)


@given(st.lists(st.tuples(st.floats(0, 1) | st.sampled_from([0.0, 0.5, 1.0, 0.1, 0.3]), st.integers(0, 1)), max_size=25), st.integers(1, 12))
def test_the_calibration_error_is_the_weighted_gap_over_equal_bins(examples: list[tuple[float, int]], bins: int) -> None:
    probabilities = np.array([[1 - p, p] for p, _ in examples], dtype=np.float64).reshape(len(examples), 2)
    targets = np.array([target for _, target in examples], dtype=np.int64)
    held: list[list[tuple[float, bool]]] = [[] for _ in range(bins)]
    for (low, high), target in zip(probabilities.tolist(), targets.tolist(), strict=True):
        confidence, predicted = max(low, high), int(high > low)  # the first class on a tie, as argmax
        held[min(int(confidence * bins), bins - 1)].append((confidence, predicted == target))
    assert sum(map(len, held)) == len(examples)
    expected = 0.0
    for members in held:  # an empty bin has count zero and adds nothing
        if members:
            gap = abs(math.fsum(confidence for confidence, _ in members) / len(members) - sum(right for _, right in members) / len(members))
            expected += len(members) / len(examples) * gap
    found = expected_calibration_error(probabilities, targets, bins)
    assert found == pytest.approx(expected, abs=1e-12) and 0.0 <= found <= 1.0
