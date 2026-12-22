"""The nearest known schema of a run (task 50.9): its statuses in the report, and the outputs it leaves alone."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import jsinfer
from jsinfer.config.run_config import RunConfiguration
from jsinfer.corpus.index import indexed_schema
from jsinfer.io.load import load_schema
from jsinfer.learn.bundle import CORPUS_INDEX, CORPUS_PATHS
from tests.conftest import write_bundle, write_corpus_bundle

NEAREST = "corpus.nearest_schema"
BOOK = [{"owner": "o", "entries": [{"email": f"u{i}@h.example", "full_name": "A B", "group": "g", "phones": ["1"]}]} for i in range(12)]
BOOK_PATHS = ["$", "$.entries", "$.entries[*]", "$.entries[*].email", "$.entries[*].full_name", "$.entries[*].group", "$.entries[*].phones", "$.entries[*].phones[*]", "$.owner"]
EVERY = {"minhash.perm": 64, "lsh.bands": 64}  # a band per permutation: whatever shares a Path is retrieved
OFF = {f"techniques.{NEAREST}": False}


def run(bundle: Path, documents: list[Any] = BOOK, **settings: Any) -> Any:
    return jsinfer.infer(documents, RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **settings}))


def entry(result: Any) -> dict[str, Any]:
    (found,) = result.report["nearest"]
    assert found["kind"] == "schema" and result.report["status"] == {"state": "ok"}
    return found


def substitutions(result: Any) -> list[tuple[str, str, str]]:
    return [(one["name"], one["kind"], one["reason"]) for one in result.report["substitutions"] if one["technique"] == NEAREST]


def held(schema_id: str, document: Any) -> Any:
    return indexed_schema(schema_id, "by hand", load_schema(document), 8, 1000)


def test_found_the_fixture_schema_the_documents_were_shaped_after(tiny_bundle: Path) -> None:
    found = entry(run(tiny_bundle))
    assert found["status"] == "found" and (found["indexed"], found["paths"]) == (19, 9)
    assert found["nearest"] == {"id": "address-book", "source": "fixture", "similarity": 1.0, "shared": BOOK_PATHS, "only_inferred": [], "only_nearest": []}

    # One field more and one fewer: the three lists, each in order, and every other schema that shares a Path after it.
    other = [{**{key: value for key, value in document.items() if key != "owner"}, "Zone": 1, "added_at": 2} for document in BOOK]
    found = entry(run(tiny_bundle, other, **EVERY))
    nearest = found["nearest"]
    assert (nearest["id"], nearest["similarity"]) == ("address-book", 8 / 11)
    assert nearest["shared"] == [path for path in BOOK_PATHS if path != "$.owner"]
    assert (nearest["only_inferred"], nearest["only_nearest"]) == (["$.added_at", "$.zone"], ["$.owner"])
    after = [(one["id"], one["similarity"]) for one in found["next"]]
    assert len(after) == 5 and after == sorted(after, key=lambda one: (-one[1], one[0])) and all(0 < similarity <= 8 / 11 for _, similarity in after)
    assert all(one.keys() == {"id", "source", "similarity"} for one in found["next"])
    assert entry(run(tiny_bundle, other, **EVERY, **{"nearest.next": 0}))["next"] == []
    assert len(entry(run(tiny_bundle, other, **EVERY, **{"nearest.next": 2}))["next"]) == 2
    assert [one["name"] for one in run(tiny_bundle, other, **EVERY).report["resources"] if one["name"].startswith("nearest.")] == [
        "nearest.max_paths", "nearest.next", "nearest.ref_depth",
    ]  # fmt: skip


def test_not_found_when_no_retrieved_schema_shares_a_path(tmp_path: Path) -> None:
    """With one band a candidate has the signature of the inferred schema, which no schema with other fields has."""
    wide = held("wide", {"type": "object", "properties": {f"field{at}": {"type": "string"} for at in range(40)}})
    found = entry(run(write_corpus_bundle(tmp_path / "bundle", [wide]), **{"lsh.bands": 1}))
    assert found == {"kind": "schema", "status": "not_found", "indexed": 1, "paths": 9}


def test_disabled_is_its_own_status_and_changes_no_output(tiny_bundle: Path, tmp_path: Path, empty_bundle: Path) -> None:
    on, off = run(tiny_bundle), run(tiny_bundle, **OFF)
    assert entry(off) == {"kind": "schema", "status": "disabled"} and entry(on)["status"] == "found"
    assert (on.schema_bytes, on.explanation_bytes) == (off.schema_bytes, off.explanation_bytes)
    assert not [one for one in off.report["resources"] if one["name"].startswith("nearest.")]  # nothing was indexed or looked up
    # Disabled on a bundle without an index: no artifact is asked for.
    assert entry(run(empty_bundle, **OFF)) == {"kind": "schema", "status": "disabled"} and substitutions(run(empty_bundle, **OFF)) == []


def test_empty_index_when_no_schema_is_left(tmp_path: Path, tiny_bundle: Path) -> None:
    nothing = run(write_corpus_bundle(tmp_path / "nothing", []))
    assert entry(nothing) == {"kind": "schema", "status": "empty_index"} and substitutions(nothing) == []
    one = write_corpus_bundle(tmp_path / "one", [held("only", {"type": "object", "properties": {"owner": {"type": "string"}}})])
    assert entry(run(one, **EVERY))["nearest"]["id"] == "only"
    excluded = run(one, **EVERY, **{"corpus.exclude_ids": ["only"]})
    assert entry(excluded) == {"kind": "schema", "status": "empty_index"}
    assert (excluded.schema_bytes, excluded.explanation_bytes) == (run(one, **OFF).schema_bytes, run(one, **OFF).explanation_bytes)


def test_a_bundle_without_the_index_or_its_path_sets_is_a_missing_artifact(tmp_path: Path, empty_bundle: Path) -> None:
    result = run(empty_bundle)
    assert entry(result) == {"kind": "schema", "status": "missing_index", "artifact": CORPUS_INDEX, "reason": "missing"}
    assert substitutions(result) == [(CORPUS_INDEX, "nearest", "missing")]
    (substitution,) = [one for one in result.report["substitutions"] if one["technique"] == NEAREST]
    assert substitution["fallback"] == "no nearest known schema is looked up"
    assert (result.schema_bytes, result.explanation_bytes) == (run(empty_bundle, **OFF).schema_bytes, run(empty_bundle, **OFF).explanation_bytes)

    whole = write_corpus_bundle(tmp_path / "whole", [held("only", {"type": "object", "properties": {"owner": {"type": "string"}}})])
    index = (whole / "corpus" / "index.sqlite").read_bytes()
    no_paths = write_bundle(tmp_path / "no-paths", files={"corpus/index.sqlite": index}, artifacts={CORPUS_INDEX: "corpus/index.sqlite"})
    assert entry(run(no_paths)) == {"kind": "schema", "status": "missing_index", "artifact": CORPUS_PATHS, "reason": "missing"}
    (whole / "corpus" / "paths.jsonl").write_bytes(b"other bytes than the manifest has\n")
    spoiled = run(whole)
    assert entry(spoiled) == {"kind": "schema", "status": "missing_index", "artifact": CORPUS_PATHS, "reason": "checksum"}
    assert substitutions(spoiled) == [(CORPUS_PATHS, "nearest", "checksum")]
