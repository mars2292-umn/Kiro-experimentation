"""String candidates, their selection, and `infer_scalar` (tasks 21.7 and 21.10)."""

from __future__ import annotations

from typing import Any

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import Support
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.values import inferrer, latent
from jsinfer.values.inferrer import ScalarNode, StringCandidate, ValueInferrer, select_string_constraint

DATES = ["2024-01-02", "2024-03-04", "2024-05-06", "2024-01-02"]
ENUM_OFF = ("values.enum_estimation",)


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


def infer(ctx: Any, documents: list[Any]) -> ScalarNode:
    return ValueInferrer().infer_scalar(view(documents), ctx)


def schema(ctx: Any, documents: list[Any]) -> Any:
    return node_to_document(infer(ctx, documents).node)


def decisions(ctx: Any, kind: str) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]


def select(ctx: Any, documents: list[str], sources: Any = None) -> Any:
    strings = view(documents).of_type(JType.STRING)
    counts: dict[str, int] = {}
    for text in documents:
        counts[text] = counts.get(text, 0) + 1
    return select_string_constraint(strings, counts, ctx, sources)


# --- 21.7 withholding and selection --------------------------------------------------------------


def test_two_satisfying_candidates_one_emitted_the_other_an_alternative(make_ctx) -> None:
    def hostname(strings: Any, ctx: Any) -> list[StringCandidate]:
        return [StringCandidate("values.format", "format", "hostname")]

    ctx = make_ctx()
    documents = ["12.5", "7.25", "0.5", "300.125"] * 30  # decimal strings, and every one satisfies `hostname`
    assert [c.value for c in inferrer.format_source(dict.fromkeys(documents, 1), ctx)] == []  # which they are no evidence of
    candidate, record = select(ctx, documents, [("values.latent_type", inferrer.latent_source), ("values.format", hostname)])
    assert (candidate.technique, candidate.keyword, candidate.value) == (latent.TECHNIQUE, "pattern", latent.PATTERNS[latent.DECIMAL])
    assert record.technique == latent.TECHNIQUE and record.support == Support(120, 120) and record.resolution.method == "mdl"
    assert record.details == {"latent_type": "decimal"}  # a Pattern of the fragment carries no mark
    alternatives = {c.outcome: c.technique for c in record.resolution.candidates}
    assert alternatives == {f"pattern: {latent.PATTERNS[latent.DECIMAL]}": "values.latent_type", "format: hostname": "values.format"}
    assert all(c.score is not None for c in record.resolution.candidates)
    assert ctx.report.build()["rejected"] == [] and len(decisions(ctx, "string_constraint")) == 1


def test_a_constraint_two_sources_offer_is_one_candidate_of_the_first(make_ctx) -> None:
    candidate, record = select(make_ctx(), DATES)
    assert (candidate.technique, candidate.keyword, candidate.value) == ("values.latent_type", "format", "date")
    assert [c.outcome for c in record.resolution.candidates] == ["format: date"] and record.confidence == 1.0
    candidate, record = select(make_ctx(off("values.latent_type")), DATES)
    assert (candidate.technique, candidate.value, record.technique) == ("values.format", "date", "values.format")


def test_a_candidate_that_rejects_a_string_is_withheld_and_recorded(make_ctx) -> None:
    ctx = make_ctx()
    documents = ["www.example.org", "example.com", "no host here", "no host here", "2024-01-02"]
    assert select(ctx, documents) is None
    assert ctx.report.build()["rejected"] == [
        {"kind": "format", "path": "$", "candidate": "date", "reason": "rejects non-flagged strings", "details": {"technique": "values.format", "rejected_strings": 4}},
        {"kind": "format", "path": "$", "candidate": "hostname", "reason": "rejects non-flagged strings", "details": {"technique": "values.format", "rejected_strings": 2}},
    ]  # fmt: skip
    assert decisions(ctx, "string_constraint") == []  # no survivor: nothing to resolve
    assert schema(make_ctx(off(*ENUM_OFF)), documents * 2)["type"] == ["string"]  # the other Constraints stay


def test_one_candidate_withheld_and_another_selected(make_ctx) -> None:
    ctx = make_ctx()
    candidate, _ = select(ctx, ["2024-01-02", "2024-03-04", "a.b"] * 2)  # every one a hostname, one not a date
    assert candidate.value == "hostname"
    assert [(entry["candidate"], entry["details"]["rejected_strings"]) for entry in ctx.report.build()["rejected"]] == [("date", 2)]


def test_no_survivor_with_every_source_off_is_the_fallback_behavior(make_ctx) -> None:
    ctx = make_ctx(off("values.latent_type", "values.format"))
    assert select(ctx, DATES) is None
    (entry,) = decisions(ctx, "string_constraint")
    assert (entry["method"], entry["selected"], entry["details"]["fallback"]) == ("fallback", "none", {"technique": "values.latent_type", "reason": "disabled"})


def test_a_pattern_outside_the_fragment_is_marked_and_an_uncompilable_one_withheld(make_ctx) -> None:
    def outside(strings: Any, ctx: Any) -> list[StringCandidate]:
        return [StringCandidate("values.latent_type", "pattern", "^[a-z]+\\d$"), StringCandidate("values.latent_type", "pattern", "^(unclosed$")]

    ctx = make_ctx()
    candidate, record = select(ctx, ["ab1", "c2", "ab1"], [("values.latent_type", outside)])
    assert candidate.value == "^[a-z]+\\d$" and record.details == {"pattern_fragment": False}
    (rejected,) = ctx.report.build()["rejected"]
    assert (rejected["kind"], rejected["candidate"], rejected["details"]["rejected_strings"]) == ("pattern", "^(unclosed$", 3)


def test_the_two_sources_are_registered_in_priority_order() -> None:
    assert [technique for technique, _ in inferrer.SOURCES] == ["values.latent_type", "values.format"]
    assert [technique for technique, _ in inferrer.KEY_SOURCES] == ["values.format"]


# --- 21.10 infer_scalar --------------------------------------------------------------------------


def test_a_closed_enum_path_has_no_bounds(make_ctx) -> None:
    ctx = make_ctx()
    found = infer(ctx, [1000003, 99, "red", "green"] * 5)
    assert found.closed_enum and node_to_document(found.node) == {"type": ["integer", "string"], "enum": [99, 1000003, "green", "red"]}
    assert set(found.records) == {"type", "enum"} and decisions(ctx, "bound") == []  # the bounds tried for the open candidate are not recorded
    assert found.records["type"].technique == "baseline:type" and found.records["type"].support == Support(20, 20)


def test_a_path_with_a_selected_format_has_no_length_bounds(make_ctx) -> None:
    ctx = make_ctx(off(*ENUM_OFF))
    found = infer(ctx, DATES * 20)
    assert node_to_document(found.node) == {"type": ["string"], "x-latent-type": "date", "format": "date"}
    assert found.latent_type == "date" and not found.closed_enum and decisions(ctx, "bound") == []
    assert found.records["x-latent-type"].technique == "values.latent_type" and found.records["x-latent-type"].support == Support(80, 80)
    assert found.records["format"].technique == "values.latent_type"


def test_a_mixed_string_and_number_path_has_both_bound_families(make_ctx) -> None:
    ctx = make_ctx(off(*ENUM_OFF))
    documents = (["abc", "abcd", "x y"] * 2 + [3, 4, 5, 3, 4, 5, None]) * 10
    found = infer(ctx, documents)
    assert node_to_document(found.node) == {"type": ["null", "integer", "string"], "minimum": 3, "maximum": 5, "minLength": 3, "maxLength": 4}
    assert {entry["details"]["keyword"] for entry in decisions(ctx, "bound")} == {"minimum", "maximum", "minLength", "maxLength"}
    assert all(found.records[keyword].technique == "values.bounds" for keyword in ("minimum", "maximum", "minLength", "maxLength"))
    assert found.records["minimum"].support == Support(60, 60) and found.records["minLength"].support == Support(60, 60)
    quantities = {entry["details"]["keyword"]: entry["details"]["quantities"] for entry in decisions(ctx, "bound")}
    assert quantities == {"minimum": 60, "maximum": 60, "minLength": 60, "maxLength": 60}


def test_lengths_are_counted_in_code_points(make_ctx) -> None:
    found = infer(make_ctx(off(*ENUM_OFF)), ["\U0001f600\U0001f600", "éé", "ab"] * 40)
    assert node_to_document(found.node) == {"type": ["string"], "minLength": 2, "maxLength": 2}


def test_a_pattern_of_the_fragment_leaves_the_lengths_unbounded(make_ctx) -> None:
    ctx = make_ctx(off(*ENUM_OFF))
    found = infer(ctx, ["true", "false"] * 60)
    assert node_to_document(found.node) == {"type": ["string"], "x-latent-type": "boolean", "pattern": latent.PATTERNS["boolean"]}
    assert {entry["selected"] for entry in decisions(ctx, "bound")} == {"omit"}  # decided, and a bound only costs


def test_an_open_path_keeps_type_format_and_bounds(make_ctx) -> None:
    ctx = make_ctx()
    found = infer(ctx, [10, 11, 12, 13, 14, 15, 16, 17] * 10 + ["2024-01-02", "2024-03-04"])  # the two dates are seen once
    document = node_to_document(found.node)
    assert not found.closed_enum and "enum" not in document and "const" not in document
    assert document == {"type": ["integer", "string"], "x-latent-type": "date", "format": "date", "minimum": 10, "maximum": 17}


def test_the_disabled_techniques_leave_the_type_alone(make_ctx) -> None:
    ctx = make_ctx(off("values.enum_estimation", "values.latent_type", "values.format", "values.pattern", "values.bounds"))
    found = infer(ctx, DATES * 20 + [1, 2, 3] * 20)
    assert node_to_document(found.node) == {"type": ["integer", "string"]} and found.latent_type is None and set(found.records) == {"type"}
    assert {entry["method"] for entry in ctx.report.build()["decisions"]} == {"fallback"}


def test_the_latent_annotation_follows_its_technique(make_ctx) -> None:
    documents = ["12", "7", "300"] * 20
    assert schema(make_ctx(off(*ENUM_OFF)), documents)["x-latent-type"] == "integer"
    without = schema(make_ctx(off(*ENUM_OFF, "values.latent_type")), documents)
    assert "x-latent-type" not in without and "pattern" not in without


def test_a_view_without_scalars_and_arrays_beside_scalars(make_ctx) -> None:
    ctx = make_ctx()
    empty = infer(ctx, [[1, 2], {"a": 1}])
    assert node_to_document(empty.node) == {} and empty.records == {} and ctx.report.build()["decisions"] == []
    mixed = infer(make_ctx(), [["x", "a"], {"k": 1}, *["on", "off"] * 4])
    assert node_to_document(mixed.node) == {"type": ["string"], "enum": ["off", "on"]} and mixed.closed_enum


def test_array_and_map_bounds(make_ctx) -> None:
    ctx = make_ctx()
    arrays = view([[1, 2], [1, 2, 3], [1, 2], [1, 2, 3], "x"] * 40)
    low, high = ValueInferrer().decide_array_bounds(arrays, ctx)
    assert (low.keyword, low.limit, high.keyword, high.limit) == ("minItems", 2, "maxItems", 3)
    maps = view([{"a": 1}, {"a": 1, "b": 2}, {"c": 3}, {"d": 1, "e": 2}, [1]] * 40)
    low, high = ValueInferrer().decide_map_bounds(maps, ctx)
    assert (low.keyword, low.limit, high.keyword, high.limit) == ("minProperties", 1, "maxProperties", 2)
    assert {entry["details"]["quantities"] for entry in decisions(ctx, "bound")} == {160}
    none = ValueInferrer().decide_array_bounds(view(["x", "y"]), make_ctx())
    assert none[0].limit is None and none[1].limit is None


# --- the open enum candidate is the Path as it would be emitted open -----------------------------


def test_values_under_a_format_or_bounds_stay_open_though_each_is_seen_twice(make_ctx) -> None:
    ctx = make_ctx()
    dates = infer(ctx, [f"2024-01-{day:02d}" for day in range(1, 29)] * 2)
    assert not dates.closed_enum and node_to_document(dates.node) == {"type": ["string"], "x-latent-type": "date", "format": "date"}
    (entry,) = decisions(ctx, "closed_or_open_enum")
    scores = {c["outcome"]: c["score"] for c in entry["candidates"]}
    assert entry["method"] == "mdl" and scores["open"] < scores["closed"]  # coded as dates, the strings are short
    ctx = make_ctx()
    integers = infer(ctx, list(range(100)) * 2)
    assert not integers.closed_enum and node_to_document(integers.node) == {"type": ["integer"], "minimum": 0, "maximum": 100}
    # The bounds were tried once for the open candidate and decided once for the Path: each is recorded once.
    assert sorted(entry["details"]["keyword"] for entry in decisions(ctx, "bound")) == ["maximum", "minimum"]


def test_a_few_values_seen_often_still_close(make_ctx) -> None:
    assert infer(make_ctx(), ["red", "green", "blue"] * 10).closed_enum
    hosts = infer(make_ctx(), ["www.example.org", "example.com", "a.b.c"] * 4)
    assert node_to_document(hosts.node) == {"type": ["string"], "format": "hostname", "enum": ["a.b.c", "example.com", "www.example.org"]}


def test_non_integral_numbers_get_bounds(make_ctx) -> None:
    ctx = make_ctx()
    found = infer(ctx, [value / 100 for value in range(1, 100)])  # each seen once: open
    assert node_to_document(found.node) == {"type": ["number"], "minimum": 0, "maximum": 1}
    selected = {entry["details"]["keyword"]: entry["selected"] for entry in decisions(ctx, "bound")}
    assert selected == {"minimum": "0", "maximum": "1"}


def test_decimal_strings_are_not_hostnames(make_ctx) -> None:
    found = infer(make_ctx(), ["1.5", "2.25", "0.5", "1.5"])
    assert node_to_document(found.node)["pattern"] == latent.PATTERNS["decimal"] and "format" not in node_to_document(found.node)
