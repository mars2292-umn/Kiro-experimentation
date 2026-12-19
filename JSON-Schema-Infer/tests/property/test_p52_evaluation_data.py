"""Property 52: Evaluation data preparation (Requirements 31.1, 33.3, 33.5).

Held_Out_Schemas with small and large value spaces, training sizes, counts
and seeds:

- when the data is prepared, every training collection has its size, the
  held-out Positive_Documents are as many as configured, the ground truth
  accepts each, and none is equal as a JSON value to a document of any
  training collection;
- when it is not, the schema is excluded, and a second run does the same.

Real_Datasets with planted unparseable documents, positives the known schema
rejects and negatives it accepts, for several k and seeds:

- exactly the planted documents are left out, each recorded with the dataset,
  its identifier and its reason, and the others stay in order;
- with fewer than two positives left the dataset is excluded with the count;
- the folds are a partition of the n documents into min(k, n) parts whose
  sizes differ by at most one, and a second run, as for another system,
  gives the same folds.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.bench.real import NEGATIVE_ACCEPTED, PARSE_FAILURE, POSITIVE_REJECTED, TOO_FEW, RealDataset, assign_folds, clean
from jsinfer.bench.runner import Excluded
from jsinfer.bench.synthetic import NO_HELDOUT, SyntheticData, prepare, value_key
from jsinfer.io.validator import Validator

VALIDATOR = Validator()
seeds = st.integers(0, 2**32)


@st.composite
def held_out_schemas(draw: st.DrawFn) -> dict[str, Any]:
    """An object schema of one to three fields, each with few values or many."""
    fields = {
        "small": st.sampled_from([{"type": "integer", "minimum": 0, "maximum": 2}, {"enum": ["a", "b"]}, {"type": "boolean"}, {"const": 1}]),
        "large": st.sampled_from([{"type": "integer", "minimum": 0, "maximum": 100_000}, {"type": "number", "minimum": 0, "maximum": 1}, {"type": "string", "minLength": 4, "maxLength": 12}]),
    }  # fmt: skip
    kinds = draw(st.lists(st.sampled_from(["small", "small", "large"]), min_size=1, max_size=3))
    properties = {f"f{number}": draw(fields[kind]) for number, kind in enumerate(kinds)}
    required = [name for name in properties if draw(st.booleans())]
    return {"type": "object", "properties": properties, "required": required, "additionalProperties": False}


# Feature: json-schema-inference, Property 52: Evaluation data preparation
@settings(deadline=None, suppress_health_check=[HealthCheck.too_slow])
@given(held_out_schemas(), st.lists(st.sampled_from([1, 2, 5, 12]), min_size=1, max_size=3, unique=True), st.integers(1, 12), seeds)
def test_held_out_documents_are_in_no_training_collection(schema: dict[str, Any], sizes: list[int], count: int, seed: int) -> None:
    resources = {"bench.synth_attempts": 150}
    found = prepare(schema, "held", seed, sizes, count, resources)
    again = prepare(schema, "held", seed, sizes, count, resources)
    if isinstance(found, Excluded):
        assert found == again and (found.id, found.reason) == ("held", NO_HELDOUT)
        return
    assert isinstance(again, SyntheticData) and (found.training, found.positives, found.negatives) == (again.training, again.positives, again.negatives)
    assert {size: len(documents) for size, documents in found.training.items()} == {size: size for size in sizes}
    compiled = VALIDATOR.compile(schema)
    training = {value_key(json.loads(document)) for documents in found.training.values() for document in documents}
    assert all(VALIDATOR.is_valid(compiled, json.loads(document)) for documents in found.training.values() for document in documents)
    assert len(found.positives) == count
    for document in found.positives:
        assert VALIDATOR.is_valid(compiled, document) and value_key(document) not in training
    assert not any(VALIDATOR.is_valid(compiled, negative.document) for negative in found.negatives.negatives)


KNOWN = {"type": "object", "properties": {"id": {"type": "integer", "minimum": 0}, "at": {"type": "string", "format": "date"}}, "required": ["id"]}
good = st.builds(lambda number, dated: {"id": number, **({"at": "2024-02-29"} if dated else {})}, st.integers(0, 50), st.booleans())
bad = st.sampled_from([{"id": -1}, {"id": "7"}, {}, {"id": 3, "at": "2023-02-29"}, [], None])  # one by its format alone
broken = st.sampled_from(["{", '{"id": 1', "[1,]", "nul", '{"id": 1}}'])
positives = st.lists(st.tuples(st.just("good"), good) | st.tuples(st.just("bad"), bad) | st.tuples(st.just("broken"), broken), max_size=14)
negatives = st.lists(st.tuples(st.just("good"), good) | st.tuples(st.just("bad"), bad) | st.tuples(st.just("broken"), broken), max_size=6)


def written(directory: Path, name: str, entries: list[tuple[str, Any]]) -> Path:
    path = directory / name
    path.write_text("".join((entry if kind == "broken" else json.dumps(entry)) + "\n" for kind, entry in entries), encoding="utf-8")
    return path


# Feature: json-schema-inference, Property 52: Evaluation data preparation
@settings(deadline=None, suppress_health_check=[HealthCheck.too_slow])
@given(positives, negatives, st.integers(2, 7), seeds)
def test_a_real_dataset_is_cleaned_of_what_was_planted_and_cut_into_folds(given_positives: list[tuple[str, Any]], given_negatives: list[tuple[str, Any]], k: int, seed: int) -> None:
    with tempfile.TemporaryDirectory() as held:
        directory = Path(held)
        (directory / "schema.json").write_text(json.dumps(KNOWN), encoding="utf-8")
        files = (written(directory, "docs.jsonl", given_positives),) if given_positives else ()
        rejected = (written(directory, "bad.jsonl", given_negatives),) if given_negatives else ()
        dataset = RealDataset("planted", files, directory / "schema.json", None, rejected)
        found, again = clean(dataset, seed, k), clean(dataset, seed, k)
    expected = [("planted", PARSE_FAILURE, f"docs.jsonl:{line}") for line, (kind, _) in enumerate(given_positives, start=1) if kind == "broken"]
    expected += [("planted", PARSE_FAILURE, f"bad.jsonl:{line}") for line, (kind, _) in enumerate(given_negatives, start=1) if kind == "broken"]
    expected += [("planted", POSITIVE_REJECTED, f"docs.jsonl:{line}") for line, (kind, _) in enumerate(given_positives, start=1) if kind == "bad"]
    expected += [("planted", NEGATIVE_ACCEPTED, f"bad.jsonl:{line}") for line, (kind, _) in enumerate(given_negatives, start=1) if kind == "good"]
    assert [(one.id, one.reason, one.document) for one in found.removed] == expected
    remaining = [entry for kind, entry in given_positives if kind == "good"]
    n = len(remaining)
    if n < 2:  # noqa: PLR2004
        assert found.dataset is None and found.excluded == Excluded("planted", TOO_FEW, f"{n} remain")
        return
    assert found.dataset is not None and again.dataset is not None and found.excluded is None
    assert list(found.dataset.positives) == remaining
    assert list(found.dataset.ids) == [f"docs.jsonl:{line}" for line, (kind, _) in enumerate(given_positives, start=1) if kind == "good"]
    supplied = [entry for kind, entry in given_negatives if kind == "bad"]
    if supplied:
        assert list(found.dataset.negatives) == supplied and found.dataset.negatives_source == "supplied"
    else:
        assert found.dataset.negatives_source == "generated" and found.dataset.negatives == again.dataset.negatives
    compiled = VALIDATOR.compile(KNOWN)
    assert not any(VALIDATOR.is_valid(compiled, document) for document in found.dataset.negatives)
    folds = found.dataset.folds
    assert folds == again.dataset.folds == assign_folds(n, k, seed, "planted")
    assert len(folds) == min(k, n) and sorted(position for fold in folds for position in fold) == list(range(n))
    assert max(map(len, folds)) - min(map(len, folds)) <= 1


# Feature: json-schema-inference, Property 52: Evaluation data preparation
@given(st.integers(1, 300), st.integers(2, 12), seeds, st.sampled_from(["a", "b#tests", "orders"]))
def test_the_folds_are_a_deterministic_partition(n: int, k: int, seed: int, dataset: str) -> None:
    folds = assign_folds(n, k, seed, dataset)
    assert folds == assign_folds(n, k, seed, dataset)
    assert len(folds) == min(k, n) and sorted(position for fold in folds for position in fold) == list(range(n))
    assert max(map(len, folds)) - min(map(len, folds)) <= 1 and all(list(fold) == sorted(fold) for fold in folds)
