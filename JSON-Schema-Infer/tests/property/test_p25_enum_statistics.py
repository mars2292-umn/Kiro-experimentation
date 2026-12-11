"""Property 25: Enum statistics and closure rules (Requirements 15.1, 15.3, 15.5).

The Observations of a scalar Path are generated as documents that are
arrays of scalars, with ``1`` beside ``1.0`` and collections that hold
every value once. The six statistics are compared with the formulas of
Requirement 15.1 written here over a reference notion of ``enum`` equality
(a boolean is itself, a number is its exact value, a string is itself).
The Path is then judged with the Technique on: with f1 = S_obs it is open;
and whenever it is a Closed_Enum the emitted keyword is ``const`` for one
distinct value and otherwise ``enum``, listing each distinct value once.
"""

from __future__ import annotations

from collections import Counter
from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest
from hypothesis import given

from jsinfer.core.observations import build_store
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.enums import decide_enum, enum_statistics
from jsinfer.values.types import scalars_of, type_constraint
from tests.conftest import write_bundle
from tests.strategies import scalar_documents


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p25")) / "bundle"))


def identity(value: Any) -> tuple[str, Any]:
    """Two scalars are one `enum` member exactly when their identities are equal."""
    if value is None or isinstance(value, bool | str):
        return (type(value).__name__, value)
    return ("number", Fraction(value))


# Feature: json-schema-inference, Property 25: Enum statistics and closure rules
@given(scalar_documents())
def test_enum_statistics_and_closure_rules(bundle: ModelBundle, documents: list[list[Any]]) -> None:
    view = scalars_of(root_view(build_store(documents, 3), FlagSet()).elements())
    values = [value for document in documents for value in document]
    statistics = enum_statistics(view)
    if not values:
        assert statistics is None
        return
    counts = Counter(identity(value) for value in values)
    n, s_obs = len(values), len(counts)
    f1, f2 = sum(count == 1 for count in counts.values()), sum(count == 2 for count in counts.values())
    chao1 = s_obs + (Fraction(f1 * f1, 2 * f2) if f2 else Fraction(f1 * (f1 - 1), 2))
    assert statistics is not None
    assert (statistics.n, statistics.s_obs, statistics.f1, statistics.f2) == (n, s_obs, f1, f2)
    assert statistics.good_turing == f1 / n and statistics.chao1 == float(chao1)

    ctx = make_context(bundle=bundle)
    decision = decide_enum(view, type_constraint(view)[0], ctx)  # type: ignore[index]
    if f1 == s_obs:
        assert not decision.closed
    if decision.closed:
        listed = [decision.value] if decision.keyword == "const" else decision.value
        assert decision.keyword == ("const" if s_obs == 1 else "enum")
        assert Counter(identity(value) for value in listed) == Counter(counts.keys())  # each distinct value, once
        assert decision.record is not None and decision.record.details["S_obs"] == s_obs
    else:
        assert decision.keyword is None and decision.record is None
