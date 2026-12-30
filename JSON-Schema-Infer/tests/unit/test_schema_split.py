"""The assignment of the corpus to the three splits (task 35.5)."""

from __future__ import annotations

import dataclasses
import json
from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.real import RealDataset, RealDatasets
from jsinfer.bench.splits import HELDOUT, SPLITS, TRAIN, VAL, CorpusManifest, ManifestEntry, Omitted, SchemaSplit, Snapshot, SplitError, assign_groups, build_split, content_digest
from jsinfer.config import resources


def fields(prefix: str, count: int = 12) -> dict[str, Any]:
    return {"properties": {f"{prefix}{i}": {} for i in range(count)}}


def corpus_of(directory: Path, schemas: dict[str, Any], **more: Any) -> CorpusManifest:
    entries = []
    for name, schema in sorted(schemas.items()):
        (directory / f"{name}.json").write_text(json.dumps(schema))
        entries.append(ManifestEntry(name, "fixture", f"{name}.json", "v1"))
    return CorpusManifest(tuple(entries), directory / "manifest.json", **more)


def parameters(train: float = 0.7, val: float = 0.1, heldout: float = 0.2) -> dict[str, Any]:
    return {**resources.defaults(), "split.train": train, "split.val": val, "split.heldout": heldout}


TEN = {name: fields(name) for name in "abcdefghij"}


@pytest.mark.parametrize(
    ("given", "words"),
    [
        ((0.0, 0.5, 0.5), "split.train does not"),
        ((0.5, 1.0, 0.5), "split.val does not"),
        ((0.5, 0.7, -0.2), "split.heldout does not"),
        ((float("nan"), 0.5, 0.5), "split.train does not"),
        ((1.5, -0.25, -0.25), "split.train, split.val, split.heldout does not"),
        ((0.7, 0.1, 0.1), "add up to 0.9"),
        ((0.7, 0.1, 0.2011), "add up to 1.0011"),
        ((0.7, 0.1, 0.1989), "add up to 0.9989"),
    ],
)
def test_invalid_proportions_are_named_and_nothing_is_written(tmp_path: Path, given: tuple[float, float, float], words: str) -> None:
    with pytest.raises(SplitError, match=words) as raised:
        build_split(tmp_path / "split.json", corpus_of(tmp_path, TEN), parameters(*given), 0)
    assert all(f"split.{name} = {value}" in str(raised.value) for name, value in zip(("train", "val", "heldout"), given, strict=True))
    assert not (tmp_path / "split.json").exists()


def test_a_sum_at_the_tolerance_is_accepted(tmp_path: Path) -> None:
    for heldout in (0.201, 0.199):
        assert build_split(tmp_path / "split.json", corpus_of(tmp_path, TEN), parameters(0.7, 0.1, heldout), 0).schemas


def test_a_split_without_a_schema_is_an_error_and_an_older_file_stays(tmp_path: Path) -> None:
    (tmp_path / "split.json").write_text("older")
    two = corpus_of(tmp_path, {"a": fields("a"), "b": fields("b")})
    with pytest.raises(SplitError, match="the split heldout: 2 schemas in 2 groups, 0 of them held out"):
        build_split(tmp_path / "split.json", two, parameters(), 0)
    with pytest.raises(SplitError, match="the split train and the split val"):
        build_split(tmp_path / "split.json", two, parameters(), 0, known=["a", "b"])
    with pytest.raises(SplitError, match="0 schemas"):
        build_split(tmp_path / "split.json", corpus_of(tmp_path, {}), parameters(), 0)
    assert (tmp_path / "split.json").read_text() == "older"


def test_the_whole_file(tmp_path: Path) -> None:
    corpus = corpus_of(tmp_path, TEN, omitted=(Omitted("gone", "is not there"),))
    split = build_split(tmp_path / "split.json", corpus, parameters(), 3)
    assert [len(split.ids(name)) for name in SPLITS] == [7, 1, 2] and split.seed == 3
    assert split.snapshots == (Snapshot("fixture", "v1"),) and split.omitted == corpus.omitted and split.synthetic_exclusions == ()
    assert split.cutoff is not None and (split.cutoff.selected, split.cutoff.effective, split.cutoff.criterion) == (1.0, 0.9, "BIC")
    assert [(one.id, one.configured, one.realized, one.deviates) for one in split.proportions] == [
        (HELDOUT, 0.2, 0.2, False), (TRAIN, 0.7, 0.7, False), (VAL, 0.1, 0.1, False),
    ]  # fmt: skip
    held = json.loads((tmp_path / "split.json").read_bytes())
    assert sorted(held) == ["cutoff", "id", "omitted", "proportions", "schemas", "seed", "snapshots"]
    assert sorted(held["cutoff"]) == ["bic", "components", "criterion", "effective", "pairs", "selected"]
    assert SchemaSplit.load(tmp_path / "split.json") == split


def test_equal_inputs_give_equal_bytes_and_the_identifier_follows_the_assignment(tmp_path: Path) -> None:
    corpus = corpus_of(tmp_path, TEN)
    first = build_split(tmp_path / "1.json", corpus, parameters(), 0, known=["c"])
    build_split(tmp_path / "2.json", corpus, parameters(), 0, known=["c"], workers=2)
    assert (tmp_path / "1.json").read_bytes() == (tmp_path / "2.json").read_bytes()
    others = [build_split(tmp_path / "3.json", corpus, parameters(), seed, known=["c"]) for seed in range(1, 6)]
    assert any(other.schemas != first.schemas for other in others)
    assert all((other.id == first.id) is (other.schemas == first.schemas) for other in others)


def test_the_group_of_a_known_schema_is_held_out(tmp_path: Path) -> None:
    schemas = {**TEN, "a-near": fields("a", 13)}
    for seed in range(5):
        split = build_split(tmp_path / "split.json", corpus_of(tmp_path, schemas), parameters(), seed, known=["a-near"])
        assert split.split_of("a") == split.split_of("a-near") == HELDOUT


def test_the_groups_like_a_known_schema_from_outside_are_held_out(tmp_path: Path) -> None:
    corpus = corpus_of(tmp_path, {**TEN, "a-near": fields("a", 11)})
    # `a` and the root are 13 Paths: 0.93 of those of 13 fields, and 0.87 of those of 14. `a-near` is in the group of `a`.
    near, far = (json.dumps(fields("a", count)).encode() for count in (13, 14))
    assert {build_split(tmp_path / "s", corpus, parameters(), seed, outside=[near]).split_of("a-near") for seed in range(5)} == {HELDOUT}
    assert HELDOUT not in {build_split(tmp_path / "s", corpus, parameters(), seed, outside=[far, b"{"]).split_of("a-near") for seed in range(5)}
    # The split names what it was made with, and reads it back; one made with none names none.
    made = build_split(tmp_path / "s", corpus, parameters(), 0, outside=iter([near, far, near]))
    assert made.outside == tuple(sorted({content_digest(near), content_digest(far)})) and SchemaSplit.load(tmp_path / "s") == made
    assert build_split(tmp_path / "s", corpus, parameters(), 0).outside == () and "outside" not in json.loads((tmp_path / "s").read_text())


def test_each_reason_to_generate_nothing_from_a_schema(tmp_path: Path) -> None:
    wrong = {
        "x1-invalid": {"type": 5}, "x2-root": [1], "x3-dialect": {"$schema": "http://json-schema.org/draft-03/schema#", "type": "object"},
        "x4-partial": {"properties": {"a": {"multipleOf": 2}, "b": {"multipleOf": 3}}}, "x5-old": {"$schema": "http://json-schema.org/draft-04/schema#", "type": 5},
        "x6-dialect-first": {"$schema": "http://example.test/mine", "type": 5}, "x7-fine": {"$schema": "http://json-schema.org/draft-04/schema#"},
    }  # fmt: skip
    split = build_split(tmp_path / "split.json", corpus_of(tmp_path, {**TEN, **wrong}), parameters(), 0)
    reasons = {one.id: one.reason for one in split.synthetic_exclusions}
    assert sorted(reasons) == sorted(wrong)[:-1] and all(split.split_of(id) in SPLITS for id in wrong)
    assert reasons["x1-invalid"].startswith("is not a valid schema: meta: not a valid 2020-12") and "root" in reasons["x2-root"]
    assert reasons["x3-dialect"] == "declares the unsupported dialect 'http://json-schema.org/draft-03/schema#'"
    assert reasons["x4-partial"] == "is supported in part only: multipleOf at /properties/a/multipleOf and 1 more"
    assert "draft-04" in reasons["x5-old"] and reasons["x6-dialect-first"] == "declares the unsupported dialect 'http://example.test/mine'"


def test_a_share_is_flagged_only_past_the_limit(tmp_path: Path) -> None:
    """0.75 is 0.05 from 0.70, also where the floats say a little more."""
    corpus = corpus_of(tmp_path, {f"s{i:02}": fields(f"s{i}x") for i in range(20)})
    known = [f"s{i:02}" for i in range(5)]  # 5 of 20 held out: 0.25
    at = build_split(tmp_path / "s", corpus, parameters(0.7, 0.1, 0.2), 0, known=known)
    assert {one.id: one.deviates for one in at.proportions}[HELDOUT] is False
    past = build_split(tmp_path / "s", corpus, parameters(0.7, 0.101, 0.199), 0, known=known)
    assert {one.id: one.deviates for one in past.proportions}[HELDOUT] is True


SHARES = {TRAIN: Fraction(7, 10), VAL: Fraction(1, 10), HELDOUT: Fraction(2, 10)}


def test_large_groups_come_first_and_each_goes_where_most_is_missing() -> None:
    sizes = {"big": 70, "held": 15, **{f"g{i}": 1 for i in range(15)}}
    assigned = assign_groups(sizes, ["held"], SHARES, 0)
    assert assigned["held"] == HELDOUT and assigned["big"] == TRAIN
    counts = {split: sum(sizes[group] for group, at in assigned.items() if at == split) for split in SPLITS}
    assert counts == {TRAIN: 70, VAL: 10, HELDOUT: 20}
    assert len({json.dumps(assign_groups(sizes, ["held"], SHARES, seed), sort_keys=True) for seed in range(5)}) > 1


def test_the_known_schemas_from_outside_are_listed_once() -> None:
    def real(id: str, schema: str, corpus_id: str | None = None) -> RealDataset:
        return RealDataset(id, (Path("d"),), Path(schema), corpus_id)

    held = RealDatasets((real("1", "z"), real("2", "y", "in"), real("3", "a"), real("4", "z")), ())
    assert held.outside() == [Path("a"), Path("z")] and held.corpus_ids() == ["in"]


def test_a_field_of_the_wrong_type_is_refused(tmp_path: Path) -> None:
    split = build_split(tmp_path / "split.json", corpus_of(tmp_path, TEN), parameters(), 0)
    held = json.loads((tmp_path / "split.json").read_bytes())
    from jsinfer.bench.splits import SplitFileError

    for change, problem in (
        ({"cutoff": {**held["cutoff"], "selected": "1"}}, "'selected' is '1', not a number"),
        ({"cutoff": {**held["cutoff"], "bic": [True]}}, "not a list of numbers"),
        ({"cutoff": 1}, "the cut-off is not an object"),
        ({"proportions": [{**held["proportions"][0], "deviates": 0}]}, "'deviates' is 0, not true or false"),
        ({"snapshots": held["snapshots"] * 2}, "lists the entry 'fixture' twice"),
        ({"synthetic_exclusions": 1}, "has no list 'synthetic_exclusions'"),
    ):
        (tmp_path / "bad.json").write_text(json.dumps({**held, **change}))
        with pytest.raises(SplitFileError, match=problem):
            SchemaSplit.load(tmp_path / "bad.json")
    whole = {**held, "cutoff": {**held["cutoff"], "selected": 1}}
    (tmp_path / "bad.json").write_text(json.dumps(whole))
    assert SchemaSplit.load(tmp_path / "bad.json") == dataclasses.replace(split) and type(SchemaSplit.load(tmp_path / "bad.json").cutoff.selected) is float
