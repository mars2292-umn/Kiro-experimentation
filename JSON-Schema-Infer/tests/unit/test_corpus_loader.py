"""The corpus loader and the ``corpus_schemas`` fixture over what it loads (task 35.2)."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.corpus_loader import CorpusError, load_corpus, revision_of
from jsinfer.bench.runner import Checkout
from jsinfer.bench.splits import CorpusManifest, ManifestEntry
from tests import conftest

TEXT, NUMBER = {"type": "string"}, {"type": "integer"}


def put(path: Path, content: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content if isinstance(content, str) else json.dumps(content), encoding="utf-8")


def catalog(**versions: dict[str, str]) -> dict[str, Any]:
    return {"schemas": [{"name": name, "url": f"https://www.schemastore.org/{name}.json", "versions": held} for name, held in versions.items()]}


@pytest.fixture
def store(tmp_path: Path) -> Checkout:
    """A SchemaStore checkout with one case of everything the loader handles."""
    root = tmp_path / "store"
    put(root / "REVISION", "r1\n")
    for name, schema in {"tool": TEXT, "tool-2": NUMBER, "plain": {"type": "null"}, "remote": {"$ref": "https://example.test/x"}, "bad": "{"}.items():
        put(root / "src/schemas/json" / f"{name}.json", schema)
    put(root / "src/schemas/json/README.md", "no schema")
    put(root / "src/test/tool/b.json", "\"b\"")
    put(root / "src/test/tool/a.json", "\"a\"")
    put(root / "src/test/tool/deep/c.json", "\"c\"")
    put(root / "src/test/tool/broken.json", "[1,")
    put(root / "src/test/tool/d.yaml", "d")
    put(root / "src/negative_test/tool/n.json", "1")
    put(root / "src/test/bad/x.json", "1")
    put(root / "src/negative_test/gone/y.json", "1")
    links = {"1": "https://json.schemastore.org/tool.json", "2": "https://json.schemastore.org/tool-2.json", "3": "https://example.test/plain.json"}
    put(root / "src/api/json/catalog.json", catalog(tool=links) | {"version": 1})
    return Checkout(root, "r1")


@pytest.fixture
def bench(tmp_path: Path) -> Checkout:
    root = tmp_path / "bench"
    put(root / "REVISION", "r2")
    rows = [("a", TEXT), ("a", NUMBER), ("A", NUMBER), ("A", TEXT), ("x/y", TEXT), ("b", "{")]
    lines = [json.dumps({"json_schema": held if isinstance(held, str) else json.dumps(held), "unique_id": name}) for name, held in rows]
    put(root / "Easy.jsonl", "\n".join([*lines, "nope", "", json.dumps({"unique_id": "c"})]) + "\n")
    put(root / "Hard.jsonl", lines[0])
    put(root / "notes.txt", "x")
    return Checkout(root, "r2")


def test_schemas_test_files_and_versions_of_schemastore(tmp_path: Path, store: Checkout) -> None:
    corpus = load_corpus(tmp_path / "corpus/manifest.json", store, None)
    assert corpus.ids() == ["schemastore:plain", "schemastore:remote", "schemastore:tool", "schemastore:tool-2"]
    assert corpus.entry("schemastore:tool") == ManifestEntry(
        "schemastore:tool", "schemastore", "../store/src/schemas/json/tool.json", "r1",
        positives=("../store/src/test/tool/a.json", "../store/src/test/tool/b.json", "../store/src/test/tool/deep/c.json"),
        negatives=("../store/src/negative_test/tool/n.json",), catalog=("tool",),
    )  # fmt: skip
    assert [corpus.entry(f"schemastore:{name}").catalog for name in ("tool-2", "plain")] == [("tool",), ()]
    assert json.loads(corpus.schema_bytes("schemastore:tool-2")) == NUMBER
    assert json.loads(corpus.file(corpus.entry("schemastore:tool").positives[0]).read_bytes()) == "a"


def test_what_is_left_out_is_recorded_and_takes_its_tests_with_it(tmp_path: Path, store: Checkout) -> None:
    omitted = {one.id: one.reason for one in load_corpus(tmp_path / "manifest.json", store, None).omitted}
    assert sorted(omitted) == [
        "schemastore:bad", "schemastore:negative_test/gone/y.json", "schemastore:test/bad/x.json",
        "schemastore:test/tool/broken.json", "schemastore:test/tool/d.yaml",
    ]  # fmt: skip
    assert omitted["schemastore:bad"].startswith("is not valid JSON") and omitted["schemastore:test/tool/broken.json"].startswith("is not valid JSON")
    assert omitted["schemastore:test/bad/x.json"].startswith("its schema is not valid JSON")
    assert omitted["schemastore:negative_test/gone/y.json"] == "its schema is not there"
    assert omitted["schemastore:test/tool/d.yaml"] == "is a .yaml file, not a JSON document"


@pytest.mark.skipif(os.name != "posix" or os.geteuid() == 0, reason="needs a file its owner cannot read")
def test_a_schema_that_cannot_be_read_is_left_out(tmp_path: Path, store: Checkout) -> None:
    file = store.path / "src/schemas/json/tool.json"
    file.chmod(0)
    try:
        corpus = load_corpus(tmp_path / "manifest.json", store, None)
    finally:
        file.chmod(0o600)
    omitted = {one.id: one.reason for one in corpus.omitted}
    assert "schemastore:tool" not in corpus.ids() and omitted["schemastore:tool"].startswith("cannot be read")
    assert omitted["schemastore:test/tool/a.json"].startswith("its schema cannot be read")


def test_every_line_of_jsonschemabench_gets_an_identifier_and_a_file_of_its_own(tmp_path: Path, bench: Checkout) -> None:
    corpus = load_corpus(tmp_path / "corpus/manifest.json", None, bench)
    assert corpus.ids() == [f"jsonschemabench:{name}" for name in ("Easy/A~3", "Easy/A~4", "Easy/a", "Easy/a~2", "Easy/x/y", "Hard/a")]
    assert [json.loads(corpus.schema_bytes(id)) for id in corpus.ids()] == [NUMBER, TEXT, TEXT, NUMBER, TEXT, TEXT]
    assert corpus.entry("jsonschemabench:Easy/x/y") == ManifestEntry("jsonschemabench:Easy/x/y", "jsonschemabench", "jsonschemabench/Easy/x%2Fy.json", "r2")
    assert [one.id for one in corpus.omitted] == ["jsonschemabench:Easy/b", "jsonschemabench:Easy/line 7", "jsonschemabench:Easy/line 9"]


def test_two_loads_write_one_manifest_and_touch_no_file_that_is_right(tmp_path: Path, store: Checkout, bench: Checkout) -> None:
    target = tmp_path / "corpus/manifest.json"
    first = load_corpus(target, store, bench)
    written, schema = target.read_bytes(), tmp_path / "corpus/jsonschemabench/Easy/a.json"
    os.utime(schema, (1, 1))
    put(tmp_path / "corpus/jsonschemabench/Easy/a~2.json", "stale")
    put(tmp_path / "corpus/mine.txt", "kept")
    assert load_corpus(target, store, bench) == first == CorpusManifest.load(target)
    assert target.read_bytes() == written and schema.stat().st_mtime == 1 and (tmp_path / "corpus/mine.txt").read_text() == "kept"
    assert json.loads(first.schema_bytes("jsonschemabench:Easy/a~2")) == NUMBER
    assert [entry.id for entry in first.schemas] == sorted(entry.id for entry in first.schemas)


def test_a_source_that_is_not_the_pinned_one_stops_the_load(tmp_path: Path, store: Checkout, bench: Checkout) -> None:
    target = tmp_path / "corpus/manifest.json"
    with pytest.raises(CorpusError, match="at the revision r1, not at r9"):
        load_corpus(target, Checkout(store.path, "r9"), bench)
    with pytest.raises(CorpusError, match="no such directory"):
        load_corpus(target, None, Checkout(tmp_path / "absent", "r2"))
    with pytest.raises(CorpusError, match="no source"):
        load_corpus(target, None, None)
    for content, problem in (('{"schemas": 1}', "has no list 'schemas'"), ("{", "is not valid JSON")):
        put(store.path / "src/api/json/catalog.json", content)
        with pytest.raises(CorpusError, match=problem):
            load_corpus(target, store, None)
    (bench.path / "REVISION").unlink()
    with pytest.raises(CorpusError, match="neither a git checkout nor an export"):
        load_corpus(target, None, bench)
    assert not target.exists()


def test_a_git_checkout_names_its_commit_and_must_be_unchanged(tmp_path: Path) -> None:
    def git(*arguments: str) -> str:
        given = ("-c", "user.name=t", "-c", "user.email=t@example.test", "-c", "commit.gpgsign=false")
        return subprocess.run(["git", "-C", str(tmp_path), *given, *arguments], capture_output=True, text=True, check=True).stdout.strip()

    git("init", "-q")
    put(tmp_path / "src/a.json", "1")
    git("add", ".")
    git("commit", "-q", "-m", "x")
    assert revision_of(tmp_path, ("src",)) == git("rev-parse", "HEAD")
    put(tmp_path / "other.json", "1")  # outside of what is read
    assert revision_of(tmp_path, ("src",)) == git("rev-parse", "HEAD")
    for name in ("src/new.json", "src/a.json"):
        put(tmp_path / name, "2")
        with pytest.raises(CorpusError, match="differ from the commit"):
            revision_of(tmp_path, ("src",))


def test_corpus_schemas_yields_the_supported_schemas_with_their_test_files(
    tmp_path: Path, store: Checkout, bench: Checkout, monkeypatch: pytest.MonkeyPatch
) -> None:  # fmt: skip
    monkeypatch.delenv(conftest.BENCH_ENVIRONMENT, raising=False)
    fixtures = conftest.corpus_schemas()
    assert len(fixtures) == len(list(conftest.SCHEMA_FIXTURES.glob("*.json")))
    config = tmp_path / "bench.toml"
    config.write_text('[corpus]\nschemastore = "store"\nschemastore_revision = "r1"\njsonschemabench = "bench"\njsonschemabench_revision = "r2"\n')
    monkeypatch.setenv(conftest.BENCH_ENVIRONMENT, str(config))
    found = conftest.corpus_schemas()
    assert found[: len(fixtures)] == fixtures
    pinned = {name: rest for name, *rest in found[len(fixtures) :]}
    # `schemastore:remote` is supported in part only.
    assert sorted(pinned) == [f"jsonschemabench:{name}" for name in ("Easy/A~3", "Easy/A~4", "Easy/a", "Easy/a~2", "Easy/x/y", "Hard/a")] + [
        "schemastore:plain", "schemastore:tool", "schemastore:tool-2",
    ]  # fmt: skip
    assert pinned["schemastore:tool"] == [TEXT, ["a", "b", "c"], [1]] and pinned["schemastore:plain"] == [{"type": "null"}, [], []]
    assert conftest.pinned_schemas(str(config), None) == tuple((name, *rest) for name, rest in pinned.items())
    sample = conftest.pinned_schemas(str(config), 2)
    assert len(sample) == 2 and any(name == "schemastore:tool" for name, *_ in sample)
