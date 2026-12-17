"""Property 37: leakage guards (Requirements 23.6, 30.7, 30.8, 30.11).

A Schema_Split, the Real_Datasets and a training manifest are generated, with and without overlaps and identifiers the
corpus does not have. A stand-in for a benchmark counts the systems it runs. It runs them when the manifest holds none
of these and not at all otherwise, and the error names every one.

The clause on weak supervision, that the collections and documents of a Real_Dataset never reach it, comes with task 49.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.bench.leakage import Benchmark, LeakageError
from jsinfer.bench.real import RealDataset, RealDatasets
from jsinfer.bench.runner import BenchConfig
from jsinfer.bench.splits import HELDOUT, SPLITS, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry
from jsinfer.learn.bundle import ModelBundle, TrainingManifest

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
