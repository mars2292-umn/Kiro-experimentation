"""The leakage check, and that nothing runs before it (task 35.7)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.leakage import Benchmark, LeakageError, check_leakage, open_benchmark
from jsinfer.bench.runner import BenchConfig
from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry, SplitFileError, content_digest
from jsinfer.learn.bundle import ModelBundle, TrainingManifest, write_bundle

PLACES = {"a": ("a", TRAIN), "b": ("b", VAL), "held": ("held", HELDOUT), "near": ("held", HELDOUT)}


@pytest.fixture
def config(tmp_path: Path) -> BenchConfig:
    for id in PLACES:
        (tmp_path / f"{id}.json").write_text("{}")
    (tmp_path / "docs.jsonl").write_text("{}\n")
    CorpusManifest(tuple(ManifestEntry(id, "fixture", f"{id}.json") for id in PLACES), tmp_path / "m").write(tmp_path / "corpus.json")
    SchemaSplit("s", 0, tuple(SplitEntry(id, *place) for id, place in PLACES.items())).write(tmp_path / "split.json")
    (tmp_path / "real.json").write_text(json.dumps({"datasets": [{"id": "orders", "documents": "docs.jsonl", "corpus_schema": "held"}]}))
    tables = {"corpus": {"manifest": "corpus.json", "split": "split.json"}, "data": {"real_datasets": "real.json"}, "run": {"model_bundle": "bundle"}}
    return BenchConfig.from_tables(tables, tmp_path)


def trained(config: BenchConfig, schemas: dict[str, Any] | None = None, **more: Any) -> None:
    """Put a Model_Bundle with this training manifest where the configuration says."""
    manifest = TrainingManifest({}, 0, {"id": "s", "seed": 0}, schemas if schemas is not None else {"train": ["a"], "val": ["b"]}, **more)
    (config.base / write_bundle(config.base, {}, [], manifest)).rename(config.base / "bundle")


def run(config: BenchConfig) -> list[str]:
    """A stand-in for a benchmark: it opens the inputs, runs a system, and writes a result."""
    opened = open_benchmark(config)
    opened.config.out.mkdir()
    (opened.config.out / "result.json").write_text("{}")
    return ["ran"]


def refused(config: BenchConfig) -> LeakageError:
    with pytest.raises(LeakageError) as raised:
        run(config)
    assert not config.out.exists()
    return raised.value


def test_a_clean_manifest_lets_the_benchmark_run(config: BenchConfig) -> None:
    excluded = [{"id": "orders", "reason": "is a Real_Dataset"}]
    trained(config, unlabeled_collections=["mine"], ws_excluded=excluded, collections=[{"schema_id": "a", "k": 0}], excluded_schemas=[{"id": "b", "reason": ""}])
    assert run(config) == ["ran"] and (config.out / "result.json").is_file()


@pytest.mark.parametrize(
    "given",
    [
        {"schemas": {"train": ["a", "near"], "val": []}},
        {"excluded_schemas": [{"id": "near", "reason": "x"}]},
        {"collections": [{"schema_id": "near", "k": 0}]},
    ],
)
def test_a_member_of_a_held_out_group_stops_it(config: BenchConfig, given: dict[str, Any]) -> None:
    trained(config, **given)
    error = refused(config)
    assert (error.schemas, error.collections, error.unresolved) == ({"near": "held"}, (), ()) and "'near'" in str(error) and "group 'held'" in str(error)


def test_the_group_counts_and_not_the_split_of_the_schema_alone(config: BenchConfig) -> None:
    """A file written by hand may divide a group."""
    trained(config)
    SchemaSplit("s", 0, (SplitEntry("a", "held", TRAIN), *(SplitEntry(id, *PLACES[id]) for id in ("b", "held", "near")))).write(config.schema_split)
    assert refused(config).schemas == {"a": "held"}


def test_the_collection_of_a_real_dataset_stops_it(config: BenchConfig) -> None:
    trained(config, unlabeled_collections=["mine", "orders"])
    error = refused(config)
    assert (error.schemas, error.collections, error.unresolved) == ({}, ("orders",), ()) and "'orders'" in str(error)


def test_a_schema_the_corpus_lacks_stops_it(config: BenchConfig) -> None:
    trained(config, {"train": ["a", "z", "y"], "val": []})
    error = refused(config)
    assert error.unresolved == ("y", "z") and all(name in str(error) for name in ("'y'", "'z'"))


def test_every_overlap_is_in_one_error(config: BenchConfig) -> None:
    trained(config, {"train": ["near", "z"], "val": ["held"]}, unlabeled_collections=["orders"])
    error = refused(config)
    assert (error.schemas, error.collections, error.unresolved) == ({"held": "held", "near": "held"}, ("orders",), ("z",))
    assert len(str(error).splitlines()) == 4


def test_a_bundle_without_a_training_manifest_stops_it(config: BenchConfig) -> None:
    trained(config)
    file = config.base / "bundle" / "manifest.json"
    whole = json.loads(file.read_bytes())
    for held in ({"bundle_id": "x", "artifacts": {}}, {**whole, "schemas": ["a"]}, {**whole, "schemas": {"train": 5}}, {**whole, "collections": [{}]}, {**whole, "collections": ["a"]}):
        file.write_text(json.dumps(held))
        error = refused(config)
        assert error.missing is not None and "no training manifest" in str(error) and str(file) in str(error)


def test_a_benchmark_cannot_be_built_around_the_check(config: BenchConfig) -> None:
    trained(config)
    opened = open_benchmark(config)
    check_leakage(opened.split, opened.bundle, opened.real_datasets)
    bad = SchemaSplit("s", 0, tuple(SplitEntry(id, id, HELDOUT) for id in PLACES))
    with pytest.raises(LeakageError):
        Benchmark(config, opened.corpus, bad, opened.bundle, opened.real_datasets)
    assert isinstance(opened.bundle, ModelBundle)


def test_a_split_made_from_other_inputs_is_refused(config: BenchConfig) -> None:
    trained(config)
    real = config.base / "real.json"
    real.write_text(real.read_text().replace('"held"', '"a"'))
    with pytest.raises(SplitFileError, match="does not hold out the known schema 'a'"):
        run(config)
    SchemaSplit("s", 0, (SplitEntry("a", "a", TRAIN),)).write(config.schema_split)
    with pytest.raises(SplitFileError, match="does not assign the schemas"):
        run(config)
    assert not config.out.exists()


def test_a_known_schema_from_outside_that_the_split_was_not_made_with_is_refused(config: BenchConfig) -> None:
    # A Real_Dataset added after the Schema_Split was made, with a copy of a training schema as its known schema.
    trained(config)
    (config.base / "mine.json").write_text('{"type": "object"}')
    real = json.loads((config.base / "real.json").read_text())
    real["datasets"].append({"id": "mine", "documents": "docs.jsonl", "schema": "mine.json"})
    (config.base / "real.json").write_text(json.dumps(real))
    with pytest.raises(SplitFileError, match="was not made with the known schema .*mine.json of a Real_Dataset as it is now; make the Schema_Split again"):
        run(config)
    assert not config.out.exists()
    # Made with it, the split names it by its contents.
    entries = tuple(SplitEntry(id, *place) for id, place in PLACES.items())
    SchemaSplit("s", 0, entries, outside=(content_digest(b'{"type": "object"}'),)).write(config.schema_split)
    assert run(config) == ["ran"]
    # The file changed since: what is similar to it now was not held out.
    (config.base / "mine.json").write_text('{"type": "array"}')
    with pytest.raises(SplitFileError, match="was not made with"):
        open_benchmark(config)
