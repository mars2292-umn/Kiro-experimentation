"""The evaluation data of the synthetic benchmark and the metrics of one inferred schema (tasks 39.2 and 39.3)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import Schema, Translation
from jsinfer.bench.runner import Excluded
from jsinfer.bench.splits import HELDOUT, TRAIN, SchemaSplit, SplitEntry
from jsinfer.bench.synthetic import (
    HELDOUT_BLOCK, METRICS, NO_HELDOUT, NO_NEGATIVES, NO_TRAINING, NOT_LOADED, PARTIAL, SyntheticData, evaluate, group_members, group_of, inclusion,
    prepare, value_key, write_documents,
)  # fmt: skip
from jsinfer.io.subschema import SubschemaChecker
from jsinfer.io.validator import Validator
from jsinfer.io.load import load_schema
from jsinfer.learn.mutations import OPERATOR_NAMES, negatives
from jsinfer.learn.synth import Distribution, GeneratorConfig, SyntheticGenerator

ORDER = {
    "type": "object",
    "properties": {"id": {"type": "integer", "minimum": 0, "maximum": 400}, "state": {"enum": ["new", "paid", "sent"]}, "note": {"type": "string", "maxLength": 6}},
    "required": ["id", "state"],
    "additionalProperties": False,
}
TINY = {"type": "object", "properties": {"n": {"type": "integer", "minimum": 0, "maximum": 11}}, "required": ["n"], "additionalProperties": False}


def prepared(schema: Any, sizes: tuple[int, ...] = (5, 20), count: int = 30, seed: int = 0, **resources: Any) -> SyntheticData:
    found = prepare(schema, "s", seed, sizes, count, {name.replace("__", "."): value for name, value in resources.items()})
    assert isinstance(found, SyntheticData), found
    return found


def keys(documents: Any) -> set[bytes]:
    return {value_key(json.loads(document) if isinstance(document, bytes) else document) for document in documents}


def test_one_collection_per_size_and_the_held_out_documents_of_the_count() -> None:
    data = prepared(ORDER)
    validator = Validator()
    compiled = validator.compile(ORDER)
    assert {size: len(documents) for size, documents in data.training.items()} == {5: 5, 20: 20} and len(data.positives) == 30
    assert all(validator.is_valid(compiled, json.loads(document)) for documents in data.training.values() for document in documents)
    assert all(validator.is_valid(compiled, document) for document in data.positives)
    assert data.negatives.negatives and not any(validator.is_valid(compiled, negative.document) for negative in data.negatives.negatives)
    assert data.truth == ORDER and data.schema_id == "s"


def test_no_held_out_document_is_in_a_training_collection_of_a_tiny_value_space() -> None:
    """Twelve documents exist. The training collections take most, and the rest must be drawn again and again."""
    data = prepared(TINY, sizes=(4, 6), count=40)
    training = keys(document for documents in data.training.values() for document in documents)
    assert len(data.positives) == 40 and not keys(data.positives) & training
    assert data.discarded > 0 and len(keys(data.positives)) <= 12 - len(training)


def test_a_number_is_compared_by_its_value() -> None:
    assert value_key({"a": 1.0, "b": [2]}) == value_key({"b": [2.0], "a": 1}) != value_key({"a": 1, "b": ["2"]})
    schema = {"enum": [1, 1.0, 2.0, 2]}  # two values, written four ways
    found = prepare(schema, "s", 0, (40,), 1, {"bench.synth_attempts": 300})
    assert isinstance(found, Excluded) and found.reason == NO_HELDOUT


def test_a_value_space_that_is_too_small_excludes_the_schema() -> None:
    found = prepare({"enum": ["a", "b", "c"]}, "s", 0, (30, 5), 5, {"bench.synth_attempts": 500})
    assert found == Excluded("s", NO_HELDOUT, "0 of 5 documents that no training collection holds, in 500 generated (bench.synth_attempts)")
    # The budget counts the documents drawn, whatever the blocks are.
    partly = prepare(TINY, "s", 0, (6,), 500, {"bench.synth_attempts": HELDOUT_BLOCK + 7})
    assert isinstance(partly, Excluded) and f"in {HELDOUT_BLOCK + 7} generated" in partly.detail and not partly.detail.startswith("0 of")


def test_the_budget_is_enough_when_the_documents_are_there() -> None:
    assert len(prepared(TINY, sizes=(2,), count=3, bench__synth_attempts=3 + 2).positives) == 3


@pytest.mark.parametrize(
    ("schema", "reason"),
    [
        (b"{", NOT_LOADED),
        ({"type": "object", "properties": {"a": {"$dynamicRef": "#x"}}}, PARTIAL),
        ({"type": "string", "allOf": [{"type": "integer"}]}, NO_TRAINING),
    ],
)
def test_a_schema_nothing_can_be_generated_from_is_excluded_with_the_reason(schema: Any, reason: str) -> None:
    found = prepare(schema, "s", 0, (5,), 5)
    assert isinstance(found, Excluded) and (found.id, found.reason) == ("s", reason) and found.detail


def test_a_rerun_gives_the_same_data_and_another_seed_other_data() -> None:
    first, again, other = prepared(ORDER), prepared(ORDER), prepared(ORDER, seed=1)
    assert (first.training, first.positives, first.negatives, first.discarded) == (again.training, again.positives, again.negatives, again.discarded)
    assert first.training != other.training and first.positives != other.positives


def test_the_data_of_a_size_does_not_depend_on_the_other_sizes() -> None:
    both, one = prepared(ORDER, sizes=(20, 5)), prepared(ORDER, sizes=(5,))
    assert both.training[5] == one.training[5] and both.negatives == one.negatives
    # The held-out documents are the same stream; the larger collection only takes more of it away.
    assert [document for document in one.positives if value_key(document) not in keys(both.training[20])][:10] == list(both.positives[:10])


def test_the_streams_the_data_is_drawn_from() -> None:
    """Collection n for the size n; collections 0, -1, ... for the held-out documents; the seed for all of it."""
    data = prepared(ORDER, sizes=(5, 20), count=HELDOUT_BLOCK + 20, seed=3)
    generator, model = SyntheticGenerator(), load_schema(ORDER)
    for size in (5, 20):
        fixed = GeneratorConfig(size=Distribution("constant", {"value": size}))
        assert data.training[size] == generator.collection(model, "s", size, fixed, 3).documents
    taken = keys(document for documents in data.training.values() for document in documents)
    drawn = [*generator.documents(model, HELDOUT_BLOCK, (3, "s", 0)), *generator.documents(model, HELDOUT_BLOCK, (3, "s", -1))]
    expected = [document for document in drawn if value_key(document) not in taken][: HELDOUT_BLOCK + 20]
    assert list(data.positives) == expected
    used = drawn.index(expected[-1], HELDOUT_BLOCK) + 1  # the documents drawn up to the last one kept
    assert data.discarded == used - len(expected) == sum(value_key(document) in taken for document in drawn[:used])
    assert data.negatives == negatives(ORDER, "s", 3) != negatives(ORDER, "s", 0)


def test_an_older_draft_is_re_emitted_as_the_ground_truth() -> None:
    old = {"$schema": "http://json-schema.org/draft-07/schema#", "definitions": {"n": {"type": "integer", "minimum": 0, "maximum": 99}}, "properties": {"a": {"$ref": "#/definitions/n"}}, "required": ["a"], "type": "object"}
    data = prepared(old, sizes=(5,), count=5)
    assert "$defs" in data.truth and "definitions" not in data.truth


# --- the evaluation of one inferred schema ---


def returned(schema: Any) -> Schema:
    return Schema(schema, schema, Translation("2020-12", False))


@pytest.fixture(scope="module")
def data() -> SyntheticData:
    return prepared(ORDER)


def judged(data: SyntheticData, schema: Any, tmp_path: Path) -> Any:
    docs = write_documents(tmp_path / "d" / "train.jsonl", data.training[20])
    assert docs.read_bytes() == b"".join(document + b"\n" for document in data.training[20])
    return evaluate(data, returned(schema), docs)


def test_the_ground_truth_itself_has_every_metric_at_its_best(data: SyntheticData, tmp_path: Path) -> None:
    found = judged(data, ORDER, tmp_path)
    assert sorted(found.metrics) == sorted(METRICS)
    assert (found.metrics["recall"], found.metrics["negative_rejection"], found.metrics["harmonic"]) == (1.0, 1.0, 1.0)
    produced = {negative.operator for negative in data.negatives.negatives}
    assert {name: found.metrics[f"rejection.{name}"] for name in OPERATOR_NAMES} == {name: 1.0 if name in produced else None for name in OPERATOR_NAMES}
    assert found.metrics["judgment.closed_or_open_record"] == 1.0 and found.metrics["judgment.tuple_or_list"] is None
    assert found.metrics["constraint_precision.required"] == found.metrics["constraint_recall.required"] == 1.0
    assert found.metrics["constraint_recall.format"] is None and found.metrics["schema_size"] > 1 and found.metrics["description_length"] > 0
    assert found.details["inclusion"] == {"relation": "equivalent", "inferred_in_truth": {"answer": "yes"}, "truth_in_inferred": {"answer": "yes"}}
    counts = {name: sum(negative.operator == name for negative in data.negatives.negatives) for name in OPERATOR_NAMES}
    assert found.details["operators"] == {name: {"produced": count, "rejected": count} for name, count in counts.items()} and sorted(found.details) == ["inclusion", "operators"]


def test_a_schema_that_accepts_everything(data: SyntheticData, tmp_path: Path) -> None:
    found = judged(data, {}, tmp_path)
    assert (found.metrics["recall"], found.metrics["negative_rejection"], found.metrics["harmonic"]) == (1.0, 0.0, 0.0)
    assert found.metrics["constraint_recall.required"] == 0.0 and found.metrics["constraint_precision.required"] is None
    assert found.metrics["judgment.closed_or_open_record"] == 0.0  # the labeled Path is not in the inferred schema
    relation = found.details["inclusion"]
    assert (relation["relation"], relation["inferred_in_truth"]["answer"], relation["truth_in_inferred"]) == ("superset", "no", {"answer": "yes"})
    validator = Validator()
    assert not validator.is_valid(validator.compile(ORDER), relation["inferred_in_truth"]["counterexample"]["value"])


def test_a_schema_that_is_too_narrow(data: SyntheticData, tmp_path: Path) -> None:
    narrow = {**ORDER, "properties": {**ORDER["properties"], "state": {"const": "new"}}}
    found = judged(data, narrow, tmp_path)
    accepted = sum(document["state"] == "new" for document in data.positives)
    assert found.metrics["recall"] == accepted / len(data.positives) < 1 and found.metrics["negative_rejection"] == 1.0
    assert found.details["inclusion"]["relation"] == "subset" and "counterexample" in found.details["inclusion"]["truth_in_inferred"]


def test_a_schema_the_loader_cannot_read_has_those_metrics_unavailable(data: SyntheticData, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from jsinfer.bench import synthetic
    from jsinfer.bench.metrics import Unavailable

    def refuse(schema: Any) -> Any:
        raise RecursionError("nested too deeply")

    monkeypatch.setattr(synthetic, "load_schema", refuse)
    found = judged(data, ORDER, tmp_path)
    why = Unavailable("the schema cannot be loaded: nested too deeply")
    assert found.metrics["judgment.record_or_map"] == found.metrics["constraint_precision.bound"] == why and found.metrics["recall"] == 1.0
    assert sorted(found.metrics) == sorted(METRICS) and found.details["inclusion"]["relation"] == "equivalent"


def test_the_forms_of_the_inclusion_relation() -> None:
    checker = SubschemaChecker()
    integer, number = {"type": "integer"}, {"type": "number"}
    assert inclusion(checker, integer, {"type": "string"})["relation"] == "incomparable"
    outside = inclusion(checker, integer, {"type": "integer", "unevaluatedProperties": False})
    assert outside == {"relation": "unsupported", "cause": "fragment", "document": "truth", "construct": "unevaluatedProperties", "pointer": outside["pointer"], "detail": ""}
    undecided = inclusion(SubschemaChecker(includes=lambda a, b, limits: False, search=lambda a, b, oracle, samples: None), integer, number)
    assert undecided == {"relation": "undecided", "inferred_in_truth": {"answer": "undecided"}, "truth_in_inferred": {"answer": "undecided"}}

    def broken(a: Any, b: Any, limits: Any) -> bool:
        raise KeyError("lost")

    failed = inclusion(SubschemaChecker(includes=broken), integer, number)
    assert (failed["relation"], failed["cause"]) == ("unsupported", "error") and "KeyError" in failed["detail"]


def test_the_group_of_a_schema_and_of_a_size() -> None:
    split = SchemaSplit("s", 0, (SplitEntry("a", "a", HELDOUT), SplitEntry("b", "b", TRAIN), SplitEntry("c", "a", HELDOUT)))
    assert group_members(split, "a") == ("a", "c") == group_members(split, "c") and group_members(split, "b") == ("b",)
    assert group_members(split, "unknown") == ("unknown",) and group_of(100) == "synthetic-100"
    assert NO_NEGATIVES
