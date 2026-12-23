"""The DecisionEngine (tasks 20.1 and 20.3 to 20.7): tie rules, the four steps, what is recorded, withheld and
exception-bearing candidates."""

from __future__ import annotations

import math
from typing import Any

import numpy as np
import pytest

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import (
    DECISION_MODEL_COMPARISON,
    MDL_COMPARISON,
    CandidateScore,
    Cutoff,
    FallbackInfo,
    ProvenanceRecord,
    Resolution,
    Support,
    from_json,
    laplace,
    to_json,
)
from jsinfer.core.schema_model import node_from_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.engine import TIE_RULES, Candidate, Decision, DecisionError, DecisionPoint, mdl_posterior
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.mdl.scorer import Score

N = node_from_document
DOCS: list[Any] = [{"a": 1}, {"a": 2}, {"b": "x"}, {"b": "y"}]
MDL, EXC, WEAK = "decide.mdl", "robust.mdl_exceptions", "decide.weak_supervision"
LSH, DBSCAN, HDBSCAN = "variants.minhash_lsh", "variants.dbscan", "variants.hdbscan"
MDL_OFF = ("decide.mdl", "structure.hybrid_record_map")  # the second needs the first


@pytest.fixture(autouse=True)
def no_learned_thresholds(monkeypatch: pytest.MonkeyPatch) -> None:
    """The grouping Techniques stand in for "a Technique that produced a candidate": none reads a Learned_Threshold here."""
    from jsinfer.config import thresholds

    monkeypatch.setattr(thresholds, "THRESHOLDS", {})


def view(documents: list[Any] | None = None) -> View:
    return root_view(build_store(DOCS if documents is None else documents, 3), FlagSet())


VIEW = view()


def S(model: float, data: float, exception: float = 0.0, rejected: int = 0) -> Score:
    """A stub score: the bits of the model, of the accepted values, and of the exceptions (which `data_bits` includes)."""
    return Score(model, data + exception, exception, rejected, 4)


def C(outcome: Any, technique: str | None = None, score: Score | None = None, **more: Any) -> Candidate:
    order = more.pop("order", (outcome if isinstance(outcome, str) else repr(outcome),))
    return Candidate(technique, order, more.pop("node", None), outcome, score=score, **more)


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


class Model:
    """A stub Decision_Model with fixed calibrated probabilities."""

    def __init__(self, first: float, second: float) -> None:
        self.probabilities, self.asked = (first, second), []

    def predict_proba(self, features: Any) -> np.ndarray:
        self.asked.append(features)
        return np.array([self.probabilities])


class Features:
    def __init__(self) -> None:
        self.calls = 0

    def __call__(self) -> np.ndarray:
        self.calls += 1
        return np.array([[1.0, 2.0]])


def resolve(ctx: Any, kind: str, candidates: list[Candidate], features: Any = None, **details: Any) -> Decision:
    return ctx.engine.resolve(DecisionPoint(kind, VIEW.path, details), candidates, VIEW, features)


def entries(ctx: Any) -> list[dict[str, Any]]:
    return ctx.report.build()["decisions"]


def scored(technique: str | None, outcome: str, score: Score) -> CandidateScore:
    return CandidateScore(technique, outcome, score.total, score.model_bits, score.data_bits, score.exception_bits, score.n_rejected, score.n_scored)


# --- 20.1 the mandated tie rules -----------------------------------------------------------------

EQUAL = S(4, 6)


def test_every_tie_rule_of_the_registry_has_its_function() -> None:
    named = {registry.decision_point(kind).tie_rule for kind in registry.decision_point_kinds()} - {None}
    assert named == set(TIE_RULES)
    assert set(JUDGMENT_CLASSES) == {kind for kind in registry.decision_point_kinds() if any(t.startswith("decide.dm_") for t in registry.decision_point(kind).serving)}
    for kind, classes in JUDGMENT_CLASSES.items():
        assert registry.decision_point(kind).fallback(VIEW) in classes


@pytest.mark.parametrize(
    ("kind", "outcomes", "winner"),
    [("record_or_map", ("map", "record"), "record"), ("tuple_or_list", ("tuple", "list"), "list"), ("closed_or_open_enum", ("closed", "open"), "open")],
)
def test_a_judgment_call_tie_goes_to_the_mandated_outcome(make_ctx, all_techniques, kind: str, outcomes: tuple[str, str], winner: str) -> None:
    # The losing outcome has fewer model bits and the earlier order key: the mandated rule comes before both.
    loser = next(outcome for outcome in outcomes if outcome != winner)
    decision = resolve(make_ctx(), kind, [C(loser, score=S(2, 8), order=(0,)), C(winner, score=S(5, 5), order=(1,))])
    assert (decision.method, decision.outcome, decision.confidence) == ("mdl", winner, 0.5)


def test_an_array_pattern_tie_goes_to_the_plain_schema(make_ctx, all_techniques) -> None:
    candidates = [C("grammar", "structure.array_grammar", S(2, 8)), C("plain_array", None, S(5, 5))]
    assert resolve(make_ctx(), "array_pattern", candidates).outcome == "plain_array"


def test_a_string_constraint_tie_goes_to_no_pattern_then_to_fewer_subpatterns(make_ctx, all_techniques) -> None:
    two = C("two", "values.pattern", S(2, 8), node=N({"pattern": "^(?:[0-9]+|[a-z]+)$(?!\\n)"}))
    one = C("one", "values.pattern", S(5, 5), node=N({"pattern": "^(?:[0-9a-z]+)$(?!\\n)"}))
    formatted = C("format", "values.format", S(6, 4), node=N({"format": "date"}))
    assert resolve(make_ctx(), "string_constraint", [two, one, formatted]).outcome == "format"
    assert resolve(make_ctx(), "string_constraint", [two, one]).outcome == "one"
    rule = TIE_RULES["no_pattern_then_fewer_subpatterns"]
    dp = DecisionPoint("string_constraint", VIEW.path)
    assert rule(C("none"), dp) == rule(formatted, dp) < rule(one, dp) < rule(two, dp)


def test_a_bound_tie_goes_to_the_limit_nearest_the_observed_extreme(make_ctx, all_techniques) -> None:
    candidates = [C(0, "values.bounds", S(2, 8)), C(5, "values.bounds", EQUAL), C(5.5, "values.bounds", S(5, 5)), C("omit", None, S(1, 9))]
    assert resolve(make_ctx(), "bound", candidates, extreme=6).outcome == 5.5
    assert resolve(make_ctx(), "bound", candidates[:2] + candidates[3:], extreme=6).outcome == 5
    assert resolve(make_ctx(), "bound", candidates[:1] + candidates[3:], extreme=6).outcome == 0  # omitting is farthest
    assert resolve(make_ctx(), "bound", candidates, extreme=0.1).outcome == 0


def test_an_exception_tie_goes_to_widening(make_ctx, all_techniques) -> None:
    flagging = C("flag", EXC, S(1, 5, 4, 1), rejects=(3,), order=(0,))
    decision = resolve(make_ctx(), "value_exception", [flagging, C("widen", None, S(5, 5), order=(1,))])
    assert (decision.method, decision.outcome, tuple(decision.rejects)) == ("mdl", "widen", ())
    cheaper = C("flag", EXC, S(1, 5, 3.5, 1), rejects=(3,))
    decision = resolve(make_ctx(), "value_exception", [cheaper, C("widen", None, S(5, 5))])
    assert (decision.outcome, tuple(decision.rejects), decision.template.technique) == ("flag", (3,), EXC)


# --- 20.3 the MDL step and its tie chain ---------------------------------------------------------


def test_the_lowest_description_length_wins(make_ctx, all_techniques) -> None:
    ctx = make_ctx()
    decision = resolve(ctx, "variant_grouping", [C("l", LSH, S(5, 10)), C("d", DBSCAN, S(4, 10)), C("h", HDBSCAN, S(9, 9))])
    assert (decision.method, decision.outcome, decision.selected.technique) == ("mdl", "d", DBSCAN)
    assert math.isclose(decision.confidence, 1 / (1 + 2**-1 + 2**-4)) and decision.fallback is None
    assert decision.cutoff == Cutoff(MDL_COMPARISON, scores={"l": 15.0, "d": 14.0, "h": 18.0})


def test_equal_lengths_go_to_fewer_model_bits(make_ctx, all_techniques) -> None:
    assert resolve(make_ctx(), "variant_grouping", [C("l", LSH, S(5, 5)), C("d", DBSCAN, S(4, 6))]).outcome == "d"


def test_then_to_the_registry_priority_of_the_producing_technique(make_ctx, all_techniques) -> None:
    candidates = [C("d", DBSCAN, EQUAL, order=(0,)), C("l", LSH, EQUAL, order=(9,)), C("own", None, EQUAL, order=(0,))]
    assert resolve(make_ctx(), "variant_grouping", candidates).outcome == "l"
    assert resolve(make_ctx(), "variant_grouping", candidates[::2]).outcome == "d"  # the analyzer's own candidate ranks last


def test_then_to_the_candidate_order(make_ctx, all_techniques) -> None:
    candidates = [C("b", LSH, EQUAL, order=(1, "x")), C("c", LSH, EQUAL, order=(0, "y")), C("a", LSH, EQUAL, order=(1, "w"))]
    assert resolve(make_ctx(), "variant_grouping", candidates).outcome == "c"
    assert resolve(make_ctx(), "variant_grouping", [candidates[2], candidates[0]]).outcome == "a"
    same = [C("b", LSH, EQUAL, order=()), C("a", LSH, EQUAL, order=())]
    assert resolve(make_ctx(), "variant_grouping", same).outcome == "a"  # and last by the label


def test_the_result_does_not_depend_on_the_order_candidates_are_given_in(make_ctx, all_techniques) -> None:
    candidates = [C("b", LSH, EQUAL), C("c", DBSCAN, EQUAL), C("a", LSH, S(3, 8)), C("e", HDBSCAN, S(3, 7.5))]
    first, second = make_ctx(), make_ctx()
    assert resolve(first, "variant_grouping", candidates).resolution == resolve(second, "variant_grouping", candidates[::-1]).resolution
    assert entries(first) == entries(second)


def test_a_candidate_without_a_score_is_scored_on_the_view(make_ctx, all_techniques) -> None:
    ctx = make_ctx()
    loose, fitted = N({}), N({"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "string"}}})
    decision = resolve(ctx, "variant_grouping", [C("loose", LSH, node=loose), C("fitted", DBSCAN, node=fitted)])
    expected = {"loose": ctx.scorer.score(loose, VIEW), "fitted": ctx.scorer.score(fitted, VIEW)}
    assert decision.outcome == min(expected, key=lambda name: expected[name].total)
    assert decision.cutoff.scores == {name: score.total for name, score in expected.items()}
    with pytest.raises(DecisionError, match="neither a node nor a score"):
        resolve(ctx, "variant_grouping", [C("l", LSH), C("d", DBSCAN, EQUAL)])


def test_two_candidates_with_one_outcome_are_refused(make_ctx, all_techniques) -> None:
    with pytest.raises(DecisionError, match="the same outcome"):
        resolve(make_ctx(), "variant_grouping", [C("l", LSH, EQUAL), C("l", DBSCAN, EQUAL)])


def test_a_disabled_techniques_candidate_takes_part_in_nothing(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(DBSCAN))
    decision = resolve(ctx, "variant_grouping", [C("l", LSH, S(5, 10)), C("d", DBSCAN, S(1, 1))])
    assert decision.outcome == "l" and decision.confidence == 1.0
    assert decision.resolution.candidates == (scored(LSH, "l", S(5, 10)),) and [c["outcome"] for c in entries(ctx)[0]["candidates"]] == ["l"]


def test_an_always_mdl_kind_compares_in_bits_while_mdl_selection_is_off(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF))
    decision = resolve(ctx, "bound", [C(0, "values.bounds", S(2, 9)), C(5, "values.bounds", S(3, 7)), C("omit", None, S(1, 12))], extreme=6)
    assert (decision.method, decision.outcome, decision.fallback, decision.template.technique) == ("mdl", 5, None, "values.bounds")
    assert decision.resolution.selected == "5" and set(decision.cutoff.scores) == {"0", "5", "omit"}
    for kind in ("string_constraint", "closed_or_open_enum", "bound", "discriminator", "exclusion_rule", "shared_definition", "array_pattern"):
        assert registry.decision_point(kind).always_mdl
    assert sum(registry.decision_point(kind).always_mdl for kind in registry.decision_point_kinds()) == 7  # noqa: PLR2004
    assert [kind for kind in registry.decision_point_kinds() if registry.decision_point(kind).cutoff_selects] == ["exclusion_rule"]


# --- 20.3 the priority step ----------------------------------------------------------------------


def test_with_mdl_off_the_first_technique_in_priority_order_selects(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF))
    criterion = Cutoff("BIC", scores={"k=1": 40.0, "k=2": 31.5})
    candidates = [C("d", DBSCAN, S(1, 1)), C("l2", LSH, S(2, 2), order=(2,)), C("l1", LSH, S(9, 9), order=(1,), cutoff=criterion)]
    decision = resolve(ctx, "variant_grouping", candidates)
    assert (decision.method, decision.outcome, decision.confidence, decision.cutoff) == ("priority", "l1", None, criterion)
    assert decision.fallback == FallbackInfo(MDL, "disabled") and decision.template.technique == LSH
    assert decision.resolution.candidates == (CandidateScore(LSH, "l1"), CandidateScore(LSH, "l2"), CandidateScore(DBSCAN, "d"))


def test_a_priority_selection_of_the_only_candidate_is_not_a_fallback_of_mdl(make_ctx, all_techniques) -> None:
    decision = resolve(make_ctx(off(*MDL_OFF)), "variant_grouping", [C("d", DBSCAN)])
    assert (decision.method, decision.outcome, decision.fallback, decision.cutoff) == ("priority", "d", None, None)
    dropped = resolve(make_ctx(off(*MDL_OFF, LSH)), "variant_grouping", [C("d", DBSCAN), C("l", LSH)])
    assert (dropped.outcome, dropped.fallback, dropped.resolution.candidates) == ("d", None, (CandidateScore(DBSCAN, "d"),))


# --- 20.3 the Fallback_Behavior ------------------------------------------------------------------


def test_with_every_serving_technique_off_the_fallback_behavior_applies(make_ctx, all_techniques) -> None:
    serving = registry.decision_point("variant_grouping").serving
    ctx = make_ctx(off(*MDL_OFF, *serving))
    decision = resolve(ctx, "variant_grouping", [C("l", LSH, S(1, 1)), C("d", DBSCAN, S(1, 1))])
    assert (decision.method, decision.outcome, decision.selected, decision.confidence, decision.cutoff) == ("fallback", "one_variant", None, None, None)
    assert decision.fallback == FallbackInfo(LSH, "disabled") and decision.template.technique == "fallback:variant_grouping"
    assert decision.resolution == Resolution("fallback", "one_variant", (CandidateScore(None, "one_variant"),))


def test_the_default_registry_resolves_an_unbuilt_kind_by_its_fallback(make_ctx) -> None:
    decision = resolve(make_ctx(), "version_split", [C("g", "robust.change_point", S(1, 1))])
    assert (decision.method, decision.fallback) == ("fallback", FallbackInfo("robust.change_point", "disabled"))
    assert decision.outcome == "single_schema"


def test_no_candidate_means_the_fallback_behavior(make_ctx, all_techniques) -> None:
    decision = resolve(make_ctx(), "bound", [])
    assert (decision.method, decision.outcome, decision.fallback, decision.template.technique) == ("fallback", "omit", None, "fallback:bound")


def test_a_fallback_that_is_one_of_the_candidates_selects_it(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF, "decide.dm_record_map"))
    record = C("record", node=N({"type": "object"}))
    decision = resolve(ctx, "record_or_map", [C("map"), record])
    assert (decision.method, decision.outcome, decision.selected) == ("fallback", "record", record)
    assert decision.fallback == FallbackInfo("decide.dm_record_map", "disabled")
    assert decision.resolution.candidates == (CandidateScore(None, "map"), CandidateScore(None, "record"))


# --- 20.4 the Decision_Model step ----------------------------------------------------------------

PAIR = [C("record", score=S(5, 10)), C("map", score=S(4, 6))]


def test_the_higher_probability_wins_with_the_synthetic_model(make_ctx, all_techniques) -> None:
    model, features = Model(0.3, 0.7), Features()
    ctx = make_ctx(models={"dm.record_or_map.synthetic": model})
    decision = resolve(ctx, "record_or_map", [C("record"), C("map")], features)
    assert (decision.method, decision.outcome, decision.confidence) == ("decision_model", "map", 0.7)
    assert features.calls == 1 and [x.tolist() for x in model.asked] == [[[1.0, 2.0]]]
    assert decision.cutoff == Cutoff(DECISION_MODEL_COMPARISON, scores={"record": 0.3, "map": 0.7})
    assert decision.resolution.candidates == (CandidateScore(None, "record", 0.3), CandidateScore(None, "map", 0.7))
    # Weak supervision is on and the bundle holds no such model: the synthetic one is the Fallback_Behavior of `judgment_model`.
    assert decision.fallback == FallbackInfo(WEAK, "missing-model") and decision.template.technique == "decide.dm_record_map"
    assert decision.details == {"decision_model": "dm.record_or_map.synthetic", "judgment_model": "synthetic"}


def test_the_weakly_supervised_model_is_preferred_while_its_technique_is_on(make_ctx, all_techniques) -> None:
    models = {"dm.tuple_or_list.synthetic": Model(0.8, 0.2), "dm.tuple_or_list.weak": Model(0.1, 0.9)}
    decision = resolve(make_ctx(models=models), "tuple_or_list", [C("tuple"), C("list")], Features())
    assert (decision.outcome, decision.confidence, decision.fallback) == ("list", 0.9, None)
    assert decision.details == {"decision_model": "dm.tuple_or_list.weak", "judgment_model": "weak"}
    assert not models["dm.tuple_or_list.synthetic"].asked
    without = resolve(make_ctx(off(WEAK), models=models), "tuple_or_list", [C("tuple"), C("list")], Features())
    assert (without.outcome, without.confidence, without.fallback) == ("tuple", 0.8, FallbackInfo(WEAK, "disabled"))
    assert without.details["decision_model"] == "dm.tuple_or_list.synthetic"


def test_equal_probabilities_are_broken_in_bits_whatever_the_state_of_mdl(make_ctx, all_techniques) -> None:
    for config in (None, off(*MDL_OFF)):
        ctx = make_ctx(config, models={"dm.record_or_map.synthetic": Model(0.5, 0.5)})
        decision = resolve(ctx, "record_or_map", PAIR, Features())
        assert (decision.method, decision.outcome) == ("mdl", "map") and math.isclose(decision.confidence, 1 / (1 + 2**-5))
        assert decision.cutoff == Cutoff(MDL_COMPARISON, scores={"record": 15.0, "map": 10.0})
        assert decision.fallback == FallbackInfo(WEAK, "missing-model") and decision.template.technique == "decide.dm_record_map"
        assert decision.details["probabilities"] == {"record": 0.5, "map": 0.5} and decision.details["decision_model"] == "dm.record_or_map.synthetic"
    tied = [C("record", score=S(4, 6)), C("map", score=S(4, 6))]
    assert resolve(make_ctx(models={"dm.record_or_map.synthetic": Model(0.5, 0.5)}), "record_or_map", tied, Features()).outcome == "record"


def test_the_model_step_takes_one_candidate_per_class_and_the_features(make_ctx, all_techniques) -> None:
    ctx = make_ctx(models={"dm.record_or_map.synthetic": Model(0.3, 0.7)})
    for candidates in ([C("record")], [C("record"), C("map"), C("hybrid")], [C("record"), C("list")]):
        with pytest.raises(DecisionError, match="one candidate per class"):
            resolve(ctx, "record_or_map", candidates, Features())
    with pytest.raises(DecisionError, match="needs the features"):
        resolve(ctx, "record_or_map", [C("record"), C("map")])
    assert entries(ctx) == []


def test_a_disabled_model_technique_falls_through_without_a_substitution(make_ctx, all_techniques) -> None:
    features = Features()
    ctx = make_ctx(off("decide.dm_record_map"), models={"dm.record_or_map.synthetic": Model(0.99, 0.01)})
    decision = resolve(ctx, "record_or_map", PAIR, features)
    assert (decision.method, decision.outcome, decision.template.technique) == ("mdl", "map", MDL)
    assert decision.fallback == FallbackInfo("decide.dm_record_map", "disabled")
    assert features.calls == 0 and ctx.report.build()["substitutions"] == []


def test_a_missing_model_falls_through_with_one_substitution(make_ctx, all_techniques) -> None:
    ctx = make_ctx()
    decisions = [resolve(ctx, "record_or_map", PAIR, Features()) for _ in range(2)]
    assert all((d.method, d.outcome, d.fallback) == ("mdl", "map", FallbackInfo("decide.dm_record_map", "missing-model")) for d in decisions)
    assert [(e["name"], e["technique"], e["reason"]) for e in ctx.report.build()["substitutions"]] == [("dm.record_or_map.synthetic", "decide.dm_record_map", "missing")]
    alone = make_ctx(off(*MDL_OFF))
    decision = resolve(alone, "record_or_map", PAIR, Features())
    assert (decision.method, decision.outcome, decision.fallback) == ("fallback", "record", FallbackInfo("decide.dm_record_map", "missing-model"))
    assert decision.template.technique == "fallback:record_or_map" and len(alone.report.build()["substitutions"]) == 1


def test_the_default_registry_resolves_a_judgment_call_in_bits(make_ctx) -> None:
    decision = resolve(make_ctx(), "closed_or_open_record", [C("closed", score=S(3, 3)), C("open", score=S(2, 9))])
    assert (decision.method, decision.outcome, decision.fallback) == ("mdl", "closed", FallbackInfo("decide.dm_closed_record", "missing-model"))


# --- 20.5 what is recorded -----------------------------------------------------------------------


def test_an_mdl_resolution_is_recorded_field_by_field(make_ctx, all_techniques) -> None:
    ctx = make_ctx()
    low, high = S(4, 9, 1, 2), S(5, 10)
    decision = resolve(ctx, "variant_grouping", [C("l", LSH, high), C("d", DBSCAN, low)], groups=2)
    confidence = mdl_posterior([15.0, 14.0], 1)
    assert decision.resolution == Resolution("mdl", "d", (scored(LSH, "l", high), scored(DBSCAN, "d", low)))
    assert entries(ctx) == [
        {
            "kind": "variant_grouping", "path": "$", "method": "mdl", "selected": "d",
            "candidates": [
                {"technique": LSH, "outcome": "l", "score": 15.0, "model_bits": 5, "data_bits": 10, "exception_bits": 0.0, "n_rejected": 0, "n_scored": 4},
                {"technique": DBSCAN, "outcome": "d", "score": 14.0, "model_bits": 4, "data_bits": 10, "exception_bits": 1, "n_rejected": 2, "n_scored": 4},
            ],
            "cutoff": {"source": "MDL comparison", "scores": {"d": 14.0, "l": 15.0}},
            "details": {"groups": 2, "confidence": confidence},
        }
    ]  # fmt: skip
    record = decision.template.record(Support(3, 4), details={"keys": ["a"]})
    assert record == ProvenanceRecord(DBSCAN, Support(3, 4), confidence, None, decision.resolution, decision.cutoff, None, (), {"keys": ["a"]})
    assert from_json(to_json(record)) == record


def test_a_decision_model_resolution_is_recorded_field_by_field(make_ctx, all_techniques) -> None:
    ctx = make_ctx(models={"dm.closed_or_open_record.weak": Model(0.75, 0.25)})
    decision = resolve(ctx, "closed_or_open_record", [C("closed"), C("open")], Features())
    assert entries(ctx) == [
        {
            "kind": "closed_or_open_record", "path": "$", "method": "decision_model", "selected": "closed",
            "candidates": [{"outcome": "closed", "score": 0.75}, {"outcome": "open", "score": 0.25}],
            "cutoff": {"source": "Decision_Model comparison", "scores": {"closed": 0.75, "open": 0.25}},
            "details": {"decision_model": "dm.closed_or_open_record.weak", "judgment_model": "weak", "confidence": 0.75},
        }
    ]  # fmt: skip
    record = decision.template.record(Support(4, 4))
    assert (record.technique, record.confidence, record.fallback, record.cutoff) == ("decide.dm_closed_record", 0.75, None, decision.cutoff)
    assert from_json(to_json(record)) == record


def test_a_priority_resolution_is_recorded_field_by_field(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF))
    decision = resolve(ctx, "variant_grouping", [C("d", DBSCAN), C("l", LSH)])
    assert entries(ctx) == [
        {
            "kind": "variant_grouping", "path": "$", "method": "priority", "selected": "l",
            "candidates": [{"technique": LSH, "outcome": "l"}, {"technique": DBSCAN, "outcome": "d"}],
            "details": {"fallback": {"technique": MDL, "reason": "disabled"}},
        }
    ]  # fmt: skip
    record = decision.template.record(Support(3, 4))
    assert (record.technique, record.confidence, record.cutoff) == (LSH, laplace(3, 4), None)
    assert record.fallback == FallbackInfo(MDL, "disabled") and from_json(to_json(record)) == record


def test_a_fallback_resolution_is_recorded_field_by_field(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off("values.bounds"))
    decision = resolve(ctx, "bound", [C(3, "values.bounds", S(1, 1)), C("omit", None, S(2, 2))], extreme=3)
    assert entries(ctx) == [
        {
            "kind": "bound", "path": "$", "method": "mdl", "selected": "omit",
            "candidates": [{"outcome": "omit", "score": 4.0, "model_bits": 2, "data_bits": 2, "exception_bits": 0.0, "n_rejected": 0, "n_scored": 4}],
            "cutoff": {"source": "MDL comparison", "scores": {"omit": 4.0}},
            "details": {"extreme": 3, "confidence": 1.0},
        }
    ]  # fmt: skip
    assert decision.template.technique == MDL  # the analyzer's own candidate, selected in bits
    ctx = make_ctx(off("values.bounds"))
    decision = resolve(ctx, "bound", [C(3, "values.bounds", S(1, 1))], extreme=3)
    assert entries(ctx) == [
        {
            "kind": "bound", "path": "$", "method": "fallback", "selected": "omit", "candidates": [{"outcome": "omit"}],
            "details": {"extreme": 3, "fallback": {"technique": "values.bounds", "reason": "disabled"}},
        }
    ]  # fmt: skip
    record = decision.template.record(Support(2, 2))
    assert (record.technique, record.confidence, record.cutoff) == ("fallback:bound", laplace(2, 2), None)
    assert record.fallback == FallbackInfo("values.bounds", "disabled") and from_json(to_json(record)) == record


def test_the_posterior_does_not_underflow() -> None:
    assert mdl_posterior([1e6, 1e6 + 1], 0) == pytest.approx(2 / 3) and mdl_posterior([5000.0, 9000.0], 1) == 0.0
    assert mdl_posterior([3.0], 0) == 1.0 and math.fsum(mdl_posterior([7.0, 8.5, 12.0], i) for i in range(3)) == pytest.approx(1.0)


# --- 20.6 withheld candidates --------------------------------------------------------------------

FACTS = {"documents": 3, "single_document_values": ["x"]}


def test_a_withheld_judgment_candidate_skips_the_model_step(make_ctx, all_techniques) -> None:
    features = Features()
    ctx = make_ctx(models={"dm.closed_or_open_enum.synthetic": Model(0.99, 0.01)})
    decision = resolve(ctx, "closed_or_open_enum", [C("closed", score=S(1, 1), withheld=FACTS), C("open", score=S(5, 5))], features)
    assert (decision.method, decision.outcome, decision.confidence, decision.fallback) == ("mdl", "open", 1.0, None)
    assert features.calls == 0 and decision.resolution.candidates == (scored(None, "open", S(5, 5)),)
    assert decision.details["withheld"] == [{"outcome": "closed", "facts": FACTS}]
    assert entries(ctx)[0]["details"]["withheld"] == [{"outcome": "closed", "facts": FACTS}]


def test_a_withheld_candidate_leaves_the_fallback_behavior_when_no_mdl_step_runs(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF), models={"dm.closed_or_open_record.synthetic": Model(0.99, 0.01)})
    keys = {"documents": 2, "single_document_keys": ["z"]}
    opened = C("open")
    decision = resolve(ctx, "closed_or_open_record", [C("closed", withheld=keys), opened], Features())
    assert (decision.method, decision.outcome, decision.selected) == ("fallback", "open", opened)
    assert decision.fallback == FallbackInfo("decide.dm_closed_record", "withheld")
    assert decision.template.technique == "fallback:closed_or_open_record"
    assert entries(ctx)[0]["details"] == {"withheld": [{"outcome": "closed", "facts": keys}], "fallback": {"technique": "decide.dm_closed_record", "reason": "withheld"}}


def test_withheld_candidates_are_listed_in_canonical_order_with_their_technique(make_ctx, all_techniques) -> None:
    facts = {"documents": 4, "leave_one_out_value": 12}
    candidates = [C(7, "values.bounds", S(1, 1), withheld=facts), C(3, "values.bounds", S(1, 1), withheld=facts), C(0, "values.bounds", S(4, 4)), C("omit", None, S(4, 5))]
    for given in (candidates, candidates[::-1]):
        decision = resolve(make_ctx(), "bound", given, extreme=3)
        assert decision.outcome == 0 and set(decision.cutoff.scores) == {"0", "omit"}
        assert decision.details["withheld"] == [{"outcome": label, "technique": "values.bounds", "facts": facts} for label in ("3", "7")]


# --- 20.7 exception-bearing candidates -----------------------------------------------------------


def test_exception_bearing_candidates_are_dropped_while_the_technique_is_off(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(EXC))
    flagging = C("flag", EXC, S(0, 0, 1, 1), rejects=(3,))
    decision = resolve(ctx, "value_exception", [flagging, C("widen", None, S(5, 5))])
    assert (decision.outcome, tuple(decision.rejects), decision.confidence) == ("widen", (), 1.0) and "flag" not in str(entries(ctx))
    grouping = resolve(make_ctx(off(EXC)), "variant_grouping", [C("l", LSH, S(5, 5)), C("d", DBSCAN, S(0, 0, 1, 1), rejects=(1,))])
    assert grouping.outcome == "l" and grouping.resolution.candidates == (scored(LSH, "l", S(5, 5)),)


def test_an_exception_bearing_candidate_replaces_a_model_winner_only_when_cheaper(make_ctx, all_techniques) -> None:
    models = {"dm.record_or_map.synthetic": Model(0.8, 0.2)}
    wide, other = C("record", score=S(5, 10)), C("map", score=S(1, 1))
    cheap = C("record but two", EXC, S(4, 3, 2, 2), rejects=np.array([2, 3]))
    dear = C("record but one", EXC, S(4, 9, 1.5, 1), rejects=(3,))
    ctx = make_ctx(models=models)
    decision = resolve(ctx, "record_or_map", [wide, other, cheap, dear], Features())
    assert (decision.method, decision.outcome, list(decision.rejects)) == ("mdl", "record but two", [2, 3])
    assert decision.resolution.candidates == (scored(None, "record", S(5, 10)), scored(EXC, "record but one", S(4, 9, 1.5, 1)), scored(EXC, "record but two", S(4, 3, 2, 2)))
    assert math.isclose(decision.confidence, 1 / (1 + 2**-6 + 2**-5.5))
    assert decision.cutoff == Cutoff(MDL_COMPARISON, scores={"record": 15.0, "record but one": 14.5, "record but two": 9.0})
    assert decision.fallback == FallbackInfo(WEAK, "missing-model") and decision.template.technique == EXC
    assert decision.details["decision_model"] == "dm.record_or_map.synthetic"
    # The class the model rejected is not in the comparison, however short it is.
    assert "map" not in decision.cutoff.scores


def test_a_widening_model_winner_survives_a_tie_and_the_lengths_are_kept(make_ctx, all_techniques) -> None:
    ctx = make_ctx(models={"dm.record_or_map.synthetic": Model(0.8, 0.2)})
    tied = C("record but one", EXC, S(4, 9, 2, 1), rejects=(3,))
    decision = resolve(ctx, "record_or_map", [C("record", score=S(5, 10)), C("map", score=S(1, 1)), tied], Features())
    assert (decision.method, decision.outcome, decision.confidence, tuple(decision.rejects)) == ("decision_model", "record", 0.8, ())
    assert decision.cutoff.source == DECISION_MODEL_COMPARISON
    assert decision.details["exception_check"] == {"record": 15.0, "record but one": 15.0}
    assert entries(ctx)[0]["details"]["exception_check"] == {"record": 15.0, "record but one": 15.0}


def test_the_winner_of_a_probability_tie_meets_the_exception_bearing_candidates(make_ctx, all_techniques) -> None:
    models = {"dm.record_or_map.synthetic": Model(0.5, 0.5)}
    cheap = C("map but one", EXC, S(1, 1, 1, 1), rejects=(3,))
    decision = resolve(make_ctx(models=models), "record_or_map", [*PAIR, cheap], Features())
    assert (decision.method, decision.outcome, tuple(decision.rejects)) == ("mdl", "map but one", (3,))
    assert decision.cutoff.scores == {"map": 10.0, "map but one": 3.0} and decision.details["probabilities"] == {"record": 0.5, "map": 0.5}
    dear = C("map but one", EXC, S(1, 8, 1, 1), rejects=(3,))
    kept = resolve(make_ctx(models=models), "record_or_map", [*PAIR, dear], Features())
    assert (kept.method, kept.outcome) == ("mdl", "map") and kept.cutoff.scores == {"record": 15.0, "map": 10.0}
    assert kept.details["exception_check"] == {"map": 10.0, "map but one": 10.0}


def test_an_exception_bearing_candidate_replaces_a_priority_winner_only_when_cheaper(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF))
    candidates = [C("l", LSH, S(5, 10)), C("d", DBSCAN, S(1, 1)), C("l but one", LSH, S(5, 4, 2, 1), rejects=(0,))]
    decision = resolve(ctx, "variant_grouping", candidates)
    assert (decision.method, decision.outcome, tuple(decision.rejects)) == ("mdl", "l but one", (0,))
    assert decision.fallback == FallbackInfo(MDL, "disabled") and set(decision.cutoff.scores) == {"l", "l but one"}
    kept = resolve(make_ctx(off(*MDL_OFF)), "variant_grouping", [candidates[0], candidates[1], C("l but one", LSH, S(5, 9, 2, 1), rejects=(0,))])
    assert (kept.method, kept.outcome, kept.confidence) == ("priority", "l", None)
    assert kept.details["exception_check"] == {"l": 15.0, "l but one": 16.0}


def test_exception_encoding_does_not_depend_on_mdl_selection(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF))
    widen = C("widen", None, S(5, 5))
    flagged = resolve(ctx, "value_exception", [C("flag", EXC, S(1, 5, 3, 1), rejects=(3,)), widen])
    assert (flagged.method, flagged.outcome, tuple(flagged.rejects)) == ("mdl", "flag", (3,))
    kept = resolve(ctx, "value_exception", [C("flag", EXC, S(1, 5, 4, 1), rejects=(3,)), widen])
    assert (kept.method, kept.outcome, kept.template.technique) == ("priority", "widen", EXC)
    assert kept.details["exception_check"] == {"widen": 10.0, "flag": 10.0}


def test_the_fallback_step_runs_no_exception_check(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off(*MDL_OFF, "decide.dm_record_map"))
    own = C("record but one", None, S(0, 0, 1, 1), rejects=(3,))
    decision = resolve(ctx, "record_or_map", [C("record", score=S(5, 10)), C("map", score=S(1, 1)), own], Features())
    assert (decision.method, decision.outcome, tuple(decision.rejects)) == ("fallback", "record", ())
    assert "exception_check" not in decision.details
