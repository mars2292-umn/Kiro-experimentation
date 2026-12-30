"""Tagged_Unions: the decision tree, the Discriminator candidates, the selection and the branches (tasks 44.1 to 44.4)."""

from __future__ import annotations

import itertools
import json
import random
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaNode, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.io.validator import Validator
from jsinfer.deps.tagged_unions import (
    BRANCH_SUPPORT,
    KIND,
    TECHNIQUE,
    DependencyMiner,
    Split,
    discriminator,
    fit_tree,
    membership,
    mine_candidates,
)
from jsinfer.learn.fitting import OBJECTIVES, ThresholdRecord, fit_threshold, tagged_union_f1
from jsinfer.mdl.codes import CAT, UNI
from jsinfer.pipeline.infer import ValueSource, run_pipeline
from jsinfer.values.inferrer import unrecorded
from tests.conftest import write_bundle
from tests.unit.test_fitting import CONFIG, collection

_numbers = itertools.count()


def view(documents: list[Any], flagged: tuple[int, ...] = ()) -> View:
    flags = FlagSet()
    for document in flagged:
        flags.flag_document(document)
    return root_view(build_store(documents, 3), flags)


@pytest.fixture
def ctx_of(make_ctx, tmp_path: Path):  # noqa: ANN001, ANN201
    """``ctx_of(threshold, *off, **settings)``: a context whose bundle holds ``tagged.branch_support`` (None: it holds none)."""

    def build(threshold: Any = 0.2, *off: str, **settings: Any) -> Any:
        values = {} if threshold is None else {BRANCH_SUPPORT: {"value": threshold}}
        config = RunConfiguration.resolve({**{f"techniques.{name}": False for name in off}, **settings})
        return make_ctx(config, bundle=write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds=values))

    return build


def decisions(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == KIND]


def codes(*columns: str) -> dict[str, np.ndarray]:
    """Features by name ``f0``, ``f1``, ...: one category per character, ``0`` for an absent property."""
    return {f"f{at}": np.array([int(letter) for letter in column]) for at, column in enumerate(columns)}


# --- 44.1 the tree -------------------------------------------------------------------------------


def test_a_perfectly_predictive_property_gives_one_split(ctx_of) -> None:
    ctx = ctx_of()
    target = np.array([1] * 20 + [0] * 20)
    tree = fit_tree(codes("1" * 20 + "2" * 20, "12" * 20), target, ctx)
    assert tree.splits == (Split("f0", 1),) and tree.depth == 1
    # One split over two features with two testable values, and two pure leaves.
    assert tree.bits == pytest.approx(1 + UNI(2) + UNI(2) + 2 * (1 + CAT((20, 0))))
    assert tree.bits == ctx.scorer.tree_bits([2], [(20, 0), (0, 20)], 2) < ctx.scorer.tree_bits([], [(20, 20)], 2)
    # The order of the leaves and of the counts changes nothing.
    assert ctx.scorer.tree_bits([2], [(0, 20), (20, 0)], 2) == tree.bits


def test_a_noisy_property_is_split_on_and_pruned(ctx_of) -> None:
    ctx = ctx_of()
    # 14 of 20 against 6 of 20: the classes are purer by under three bits, and the split costs three.
    target = np.array([1] * 14 + [0] * 6 + [0] * 14 + [1] * 6)
    noisy = "1" * 20 + "2" * 20
    assert 0 < CAT((20, 20)) - 2 * CAT((14, 6)) < 1 + UNI(1) + UNI(2) + 1
    tree = fit_tree(codes(noisy), target, ctx)
    assert tree.splits == () and tree.depth == 0 and tree.bits == 1 + CAT((20, 20))
    # One more object on the right side of each half and the split pays.
    assert fit_tree(codes(noisy), np.array([1] * 15 + [0] * 5 + [0] * 15 + [1] * 5), ctx).splits == (Split("f0", 1),)


def test_the_depth_limit(ctx_of) -> None:
    # The target is the pair of two properties: four classes, which need two splits on the way to a leaf.
    first, second = "1" * 40 + "2" * 40, ("1" * 20 + "2" * 20) * 2
    target = np.array([int(a) * 2 + int(b) for a, b in zip(first, second, strict=True)])
    deep = fit_tree(codes(first, second), target, ctx_of())
    assert deep.depth == 2 and {split.feature for split in deep.splits} == {"f0", "f1"} and len(deep.splits) == 3  # noqa: PLR2004
    shallow = fit_tree(codes(first, second), target, ctx_of(**{"trees.max_depth": 1}))
    assert shallow.depth == 1 and len(shallow.splits) == 1 and shallow.bits > deep.bits


def test_the_value_limit(ctx_of) -> None:
    # Category 3 predicts the target and is the least frequent of three.
    column = "1" * 30 + "2" * 30 + "3" * 20
    target = np.array([0] * 60 + [1] * 20)
    assert fit_tree(codes(column), target, ctx_of()).splits == (Split("f0", 3),)
    # With two testable values the two most frequent are tested: the third is told apart by what is left.
    limited = fit_tree(codes(column), target, ctx_of(**{"trees.max_values": 2}))
    assert sorted(split.code for split in limited.splits) == [1, 2] and limited.depth == 2  # noqa: PLR2004
    assert fit_tree(codes(column), target, ctx_of(**{"trees.max_values": 1})).splits == (Split("f0", 1),)
    # Among equally frequent categories the smaller ones are kept.
    even = "1" * 20 + "2" * 20 + "3" * 20
    kept = fit_tree(codes(even), np.array([0] * 40 + [1] * 20), ctx_of(**{"trees.max_values": 2}))
    assert sorted(split.code for split in kept.splits) == [1, 2]


def test_a_constant_target_and_no_feature_give_no_split(ctx_of) -> None:
    ctx = ctx_of()
    constant = fit_tree(codes("12" * 10), np.zeros(20, dtype=int), ctx)
    assert constant.splits == () and constant.bits == 1.0
    assert fit_tree({}, np.array([0, 1] * 10), ctx).splits == ()


def test_ties_go_to_the_first_property_and_the_order_of_the_objects_changes_nothing(ctx_of) -> None:
    ctx = ctx_of()
    column = "1" * 20 + "2" * 20
    target = np.array([1] * 20 + [0] * 20)
    features = {"b": codes(column)["f0"], "a": codes(column)["f0"], "é": codes(column)["f0"]}
    assert fit_tree(features, target, ctx).splits == (Split("a", 1),)
    order = np.random.default_rng(0).permutation(40)
    shuffled = fit_tree({name: held[order] for name, held in features.items()}, target[order], ctx)
    assert shuffled == fit_tree(features, target, ctx)


def test_of_equal_splits_the_one_on_a_property_every_object_holds_is_taken(ctx_of) -> None:
    # `a` is absent (0) where `t` is 2: its absence separates the classes exactly as the value of `t` does.
    ctx = ctx_of()
    target = np.array([1] * 20 + [0] * 20)
    features = {"a": codes("1" * 20 + "0" * 20)["f0"], "t": codes("1" * 20 + "2" * 20)["f0"]}
    assert fit_tree(features, target, ctx).splits == (Split("t", 1),)
    assert fit_tree({"a": features["a"]}, target, ctx).splits == (Split("a", 0),)  # alone, the absence is split on


@pytest.mark.parametrize("tag", ["a_kind", "kind", "type", "zz"])
def test_the_discriminator_is_found_whatever_its_name(ctx_of, tag: str) -> None:
    # Two shapes with two optional fields each. The tree of `at` split on the absence of `code` when the tag's
    # name sorted after it, so the tag was tested by no split and was no candidate.
    documents = [{tag: "alert", "code": number % 7, "at": f"t{number}"} for number in range(40)]
    documents += [{tag: "note", "body": f"b{number}", "from": f"f{number % 5}"} for number in range(40)]
    mined = mine_candidates(view(documents), [], ctx_of())
    assert [candidate.name for candidate in mined.candidates] == [tag] and {split.feature for split in mined.splits} == {tag}


# --- 44.2 the candidates -------------------------------------------------------------------------


def shapes(count: int = 12, **extra: Any) -> list[dict[str, Any]]:
    """Objects whose ``type`` decides which of three fields they hold."""
    held = []
    for number in range(count):
        for kind, name in (("circle", "radius"), ("square", "side"), ("line", "length")):
            held.append({"type": kind, name: number, "id": len(held), **extra})
    return held


def test_a_type_property_that_predicts_three_optional_fields(ctx_of) -> None:
    ctx = ctx_of()
    objects = view(shapes())
    mined = mine_candidates(objects, [objects], ctx)
    assert mined.trees == 3 and mined.sample is None  # noqa: PLR2004
    [candidate] = mined.candidates
    assert candidate.name == "type" and [group.values for group in candidate.groups] == [("circle",), ("line",), ("square",)]
    assert [(group.count, group.ratio, group.tested) for group in candidate.groups] == [(12, 1 / 3, True)] * 3
    assert {split.feature for split in mined.splits} == {"type"}
    # Its description length is that of the objects partitioned by the value groups.
    assert candidate.score.total == ctx.scorer.score(candidate.node, objects, assignments={candidate.node.nid: candidate.of_object}).total
    assert len(candidate.node.kw["anyOf"]) == 3  # noqa: PLR2004
    assert candidate.to_json(0.5) == {
        "property": "type", "description_length": candidate.score.total, "eligible": False,
        "value_groups": [{"value": value, "objects": 12, "support_ratio": 1 / 3} for value in ("circle", "line", "square")],
    }  # fmt: skip


def test_a_predictive_property_one_object_lacks_is_not_a_candidate(ctx_of) -> None:
    documents = shapes()
    del documents[4]["type"]
    mined = mine_candidates(view(documents), [], ctx_of())
    assert mined.candidates == () and "type" in {split.feature for split in mined.splits}
    # The object is flagged: the property is in every object that counts.
    assert [candidate.name for candidate in mine_candidates(view(documents, flagged=(4,)), [], ctx_of()).candidates] == ["type"]


def test_a_property_with_a_flagged_member_is_not_a_candidate(ctx_of) -> None:
    # The object holds the key, but its value is set aside and read as absent: it has no value group.
    objects = view(shapes())
    (part,) = objects.child_key("type").parts
    objects.flags.flag_item(part.column, int(part.rows[4]))
    mined = mine_candidates(objects.refreshed(), [], ctx_of())
    assert mined.candidates == () and "type" in {split.feature for split in mined.splits}


def test_a_property_with_a_non_integral_number_is_not_a_candidate(ctx_of) -> None:
    def numbered(kinds: tuple[Any, Any, Any]) -> list[dict[str, Any]]:
        return [{"type": kinds[number % 3], ("radius", "side", "length")[number % 3]: 1} for number in range(36)]

    assert [candidate.name for candidate in mine_candidates(view(numbered((1, 2, 3))), [], ctx_of()).candidates] == ["type"]
    assert [candidate.name for candidate in mine_candidates(view(numbered((True, False, 3))), [], ctx_of()).candidates] == ["type"]
    assert mine_candidates(view(numbered((1, 2.5, 3))), [], ctx_of()).candidates == ()
    assert mine_candidates(view(numbered((1, None, 3))), [], ctx_of()).candidates == ()


def test_value_groups_from_two_retained_splits(ctx_of) -> None:
    # `a` goes with kind x, `b` with kind y; kinds p and q hold neither, and no split tells them apart.
    documents = [{"kind": "x", "a": 1}] * 12 + [{"kind": "y", "b": 1}] * 12 + [{"kind": "p"}] * 6 + [{"kind": "q"}] * 6
    mined = mine_candidates(view(documents), [], ctx_of())
    assert mined.splits == (Split("kind", mined.splits[0].code), Split("kind", mined.splits[1].code)) and mined.trees == 2  # noqa: PLR2004
    [candidate] = mined.candidates
    assert [(group.values, group.tested, group.count) for group in candidate.groups] == [(("p", "q"), False, 12), (("x",), True, 12), (("y",), True, 12)]
    assert candidate.to_json()["value_groups"][0] == {"other_values": 2, "objects": 12, "support_ratio": 1 / 3}


def test_a_tree_for_the_variants_and_a_sample(ctx_of) -> None:
    # No field is optional within the collection's key sets but through the Variants: `v` tells them apart.
    documents = [{"v": "a", "x": 1}] * 20 + [{"v": "b", "y": 1}] * 20
    objects = view(documents)
    rows = np.arange(40)
    variants = [objects.subset(rows < 20), objects.subset(rows >= 20)]  # noqa: PLR2004
    assert membership(objects, variants).tolist() == [0] * 20 + [1] * 20
    assert mine_candidates(objects, variants, ctx_of()).trees == 3  # noqa: PLR2004
    ctx = ctx_of(0.2, **{"sample.trees": 30, "seed": 5})
    mined = mine_candidates(objects, variants, ctx)
    assert (mined.sample.sampled, mined.sample.total) == (30, 40) and mined.details["sampled_objects"] == 30  # noqa: PLR2004
    # The groups are counted over all 40 objects.
    assert [group.count for group in mined.candidates[0].groups] == [20, 20]
    assert mine_candidates(objects, variants, ctx_of(0.2, **{"sample.trees": 30, "seed": 5})).splits == mined.splits


# --- 44.3 selection ------------------------------------------------------------------------------


def two_candidates(count: int = 300) -> list[dict[str, Any]]:
    """``kind`` decides three fields; ``flag`` follows one of them and so is a weaker candidate over enough objects."""
    held = []
    for number in range(count):
        kind = ("a", "b", "c")[number % 3]
        held.append({"kind": kind, "flag": kind == "a", ("x", "y", "z")[number % 3]: number})
    return held


def test_two_candidates_with_different_description_lengths(ctx_of) -> None:
    ctx = ctx_of(0.2)
    objects = view(two_candidates())
    union = DependencyMiner().discriminator(objects, [objects], ctx)
    [entry] = decisions(ctx)
    listed = {candidate["property"]: candidate for candidate in entry["details"]["candidates"]}
    assert sorted(listed) == ["flag", "kind"] and all(candidate["eligible"] for candidate in listed.values())
    assert listed["kind"]["description_length"] < listed["flag"]["description_length"]
    assert union is not None and union.name == "kind" == entry["selected"] and entry["method"] == "mdl"
    assert entry["cutoff"] == {"source": "MDL comparison", "scores": {name: listed[name]["description_length"] for name in listed}}
    assert entry["details"]["threshold"] == {"name": BRANCH_SUPPORT, "value": 0.2}
    assert [group.values for group in union.dedicated] == [("a",), ("b",), ("c",)] and union.below == []
    assert ctx.report.build()["thresholds"] == [{"name": BRANCH_SUPPORT, "value": 0.2, "bundle": ctx.bundle.bundle_id}]
    # Over 30 objects three branches cost more than they save: the two groups of `flag` give the shorter description.
    ctx = ctx_of(0.2)
    few = view(two_candidates(30))
    assert discriminator(few, [few], ctx).name == "flag"
    scores = decisions(ctx)[0]["cutoff"]["scores"]
    assert scores["flag"] < scores["kind"]


def test_the_comparison_does_not_depend_on_mdl_selection_and_a_tie_goes_to_the_smallest_name(ctx_of) -> None:
    assert registry.decision_point(KIND).always_mdl and registry.decision_point(KIND).tie_rule == "smallest_name"
    # `s` tells the objects with `x` from the rest and `t` those with `y`: mirrored value groups of the same length.
    documents = [{"t": "q", "s": "p", "x": 1}] * 10 + [{"t": "p", "s": "q", "y": 1}] * 10 + [{"s": "q", "t": "q"}] * 10
    for off in ((), ("decide.mdl", "structure.hybrid_record_map")):
        ctx = ctx_of(0.2, *off)
        union = discriminator(view(documents), [], ctx)
        [entry] = decisions(ctx)
        scores = entry["cutoff"]["scores"]
        assert scores["s"] == scores["t"] and entry["method"] == "mdl" and union.name == "s"


def test_no_eligible_candidate_selects_nothing_and_lists_the_candidates(ctx_of) -> None:
    ctx = ctx_of(0.5)
    objects = view(shapes())
    assert discriminator(objects, [objects], ctx) is None
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"]) == ("fallback", "none") and "fallback" not in entry["details"]
    assert [(candidate["property"], candidate["eligible"]) for candidate in entry["details"]["candidates"]] == [("type", False)]
    # Without a candidate there is no entry.
    ctx = ctx_of(0.2)
    assert discriminator(view([{"a": 1.5}, {"a": 2.5, "b": 3}] * 5), [], ctx) is None and decisions(ctx) == []


def test_disabled_or_without_its_threshold_the_fallback_behavior_applies(ctx_of) -> None:
    objects = view(shapes())
    ctx = ctx_of(0.2, TECHNIQUE)
    assert discriminator(objects, [objects], ctx) is None
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"]) == ("fallback", "none")
    assert entry["details"] == {"fallback": {"technique": TECHNIQUE, "reason": "disabled"}}
    for threshold, reason in ((None, "missing"), (1.5, "invalid"), (0, "invalid")):
        ctx = ctx_of(threshold)
        assert discriminator(objects, [objects], ctx) is None
        [entry] = decisions(ctx)
        assert entry["details"] == {"fallback": {"technique": TECHNIQUE, "reason": "missing-threshold"}}
        assert ctx.report.build()["substitutions"] == [
            {"name": BRANCH_SUPPORT, "technique": TECHNIQUE, "kind": KIND, "reason": reason, "fallback": "none"}
        ]
    # Where no tree could be trained there is nothing to record.
    ctx = ctx_of(0.2, TECHNIQUE)
    assert discriminator(view([{"a": 1}] * 4), [], ctx) is None and decisions(ctx) == []


def test_the_threshold_is_registered_and_fitted_on_a_corpus_with_a_declared_discriminator() -> None:
    spec = thresholds.spec(BRANCH_SUPPORT)
    assert (spec.technique, spec.decision_point, spec.objective, spec.admissible) == (TECHNIQUE, KIND, "F1 of emitted Discriminator branches against the source schema", (1e-9, 1.0))
    assert registry.get(TECHNIQUE).thresholds == (BRANCH_SUPPORT,) and registry.get(TECHNIQUE).implemented and registry.get(TECHNIQUE).sample_param == "sample.trees"
    branches = [{"type": "object", "properties": {"type": {"const": kind}, name: {"type": "integer"}}, "required": ["type", name]} for kind, name in (("circle", "radius"), ("square", "side"), ("line", "length"))]
    rare = {"type": "object", "properties": {"type": {"enum": ["dot", "blob"]}}, "required": ["type"]}
    documents = [*shapes(10), {"type": "dot", "id": 99}]
    schema = {"oneOf": [*branches, rare]}
    held = [collection(schema, documents), collection({"type": "object"}, [{"a": 1}], schema_id="plain")]
    objective, build = OBJECTIVES[spec.objective]
    val = build(held, CONFIG, "data")
    assert objective is tagged_union_f1 and len(val) == 1 and val[0].truth.name == "type"
    assert sorted(sorted(value for _, value in branch) for branch in val[0].truth.branches) == [["circle"], ["dot"], ["line"], ["square"]]
    assert sorted(set(val.statistics[BRANCH_SUPPORT])) == [1 / 31, 10 / 31]
    found = fit_threshold(spec, val)
    assert isinstance(found, ThresholdRecord) and found.name == BRANCH_SUPPORT and found.n_examples == 1 and found.training_data == "data"
    # At the smallest value the group of the one `dot` is dedicated too: all four declared branches are found.
    assert found.objective_value == 1.0 and found.value == 1e-9  # noqa: PLR2004
    assert tagged_union_f1(val, spec, 0.2, {}) == pytest.approx(2 * 1.0 * 0.75 / 1.75) and tagged_union_f1(val, spec, 0.9, {}) == 0.0
    # Only validation-split collections give examples.
    assert len(build([collection(schema, documents, split="train")], CONFIG, "data")) == 0


# --- 44.4 the branches ---------------------------------------------------------------------------


def infer(documents: list[Any], tmp_path: Path, threshold: float = 0.2, **settings: Any) -> Any:
    bundle = write_bundle(tmp_path / f"run-{next(_numbers)}", thresholds={BRANCH_SUPPORT: {"value": threshold}})
    return run_pipeline(ValueSource(documents), RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **settings}))


def records(result: Any) -> dict[str, Any]:
    return json.loads(result.provenance.to_bytes())["records"]


def support(record: dict[str, Any]) -> tuple[int, int]:
    return record["support"]["consistent"], record["support"]["total"]


def exactly_one(result: Any, documents: list[Any], ctx: Any) -> bool:
    shared = {name: result.document[name] for name in ("$schema", "$defs") if name in result.document}  # a branch may refer to a Shared_Definition
    compiled = [ctx.validator.compile({**shared, **branch}) for branch in result.document.get("oneOf") or result.document["anyOf"]]
    return all(sum(ctx.validator.is_valid(branch, value) for branch in compiled) == 1 for value in documents)


def test_three_dedicated_branches(tmp_path: Path, make_ctx) -> None:
    documents = [{**value, "id": number} for number, value in enumerate(shapes(15, color="red"))]
    result = infer(documents, tmp_path)
    branches = result.document["oneOf"]
    assert [branch["properties"]["type"]["const"] for branch in branches] == ["circle", "line", "square"]
    # The Base_Fields of the Path and the fields every object of the group holds.
    assert [branch["required"] for branch in branches] == [["color", "id", "radius", "type"], ["color", "id", "length", "type"], ["color", "id", "side", "type"]]
    assert [sorted(branch["properties"]) for branch in branches] == [["color", "id", "radius", "type"], ["color", "id", "length", "type"], ["color", "id", "side", "type"]]
    # Each dedicated branch requires the Discriminator with a value of its own: the Kernel accepts every pair (10.7).
    assert "anyOf" not in result.document and exactly_one(result, documents, make_ctx())
    held = records(result)
    for index, value in enumerate(("circle", "line", "square")):
        branch, const = held[f"/oneOf/{index}"], held[f"/oneOf/{index}/properties/type/const"]
        assert branch["technique"] == const["technique"] == TECHNIQUE
        assert branch["details"]["branch"] == const["details"]["branch"] == [value] and branch["details"]["discriminator"] == "type"
        assert support(branch) == (15, 45) and branch["resolution"]["method"] == "mdl"
        assert branch["details"]["threshold"] == {"name": BRANCH_SUPPORT, "value": 0.2} and branch["details"]["not_selected"] == []


def test_a_group_below_the_threshold_goes_to_the_fallback_branch(tmp_path: Path, make_ctx) -> None:
    rare = [{"type": "dot", "color": "red", "id": 1, "weight": 2}] * 4 + [{"type": "blob", "color": "red", "id": 2}] * 4
    documents = [*shapes(15, color="red"), *rare]
    result = infer(documents, tmp_path)
    *dedicated, fallback = result.document["oneOf"]
    assert [branch["properties"]["type"]["const"] for branch in dedicated] == ["circle", "line", "square"]
    # A Closed_Enum: the fallback names the values of the groups below the threshold and requires the Base_Fields only.
    assert fallback["properties"]["type"]["enum"] == ["blob", "dot"] and "not" not in fallback["properties"]["type"]
    assert fallback["required"] == ["color", "id", "type"] and sorted(fallback["properties"]) == ["color", "id", "type", "weight"]
    assert "additionalProperties" not in fallback and "dependentRequired" not in fallback
    assert exactly_one(result, documents, make_ctx())
    record = records(result)["/oneOf/3"]
    assert record["details"]["branch"] == "fallback" and record["details"]["values"] == ["blob", "dot"] and support(record) == (8, 53)
    assert records(result)["/oneOf/3/properties/type/enum"]["details"]["branch"] == "fallback"
    # Values seen once each leave the value set open: the fallback excludes the dedicated values instead, with a
    # `not` the Kernel's check does not read, and the list stays under `anyOf`.
    documents = [*shapes(15, color="red"), rare[0], rare[-1]]
    result = infer(documents, tmp_path)
    assert result.document["anyOf"][-1]["properties"]["type"]["not"] == {"enum": ["circle", "line", "square"]}
    assert "enum" not in result.document["anyOf"][-1]["properties"]["type"] and exactly_one(result, documents, make_ctx())


def test_an_open_discriminator_gets_the_fallback_with_not(tmp_path: Path, make_ctx) -> None:
    # With the enum estimation off no Path is a Closed_Enum.
    documents = shapes(15, color="red")
    result = infer(documents, tmp_path, **{"techniques.values.enum_estimation": False})
    *dedicated, fallback = result.document["anyOf"]
    assert [branch["properties"]["type"]["const"] for branch in dedicated] == ["circle", "line", "square"]
    assert fallback == {"type": "object", "properties": {"type": {"not": {"enum": ["circle", "line", "square"]}}}, "required": ["color", "id", "type"]}
    assert exactly_one(result, documents, make_ctx())
    # The empty branch records its `properties` and `required` entries, and the inner `enum` shares the record of `not`.
    held = records(result)
    assert support(held["/anyOf/3/properties"]) == (0, 0)
    assert [held[f"/anyOf/3/required/{at}"]["technique"] for at in range(3)] == ["baseline:required"] * 3
    assert held["/anyOf/3/properties/type/not"] == held["/anyOf/3/properties/type/not/enum"]
    assert held["/anyOf/3/properties/type/not"]["technique"] == TECHNIQUE
    # A value of no dedicated branch is taken by the fallback, and by it only.
    ctx = make_ctx()
    other = {"type": "hexagon", "color": "red", "id": 7, "sides": 6}
    assert exactly_one(result, [other], ctx) and ctx.validator.is_valid(ctx.validator.compile(result.document), other)
    # With a group below the threshold as well, the fallback holds its objects and still excludes the dedicated values.
    documents = [*documents, {"type": "dot", "color": "red", "id": 1, "weight": 2}]
    result = infer(documents, tmp_path, **{"techniques.values.enum_estimation": False})
    fallback = result.document["anyOf"][-1]
    assert fallback["properties"]["type"]["not"] == {"enum": ["circle", "line", "square"]} and "weight" in fallback["properties"]
    assert exactly_one(result, documents, make_ctx())


def test_a_group_of_several_values_is_emitted_with_enum(tmp_path: Path, make_ctx) -> None:
    documents = [{"kind": "x", "a": 1}] * 12 + [{"kind": "y", "b": 1}] * 12 + [{"kind": "p"}] * 6 + [{"kind": "q"}] * 6
    result = infer(documents, tmp_path)
    kinds = [branch["properties"]["kind"] for branch in result.document["oneOf"]]
    assert [{key: value for key, value in kind.items() if key in ("const", "enum")} for kind in kinds] == [{"enum": ["p", "q"]}, {"const": "x"}, {"const": "y"}]
    assert [branch["required"] for branch in result.document["oneOf"]] == [["kind"], ["a", "kind"], ["b", "kind"]]
    assert exactly_one(result, documents, make_ctx())
    assert records(result)["/oneOf/0/properties/kind/enum"]["details"]["branch"] == ["p", "q"]


def coded(extreme: int | None = 10**9) -> list[dict[str, Any]]:
    """Two record shapes told apart by ``code``: 200, or one of 400 to 419; and one record with an extreme ``code``."""
    held: list[dict[str, Any]] = [{"code": 200, "body": f"b{number}", "size": number % 50} for number in range(150)]
    held += [{"code": 400 + number % 20, "error": f"e{number}"} for number in range(150)]
    return held if extreme is None else [*held, {"code": extreme, "error": "e150"}]


def test_the_trial_inference_of_the_discriminator_flags_nothing(ctx_of) -> None:
    # Its report is thrown away, so a value flagged there would be a Flagged_Item without an entry (17.5).
    ctx = ctx_of()
    objects = view(coded())
    objects = View(objects.path, objects.parts, objects.store, ctx.flags, ctx.flags.epoch)
    union = discriminator(objects, [objects], ctx)
    assert union is not None and union.name == "code"
    assert ctx.flags.n_items() == 0 and ctx.report.build()["outliers"]["items"] == []
    assert unrecorded(ctx).exceptions_off and not ctx.exceptions_off and unrecorded(ctx).flags is ctx.flags


def test_a_flagged_value_of_the_discriminator_leaves_it_required_and_is_not_named(tmp_path: Path) -> None:
    # The extreme code is set aside inside its branch. The run ended with an AssertionError here: the object
    # counted as one without the key, so the Discriminator was not required in the branch.
    documents = coded()
    result = infer(documents, tmp_path)
    report = result.report.to_json()
    assert [(entry["path"], entry["document"]) for entry in report["outliers"]["items"]] == [("$.code", 300)]
    ok, errors, fallback = result.document["anyOf"]
    assert ok["properties"]["code"]["const"] == 200 and ok["required"] == ["body", "code", "size"]  # noqa: PLR2004
    assert errors["required"] == ["code", "error"]
    assert errors["properties"]["code"]["enum"] == list(range(400, 420))  # without the value only the Flagged_Item holds
    # The extreme value is among the values the Discriminator is judged on, so it is judged open: the fallback
    # branch takes what the dedicated branches do not, and refuses the values that were mined.
    assert fallback["properties"]["code"] == {"not": {"enum": [200, *range(400, 420), 10**9]}} and fallback["required"] == ["code"]
    plain = infer(coded(None), tmp_path).document["oneOf"]
    assert [branch["properties"]["code"] for branch in plain] == [ok["properties"]["code"], errors["properties"]["code"]]


def test_beside_other_types_the_remaining_branch_takes_the_discriminators_record(tmp_path: Path, make_ctx) -> None:
    documents = [*shapes(15), 7, "text", [1]]
    result = infer(documents, tmp_path)
    *objects, rest = result.document["anyOf"]
    assert len(objects) == 3 and "properties" not in rest  # noqa: PLR2004
    record = records(result)["/anyOf/3"]
    assert record["technique"] == TECHNIQUE and record["details"]["branch"] == "remaining_types"
    assert support(records(result)["/anyOf/0"]) == (15, 48)
    ctx = make_ctx()
    compiled = ctx.validator.compile(result.document)
    assert all(ctx.validator.is_valid(compiled, value) for value in documents)


def test_without_the_technique_the_variants_are_emitted(tmp_path: Path) -> None:
    documents = shapes(15, color="red")
    off = infer(documents, tmp_path, **{f"techniques.{TECHNIQUE}": False})
    assert TECHNIQUE not in json.dumps(records(off)) and "const" not in json.dumps(off.document.get("anyOf", [{}])[0].get("properties", {}).get("type", {}))
    entries = [entry for entry in off.report["decisions"] if entry["kind"] == KIND]
    assert entries and all(entry["method"] == "fallback" and entry["details"]["fallback"] == {"technique": TECHNIQUE, "reason": "disabled"} for entry in entries)
    assert node_to_document(SchemaNode()) == {}


# --- a branch that becomes a Shared_Definition ---------------------------------------------------


def events(count: int, kinds: Any, seed: int = 5) -> list[dict[str, Any]]:
    """Documents with the same tagged record under ``first`` and ``second``: an alert, or one of the ``kinds``."""
    rng = random.Random(seed)

    def event() -> dict[str, Any]:
        if rng.random() < 0.5:  # noqa: PLR2004
            return {"a_kind": "alert", "level": rng.randrange(5), "text": f"t{rng.randrange(900)}"}
        return {"a_kind": kinds(rng), "door": rng.randrange(40), "by": f"u{rng.randrange(900)}"}

    return [{"first": event(), "second": event()} for _ in range(count)]


@pytest.mark.parametrize(("count", "kinds"), [
    (60, lambda rng: "".join(rng.choice("abcdefghij") for _ in range(rng.choice((4, 5))))),  # values seen once each: no enum of its own
    (300, lambda rng: rng.choice(["open", "close", "hold"])),
])  # fmt: skip
def test_a_branch_that_becomes_a_shared_definition_keeps_the_discriminators_constraint(tmp_path: Path, count: int, kinds: Any) -> None:
    # The definition is inferred from the union of its sites by a walk that does not know it is a branch. With
    # values seen once each the tag was left with a Pattern, and an alert with the other branch's fields passed.
    documents = events(count, kinds)
    result = infer(documents, tmp_path)
    tags = {name: body["properties"]["a_kind"] for name, body in result.document["$defs"].items() if "a_kind" in body.get("properties", {})}
    held = sorted({value for document in documents for value in (document["first"]["a_kind"], document["second"]["a_kind"])} - {"alert"})
    assert sorted(((tag.get("const"), tag.get("enum")) for tag in tags.values()), key=str) == sorted([("alert", None), (None, held)], key=str)
    records_of = records(result)
    for name, tag in tags.items():
        keyword = "const" if "const" in tag else "enum"
        assert records_of[f"/$defs/{name}/properties/a_kind/{keyword}"]["details"]["discriminator"] == "a_kind"
    compiled = Validator().compile(result.document)
    crossed = {"first": {"a_kind": "alert", "door": 3, "by": "u1"}, "second": documents[0]["second"]}
    assert all(Validator().is_valid(compiled, document) for document in documents) and not Validator().is_valid(compiled, crossed)
    off = infer(documents, tmp_path, **{"techniques.structure.shared_defs": False})
    assert not Validator().is_valid(Validator().compile(off.document), crossed)
