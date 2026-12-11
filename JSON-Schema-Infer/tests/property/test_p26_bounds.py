"""Property 26: Bounds come from the candidate ladder (Requirements 16.2, 16.3, 16.4, 16.5, 16.7).

Quantities of each family (the numbers of a Path, string lengths, item
counts, key counts) are generated with the document of each. Both bounds
are decided with the real scorer, and each emitted bound must be one of
the candidates of Requirement 16.2, computed here from their definition,
must be satisfied by every quantity, and must not be negative for lengths
and counts.

A second leg replaces the scorer with one under which every candidate
costs the same, and decides without Document_Support: the selected
candidate is then the one nearest the observed extreme, which is the
extreme itself.
"""

from __future__ import annotations

from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest
from hypothesis import given

from jsinfer.decide.context import make_context
from jsinfer.learn.bundle import ModelBundle
from jsinfer.mdl.scorer import QUANTITY_KEYWORDS, Score
from jsinfer.values.bounds import decide_bounds
from tests.conftest import write_bundle
from tests.strategies import bound_cases

SIGNED = [(-(2 ** (bits - 1)), 2 ** (bits - 1) - 1) for bits in (8, 16, 32, 64)]
UNSIGNED = [(0, 2**bits - 1) for bits in (8, 16, 32, 64)]


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p26")) / "bundle"))


class Tied:
    def quantity_score(self, family: Any, quantities: Any, low: Any = None, high: Any = None) -> Score:
        return Score(2.0, 3.0, 0.0, 0, 1)


def rounded(extreme: Fraction, digits: int, up: bool) -> Fraction:
    """The reference outward rounding, by search: the nearest multiple of the unit on the outer side."""
    if extreme == 0:
        return Fraction(0)
    exponent = 0
    while Fraction(10) ** exponent > abs(extreme):
        exponent -= 1
    while Fraction(10) ** (exponent + 1) <= abs(extreme):
        exponent += 1
    unit = Fraction(10) ** (exponent - digits + 1)
    multiple = (extreme / unit).__floor__()
    if up and multiple * unit < extreme:
        multiple += 1
    return multiple * unit


def allowed(quantities: list[Fraction], maximum: bool, counts: bool) -> set[Fraction]:
    """The candidate values of Requirement 16.2 for one side, omission apart."""
    extreme = max(quantities) if maximum else min(quantities)
    found = {extreme, Fraction(0), rounded(extreme, 1, maximum), rounded(extreme, 2, maximum)}
    if all(quantity.denominator == 1 for quantity in quantities):
        found |= {Fraction(high if maximum else low) for low, high in SIGNED + UNSIGNED}
    return {c for c in found if (c >= extreme if maximum else c <= extreme) and not (counts and c < 0)}


def near(limit: Any, candidates: set[Fraction]) -> bool:
    """Whether the emitted limit is a candidate: exactly, or as the float read from the candidate's decimal literal."""
    return Fraction(limit) in candidates or any(isinstance(limit, float) and float(candidate) == limit for candidate in candidates)


# Feature: json-schema-inference, Property 26: Bounds come from the candidate ladder
@given(bound_cases())
def test_bounds_come_from_the_candidate_ladder(bundle: ModelBundle, case: tuple[str, list[Any], list[int]]) -> None:
    family, quantities, docs = case
    exact = [Fraction(quantity) for quantity in quantities]
    counts = family != "number"
    for scorer, known_docs in ((None, docs), (Tied(), None)):
        ctx = make_context(bundle=bundle)
        if scorer is not None:
            ctx.scorer = scorer  # type: ignore[assignment]
        low, high = decide_bounds(quantities, known_docs, family, ctx)
        assert (low.keyword, high.keyword) == QUANTITY_KEYWORDS[family]
        for bound, maximum in ((low, False), (high, True)):
            if bound.limit is None:
                assert scorer is None  # under ties a bound is always nearer the extreme than omission
                continue
            assert near(bound.limit, allowed(exact, maximum, counts))
            assert all(Fraction(bound.limit) >= q if maximum else Fraction(bound.limit) <= q for q in exact)  # satisfied by every quantity
            assert not (counts and bound.limit < 0)
            assert isinstance(bound.limit, int) or Fraction(bound.limit).denominator != 1  # an integral limit is an int
            if scorer is not None:
                assert Fraction(bound.limit) == (max(exact) if maximum else min(exact))  # the tie goes to the extreme itself
