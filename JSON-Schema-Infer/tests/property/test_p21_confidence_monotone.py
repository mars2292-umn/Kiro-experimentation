"""Property 21: Confidence functions are monotone (Requirements 11.2, 12.5).

This file holds the Exclusion_Rule clause: for expected co-presence counts
E1 < E2 at one Path, the Confidences satisfy c(E1) < c(E2), and both lie in
[0, 1]. The clause on Key, Reference and Functional_Dependency candidates is
added by task 56.

The Confidence is ``1 - exp(-E)``. In floating point it reaches 1 near
E = 37 and cannot grow beyond it, so the strict comparison is checked for
counts up to 30 that differ by a part in a million at least, and for larger
counts the comparison that still holds, ``<=``.

The counts come from the definition as well: two candidates over the same
objects, one of them with a member more objects hold, and the larger
expected count goes with the larger Confidence.
"""

from __future__ import annotations

from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.deps.exclusions import confidence, expected_copresence

COUNTS = st.floats(0.0, 30.0, allow_nan=False)


# Feature: json-schema-inference, Property 21: Confidence functions are monotone
@given(COUNTS, COUNTS, st.floats(30.0, 1e9), st.floats(30.0, 1e9))
def test_the_exclusion_confidence_grows_with_the_expected_count(first: float, second: float, large: float, larger: float) -> None:
    low, high = sorted((first, second))
    assume(high - low >= 1e-6 * max(1.0, high))
    assert 0.0 <= confidence(low) < confidence(high) <= 1.0
    low, high = sorted((large, larger))
    assert confidence(30.0) <= confidence(low) <= confidence(high) <= 1.0
    assert confidence(0.0) == 0.0


# Feature: json-schema-inference, Property 21: Confidence functions are monotone
@given(st.integers(2, 400), st.data())
def test_a_candidate_with_more_frequent_members_has_the_higher_confidence(n: int, data: st.DataObject) -> None:
    # Members no object holds two of: their counts add up to n at most.
    counts = []
    while len(counts) < 4 and sum(counts) < n and (len(counts) < 2 or data.draw(st.booleans())):  # noqa: PLR2004
        counts.append(data.draw(st.integers(1, max(1, (n - sum(counts)) // 2))))
    assume(len(counts) >= 2 and sum(counts) < n)  # noqa: PLR2004
    more = [*counts[:-1], counts[-1] + data.draw(st.integers(1, n - sum(counts)))]
    smaller, larger = (expected_copresence(n, [count / n for count in held]) for held in (counts, more))
    # By hand for two members: n * p * q.
    if len(counts) == 2:  # noqa: PLR2004
        assert abs(smaller - counts[0] * counts[1] / n) <= 1e-9 * n
    assert 0.0 < smaller < larger <= n
    assert 0.0 < confidence(smaller) <= confidence(larger) <= 1.0
    assert smaller > 30 or larger - smaller < 1e-6 * max(1.0, larger) or confidence(smaller) < confidence(larger)  # noqa: PLR2004
