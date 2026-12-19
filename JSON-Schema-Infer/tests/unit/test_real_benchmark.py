"""Cleaning Real_Datasets, the folds, and the one result of a system on a dataset (tasks 39.4 and 39.6)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import BaselineInfo, Schema, Translation
from jsinfer.bench.metrics import NO_NEGATIVES as NO_NEGATIVES_REASON
from jsinfer.bench.metrics import Unavailable
from jsinfer.bench.real import (
    GENERATED, NEGATIVE_ACCEPTED, NO_NEGATIVES, PARSE_FAILURE, POSITIVE_REJECTED, REAL_METRICS, SCHEMA_UNUSABLE, SUPPLIED, TOO_FEW, UNREADABLE, CleanDataset, Cleaning,
    RealDataset, assign_folds, clean, dataset_result, evaluate_fold, exclude_ids, size_group,
)  # fmt: skip
from jsinfer.bench.runner import Combination, Excluded, Missing, Result, metric_names
from jsinfer.bench.splits import HELDOUT, TRAIN, SchemaSplit, SplitEntry
from jsinfer.io.validator import Validator
from jsinfer.learn.mutations import negatives as mutation_negatives

SCHEMA = {"type": "object", "properties": {"id": {"type": "integer", "minimum": 0}, "mail": {"type": "string", "format": "email"}}, "required": ["id"]}
GOOD = [{"id": number, "mail": f"a{number}@example.org"} for number in range(6)]


def lines(*entries: Any) -> str:
    return "".join((entry if isinstance(entry, str) else json.dumps(entry)) + "\n" for entry in entries)


def dataset(tmp_path: Path, documents: str, negatives: str | None = None, schema: Any = SCHEMA) -> RealDataset:
    (tmp_path / "docs.jsonl").write_text(documents, encoding="utf-8")
    (tmp_path / "schema.json").write_text(schema if isinstance(schema, str) else json.dumps(schema), encoding="utf-8")
    if negatives is not None:
        (tmp_path / "bad.jsonl").write_text(negatives, encoding="utf-8")
    return RealDataset("orders", (tmp_path / "docs.jsonl",), tmp_path / "schema.json", None, () if negatives is None else (tmp_path / "bad.jsonl",))


def cleaned(found: Cleaning) -> CleanDataset:
    assert found.dataset is not None and found.excluded is None, found.excluded
    return found.dataset


def test_what_criterion_5_names_is_left_out_and_recorded(tmp_path: Path) -> None:
    documents = lines(GOOD[0], "{not json", {"id": -1}, GOOD[1], {"id": 2, "mail": "no address"}, GOOD[3])
    negatives = lines({"id": "x"}, GOOD[4], "[1,", {"mail": "a@example.org"})
    found = clean(dataset(tmp_path, documents, negatives), 0, 5)
    kept = cleaned(found)
    assert kept.positives == (GOOD[0], GOOD[1], GOOD[3]) and kept.ids == ("docs.jsonl:1", "docs.jsonl:4", "docs.jsonl:6")
    assert kept.negatives == ({"id": "x"}, {"mail": "a@example.org"}) and (kept.negatives_source, kept.no_negatives) == (SUPPLIED, "")
    assert [(one.id, one.reason, one.document) for one in found.removed] == [
        ("orders", PARSE_FAILURE, "docs.jsonl:2"), ("orders", PARSE_FAILURE, "bad.jsonl:3"),
        ("orders", POSITIVE_REJECTED, "docs.jsonl:3"), ("orders", POSITIVE_REJECTED, "docs.jsonl:5"),  # the second by its format alone
        ("orders", NEGATIVE_ACCEPTED, "bad.jsonl:2"),
    ]  # fmt: skip
    assert found.removed[0].detail and kept.schema == SCHEMA and kept.id == "orders"


def test_a_document_of_a_file_of_its_own_is_named_by_the_file(tmp_path: Path) -> None:
    given = dataset(tmp_path, lines(*GOOD[:2]))
    (tmp_path / "one.json").write_text(json.dumps(GOOD[2], indent=2), encoding="utf-8")
    (tmp_path / "two.json").write_text("{", encoding="utf-8")
    found = clean(RealDataset("orders", (*given.documents, tmp_path / "one.json", tmp_path / "two.json"), given.schema), 0, 5)
    assert cleaned(found).ids == ("docs.jsonl:1", "docs.jsonl:2", "one.json")
    assert [(one.reason, one.document) for one in found.removed] == [(PARSE_FAILURE, "two.json:1")]


@pytest.mark.parametrize(
    ("schema", "detail"),
    [("{", "is not valid JSON"), ({"type": "object", "properties": {"a": {"$ref": "#/nowhere"}}}, "nowhere"), ({"type": 3}, "3")],
)
def test_a_known_schema_the_validator_cannot_use_excludes_the_dataset(tmp_path: Path, schema: Any, detail: str) -> None:
    found = clean(dataset(tmp_path, lines(*GOOD), schema=schema), 0, 5)
    assert found.dataset is None and found.excluded is not None and found.removed == ()
    assert (found.excluded.id, found.excluded.reason) == ("orders", SCHEMA_UNUSABLE) and detail in found.excluded.detail


def test_a_known_schema_that_is_gone_excludes_the_dataset(tmp_path: Path) -> None:
    given = dataset(tmp_path, lines(*GOOD))
    given.schema.unlink()
    found = clean(given, 0, 5)
    assert found.excluded is not None and found.excluded.reason == SCHEMA_UNUSABLE and "cannot be read" in found.excluded.detail


def test_documents_that_are_gone_exclude_the_dataset(tmp_path: Path) -> None:
    given = dataset(tmp_path, lines(*GOOD))
    given.documents[0].unlink()
    found = clean(given, 0, 5)
    assert found.dataset is None and found.excluded is not None and found.excluded.reason == UNREADABLE and "docs.jsonl" in found.excluded.detail


@pytest.mark.parametrize(("documents", "remain"), [(lines(GOOD[0], {"id": -1}, "{"), 1), (lines({"id": -1}, "{"), 0), (lines("{", "["), 0)])
def test_a_dataset_reduced_to_fewer_than_two_documents_is_excluded_with_the_count(tmp_path: Path, documents: str, remain: int) -> None:
    found = clean(dataset(tmp_path, documents), 0, 5)
    assert found.dataset is None and found.excluded == Excluded("orders", TOO_FEW, f"{remain} remain")
    assert len(found.removed) == documents.count("\n") - remain  # what was left out is still recorded


def test_two_documents_are_enough(tmp_path: Path) -> None:
    kept = cleaned(clean(dataset(tmp_path, lines(GOOD[0], {"id": -1}, GOOD[1])), 0, 5))
    assert len(kept.positives) == 2 and sorted(kept.folds) == [(0,), (1,)]


def test_supplied_negatives_are_used_and_none_is_generated(tmp_path: Path) -> None:
    kept = cleaned(clean(dataset(tmp_path, lines(*GOOD), lines({"id": "x"})), 0, 5))
    assert (kept.negatives, kept.negatives_source) == (({"id": "x"},), SUPPLIED)


@pytest.mark.parametrize("negatives", [None, lines(GOOD[0]), lines("{")])
def test_negatives_are_generated_when_none_remains(tmp_path: Path, negatives: str | None) -> None:
    found = clean(dataset(tmp_path, lines(*GOOD), negatives), 3, 5)
    kept = cleaned(found)
    validator = Validator()
    compiled = validator.compile(SCHEMA)
    assert kept.negatives_source == GENERATED and kept.negatives and kept.no_negatives == ""
    assert not any(validator.is_valid(compiled, document) for document in kept.negatives)
    assert kept.negatives == cleaned(clean(dataset(tmp_path, lines(*GOOD), negatives), 3, 5)).negatives
    assert len(found.removed) == (negatives is not None)
    expected = [negative.document for negative in mutation_negatives(SCHEMA, "orders", 3).negatives]
    assert list(kept.negatives) == expected != [negative.document for negative in mutation_negatives(SCHEMA, "orders", 0).negatives]


@pytest.mark.parametrize(("schema", "why"), [({}, "the Mutation_Operators give no Negative_Document"), (True, "the Mutation_Operators give no Negative_Document")])
def test_a_dataset_without_negatives_says_why(tmp_path: Path, schema: Any, why: str) -> None:
    kept = cleaned(clean(dataset(tmp_path, lines(*GOOD), schema=schema), 0, 5))
    assert (kept.negatives, kept.negatives_source) == ((), NO_NEGATIVES) and why in kept.no_negatives


def test_a_generated_negative_the_known_schema_as_written_accepts_is_dropped(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.bench import real
    from jsinfer.learn.mutations import Negative, Negatives

    def made(truth: Any, schema_id: str, seed: int, *more: Any) -> Negatives:
        return Negatives(schema_id, (Negative(GOOD[0], "change-type", schema_id, ""), Negative({"id": "x"}, "change-type", schema_id, "")), (), (), ())

    monkeypatch.setattr(real, "mutation_negatives", made)
    assert cleaned(clean(dataset(tmp_path, lines(*GOOD)), 0, 5)).negatives == ({"id": "x"},)


# --- folds ---


@pytest.mark.parametrize(("n", "k", "sizes"), [(2, 5, [1, 1]), (4, 5, [1, 1, 1, 1]), (5, 5, [1] * 5), (12, 5, [3, 3, 2, 2, 2]), (7, 2, [4, 3]), (31, 3, [11, 10, 10])])
def test_the_folds_are_a_partition_into_min_k_n_parts_of_even_size(n: int, k: int, sizes: list[int]) -> None:
    folds = assign_folds(n, k, 0, "orders")
    assert [len(fold) for fold in folds] == sizes and sorted(position for fold in folds for position in fold) == list(range(n))
    assert all(list(fold) == sorted(fold) for fold in folds)


def test_the_folds_depend_on_the_seed_and_the_dataset_only() -> None:
    assert assign_folds(12, 5, 0, "orders") == assign_folds(12, 5, 0, "orders")
    assert len({assign_folds(12, 5, 0, "orders"), assign_folds(12, 5, 1, "orders"), assign_folds(12, 5, 0, "items")}) == 3
    assert assign_folds(12, 5, 0, "orders") != tuple(tuple(range(start, stop)) for start, stop in ((0, 3), (3, 6), (6, 8), (8, 10), (10, 12)))
    with pytest.raises(ValueError, match="0 documents"):
        assign_folds(0, 5, 0, "orders")


def test_the_folds_of_a_cleaned_dataset_are_those_of_what_remains(tmp_path: Path) -> None:
    kept = cleaned(clean(dataset(tmp_path, lines(*GOOD, "{", {"id": -1})), 4, 4))
    assert kept.folds == assign_folds(6, 4, 4, "orders") and [len(fold) for fold in kept.folds] == [2, 2, 1, 1]


@pytest.mark.parametrize(("n", "group"), [(2, "2"), (3, "3 to 5"), (5, "3 to 5"), (6, "6 to 10"), (10, "6 to 10"), (11, "11 to 30"), (30, "11 to 30"), (31, "more than 30"), (5000, "more than 30")])
def test_the_size_groups(n: int, group: str) -> None:
    assert size_group(n) == group


# --- one fold, and the result of a dataset ---

FOUR = CleanDataset("orders", SCHEMA, None, tuple(GOOD[:4]), ("a", "b", "c", "d"), ({"id": "x"}, {"id": -5}), SUPPLIED, "", ((1, 3), (0,), (2,)))
INFO = BaselineInfo("1", (), {}, "CPython")


def fold_run(fold: int, held_out: list[bool], negatives: list[bool], outcome: str = "schema", **metrics: Any) -> Result:
    values = {"schema_size": 10.0 + fold, "description_length": 100.0 * (fold + 1), "runtime_s": 1.0 + fold, "peak_memory_mb": 50.0, **metrics}
    details = {"held_out_accepted": held_out, "negatives_accepted": negatives}
    return Result("merge", "Merge", Combination("orders", "real", 7, fold=fold), "default", outcome, values, f"what happened in {fold}", INFO, details=details)


def test_a_fold_is_judged_by_its_own_documents_and_all_negatives(tmp_path: Path) -> None:
    docs = tmp_path / "fold.jsonl"
    docs.write_text(lines(GOOD[0], GOOD[2]), encoding="utf-8")
    narrow = {"type": "object", "properties": {"id": {"type": "integer", "maximum": 2}}, "required": ["id"]}
    found = evaluate_fold(FOUR, 0, Schema(narrow, narrow, Translation("2020-12", False)), docs)
    assert found.details == {"held_out_accepted": [True, False], "negatives_accepted": [False, True]}  # documents 1 and 3; -5 is below the maximum
    assert (found.metrics["recall"], found.metrics["negative_rejection"], found.metrics["harmonic"]) == (0.5, 0.5, 0.5)
    assert sorted(found.metrics) == sorted(REAL_METRICS) and found.metrics["schema_size"] > 1 and found.metrics["description_length"] > 0
    bare = CleanDataset("orders", SCHEMA, None, FOUR.positives, FOUR.ids, (), NO_NEGATIVES, "none", FOUR.folds)
    without = evaluate_fold(bare, 1, Schema(narrow, narrow, Translation("2020-12", False)), docs)
    assert without.metrics["recall"] == 1.0 and without.metrics["negative_rejection"] == without.metrics["harmonic"] == Unavailable(NO_NEGATIVES_REASON)


def test_the_result_of_a_dataset_is_made_of_its_folds() -> None:
    runs = [fold_run(0, [True, False], [False, False]), fold_run(1, [True], [True, False]), fold_run(2, [False], [True, True])]
    result = dataset_result(FOUR, runs, 7)
    assert (result.system, result.label, result.combination, result.configuration, result.outcome) == ("merge", "Merge", Combination("orders", "real", 7), "default", "schema")
    # Recall is over the four documents and not the mean of the folds' (1/2, 1, 0); the rejection rate is the mean of 1, 1/2, 0.
    assert result.metrics["recall"] == 0.5 and result.metrics["negative_rejection"] == 0.5 and result.metrics["harmonic"] == 0.5
    assert (result.metrics["schema_size"], result.metrics["description_length"], result.metrics["runtime_s"], result.metrics["peak_memory_mb"]) == (11.0, 200.0, 2.0, 50.0)
    assert list(result.metrics) == list(metric_names(REAL_METRICS)) and (result.seconds, result.peak_rss_mb, result.info) == (2.0, 50.0, INFO)
    assert result.details == {"folds": [run.key for run in runs], "fold_outcomes": ["schema"] * 3}


def test_the_verdicts_go_to_the_documents_of_the_fold() -> None:
    runs = [fold_run(0, [False, True], [False, False]), fold_run(1, [True], [False, False]), fold_run(2, [True], [False, False])]
    assert dataset_result(FOUR, runs, 7).metrics["recall"] == 0.75
    with pytest.raises(ValueError):
        dataset_result(FOUR, [fold_run(0, [True], [False, False]), *runs[1:]], 7)


@pytest.mark.parametrize(("outcome", "reason"), [("timeout", Missing("timeout", "timeout")), ("error exit", Missing("error", "error exit")), ("certification failed", Missing("error", "certification failed"))])
def test_a_fold_without_a_schema_leaves_the_dataset_without_metrics(outcome: str, reason: Missing) -> None:
    runs = [fold_run(0, [True, True], [False, False]), fold_run(1, [], [], outcome), fold_run(2, [], [], "no schema")]
    result = dataset_result(FOUR, runs, 7)
    assert result.outcome == outcome and result.metrics == dict.fromkeys(metric_names(REAL_METRICS), reason)
    assert result.detail == "fold 1: what happened in 1" and result.details["fold_outcomes"] == ["schema", outcome, "no schema"] and result.seconds is None


def test_without_negatives_recall_stays_and_the_other_two_are_not_available() -> None:
    bare = CleanDataset("orders", SCHEMA, None, FOUR.positives, FOUR.ids, (), NO_NEGATIVES, "none", FOUR.folds)
    result = dataset_result(bare, [fold_run(0, [True, True], []), fold_run(1, [True], []), fold_run(2, [False], [])], 7)
    why = Missing("metric not computable", NO_NEGATIVES_REASON)
    assert (result.metrics["recall"], result.metrics["negative_rejection"], result.metrics["harmonic"]) == (0.75, why, why) and result.outcome == "schema"


def test_a_mean_is_not_taken_over_fewer_folds() -> None:
    lost = Missing("metric not computable", "the schema cannot be loaded")
    runs = [fold_run(0, [True, True], [False, False]), fold_run(1, [True], [False, False], description_length=lost), fold_run(2, [True], [False, False], peak_memory_mb=None)]
    result = dataset_result(FOUR, runs, 7)
    assert result.metrics["description_length"] == lost and result.metrics["peak_memory_mb"] is None and result.peak_rss_mb is None
    assert result.metrics["schema_size"] == 11.0 and result.metrics["recall"] == 1.0


def test_the_schemas_the_advisor_must_not_use() -> None:
    split = SchemaSplit("s", 0, (SplitEntry("a", "a", HELDOUT), SplitEntry("b", "b", TRAIN), SplitEntry("c", "a", HELDOUT), SplitEntry("d", "d", HELDOUT)))
    inside = CleanDataset("orders", SCHEMA, "c", FOUR.positives, FOUR.ids, (), NO_NEGATIVES, "", FOUR.folds)
    assert exclude_ids(inside, split) == ("a", "c") and exclude_ids(FOUR, split) == ("a", "c", "d")
