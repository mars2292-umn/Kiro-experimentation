"""Enum statistics and the Closed-or-Open-Enum Judgment_Call (tasks 21.2 and 21.3)."""

from __future__ import annotations

from typing import Any

import numpy as np

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import FallbackInfo, Support
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.values.enums import ALL_SINGLETONS, EnumStatistics, decide_enum, distinct_values, enum_statistics
from jsinfer.values.types import scalars_of, type_constraint


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def decide(ctx: Any, documents: list[Any]) -> Any:
    scalars = scalars_of(view(documents))
    return decide_enum(scalars, type_constraint(scalars)[0], ctx)  # type: ignore[index]


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


class Model:
    def __init__(self, first: float, second: float) -> None:
        self.probabilities, self.asked = (first, second), []

    def predict_proba(self, features: Any) -> np.ndarray:
        self.asked.append(features)
        return np.array([self.probabilities])


# --- 21.2 the statistics -------------------------------------------------------------------------


def test_chao1_with_doubletons() -> None:
    statistics = enum_statistics(view(["a", "a", "b", "b", "c", "d", "e", "e", "e"]))
    assert statistics == EnumStatistics(n=9, s_obs=5, f1=2, f2=2, good_turing=2 / 9, chao1=5 + 4 / 4)


def test_chao1_without_doubletons() -> None:
    statistics = enum_statistics(view(["a", "b", "c", "d", "d", "d"]))
    assert statistics == EnumStatistics(n=6, s_obs=4, f1=3, f2=0, good_turing=0.5, chao1=4 + 3 * 2 / 2)


def test_all_singletons() -> None:
    statistics = enum_statistics(view([1, "1", True, None]))
    assert statistics == EnumStatistics(n=4, s_obs=4, f1=4, f2=0, good_turing=1.0, chao1=4 + 6)
    assert statistics.as_details() == {"n": 4, "S_obs": 4, "f1": 4, "f2": 0, "good_turing": 1.0, "chao1": 10.0}
    assert statistics.features().tolist() == [[4.0, 4.0, 4.0, 0.0, 1.0, 10.0]]


def test_numbers_that_differ_only_in_spelling_are_one_value() -> None:
    documents = [1, 1.0, 1e0, 2, 2.0, 2.5, True, False, 0, 0.0]
    statistics = enum_statistics(view(documents))
    assert (statistics.n, statistics.s_obs, statistics.f1, statistics.f2) == (10, 6, 3, 2)  # 1 x3, 2 x2, 2.5, true, false, 0 x2
    assert distinct_values(view(documents)) == [False, True, 0, 1, 2, 2.5]
    assert [type(value) for value in distinct_values(view(documents))] == [bool, bool, int, int, int, float]


def test_no_scalar_observation_gives_no_statistics() -> None:
    assert enum_statistics(view([[1], {"a": 1}])) is None
    assert enum_statistics(view([[1, 1], {"a": 1}, "x"])) == EnumStatistics(1, 1, 1, 0, 1.0, 1.0)


# --- 21.3 the Judgment_Call ----------------------------------------------------------------------

REPEATED = ["a", "b"] * 20 + ["c", "c"]


def test_a_closed_enum_lists_each_value_once_in_canonical_order(make_ctx) -> None:
    ctx = make_ctx()
    decision = decide(ctx, ["b", 2, "a", 2.0, "b", "a", None, None, True, True] * 3)
    assert decision.closed and (decision.keyword, decision.value) == ("enum", [None, True, 2, "a", "b"])
    record = decision.record
    assert record.support == Support(30, 30) and record.technique == "values.enum_estimation" and record.resolution.method == "mdl"
    assert record.details == {"n": 30, "S_obs": 5, "f1": 0, "f2": 0, "good_turing": 0.0, "chao1": 5.0, "outcome": "closed", "technique": "values.enum_estimation"}
    assert {c.outcome for c in record.resolution.candidates} == {"closed", "open"}
    assert record.fallback == FallbackInfo("decide.dm_closed_enum", "disabled")
    report = ctx.report.build()
    assert report["rejected"] == [] and [entry["selected"] for entry in report["decisions"]] == ["closed"]
    assert report["decisions"][0]["details"]["S_obs"] == 5


def test_one_distinct_value_is_a_const(make_ctx) -> None:
    decision = decide(make_ctx(), ["only"] * 6)
    assert decision.closed and (decision.keyword, decision.value) == ("const", "only")
    assert decision.record.details["S_obs"] == 1 and decision.record.details["outcome"] == "closed"


def test_all_singletons_are_open_without_a_resolution(make_ctx, all_techniques) -> None:
    model = Model(1.0, 0.0)  # the model would close it
    ctx = make_ctx(models={"dm.closed_or_open_enum.synthetic": model})
    decision = decide(ctx, ["a", "b", "c", 4])
    report = ctx.report.build()
    assert not decision.closed and decision.record is None and not model.asked and report["decisions"] == []
    assert report["rejected"] == [
        {
            "kind": "enum", "path": "$", "candidate": {"keyword": "enum", "distinct": 4}, "reason": ALL_SINGLETONS,
            "details": {"n": 4, "S_obs": 4, "f1": 4, "f2": 0, "good_turing": 1.0, "chao1": 10.0, "outcome": "open", "technique": "values.enum_estimation"},
        }
    ]  # fmt: skip


def test_no_scalar_observation_is_open_and_nothing_is_recorded(make_ctx) -> None:
    ctx = make_ctx()
    assert not decide_enum(scalars_of(view([[1], {}])), [], ctx).closed
    assert ctx.report.build()["decisions"] == [] and ctx.report.build()["rejected"] == []


def test_a_value_of_one_document_withholds_the_closed_candidate(make_ctx, all_techniques) -> None:
    model = Model(1.0, 0.0)
    ctx = make_ctx(models={"dm.closed_or_open_enum.synthetic": model})
    decision = decide(ctx, ["a", "b"] * 5 + [["c", "c"]][0])  # "c" twice, but...
    assert decision.closed  # ...in two documents: supported, and the model closes it
    ctx = make_ctx(models={"dm.closed_or_open_enum.synthetic": model})
    elements = scalars_of(view([["a", "b", "c", "c"], ["a", "b"], ["a", "b"]]).elements())
    decision = decide_enum(elements, ["string"], ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert not decision.closed and len(model.asked) == 1  # asked once, by the first context only
    assert entry["selected"] == "open" and entry["details"]["withheld"] == [{"outcome": "closed", "facts": {"documents": 3, "single_document_values": ["c"]}}]
    (rejected,) = ctx.report.build()["rejected"]
    assert rejected["details"]["outcome"] == "open" and rejected["details"]["f1"] == 0


def test_one_document_withholds_the_closed_candidate(make_ctx) -> None:
    ctx = make_ctx()
    decision = decide_enum(scalars_of(view([["a", "b", "a", "b", "a", "b"]]).elements()), ["string"], ctx)
    (entry,) = ctx.report.build()["decisions"]
    assert not decision.closed and entry["details"]["withheld"][0]["facts"] == {"documents": 1, "single_document_values": ["a", "b"]}


def test_the_decision_model_resolves_when_it_is_in_effect(make_ctx, all_techniques) -> None:
    for probabilities, closed in (((0.1, 0.9), False), ((0.8, 0.2), True)):
        model = Model(*probabilities)
        ctx = make_ctx(models={"dm.closed_or_open_enum.synthetic": model})
        decision = decide(ctx, REPEATED)
        assert decision.closed is closed and len(model.asked) == 1
        assert model.asked[0].tolist() == [[42.0, 3.0, 0.0, 1.0, 0.0, 3.0]]  # the six statistics
        (entry,) = ctx.report.build()["decisions"]
        assert entry["method"] == "decision_model"
        if closed:
            assert decision.record.technique == "decide.dm_closed_enum" and decision.record.confidence == 0.8
            assert decision.record.details["technique"] == "decide.dm_closed_enum"
        else:
            (rejected,) = ctx.report.build()["rejected"]
            assert rejected["details"]["technique"] == "decide.dm_closed_enum" and rejected["reason"] == "judged open (decision_model)"


def test_without_the_model_the_lower_description_length_wins(make_ctx) -> None:
    assert decide(make_ctx(), REPEATED).closed  # three short values seen often: the enum is shorter
    spread = list(range(40)) * 2  # forty small integers seen twice each: listing them costs more than coding them
    ctx = make_ctx()
    decision = decide(ctx, spread)
    (entry,) = ctx.report.build()["decisions"]
    scores = {c["outcome"]: c["score"] for c in entry["candidates"]}
    assert not decision.closed and entry["method"] == "mdl" and scores["open"] < scores["closed"]
    (rejected,) = ctx.report.build()["rejected"]
    assert rejected["details"]["technique"] == "values.enum_estimation" and rejected["candidate"] == {"keyword": "enum", "distinct": 40}


def test_equal_description_lengths_are_open(make_ctx) -> None:
    ctx = make_ctx()

    class Tied:
        def score(self, node: Any, view: View, **more: Any) -> Any:
            from jsinfer.mdl.scorer import Score

            return Score(5.0, 5.0, 0.0, 0, len(view))

        def expected_exception_bits(self, f1: int, rows: View) -> float:
            return 0.0

    ctx.scorer = Tied()
    decision = decide(ctx, REPEATED)
    (entry,) = ctx.report.build()["decisions"]
    assert not decision.closed and entry["selected"] == "open" and {c["score"] for c in entry["candidates"]} == {10.0}


def test_the_closed_candidate_pays_the_good_turing_charge(make_ctx) -> None:
    ctx = make_ctx()
    documents = [["a", "b", "zzzzzzzz"], ["a", "b", "a"], ["a", "b", "b"]]
    elements = scalars_of(view(documents).elements())
    decide_enum(elements, ["string"], ctx)
    (entry,) = ctx.report.build()["decisions"]
    withheld = entry["details"]["withheld"]  # the singleton is in one document, so the candidate is withheld
    assert withheld[0]["facts"]["single_document_values"] == ["zzzzzzzz"]
    from jsinfer.core.schema_model import SchemaNode
    from jsinfer.mdl.codes import U

    singleton = elements.subset(np.array([value == "zzzzzzzz" for value in ["a", "b", "zzzzzzzz", "a", "b", "a", "a", "b", "b"]]))
    assert ctx.scorer.expected_exception_bits(1, singleton) == U("zzzzzzzz")
    assert SchemaNode(kw={"enum": ["a"]}).kw  # the closed node is an ordinary schema node


def test_with_enum_estimation_off_every_path_is_open(make_ctx, all_techniques) -> None:
    model = Model(1.0, 0.0)
    ctx = make_ctx(off("values.enum_estimation"), models={"dm.closed_or_open_enum.synthetic": model})
    decision = decide(ctx, REPEATED)
    (entry,) = ctx.report.build()["decisions"]
    assert not decision.closed and decision.statistics is None and not model.asked
    assert (entry["method"], entry["selected"]) == ("fallback", "open")
    assert entry["details"]["fallback"] == {"technique": "decide.dm_closed_enum", "reason": "disabled"}
    assert ctx.report.build()["rejected"] == []
