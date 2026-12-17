"""The definitions of the Real_Datasets (task 35.3)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.real import ExcludedDataset, RealDataset, RealManifestError, load_real_datasets
from jsinfer.bench.splits import CorpusManifest, ManifestEntry


@pytest.fixture
def corpus(tmp_path: Path) -> CorpusManifest:
    for name in ("s/a.json", "s/b.json", "s/c.json", "s/p1.json", "s/p2.json", "s/n.json", "d/docs.jsonl", "d/bad.jsonl", "d/own.json"):
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text("{}")
    entries = (
        ManifestEntry("jsonschemabench:c", "jsonschemabench", "s/c.json", positives=("s/p1.json",)),
        ManifestEntry("schemastore:a", "schemastore", "s/a.json", positives=("s/p1.json", "s/p2.json"), negatives=("s/n.json",)),
        ManifestEntry("schemastore:b", "schemastore", "s/b.json", negatives=("s/n.json",)),
    )
    return CorpusManifest(entries, tmp_path / "manifest.json")


def manifest(directory: Path, *definitions: Any) -> Path:
    path = directory / "d" / "real.json"
    path.write_text(json.dumps({"datasets": definitions}))
    return path


def test_the_definitions_of_a_manifest(tmp_path: Path, corpus: CorpusManifest) -> None:
    held = load_real_datasets(
        manifest(
            tmp_path,
            {"id": "own", "documents": "docs.jsonl", "schema": "own.json", "negatives": ["bad.jsonl"], "ordering_key": "$.created"},
            {"id": "named", "documents": ["docs.jsonl", "bad.jsonl"], "corpus_schema": "schemastore:b"},
            {"id": "found", "documents": ".", "schema": "../s/c.json", "ordering_key": ""},
        ),
        corpus,
    )
    d = tmp_path / "d"
    assert held.datasets[:2] == (
        RealDataset("own", (d / "docs.jsonl",), d / "own.json", None, (d / "bad.jsonl",), "$.created"),
        RealDataset("named", (d / "docs.jsonl", d / "bad.jsonl"), tmp_path / "s/b.json", "schemastore:b"),
    )
    # A schema given by its path is recognized as the one of the corpus.
    assert (held.datasets[2].corpus_id, held.datasets[2].ordering_key) == ("jsonschemabench:c", "")
    assert held.excluded == () and held.corpus_ids() == ["jsonschemabench:c", "schemastore:a", "schemastore:b"]


def test_a_schemastore_schema_with_a_positive_test_file_is_a_dataset(tmp_path: Path, corpus: CorpusManifest) -> None:
    s = tmp_path / "s"
    expected = RealDataset("schemastore:a#tests", (s / "p1.json", s / "p2.json"), s / "a.json", "schemastore:a", (s / "n.json",))
    assert load_real_datasets(None, corpus).datasets == (expected,)
    (s / "p2.json").unlink()
    gone = load_real_datasets(None, corpus)
    assert gone.datasets == () and gone.excluded[0].id == "schemastore:a#tests" and "cannot be read" in gone.excluded[0].reason


GOOD = {"documents": "docs.jsonl", "schema": "own.json"}


@pytest.mark.parametrize(
    ("definition", "reason"),
    [
        ({"schema": "own.json"}, "has no Document_Collection"),
        ({**GOOD, "documents": []}, "has no Document_Collection"),
        ({**GOOD, "documents": [1]}, "'documents' is [1]"),
        ({"documents": "docs.jsonl"}, "has no known schema"),
        ({**GOOD, "corpus_schema": "schemastore:a"}, "has both 'schema' and 'corpus_schema'"),
        ({"documents": "docs.jsonl", "corpus_schema": "schemastore:z"}, "the corpus has no schema 'schemastore:z'"),
        ({**GOOD, "documents": "absent.jsonl"}, "absent.jsonl cannot be read"),
        ({**GOOD, "schema": "absent.json"}, "absent.json cannot be read"),
        ({**GOOD, "schema": "."}, "it is a directory"),
        ({**GOOD, "schema": 5}, "'schema' is 5, not a path"),
        ({**GOOD, "negatives": "absent.jsonl"}, "absent.jsonl cannot be read"),
        ({**GOOD, "ordering_key": "created"}, "the ordering key is no Path"),
        ({**GOOD, "ordering_key": 3}, "the ordering key is no Path"),
        ({**GOOD, "order": ""}, "has an unknown field 'order'"),
    ],
)
def test_a_definition_that_cannot_be_used_is_excluded_and_the_rest_stays(
    tmp_path: Path, corpus: CorpusManifest, definition: dict[str, Any], reason: str
) -> None:  # fmt: skip
    held = load_real_datasets(manifest(tmp_path, {"id": "x", **definition}, {"id": "y", **GOOD}), corpus)
    assert [dataset.id for dataset in held.datasets] == ["y", "schemastore:a#tests"]
    assert [one.id for one in held.excluded] == ["x"] and reason in held.excluded[0].reason


def test_an_identifier_is_needed_and_used_once(tmp_path: Path, corpus: CorpusManifest) -> None:
    taken = {"id": "schemastore:a#tests", **GOOD}
    held = load_real_datasets(manifest(tmp_path, {"id": "x", **GOOD}, {"id": "x", **GOOD}, GOOD, 7, taken), corpus)
    assert [dataset.id for dataset in held.datasets] == ["x", "schemastore:a#tests"] and held.datasets[1].corpus_id is None
    repeated, missing = "repeats the identifier of an earlier definition", "has no identifier"
    assert held.excluded == (
        ExcludedDataset("x", repeated), ExcludedDataset("datasets[2]", missing), ExcludedDataset("datasets[3]", missing),
        ExcludedDataset("schemastore:a#tests", repeated),
    )  # fmt: skip


@pytest.mark.parametrize(("content", "problem"), [(None, "cannot be read"), ("{", "is not valid JSON"), ("[]", "has no list"), ('{"datasets": 1}', "has no list")])
def test_a_file_without_definitions_is_an_error(tmp_path: Path, corpus: CorpusManifest, content: str | None, problem: str) -> None:
    path = tmp_path / "real.json"
    if content is not None:
        path.write_text(content)
    with pytest.raises(RealManifestError, match=problem):
        load_real_datasets(path, corpus)
