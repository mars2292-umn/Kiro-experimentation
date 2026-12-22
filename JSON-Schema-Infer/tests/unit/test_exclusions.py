"""Exclusion_Rules: the candidates, the Confidence, the enforcement test, selection and the two forms (tasks 45.1, 45.2, 45.4 and 45.5)."""

from __future__ import annotations

import dataclasses
import itertools
import json
import math
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import KIND_SPECIFIC_CONFIDENCE, has_default_confidence
from jsinfer.core.schema_model import SchemaNode, node_from_document, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.deps import exclusions as module
from jsinfer.deps.exclusions import (
    ENFORCED,
    KERNEL_REFUSES,
    KIND,
    MIN_CONFIDENCE,
    TECHNIQUE,
    Rule,
    branch_form_allowed,
    confidence,
    emit_exclusions,
    exclusion_branches,
    exclusions,
    expected_copresence,
    maximal_cliques,
    members_of,
    mine,
    never_together,
    not_form,
    rewrite_as_not,
)
from jsinfer.deps.presence import presence
from jsinfer.deps.tagged_unions import DependencyMiner
from jsinfer.learn.fitting import OBJECTIVES, ThresholdRecord, declared_exclusions, exclusion_rule_f1, fit_threshold
from jsinfer.pipeline.infer import ValueSource, run_pipeline
from jsinfer.structure.nodes import Built
from tests.conftest import write_bundle
from tests.strategies import MDL_OFF
from tests.unit.test_fitting import CONFIG, collection

_numbers = itertools.count()


def view(documents: list[Any], flagged: tuple[int, ...] = ()) -> View:
    flags = FlagSet()
    for document in flagged:
        flags.flag_document(document)
    return root_view(build_store(documents, 3), flags)


@pytest.fixture
def ctx_of(make_ctx, tmp_path: Path):  # noqa: ANN001, ANN201
    """``ctx_of(threshold, *off, **settings)``: a context whose bundle holds ``exclusion.min_confidence`` (None: it holds none)."""

    def build(threshold: Any = 0.9, *off: str, **settings: Any) -> Any:
        values = {} if threshold is None else {MIN_CONFIDENCE: {"value": threshold}}
        config = RunConfiguration.resolve({**{f"techniques.{name}": False for name in off}, **settings})
        return make_ctx(config, bundle=write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds=values))

    return build


def decisions(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == KIND]


def rejected(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["rejected"] if entry["kind"] == KIND]


def candidates(documents: list[Any], ctx: Any, groups: tuple[tuple[str, ...], ...] = ()) -> list[tuple[tuple[str, ...], ...]]:
    mined = mine(presence(view(documents)), groups, ctx)
    return [mined.named(candidate) for candidate in mined.candidates]


def some(count: int, **fields: Any) -> list[dict[str, Any]]:
    return [{"id": number, **fields} for number in range(count)]


OPEN = SchemaNode(kw={"type": ["object"]})


# --- 45.1 the candidates -------------------------------------------------------------------------


def test_two_exclusive_fields(ctx_of) -> None:
    ctx = ctx_of()
    documents = [*some(4, a=1), *some(4, b=None), *some(2)]
    assert candidates(documents, ctx) == [(("a",), ("b",))]
    found = members_of(presence(view(documents)))
    assert found.members == (("a",), ("b",), ("id",)) and found.counts == (4, 4, 10) and found.n == 10 and found.left_out == 0  # noqa: PLR2004
    assert never_together(found) == [0b010, 0b001, 0]
    # A flagged object counts for nothing: the one that held both is left out.
    both = [*documents, {"id": 99, "a": 1, "b": 2}]
    assert candidates(both, ctx) == [] and mine(presence(view(both, flagged=(10,))), (), ctx).candidates == ((0, 1),)


def test_three_pairwise_exclusive_fields_are_one_candidate(ctx_of) -> None:
    documents = [*some(3, a=1), *some(3, b=1), *some(3, c=1)]
    assert candidates(documents, ctx_of()) == [(("a",), ("b",), ("c",))]
    # `c` and `d` are held together: two maximal sets, in order.
    documents = [*some(3, a=1), *some(3, b=1), *some(3, c=1, d=1)]
    assert candidates(documents, ctx_of()) == [(("a",), ("b",), ("c",)), (("a",), ("b",), ("d",))]


def test_a_field_group_is_a_member_and_its_fields_are_none(ctx_of) -> None:
    documents = [*some(3, x=1, y=1), *some(3, b=1), *some(2)]
    assert candidates(documents, ctx_of(), (("y", "x"),)) == [(("b",), ("x", "y"))]
    # Without the group its fields are members of their own, held together.
    assert candidates(documents, ctx_of()) == [(("b",), ("x",)), (("b",), ("y",))]
    # A group is present in an object that holds one of its fields.
    partly = [*documents, {"id": 9, "b": 1, "y": 1}]
    assert candidates(partly, ctx_of(), (("x", "y"),)) == []


def test_a_member_that_co_occurs_once_gives_no_candidate(ctx_of) -> None:
    documents = [*some(20, a=1), *some(20, b=1), {"id": 0, "a": 1, "b": 1}]
    assert candidates(documents, ctx_of()) == []
    assert exclusions(view(documents), (), [OPEN], ctx_of()) == []


def test_the_member_limit_keeps_the_most_frequent(ctx_of) -> None:
    documents = [*some(5, a=1), *some(4, b=1), *some(3, c=1), *some(3, d=1)]
    ctx = ctx_of(**{"exclusion.max_members": 3})
    mined = mine(presence(view(documents)), (), ctx)
    # `id` (15), `a` (5) and `b` (4) take part; of `c` and `d`, equally frequent, neither does.
    assert mined.members.members == (("a",), ("b",), ("id",)) and mined.members.left_out == 2  # noqa: PLR2004
    assert [mined.named(candidate) for candidate in mined.candidates] == [(("a",), ("b",))] and mined.details == {"members_left_out": 2}
    ties = members_of(presence(view([*some(3, c=1), *some(3, d=1), *some(3, b=1)])), (), 2)
    assert ties.members == (("b",), ("id",))
    assert mine(presence(view(documents)), (), ctx_of()).details == {}


def test_the_candidate_limit(ctx_of) -> None:
    # Two sets of three fields, each field held with those of its own set only: nine maximal pairs.
    documents = [*some(3, a=1, b=1, c=1), *some(3, x=1, y=1, z=1)]
    assert len(candidates(documents, ctx_of())) == 9  # noqa: PLR2004
    ctx = ctx_of(**{"exclusion.max_cliques": 4})
    mined = mine(presence(view(documents)), (), ctx)
    assert [mined.named(candidate) for candidate in mined.candidates] == candidates(documents, ctx_of())[:4] and mined.details == {"candidate_limit_reached": True}
    assert mine(presence(view(documents)), (), ctx_of(**{"exclusion.max_cliques": 9})).details == {}
    exclusions(view(documents), (), [OPEN], ctx)
    assert all(entry["details"]["candidate_limit_reached"] for entry in decisions(ctx)) and len(decisions(ctx)) == 4  # noqa: PLR2004


def test_the_maximal_cliques_of_a_small_graph() -> None:
    # A path 0 - 1 - 2 and a triangle 3, 4, 5; vertex 6 has no neighbour.
    adjacent = [0b10, 0b101, 0b10, 0b110000, 0b101000, 0b011000, 0]
    assert maximal_cliques(adjacent) == ([(0, 1), (1, 2), (3, 4, 5)], True)
    assert maximal_cliques(adjacent, 2) == ([(0, 1), (1, 2)], False) and maximal_cliques(adjacent, 3)[1]
    assert maximal_cliques([0, 0]) == ([], True)


# --- 45.2 the Confidence -------------------------------------------------------------------------


def test_the_expected_copresence_by_hand() -> None:
    # Two members: both present, n * p * q.
    assert expected_copresence(50, [0.4, 0.4]) == pytest.approx(50 * 0.16)
    # Three members at 1/2, 1/4 and 1/4: none 9/32, exactly one 15/32, so two or more 8/32.
    assert expected_copresence(64, [0.5, 0.25, 0.25]) == pytest.approx(64 * 8 / 32)
    assert expected_copresence(10, [0.3, 0.0]) == 0.0 and expected_copresence(0, [0.5, 0.5]) == 0.0


def test_the_confidence_grows_with_the_expected_count() -> None:
    assert confidence(0.0) == 0.0 and confidence(1.0) == pytest.approx(1 - math.exp(-1))
    assert 0.0 < confidence(1e-9) < confidence(0.5) < confidence(2.0) < confidence(20.0) <= 1.0
    assert TECHNIQUE in KIND_SPECIFIC_CONFIDENCE


# --- 45.4 enforcement and selection --------------------------------------------------------------


def branch(names: list[str], closed: bool) -> SchemaNode:
    document: dict[str, Any] = {"type": "object", "properties": {name: {} for name in names}, "required": names}
    return node_from_document({**document, "additionalProperties": False} if closed else document)


EXCLUSIVE = [*some(20, a=1), *some(20, b=1)]


def test_a_rule_closed_variant_branches_enforce_is_discarded(ctx_of) -> None:
    ctx = ctx_of(0.0)
    closed = [branch(["id", "a"], True), branch(["id", "b"], True)]
    assert exclusions(view(EXCLUSIVE), (), closed, ctx) == [] and decisions(ctx) == []
    [entry] = rejected(ctx)
    assert entry["candidate"] == {"members": [["a"], ["b"]]} and entry["reason"] == ENFORCED
    assert entry["details"] == {"expected_copresence": 10.0, "rule_confidence": confidence(10.0), "enforcing_branches": [0, 1]}
    # Open branches accept an object of one member with the field of the other: the candidate goes on.
    ctx = ctx_of(0.0)
    assert len(exclusions(view(EXCLUSIVE), (), [branch(["id", "a"], False), branch(["id", "b"], False)], ctx)) == 1 and rejected(ctx) == []
    # One open branch is enough.
    assert len(exclusions(view(EXCLUSIVE), (), [closed[0], branch(["id"], False)], ctx_of(0.0))) == 1


def test_a_rule_selected_by_description_length_alone(ctx_of) -> None:
    ctx = ctx_of(1.0)  # no Confidence reaches 1 here
    [rule] = DependencyMiner().exclusions(view([*EXCLUSIVE, *some(10)]), (), [OPEN], ctx)
    [entry] = decisions(ctx)
    scores = entry["cutoff"]["scores"]
    assert entry["method"] == "mdl" and entry["selected"] == "rule" and entry["cutoff"]["source"] == "MDL comparison" and scores["rule"] < scores["none"]
    assert rule.members == (("a",), ("b",)) and rule.counts == (20, 20) and rule.n == 50 and not rule.exactly_one  # noqa: PLR2004
    assert rule.expected == pytest.approx(8.0) and rule.confidence == confidence(rule.expected) < 1.0
    details = entry["details"]
    assert details["members"] == [["a"], ["b"]] and details["threshold"] == {"name": MIN_CONFIDENCE, "value": 1.0}
    assert (details["expected_copresence"], details["rule_confidence"], details["objects"]) == (rule.expected, rule.confidence, 50)
    # The comparison is made whatever the state of `decide.mdl`.
    assert registry.decision_point(KIND).always_mdl and registry.decision_point(KIND).cutoff_selects
    ctx = ctx_of(1.0, "decide.mdl", "structure.hybrid_record_map")
    assert len(exclusions(view([*EXCLUSIVE, *some(10)]), (), [OPEN], ctx)) == 1 and decisions(ctx)[0]["method"] == "mdl"


RARE = [{"id": 0, "a": 1}, {"id": 1, "b": 1}, *some(48)]


def test_a_rule_selected_by_confidence_alone(ctx_of) -> None:
    ctx = ctx_of(0.01)
    [rule] = exclusions(view(RARE), (), [OPEN], ctx)
    [entry] = decisions(ctx)
    # One object in fifty holds each: 50 * (1/50)^2 objects are expected to hold both.
    assert rule.expected == pytest.approx(0.02) and rule.confidence == confidence(rule.expected) >= 0.01  # noqa: PLR2004
    assert entry["method"] == "priority" and entry["selected"] == "rule" and entry["cutoff"] == {"source": MIN_CONFIDENCE, "value": 0.01}
    scores = entry["details"]["description_lengths"]
    assert scores["rule"] > scores["none"] and "fallback" not in entry["details"] and all("score" not in candidate for candidate in entry["candidates"])
    assert ctx.report.build()["thresholds"] == [{"name": MIN_CONFIDENCE, "value": 0.01, "bundle": ctx.bundle.bundle_id}]


def test_a_rule_discarded_by_both(ctx_of) -> None:
    ctx = ctx_of(0.9)
    assert exclusions(view(RARE), (), [OPEN], ctx) == []
    [entry] = decisions(ctx)
    assert entry["method"] == "mdl" and entry["selected"] == "none" and entry["details"]["members"] == [["a"], ["b"]]
    assert entry["details"]["rule_confidence"] == confidence(entry["details"]["expected_copresence"]) < 0.9  # noqa: PLR2004


def test_the_threshold_is_registered_and_fitted_on_a_corpus_with_a_declared_rule() -> None:
    spec = thresholds.spec(MIN_CONFIDENCE)
    assert (spec.technique, spec.decision_point, spec.objective, spec.admissible) == (TECHNIQUE, KIND, "F1 of emitted Exclusion_Rules against the source schema", (0.0, 1.0))
    assert registry.get(TECHNIQUE).thresholds == (MIN_CONFIDENCE,) and registry.get(TECHNIQUE).implemented
    properties = {name: {"type": "integer"} for name in ("id", "a", "b", "c", "d")}
    schema = {"type": "object", "properties": properties, "required": ["id"], "not": {"required": ["a", "b"]}}
    # `a` and `b` are frequent and declared exclusive; `c` and `d` are rare, and apart from each other and from one of the two by chance.
    documents = [*some(20, a=1), *some(20, b=1), {"id": 0, "a": 1, "c": 1}, {"id": 1, "b": 1, "d": 1}, *some(8)]
    objective, build = OBJECTIVES[spec.objective]
    val = build([collection(schema, documents), collection({"type": "object"}, [{"a": 1}], schema_id="plain")], CONFIG, "data")
    assert objective is exclusion_rule_f1 and [example.truth.declared for example in val] == [frozenset({frozenset({"a", "b"})})]
    assert len(val[0].truth.candidates) == 4 and len(val.statistics[MIN_CONFIDENCE]) == 4  # noqa: PLR2004
    found = fit_threshold(spec, val)
    assert isinstance(found, ThresholdRecord) and found.name == MIN_CONFIDENCE and found.objective_value == 1.0 and found.n_examples == 1
    assert exclusion_rule_f1(val, spec, 0.0, {}) == pytest.approx(2 * 0.25 / 1.25) and exclusion_rule_f1(val, spec, found.value, {}) == 1.0
    # No example where no schema declares a rule, and none from another split.
    assert len(build([collection({"type": "object"}, documents)], CONFIG, "data")) == 0
    assert len(build([collection(schema, documents, split="train")], CONFIG, "data")) == 0


def test_what_a_schema_declares_exclusive() -> None:
    def declared(document: Any) -> set[tuple[str, ...]]:
        return {tuple(sorted(names)) for names in declared_exclusions([node_from_document(document)])}

    assert declared({"not": {"required": ["a", "b"]}}) == {("a", "b")}
    assert declared({"not": {"type": "object", "anyOf": [{"required": ["a", "b"]}, {"required": ["a", "c", "d"]}]}}) == {("a", "b"), ("a", "c", "d")}
    one_of = [{"required": ["a"], "properties": {"b": False, "c": False}}, {"required": ["b", "c"], "properties": {"a": False}}]
    assert declared({"oneOf": one_of}) == {("a", "b", "c")}
    # A `oneOf` whose branches do not shut each other's fields out declares nothing, and neither does one required name.
    assert declared({"oneOf": [{"required": ["a"]}, {"required": ["b"]}]}) == set() and declared({"not": {"required": ["a"]}}) == set()


# --- 45.5 the forms ------------------------------------------------------------------------------


def written(documents: list[Any], ctx: Any, groups: tuple[tuple[str, ...], ...] = (), **how: Any) -> tuple[dict[str, Any], Built, list[Rule]]:
    objects = view(documents)
    built = Built(SchemaNode(kw={"type": ["object"]}))
    rules = exclusions(objects, groups, [OPEN], ctx)
    emit_exclusions(built, built.node, rules, **how)
    return node_to_document(built.node), built, rules


def ids_of(built: Built, keyword: str, item: Any = None) -> Any:
    return next(c for c in built.records if c.nid == built.node.nid and c.keyword == keyword and c.item == item)


def Decision_template() -> Any:  # noqa: N802
    """A decision as ``Rule`` holds it: only its template is read, which makes the record."""
    from jsinfer.core.provenance import ProvenanceRecord, Support  # noqa: PLC0415

    class Template:
        def record(self, support: Any, details: Any = None, **_: Any) -> Any:
            return dataclasses.replace(ProvenanceRecord.baseline("required", Support(support.consistent, support.total)), details=details or {})

    class Decision:
        template = Template()

    return Decision()


def records_of(built: Built) -> dict[tuple[str, Any], Any]:
    """The records by keyword and entry, the node left out; those of the node itself under ("", keyword)."""
    return {(constraint.keyword if constraint.nid != built.node.nid else f"/{constraint.keyword}", constraint.item): record for constraint, record in built.records.items()}


def test_the_not_form_for_two_members(ctx_of) -> None:
    document, built, [rule] = written([*EXCLUSIVE, *some(10)], ctx_of())
    assert document == {"type": ["object"], "not": {"required": ["a", "b"]}}
    held = records_of(built)
    assert set(held) == {("/not", None), ("required", "a"), ("required", "b")}
    record = held["/not", None]
    assert held["required", "a"] is record and held["required", "b"] is record
    assert record.technique == TECHNIQUE and (record.support.consistent, record.support.total) == (50, 50) and record.confidence == rule.confidence
    assert record.details == {"members": [["a"], ["b"]], "expected_copresence": rule.expected, "form": "not", "exactly_one": False}
    assert record.cutoff.source == "MDL comparison" and not has_default_confidence(record)


def test_the_not_form_for_three_members_and_for_a_group(ctx_of) -> None:
    documents = [*some(20, a=1), *some(20, b=1), *some(20, c=1), *some(10)]
    document, built, [rule] = written(documents, ctx_of())
    assert document["not"] == {"anyOf": [{"required": ["a", "b"]}, {"required": ["a", "c"]}, {"required": ["b", "c"]}]}
    held = records_of(built)
    assert {key for key in held if key[0] == "anyOf"} == {("anyOf", 0), ("anyOf", 1), ("anyOf", 2)}
    assert all(record is held["/not", None] for record in held.values()) and len(built.records) == 10  # noqa: PLR2004
    assert rule.pairs == [("a", "b"), ("a", "c"), ("b", "c")]
    # A pair with a Field_Group requires the fields of both members.
    document, _, _ = written([*some(20, x=1, y=1), *some(20, b=1), *some(10)], ctx_of(), (("x", "y"),))
    assert document["not"] == {"required": ["b", "x", "y"]}


def test_exactly_one_member_is_written_under_one_of_when_the_kernel_accepts_every_pair(ctx_of, monkeypatch) -> None:
    document, built, [rule] = written(EXCLUSIVE, ctx_of())
    assert rule.exactly_one and "not" not in document and document["oneOf"] == [
        {"type": ["object"], "properties": {"b": False}, "required": ["a"]},
        {"type": ["object"], "properties": {"a": False}, "required": ["b"]},
    ]
    assert branch_form_allowed(exclusion_branches(rule.recorded("oneOf")).nodes, SchemaNode(kw={"type": ["object"]}))
    # A check that refuses one pair leaves the rule in the `not` form, with the reason; it is never an `anyOf` branch list.
    asked = []
    monkeypatch.setattr(module, "branch_keyword", lambda branches: asked.append(len(branches)) or "anyOf")
    document, built, [rule] = written(EXCLUSIVE, ctx_of())
    assert asked == [2] and document == {"type": ["object"], "not": {"required": ["a", "b"]}}
    details = records_of(built)["/not", None].details
    assert details["exactly_one"] and details["form"] == "not" and details["reason"] == KERNEL_REFUSES


def test_a_written_branch_form_is_rewritten_as_the_not_form() -> None:
    def rule_on(node: SchemaNode, members: tuple[tuple[str, ...], ...]) -> Built:
        built = Built(node)
        template = Decision_template()
        emit_exclusions(built, node, [Rule(members, tuple(20 for _ in members), 20 * len(members), 8.0, 0.99, template)])
        return built

    built = rule_on(SchemaNode(kw={"type": ["object"]}), (("a",), ("b",), ("x", "y")))
    assert "oneOf" in built.node.kw
    ids = rewrite_as_not(built.node, built.records, "why")
    assert node_to_document(built.node) == {"type": ["object"], "not": {"anyOf": [{"required": ["a", "b"]}, {"required": ["a", "x", "y"]}, {"required": ["b", "x", "y"]}]}}
    assert [(c.keyword, c.item) for c in ids] == [("not", None)] and ids[0].nid == built.node.nid
    held = built.records[ids[0]]
    assert held.details["form"] == "not" and held.details["reason"] == "why" and "branch" not in held.details and held.support.consistent == 60  # noqa: PLR2004
    inner = built.node.kw["not"]
    assert {c.nid for c in built.records} == {built.node.nid, inner.nid, *(entry.nid for entry in inner.kw["anyOf"])} and len(built.records) == 12  # noqa: PLR2004
    # A `not` the node holds already takes the pairs of the rule.
    built = rule_on(SchemaNode(kw={"type": ["object"]}), (("a",), ("b",)))
    other = Rule((("c",), ("d",)), (5, 5), 40, 1.0, 0.6, Decision_template()).recorded("not")
    form = not_form([other])
    built.node.kw["not"] = form.node
    built.record(built.node, "not", form.record)
    built.records.update(form.records)
    rewrite_as_not(built.node, built.records, "why")
    assert node_to_document(built.node)["not"] == {"anyOf": [{"required": ["a", "b"]}, {"required": ["c", "d"]}]}
    assert [rule["members"] for rule in built.records[ids_of(built, "not")].details["rules"]] == [[["a"], ["b"]]]
    first, second = built.node.kw["not"].kw["anyOf"]
    assert built.records[ids_of(Built(first, built.records), "required", "a")].details["members"] == [["a"], ["b"]]
    assert built.records[ids_of(Built(second, built.records), "required", "c")].details["members"] == [["c"], ["d"]]


def test_the_branches_and_the_one_of_layout(ctx_of) -> None:
    documents = [*some(20, x=1, y=1), *some(20, b=1), *some(20, c=1)]
    [rule] = exclusions(view(documents), (("x", "y"),), [OPEN], ctx_of())
    rule = rule.recorded("oneOf")
    made = exclusion_branches(rule)
    assert [node_to_document(node) for node in made.nodes] == [
        {"type": ["object"], "properties": {"c": False, "x": False, "y": False}, "required": ["b"]},
        {"type": ["object"], "properties": {"b": False, "x": False, "y": False}, "required": ["c"]},
        {"type": ["object"], "properties": {"b": False, "c": False}, "required": ["x", "y"]},
    ]
    assert len(made.records) == 10 and all(record is rule.record for record in made.records.values())  # noqa: PLR2004
    document, built, _ = written(documents, ctx_of(), (("x", "y"),))
    assert "not" not in document and [entry["required"] for entry in document["oneOf"]] == [["b"], ["c"], ["x", "y"]]
    held = records_of(built)
    assert [held["/oneOf", index].details["branch"] for index in range(3)] == [["b"], ["c"], ["x", "y"]]
    assert all(held["/oneOf", index].details["form"] == "oneOf" and held["/oneOf", index].support.consistent == 20 for index in range(3))  # noqa: PLR2004
    assert all("reason" not in record.details for record in held.values()) and len(built.records) == 13  # noqa: PLR2004
    # A schema object that holds branches, or admits other types, takes the `not` form whatever the check says.
    for how, reason in (({"holds": "Variant branches"}, "holds Variant branches"), ({"mixed": True}, "admits other types")):
        node = SchemaNode(kw={"anyOf": []}) if "holds" in how else SchemaNode(kw={"type": ["object", "string"]})
        built = Built(node)
        emit_exclusions(built, node, [rule], **how)
        assert "oneOf" not in node.kw and reason in built.records[next(key for key in built.records if key.keyword == "not")].details["reason"]
        assert ("type" in node.kw["not"].kw) == ("mixed" in how)
    # And a rule after the one that took the branch list goes into `not` too.
    built = Built(SchemaNode(kw={"type": ["object"]}))
    emit_exclusions(built, built.node, [rule, rule])
    assert "oneOf" in built.node.kw and "another Exclusion_Rule" in records_of(built)["/not", None].details["reason"]


def test_two_rules_on_one_object_share_one_not(ctx_of) -> None:
    # `a`, `b` and `c` exclude one another, and so do `a`, `b` and `d`; `c` and `d` are held together.
    documents = [*some(20, a=1), *some(20, b=1), *some(20, c=1, d=1), *some(10)]
    document, built, rules = written(documents, ctx_of())
    assert [rule.members for rule in rules] == [(("a",), ("b",), ("c",)), (("a",), ("b",), ("d",))]
    assert document["not"] == {"anyOf": [{"required": [*pair]} for pair in (("a", "b"), ("a", "c"), ("a", "d"), ("b", "c"), ("b", "d"))]}
    held = records_of(built)
    first, second = (form.record for form in (not_form([rule.recorded("not")]) for rule in rules))
    # Each entry carries its own rule's record; the pair both rules have goes to the first.
    assert [held["anyOf", index].details["members"] for index in range(5)] == [first.details["members"]] * 2 + [second.details["members"], first.details["members"], second.details["members"]]
    assert [rule["members"] for rule in held["/not", None].details["rules"]] == [first.details["members"], second.details["members"]]
    with pytest.raises(ValueError, match="with their records"):
        not_form(rules)


def run(documents: list[Any], tmp_path: Path, threshold: Any = 0.9, **settings: Any) -> Any:
    values = {} if threshold is None else {MIN_CONFIDENCE: {"value": threshold}}
    bundle = write_bundle(tmp_path / f"run-{next(_numbers)}", thresholds=values)
    return run_pipeline(ValueSource(documents), RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **settings}))


def records(result: Any) -> dict[str, Any]:
    return json.loads(result.explanation_bytes)["records"]


def valid(result: Any, make_ctx: Any, values: list[Any]) -> list[bool]:
    ctx = make_ctx()
    compiled = ctx.validator.compile(result.document)
    return [ctx.validator.is_valid(compiled, value) for value in values]


def test_a_run_writes_the_rule_and_rejects_an_object_with_both_members(tmp_path: Path, make_ctx) -> None:
    documents = [*EXCLUSIVE, *some(10)]
    result = run(documents, tmp_path)
    assert result.document["not"] == {"required": ["a", "b"]}
    assert all(valid(result, make_ctx, documents)) and valid(result, make_ctx, [{"id": 1, "a": 1, "b": 1}, {"id": 1, "a": 1}]) == [False, True]
    held = records(result)
    assert held["/not"]["technique"] == TECHNIQUE and held["/not"]["support"]["consistent"] == 50 and held["/not"]["details"]["expected_copresence"] == pytest.approx(8.0)  # noqa: PLR2004
    assert held["/not/required/0"]["confidence"] == held["/not"]["confidence"] == confidence(held["/not"]["details"]["expected_copresence"])
    # Beside values of other types the `not` speaks of objects only.
    result = run([*documents, 3, "x"], tmp_path)
    assert result.document["not"] == {"type": "object", "required": ["a", "b"]} and all(valid(result, make_ctx, [*documents, 3, "x"]))
    assert valid(result, make_ctx, [{"id": 1, "a": 1, "b": 1}]) == [False] and records(result)["/not/type"]["technique"] == TECHNIQUE


def test_a_run_writes_a_rule_of_exactly_one_member_under_one_of(tmp_path: Path, make_ctx) -> None:
    result = run(EXCLUSIVE, tmp_path)
    document = result.document
    assert "not" not in document and "anyOf" not in document and document["type"] == "object"
    assert document["oneOf"] == [{"type": "object", "properties": {"b": False}, "required": ["a"]}, {"type": "object", "properties": {"a": False}, "required": ["b"]}]
    assert all(valid(result, make_ctx, EXCLUSIVE)) and valid(result, make_ctx, [{"id": 1, "a": 1, "b": 1}, {"id": 1}]) == [False, False]
    held = records(result)
    assert held["/oneOf/0"]["technique"] == TECHNIQUE and held["/oneOf/0"]["details"]["form"] == "oneOf" and held["/oneOf/0"]["details"]["branch"] == ["a"]
    assert held["/oneOf/0/type"] == held["/oneOf/0/properties"] == held["/oneOf/0/required/0"] and held["/oneOf/0"]["support"]["consistent"] == 20  # noqa: PLR2004


def test_a_rule_beside_tagged_union_branches_takes_the_not_form() -> None:
    rule = Rule((("a",), ("b",)), (20, 20), 40, 8.0, 0.99, Decision_template())
    assert branch_form_allowed(exclusion_branches(rule.recorded("oneOf")).nodes, SchemaNode(kw={"type": ["object"]}))
    for keyword in ("anyOf", "oneOf"):  # the branches of the union, before and after the Kernel was asked about them
        node = SchemaNode(kw={"type": ["object"], keyword: [SchemaNode(), SchemaNode()]})
        built = Built(node)
        emit_exclusions(built, node, [rule], "Tagged_Union branches")
        assert len(node.kw[keyword]) == 2 and node_to_document(node.kw["not"]) == {"required": ["a", "b"]}  # noqa: PLR2004
        assert built.records[ids_of(built, "not")].details["reason"] == "the schema object holds Tagged_Union branches: the rule is written in the `not` form"


def test_a_rule_beside_variant_branches(tmp_path: Path, make_ctx) -> None:
    # Two kinds of objects with fields of their own, and `p` and `q`, of which each object holds one.
    left = [{"l1": 1, "l2": 1, "l3": 1, **({"p": 1} if number % 2 else {"q": 1})} for number in range(40)]
    right = [{"r1": 1, "r2": 1, "r3": 1, **({"p": 1} if number % 2 else {"q": 1})} for number in range(40)]
    documents = [*left, *right]
    # Closed branches enforce every candidate: none accepts an object of one with a field of another.
    result = run(documents, tmp_path)
    # The Kernel finds the closed branches disjoint (each requires fields the other cannot hold), so they stand under `oneOf` (5.5).
    assert all(branch["additionalProperties"] is False for branch in result.document["oneOf"]) and "not" not in result.document
    dropped = [entry for entry in result.report["rejected"] if entry["kind"] == KIND]
    assert dropped and all(entry["reason"] == ENFORCED for entry in dropped) and not [entry for entry in result.report["decisions"] if entry["kind"] == KIND]
    # Open branches do not, and the rules are written beside them, in the `not` form though every object holds one of `p` and `q`.
    result = run(documents, tmp_path, **MDL_OFF)
    assert len(result.document["anyOf"]) >= 2 and "additionalProperties" not in result.document["anyOf"][0]  # noqa: PLR2004
    pairs = [entry["required"] for entry in result.document["not"]["anyOf"]]
    assert ["p", "q"] in pairs and ["l1", "r1"] in pairs and all(valid(result, make_ctx, documents))
    assert valid(result, make_ctx, [{**left[0], "p": 1, "q": 1}, {**left[0], "r1": 1}]) == [False, False]
    held = records(result)
    at = pairs.index(["p", "q"])
    assert held[f"/not/anyOf/{at}"]["details"]["reason"] == "the schema object holds Variant branches: the rule is written in the `not` form"
    assert held[f"/not/anyOf/{at}"]["details"]["exactly_one"] and held[f"/not/anyOf/{at}/required/0"] == held[f"/not/anyOf/{at}"]


def test_disabled_or_without_its_threshold_no_rule_is_written(ctx_of, tmp_path: Path) -> None:
    documents = [*EXCLUSIVE, *some(10)]
    ctx = ctx_of(0.9, TECHNIQUE)
    assert exclusions(view(documents), (), [OPEN], ctx) == []
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"]) == ("fallback", "none") and entry["details"] == {"fallback": {"technique": TECHNIQUE, "reason": "disabled"}}
    for threshold, reason in ((None, "missing"), (1.5, "invalid"), (-0.1, "invalid")):
        ctx = ctx_of(threshold)
        assert exclusions(view(documents), (), [OPEN], ctx) == []
        [entry] = decisions(ctx)
        assert entry["details"] == {"fallback": {"technique": TECHNIQUE, "reason": "missing-threshold"}}
        assert ctx.report.build()["substitutions"] == [{"name": MIN_CONFIDENCE, "technique": TECHNIQUE, "kind": KIND, "reason": reason, "fallback": "none"}]
    # Where no two members are apart there is nothing to record.
    ctx = ctx_of(0.9, TECHNIQUE)
    assert exclusions(view(some(5, a=1)), (), [OPEN], ctx) == [] and decisions(ctx) == []
    for result in (run(documents, tmp_path, **{f"techniques.{TECHNIQUE}": False}), run(documents, tmp_path, None)):
        assert "not" not in result.document and TECHNIQUE not in json.dumps(records(result))
        assert [entry["method"] for entry in result.report["decisions"] if entry["kind"] == KIND] == ["fallback"]
