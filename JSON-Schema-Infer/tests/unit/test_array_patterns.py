"""Array_Patterns: kinds, candidates, selection, the candidate schema and ``x-array-pattern`` (task 55; Requirements 7.5 to 7.8)."""

from __future__ import annotations

import random
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP
from jsinfer.core.provenance import ProvenanceRecord
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.engine import DecisionEngine
from jsinfer.io.emit import KEYWORD_ORDER, SchemaEmitter
from jsinfer.io.load import load_schema
from jsinfer.mdl.codes import LN0, UNI, U
from jsinfer.mdl.scorer import Score
from jsinfer.structure import arrays as module
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.arrays import (
    ANNOTATION, CHOICE, FLAGGED_ELEMENT, GRAMMAR, GROUP, INTEGER_AND_NUMBER, NOT_A_REPEAT, PATTERN_KIND, PLAIN, PREFIX_HOLDS_TYPE, REFUTED, REPEAT, SAME_SCHEMA,
    TECHNIQUE, TUPLE_FORM, ArrayPattern, array_pattern, candidate_patterns, inexpressible, kind_sequences, matches, pattern_score, select_pattern,
)  # fmt: skip

S, I, N, B, O, A = "string", "integer", "number", "boolean", "object", "array"
STAR = ArrayPattern(REPEAT, body=(I,))
PLUS = ArrayPattern(REPEAT, body=(I,), at_least_once=True)
PREFIXED = ArrayPattern(REPEAT, (S, B), (I,))
PREFIXED_PLUS = ArrayPattern(REPEAT, (S,), (I,), True)
EITHER = ArrayPattern(CHOICE, body=(I, S))
PAIRS = ArrayPattern(GROUP, body=(S, I))
EXACT = ArrayPattern(TUPLE_FORM, (S, I, I))


def view(documents: list[Any], flags: FlagSet | None = None) -> View:
    return root_view(build_store(documents, 3), flags if flags is not None else FlagSet())


# --- 55.1 the pattern type ------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("pattern", "text", "accepted", "refused"),
    [
        (STAR, "integer*", [(), (I,), (I, I, I)], [(S,), (I, S)]),
        (PLUS, "integer+", [(I,), (I, I)], [(), (S,), (I, S)]),
        (PREFIXED, "string boolean integer*", [(S, B), (S, B, I, I)], [(), (S,), (S, I), (S, B, S), (B, S, I)]),
        (PREFIXED_PLUS, "string integer+", [(S, I), (S, I, I)], [(S,), (I,), (S, S, I), ()]),
        (EITHER, "(integer|string)*", [(), (I,), (S, I, I, S)], [(B,), (I, B)]),
        (PAIRS, "(string integer)*", [(), (S, I), (S, I, S, I)], [(S,), (I, S), (S, I, S), (S, I, I, S)]),
        (EXACT, "string integer integer", [(S, I, I)], [(), (S, I), (S, I, I, I), (I, I, S)]),
    ],
)
def test_one_pattern_of_each_form(pattern: ArrayPattern, text: str, accepted: list[tuple[str, ...]], refused: list[tuple[str, ...]]) -> None:
    assert pattern.text == text and all(matches(pattern, kinds) for kinds in accepted) and not any(matches(pattern, kinds) for kinds in refused)
    held = pattern.annotation()
    # The annotation holds the complete pattern: the text, every kind, the prefix and the repetition.
    assert held["pattern"] == text and held["kinds"] == sorted({*pattern.prefix, *pattern.body}) and held["prefix"] == list(pattern.prefix)
    assert ("repeat" in held) == (pattern.form != TUPLE_FORM) and ArrayPattern.from_annotation(held) == pattern
    if pattern.form != TUPLE_FORM:
        assert held["repeat"] == {"kinds": list(pattern.body), "min": 1 if pattern.at_least_once else 0}


def test_the_canonical_order_and_what_is_no_pattern() -> None:
    listed = [EITHER, PAIRS, PREFIXED, STAR, EXACT, PLUS]
    assert [one.text for one in sorted(listed, key=lambda one: one.order)] == ["string integer integer", "integer*", "integer+", "string boolean integer*", "(string integer)*", "(integer|string)*"]
    assert ArrayPattern(TUPLE_FORM).text == "()" and matches(ArrayPattern(TUPLE_FORM), ())
    for bad in (
        lambda: ArrayPattern(REPEAT, (S, I), (I,)), lambda: ArrayPattern(REPEAT, body=(I, S)), lambda: ArrayPattern(CHOICE, body=(S, I)),
        lambda: ArrayPattern(CHOICE, body=(I,)), lambda: ArrayPattern(GROUP, body=(I, I)), lambda: ArrayPattern(TUPLE_FORM, (S,), (I,)), lambda: ArrayPattern("other"),
    ):  # fmt: skip
        with pytest.raises(ValueError, match="not an Array_Pattern"):
            bad()


def texts(sequences: list[tuple[str, ...]]) -> list[str]:
    return [one.text for one in candidate_patterns(sequences)]


def test_the_candidates_of_a_path() -> None:
    assert texts([(S, I, I), (S, I), (S, I, I, I)]) == ["string integer+", "(integer|string)*"]
    assert texts([(S, I, I), (S,), (S, I)]) == ["string integer*", "(integer|string)*"]
    assert texts([(S, I, I)] * 3) == ["string integer integer", "string integer+", "(integer|string)*"]
    assert texts([(S, I, S, I), (S, I), ()]) == ["(string integer)*", "(integer|string)*"]
    assert texts([(I, S), (S,), (S, I, B)]) == ["(boolean|integer|string)*"]
    # The repeated kind is no part of the prefix: three integers and then more are `integer+`.
    assert texts([(I, I, I), (I, I, I, I)]) == ["integer+"] and texts([(I,), ()]) == ["integer*"] and texts([(), ()]) == [] and texts([]) == []
    assert all(matches(one, kinds) for kinds in [(S, I, I), (S, I)] for one in candidate_patterns([(S, I, I), (S, I)]))


def test_the_kind_sequences_of_a_view() -> None:
    documents = [["a", 1, 2.5], [], [None, True, [1], {"k": 1}], ["b", 2, 3.5]]
    assert kind_sequences(view(documents)) == {(S, I, N): 2, (): 1, ("null", B, A, O): 1}
    # A flagged element is no part of the sequence, and an array whose elements are all flagged has the empty one.
    flags = FlagSet()
    whole = view(documents, flags)
    elements = whole.elements()
    column = elements.parts[0].column
    for row in elements.parts[0].rows[[0, 1, 2, 7]].tolist():  # every element of the first array, and one of the last
        flags.flag_item(column, row)
    assert kind_sequences(whole.refreshed()) == {(): 2, ("null", B, A, O): 1, (I, N): 1}
    assert array_pattern(view([[], []]), None) is None  # type: ignore[arg-type]


def test_object_elements_are_told_apart_by_their_variant() -> None:
    documents = [[{"a": 1}, {"b": "x"}, {"b": "y"}], [{"a": 2}, {"b": "z"}], [{"a": 3}, 4]]
    whole = view(documents)
    objects = whole.elements().of_type(JType.OBJECT)
    first = objects.subset(objects.array("pos") == 0)
    rest = objects.subset(objects.array("pos") > 0)
    assert kind_sequences(whole) == {(O, O, O): 1, (O, O): 1, (O, I): 1}
    assert kind_sequences(whole, [first, rest]) == {("object#0", "object#1", "object#1"): 1, ("object#0", "object#1"): 1, ("object#0", I): 1}
    assert kind_sequences(whole, [first]) == kind_sequences(whole)  # one Variant tells nothing apart
    # An object of no branch, as beside the dedicated branches of a Tagged_Union.
    assert kind_sequences(whole, [first, rest.subset(rest.array("doc") == 0)])[("object#0", "object#rest")] == 1


# --- 55.2 selection -------------------------------------------------------------------------------


def test_the_description_length_of_a_pattern() -> None:
    sequences = {(S, I, I): 3, (S, I): 2}
    score = pattern_score(PREFIXED_PLUS, sequences)
    assert score.model_bits == U(PREFIXED_PLUS.annotation()) and score.data_bits == 3 * LN0(1) + 2 * LN0(0) and (score.n_scored, score.n_rejected) == (5, 0)
    assert pattern_score(EITHER, sequences).data_bits == pytest.approx(3 * (LN0(3) + 3 * UNI(2)) + 2 * (LN0(2) + 2 * UNI(2)))
    assert pattern_score(PAIRS, {(S, I, S, I): 2, (): 1}).data_bits == 2 * LN0(2) + LN0(0) and pattern_score(EXACT, {(S, I, I): 9}).data_bits == 0.0


def test_a_prefix_and_a_repeated_kind_win_over_the_choice() -> None:
    drawn = random.Random(5)
    sequences: dict[tuple[str, ...], int] = {}
    for _ in range(80):
        kinds = (S, *([I] * drawn.randrange(1, 9)))
        sequences[kinds] = sequences.get(kinds, 0) + 1
    found = select_pattern(sequences)
    assert found is not None and found.pattern == PREFIXED_PLUS and [one.text for one, _ in found.candidates] == ["string integer+", "(integer|string)*"]
    assert all(score.total > found.candidates[0][1].total for _, score in found.candidates[1:])
    assert [entry["pattern"] for entry in found.report()] == ["string integer+", "(integer|string)*"] and all(entry["description_length"] > 0 for entry in found.report())


def test_a_homogeneous_list_is_one_repeated_kind_and_ties_go_by_the_canonical_order() -> None:
    documents = [list(range(length % 5)) for length in range(20)]
    assert array_pattern(view(documents), None) == STAR  # type: ignore[arg-type]
    assert StructureAnalyzer().array_pattern(view(documents), None) == STAR  # type: ignore[arg-type]

    class Flat:
        def array_pattern(self, grammar: Any, coded: Any) -> Score:
            return Score(1.0, 1.0, 0.0, 0, 1)

    tied = select_pattern({(S, I, I): 4}, Flat())  # type: ignore[arg-type]
    assert tied is not None and tied.pattern == EXACT  # the tuple comes first in the canonical order


# --- 55.3 expressibility and the candidate schema -----------------------------------------------------


def test_which_patterns_are_expressible() -> None:
    assert inexpressible(STAR) is None and inexpressible(PREFIXED) is None and inexpressible(PREFIXED_PLUS) is None
    assert inexpressible(EITHER) == inexpressible(PAIRS) == inexpressible(EXACT) == NOT_A_REPEAT
    assert inexpressible(ArrayPattern(REPEAT, (I,), (N,))) == INTEGER_AND_NUMBER
    assert inexpressible(ArrayPattern(REPEAT, (I, S), (I,), True)) == PREFIX_HOLDS_TYPE and inexpressible(ArrayPattern(REPEAT, (I, S), (I,))) is None
    assert inexpressible(ArrayPattern(REPEAT, ("object#0",), ("object#1",), True)) == PREFIX_HOLDS_TYPE


class Recording(DecisionEngine):
    """An engine that keeps the candidates it was offered at the Array_Pattern Decision_Point."""

    def __init__(self, ctx: Any) -> None:
        super().__init__(ctx)
        self.offered: list[Any] = []

    def resolve(self, dp: Any, candidates: Any, *rest: Any) -> Any:
        if dp.kind == PATTERN_KIND:
            self.offered.append(list(candidates))
        return super().resolve(dp, candidates, *rest)


def run(make_ctx: Any, documents: list[Any], **flags: Any) -> tuple[Any, dict[str, ProvenanceRecord], Any]:
    """The document without ``$schema``, the records by pointer, and the context; every document is valid."""
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1, **{name.replace("__", "."): value for name, value in flags.items()}}))
    ctx.engine = Recording(ctx)
    model = StructureAnalyzer().infer(root_view(build_store(documents, 3), ctx.flags), ctx)
    document, pointers = SchemaEmitter().layout(model)
    assert sorted(pointers) == sorted(model.provenance)  # one record per Constraint, and no other
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in documents)
    return {key: value for key, value in document.items() if key != "$schema"}, {pointers[c]: record for c, record in model.provenance.items()}, ctx


def entry(ctx: Any) -> dict[str, Any]:
    (found,) = [one for one in ctx.report.build()["decisions"] if one["kind"] == PATTERN_KIND]
    return found


def numbered(count: int, least: int, seed: int = 3) -> list[Any]:
    drawn = random.Random(seed)
    return [[f"n{drawn.randrange(100, 1000)}", *(drawn.randrange(10) for _ in range(drawn.randrange(least, 25)))] for _ in range(count)]


def test_a_prefix_and_a_repeated_kind_with_contains(make_ctx: Any) -> None:
    document, records, ctx = run(make_ctx, numbered(150, 1))
    assert sorted(document) == ["contains", "items", "maxItems", "minItems", "prefixItems", "type"]
    assert len(document["prefixItems"]) == 1 and document["prefixItems"][0]["type"] == "string" and document["items"]["type"] == "integer" and document["contains"] == {"type": "integer"}
    held = entry(ctx)
    assert (held["method"], held["selected"]) == ("mdl", GRAMMAR) and held["details"]["pattern"] == "string integer+"
    assert [one["pattern"] for one in held["details"]["patterns"]] == ["string integer+", "(integer|string)*"]
    assert sorted(one["outcome"] for one in held["candidates"]) == [GRAMMAR, PLAIN] and all(one["score"] > 0 for one in held["candidates"])
    # The three keywords are Constraints of their own that share the decision, with the rejected schema and its length.
    lengths = {one["outcome"]: one["score"] for one in held["candidates"]}
    for keyword in ("prefixItems", "items", "contains"):
        record = records[f"/{keyword}"]
        assert record.technique == TECHNIQUE and record.resolution.selected == GRAMMAR and record.details["pattern"] == "string integer+"
        rejected = record.details["rejected"]
        assert rejected["outcome"] == PLAIN and rejected["description_length"] == lengths[PLAIN] > lengths[GRAMMAR] and rejected["schema"]["type"] == "array"
    assert "/contains/type" in records and ANNOTATION not in document
    compiled = ctx.validator.compile(document)
    assert not any(ctx.validator.is_valid(compiled, value) for value in (["a"], ["a", "b"], [1, 2], ["a", 1, "b"]))


def test_a_prefix_and_a_repeated_kind_without_contains(make_ctx: Any) -> None:
    document, records, ctx = run(make_ctx, numbered(150, 0))
    assert sorted(document) == ["items", "maxItems", "minItems", "prefixItems", "type"] and entry(ctx)["details"]["pattern"] == "string integer*"
    assert "/contains" not in records and records["/items"].technique == TECHNIQUE
    compiled = ctx.validator.compile(document)
    assert ctx.validator.is_valid(compiled, ["n123"]) and not ctx.validator.is_valid(compiled, ["n123", "n456"]) and not ctx.validator.is_valid(compiled, [1])


def test_a_tie_keeps_the_schema_of_the_path(make_ctx: Any) -> None:
    documents = numbered(150, 1)
    plain, _, _ = run(make_ctx, documents, techniques__structure__array_grammar=False)
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}))
    ctx.engine = Recording(ctx)
    score = ctx.scorer.score

    def tied(node: Any, *rest: Any, **more: Any) -> Score:
        found = score(node, *rest, **more)
        return Score(1.0, 1.0, 0.0, 0, found.n_scored) if "contains" in node.kw or ("items" in node.kw and len(ctx.engine.offered) == 1) else found

    ctx.scorer.score = tied
    model = StructureAnalyzer().infer(root_view(build_store(documents, 3), ctx.flags), ctx)
    document, pointers = SchemaEmitter().layout(model)
    assert {key: value for key, value in document.items() if key != "$schema"} == plain and sorted(pointers) == sorted(model.provenance)
    held = entry(ctx)
    assert held["selected"] == PLAIN and {one["outcome"]: one["score"] for one in held["candidates"]} == {GRAMMAR: 2.0, PLAIN: 2.0}
    # The selected schema records the rejected one and its length.
    records = {pointers[c]: record for c, record in model.provenance.items()}
    rejected = next(records[f"/{keyword}"] for keyword in ("items", "prefixItems") if f"/{keyword}" in records).details[PATTERN_KIND]
    assert rejected["pattern"] == "string integer+" and rejected["rejected"]["outcome"] == GRAMMAR and rejected["rejected"]["description_length"] == 2.0
    assert rejected["rejected"]["schema"]["contains"] == {"type": "integer"}


def test_a_candidate_one_array_refutes_is_not_offered(make_ctx: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    documents = numbered(150, 1)
    plain, _, _ = run(make_ctx, documents, techniques__structure__array_grammar=False)
    values_of = module.values_of
    monkeypatch.setattr(module, "values_of", lambda arrays: [*values_of(arrays), ["only a string"]])
    document, _, ctx = run(make_ctx, documents)
    held = entry(ctx)
    assert document == plain and held["selected"] == PLAIN and [one["outcome"] for one in held["candidates"]] == [PLAIN]
    assert held["details"]["refuted"] == {"reason": REFUTED, "arrays": 1} and [one.outcome for one in ctx.engine.offered[0]] == [PLAIN]


def test_no_candidate_where_an_array_holds_a_flagged_element(make_ctx: Any) -> None:
    documents = numbered(150, 1)
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}))
    whole = root_view(build_store(documents, 3), ctx.flags)
    elements = whole.elements()
    ctx.flags.flag_item(elements.parts[0].column, int(elements.parts[0].rows[1]))
    StructureAnalyzer().infer(whole.refreshed(), ctx)
    held = entry(ctx)
    assert held["selected"] == PLAIN and held["details"]["not_built"] == FLAGGED_ELEMENT and len(held["candidates"]) == 1


def test_a_list_of_one_kind_is_its_own_pattern(make_ctx: Any) -> None:
    documents = [list(range(length % 7)) for length in range(60)]
    document, records, ctx = run(make_ctx, documents)
    plain, _, _ = run(make_ctx, documents, techniques__structure__array_grammar=False)
    held = entry(ctx)
    assert document == plain and ANNOTATION not in document and held["details"]["pattern"] == "integer*" and held["details"]["candidate"] == SAME_SCHEMA
    assert held["selected"] == PLAIN and "/x-array-pattern" not in records


# --- 55.4 the annotation, and the Technique in the walk ---------------------------------------------


def pairs(count: int, seed: int = 4) -> list[Any]:
    drawn = random.Random(seed)
    return [[value for _ in range(drawn.randrange(0, 9)) for value in (f"k{drawn.randrange(100, 1000)}", drawn.randrange(10))] for _ in range(count)]


def test_a_repeated_group_is_recorded_beside_the_schema_of_the_path(make_ctx: Any) -> None:
    documents = pairs(150)
    plain, plain_records, _ = run(make_ctx, documents, techniques__structure__array_grammar=False)
    document, records, ctx = run(make_ctx, documents)
    assert {key: value for key, value in document.items() if key != ANNOTATION} == plain
    assert document[ANNOTATION] == {
        "pattern": "(string integer)*", "form": "group", "kinds": ["integer", "string"], "prefix": [], "repeat": {"kinds": ["string", "integer"], "min": 0},
    }  # fmt: skip
    record = records["/x-array-pattern"]
    assert record.technique == TECHNIQUE and record.details == {"pattern": "(string integer)*", "not_expressible": NOT_A_REPEAT} and record.support.total == len(documents)
    assert sorted(records) == sorted([*plain_records, "/x-array-pattern"])
    held = entry(ctx)
    assert held["selected"] == PLAIN and held["details"]["not_expressible"] == NOT_A_REPEAT and held["details"]["pattern"] == "(string integer)*"


def test_the_annotation_is_laid_out_after_the_keywords_and_read_back_unchanged(make_ctx: Any) -> None:
    documents = pairs(150)
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}))
    model = StructureAnalyzer().infer(root_view(build_store(documents, 3), ctx.flags), ctx)
    document, _ = SchemaEmitter().layout(model)
    assert list(document)[-1] == ANNOTATION and all(keyword in KEYWORD_ORDER for keyword in list(document)[:-1])
    again = load_schema(document)
    assert again.fully_supported and SchemaEmitter().layout(again)[0] == document and again.root.kw[ANNOTATION] == model.root.kw[ANNOTATION]
    # `contains` stands after `items` and before the bounds.
    with_contains, _ = SchemaEmitter().layout(StructureAnalyzer().infer(root_view(build_store(numbered(150, 1), 3), FlagSet()), make_ctx(RunConfiguration.resolve({"workers": 1}))))
    assert [keyword for keyword in with_contains if keyword != "$schema"] == ["type", "prefixItems", "items", "contains", "minItems", "maxItems"]
    assert SchemaEmitter().layout(load_schema(with_contains))[0] == with_contains


def test_with_the_technique_disabled_the_fallback_records_itself(make_ctx: Any) -> None:
    documents = pairs(60)
    document, records, ctx = run(make_ctx, documents, techniques__structure__array_grammar=False)
    held = entry(ctx)
    assert ANNOTATION not in document and (held["method"], held["selected"], held["candidates"]) == ("fallback", PLAIN, [{"outcome": PLAIN}])
    assert held["details"]["fallback"] == {"technique": TECHNIQUE, "reason": "disabled"} and ctx.engine.offered == [[]]
    # A Path without an element resolves nothing.
    _, _, empty = run(make_ctx, [[], []])
    assert [one for one in empty.report.build()["decisions"] if one["kind"] == PATTERN_KIND] == []


def test_the_pattern_of_nested_arrays_and_of_several_workers(make_ctx: Any) -> None:
    documents = [{"rows": row, "pairs": pair} for row, pair in zip(numbered(120, 1), pairs(120), strict=True)]
    document, records, ctx = run(make_ctx, documents)
    assert "contains" in document["properties"]["rows"] and ANNOTATION in document["properties"]["pairs"]
    assert {"/properties/rows/contains", "/properties/pairs/x-array-pattern"} <= set(records)
    several = make_ctx(RunConfiguration.resolve({"workers": 2}))
    model = StructureAnalyzer().infer(root_view(build_store(documents, 3), several.flags), several)
    assert {key: value for key, value in SchemaEmitter().layout(model)[0].items() if key != "$schema"} == document
    # Arrays at the root: their elements are analyzed in worker processes, and the pattern is settled here.
    root = numbered(120, 1)
    alone, _, _ = run(make_ctx, root)
    model = StructureAnalyzer().infer(root_view(build_store(root, 3), FlagSet()), make_ctx(RunConfiguration.resolve({"workers": 2})))
    assert {key: value for key, value in SchemaEmitter().layout(model)[0].items() if key != "$schema"} == alone and "contains" in alone
