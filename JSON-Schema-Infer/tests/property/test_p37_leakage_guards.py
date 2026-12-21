"""Property 37: leakage guards (Requirements 23.6, 30.7, 30.8, 30.11).

A Schema_Split, the Real_Datasets and a training manifest are generated, with and without overlaps and identifiers the
corpus does not have. A stand-in for a benchmark counts the systems it runs. It runs them when the manifest holds none
of these and not at all otherwise, and the error names every one.

The clause on weak supervision: a manifest of unlabeled collections and Real_Datasets are written as files, with
entries that repeat, cannot be read, hold nothing, bear the identifier of a Real_Dataset, or share documents with
one, written another way (``1`` for ``1.0``, the keys in another order). What the Trainer hands to the inference runs
whose Judgment_Calls are voted on holds no collection of a Real_Dataset's identifier and no document of a
Real_Dataset, and the excluded identifiers and the count of removed documents are those of a computation made here.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any
from unittest import mock

from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.bench.leakage import Benchmark, LeakageError
from jsinfer.bench.real import RealDataset, RealDatasets
from jsinfer.bench.runner import BenchConfig
from jsinfer.bench.splits import HELDOUT, SPLITS, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry
from jsinfer.learn import trainer
from jsinfer.learn.bundle import ModelBundle, TrainingManifest
from jsinfer.learn.trainer import ALL_REAL, NO_DOCUMENT, REAL_IDENTIFIER, REPEATED, UNREADABLE, WHOLE, oracle_configuration, read_unlabeled, record_unlabeled

IDS = [f"s{i}" for i in range(8)]
COLLECTIONS = ["c0", "c1", "c2", "c3"]


@st.composite
def cases(draw: st.DrawFn) -> dict[str, Any]:
    groups = draw(st.lists(st.sampled_from("ghij"), min_size=len(IDS), max_size=len(IDS)))
    place = {group: draw(st.sampled_from(SPLITS)) for group in "ghij"}
    held_out = {id for id, group in zip(IDS, groups, strict=True) if place[group] == HELDOUT}
    real = draw(st.sets(st.sampled_from(COLLECTIONS)))
    # What a clean manifest may list, and then, or not, something it may not.
    free, other = [id for id in IDS if id not in held_out], [id for id in COLLECTIONS if id not in real]
    used = draw(st.lists(st.sampled_from(free), unique=True)) if free else []
    unlabeled = draw(st.lists(st.sampled_from(other), unique=True)) if other else []
    if draw(st.integers(0, 2)):
        used += draw(st.lists(st.sampled_from([*sorted(held_out), "x0", "x1"]), unique=True, max_size=3))
        unlabeled += draw(st.lists(st.sampled_from(sorted(real)), unique=True)) if real else []
    parts = [draw(st.sampled_from(["train", "val", "excluded", "collection"])) for _ in used]
    skipped = draw(st.lists(st.sampled_from(COLLECTIONS), unique=True))  # kept out of the training, so never an overlap
    return {"groups": dict(zip(IDS, groups, strict=True)), "place": place, "real": real, "used": list(zip(used, parts, strict=True)), "unlabeled": unlabeled, "skipped": skipped}


# Feature: json-schema-inference, Property 37: Leakage guards
@given(case=cases(), has_manifest=st.integers(0, 9).map(lambda at: at != 9))
def test_leakage_guards(case: dict[str, Any], has_manifest: bool) -> None:
    groups, place, real = case["groups"], case["place"], case["real"]
    split = SchemaSplit("s", 0, tuple(SplitEntry(id, groups[id], place[groups[id]]) for id in IDS))
    corpus = CorpusManifest(tuple(ManifestEntry(id, "fixture", f"{id}.json") for id in IDS), Path("manifest.json"))
    datasets = RealDatasets(tuple(RealDataset(id, (Path(id),), Path("schema.json")) for id in sorted(real)), ())

    def listed(part: str) -> list[str]:
        return [id for id, where in case["used"] if where == part]

    manifest: dict[str, Any] = {"bundle_id": "b", "artifacts": {}}
    if has_manifest:
        manifest = TrainingManifest(
            {}, 0, {"id": "s", "seed": 0}, {"train": listed("train"), "val": listed("val")},
            excluded_schemas=[{"id": id, "reason": ""} for id in listed("excluded")], collections=[{"schema_id": id, "k": 0} for id in listed("collection")],
            unlabeled_collections=case["unlabeled"], ws_excluded=[{"id": id, "reason": ""} for id in case["skipped"]], bundle_id="b",
        ).to_json()  # fmt: skip
    bundle = ModelBundle("b", Path("b"), manifest, {}, {}, None)
    ran: list[str] = []

    def benchmark() -> None:
        config = BenchConfig()
        Benchmark(config, corpus, split, bundle, datasets)
        ran.extend(config.systems)

    used = [id for id, _ in case["used"]]
    overlapping = {id: groups[id] for id in used if id in groups and place[groups[id]] == HELDOUT}
    unresolved, collections = {id for id in used if id not in groups}, set(case["unlabeled"]) & real
    if has_manifest and not (overlapping or unresolved or collections):
        benchmark()
        assert ran == list(BenchConfig().systems)
        event("proceeds")
        return
    try:
        benchmark()
        raise AssertionError("the benchmark ran")
    except LeakageError as error:
        assert ran == []
        if not has_manifest:
            assert error.missing is not None
            event("no training manifest")
            return
        assert (error.schemas, set(error.collections), set(error.unresolved), error.missing) == (overlapping, collections, unresolved, None)
        assert all(repr(name) in str(error) for name in (*overlapping, *overlapping.values(), *collections, *unresolved))
        event("aborts")


# --- weak supervision ---------------------------------------------------------------------------

# Values that are equal as JSON values in more than one spelling, and some that are not equal to any other.
SPELLINGS = [
    ['{"a": 1, "b": [1.0, 2]}', '{"b": [1, 2.0], "a": 1.0}'], ['{"x": "y"}', '{ "x" : "y" }'], ['{"n": 2}', '{"n": 2.0}'], ['{"n": "2"}'], ['{"a": 1}'], ['{}'],
    ['{"k": {"p": null, "q": true}}', '{"k": {"q": true, "p": null}}'], ['{"a": 1, "b": [2, 1]}'],
]  # fmt: skip
NAMES = ["logs", "orders", "events", "users"]
JUNK = "{not json"


def key(value: Any) -> str:
    """Equal for equal JSON values: a number by its value, an object whatever the order of its keys."""
    if isinstance(value, bool) or value is None or isinstance(value, str):
        return json.dumps(value)
    if isinstance(value, int | float):
        return f"n{float(value)!r}"
    if isinstance(value, list):
        return "[" + ",".join(key(one) for one in value) + "]"
    return "{" + ",".join(f"{json.dumps(name)}:{key(value[name])}" for name in sorted(value)) + "}"


@st.composite
def documents(draw: st.DrawFn, max_size: int = 5) -> list[str]:
    """Lines of a JSONL file: documents, each in one of its spellings."""
    return [draw(st.sampled_from(draw(st.sampled_from(SPELLINGS)))) for _ in range(draw(st.integers(1, max_size)))]


@st.composite
def unlabeled_cases(draw: st.DrawFn) -> dict[str, Any]:
    real = {name: (draw(documents()), draw(documents(2)) if draw(st.booleans()) else []) for name in draw(st.sets(st.sampled_from(NAMES), max_size=2))}
    entries = []
    for _ in range(draw(st.integers(0, 5))):
        form = draw(st.sampled_from(["documents", "documents", "documents", "junk", "gone"]))
        entries.append((draw(st.sampled_from(NAMES)), form, draw(documents()) if form == "documents" else []))
    return {"real": real, "entries": entries, "junk": draw(st.booleans())}


# Feature: json-schema-inference, Property 37: Leakage guards
@given(case=unlabeled_cases())
def test_leakage_guards_of_weak_supervision(case: dict[str, Any]) -> None:
    real, entries = case["real"], case["entries"]
    with tempfile.TemporaryDirectory() as held:
        directory = Path(held)
        datasets = []
        for name, (lines, negatives) in sorted(real.items()):
            (directory / f"real-{name}.jsonl").write_text("\n".join(lines) + "\n")
            (directory / f"bad-{name}.jsonl").write_text("\n".join(negatives) + "\n")
            datasets.append(RealDataset(name, (directory / f"real-{name}.jsonl",), directory / "schema.json", None, (directory / f"bad-{name}.jsonl",) if negatives else ()))
        listed = []
        for number, (name, form, lines) in enumerate(entries):
            if form != "gone":
                # A line that does not parse is skipped by the Ingestor and is no document of the collection.
                (directory / f"{number}.jsonl").write_text("\n".join([*lines, *([JUNK] if case["junk"] or form == "junk" else [])]) + "\n")
            listed.append({"id": name, "documents": f"{number}.jsonl"})
        (directory / "unlabeled.json").write_text(json.dumps({"collections": listed}))
        read = read_unlabeled(directory / "unlabeled.json", RealDatasets(tuple(datasets), ()))

        handed: list[list[Any]] = []

        def recorded(lines: Any, labels: Any, config: Any) -> list[Any]:
            assert labels is None
            handed.append([json.loads(line) for line in lines])
            return []

        with mock.patch.object(trainer, "_recorded", recorded):
            parts = record_unlabeled(read.collections, [1], 1, 0, 1, oracle_configuration(0))

    # The reference: what is left out, why, and how many documents are removed.
    taken = {key(json.loads(line)) for lines, negatives in real.values() for line in [*lines, *negatives]}
    seen: set[str] = set()
    kept: dict[str, list[str]] = {}
    excluded, removed = [], 0
    for name, form, lines in entries:
        if name in seen:
            excluded.append((name, REPEATED))
            continue
        seen.add(name)
        own = [line for line in lines if key(json.loads(line)) not in taken]
        if name in real:
            excluded.append((name, REAL_IDENTIFIER))
            continue
        removed += len(lines) - len(own)
        if form == "gone":
            excluded.append((name, UNREADABLE))
        elif form == "junk":
            excluded.append((name, NO_DOCUMENT))
        elif not own:
            excluded.append((name, ALL_REAL))
        else:
            kept[name] = [key(json.loads(line)) for line in own]
    assert [(name, reason.partition(":")[0]) for name, reason in read.excluded] == excluded and read.removed == removed
    assert {collection.id: [key(json.loads(document)) for document in collection.documents] for collection in read.collections} == kept

    # What reaches the runs whose Judgment_Calls are voted on: no collection of a Real_Dataset, no document of one.
    assert not {part.collection for part in parts} & real.keys() and {part.collection for part in parts} == kept.keys()
    assert len(handed) == len(parts) and all(key(document) not in taken for given in handed for document in given)
    assert {part.collection: [key(document) for document in given] for part, given in zip(parts, handed, strict=True) if part.part == WHOLE} == kept
    assert all(set(map(key, given)) <= set(kept[part.collection]) for part, given in zip(parts, handed, strict=True))
    event("a collection of a Real_Dataset's identifier" if any(reason == REAL_IDENTIFIER for _, reason in excluded) else "no such identifier")
    event("documents removed" if removed else "none removed")
