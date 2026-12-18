"""Property 53: Metric definitions (Requirements 31.3, 31.4, 31.5, 31.10, 31.14, 32.8, 33.7, 33.9).

Verdict vectors, the empty one included, negatives labeled with operators,
fold layouts of a Real_Dataset, lists of metric values with undefined and
unavailable entries, and schemas of the supported grammar:

- recall, the negative rejection rate and the harmonic mean are the exact
  fractions of their formulas, 0 for R = N = 0;
- a zero denominator gives undefined, and an undefined input gives an
  undefined harmonic mean;
- a mean skips what is undefined or unavailable, counts each, and is the
  mean of the rest;
- an operator that produced nothing has no rate, and the counts of the
  others add up to the verdicts;
- the metrics of a Real_Dataset are those of its folds, and without
  negatives only recall is given;
- Constraint precision and recall of a schema against itself are 1 for
  every kind it has a Constraint of, and undefined for the others.
"""

from __future__ import annotations

from fractions import Fraction
from typing import Any

import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.metrics import (
    CONSTRAINT_KINDS, NO_NEGATIVES, Unavailable, constraint_scores, constraints, harmonic, mean_defined, negative_rejection, per_operator, real_metrics, recall,
)  # fmt: skip
from jsinfer.config.resources import SYNTH_MAX_DEPTH, SYNTH_MAX_NODES
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.learn.mutations import OPERATOR_NAMES, Negative
from tests.strategies import supported_schema_documents

vectors = st.lists(st.booleans(), max_size=12)
values = st.lists(st.none() | st.builds(Unavailable, st.sampled_from(["timeout", "error"])) | st.floats(0, 1) | st.sampled_from([0.0, 1.0, 0.1]), max_size=10)


def close(found: float | None, expected: Fraction | None) -> bool:
    if found is None or expected is None:
        return found is None and expected is None
    return found == pytest.approx(float(expected), abs=1e-12)


def fraction(count: int, of: int) -> Fraction | None:
    return Fraction(count, of) if of else None


def harmonic_of(r: Fraction | None, n: Fraction | None) -> Fraction | None:
    if r is None or n is None:
        return None
    return 2 * r * n / (r + n) if r + n else Fraction(0)


# Feature: json-schema-inference, Property 53: Metric definitions
@given(vectors, vectors)
def test_recall_rejection_and_the_harmonic_mean_follow_their_formulas(positives: list[bool], negatives: list[bool]) -> None:
    r, n = recall(positives), negative_rejection(negatives)
    expected_r, expected_n = fraction(sum(positives), len(positives)), fraction(len(negatives) - sum(negatives), len(negatives))
    assert close(r, expected_r) and close(n, expected_n)
    assert (r is None) == (not positives) and (n is None) == (not negatives)
    h = harmonic(r, n)
    assert close(h, harmonic_of(expected_r, expected_n))
    assert (h is None) == (r is None or n is None)
    if r == 0 and n == 0:
        assert h == 0.0
    if h is not None:
        assert min(r, n) - 1e-12 <= h <= max(r, n) + 1e-12 and (h == 0.0) == (r == 0 or n == 0)
    assert harmonic(n, r) == h


@given(values)
def test_a_mean_skips_what_has_no_value_and_counts_it(held: list[Any]) -> None:
    found = mean_defined(held)
    numbers = [value for value in held if isinstance(value, float)]
    assert found.count == len(numbers) and found.undefined == held.count(None)
    assert found.missing == sum(isinstance(value, Unavailable) for value in held)
    assert found.count + found.undefined + found.missing == len(held)
    assert close(found.mean, sum(map(Fraction, numbers)) / len(numbers) if numbers else None)
    if numbers:
        assert min(numbers) <= found.mean <= max(numbers)
    assert mean_defined(numbers).mean == found.mean  # what is left out changes nothing


@given(st.lists(st.tuples(st.sampled_from(OPERATOR_NAMES), st.booleans()), max_size=30))
def test_an_operator_without_negatives_has_no_rate(made: list[tuple[str, bool]]) -> None:
    negatives = [Negative(index, name, "s", "/type") for index, (name, _) in enumerate(made)]
    accepted = [verdict for _, verdict in made]
    rates = per_operator(negatives, accepted)
    assert list(rates) == list(OPERATOR_NAMES)
    for name, entry in rates.items():
        own = [verdict for operator, verdict in made if operator == name]
        assert entry.produced == len(own) and entry.rejected == len(own) - sum(own)
        assert close(entry.rate, fraction(len(own) - sum(own), len(own))) and entry.rate == negative_rejection(own)
        assert (entry.rate is None) == (not own)  # not applicable, never 0
    assert sum(entry.produced for entry in rates.values()) == len(made)
    total = negative_rejection(accepted)
    assert close(total, fraction(sum(entry.rejected for entry in rates.values()), len(made)))


@given(vectors, st.integers(0, 5).flatmap(lambda size: st.lists(st.lists(st.booleans(), min_size=size, max_size=size), max_size=4)))
def test_the_metrics_of_a_real_dataset_are_those_of_its_folds(held_out: list[bool], folds: list[list[bool]]) -> None:
    found = real_metrics(held_out, folds)
    assert close(found.recall, fraction(sum(held_out), len(held_out)))  # recall is given either way
    if not folds or not folds[0]:
        assert found.negative_rejection == Unavailable(NO_NEGATIVES) and found.harmonic == Unavailable(NO_NEGATIVES)
        assert mean_defined([found.negative_rejection, found.harmonic]).missing == 2
        return
    expected = sum(Fraction(len(fold) - sum(fold), len(fold)) for fold in folds) / len(folds)
    assert close(found.negative_rejection, expected)  # type: ignore[arg-type]
    assert close(found.harmonic, harmonic_of(fraction(sum(held_out), len(held_out)), expected))  # type: ignore[arg-type]


@given(supported_schema_documents(), st.integers(0, 2), st.sampled_from([2, 60]))
def test_constraint_precision_and_recall_of_a_schema_against_itself_are_one(document: Any, max_depth: int, max_paths: int) -> None:
    model = SchemaModel(node_from_document(document))
    resources = {SYNTH_MAX_DEPTH: max_depth, SYNTH_MAX_NODES: max_paths}
    held = constraints(model, resources)
    found = constraint_scores(model, model, resources)
    assert list(found) == list(CONSTRAINT_KINDS)
    for kind, entry in found.items():
        has = any(of == kind for of, _, _ in held)
        assert entry.precision == entry.recall == (1.0 if has else None)
        assert entry.inferred == entry.truth == sum(of == kind for of, _, _ in held)
