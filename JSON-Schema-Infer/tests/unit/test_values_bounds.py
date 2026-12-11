"""The bound candidate ladder and the decision of a bound (tasks 21.8 and 21.9)."""

from __future__ import annotations

import json
from fractions import Fraction
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.provenance import Support
from jsinfer.decide.support import MAXIMUM, MINIMUM
from jsinfer.mdl.scorer import Score
from jsinfer.values.bounds import KEYWORDS, LOWER_LIMITS, UPPER_LIMITS, decide_bound, decide_bounds, ladder, round_outward

SIGNED_MAX = [2**7 - 1, 2**15 - 1, 2**31 - 1, 2**63 - 1]
UNSIGNED_MAX = [2**8 - 1, 2**16 - 1, 2**32 - 1, 2**64 - 1]


def limits(quantities: list[Any], side: str, **more: Any) -> list[Any]:
    return [limit for limit, _ in ladder(quantities, side, **more)]


class Tied:
    """A scorer under which every candidate costs the same."""

    def quantity_score(self, family: Any, quantities: Any, low: Any = None, high: Any = None) -> Score:
        return Score(1.0, 1.0, 0.0, 0, sum(count for _, count in quantities))


def tied(make_ctx: Any, config: RunConfiguration | None = None) -> Any:
    ctx = make_ctx(config)
    ctx.scorer = Tied()
    return ctx


def bounds(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "bound"]


# --- 21.8 the ladder -----------------------------------------------------------------------------


def test_the_integer_limits() -> None:
    assert LOWER_LIMITS == (-(2**7), -(2**15), -(2**31), -(2**63)) and list(UPPER_LIMITS) == sorted(SIGNED_MAX + UNSIGNED_MAX)


def test_137() -> None:
    assert limits([137, 5], MAXIMUM) == [137, 140, 200, *sorted(SIGNED_MAX + UNSIGNED_MAX)[1:]]  # 127 is violated; 0 too
    assert limits([137, 5], MINIMUM) == [*sorted(LOWER_LIMITS), 0, 5]
    assert limits([137], MINIMUM) == [*sorted(LOWER_LIMITS), 0, 100, 130, 137]


def test_minus_137() -> None:
    assert limits([-137], MINIMUM) == [-(2**63), -(2**31), -(2**15), -200, -140, -137]  # -128 and 0 are violated
    assert limits([-137], MAXIMUM) == [-137, -130, -100, 0, *sorted(SIGNED_MAX + UNSIGNED_MAX)]


def test_the_sum_of_a_tenth_and_two_tenths_as_parsed() -> None:
    parsed = json.loads("0.30000000000000004")
    assert parsed == 0.1 + 0.2 and Fraction(parsed) > Fraction(3, 10)
    upper = limits([parsed], MAXIMUM)
    assert upper == [parsed, 0.31, 0.4] and all(Fraction(limit) >= Fraction(parsed) for limit in upper)  # 0.3 would not cover it
    assert limits([parsed], MINIMUM) == [0, 0.3, parsed] and [type(limit) for limit in limits([parsed], MINIMUM)] == [int, float, float]
    # The double 0.3 is below 3/10, and 3/10 rounded outward is read back as that same double: one candidate.
    assert limits([0.3], MAXIMUM) == [0.3] and len(ladder([0.3], MAXIMUM)[0][1]) == 3


def test_two_to_the_63() -> None:
    assert limits([2**63], MAXIMUM) == [2**63, 93 * 10**17, 10**19, 2**64 - 1]
    assert limits([2**63], MINIMUM) == [*sorted(LOWER_LIMITS), 0, 9 * 10**18, 92 * 10**17, 2**63]
    assert all(type(limit) is int for limit in limits([2**63], MAXIMUM))


def test_a_quantity_exactly_at_an_integer_limit() -> None:
    assert limits([255], MAXIMUM) == [255, 260, 300, *sorted(SIGNED_MAX + UNSIGNED_MAX)[2:]]
    assert limits([-128, 4], MINIMUM) == [-(2**63), -(2**31), -(2**15), -200, -130, -128]
    assert limits([0], MAXIMUM) == [0, *sorted(SIGNED_MAX + UNSIGNED_MAX)] and limits([0], MINIMUM) == [*sorted(LOWER_LIMITS), 0]


def test_lengths_have_no_negative_candidate() -> None:
    assert limits([3, 7], MINIMUM, counts=True) == [0, 3] and limits([0], MINIMUM, counts=True) == [0]
    assert limits([3, 7], MAXIMUM, counts=True) == [7, *sorted(SIGNED_MAX + UNSIGNED_MAX)]


def test_non_integral_quantities_have_no_integer_limits_and_integral_floats_are_integers() -> None:
    assert limits([2.5, 100], MAXIMUM) == [100]
    assert limits([2.5, 100], MINIMUM) == [0, 2, 2.5]
    assert limits([1.0, 100.0], MAXIMUM)[:1] == [100] and type(limits([1.0, 100.0], MAXIMUM)[0]) is int
    assert limits([], MAXIMUM) == []
    with pytest.raises(ValueError, match="minimum or the maximum"):
        ladder([1], "least")


def test_outward_rounding_is_exact() -> None:
    assert round_outward(Fraction(137), 1, MAXIMUM) == 200 and round_outward(Fraction(137), 2, MAXIMUM) == 140
    assert round_outward(Fraction(137), 1, MINIMUM) == 100 and round_outward(Fraction(-137), 1, MINIMUM) == -200
    assert round_outward(Fraction(-137), 2, MAXIMUM) == -130 and round_outward(Fraction(100), 1, MAXIMUM) == 100
    assert round_outward(Fraction(1, 3), 2, MAXIMUM) == Fraction(34, 100) and round_outward(Fraction(0), 2, MINIMUM) == 0
    big = Fraction(10**40 + 1)
    assert round_outward(big, 1, MAXIMUM) == 2 * 10**40 and round_outward(big, 2, MINIMUM) == 10**40


def test_a_limit_two_rungs_give_is_one_candidate() -> None:
    (extreme, given_by), *_ = ladder([200, 150], MAXIMUM)
    assert extreme == 200 and len(given_by) == 3  # the extreme, and its rounding to one and to two digits


def test_every_keyword_has_its_family_and_side() -> None:
    assert KEYWORDS == {
        "minimum": ("number", MINIMUM), "maximum": ("number", MAXIMUM), "minLength": ("length", MINIMUM), "maxLength": ("length", MAXIMUM),
        "minItems": ("items", MINIMUM), "maxItems": ("items", MAXIMUM), "minProperties": ("properties", MINIMUM), "maxProperties": ("properties", MAXIMUM),
    }  # fmt: skip


# --- 21.9 the decision ---------------------------------------------------------------------------

QUANTITIES, DOCS = [12, 17, 12, 25, 25, 17], [0, 1, 2, 3, 4, 5]


def test_a_tie_goes_to_the_candidate_nearest_the_extreme(make_ctx) -> None:
    ctx = tied(make_ctx)
    low, high = decide_bounds(QUANTITIES, DOCS, "number", ctx)
    assert (low.keyword, low.limit, high.keyword, high.limit) == ("minimum", 12, "maximum", 25)
    assert low.record.technique == "values.bounds" and low.record.support == Support(6, 6) and low.record.resolution.method == "mdl"
    assert low.record.details == {"extreme": 12}
    first, second = bounds(ctx)
    assert {first["details"]["keyword"], second["details"]["keyword"]} == {"minimum", "maximum"}
    assert {c["outcome"] for c in first["candidates"]} >= {"omit"} and len({c["score"] for c in first["candidates"]}) == 1


def test_omission_is_the_farthest(make_ctx) -> None:
    # With one document attaining the extreme, the extreme itself is withheld and the next nearest candidate wins.
    ctx = tied(make_ctx)
    low = decide_bound([3, 10, 12], [0, 1, 2], "minimum", ctx)
    assert low.limit == 0  # 3 would have been 10 without document 0; 0 stays 0
    (entry,) = bounds(ctx)
    assert entry["details"]["withheld"] == [{"outcome": "3", "technique": "values.bounds", "facts": {"documents": 3, "leave_one_out_value": 10}}]
    assert entry["details"]["extreme"] == 3 and "omit" in {c["outcome"] for c in entry["candidates"]}


def test_a_lone_extreme_keeps_a_candidate_one_of_its_rungs_still_gives(make_ctx) -> None:
    ctx = tied(make_ctx)
    high = decide_bound([200, 150, 120], [0, 1, 2], "maximum", ctx)
    assert high.limit == 200  # the extreme rung gives 150 without document 0, but one significant digit still gives 200
    assert "withheld" not in bounds(ctx)[0]["details"]
    ctx = tied(make_ctx)
    assert decide_bound([137, 131, 120], [0, 1, 2], "maximum", ctx).limit == 140  # two digits: 140 either way
    assert [w["outcome"] for w in bounds(ctx)[0]["details"]["withheld"]] == ["137"]


def test_one_document_leaves_only_omission(make_ctx) -> None:
    ctx = tied(make_ctx)
    low, high = decide_bounds([5, 5, 9, 9], [0, 0, 0, 0], "number", ctx)
    assert low.limit is None and high.limit is None and low.record is None
    for entry in bounds(ctx):
        assert entry["selected"] == "omit" and [c["outcome"] for c in entry["candidates"]] == ["omit"]
        assert all(w["facts"] == {"documents": 1, "leave_one_out_value": None} for w in entry["details"]["withheld"])
        assert len(entry["details"]["withheld"]) >= 3


def test_unknown_documents_apply_no_document_support(make_ctx) -> None:
    ctx = tied(make_ctx)
    assert decide_bound([3, 10, 12], None, "minimum", ctx).limit == 3
    assert "withheld" not in bounds(ctx)[0]["details"]


def test_the_disabled_technique_emits_no_bound(make_ctx) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"techniques.values.bounds": False}))
    for family in ("number", "length", "items", "properties"):
        low, high = decide_bounds(QUANTITIES, DOCS, family, ctx)
        assert low.limit is None and high.limit is None
    entries = bounds(ctx)
    assert len(entries) == 8 and {entry["details"]["keyword"] for entry in entries} == set(KEYWORDS)
    assert all((e["method"], e["selected"], e["details"]["fallback"]) == ("fallback", "omit", {"technique": "values.bounds", "reason": "disabled"}) for e in entries)


def test_no_quantity_decides_nothing(make_ctx) -> None:
    ctx = make_ctx()
    assert decide_bound([], [], "maxItems", ctx).limit is None and bounds(ctx) == []


def test_the_real_scorer_bounds_integers_that_repeat(make_ctx) -> None:
    ctx = make_ctx()
    quantities = [3, 7, 4, 3, 7, 5, 6, 4] * 25
    low, high = decide_bounds(quantities, list(range(len(quantities))), "number", ctx)
    assert (low.limit, high.limit) == (3, 7)
    assert all(low.limit <= q <= high.limit for q in quantities)
    # The maximum was decided given the minimum: its candidates were scored with both limits in force.
    maximum = next(entry for entry in bounds(ctx) if entry["details"]["keyword"] == "maximum")
    scores = {c["outcome"]: c["data_bits"] for c in maximum["candidates"]}
    assert scores["7"] == pytest.approx(200 * 2.321928094887362)  # UNI(5) a value


def test_lengths_and_counts_are_never_negative_and_uncoded_bounds_only_cost(make_ctx) -> None:
    ctx = tied(make_ctx)
    low, high = decide_bounds([0, 2, 0, 2], [0, 1, 2, 3], "items", ctx)
    assert (low.keyword, low.limit, high.keyword, high.limit) == ("minItems", 0, "maxItems", 2)
    ctx = make_ctx()
    lengths = [4, 4, 5, 5] * 50
    low, high = decide_bounds(lengths, list(range(200)), "length", ctx, coded=False)
    assert low.limit is None and high.limit is None
    low, high = decide_bounds(lengths, list(range(200)), "length", ctx)
    assert (low.limit, high.limit) == (4, 5)
