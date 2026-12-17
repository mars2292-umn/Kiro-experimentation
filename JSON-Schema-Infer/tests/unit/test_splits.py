"""The corpus manifest and the Schema_Split files (task 31.3)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, ManifestEntry, Omitted, SchemaSplit, SplitEntry, SplitFileError

MANIFEST = {"schemas": [{"id": "b", "source": "fixture", "path": "s/b.json"}, {"id": "a", "source": "schemastore", "path": "a.json"}]}
SPLIT = {
    "id": "s1", "seed": 7,
    "schemas": [
        {"id": "é", "group": "g1", "split": "train"}, {"id": "a", "group": "g2", "split": "heldout"},
        {"id": "Z", "group": "g1", "split": "train"}, {"id": "m", "group": "g3", "split": "val"},
    ],
}  # fmt: skip


def written(directory: Path, held: Any) -> Path:
    path = directory / "file.json"
    path.write_text(held if isinstance(held, str) else json.dumps(held), encoding="utf-8")
    return path


def test_a_manifest_lists_its_schemas_in_order_and_reads_their_files(tmp_path: Path) -> None:
    (tmp_path / "s").mkdir()
    (tmp_path / "s" / "b.json").write_bytes(b' {"type": "object"}\n')
    manifest = CorpusManifest.load(written(tmp_path, MANIFEST))
    assert manifest.schemas == (ManifestEntry("a", "schemastore", "a.json"), ManifestEntry("b", "fixture", "s/b.json"))
    assert manifest.ids() == ["a", "b"] and manifest.schema_bytes("b") == b' {"type": "object"}\n'
    with pytest.raises(SplitFileError, match="'a': a.json cannot be read"):
        manifest.schema_bytes("a")
    with pytest.raises(SplitFileError, match="lists no schema 'c'"):
        manifest.schema_bytes("c")


def test_both_files_survive_a_round_trip_and_have_one_form(tmp_path: Path) -> None:
    for cls, held in ((CorpusManifest, MANIFEST), (SchemaSplit, SPLIT)):
        first = cls.load(written(tmp_path, held))
        first.write(tmp_path / "again.json")
        again = cls.load(tmp_path / "again.json")
        assert again == first
        again.write(tmp_path / "again.json")  # over an existing file
        reordered = cls.load(written(tmp_path, {**held, "schemas": held["schemas"][::-1]}))
        reordered.write(tmp_path / "reordered.json")
        assert (tmp_path / "again.json").read_bytes() == (tmp_path / "reordered.json").read_bytes()
        assert json.loads((tmp_path / "again.json").read_bytes()) == {**held, "schemas": sorted(held["schemas"], key=lambda entry: entry["id"])}
        assert sorted(p.name for p in tmp_path.iterdir()) == ["again.json", "file.json", "reordered.json"]
        (tmp_path / "reordered.json").unlink()


def test_the_fields_the_corpus_loader_adds_survive_a_round_trip(tmp_path: Path) -> None:
    entry = {**MANIFEST["schemas"][0], "snapshot": "r1", "positives": ["p/1.json", "p/2.json"], "negatives": ["n.json"], "catalog": ["tool"]}
    held = {"schemas": [entry], "omitted": [{"id": "z", "reason": "is not there"}, {"id": "y", "reason": "is not valid JSON"}]}
    manifest = CorpusManifest.load(written(tmp_path, held))
    assert manifest.entry("b") == ManifestEntry("b", "fixture", "s/b.json", "r1", ("p/1.json", "p/2.json"), ("n.json",), ("tool",))
    assert manifest.omitted == (Omitted("y", "is not valid JSON"), Omitted("z", "is not there"))
    assert manifest.entry("c") is None and manifest.file("p/1.json") == tmp_path / "p/1.json"
    manifest.write(tmp_path / "again.json")
    assert CorpusManifest.load(tmp_path / "again.json") == manifest
    assert json.loads((tmp_path / "again.json").read_bytes()) == {**held, "omitted": held["omitted"][::-1]}


def test_a_split_answers_for_listed_and_absent_schemas(tmp_path: Path) -> None:
    split = SchemaSplit.load(written(tmp_path, SPLIT))
    assert (split.id, split.seed) == ("s1", 7) and split.schemas[0] == SplitEntry("Z", "g1", "train")
    assert [split.split_of(id) for id in ("a", "m", "Z", "é", "absent")] == [HELDOUT, VAL, TRAIN, TRAIN, None]
    assert [split.ids(name) for name in (TRAIN, VAL, HELDOUT)] == [["Z", "é"], ["m"], ["a"]]
    with pytest.raises(ValueError, match="'test' is no split"):
        split.ids("test")


def without(held: dict[str, Any], name: str) -> dict[str, Any]:
    return {key: value for key, value in held.items() if key != name}


ENTRY, PLACE = MANIFEST["schemas"][0], SPLIT["schemas"][0]
BAD = [
    (CorpusManifest, "{", "is not valid JSON"),
    (CorpusManifest, [], "has no list 'schemas'"),
    (CorpusManifest, {}, "has no list 'schemas'"),
    (CorpusManifest, {"schemas": {}}, "has no list 'schemas'"),
    (CorpusManifest, {"schemas": ["a"]}, r"schemas\[0\] is not an object"),
    (CorpusManifest, {"schemas": [ENTRY, ENTRY]}, "lists the schema 'b' twice"),
    (CorpusManifest, {"schemas": [ENTRY, without(ENTRY, "path")]}, r"schemas\[1\] lacks the field 'path'"),
    (CorpusManifest, {"schemas": [{**ENTRY, "tests": []}]}, r"schemas\[0\] has an unknown field 'tests'"),
    (CorpusManifest, {"schemas": [{**ENTRY, "id": 1}]}, r"schemas\[0\]: 'id' is 1, not a string"),
    (CorpusManifest, {"schemas": [{**ENTRY, "source": "web"}]}, "schema 'b': 'web' is no source"),
    (CorpusManifest, {"schemas": [{**ENTRY, "path": "/b.json"}]}, "'/b.json' is not relative to the manifest"),
    (CorpusManifest, {"schemas": [{**ENTRY, "positives": ["/b.json"]}]}, "'/b.json' is not relative to the manifest"),
    (CorpusManifest, {"schemas": [{**ENTRY, "negatives": "n.json"}]}, r"schemas\[0\]: 'negatives' is 'n.json', not a list of strings"),
    (CorpusManifest, {"schemas": [{**ENTRY, "catalog": [1]}]}, "not a list of strings"),
    (CorpusManifest, {**MANIFEST, "omitted": 1}, "has no list 'omitted'"),
    (CorpusManifest, {**MANIFEST, "omitted": [{"id": "z"}]}, r"omitted\[0\] lacks the field 'reason'"),
    (CorpusManifest, {**MANIFEST, "path_of_file": "x"}, "the manifest has an unknown field 'path_of_file'"),
    (SchemaSplit, "nope", "is not valid JSON"),
    (SchemaSplit, without(SPLIT, "seed"), "the split lacks the field 'seed'"),
    (SchemaSplit, {**SPLIT, "seed": True}, "'seed' is True, not an integer"),
    (SchemaSplit, {**SPLIT, "cutoff": 0.9}, "the split has an unknown field 'cutoff'"),
    (SchemaSplit, {**SPLIT, "schemas": [PLACE, {**PLACE, "split": "val"}]}, "lists the schema 'é' twice"),
    (SchemaSplit, {**SPLIT, "schemas": [{**PLACE, "split": "test"}]}, "schema 'é': 'test' is no split; it is one of train, val, heldout"),
    (SchemaSplit, {**SPLIT, "schemas": [without(PLACE, "group")]}, r"schemas\[0\] lacks the field 'group'"),
]


@pytest.mark.parametrize(("cls", "held", "problem"), BAD, ids=[f"{cls.__name__}-{i}" for i, (cls, _, _) in enumerate(BAD)])
def test_a_bad_file_is_refused_with_its_name_and_the_problem(tmp_path: Path, cls: Any, held: Any, problem: str) -> None:
    path = written(tmp_path, held)
    with pytest.raises(SplitFileError, match=problem) as raised:
        cls.load(path)
    assert raised.value.path == path and str(raised.value).startswith(str(path))


def test_a_file_that_is_not_there_is_named(tmp_path: Path) -> None:
    with pytest.raises(SplitFileError, match="absent.json: cannot be read"):
        SchemaSplit.load(tmp_path / "absent.json")
