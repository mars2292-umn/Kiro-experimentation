"""Seeded uniform sampling and the sample-size read (Requirements 29.8, 26.4)."""

from __future__ import annotations

import dataclasses

import numpy as np
import pytest

from jsinfer.config import registry
from jsinfer.core import sampling
from jsinfer.core.determinism import rng
from jsinfer.core.sampling import SampleInfo, SampleSizeError, sample_indices, sample_size


def stream(seed: int = 3, purpose: str = "variants.dbscan", *keys: str) -> np.random.Generator:
    return rng(seed, purpose, *keys)


# --- sample_indices ---------------------------------------------------------


def test_a_sample_has_exactly_k_distinct_indices_in_range_and_increasing_order() -> None:
    indices, _ = sample_indices(1000, 37, stream())
    assert len(indices) == 37
    assert len(np.unique(indices)) == 37
    assert indices.min() >= 0 and indices.max() < 1000
    assert indices.tolist() == sorted(indices.tolist())


def test_a_sample_is_the_sorted_choice_of_the_stream() -> None:
    indices, _ = sample_indices(500, 20, stream())
    expected = sorted(stream().choice(500, size=20, replace=False).tolist())
    assert indices.tolist() == expected
    # Not simply the first rows: a sorted sample of 20 out of 500 reaches past row 19.
    assert indices.tolist() != list(range(20))


def test_a_drawn_sample_reports_the_sampled_count_and_the_total() -> None:
    _, info = sample_indices(1000, 37, stream())
    assert info == SampleInfo(sampled=37, total=1000)


@pytest.mark.parametrize(("n", "k"), [(0, 1), (1, 1), (5, 5), (5, 6), (12, 5000)])
def test_no_sample_is_taken_when_the_rows_do_not_exceed_the_sample_size(n: int, k: int) -> None:
    generator = stream()
    before = generator.bit_generator.state
    indices, info = sample_indices(n, k, generator)
    assert indices.tolist() == list(range(n))
    assert info is None
    # No draw: a later use of the same stream sees what it would have seen.
    assert generator.bit_generator.state == before


def test_one_row_more_than_the_sample_size_is_sampled() -> None:
    indices, info = sample_indices(6, 5, stream())
    assert len(indices) == 5
    assert info == SampleInfo(sampled=5, total=6)


def test_the_indices_can_index_a_numpy_array() -> None:
    rows = np.arange(100, 200)
    drawn, _ = sample_indices(100, 10, stream())
    whole, _ = sample_indices(100, 100, stream())
    assert np.issubdtype(drawn.dtype, np.integer) and np.issubdtype(whole.dtype, np.integer)
    assert (rows[drawn] - 100).tolist() == drawn.tolist()
    assert rows[whole].tolist() == rows.tolist()


def test_numpy_integer_counts_are_accepted_and_reported_as_plain_ints() -> None:
    # A row count read from an array (a sum, a shape product) is a numpy integer.
    indices, info = sample_indices(np.int64(1000), np.int32(37), stream())
    expected, _ = sample_indices(1000, 37, stream())
    assert indices.tolist() == expected.tolist()
    assert info == SampleInfo(sampled=37, total=1000)
    assert info is not None and type(info.sampled) is int and type(info.total) is int
    whole, none = sample_indices(np.int64(4), 9, stream())
    assert whole.tolist() == [0, 1, 2, 3] and none is None


def test_the_same_seed_and_purpose_give_the_same_sample() -> None:
    first, _ = sample_indices(2000, 50, stream(11, "robust.lof", "$.a"))
    second, _ = sample_indices(2000, 50, stream(11, "robust.lof", "$.a"))
    assert first.tolist() == second.tolist()


def test_another_seed_purpose_or_key_gives_another_sample() -> None:
    base = sample_indices(2000, 50, stream(11, "robust.lof", "$.a"))[0].tolist()
    assert sample_indices(2000, 50, stream(12, "robust.lof", "$.a"))[0].tolist() != base
    assert sample_indices(2000, 50, stream(11, "variants.dbscan", "$.a"))[0].tolist() != base
    assert sample_indices(2000, 50, stream(11, "robust.lof", "$.b"))[0].tolist() != base


def test_every_row_is_sampled_about_equally_often() -> None:
    n, k, draws = 10, 3, 4000
    generator = stream()
    counts = np.zeros(n, dtype=np.int64)
    for _ in range(draws):
        indices, _ = sample_indices(n, k, generator)
        counts[indices] += 1
    assert counts.sum() == draws * k
    # Each row is included with probability k/n; the standard deviation of a
    # frequency over 4000 draws is under 0.008, so 0.04 is five of them.
    assert np.abs(counts / draws - k / n).max() < 0.04


@pytest.mark.parametrize("n", [-1, 2.0, "3", None, True, np.int64(-1), np.float64(2.0), np.True_])
def test_a_row_count_that_is_not_a_non_negative_integer_is_refused(n: object) -> None:
    with pytest.raises(ValueError, match="number of rows"):
        sample_indices(n, 5, stream())  # type: ignore[arg-type]


@pytest.mark.parametrize("k", [0, -3, 2.5, "3", None, True, np.int64(0), np.True_])
def test_a_sample_size_below_one_or_not_an_integer_is_refused(k: object) -> None:
    with pytest.raises(ValueError, match="sample size"):
        sample_indices(10, k, stream())  # type: ignore[arg-type]


@pytest.mark.parametrize("not_a_stream", [None, 7, np.random.RandomState(0), np.random])
def test_only_a_numpy_generator_is_accepted_as_the_stream(not_a_stream: object) -> None:
    with pytest.raises(TypeError, match="Generator"):
        sample_indices(10, 3, not_a_stream)  # type: ignore[arg-type]


# --- SampleInfo -------------------------------------------------------------


def test_sample_info_is_an_immutable_value() -> None:
    info = SampleInfo(sampled=5, total=9)
    assert (info.sampled, info.total) == (5, 9)
    assert info == SampleInfo(5, 9) and info != SampleInfo(5, 10)
    with pytest.raises(dataclasses.FrozenInstanceError):
        info.sampled = 6  # type: ignore[misc]


@pytest.mark.parametrize(("sampled", "total"), [(0, 5), (5, 5), (6, 5), (-1, 5)])
def test_sample_info_describes_only_a_sample_that_leaves_rows_out(sampled: int, total: int) -> None:
    with pytest.raises(ValueError, match="fewer than all"):
        SampleInfo(sampled, total)


@pytest.mark.parametrize(("sampled", "total"), [(1.0, 5), (1, "5"), (True, 5)])
def test_sample_info_counts_are_integers(sampled: object, total: object) -> None:
    with pytest.raises(TypeError, match="is an int"):
        SampleInfo(sampled, total)  # type: ignore[arg-type]


# --- sample_size ------------------------------------------------------------


def superlinear_ids() -> list[str]:
    return [spec.id for spec in registry.TECHNIQUES.values() if spec.superlinear]


def test_the_registry_declares_super_linear_techniques() -> None:
    # The parametrized tests below would pass vacuously on an empty list.
    assert "variants.dbscan" in superlinear_ids()
    assert len(superlinear_ids()) == len(registry.sample_params())


@pytest.mark.parametrize("technique_id", superlinear_ids())
def test_the_sample_size_is_the_value_of_the_parameter_the_registry_names(technique_id: str) -> None:
    # Every parameter gets its own value, so reading a neighbour's would show.
    resources = {param: 100 + position for position, param in enumerate(registry.sample_params())}
    param = registry.get(technique_id).sample_param
    assert param is not None
    assert sample_size(technique_id, resources) == resources[param]


def test_the_sample_size_follows_the_registry_and_not_the_technique_name(monkeypatch: pytest.MonkeyPatch) -> None:
    entry = registry.technique("robust.lof", "should", sample_param="sample.renamed")
    monkeypatch.setattr(registry, "TECHNIQUES", registry.build_registry([entry]))
    assert sample_size("robust.lof", {"sample.renamed": 7, "sample.lof": 9}) == 7


def test_the_smallest_sample_size_is_one() -> None:
    assert sample_size("variants.dbscan", {"sample.dbscan": 1}) == 1


def test_a_technique_that_is_not_super_linear_has_no_sample_size() -> None:
    assert not registry.get("values.bounds").superlinear
    with pytest.raises(SampleSizeError, match=r"'values\.bounds' is not declared super-linear"):
        sample_size("values.bounds", {"sample.dbscan": 10})


@pytest.mark.parametrize("technique_id", ["variants.kmeans", "", "sample.dbscan", None, 3])
def test_an_unregistered_technique_is_refused_by_name(technique_id: object) -> None:
    with pytest.raises(SampleSizeError, match="not a registered Technique") as raised:
        sample_size(technique_id, {"sample.dbscan": 10})  # type: ignore[arg-type]
    assert repr(technique_id) in str(raised.value)


def test_a_missing_parameter_is_refused_with_its_name_and_the_technique() -> None:
    with pytest.raises(SampleSizeError, match="has no value") as raised:
        sample_size("variants.hdbscan", {"sample.dbscan": 10})
    assert "'sample.hdbscan'" in str(raised.value) and "'variants.hdbscan'" in str(raised.value)


@pytest.mark.parametrize("value", [0, -5, 2.0, 2.5, "5000", None, True, [5]])
def test_a_value_that_is_not_an_integer_of_at_least_one_is_refused(value: object) -> None:
    with pytest.raises(SampleSizeError, match="integer of at least 1") as raised:
        sample_size("robust.lof", {"sample.lof": value})
    assert "'sample.lof'" in str(raised.value) and repr(value) in str(raised.value)


def test_a_sample_size_error_is_a_value_error() -> None:
    assert issubclass(SampleSizeError, ValueError)


def test_the_sample_size_bounds_the_sample_of_its_technique() -> None:
    k = sample_size("rules.decision_trees", {"sample.trees": 40})
    indices, info = sample_indices(300, k, rng(0, "rules.decision_trees", "$.kind"))
    assert len(indices) == 40
    assert info == SampleInfo(sampled=40, total=300)


# --- the module's stated rules ----------------------------------------------


def test_the_module_docstring_states_the_two_rules_samplers_rely_on() -> None:
    text = " ".join((sampling.__doc__ or "").split())
    assert "still checked by its Technique against every non-flagged Observation" in text
    assert "Support always counts every non-flagged Observation" in text
