"""Closed enumerations (Requirement 15): the enum statistics and the Closed-or-Open-Enum Judgment_Call.

``enum_statistics`` counts over the non-flagged scalar Observations of a
view. Distinct values are the interned value ids of the ObservationStore,
which is ``enum`` equality: ``1`` and ``1.0`` are one value, and a boolean
is never a number.

``decide_enum`` judges the Path. In order:

* ``values.enum_estimation`` off: open, the Fallback_Behavior, whatever the
  state of the Decision_Model;
* no scalar Observation, or every distinct value seen once (f1 = S_obs):
  open, with no resolution among candidates;
* otherwise the DecisionEngine resolves between the closed candidate
  (``const`` for one value, else ``enum`` of the distinct values in canonical
  order) and the open one. Both hold the ``type`` and the Path's selected
  Format or Pattern; the open one also holds the bounds the Path would get,
  so it is coded as the open Path would be emitted. The closed candidate is
  withheld when Document_Support fails. Its description length is its score
  on the view, the ``enum`` literals plus ``CAT(value counts)``, plus the
  Good-Turing charge ``expected_exception_bits`` for f1.

A Closed_Enum carries the six statistics, the outcome and the resolving
Technique in the Provenance_Record of its ``enum`` or ``const``; a Path
judged open has them in the report, as a rejected enum candidate.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.stats import EnumStatistics, enum_statistics
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, DecisionPoint
from jsinfer.decide.support import enum_support
from jsinfer.learn.features import featurize
from jsinfer.mdl.scorer import Score

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

TECHNIQUE: Final = "values.enum_estimation"
KIND: Final = "closed_or_open_enum"
CLOSED, OPEN = "closed", "open"
ALL_SINGLETONS: Final = "every distinct value was observed once"


def distinct_values(view: View) -> list[Any]:
    """The distinct scalar values of the view, each once, in canonical value order."""
    ids = view.array("value")
    return [view.store.values[value_id] for value_id in np.unique(ids[ids >= 0]).tolist()]  # the ids are in value order


@dataclass(frozen=True)
class EnumDecision:
    """How the Closed-or-Open-Enum Judgment_Call came out at a Path."""

    closed: bool
    keyword: str | None = None  # "const" or "enum" for a Closed_Enum
    value: Any = None  # the single value, or the list of the distinct values
    record: ProvenanceRecord | None = None  # the record of the emitted Constraint
    statistics: EnumStatistics | None = None


def _open(view: View, ctx: InferenceContext, statistics: EnumStatistics, technique: str, reason: str) -> EnumDecision:
    details = {**statistics.as_details(), "outcome": OPEN, "technique": technique}
    ctx.report.rejected("enum", view.path, {"keyword": "const" if statistics.s_obs == 1 else "enum", "distinct": statistics.s_obs}, reason, details=details)
    return EnumDecision(False, statistics=statistics)


def decide_enum(
    view: View, type_names: list[str], ctx: InferenceContext, *, shared: Mapping[str, Any] | None = None,
    open_bounds: Callable[[], Mapping[str, Any]] | None = None,
) -> EnumDecision:  # fmt: skip
    """Judge the scalars of ``view`` (a view of scalar rows) a Closed_Enum or open. ``type_names`` is their ``type``.

    ``shared`` holds the Path's other keywords that both candidates carry
    (the selected Format or Pattern). ``open_bounds`` gives the bounds the
    Path gets when it is open; it is called only when the engine is asked.
    """
    if len(view) == 0:
        return EnumDecision(False)
    if not ctx.in_effect(TECHNIQUE, KIND)[0]:  # type: ignore[misc]
        ctx.engine.resolve(DecisionPoint(KIND, view.path), [], view)  # type: ignore[union-attr]  # the Fallback_Behavior: open
        return EnumDecision(False)
    statistics = enum_statistics(view)
    assert statistics is not None  # the view holds scalars
    if statistics.f1 == statistics.s_obs:
        return _open(view, ctx, statistics, TECHNIQUE, ALL_SINGLETONS)
    values = distinct_values(view)
    keyword, value = ("const", values[0]) if len(values) == 1 else ("enum", values)
    common = {"type": list(type_names), **(shared or {})}
    closed_node = SchemaNode(kw={**common, keyword: value})
    open_node = SchemaNode(kw={**common, **(open_bounds() if open_bounds is not None else {})})
    scorer = ctx.scorer
    assert scorer is not None and ctx.engine is not None
    score = scorer.score(closed_node, view)
    counts = np.unique(view.array("value"), return_counts=True)
    singletons = view.subset(np.isin(view.array("value"), counts[0][counts[1] == 1]))
    charge = scorer.expected_exception_bits(statistics.f1, singletons)
    closed_score = Score(score.model_bits, score.data_bits + charge, score.exception_bits + charge, score.n_rejected, score.n_scored)
    candidates = [
        Candidate(None, (CLOSED,), closed_node, CLOSED, withheld=enum_support(view), score=closed_score),
        Candidate(None, (OPEN,), open_node, OPEN),
    ]
    point = DecisionPoint(KIND, view.path, statistics.as_details())
    decision = ctx.engine.resolve(point, candidates, view, lambda: featurize(KIND, view, candidates, ctx))
    technique = decision.template.technique
    if decision.outcome != CLOSED:
        return _open(view, ctx, statistics, technique, f"judged open ({decision.method})")
    details = {**statistics.as_details(), "outcome": CLOSED, "technique": technique}
    record = decision.template.record(Support(statistics.n, statistics.n), details=details)
    return EnumDecision(True, keyword, value, record, statistics)
