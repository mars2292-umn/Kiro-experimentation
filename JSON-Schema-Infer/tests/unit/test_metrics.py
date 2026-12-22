"""The metrics of the benchmarks (tasks 37.1 to 37.4)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.metrics import (
    CONSTRAINT_KINDS, NO_NEGATIVES, Aggregate, DescriptionLength, OperatorRejection, RealMetrics, Unavailable, constraint_scores, constraints,
    description_length, harmonic, judgment_accuracy, mean_defined, negative_rejection, per_operator, real_metrics, recall, schema_size, verdicts,
)  # fmt: skip
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, key_step
from jsinfer.io.load import load_schema
from jsinfer.io.validator import CompileError
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.mutations import OPERATOR_NAMES, Negative
from jsinfer.pipeline.infer import JsonlSource, run_pipeline

# ---------------------------------------------------------------------------
# 37.1 The verdict metrics
# ---------------------------------------------------------------------------


def test_the_formulas_on_hand_computed_vectors() -> None:
    assert recall([True, True, False, True]) == 0.75
    assert negative_rejection([True, False, False, False, True]) == 0.6
    assert harmonic(0.75, 0.6) == pytest.approx(2 * 0.75 * 0.6 / 1.35)
    assert harmonic(1.0, 1.0) == 1.0 and harmonic(0.5, 0.0) == 0.0 and harmonic(0.0, 1.0) == 0.0
    assert recall([True]) == 1.0 and recall([False, False]) == 0.0
    assert negative_rejection([False]) == 1.0 and negative_rejection([True, True]) == 0.0


def test_the_harmonic_mean_of_two_zeros_is_zero() -> None:
    assert harmonic(0.0, 0.0) == 0.0 and harmonic(recall([False]), negative_rejection([True])) == 0.0


def test_a_zero_denominator_is_undefined_and_never_zero_or_one() -> None:
    assert recall([]) is None and negative_rejection([]) is None
    assert harmonic(None, 0.5) is None and harmonic(0.5, None) is None and harmonic(None, None) is None
    assert harmonic(0.0, None) is None and harmonic(recall([True]), negative_rejection([])) is None


def test_a_verdict_is_the_validators_with_format_asserted_in_every_draft() -> None:
    for declared in ({}, {"$schema": "http://json-schema.org/draft-07/schema#"}, {"$schema": "https://json-schema.org/draft/2019-09/schema"}):
        schema = {**declared, "type": "object", "properties": {"d": {"type": "string", "format": "date"}}}
        assert verdicts(schema, [{"d": "2024-02-29"}, {"d": "2023-02-29"}, {"d": 3}, {}]) == [True, False, False, True]
    assert verdicts(True, []) == []
    with pytest.raises(CompileError):
        verdicts({"type": "float"}, [1])


def negative(operator: str, document: Any = None) -> Negative:
    return Negative(document, operator, "s", "/type")


def test_the_rejection_rate_of_each_operator() -> None:
    made = [negative("change-type"), negative("violate-format"), negative("change-type"), negative("change-type"), negative("violate-format")]
    rates = per_operator(made, [False, True, True, False, True])
    assert list(rates) == list(OPERATOR_NAMES)
    assert rates["change-type"] == OperatorRejection("change-type", 3, 2) and rates["change-type"].rate == 2 / 3
    assert rates["violate-format"].produced == 2 and rates["violate-format"].rate == 0.0
    for name in OPERATOR_NAMES:
        if name not in ("change-type", "violate-format"):
            assert rates[name] == OperatorRejection(name, 0, 0) and rates[name].rate is None  # not applicable, and not 0
    assert all(entry.rate is None for entry in per_operator([], []).values())


def test_the_operator_rates_refuse_verdicts_that_do_not_fit() -> None:
    with pytest.raises(ValueError, match="1 Negative_Documents and 2 verdicts"):
        per_operator([negative("change-type")], [True, False])
    with pytest.raises(ValueError, match="not a Mutation_Operator: change-kind"):
        per_operator([negative("change-kind")], [True])


def test_the_metrics_of_a_real_dataset_over_its_folds() -> None:
    # Five positive documents, each judged by the schema of the fold that holds it out; three folds, four negatives.
    result = real_metrics([True, True, False, True, True], [[False, False, True, True], [False, False, False, False], [True, False, False, False]])
    assert result.recall == 0.8
    assert result.negative_rejection == pytest.approx((0.5 + 1.0 + 0.75) / 3)
    assert result.harmonic == pytest.approx(harmonic(0.8, 0.75))
    assert real_metrics([False], [[True], [True]]) == RealMetrics(0.0, 0.0, 0.0)


def test_a_real_dataset_without_negatives_reports_recall_alone() -> None:
    for folds in ([], [[], []]):
        result = real_metrics([True, False], folds)
        assert result == RealMetrics(0.5, Unavailable(NO_NEGATIVES), Unavailable(NO_NEGATIVES))
    assert real_metrics([], [[False]]) == RealMetrics(None, 1.0, None)
    with pytest.raises(ValueError, match="different numbers"):
        real_metrics([True], [[True], [True, False]])


def test_the_mean_leaves_out_what_is_undefined_and_counts_it() -> None:
    assert mean_defined([0.5, None, 1.0, Unavailable("timeout"), None, 0.0]) == Aggregate(0.5, 3, 2, 1)
    assert mean_defined([None, None]) == Aggregate(None, 0, 2, 0) and mean_defined([]) == Aggregate(None, 0, 0, 0)
    assert mean_defined([Unavailable("x")]) == Aggregate(None, 0, 0, 1)
    assert mean_defined([1, 2]).mean == 1.5 and mean_defined([0.1] * 3).mean == 0.1 and mean_defined([0.0, None]).mean == 0.0
    assert mean_defined(value for value in (1.0, None)) == Aggregate(1.0, 1, 1, 0)
    for wrong in (True, "0.5", float("nan"), float("inf")):
        with pytest.raises(ValueError, match="not a metric value"):
            mean_defined([wrong])  # type: ignore[list-item]


# ---------------------------------------------------------------------------
# 37.2 Judgment_Call accuracy
# ---------------------------------------------------------------------------

TRUTH = {
    "type": "object", "additionalProperties": False,
    "properties": {
        "id": {"type": "integer"}, "kind": {"enum": ["a", "b"]},
        "tags": {"type": "array", "items": {"type": "string"}},
        "pair": {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "integer"}]},
        "scores": {"type": "object", "additionalProperties": {"type": "number"}},
        "u": {"anyOf": [{"type": "object", "properties": {"x": {"type": "integer"}}}, {"type": "object", "properties": {"y": {"type": "integer"}}}]},
    },
}  # fmt: skip


def accuracy(inferred: Any, truth: Any = TRUTH, **resources: int) -> dict[str, float | None]:
    return judgment_accuracy(load_schema(inferred), load_schema(truth), resources or None)


def changed(**properties: Any) -> dict[str, Any]:
    return {**TRUTH, "properties": {**TRUTH["properties"], **properties}}


def test_a_schema_against_itself_is_right_at_every_labeled_path() -> None:
    assert accuracy(TRUTH) == dict.fromkeys(JUDGMENT_CLASSES, 1.0)
    assert list(accuracy(TRUTH)) == list(JUDGMENT_CLASSES)


def test_a_labeled_path_the_inferred_schema_lacks_is_incorrect() -> None:
    without = {**TRUTH, "properties": {name: schema for name, schema in TRUTH["properties"].items() if name != "scores"}}
    found = accuracy(without)
    assert found["record_or_map"] == 2 / 3  # the root, `scores` and `u` carry the label
    assert found["closed_or_open_enum"] == 6 / 7  # `id`, `kind`, `tags[*]`, `pair[*]`, `u.x`, `u.y`, and `scores{*}`, which is gone
    assert found["tuple_or_list"] == 1.0


@pytest.mark.parametrize(
    ("kind", "inferred", "expected"),
    [
        ("record_or_map", changed(scores={"type": "object", "properties": {"a": {"type": "number"}}}), 2 / 3),
        ("closed_or_open_record", {**TRUTH, "additionalProperties": True}, 0.0),
        ("tuple_or_list", changed(pair={"type": "array", "items": {"type": "integer"}}), 1 / 2),
        ("closed_or_open_enum", changed(kind={"type": "string"}), 6 / 7),
        ("merge_or_split", changed(u={"type": "object", "properties": {"x": {"type": "integer"}, "y": {"type": "integer"}}}), 2 / 3),
    ],
)
def test_a_flipped_outcome_is_incorrect(kind: str, inferred: Any, expected: float) -> None:
    assert accuracy(inferred)[kind] == pytest.approx(expected)
    assert accuracy(TRUTH)[kind] == 1.0


def test_an_inferred_label_of_unknown_is_incorrect() -> None:
    assert accuracy(changed(tags={}))["tuple_or_list"] == 1 / 2  # the Path is there, and says nothing of arrays
    assert accuracy(True) == dict.fromkeys(JUDGMENT_CLASSES, 0.0)


def test_a_kind_the_ground_truth_has_no_label_of_is_undefined() -> None:
    found = accuracy(TRUTH, {"type": "string"})
    assert found == {"record_or_map": None, "closed_or_open_record": None, "tuple_or_list": None, "closed_or_open_enum": 0.0, "merge_or_split": None}
    assert accuracy({"type": "string"}, {"type": "string"})["closed_or_open_enum"] == 1.0
    assert accuracy(TRUTH, True) == dict.fromkeys(JUDGMENT_CLASSES)


def test_the_accuracy_is_taken_over_the_bounded_walk() -> None:
    recursive = {"type": "object", "properties": {"next": {"$ref": "#"}, "v": {"type": "integer"}}}
    assert accuracy(recursive, recursive) == {**dict.fromkeys(JUDGMENT_CLASSES), "record_or_map": 1.0, "closed_or_open_enum": 1.0, "merge_or_split": 1.0}
    assert accuracy(recursive, recursive, **{"synth.max_nodes": 3})["record_or_map"] == 1.0


# ---------------------------------------------------------------------------
# 37.3 Constraint precision and recall
# ---------------------------------------------------------------------------

UNION = [
    {"type": "object", "properties": {"t": {"const": "x"}, "p": {"type": "integer"}}, "required": ["t"]},
    {"type": "object", "properties": {"t": {"enum": ["y", "z"]}}, "required": ["t"]},
]


def scores(inferred: Any, truth: Any) -> dict[str, tuple[float | None, float | None]]:
    found = constraint_scores(load_schema(inferred), load_schema(truth))
    assert list(found) == list(CONSTRAINT_KINDS)
    return {kind: (entry.precision, entry.recall) for kind, entry in found.items()}


def inside(schema: Any) -> dict[str, Any]:
    return {"type": "object", "properties": {"f": schema}}


# For each kind: a ground truth, a schema whose Constraint matches it, and one whose Constraint does not.
PAIRS: dict[str, tuple[Any, Any, Any]] = {
    "required": ({"required": ["a"]}, {"required": ["a"], "type": "object"}, {"required": ["b"]}),
    "format": (inside({"format": "date"}), inside({"format": "date", "type": "string"}), inside({"format": "date-time"})),
    "closed_enum": (inside({"enum": ["a", 1, None]}), inside({"enum": [None, 1.0, "a"]}), inside({"enum": ["a", 1]})),
    "tagged_union": (inside({"oneOf": UNION}), inside({"anyOf": [*reversed(UNION)]}), inside({"oneOf": [UNION[0], {**UNION[1], "properties": {"t": {"const": "y"}}}]})),
    "co_occurrence": ({"dependentRequired": {"a": ["b", "c"]}}, {"dependentRequired": {"a": ["c", "b"]}}, {"dependentRequired": {"a": ["b"]}}),
    "exclusion": (
        {"not": {"required": ["a", "b"]}},
        {"oneOf": [{"required": ["b"], "properties": {"a": False}}, {"required": ["a"], "properties": {"b": False}}]},
        {"not": {"required": ["a", "c"]}},
    ),
    "bound": (inside({"minimum": 0, "maxLength": 3}), inside({"minimum": 7, "maxLength": 9}), inside({"maximum": 0, "minLength": 3})),
}


@pytest.mark.parametrize("kind", CONSTRAINT_KINDS)
def test_a_matching_and_a_non_matching_pair_of_each_kind(kind: str) -> None:
    truth, same, other = PAIRS[kind]
    assert scores(same, truth)[kind] == (1.0, 1.0)
    assert scores(other, truth)[kind] == (0.0, 0.0)
    assert scores(truth, truth)[kind] == (1.0, 1.0)


def test_a_rule_with_another_antecedent_does_not_match() -> None:
    assert scores({"dependentRequired": {"x": ["b", "c"]}}, PAIRS["co_occurrence"][0])["co_occurrence"] == (0.0, 0.0)


def test_a_constraint_at_another_path_does_not_match() -> None:
    truth = {"type": "object", "properties": {"f": {"format": "date"}, "g": {"type": "string"}}}
    moved = {"type": "object", "properties": {"f": {"type": "string"}, "g": {"format": "date"}}}
    assert scores(moved, truth)["format"] == (0.0, 0.0)
    assert scores({"type": "object", "properties": {"h": {"format": "date"}}}, truth)["format"] == (0.0, 0.0)  # a Path the ground truth lacks


def test_bounds_match_by_keyword_whatever_the_value() -> None:
    truth = inside({"type": "array", "minItems": 1, "maxItems": 5, "items": {"minimum": 0}})
    found = constraint_scores(load_schema(inside({"type": "array", "minItems": 3, "maxItems": 4, "items": {"maximum": 9, "minimum": -2.5}})), load_schema(truth))
    assert (found["bound"].inferred, found["bound"].truth, found["bound"].matched_inferred, found["bound"].matched_truth) == (4, 3, 3, 3)
    assert found["bound"].precision == 0.75 and found["bound"].recall == 1.0


def test_precision_and_recall_count_each_side() -> None:
    truth = {"type": "object", "required": ["a", "b", "c"], "properties": {"a": {"format": "date"}}}
    found = scores({"type": "object", "required": ["a", "x"], "properties": {"a": {"format": "date"}, "b": {"format": "email"}}}, truth)
    assert found["required"] == (1 / 2, 1 / 3) and found["format"] == (1 / 2, 1.0)


def test_a_schema_against_itself_has_precision_and_recall_one() -> None:
    schema = {
        "type": "object", "required": ["id"], "dependentRequired": {"k": ["w"]}, "not": {"required": ["k", "tags"]},
        "properties": {
            "id": {"type": "integer", "minimum": 0}, "k": {"enum": ["a", "b"]}, "w": {"type": "string", "format": "date"},
            "u": {"oneOf": [UNION[0], {"$ref": "#/$defs/other"}]}, "tags": {"type": "array", "maxItems": 3},
        },
        "$defs": {"other": UNION[1]},
    }  # fmt: skip
    assert scores(schema, schema) == dict.fromkeys(CONSTRAINT_KINDS, (1.0, 1.0))


def test_both_zero_denominators_are_undefined() -> None:
    bare = {"type": "object", "properties": {"f": {"type": "string"}}}
    dated = inside({"type": "string", "format": "date"})
    assert scores(bare, dated)["format"] == (None, 0.0)  # nothing inferred: precision has no denominator
    assert scores(dated, bare)["format"] == (0.0, None)  # nothing in the ground truth: recall has none
    assert scores(bare, bare) == dict.fromkeys(CONSTRAINT_KINDS, (None, None))


def test_the_constraints_are_read_at_the_paths_of_label_derivation() -> None:
    schema = {
        "type": "object", "properties": {"list": {"type": "array", "items": {"$ref": "#/$defs/item"}}, "map": {"type": "object", "additionalProperties": {"const": 1}}},
        "allOf": [{"required": ["list"]}], "not": {"required": ["never"], "properties": {"n": {"format": "date"}}}, "$defs": {"item": {"type": "string", "format": "uuid", "minLength": 36}},
    }  # fmt: skip
    found = constraints(load_schema(schema))
    assert {(kind, path) for kind, path, _ in found} == {
        ("required", ROOT), ("format", (key_step("list"), ELEM_STEP)), ("bound", (key_step("list"), ELEM_STEP)), ("closed_enum", (key_step("map"), MAPVAL_STEP)),
    }  # fmt: skip
    assert ("required", ROOT, "list") in found and ("bound", (key_step("list"), ELEM_STEP), "minLength") in found


def test_an_inferred_path_is_aligned_to_the_ground_truth() -> None:
    truth = {"type": "object", "additionalProperties": {"type": "string", "format": "date"}}  # a Map
    record = {"type": "object", "properties": {"a": {"format": "date"}, "b": {"format": "date"}, "c": {"format": "time"}}}  # inferred as a Record
    found = constraint_scores(load_schema(record), load_schema(truth))["format"]
    assert (found.inferred, found.matched_inferred, found.truth, found.matched_truth) == (3, 2, 1, 1)


def test_what_is_no_tagged_union_or_exclusion_rule_is_not_read_as_one() -> None:
    def kinds(schema: Any) -> set[str]:
        return {kind for kind, _, _ in constraints(load_schema(schema))}

    assert "tagged_union" not in kinds({"oneOf": [UNION[0], {**UNION[1], "properties": {"t": {"enum": ["x", "y"]}}}]})  # the sets overlap
    assert "tagged_union" not in kinds({"oneOf": [UNION[0], {**UNION[1], "required": []}]})  # one branch does not require it
    assert "tagged_union" not in kinds({"oneOf": [UNION[0], {"type": "null"}]})  # one object branch
    assert "tagged_union" in kinds({"oneOf": [*UNION, {"type": "null"}]})
    assert "exclusion" not in kinds({"not": {"required": ["a"]}}) and "exclusion" not in kinds({"not": {"required": ["a", "b"], "type": "object"}})
    assert "exclusion" not in kinds({"oneOf": [{"required": ["a"]}, {"required": ["a"]}]})
    assert "exclusion" not in kinds({"oneOf": [{"required": ["a"]}, {"required": ["b"], "properties": {"a": {"type": "null"}}}]})
    assert "exclusion" in kinds({"oneOf": [{"required": ["a", "b"]}, {"required": ["c"]}]})
    assert "exclusion" in kinds({"oneOf": [{"type": "object", "required": ["a"], "properties": {"b": False}}, {"type": ["object"], "required": ["b"]}]})
    assert "exclusion" not in kinds({"oneOf": [{"type": "string", "required": ["a"]}, {"required": ["b"]}]})
    assert "exclusion" not in kinds({"oneOf": [{"required": ["a"]}, {"required": ["b"], "minProperties": 2}]})


# ---------------------------------------------------------------------------
# 37.4 Schema size and description length
# ---------------------------------------------------------------------------


def test_the_size_counts_keyword_occurrences_and_no_names() -> None:
    assert schema_size(True) == 0 and schema_size({}) == 0 and schema_size({"type": "string"}) == 1
    # properties, type, required at the root; type and enum in one property, format in the other.
    assert schema_size({"type": "object", "required": ["type"], "properties": {"type": {"type": "string", "enum": ["properties", {"type": 1}]}, "format": {"format": "date"}}}) == 6
    assert schema_size({"items": {"type": "integer", "minimum": 0}, "prefixItems": [{"const": 1}, True], "not": {"required": ["a"]}}) == 3 + 2 + 1 + 1
    assert schema_size({"default": {"type": "x", "a": {"b": 1}}, "examples": [{"type": 1}], "x-note": {"type": 1}}) == 3


def test_the_size_includes_what_is_below_the_definitions() -> None:
    with_definitions = {"$ref": "#/$defs/a", "$defs": {"a": {"type": "object", "properties": {"b": {"$ref": "#/$defs/b"}}}, "b": {"type": "string", "maxLength": 3}}}
    assert schema_size(with_definitions) == 2 + 2 + 1 + 2
    assert schema_size({"definitions": {"a": {"type": "null"}}, "dependencies": {"a": ["b"], "c": {"required": ["d"]}}, "items": [{"type": "null"}, {}]}) == 3 + 1 + 1 + 1


DOCUMENTS = [{"id": number, "name": f"n{number}", "tags": ["a"] * (number % 3)} for number in range(30)]
JSONL = b"".join(json.dumps(document).encode() + b"\n" for document in DOCUMENTS)


def test_the_description_length_of_an_emitted_schema_and_of_the_same_schema_from_disk(tmp_path: Path) -> None:
    result = run_pipeline(JsonlSource(JSONL))
    assert isinstance(result.document, dict)
    emitted = description_length(result.document, JSONL)
    (tmp_path / "schema.json").write_bytes(result.schema_bytes)
    (tmp_path / "docs.jsonl").write_bytes(JSONL)
    read_back = description_length(json.loads((tmp_path / "schema.json").read_bytes()), tmp_path / "docs.jsonl")
    assert isinstance(emitted, DescriptionLength) and emitted == read_back
    assert emitted.bits == pytest.approx(emitted.model_bits + emitted.data_bits) and emitted.bits > 0 and not emitted.partial
    assert description_length(result.document, str(tmp_path / "docs.jsonl")) == emitted
    looser = description_length({"type": "object"}, JSONL)
    assert isinstance(looser, DescriptionLength) and looser.data_bits > emitted.data_bits and looser.model_bits < emitted.model_bits


def test_every_document_of_the_collection_is_scored() -> None:
    whole = description_length({"type": "object"}, JSONL)
    half = description_length({"type": "object"}, b"".join(JSONL.splitlines(keepends=True)[:16]))
    assert isinstance(whole, DescriptionLength) and isinstance(half, DescriptionLength)
    assert whole.model_bits == half.model_bits and whole.data_bits > 1.5 * half.data_bits
    assert isinstance(description_length({"type": "object"}, b'{"a": 1}\n'), DescriptionLength)


def test_a_partially_supported_schema_is_scored_on_its_loaded_part() -> None:
    schema = {"type": "object", "properties": {"id": {"type": "integer", "multipleOf": 1}}}
    partial = description_length(schema, JSONL)
    assert isinstance(partial, DescriptionLength) and partial.partial and partial.unsupported == (("/properties/id/multipleOf", "multipleOf"),)
    whole = description_length({"type": "object", "properties": {"id": {"type": "integer"}}}, JSONL)
    assert isinstance(whole, DescriptionLength) and not whole.partial and whole.bits == partial.bits


def test_what_cannot_be_scored_is_unavailable_with_the_reason(tmp_path: Path) -> None:
    unloadable = description_length({"type": "float"}, JSONL)
    assert isinstance(unloadable, Unavailable) and unloadable.reason.startswith("the schema cannot be loaded: ")
    for documents in (b"", b"{not json}\n", tmp_path / "missing.jsonl"):
        unread = description_length({"type": "object"}, documents)
        assert isinstance(unread, Unavailable) and unread.reason.startswith("the Document_Collection cannot be read: ")
    assert mean_defined([unloadable, 3.0]) == Aggregate(3.0, 1, 0, 1)
