"""Base_Fields and Field_Groups: FP-growth, the code table, the factorization, the filters, selection and emission (tasks 43.1 to 43.4, 59.1, 59.2)."""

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
from jsinfer.mdl.scorer import MDLScorer
from jsinfer.structure import field_groups
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.field_groups import (
    BMF,
    KIND,
    PARTIAL,
    TECHNIQUE,
    FieldGroup,
    add_dependencies,
    all_or_none,
    base_fields,
    candidate_tiles,
    canonical,
    code_table,
    factor_groups,
    factorize,
    family_base_fields,
    fpgrowth,
    mine_groups,
    mine_itemsets,
    select_groups,
    transactions,
    unbroken_parts,
    violations,
    well_formed,
)
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import record_candidate
from tests.conftest import write_bundle

_numbers = itertools.count()
SCORER = MDLScorer()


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
    # The whole step: each Technique accepts the pair, the filter drops it and reports it under that Technique, and nothing is selected.
    ctx = make_ctx()
    assert select_groups(objects, held, ctx).groups == () and decisions(ctx) == []
    assert sorted(entry["candidate"]["technique"] for entry in rejected(ctx)) == [BMF, TECHNIQUE]
    assert all(entry["candidate"]["fields"] == ["a", "b"] and entry["details"] == {"violating_objects": 1} for entry in rejected(ctx))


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


# --- 59.1 Boolean matrix factorization -----------------------------------------------------------

PLANTED = [(("a", "b", "x"), 6), (("c", "d", "x"), 5), (("a", "b", "c", "d"), 4), ((), 5), (("x",), 3)]
PLANTED_DOCUMENTS = held_by(*["kabx"] * 6, *["kcdx"] * 5, *["kabcd"] * 4, *["k"] * 5, *["kx"] * 3)


def factors_of(rows: list[tuple[tuple[str, ...], int]], **limits: int) -> tuple[list[FieldGroup], bool]:
    return factorize(rows, candidate_tiles(rows)[0], SCORER, **limits)


def length(rows: list[tuple[tuple[str, ...], int]], factors: list[FieldGroup]) -> float:
    """The description length of the matrix of the rows under the factors, from the rows alone."""
    names = sorted({name for fields, _ in rows for name in fields})
    objects = sum(count for _, count in rows)
    tiles = [(len(factor.fields), sum(count for fields, count in rows if set(factor.fields) <= set(fields))) for factor in factors]
    residual = []
    for name in names:
        present = sum(count for fields, count in rows if name in fields)
        under = sum(count for fields, count in rows if any(name in factor.fields and set(factor.fields) <= set(fields) for factor in factors))
        residual.append((present - under, objects - present))
    return SCORER.factor_bits(len(names), objects, tiles, residual)


def test_the_candidate_tiles_are_the_distinct_key_sets_and_what_two_of_them_share() -> None:
    assert candidate_tiles(TABLE) == ([("a", "b"), ("a", "b", "c"), ("a", "b", "d", "e"), ("c",)], True)
    assert candidate_tiles(PLANTED)[0] == [("a", "b"), ("a", "b", "c", "d"), ("a", "b", "x"), ("c", "d"), ("c", "d", "x"), ("x",)]
    # Of more distinct key sets than the limit, those most objects hold are read, and the result says so.
    assert candidate_tiles(TABLE, limit=4) == candidate_tiles(TABLE)
    assert candidate_tiles(TABLE, limit=2) == ([("a", "b"), ("c",)], False)
    assert candidate_tiles(TABLE, limit=3) == ([("a", "b"), ("a", "b", "c"), ("c",)], False)
    assert candidate_tiles([((), 4)]) == ([], True) == candidate_tiles([])


def test_two_planted_groups_are_the_factors(make_ctx) -> None:
    assert transactions(presence(view(PLANTED_DOCUMENTS))) == sorted(PLANTED)
    factors, complete = factors_of(PLANTED)
    assert complete and [(factor.fields, factor.support, factor.technique) for factor in factors] == [(("a", "b"), 10, BMF), (("c", "d"), 9, BMF)]
    # With no factor the matrix costs what its fields cost as optional properties, and each gain is the drop of one step.
    before = length(PLANTED, [])
    assert before == pytest.approx(SCORER.presence_bits(view(PLANTED_DOCUMENTS), ["k"]))
    assert factors[0].gain == pytest.approx(before - length(PLANTED, factors[:1])) and factors[0].gain > factors[1].gain > 0
    assert factors[1].gain == pytest.approx(length(PLANTED, factors[:1]) - length(PLANTED, factors))
    # No other tile lowers the length of the two.
    for tile in candidate_tiles(PLANTED)[0]:
        assert length(PLANTED, [*factors, FieldGroup(tile, 0, 0.0, BMF)]) >= length(PLANTED, factors)
    mined = factor_groups(view(PLANTED_DOCUMENTS), presence(view(PLANTED_DOCUMENTS)), make_ctx())
    assert sorted(group.fields for group in mined.groups) == [("a", "b"), ("c", "d")] and mined.sample is None
    assert mined.details == {"tiles": 6, "factors": 2, "partial": 0, "retained": 2}


def test_no_factor_lowers_the_length_of_a_matrix_of_noise(make_ctx) -> None:
    # a and b are independent: a tile for the pair saves nothing.
    assert factors_of([(("a", "b"), 1), (("a",), 1), (("b",), 1), ((), 1)]) == ([], True)
    # Every combination of five fields, each held by one object: no tile pays for itself.
    names = "abcde"
    rows = [(tuple(name for at, name in enumerate(names) if row >> at & 1), 1) for row in range(32)]
    assert len(candidate_tiles(rows)[0]) == 31 and factors_of(rows) == ([], True)  # noqa: PLR2004
    documents = [{"k": 1, **dict.fromkeys(fields, 1)} for fields, _ in rows]
    ctx = make_ctx(config(TECHNIQUE))
    objects = view(documents)
    mined = factor_groups(objects, presence(objects), ctx)
    assert mined.groups == () and mined.details == {"tiles": 31, "factors": 0, "partial": 0, "retained": 0}
    assert select_groups(objects, presence(objects), ctx).groups == () and decisions(ctx) == [] and rejected(ctx) == []
    # A tile that is one field, a tile no object holds, and a tile with an unknown field are no factors.
    assert factorize(PLANTED, [("x",), ("a", "c", "x"), ("a", "zz"), ()], SCORER) == ([], True)


def test_the_factors_do_not_depend_on_the_order_of_the_rows() -> None:
    expected = factors_of(PLANTED)
    for order in itertools.permutations(PLANTED):
        assert factors_of(list(order)) == expected
    # Rows that repeat a key set, and fields listed in another order, change nothing.
    split = [(("b", "a", "x"), 2), (("x", "a", "b"), 4), *reversed(PLANTED[1:])]
    assert factors_of(split) == expected and candidate_tiles(split) == candidate_tiles(PLANTED)
    # The objects in any order give the same transactions, and so the same factors.
    for seed in range(5):
        shuffled = [PLANTED_DOCUMENTS[at] for at in sorted(range(len(PLANTED_DOCUMENTS)), key=lambda at: (at * (seed + 7)) % 23)]
        assert factors_of(transactions(presence(view(shuffled)))) == expected


def test_a_search_out_of_budget_stops_with_the_factors_it_has() -> None:
    whole, _ = factors_of(PLANTED)
    assert factors_of(PLANTED, budget=0) == ([], False)
    # The first step looks at the six tiles, the second at the five that are left.
    assert factors_of(PLANTED, budget=6) == (whole[:1], False) == factors_of(PLANTED, budget=10)
    assert factors_of(PLANTED, budget=11) == (whole, False)
    assert factors_of(PLANTED, budget=15) == (whole, True)


def test_a_group_inside_a_broken_tile_is_found_by_the_second_factorization(make_ctx) -> None:
    # x and y come and go together, and every object with them holds b; b also occurs alone.
    documents = held_by(*["kxyb"] * 10, *["kb"] * 6, *["k"] * 8)
    objects, ctx = view(documents), make_ctx()
    held = presence(objects)
    rows = transactions(held)
    assert [factor.fields for factor in factors_of(rows)[0]] == [("b", "x", "y")]
    assert unbroken_parts([("b", "x", "y"), ("b",), ("x", "y")], held) == [("x", "y")]
    assert unbroken_parts([("b",), ("b", "x")], held) == []
    mined = factor_groups(objects, held, ctx)
    assert [(group.fields, group.support, group.technique) for group in mined.groups] == [(("x", "y"), 10, BMF)]
    assert mined.details == {"tiles": 2, "factors": 1, "partial": 1, "retained": 1}
    [entry] = rejected(ctx)
    assert entry["candidate"] == {"variant": 0, "fields": ["b", "x", "y"], "technique": BMF} and entry["details"] == {"violating_objects": 6}
    assert (entry["path"], entry["reason"]) == ("$", PARTIAL)


def test_the_factorization_samples_and_its_filter_reads_every_object(make_ctx) -> None:
    documents = held_by(*["kab"] * 30, "ka", *["k"] * 30)
    objects = view(documents)
    held = presence(objects)
    for seed in range(4):
        ctx = make_ctx(config(**{"sample.bmf": 12, "seed": seed}))
        mined = factor_groups(objects, held, ctx)
        assert mined.groups == () and (mined.sample.sampled, mined.sample.total) == (12, 61)
        assert mined.details["sampled_objects"] == 12 and mined.details["objects"] == 61  # noqa: PLR2004
        # Whether the sample holds the breaking object or not, the pair it suggests is checked on all 61.
        assert all(entry["details"] == {"violating_objects": 1} and entry["candidate"]["technique"] == BMF for entry in rejected(ctx))
        again = factor_groups(objects, held, make_ctx(config(**{"sample.bmf": 12, "seed": seed})))
        assert again == mined
    # A sample of all but one object of a whole group: the group is retained and its record says what was sampled.
    documents = held_by(*["kab"] * 30, *["k"] * 30)
    ctx = make_ctx(config(TECHNIQUE, **{"sample.bmf": 59}))
    built, _ = run(documents, ctx)
    assert built.node.kw["dependentRequired"] == {"a": ["b"], "b": ["a"]}
    record = built.records[ConstraintId(built.node.nid, "dependentRequired", "a")]
    assert record.technique == BMF and (record.sample.sampled, record.sample.total) == (59, 60)
    assert (record.support.consistent, record.support.total) == (60, 60) and record.details["support_count"] == 30  # noqa: PLR2004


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
    # The factorization retains the same set, which is offered once, by the Technique first in the priority order.
    assert [candidate.get("technique") for candidate in entry["candidates"]] == [TECHNIQUE, None]
    assert entry["details"]["variant"] == 0 and entry["details"][TECHNIQUE]["retained"] == 1 == entry["details"][BMF]["retained"]
    assert entry["details"][TECHNIQUE]["outcome"] == entry["selected"] == entry["details"][BMF]["outcome"]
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
    ctx = make_ctx(config(TECHNIQUE, BMF, "rules.cooccurrence"))
    built, held = run(held_by(*["kabc"] * 8, *["k"] * 8), ctx)
    assert built.node.kw == {"type": ["object"], "required": ["k"]} and held.optional == ("a", "b", "c")
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"], entry["path"]) == ("fallback", "none", "$")
    assert entry["details"] == {"variant": 0, "fallback": {"technique": TECHNIQUE, "reason": "disabled"}}
    assert all(constraint.keyword == "required" for constraint in built.records)
    # Where fewer than two fields are optional the Decision_Point does not arise, on or off.
    for made in (make_ctx(config(TECHNIQUE, BMF)), make_ctx()):
        run(held_by("ka", "k", "ka"), made)
        assert decisions(made) == []


def test_the_technique_is_registered_as_implemented_and_super_linear(make_ctx) -> None:
    ctx = make_ctx()
    spec = ctx.registry.get(TECHNIQUE)
    assert spec.implemented and spec.default_enabled and spec.superlinear and spec.sample_param == "sample.fpgrowth"
    assert ctx.in_effect(TECHNIQUE, KIND) == (True, None)
    assert ctx.resources.value("fpgrowth.min_support") == 2 and ctx.resources.value("fpgrowth.max_itemsets") == 2000  # noqa: PLR2004


# --- 59.2 the factorization at the Decision_Point ------------------------------------------------


def test_with_only_the_factorization_enabled_its_set_is_selected(make_ctx) -> None:
    ctx = make_ctx(config(TECHNIQUE))
    assert ctx.in_effect(BMF, KIND) == (True, None) and ctx.in_effect(TECHNIQUE, KIND)[0] is False
    documents = held_by(*["kabc"] * 8, *["k"] * 8, *["kx"] * 4, *["kabcx"] * 4)
    built, held = run(documents, ctx)
    assert built.node.kw["dependentRequired"] == {"a": ["b", "c"], "b": ["a", "c"], "c": ["a", "b"]}
    [entry] = decisions(ctx)
    assert entry["method"] == "mdl" and json.loads(entry["selected"]) == [["a", "b", "c"]]
    assert [candidate.get("technique") for candidate in entry["candidates"]] == [BMF, None]
    assert entry["details"] == {"variant": 0, BMF: {"tiles": 3, "factors": 1, "partial": 0, "retained": 1, "outcome": entry["selected"]}, "confidence": entry["details"]["confidence"]}
    # The scores are those of the two subschemas, scored in full.
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    plain = record_candidate(view(documents), list(held.fields))
    assert scores["none"] == pytest.approx(ctx.scorer.score(plain, view(documents)).total)
    plain.kw["dependentRequired"] = built.node.kw["dependentRequired"]
    assert scores[entry["selected"]] == pytest.approx(ctx.scorer.score(plain, view(documents)).total)
    record = built.records[ConstraintId(built.node.nid, "dependentRequired", "b")]
    assert record.technique == BMF and record.resolution.method == "mdl" and record.sample is None
    assert record.details["group"] == ["a", "b", "c"] and record.details["support_count"] == 12 and record.details["gain_bits"] > 0  # noqa: PLR2004
    # With selection by description length off, the retained set is selected by priority.
    ctx = make_ctx(config(TECHNIQUE, "decide.mdl", "structure.hybrid_record_map"))
    built, _ = run(documents, ctx)
    assert sorted(built.node.kw["dependentRequired"]) == ["a", "b", "c"] and decisions(ctx)[0]["method"] == "priority"


TEN = "abcdefghij"


def test_with_both_enabled_and_different_sets_the_lowest_description_length_selects(make_ctx) -> None:
    # Ten fields that come and go together. FP-growth mines key sets of at most eight fields; a factor has all ten.
    eight_and_two, ten = '[["a","b","c","d","e","f","g","h"],["i","j"]]', json.dumps([list(TEN)], separators=(",", ":"))
    ctx = make_ctx()
    built, _ = run(held_by(*["k" + TEN] * 40, *["k"] * 40), ctx)
    [entry] = decisions(ctx)
    assert [(candidate.get("technique"), candidate["outcome"]) for candidate in entry["candidates"]] == [(TECHNIQUE, eight_and_two), (BMF, ten), (None, "none")]
    scores = {candidate["outcome"]: candidate["score"] for candidate in entry["candidates"]}
    assert entry["method"] == "mdl" and entry["selected"] == ten and scores[ten] < scores[eight_and_two] < scores["none"]
    assert entry["details"][TECHNIQUE]["outcome"] == eight_and_two and entry["details"][BMF]["outcome"] == ten
    assert built.node.kw["dependentRequired"] == {name: [other for other in TEN if other != name] for name in TEN}
    records = [built.records[ConstraintId(built.node.nid, "dependentRequired", name)] for name in TEN]
    assert len({id(record) for record in records}) == 1 and records[0].technique == BMF and records[0].details["group"] == list(TEN)
    # On a few objects neither set pays for its entries, and no groups are selected.
    ctx = make_ctx()
    built, _ = run(held_by(*["k" + TEN] * 4, *["k"] * 4), ctx)
    [entry] = decisions(ctx)
    assert entry["selected"] == "none" and len(entry["candidates"]) == 3 and "dependentRequired" not in built.node.kw  # noqa: PLR2004
    # Without selection by description length the set of the Technique first in the priority order is selected.
    ctx = make_ctx(config("decide.mdl", "structure.hybrid_record_map"))
    built, _ = run(held_by(*["k" + TEN] * 4, *["k"] * 4), ctx)
    [entry] = decisions(ctx)
    assert (entry["method"], entry["selected"]) == ("priority", eight_and_two)
    assert built.node.kw["dependentRequired"]["i"] == ["j"] and built.node.kw["dependentRequired"]["a"] == list("bcdefgh")
    assert built.records[ConstraintId(built.node.nid, "dependentRequired", "i")].technique == TECHNIQUE


def test_with_one_technique_disabled_the_other_still_resolves_and_with_both_the_fallback_does(make_ctx) -> None:
    documents = held_by(*["kabc"] * 8, *["k"] * 8)
    for off, by in ((TECHNIQUE, BMF), (BMF, TECHNIQUE)):
        ctx = make_ctx(config(off, "rules.cooccurrence"))
        built, _ = run(documents, ctx)
        [entry] = decisions(ctx)
        assert entry["method"] == "mdl" and "fallback" not in entry["details"] and off not in entry["details"]
        assert {record.technique for constraint, record in built.records.items() if constraint.keyword == "dependentRequired"} == {by}
    ctx = make_ctx(config(TECHNIQUE, BMF, "rules.cooccurrence"))
    built, _ = run(documents, ctx)
    assert "dependentRequired" not in built.node.kw
    assert [(entry["method"], entry["selected"]) for entry in decisions(ctx)] == [("fallback", "none")]


def test_the_factorization_is_registered_as_implemented_and_super_linear(make_ctx) -> None:
    ctx = make_ctx()
    spec = ctx.registry.get(BMF)
    assert spec.implemented and spec.default_enabled and spec.superlinear and spec.sample_param == "sample.bmf" and spec.thresholds == ()
    assert ctx.in_effect(BMF, KIND) == (True, None) and ctx.resources.value("sample.bmf") == 20_000  # noqa: PLR2004
    assert ctx.registry.decision_point(KIND).serving == (TECHNIQUE, BMF) and set(field_groups.MINERS) == {TECHNIQUE, BMF}

