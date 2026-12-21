"""Base_Fields and Field_Groups: FP-growth, the code table, the filters, selection and emission (tasks 43.1 to 43.4)."""

from __future__ import annotations

import itertools
import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.deps.presence import presence
from jsinfer.structure import field_groups
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.field_groups import (
    KIND,
    PARTIAL,
    TECHNIQUE,
    FieldGroup,
    add_dependencies,
    all_or_none,
    base_fields,
    canonical,
    code_table,
    family_base_fields,
    fpgrowth,
    mine_groups,
    mine_itemsets,
    select_groups,
    transactions,
    violations,
    well_formed,
)
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import record_candidate
from tests.conftest import write_bundle

_numbers = itertools.count()


def held_by(*key_sets: str) -> list[Any]:
    """One object per string, holding its letters as keys."""
    return [{key: 1 for key in keys} for keys in key_sets]


def view(documents: list[Any], flagged: tuple[int, ...] = ()) -> View:
    flags = FlagSet()
    for document in flagged:
        flags.flag_document(document)
    return root_view(build_store(documents, 3), flags)


def config(*off: str, **values: Any) -> RunConfiguration:
    return RunConfiguration.resolve({**{f"techniques.{id}": False for id in off}, **values})


def decisions(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == KIND]


def rejected(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["rejected"] if entry["kind"] == KIND]


def brute_force(rows: list[tuple[tuple[str, ...], int]], min_support: int, max_size: int = 8) -> list[tuple[tuple[str, ...], int]]:
    names = sorted({name for fields, _ in rows for name in fields})
    found = []
    for size in range(1, min(max_size, len(names)) + 1):
        for chosen in itertools.combinations(names, size):
            support = sum(count for fields, count in rows if set(chosen) <= set(fields))
            if support >= min_support:
                found.append((chosen, support))
    return canonical(found)


# --- 43.1 Base_Fields ----------------------------------------------------------------------------


def test_base_fields_of_one_variant_and_of_a_family() -> None:
    one = view(held_by("abc", "ab", "abd"))
    assert base_fields(one) == {"a", "b"} == family_base_fields([one])
    other = view(held_by("bx", "by", "b"))
    assert base_fields(other) == {"b"}
    assert family_base_fields([one, other]) == {"b"}
    assert family_base_fields([]) == frozenset()


def test_a_variant_with_no_base_and_a_null_field_and_a_flagged_object() -> None:
    assert base_fields(view(held_by("a", "b"))) == frozenset()
    # A field that holds `null` is present.
    assert base_fields(view([{"a": None, "b": 1}, {"a": 2}])) == {"a"}
    # The flagged object does not hold b: without it b is a Base_Field.
    assert base_fields(view(held_by("ab", "ab", "a"), flagged=(2,))) == {"a", "b"}


def test_every_base_field_is_under_required_before_the_groups_are_written(make_ctx) -> None:
    objects = view(held_by("abxy", "abxy", "ab", "ab"))
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, objects, make_ctx())
    assert set(built.node.kw["required"]) == base_fields(objects)
    with pytest.raises(AssertionError):
        field_groups.emit_groups(built, SchemaNode(kw={"required": ["a"]}), presence(objects), field_groups.Selected())


# --- 43.2 FP-growth ------------------------------------------------------------------------------

TABLE = [(("a", "b"), 5), (("a", "b", "c"), 3), (("c",), 4), ((), 2), (("a", "b", "d", "e"), 2)]


def test_the_transactions_are_the_distinct_non_base_key_sets_with_their_counts() -> None:
    held = presence(view(held_by("kab", "kab", "kabc", "kc", "k", "kab")))
    assert transactions(held) == [((), 1), (("a", "b"), 3), (("a", "b", "c"), 1), (("c",), 1)]
    assert transactions(held, [0, 2, 4]) == [((), 1), (("a", "b"), 1), (("a", "b", "c"), 1)]
    assert transactions(presence(view(held_by("k", "k")))) == []


def test_the_itemsets_of_a_small_table_computed_by_hand() -> None:
    assert fpgrowth(TABLE, 3, 100) == [
        (("a", "b"), 10), (("a",), 10), (("b",), 10), (("c",), 7), (("a", "b", "c"), 3), (("a", "c"), 3), (("b", "c"), 3),
    ]  # fmt: skip
    for least in (1, 2, 3, 4, 8, 11):
        assert fpgrowth(TABLE, least, 1000) == brute_force(TABLE, least)
    # The order of the rows, and rows that repeat a key set, change nothing.
    split = [(("b", "a"), 2), (("a", "b"), 3), *reversed(TABLE[1:])]
    assert fpgrowth(split, 2, 1000) == fpgrowth(TABLE, 2, 1000)


def test_the_support_boundary() -> None:
    rows = [(("a", "b"), 2), (("a",), 1)]
    assert fpgrowth(rows, 2, 10) == [(("a",), 3), (("a", "b"), 2), (("b",), 2)]
    assert fpgrowth(rows, 3, 10) == [(("a",), 3)]
    assert fpgrowth(rows, 4, 10) == []


def test_the_size_limit() -> None:
    rows = [(tuple("abcdefghij"), 3)]
    assert max(len(fields) for fields, _ in fpgrowth(rows, 1, 2000)) == 8  # noqa: PLR2004
    assert fpgrowth(rows, 1, 2000, max_size=2) == brute_force(rows, 1, 2)
    assert [fields for fields, _ in fpgrowth(rows, 1, 3, max_size=2)] == [("a", "b"), ("a", "c"), ("a", "d")]


def test_truncation_keeps_the_first_itemsets_in_canonical_order() -> None:
    full = brute_force(TABLE, 1)
    for most in (1, 2, 5, 9, len(full)):
        found, complete = mine_itemsets(TABLE, 1, most)
        assert found == full[:most] and complete
    # Descending support, then the larger set, then code-point order.
    assert [fields for fields, _ in full[:4]] == [("a", "b"), ("a",), ("b",), ("c",)]


def test_a_search_that_stops_says_so_and_does_not_depend_on_the_order_of_the_rows() -> None:
    rows = [(tuple("abcdefghijklmnopqrstuvwx"), 10), ((), 10), (("a", "y"), 4)]
    found, complete = mine_itemsets(rows, 2, 50)
    assert not complete and len(found) == 50 and all(support == 10 for _, support in found)  # noqa: PLR2004
    assert mine_itemsets(rows[::-1], 2, 50) == (found, False)


# --- 43.3 the code table and the filters ---------------------------------------------------------


def test_two_planted_groups_are_recovered(make_ctx) -> None:
    documents = held_by(*["kabx"] * 6, *["kcdx"] * 5, *["kabcd"] * 4, *["k"] * 5, *["kx"] * 3)
    held = presence(view(documents))
    rows = transactions(held)
    accepted, complete = code_table(rows, fpgrowth(rows, 2, 2000))
    assert complete and {group.fields for group in accepted} >= {("a", "b"), ("c", "d")}
    assert all(group.gain > 0 and group.technique == TECHNIQUE for group in accepted)
    ctx = make_ctx()
    mined = mine_groups(view(documents), held, ctx)
    assert sorted(group.fields for group in mined.groups) == [("a", "b"), ("c", "d")]
    assert mined.sample is None and mined.details["retained"] == 2  # noqa: PLR2004


def test_the_code_table_keeps_an_itemset_only_when_the_length_drops() -> None:
    # a and b are independent: a code for the pair saves nothing.
    rows = [(("a", "b"), 1), (("a",), 1), (("b",), 1), ((), 1)]
    assert code_table(rows, fpgrowth(rows, 1, 100)) == ([], True)
    # Single fields and unknown fields are not candidates, and a spent budget stops the pass.
    rows = [(("a", "b"), 9), ((), 9)]
    assert code_table(rows, [(("a",), 9), (("a", "z"), 9)]) == ([], True)
    assert code_table(rows, [(("a", "b"), 9)], budget=0) == ([], False)
    [group] = code_table(rows, [(("a", "b"), 9)])[0]
    assert (group.fields, group.support) == (("a", "b"), 9) and group.gain > 0


def test_a_candidate_one_object_breaks_is_excluded_and_reported(make_ctx) -> None:
    documents = held_by(*["kab"] * 9, "ka", *["k"] * 6)
    objects, ctx = view(documents), make_ctx()
    held = presence(objects)
    assert violations(held, ("a", "b")) == 1 and violations(held, ("a",)) == 0 and violations(held, ("a", "zz")) == 10  # noqa: PLR2004
    candidate = FieldGroup(("a", "b"), 9, 5.0)
    assert all_or_none([candidate], held, objects, ctx) == []
    [entry] = rejected(ctx)
    assert entry["path"] == "$" and entry["reason"] == PARTIAL
    assert entry["candidate"] == {"variant": 0, "fields": ["a", "b"], "technique": TECHNIQUE}
    assert entry["details"] == {"violating_objects": 1}
    # The whole Technique: the code table accepts the pair, the filter drops it, and nothing is selected.
    ctx = make_ctx()
    assert select_groups(objects, held, ctx).groups == () and len(rejected(ctx)) == 1 and decisions(ctx) == []


def test_the_filter_reads_every_object_and_not_only_the_sample(make_ctx) -> None:
    documents = held_by(*["kab"] * 30, "ka", *["k"] * 30)
    objects = view(documents)
    held = presence(objects)
    for seed in range(4):
        ctx = make_ctx(config(**{"sample.fpgrowth": 12, "seed": seed}))
        mined = mine_groups(objects, held, ctx)
        assert mined.groups == () and (mined.sample.sampled, mined.sample.total) == (12, 61)
        assert mined.details["sampled_objects"] == 12 and mined.details["objects"] == 61  # noqa: PLR2004
        # Whether the sample holds the breaking object or not, the pair it suggests is checked on all 61.
        assert all(entry["details"] == {"violating_objects": 1} for entry in rejected(ctx))


def test_overlapping_candidates_are_resolved_by_gain_and_a_base_field_drops_a_candidate() -> None:
    low, high, other = FieldGroup(("a", "b"), 5, 3.0), FieldGroup(("b", "c"), 5, 7.0), FieldGroup(("d", "e"), 2, 1.0)
    assert well_formed([low, high, other], ()) == [high, other]
    assert well_formed([low, high], ("c",)) == [low]
    assert well_formed([FieldGroup(("a",), 5, 9.0), FieldGroup(("a", "a"), 5, 9.0)], ()) == []
    # Equal gains: the group more objects hold, then the larger, then code-point order.
    tied = [FieldGroup(("x", "y"), 4, 2.0), FieldGroup(("a", "x"), 4, 2.0), FieldGroup(("x", "z"), 6, 2.0)]
    assert well_formed(tied, ()) == [tied[2]] and well_formed(tied[:2], ()) == [tied[1]]


# --- 43.4 selection and emission -----------------------------------------------------------------


def run(documents: list[Any], ctx: Any) -> tuple[Built, Any]:
    objects = view(documents)
    built = Built(SchemaNode(kw={"type": ["object"]}))
    return built, add_dependencies(built, built.node, objects, ctx)


def test_a_group_wins_and_is_written_as_a_clique(make_ctx) -> None:
    ctx = make_ctx()
    documents = held_by(*["kabc"] * 8, *["k"] * 8, *["kx"] * 4, *["kabcx"] * 4)
    built, held = run(documents, ctx)
    assert built.node.kw["required"] == ["k"]
    assert built.node.kw["dependentRequired"] == {"a": ["b", "c"], "b": ["a", "c"], "c": ["a", "b"]}
    [entry] = decisions(ctx)
    assert entry["method"] == "mdl" and json.loads(entry["selected"]) == [["a", "b", "c"]]
    assert [candidate.get("technique") for candidate in entry["candidates"]] == [TECHNIQUE, None]
    assert entry["details"]["variant"] == 0 and entry["details"]["retained"] == 1
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    assert scores[entry["selected"]] < scores["none"]
    # The scores are those of the two subschemas, scored in full.
    plain = record_candidate(view(documents), list(held.fields))
    assert scores["none"] == pytest.approx(ctx.scorer.score(plain, view(documents)).total)
    plain.kw["dependentRequired"] = built.node.kw["dependentRequired"]
    assert scores[entry["selected"]] == pytest.approx(ctx.scorer.score(plain, view(documents)).total)
    records = {name: built.records[ConstraintId(built.node.nid, "dependentRequired", name)] for name in "abc"}
    assert len({id(record) for record in records.values()}) == 1
    record = records["a"]
    assert record.technique == TECHNIQUE and record.resolution.method == "mdl" and record.sample is None
    assert record.details["group"] == ["a", "b", "c"] and record.details["support_count"] == 12  # noqa: PLR2004
    assert (record.support.consistent, record.support.total) == (24, 24)
    # The analyzer's method gives the same groups.
    again = StructureAnalyzer().field_groups(view(documents), frozenset({"k"}), make_ctx())
    assert [group.fields for group in again] == [("a", "b", "c")]


def test_the_empty_set_wins_when_the_group_does_not_pay_for_its_entries(make_ctx) -> None:
    ctx = make_ctx(config(**{"fpgrowth.min_support": 1}))
    documents = held_by("kab", *[f"k{letter}" for letter in "cdefghijlmnopqrstuvwxyz"], "k")
    held = presence(view(documents))
    assert [group.fields for group in mine_groups(view(documents), held, make_ctx(config(**{"fpgrowth.min_support": 1}))).groups] == [("a", "b")]
    built, _ = run(documents, ctx)
    assert "dependentRequired" not in built.node.kw
    [entry] = decisions(ctx)
    assert entry["method"] == "mdl" and entry["selected"] == "none"
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    assert scores["none"] < scores['[["a","b"]]']
    assert not any(constraint.keyword == "dependentRequired" for constraint in built.records)


def test_with_mdl_selection_off_the_retained_set_is_selected_by_priority(make_ctx) -> None:
    ctx = make_ctx(config("decide.mdl", "structure.hybrid_record_map", **{"fpgrowth.min_support": 1}))
    built, _ = run(held_by("kab", *[f"k{letter}" for letter in "cdefghijlmnopqrstuvwxyz"], "k"), ctx)
    assert built.node.kw["dependentRequired"] == {"a": ["b"], "b": ["a"]}
    [entry] = decisions(ctx)
    assert entry["method"] == "priority" and entry["details"]["fallback"] == {"technique": "decide.mdl", "reason": "disabled"}


def test_a_rule_joins_the_entry_of_a_field_group(make_ctx, tmp_path: Path) -> None:
    thresholds = {"cooccur.min_support": {"value": 1}, "cooccur.min_confidence": {"value": 0.5}}
    ctx = make_ctx(bundle=write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds=thresholds))
    # x and y come and go together, and every object with them holds b; b also occurs alone.
    documents = held_by(*["kxyb"] * 10, *["kb"] * 6, *["k"] * 8)
    built, _ = run(documents, ctx)
    assert built.node.kw["dependentRequired"] == {"x": ["b", "y"], "y": ["x"]}
    merged = built.records[ConstraintId(built.node.nid, "dependentRequired", "x")]
    assert merged.technique == TECHNIQUE and merged.details["group"] == ["x", "y"]
    assert [rule["consequent"] for rule in merged.details["cooccurrence"]["rules"]] == ["b"]
    alone = built.records[ConstraintId(built.node.nid, "dependentRequired", "y")]
    assert alone.technique == TECHNIQUE and "cooccurrence" not in alone.details
    # The clique is given: no rule repeats x -> y or y -> x, and y -> b follows from y -> x and x -> b.
    selected = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "cooccurrence_rule" and entry["selected"] == "rule"]
    assert {(entry["details"]["antecedent"], entry["details"]["consequent"]) for entry in selected} >= {("x", "b")}


def test_the_fallback_behavior_selects_no_groups_and_records_itself(make_ctx) -> None:
    ctx = make_ctx(config(TECHNIQUE, "rules.cooccurrence"))
    built, held = run(held_by(*["kabc"] * 8, *["k"] * 8), ctx)
    assert built.node.kw == {"type": ["object"], "required": ["k"]} and held.optional == ("a", "b", "c")
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"], entry["path"]) == ("fallback", "none", "$")
    assert entry["details"] == {"variant": 0, "fallback": {"technique": TECHNIQUE, "reason": "disabled"}}
    assert all(constraint.keyword == "required" for constraint in built.records)
    # Where fewer than two fields are optional the Decision_Point does not arise, on or off.
    for made in (make_ctx(config(TECHNIQUE)), make_ctx()):
        run(held_by("ka", "k", "ka"), made)
        assert decisions(made) == []


def test_the_technique_is_registered_as_implemented_and_super_linear(make_ctx) -> None:
    ctx = make_ctx()
    spec = ctx.registry.get(TECHNIQUE)
    assert spec.implemented and spec.default_enabled and spec.superlinear and spec.sample_param == "sample.fpgrowth"
    assert ctx.in_effect(TECHNIQUE, KIND) == (True, None)
    assert ctx.resources.value("fpgrowth.min_support") == 2 and ctx.resources.value("fpgrowth.max_itemsets") == 2000  # noqa: PLR2004
