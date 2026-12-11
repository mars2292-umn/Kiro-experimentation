"""Bounds (Requirement 16): the candidate ladder, and the decision of one bound.

For one side of a set of observed quantities the candidates are exactly:
omitting the bound; the observed extreme; zero; the extreme rounded outward
to one and to two significant digits (a minimum toward negative infinity, a
maximum toward positive infinity: a maximum of 137 gives 200 and 140); and,
when every quantity is an integer, the lower limits (for a minimum) or the
upper limits (for a maximum) of the signed and unsigned 8-, 16-, 32- and
64-bit ranges. A candidate an observed quantity violates is removed, and so
is a negative candidate for lengths and counts.

Arithmetic
    Every candidate, the outward rounding and every comparison with an
    observed quantity is computed on the Number_Values as ``int`` or
    ``Fraction``. An integral candidate is an ``int``. A non-integral one is
    the ``float`` a JSON parser reads from the candidate's decimal literal
    (the observed extreme is the float that was parsed; a rounded value is
    read from its decimal digits), and it is that float's exact value which
    is compared with the quantities: the bound the Validator reads is the
    candidate that was compared, and one that does not cover the extreme is
    not offered.

Deciding
    ``decide_bound`` resolves the ``bound`` Decision_Point of one keyword
    through the DecisionEngine: the lowest description length wins, and a tie
    goes to the candidate nearest the observed extreme, omission being the
    farthest. Document_Support withholds every candidate but omission when
    the quantities come from one document, and, when one document alone
    attains the extreme, each candidate that no rung giving it still covers
    the observed extreme with when recomputed from the extreme over the
    other documents.
    ``decide_bounds`` decides the minimum first with the maximum omitted,
    then the maximum given the chosen minimum.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from fractions import Fraction
from typing import TYPE_CHECKING, Any, Final

from jsinfer.core.paths import Path
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.decide.engine import Candidate, DecisionPoint
from jsinfer.decide.support import MAXIMUM, MINIMUM, bound_support
from jsinfer.mdl.codes import exact
from jsinfer.mdl.scorer import QUANTITY_KEYWORDS

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

TECHNIQUE: Final = "values.bounds"
KIND: Final = "bound"
OMIT: Final = "omit"
BITS: Final = (8, 16, 32, 64)
LOWER_LIMITS: Final = tuple(-(2 ** (bits - 1)) for bits in BITS)  # the unsigned lower limit, 0, is the rung "zero"
UPPER_LIMITS: Final = tuple(sorted([*(2 ** (bits - 1) - 1 for bits in BITS), *(2**bits - 1 for bits in BITS)]))

KEYWORDS: Final = {keyword: (family, side) for family, pair in QUANTITY_KEYWORDS.items() for keyword, side in zip(pair, (MINIMUM, MAXIMUM), strict=True)}
"""Each bound keyword with the family of quantities it bounds and its side."""

Limit = int | float
Rung = Callable[[Fraction], "Limit | None"]


def _literal(value: Fraction) -> Limit | None:
    """The candidate a schema can hold for an exact value: an ``int``, or the float read from its decimal literal.

    ``None`` when the value has no finite decimal form or its literal reads
    as no finite float.
    """
    if value.denominator == 1:
        return value.numerator
    digits, scale = value.numerator, value.denominator
    places = 0
    while scale % 10 == 0:
        scale //= 10
        places += 1
    for prime, other in ((2, 5), (5, 2)):
        while scale % prime == 0:
            scale //= prime
            digits *= other
            places += 1
    if scale != 1:
        return None
    try:
        read = float(f"{digits}e-{places}")
    except OverflowError:
        return None
    return read if read not in (float("inf"), float("-inf")) else None


def round_outward(extreme: Fraction, digits: int, side: str) -> Fraction:
    """``extreme`` rounded to ``digits`` significant digits, down for a minimum and up for a maximum."""
    if extreme == 0:
        return Fraction(0)
    magnitude, unit = abs(extreme), Fraction(1)
    while unit * 10 <= magnitude:
        unit *= 10
    while unit > magnitude:
        unit /= 10
    unit /= 10 ** (digits - 1)  # the place of the last kept digit
    steps = extreme / unit
    whole = steps.numerator // steps.denominator  # the floor
    if side == MAXIMUM and whole != steps:
        whole += 1
    return whole * unit


def rungs(side: str, integers: bool) -> list[tuple[str, Rung]]:
    """The rungs of the ladder for one side, each a name and the candidate as a function of the observed extreme."""
    found: list[tuple[str, Rung]] = [
        ("extreme", _literal),
        ("zero", lambda extreme: 0),
        ("one significant digit", lambda extreme: _literal(round_outward(extreme, 1, side))),
        ("two significant digits", lambda extreme: _literal(round_outward(extreme, 2, side))),
    ]
    if integers:
        found += [(f"integer limit {limit}", lambda extreme, limit=limit: limit) for limit in (LOWER_LIMITS if side == MINIMUM else UPPER_LIMITS)]
    return found


def _covers(limit: Limit, extreme: Fraction, side: str) -> bool:
    return exact(limit) <= extreme if side == MINIMUM else exact(limit) >= extreme


def ladder(quantities: Sequence[Any], side: str, *, counts: bool = False) -> list[tuple[Limit, list[Rung]]]:
    """The candidate limits of one side other than omission, each with the rungs that give it, in increasing order.

    ``counts`` says the quantities are lengths or counts, for which no
    candidate is negative. A limit several rungs give (an extreme of 200 is
    also 200 rounded to one digit) is one candidate.
    """
    if side not in (MINIMUM, MAXIMUM):
        raise ValueError(f"a bound is on the {MINIMUM} or the {MAXIMUM} side, not {side!r}")
    values = [exact(quantity) for quantity in quantities]
    if not values:
        return []
    extreme = min(values) if side == MINIMUM else max(values)
    integers = all(value.denominator == 1 for value in values)
    found: dict[Fraction, tuple[Limit, list[Rung]]] = {}
    for _, rung in rungs(side, integers):
        limit = rung(extreme)
        if limit is None or not _covers(limit, extreme, side) or (counts and limit < 0):
            continue
        found.setdefault(exact(limit), (limit, []))[1].append(rung)
    return [found[value] for value in sorted(found)]


@dataclass(frozen=True)
class BoundDecision:
    """The decision of one bound keyword: the limit to emit with its record, or ``limit=None`` for no bound."""

    keyword: str
    limit: Limit | None = None
    record: ProvenanceRecord | None = None


def decide_bound(
    quantities: Sequence[Any], docs: Sequence[int] | None, keyword: str, ctx: InferenceContext, *, path: Path = (), other: Limit | None = None,
    coded: bool = True,
) -> BoundDecision:  # fmt: skip
    """Decide one bound keyword over the quantities, each with its document when ``docs`` is given.

    ``other`` is the limit already chosen for the other side (the minimum,
    when the maximum is decided). ``coded=False`` says the quantities are
    not coded under the bounds, so a bound can only cost. Nothing is decided
    and nothing recorded when there is no quantity.
    """
    family, side = KEYWORDS[keyword]
    if len(quantities) == 0:
        return BoundDecision(keyword)
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None
    if not ctx.in_effect(TECHNIQUE, KIND)[0]:  # type: ignore[misc]
        engine.resolve(DecisionPoint(KIND, path, {"keyword": keyword}), [], None)  # type: ignore[arg-type]  # the Fallback_Behavior: omit
        return BoundDecision(keyword)
    values = [exact(quantity) for quantity in quantities]
    extreme = min(values) if side == MINIMUM else max(values)
    tally = Counter(values)
    histogram = [(value.numerator if value.denominator == 1 else float(value), tally[value]) for value in sorted(tally)]
    # A float quantity is its own exact value, so `float(value)` above gives back the float that was observed.

    def score(limit: Limit | None) -> Any:
        low, high = (limit, None) if side == MINIMUM else (other, limit)
        return scorer.quantity_score(family if coded else None, histogram, low, high)

    candidates = [Candidate(None, (), None, OMIT, score=score(None))]
    for limit, given_by in ladder(quantities, side, counts=family != "number"):
        # A candidate is supported when one of the rungs that give it is: the facts recorded are the first rung's.
        checks = [bound_support(quantities, docs, side, rung) for rung in given_by] if docs is not None else [None]
        withheld = None if any(check is None for check in checks) else checks[0]
        candidates.append(Candidate(TECHNIQUE, (exact(limit),), None, limit, withheld=withheld, score=score(limit)))
    shown = _literal(extreme)
    details = {"keyword": keyword, "extreme": shown if shown is not None else float(extreme), "quantities": len(values)}
    decision = engine.resolve(DecisionPoint(KIND, path, details), candidates, None)  # type: ignore[arg-type]
    if decision.outcome == OMIT:
        return BoundDecision(keyword)
    n = len(values)
    return BoundDecision(keyword, decision.outcome, decision.template.record(Support(n, n), details={"extreme": details["extreme"]}))


def decide_bounds(
    quantities: Sequence[Any], docs: Sequence[int] | None, family: str, ctx: InferenceContext, *, path: Path = (), coded: bool = True
) -> tuple[BoundDecision, BoundDecision]:
    """Decide both bounds of a family: the minimum with the maximum omitted, then the maximum given that minimum."""
    low_keyword, high_keyword = QUANTITY_KEYWORDS[family]
    low = decide_bound(quantities, docs, low_keyword, ctx, path=path, coded=coded)
    return low, decide_bound(quantities, docs, high_keyword, ctx, path=path, other=low.limit, coded=coded)
