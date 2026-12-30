"""Pattern induction: atoms and profiles, rungs and candidates, Document_Support, selection, and Map keys (task 42)."""

from __future__ import annotations

import json
import random
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_from_document, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide import relax
from jsinfer.decide.relax import FailureGroup
from jsinfer.decide.support import pattern_support
from jsinfer.mdl.scorer import MDLScorer
from jsinfer.pipeline.infer import infer as run_inference
from jsinfer.structure.record_map import map_node, record_or_map
from jsinfer.values import induction as P
from jsinfer.values import patterns
from jsinfer.values.inferrer import ValueInferrer
from jsinfer.values.induction import EXACT, LETTERS, LETTERS_AND_DIGITS, OBSERVED, PLUS, RANGE, Atom, Induced, Rung
from jsinfer.values.patterns import ALNUM, ALPHA, DIGIT, LOWER, UPPER

SCORER = MDLScorer()
ROOT: tuple = ()


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def config(**settings: Any) -> RunConfiguration:
    return RunConfiguration.resolve({"workers": 1, **settings}, None)


def off(*ids: str) -> RunConfiguration:
    return config(**{f"techniques.{id}": False for id in ids})


def printed(strings: list[str], rung: Rung) -> str | None:
    ast = P.induce_at(strings, rung, SCORER)
    return None if ast is None else P.print_pattern(ast)


def scalar(ctx: Any, documents: list[Any]) -> Any:
    return ValueInferrer().infer_scalar(view(documents), ctx)


def induction_entries(ctx: Any) -> list[dict[str, Any]]:
    return [e for e in ctx.report.build()["decisions"] if e["kind"] == "string_constraint" and e["details"].get("step") == "pattern induction"]


# --- 42.1 atoms and profiles ---------------------------------------------------------------------


def test_a_string_splits_into_runs_and_single_literals() -> None:
    assert P.tokenize("") == ()
    assert P.tokenize("-_ ") == (Atom(None, "-"), Atom(None, "_"), Atom(None, " "))
    assert P.tokenize("abCD12e") == (Atom(LOWER, "ab"), Atom(UPPER, "CD"), Atom(DIGIT, "12"), Atom(LOWER, "e"))
    # Astral and non-ASCII characters and every line terminator are literals of one character each.
    assert P.tokenize("a😀é\r\n\u2028٣") == (
        Atom(LOWER, "a"), Atom(None, "😀"), Atom(None, "é"), Atom(None, "\r"), Atom(None, "\n"), Atom(None, "\u2028"), Atom(None, "٣"),
    )  # fmt: skip


def test_strings_of_one_class_sequence_share_a_profile_whatever_their_order() -> None:
    values = ["ab-12", "cd-345", "", "x", "ab-12"]
    found = P.profiles(values)
    assert found == P.profiles(reversed(values))
    assert [(profile.classes, profile.runs, profile.count) for profile in found] == [
        ((), (), 1),
        ((LOWER,), (((1, 1),),), 1),
        ((LOWER, "-", DIGIT), (((2, 2),), ((2, 1), (3, 1))), 2),
    ]
    # At the wider levels neighbouring runs become one run, so a string still splits in one way only.
    assert [profile.classes for profile in P.profiles(["aB1"], LETTERS)] == [(ALPHA, DIGIT)]
    assert [(profile.classes, profile.runs) for profile in P.profiles(["aB1"], LETTERS_AND_DIGITS)] == [((ALNUM,), (((3, 1),),))]


@pytest.mark.parametrize("strings", [["", "a"], ["-_"], ["a😀\n"], ["Ab", "cD"], ["a.b*c", "(x)"]])
def test_every_induced_pattern_is_in_the_fragment_and_matches_its_strings(strings: list[str], make_ctx: Any) -> None:
    ctx = make_ctx()
    for rung in P.rungs(4):
        ast = P.induce_at(strings, rung, SCORER)
        if ast is None:
            continue
        source = P.print_pattern(ast)
        assert patterns.parse_pattern(source) == ast and patterns.normalize(ast) == ast
        assert all(patterns.match(ast, text) is not None and ctx.validator.matches_pattern(source, text) for text in strings)
        assert not ctx.validator.matches_pattern(source, strings[0] + "\n")


def test_a_lone_surrogate_or_no_string_has_no_pattern() -> None:
    assert P.induce_at(["a\ud800"], Rung(OBSERVED, RANGE, 4), SCORER) is None
    assert P.induce_at([], Rung(OBSERVED, RANGE, 4), SCORER) is None


# --- 42.2 rungs, merging, checking, the budget, sampling ------------------------------------------


def test_one_profile_gives_a_candidate_per_rung_in_order_of_generality(make_ctx: Any) -> None:
    ctx = make_ctx()
    found = P.induce(["AB-123", "CD-4567", "EF-12"], ctx, ROOT)
    assert [candidate.pattern for candidate in found.candidates] == [
        "^(?:[A-Z]{2}-[0-9]{2}|[A-Z]{2}-[0-9]{3}|[A-Z]{2}-[0-9]{4})$(?!\\n)",
        "^(?:[A-Z]{2}-[0-9]{2}|[A-Z]{2}-[0-9]{3,4})$(?!\\n)",
        "^(?:[A-Z]{2}-[0-9]{2,4})$(?!\\n)",
        "^(?:[A-Za-z]{2}-[0-9]{2,4})$(?!\\n)",
        "^(?:[0-9A-Za-z]{2}-[0-9A-Za-z]{2,4})$(?!\\n)",
        "^(?:[A-Z]+-[0-9]+)$(?!\\n)",
        "^(?:[A-Za-z]+-[0-9]+)$(?!\\n)",
        "^(?:[0-9A-Za-z]+-[0-9A-Za-z]+)$(?!\\n)",
    ]
    assert [candidate.alternatives for candidate in found.candidates] == [3, 2, 1, 1, 1, 1, 1, 1]
    assert (found.evaluated, found.exhausted, found.discarded, found.sample) == (8, False, [], None)
    assert found.candidates[0].rung == Rung(OBSERVED, EXACT, 4) and found.candidates[-1].rung == Rung(LETTERS_AND_DIGITS, PLUS, 4)
    assert {entry["name"] for entry in ctx.report.build()["resources"]} >= {"patterns.max_alternatives", "patterns.attempt_budget", "sample.patterns"}


def test_more_profiles_than_the_maximum_are_merged_down_or_widened() -> None:
    lengths = ["a", "bb", "ccc", "dddd", "eeeee", "ffffff"]
    # Six vectors of run lengths: the pairs that cost least are merged until four sub-patterns are left.
    assert printed(lengths, Rung(OBSERVED, EXACT, 4)) == "^(?:[a-z]|[a-z]{2}|[a-z]{3,4}|[a-z]{5,6})$(?!\\n)"
    assert printed(lengths, Rung(OBSERVED, EXACT, 1)) == printed(lengths, Rung(OBSERVED, RANGE, 4)) == "^(?:[a-z]{1,6})$(?!\\n)"
    shapes = ["a1", "b-2", "C3", "d_4", "E.5"]
    # Five class sequences cannot be merged at their level: the rung has no Pattern, and no candidate has more than four.
    assert printed(shapes, Rung(OBSERVED, RANGE, 4)) is None and printed(shapes, Rung(OBSERVED, EXACT, 4)) is None
    assert printed(shapes, Rung(LETTERS, RANGE, 4)) == "^(?:[A-Za-z][0-9]|[A-Za-z]-[0-9]|[A-Za-z]\\.[0-9]|[A-Za-z]_[0-9])$(?!\\n)"
    assert printed(shapes, Rung(LETTERS, RANGE, 3)) is None
    many = [str(10**n) for n in range(P.MERGE_LIMIT + 1)]
    assert printed(many, Rung(OBSERVED, EXACT, 4)) is None and printed(many, Rung(OBSERVED, PLUS, 4)) == "^(?:[0-9]+)$(?!\\n)"


def _merged_afresh(groups: list[Any], limit: int) -> list[Any] | None:
    """The merge as it is defined: started again for the limit, the cost of every pair taken in every round."""
    if len(groups) <= limit:
        return groups
    if len({group.skeleton for group in groups}) > limit or len(groups) > P.MERGE_LIMIT:
        return None
    held = [(group, P._cost(group, SCORER)) for group in groups]
    while len(held) > limit:
        best: tuple[float, int, int, Any, float] | None = None
        for i, (a, cost_a) in enumerate(held):
            for j in range(i + 1, len(held)):
                b, cost_b = held[j]
                if a.skeleton != b.skeleton:
                    continue
                union = a.union(b)
                cost = P._cost(union, SCORER)
                if best is None or cost - cost_a - cost_b < best[0]:
                    best = (cost - cost_a - cost_b, i, j, union, cost)
        assert best is not None
        _, i, j, union, cost = best
        held = [entry for index, entry in enumerate(held) if index not in (i, j)]
        held.append((union, cost))
        held.sort(key=lambda entry: entry[0].key)
    return [group for group, _ in held]


def test_one_merge_kept_for_every_limit_gives_the_groups_of_a_merge_started_afresh() -> None:
    rng = random.Random(42)
    for case in range(60):
        size = rng.randrange(1, 70)
        if case % 3 == 0:
            strings = ["a" * rng.randrange(1, 9) + "-" + "1" * rng.randrange(1, 9) for _ in range(size)]
        elif case % 3 == 1:
            strings = [rng.choice(["x", "Y2", "z-"]) * rng.randrange(1, 6) + "7" * rng.randrange(0, 7) for _ in range(size)]
        else:
            strings = ["q" * rng.randrange(1, 80) for _ in range(size)]
        groups = P._groups(sorted(set(strings)), OBSERVED, by_lengths=True)
        merger = P.Merger(groups, SCORER)
        for limit in rng.sample(range(1, 9), 8):  # asked in any order, and a limit asked twice
            expected = _merged_afresh(groups, limit)
            for found in (merger.at(limit), merger.at(limit), P.Merger(groups, SCORER).at(limit)):
                assert (found is None) == (expected is None)
                assert found is None or [(g.key, g.skeleton) for g in found] == [(g.key, g.skeleton) for g in expected]


def test_the_exact_rungs_of_one_set_of_strings_share_the_costs_of_their_pairs(monkeypatch: pytest.MonkeyPatch) -> None:
    strings = ["a" * (1 + i % 8) + "-" + "1" * (1 + i // 8) for i in range(P.MERGE_LIMIT)]  # as many vectors of run lengths as are merged
    calls = [0]
    held = P._cost

    def counted(group: Any, scorer: MDLScorer) -> float:
        calls[0] += 1
        return held(group, scorer)

    monkeypatch.setattr(P, "_cost", counted)
    alone = [printed(strings, rung) for rung in P.rungs(4)]
    separate, calls[0] = calls[0], 0
    mergers: dict[int, P.Merger] = {}
    together = [None if (ast := P.induce_at(strings, rung, SCORER, mergers)) is None else P.print_pattern(ast) for rung in P.rungs(4)]
    assert together == alone and alone[0] is not None and alone[0] != alone[3]
    # A pair is costed once: the 64 groups, their 2,016 pairs, and each of the 63 unions with the groups left beside it.
    levels = len({rung.level for rung in P.rungs(4) if rung.mode == EXACT})
    assert calls[0] <= levels * (64 + 64 * 63 // 2 + sum(range(1, 64))) and calls[0] < separate


def test_the_maximum_is_a_resource_parameter(make_ctx: Any) -> None:
    ctx = make_ctx(config(**{"patterns.max_alternatives": 2}))
    found = P.induce(["a1", "b-2", "C3"], ctx, ROOT)
    assert found.candidates and all(candidate.alternatives <= 2 for candidate in found.candidates)
    assert found.candidates[0].pattern == "^(?:[A-Za-z][0-9]|[A-Za-z]-[0-9])$(?!\\n)"


def test_a_candidate_the_validator_does_not_match_is_discarded_and_recorded(make_ctx: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    ctx = make_ctx()
    refused = "^(?:[a-z]{2,3})$(?!\\n)"
    held = ctx.validator.matches_pattern
    monkeypatch.setattr(ctx.validator, "matches_pattern", lambda source, text: held(source, text) and not (source == refused and text == "abc"))
    found = P.induce(["ab", "abc"], ctx, ROOT)
    assert found.discarded == [(refused, 1)] and refused not in [candidate.pattern for candidate in found.candidates]
    (entry,) = ctx.report.build()["rejected"]
    assert (entry["kind"], entry["path"], entry["candidate"], entry["reason"]) == ("pattern", "$", refused, "rejects non-flagged strings")
    assert entry["details"] == {"technique": "values.pattern", "rejected_strings": 1, "rung": Rung(OBSERVED, EXACT, 1).to_json()}


def test_the_budget_ends_induction_after_that_many_candidates(make_ctx: Any) -> None:
    ctx = make_ctx(config(**{"patterns.attempt_budget": 3, "techniques.values.enum_estimation": False}))
    found = P.induce(["AB-123", "CD-4567", "EF-12"], ctx, ROOT)
    assert (found.evaluated, found.exhausted, len(found.candidates)) == (3, True, 3)
    assert found.details(3) == {"candidates_evaluated": 3, "attempt_budget_exhausted": {"budget": 3, "evaluated": 3}}
    # The candidates evaluated so far go to selection, and the decision's entry records the exhausted budget.
    node = scalar(ctx, CODES)
    assert "pattern" in node.node.kw
    assert induction_entries(ctx)[-1]["details"]["attempt_budget_exhausted"] == {"budget": 3, "evaluated": 3}


def test_a_candidate_of_a_sample_is_checked_against_the_strings_left_out(make_ctx: Any) -> None:
    ctx = make_ctx(config(**{"sample.patterns": 5}))
    strings = [f"{n:03d}" for n in range(40)] + ["x"]
    found = P.induce(strings, ctx, ROOT)
    assert found.sample is not None and (found.sample.sampled, found.sample.total) == (5, 41)
    # Whatever five strings were drawn, a candidate is kept only if all 41 match it.
    sampled_x = any(candidate.alternatives == 2 for candidate in found.candidates)
    assert sampled_x or (found.discarded and all(count == 1 for _, count in found.discarded))
    assert all(ctx.validator.matches_pattern(candidate.pattern, text) for candidate in found.candidates for text in strings)
    again = P.induce(reversed(strings), make_ctx(config(**{"sample.patterns": 5})), ROOT)
    assert (again.candidates, again.discarded) == (found.candidates, found.discarded)  # the seed fixes the sample


# --- 42.3 Document_Support -----------------------------------------------------------------------


def candidates_of(ctx: Any, held: dict[int, list[str]]) -> list[Induced]:
    return P.induce({text for strings in held.values() for text in strings}, ctx, ROOT).candidates


def test_strings_of_one_document_withhold_every_candidate(make_ctx: Any) -> None:
    ctx = make_ctx()
    held = {7: ["ab", "cd"]}
    found = pattern_support(held, candidates_of(ctx, held), ctx)
    assert found and all(facts == {"documents": 1, "fold": 0, "held_out": 2, "unmatched": 2} for facts in found.values())


def test_documents_with_the_same_strings_leave_nothing_to_hold_out(make_ctx: Any) -> None:
    ctx = make_ctx()
    held = {0: ["ab", "cd"], 1: ["cd", "ab"]}
    found = pattern_support(held, candidates_of(ctx, held), ctx)
    assert found and all(facts == {"documents": 2, "held_out": 0, "untested": True} for facts in found.values())


def test_a_held_out_string_breaks_the_exact_rung_and_not_the_plus_rung(make_ctx: Any) -> None:
    ctx = make_ctx()
    held = {0: ["AB-12"], 1: ["CD-34"], 2: ["EF-567"], 3: ["GH-12"]}
    found = pattern_support(held, candidates_of(ctx, held), ctx)
    exact, plus = "^(?:[A-Z]{2}-[0-9]{2,3})$(?!\\n)", "^(?:[A-Z]+-[0-9]+)$(?!\\n)"
    # Without the document of EF-567 the exact lengths are two digits, which it does not match.
    assert found[exact] == {"documents": 4, "fold": 2, "held_out": 1, "unmatched": 1}
    assert found[plus] is None
    # With a second document of each length, every fold's Pattern covers what the fold holds.
    more = {**held, 4: ["IJ-890"], 5: ["KL-555"], 6: ["MN-77"], 7: ["OP-66"]}
    assert pattern_support(more, candidates_of(ctx, more), ctx)[exact] is None


def test_the_folds_do_not_depend_on_the_order_or_the_index_of_the_documents(make_ctx: Any) -> None:
    ctx = make_ctx()
    strings = [["AB-12"], ["CD-34", "X"], ["EF-567"], ["GH-12"], ["a-1"]]
    held = dict(enumerate(strings))
    permuted = {index + 10: strings[at] for index, at in enumerate([3, 0, 4, 2, 1])}
    candidates = candidates_of(ctx, held)
    assert pattern_support(held, candidates, ctx) == pattern_support(permuted, candidates, ctx)
    rows = view([text for held_by in strings for text in held_by])  # one document per string
    assert set(pattern_support(rows, candidates, ctx)) == {candidate.pattern for candidate in candidates}


# --- 42.4 selection ------------------------------------------------------------------------------

CODES = ["AB-123", "CD-456", "EF-789", "GH-012", "IJ-345", "KL-678"]


def test_an_induced_pattern_is_selected_and_recorded(make_ctx: Any) -> None:
    ctx = make_ctx(off("values.enum_estimation"))
    found = scalar(ctx, CODES)
    assert node_to_document(found.node) == {"type": ["string"], "pattern": "^(?:[A-Z]{2}-[0-9]{3})$(?!\\n)"}
    record = found.records["pattern"]
    assert record.technique == "values.pattern" and record.resolution.method == "mdl" and record.sample is None
    assert record.details == {"pattern_fragment": True, "rung": Rung(OBSERVED, EXACT, 4).to_json(), "sub_patterns": 1}
    listed = {candidate.outcome: candidate.score for candidate in record.resolution.candidates}
    assert "none" in listed and all(score >= listed[record.resolution.selected] for score in listed.values())
    assert all(ctx.validator.matches_pattern(found.node.kw["pattern"], text) for text in CODES)


def test_equal_lengths_go_to_no_pattern_and_then_to_fewer_sub_patterns(make_ctx: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.mdl.scorer import Score

    ctx = make_ctx(off("values.enum_estimation"))
    monkeypatch.setattr(ctx.scorer, "score", lambda node, rows, **given: Score(1.0, 1.0, 0.0, 0, len(rows)))
    assert "pattern" not in scalar(ctx, CODES).node.kw
    assert induction_entries(ctx)[-1]["selected"] == "none"
    # Among the Patterns alone, the one of fewer sub-patterns wins a tie.
    documents = ["ab", "cd", "abc", "cde", "ef", "efg"]
    monkeypatch.setattr(ctx.scorer, "score", lambda node, rows, **given: Score(2.0 if "pattern" not in node.kw else 1.0, 1.0, 0.0, 0, len(rows)))
    found = scalar(ctx, documents)
    offered = [candidate["outcome"] for candidate in induction_entries(ctx)[-1]["candidates"]]
    assert "pattern: ^(?:[a-z]{2}|[a-z]{3})$(?!\\n)" in offered
    assert found.node.kw["pattern"] == "^(?:[a-z]{2,3})$(?!\\n)"


def test_a_format_or_a_closed_enum_leaves_no_induced_pattern(make_ctx: Any) -> None:
    ctx = make_ctx(off("values.enum_estimation"))
    dates = scalar(ctx, ["2024-01-02", "2024-03-04", "2024-05-06", "2023-11-30"] * 3)
    assert dates.node.kw.get("format") == "date" and "pattern" not in dates.node.kw
    ctx = make_ctx()
    closed = scalar(ctx, ["red", "green", "blue"] * 20)
    assert closed.closed_enum and "pattern" not in closed.node.kw
    assert induction_entries(ctx) == []


def test_a_disabled_technique_induces_nothing_and_records_its_fallback(make_ctx: Any) -> None:
    ctx = make_ctx(off("values.pattern", "values.enum_estimation"))
    found = scalar(ctx, CODES)
    assert node_to_document(found.node) == {"type": ["string"], "minLength": 6}
    (entry,) = induction_entries(ctx)
    assert (entry["method"], entry["selected"], entry["details"]["fallback"]) == ("fallback", "none", {"technique": "values.pattern", "reason": "disabled"})
    # A Pattern of latent-type detection is emitted as before.
    decimals = ["12.5", "7.25", "0.5", "300.125"] * 30
    assert scalar(ctx, decimals).node.kw == scalar(make_ctx(off("values.enum_estimation")), decimals).node.kw
    # With no serving Technique enabled, the one entry names the first of them.
    none = make_ctx(off("values.pattern", "values.format", "values.latent_type", "values.enum_estimation"))
    scalar(none, CODES)
    (entry,) = [e for e in none.report.build()["decisions"] if e["kind"] == "string_constraint"]
    assert entry["details"]["fallback"] == {"technique": "values.latent_type", "reason": "disabled"}


def test_withheld_candidates_take_no_part_and_are_listed(make_ctx: Any) -> None:
    ctx = make_ctx(off("values.enum_estimation"))
    found = scalar(ctx, [["AB-123", "CD-456", "EF-789"]])  # one document holds every string
    strings = ValueInferrer().infer_scalar(view([["AB-123", "CD-456", "EF-789"]]).elements(), ctx)
    assert "pattern" not in found.node.kw and "pattern" not in strings.node.kw
    (entry,) = induction_entries(ctx)
    assert entry["selected"] == "none" and [candidate["outcome"] for candidate in entry["candidates"]] == ["none"]
    assert len(entry["details"]["withheld"]) == entry["details"]["candidates_evaluated"] > 0
    assert all(held["facts"]["documents"] == 1 and held["technique"] == "values.pattern" for held in entry["details"]["withheld"])


def test_a_failed_pattern_is_re_induced_and_recorded_as_shown_by_the_next_pass(make_ctx: Any) -> None:
    ctx = make_ctx()
    assert P.reinduce(["AB-12", "CD-345"], ctx) == "^(?:[A-Z]{2}-[0-9]{2,3})$(?!\\n)"
    assert P.reinduce(["a\ud800"], ctx) is None and ctx.report.build()["rejected"] == []
    old = "^(?:[A-Z]{2}-[0-9]{2})$(?!\\n)"
    model = SchemaModel(node_from_document({"type": "string", "pattern": old}))
    group = FailureGroup("", "pattern", None, model.root.nid, ((1, "CD-345"),))
    offered = relax.candidates(group, model, ctx, instances=lambda nid: ["AB-12"], inducer=lambda strings: P.reinduce(strings, ctx))
    assert [candidate.kind for candidate in offered] == ["re-induce ^(?:[A-Z]{2}-[0-9]{2,3})$(?!\\n)", "remove"]
    assert offered[0].reinduced and not offered[1].reinduced
    # In a run: a model whose Pattern rejects a string is relaxed by re-induction, kind (b).
    documents = [{"code": text} for text in ["AB-12", "CD-34", "EF-56", "GH-78", "IJ-345", "KL-901", "MN-23", "OP-456"]]
    from tests.pipeline_runs import run  # noqa: PLC0415

    def narrow(model: SchemaModel) -> None:
        node = model.root.kw["properties"]["code"]
        record = model.provenance.pop(next(constraint for constraint in model.provenance if constraint.nid == node.nid and constraint.keyword == "pattern"))
        node.kw["pattern"] = old
        from jsinfer.core.schema_model import ConstraintId  # noqa: PLC0415

        model.provenance[ConstraintId(node.nid, "pattern")] = record

    result = run(documents, {"workers": 1}, {}, change=narrow).result
    assert json.loads(result.schema_bytes)["properties"]["code"]["pattern"] == "^(?:[A-Z]{2}-[0-9]{2,3})$(?!\\n)"
    (change,) = [entry for entry in result.report["soundness"] if entry["kind"] == "relaxation"]
    assert change["monotonicity"] == "next-pass" and change["keyword"] == "pattern"


# --- 42.5 the keys of a Map ----------------------------------------------------------------------


def map_of(ctx: Any, documents: list[Any]) -> Any:
    rows = view(documents)
    outcome = record_or_map(rows, ctx)
    assert outcome.kind == "map"
    return map_node(rows, outcome, ctx)


def keyed(keys: list[str], per_document: int = 2) -> list[dict[str, int]]:
    return [{key: index for key in keys[at : at + per_document]} for index, at in enumerate(range(0, len(keys), per_document))]


UUIDS = [f"{n:08x}-0000-4000-8000-{n * 7919:012x}" for n in range(1, 41)]
DATE_KEYS = [f"2024-{month:02d}-{day:02d}" for month in range(1, 11) for day in (3, 17, 28, 9)]
ID_KEYS = [f"u{n:04d}" for n in range(100, 140)]


def test_uuid_and_date_keys_get_a_key_format(make_ctx: Any) -> None:
    for keys, name in ((UUIDS, "uuid"), (DATE_KEYS, "date")):
        ctx = make_ctx()
        built = map_of(ctx, keyed(keys))
        names = built.node.kw["propertyNames"]
        assert node_to_document(names) == {"format": name}
        outer, inner = (next(record for constraint, record in built.records.items() if (constraint.nid, constraint.keyword) == at) for at in ((built.node.nid, "propertyNames"), (names.nid, "format")))  # fmt: skip
        assert outer is inner and outer.technique == "values.format" and (outer.support.total, outer.support.consistent) == (40, 40)
        assert all(ctx.validator.satisfies_format(name, key) for key in keys)


def test_patterned_keys_get_an_induced_key_pattern(make_ctx: Any) -> None:
    ctx = make_ctx()
    built = map_of(ctx, keyed(ID_KEYS))
    names = built.node.kw["propertyNames"]
    assert node_to_document(names) == {"pattern": "^(?:[a-z][0-9]{4})$(?!\\n)"}
    record = next(record for constraint, record in built.records.items() if constraint.nid == names.nid)
    assert record.technique == "values.pattern" and record.details["pattern_fragment"] is True and record.support.total == 40
    assert all(ctx.validator.matches_pattern(names.kw["pattern"], key) for key in ID_KEYS)


def test_keys_with_no_common_shape_or_of_one_label_get_no_property_names(make_ctx: Any) -> None:
    shapeless = ["a b", "C-1", "d_e.f", "12:30", "x/y", "(z)", "é", "Q?", "w w w", "#7", "k=v", "~", "a,b", "[0]", "50%", "p+q"] * 1
    ctx = make_ctx()
    assert "propertyNames" not in map_of(ctx, keyed(shapeless + [f"{key}!" for key in shapeless] + [f"<{key}>" for key in shapeless])).node.kw
    # Single-label keys satisfy `hostname` and are no evidence of it: no key Format, and here a Pattern instead.
    words = [f"{a}{b}{c}" for a in "abcd" for b in "efgh" for c in "ijk"][:40]
    ctx = make_ctx(off("values.pattern"))
    assert "propertyNames" not in map_of(ctx, keyed(words)).node.kw


def test_the_keys_of_a_flagged_object_do_not_count(make_ctx: Any) -> None:
    ctx = make_ctx()
    documents = [*keyed(ID_KEYS), {"NOT AN ID": 1, "nor this": 2}]
    store = build_store(documents, 3)
    flags = FlagSet()
    flags.flag_document(len(documents) - 1)
    rows = root_view(store, flags)
    outcome = record_or_map(rows, ctx)
    built = map_node(rows, outcome, ctx)
    assert node_to_document(built.node.kw["propertyNames"]) == {"pattern": "^(?:[a-z][0-9]{4})$(?!\\n)"}
    record = next(record for constraint, record in built.records.items() if constraint.keyword == "propertyNames")
    assert (record.support.total, record.support.consistent) == (40, 40)


def test_each_disabled_technique_leaves_its_key_constraint_out(make_ctx: Any) -> None:
    assert node_to_document(map_of(make_ctx(off("values.format")), keyed(DATE_KEYS)).node.kw["propertyNames"]) == {
        "pattern": "^(?:[0-9]{4}-[0-9]{2}-[0-9]{2})$(?!\\n)"
    }
    assert "propertyNames" not in map_of(make_ctx(off("values.pattern")), keyed(ID_KEYS)).node.kw
    ctx = make_ctx(off("values.pattern", "values.format"))
    assert "propertyNames" not in map_of(ctx, keyed(DATE_KEYS)).node.kw
    (entry,) = induction_entries(ctx)
    assert entry["details"]["fallback"] == {"technique": "values.pattern", "reason": "disabled"}


def test_a_run_emits_the_key_constraint_with_one_record_for_both_pointers() -> None:
    result = run_inference([{"by": row} for row in keyed(ID_KEYS)])
    document = json.loads(result.schema_bytes)
    assert document["properties"]["by"]["propertyNames"] == {"pattern": "^(?:[a-z][0-9]{4})$(?!\\n)"}
    explained = json.loads(result.explanation_bytes)["records"]
    outer, inner = explained["/properties/by/propertyNames"], explained["/properties/by/propertyNames/pattern"]
    assert outer == inner and outer["technique"] == "values.pattern" and outer["support"] == {"consistent": 40, "total": 40, "ratio": 1.0}
