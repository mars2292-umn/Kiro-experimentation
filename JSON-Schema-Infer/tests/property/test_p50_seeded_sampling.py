"""Property 50: seeded uniform sampling (Requirements 26.4, 29.8).

For a row count, a sample size, a seed and the keys that name the use, the
sampler returns exactly ``min(n, k)`` distinct rows in increasing order; the
same seed and keys give the same rows; and a sample is taken, and reported,
only when there are more rows than the sample size.

The clause on Provenance_Records is tested on the ``SampleInfo`` the sampler
returns. Each super-linear Technique's own task checks that its records carry
that value.
"""

from __future__ import annotations

import numpy as np
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.determinism import rng
from jsinfer.core.sampling import SampleInfo, sample_indices

row_counts = st.integers(0, 12) | st.integers(0, 5000)
"""Row counts from 0 to a few thousand, with the small ones drawn often."""

sample_sizes = st.integers(1, 12) | st.integers(1, 6000)
"""Sample sizes of at least 1, below, at and above the row count."""

seeds = st.integers(0, 2**63 - 1)
purposes = st.sampled_from(["fd.sample", "pattern.sample", "union.sample", "outlier.sample"])
keys = st.lists(st.text(max_size=8) | st.integers(0, 10**6), max_size=3)


# Feature: json-schema-inference, Property 50: Seeded uniform sampling
@given(n=row_counts, k=sample_sizes, seed=seeds, purpose=purposes, key=keys, other=st.data())
def test_seeded_uniform_sampling(n: int, k: int, seed: int, purpose: str, key: list, other: st.DataObject) -> None:
    rows, info = sample_indices(n, k, rng(seed, purpose, *key))

    # Exactly min(n, k) distinct rows of the collection, in increasing order.
    assert rows.dtype == np.intp and rows.shape == (min(n, k),)
    assert np.all((rows >= 0) & (rows < n))
    assert np.all(np.diff(rows) > 0)

    # The same seed and purpose give the same sample.
    again, info_again = sample_indices(n, k, rng(seed, purpose, *key))
    assert np.array_equal(again, rows) and info_again == info

    if n > k:
        # A sample is applied, and it records the sampled count and the total.
        assert info == SampleInfo(sampled=k, total=n)
        assert isinstance(info.sampled, int) and isinstance(info.total, int)
        # It is the sorted draw of the stream, so the stream alone fixes it.
        assert np.array_equal(rows, np.sort(rng(seed, purpose, *key).choice(n, size=k, replace=False)))
    else:
        # No sample: every row, nothing to record, and nothing drawn from the stream.
        assert info is None
        assert np.array_equal(rows, np.arange(n))
        stream = rng(seed, purpose, *key)
        sample_indices(n, k, stream)
        assert stream.integers(0, 2**62) == rng(seed, purpose, *key).integers(0, 2**62)

    # A numpy count, as a Technique reads it from an array, gives the same result.
    as_numpy, info_numpy = sample_indices(np.int64(n), np.int32(k), rng(seed, purpose, *key))
    assert np.array_equal(as_numpy, rows) and info_numpy == info

    # A larger sample size never returns fewer rows.
    larger = other.draw(st.integers(k, k + 6000), label="larger sample size")
    more, _ = sample_indices(n, larger, rng(seed, purpose, *key))
    assert len(more) == min(n, larger) >= len(rows)
