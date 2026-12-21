"""Co_Occurrence_Rules: mining, the Support filter, selection, reduction and emission (tasks 23.3, 23.5 and 23.6)."""

from __future__ import annotations

import itertools
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import render
from jsinfer.core.provenance import Cutoff, FallbackInfo, ProvenanceRecord, Support, laplace
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.engine import DecisionPoint
from jsinfer.deps.cooccurrence import (
    KIND,
    MIN_CONFIDENCE,
    MIN_SUPPORT,
    RuleScores,
    add_dependencies,
    cooccurrence,
    derives,
    given_entries,
    mine,
    reduce_rules,
)
from jsinfer.deps.presence import presence
from jsinfer.structure.nodes import Built
from tests.conftest import write_bundle

CHAIN = [("a", "b"), ("a", "c"), ("b", "c")]
_numbers = itertools.count()


def held_by(*key_sets: str) -> list[Any]:
    """One object per string, holding its letters as keys."""
    return [{key: 1 for key in keys} for keys in key_sets]


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


NO_MDL = ("decide.mdl", "structure.hybrid_record_map")  # with the Technique that requires it


@pytest.fixture
def ctx_of(make_ctx, tmp_path: Path):  # noqa: ANN001, ANN201
    def build(*without: str, support: Any = 1, confidence: Any = 0.5) -> Any:
        values = {name: {"value": value} for name, value in ((MIN_SUPPORT, support), (MIN_CONFIDENCE, confidence)) if value is not None}
        return make_ctx(off(*without), bundle=write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds=values))

    return build


def pairs(rules: list[Any]) -> list[tuple[str, str]]:
    return [rule.pair for rule in rules]


def mined(documents: list[Any]) -> list[tuple[str, str]]:
    return mine(presence(view(documents)))


# --- mining and the Support filter ---------------------------------------------------------------


def test_a_chain_gives_its_rules_and_the_one_it_implies() -> None:
    assert mined(held_by("abc", "bc", "c", "")) == CHAIN


def test_a_symmetric_pair_gives_both_rules() -> None:
    assert mined(held_by("ab", "ab", "")) == [("a", "b"), ("b", "a")]


def test_a_required_consequent_gives_no_candidate() -> None:
    assert mined(held_by("ar", "r", "br")) == []
    assert mined([]) == [] and mined(held_by("a", "")) == []


def test_candidates_below_the_support_threshold_are_dropped_and_reported(ctx_of) -> None:
    documents = held_by("abc", "bc", "bc", "c", "")
    ctx, objects = ctx_of(*NO_MDL, support=2), view(documents)
    assert pairs(cooccurrence(objects, presence(objects, 3), (), ctx)) == [("b", "c")]
    report = ctx.report.build()
    assert [entry["candidate"] for entry in report["rejected"]] == [{"variant": 3, "antecedent": "a", "consequent": name} for name in "bc"]
    for entry in report["rejected"]:
        assert entry["kind"] == KIND and entry["path"] == render(objects.path)
        assert entry["details"] == {"support_count": 1, "threshold": 2}
    # Neither was evaluated.
    assert [entry["details"]["antecedent"] for entry in report["decisions"]] == ["b"]


@pytest.mark.parametrize("without", [(), NO_MDL])
@pytest.mark.parametrize("missing", ["support", "confidence"])
def test_a_bundle_without_one_of_the_thresholds_gives_no_rules(ctx_of, without: tuple[str, ...], missing: str) -> None:
    ctx, objects = ctx_of(*without, **{missing: None}), view(held_by("abc", "bc", "c", ""))
    assert cooccurrence(objects, presence(objects), (), ctx) == []
    report = ctx.report.build()
    (substitution,) = report["substitutions"]
    assert substitution["name"] == f"cooccur.min_{missing}" and substitution["technique"] == "rules.cooccurrence"
    assert report["decisions"] == [] and report["rejected"] == [] and report["thresholds"] == []


def test_a_disabled_technique_leaves_the_required_list(ctx_of) -> None:
    ctx, objects = ctx_of("rules.cooccurrence"), view(held_by("rab", "rab", "r"))
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, objects, ctx)
    assert built.node.kw == {"type": ["object"], "required": ["r"]}
    assert ctx.report.build()["decisions"] == [] and ctx.report.build()["substitutions"] == []


# --- selection -----------------------------------------------------------------------------------


def test_under_mdl_a_rule_is_selected_when_it_pays_for_itself(ctx_of) -> None:
    few, many = view(held_by("ab", "b", "")), view(held_by(*["ab"] * 40, *["b"] * 20, *[""] * 20))
    ctx = ctx_of()
    assert cooccurrence(few, presence(few), (), ctx) == []
    (rejected,) = ctx.report.build()["decisions"]
    assert rejected["method"] == "mdl" and rejected["selected"] == "none"

    ctx = ctx_of()
    (rule,) = cooccurrence(many, presence(many), (), ctx)
    assert rule.pair == ("a", "b") and rule.support == 40
    (entry,) = ctx.report.build()["decisions"]
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    assert scores["rule"] < scores["none"] and entry["cutoff"]["source"] == "MDL comparison"
    assert rule.confidence == entry["details"]["confidence"] > 0.5
    # The Confidence threshold is checked, not read, while MDL selects.
    assert [read["name"] for read in ctx.report.build()["thresholds"]] == [MIN_SUPPORT]


@pytest.mark.parametrize("groups", [(), (("c", "d"),), (("a", "d"),)])
def test_the_exchanged_score_is_the_full_score(ctx_of, groups: tuple[tuple[str, ...], ...]) -> None:
    ctx, objects = ctx_of(), view(held_by("rabcd", "rabcd", "rb", "r", "r", *(["rcd"] if groups != (("a", "d"),) else [])))
    held = presence(objects)
    scores = RuleScores(objects, held, given_entries(groups), ctx)
    for pair in mine(held):
        node, score = scores.with_rule(*pair)
        full = ctx.scorer.score(node, objects)
        assert score.model_bits == pytest.approx(full.model_bits, abs=1e-9) and score.data_bits == pytest.approx(full.data_bits, abs=1e-9)
        assert (score.n_rejected, score.exception_bits) == (0, full.exception_bits) and full.n_rejected == 0


def test_without_mdl_the_confidence_threshold_selects(ctx_of) -> None:
    documents = held_by("abcd", "bcd", "bcd", "bcd", "")  # a on 1 object: 2/3; b, c and d on 4: 5/6
    objects = view(documents)
    ctx = ctx_of(*NO_MDL, confidence=0.8)
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, objects, ctx)
    assert built.node.kw["dependentRequired"] == {"b": ["c"], "c": ["d"], "d": ["b"]}
    record = built.records[ConstraintId(built.node.nid, "dependentRequired", "b")]
    assert record.technique == "rules.cooccurrence" and record.cutoff == Cutoff(MIN_CONFIDENCE, value=0.8)
    assert record.confidence == laplace(4, 4) == 5 / 6 and record.support == Support(5, 5)
    assert record.resolution.method == "priority" and record.fallback == FallbackInfo("decide.mdl", "disabled")
    assert record.details["support_count"] == 4 and [rule["consequent"] for rule in record.details["rules"]] == ["c"]
    decisions = ctx.report.build()["decisions"]
    refused = [entry for entry in decisions if entry["details"]["antecedent"] == "a"]
    assert len(refused) == 3 and all(entry["selected"] == "none" for entry in refused)
    assert all(entry["details"]["threshold"] == {"name": MIN_CONFIDENCE, "value": 0.8} for entry in decisions)
    assert [read["name"] for read in ctx.report.build()["thresholds"]] == [MIN_CONFIDENCE, MIN_SUPPORT]
    # At the threshold exactly the rule is selected.
    assert len(cooccurrence(objects, presence(objects), (), ctx_of(*NO_MDL, confidence=2 / 3))) == 4


# --- the rules to write --------------------------------------------------------------------------


def test_an_implied_rule_of_a_chain_is_dropped() -> None:
    assert reduce_rules(CHAIN) == [("a", "b"), ("b", "c")]
    assert reduce_rules([]) == []


@pytest.mark.parametrize("selected", [
    [("a", "b"), ("b", "c"), ("c", "a")], [("a", "c"), ("c", "b"), ("b", "a")], list(itertools.permutations("abc", 2)),
    [("a", "b"), ("b", "a"), ("b", "c"), ("c", "b")],
])  # fmt: skip
def test_a_cycle_in_any_form_gives_the_code_point_cycle(selected: list[tuple[str, str]]) -> None:
    assert reduce_rules(selected) == reduce_rules(reversed(selected)) == [("a", "b"), ("b", "c"), ("c", "a")]


def test_two_joined_cycles_are_joined_by_one_rule_between_their_smallest_fields() -> None:
    first, second = list(itertools.permutations("bdx", 2)), list(itertools.permutations("ac", 2))
    joined = [*first, *second, ("x", "c"), ("d", "a"), ("d", "c")]
    assert reduce_rules(joined) == [("a", "c"), ("b", "a"), ("b", "d"), ("c", "a"), ("d", "x"), ("x", "b")]


def test_a_rule_implied_by_required_or_a_field_group_is_not_written() -> None:
    assert reduce_rules([("a", "r"), ("a", "b")], required=["r"]) == [("a", "b")]
    assert reduce_rules([("a", "b"), ("b", "a")], given={"a": ["b"], "b": ["a"]}) == []
    # The group a, b is given: c joins it by one rule each way.
    assert reduce_rules(itertools.permutations("abc", 2), given=given_entries([("a", "b")])) == [("b", "c"), ("c", "a")]
    # Two given groups inside one cycle: one rule each way joins them, not the two the cycle passes through.
    rules = reduce_rules(itertools.permutations("abcd", 2), given=given_entries([("a", "c"), ("b", "d")]))
    assert len(rules) == 2
    given = [(a, b) for a, needed in given_entries([("a", "c"), ("b", "d")]).items() for b in needed]
    assert all(derives([*rules, *given], (), pair) for pair in itertools.permutations("abcd", 2))


def test_given_groups_reach_the_emitted_rules_and_are_not_returned(ctx_of) -> None:
    objects = view(held_by("abc", "abc", "c", ""))
    rules = cooccurrence(objects, presence(objects), [("a", "b")], ctx_of(*NO_MDL))
    assert pairs(rules) == [("a", "c")]


def test_the_input_order_does_not_change_the_output(ctx_of) -> None:
    documents = [{"a": 1, "b": 2, "c": 3}, {"b": 1, "c": 1}, {"c": 1}, {}, {"a": 1, "b": 1, "c": 1, "d": 1}]
    results = []
    for order in itertools.permutations(documents):
        built = Built(SchemaNode(kw={"type": ["object"]}))
        add_dependencies(built, built.node, view([dict(reversed(value.items())) for value in order]), ctx_of(*NO_MDL))
        results.append((built.node.kw, [(constraint.keyword, constraint.item, record) for constraint, record in built.records.items()]))
    assert all(result == results[0] for result in results)
    assert results[0][0]["dependentRequired"] == {"a": ["b"], "b": ["c"], "d": ["a"]}


def test_rules_with_one_antecedent_share_an_entry_and_join_a_field_groups_entry(ctx_of) -> None:
    ctx, objects = ctx_of(*NO_MDL), view(held_by("xbc", "xbc", "b", "c", ""))
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, objects, ctx)
    assert built.node.kw["dependentRequired"] == {"x": ["b", "c"]}
    record = built.records[ConstraintId(built.node.nid, "dependentRequired", "x")]
    assert [rule["consequent"] for rule in record.details["rules"]] == ["b", "c"]

    # A Field_Group x, y has put its clique in the node already.
    objects = view(held_by("xyb", "xyb", "b", ""))
    ctx = ctx_of(*NO_MDL)
    built = Built(SchemaNode(kw={"type": ["object"], "dependentRequired": {"x": ["y"], "y": ["x"]}}))
    template = ctx.engine.resolve(DecisionPoint("field_groups", objects.path), [], objects).template
    group: ProvenanceRecord = template.record(Support(4, 4), details={"group": ["x", "y"]})
    for name in "xy":
        built.record(built.node, "dependentRequired", group, item=name)
    add_dependencies(built, built.node, objects, ctx, groups=[("x", "y")])
    assert built.node.kw["dependentRequired"] == {"x": ["b", "y"], "y": ["x"]}
    merged = built.records[ConstraintId(built.node.nid, "dependentRequired", "x")]
    assert merged.technique == group.technique and merged.details["group"] == ["x", "y"]
    assert merged.details["cooccurrence"]["rules"][0]["consequent"] == "b"
    assert built.records[ConstraintId(built.node.nid, "dependentRequired", "y")] == group
