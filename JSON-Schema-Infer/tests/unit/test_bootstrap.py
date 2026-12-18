"""Bootstrap intervals and the paired test (task 37.6)."""

from __future__ import annotations

import numpy as np
import pytest

from jsinfer.bench.bootstrap import MeanCI, PairedTest, mean_ci, paired_test, stream
from jsinfer.core.determinism import rng


def test_a_constant_sample_has_an_interval_of_no_width() -> None:
    for value in (0.1, 1 / 3, 0.0, 1.0, 0.7):
        assert mean_ci([value] * 7, 200, stream(1, "recall", "g", "s")) == MeanCI(value, 7, value, value, True)
    assert paired_test([0.3] * 5, [0.1] * 5, 200, stream(1, "recall", "g", "s")) == PairedTest(0.3 - 0.1, 5, 0.3 - 0.1, 0.3 - 0.1, 0.0, True)
    assert paired_test([0.3] * 5, [0.3] * 5, 200, stream(1, "recall", "g", "s")) == PairedTest(0.0, 5, 0.0, 0.0, 1.0, True)


def test_one_value_has_a_mean_and_no_interval() -> None:
    assert mean_ci([0.4], 100, stream(0, "m", "g", "s")) == MeanCI(0.4, 1, None, None, False)
    assert mean_ci([None, 0.4, None], 100, stream(0, "m", "g", "s")) == MeanCI(0.4, 1, None, None, False)
    assert mean_ci([], 100, stream(0, "m", "g", "s")) == MeanCI(None, 0, None, None, False)
    assert mean_ci([None, float("nan"), "0.5", True], 100, stream(0, "m", "g", "s")) == MeanCI(None, 0, None, None, False)


def test_one_pair_has_a_difference_and_no_test() -> None:
    assert paired_test([0.9], [0.5], 100, stream(0, "m", "g", "s")) == PairedTest(0.9 - 0.5, 1, None, None, None, False)
    assert paired_test([0.9, None, 0.2], [0.5, 0.1, None], 100, stream(0, "m", "g", "s")) == PairedTest(0.9 - 0.5, 1, None, None, None, False)
    assert paired_test([None], [0.5], 100, stream(0, "m", "g", "s")) == PairedTest(None, 0, None, None, None, False)
    assert paired_test([], [], 100, stream(0, "m", "g", "s")) == PairedTest(None, 0, None, None, None, False)


def by_hand(values: list[float], resamples: int, generator: np.random.Generator) -> list[float]:
    """The resampled means, one resample of n draws after another."""
    means = []
    for _ in range(resamples):
        drawn = [values[int(index)] for index in generator.integers(0, len(values), size=len(values))]
        means.append(sum(drawn) / len(drawn))
    return means


def test_a_small_sample_checked_by_hand_under_a_fixed_seed() -> None:
    values = [0.2, 0.9, 0.4, 0.7]
    means = sorted(by_hand(values, 5, rng(3, "bootstrap", "recall", "g", "s")))
    found = mean_ci(values, 5, stream(3, "recall", "g", "s"))
    # Of five means, the 2.5th percentile lies a tenth of the way from the least to the next, by linear interpolation.
    assert found.lower == pytest.approx(means[0] + 0.1 * (means[1] - means[0]))
    assert found.upper == pytest.approx(means[4] - 0.1 * (means[4] - means[3]))
    assert found.mean == pytest.approx(0.55) and found.count == 4 and found.computable
    assert min(values) <= found.lower <= found.upper <= max(values)


def test_the_paired_test_checked_by_hand_under_a_fixed_seed() -> None:
    a, b = [0.9, 0.4, 0.6, None, 0.5, 0.3], [0.5, 0.5, 0.2, 0.1, None, 0.3]
    differences = [0.9 - 0.5, 0.4 - 0.5, 0.6 - 0.2, 0.3 - 0.3]
    means = by_hand(differences, 40, rng(9, "bootstrap", "h", "g", "jsonoid"))
    found = paired_test(a, b, 40, stream(9, "h", "g", "jsonoid"))
    assert found.pairs == 4 and found.mean_difference == pytest.approx(sum(differences) / 4)
    below, above = sum(mean <= 0 for mean in means) / 40, sum(mean >= 0 for mean in means) / 40
    assert found.p_value == pytest.approx(min(1.0, 2 * min(below, above))) and 0 < found.p_value < 1
    assert found.lower == pytest.approx(float(np.quantile(means, 0.025))) and found.upper == pytest.approx(float(np.quantile(means, 0.975)))
    reverse = paired_test(b, a, 40, stream(9, "h", "g", "jsonoid"))
    assert reverse.mean_difference == pytest.approx(-found.mean_difference) and reverse.p_value == pytest.approx(found.p_value)
    assert reverse.lower == pytest.approx(-found.upper) and reverse.upper == pytest.approx(-found.lower)


def test_a_clear_difference_and_no_difference() -> None:
    better = paired_test([0.9, 0.8, 0.95, 0.85, 0.9, 0.7], [0.5, 0.6, 0.4, 0.55, 0.6, 0.5], 500, stream(0, "m", "g", "s"))
    assert better.p_value == 0.0 and better.lower > 0
    worse = paired_test([0.5, 0.6, 0.4, 0.55, 0.6, 0.5], [0.9, 0.8, 0.95, 0.85, 0.9, 0.7], 500, stream(0, "m", "g", "s"))
    assert worse.p_value == 0.0 and worse.upper < 0
    mixed = paired_test([0.5, 0.6, 0.4, 0.7], [0.6, 0.5, 0.5, 0.6], 500, stream(0, "m", "g", "s"))
    assert mixed.p_value > 0.5 and mixed.lower < 0 < mixed.upper


def test_a_rerun_is_identical_and_each_statistic_has_a_stream_of_its_own() -> None:
    values = [0.1, 0.5, 0.9, 0.3, 0.8, 0.2]
    first = mean_ci(values, 300, stream(4, "recall", "group", "system"))
    paired_test(values, values[::-1], 300, stream(4, "other", "group", "system"))  # another statistic in between changes nothing
    assert mean_ci(values, 300, stream(4, "recall", "group", "system")) == first
    others = [mean_ci(values, 300, stream(*key)) for key in ((5, "recall", "group", "system"), (4, "f1", "group", "system"), (4, "recall", "g2", "system"), (4, "recall", "group", "s2"))]
    assert all((other.lower, other.upper) != (first.lower, first.upper) for other in others)
    assert all(other.mean == first.mean for other in others)
    test = paired_test(values, values[::-1], 300, stream(4, "recall", "group", "system"))
    assert paired_test(values, values[::-1], 300, stream(4, "recall", "group", "system")) == test


def test_more_resamples_are_drawn_when_more_are_asked_for() -> None:
    values = [0.0, 1.0, 0.0, 1.0, 1.0]
    few, many = mean_ci(values, 2, stream(0, "m", "g", "s")), mean_ci(values, 2_000, stream(0, "m", "g", "s"))
    assert (few.lower, few.upper) != (many.lower, many.upper) and many.lower < 0.6 < many.upper
    assert many.upper - many.lower > 0.5


def test_what_cannot_be_resampled_is_refused() -> None:
    for resamples in (0, -1, 1.5, True):
        with pytest.raises(ValueError, match="positive integer"):
            mean_ci([0.1, 0.2], resamples, stream(0, "m", "g", "s"))  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="not paired"):
        paired_test([0.1, 0.2], [0.1], 10, stream(0, "m", "g", "s"))
