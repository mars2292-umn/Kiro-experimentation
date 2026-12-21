"""The training manifest and the Model_Bundle writer (tasks 33.1 and 33.2)."""

from __future__ import annotations

import hashlib
import json
import re
from dataclasses import fields, replace
from pathlib import Path
from typing import Any

import numpy as np
import pytest

import jsinfer
from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.core.determinism import canonical_dumps
from jsinfer.learn import bundle
from jsinfer.learn.bundle import (
    CORPUS_INDEX, NOT_REPRODUCIBLE, SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING, Missing, ModelBundle, Omission, TrainingManifest, artifact_path, comparable,
    decision_model_artifact, write_bundle,
)  # fmt: skip
from jsinfer.learn.decision_models import DecisionModel, calibrate, train_decision_model
from jsinfer.learn.features import feature_spec
from jsinfer.learn.fitting import ThresholdRecord
from jsinfer.learn.trainer import KindExamples
from tests.conftest import REPO_ROOT
from tests.unit.test_source_lint import CLOCK, lint_source

KIND = "record_or_map"
MODEL = decision_model_artifact(KIND, "synthetic")

FILLED: dict[str, Any] = {
    "training_config": {"run": {"seed": 3, "workers": 1}},
    "seed": 3,
    "schema_split": {"id": "v1", "seed": 7},
    "schemas": {"train": ["b", "a"], "val": ["c"]},
    "excluded_schemas": [{"id": "z", "reason": "r"}, {"id": "y", "reason": "r"}],
    "collections": [{"schema_id": schema_id, "k": k, "split": "train", "sampled_params": {"size": 2}} for schema_id, k in (("b", 0), ("a", 10), ("a", 2))],
    "example_exclusions": {KIND: {"no-observation": 1}},
    "omitted_artifacts": [Omission("z", "r").to_json(), Omission("y", "r", {"record": 2, "map": 0}).to_json()],
    "metrics": {MODEL: {"n_val": 4, "acc": 0.5, "macro_f1": 0.25, "ece_before": 0.125, "ece_after": 0.1}},
    "unlabeled_collections": ["q", "p"],
    "ws_excluded": [{"id": "q", "reason": "r"}, {"id": "p", "reason": "r"}],
    "ws_removed_docs": 5,
    "labeling_functions": [{"id": "g"}, {"id": "f"}],
    "ws_examples": {KIND: 2},
    "trainer_version": "0.0.1",
    "artifacts": {MODEL: {"path": artifact_path(MODEL), "sha256": "0" * 64}},
    "bundle_id": "bundle-1",
    "created": "2026-12-16T00:00:00+00:00",
}
EMPTY = TrainingManifest(training_config={}, seed=0, schema_split={"id": "v1", "seed": 0}, schemas={"train": [], "val": []})


def record(name: str, value: float) -> ThresholdRecord:
    return ThresholdRecord(name, "variants.dbscan", "variant_grouping", "an objective", (0.0, 1.0), value, 0.5, 4, "d" * 64)


def trained_model() -> tuple[DecisionModel, np.ndarray]:
    size = feature_spec()["entries"][KIND]["dimension"]
    matrix = np.random.default_rng(0).random((60, size))
    labels = ["record" if row[0] > 0.5 else "map" for row in matrix]
    examples = KindExamples(KIND, matrix, tuple(labels), (TRAIN,) * 40 + (VAL,) * 20, ("s",) * 60, (0,) * 60)
    model = train_decision_model(KIND, examples, 0)
    assert isinstance(model, DecisionModel)
    calibrated = calibrate(model, examples.part(VAL))
    assert isinstance(calibrated, DecisionModel)
    return calibrated, matrix


# --- the manifest ------------------------------------------------------------------------------


def test_every_field_survives_a_round_trip_in_a_fixed_order() -> None:
    assert FILLED.keys() == {held.name for held in fields(TrainingManifest)}
    manifest = TrainingManifest(**FILLED)
    held = manifest.to_json()
    assert TrainingManifest.from_json(json.loads(canonical_dumps(held))) == manifest
    assert held["schemas"] == {"train": ["a", "b"], "val": ["c"]} and held["unlabeled_collections"] == ["p", "q"]
    assert [(one["schema_id"], one["k"]) for one in held["collections"]] == [("a", 2), ("a", 10), ("b", 0)]
    assert [one["artifact"] for one in held["omitted_artifacts"]] == ["y", "z"]
    assert [one["class_counts"] for one in held["omitted_artifacts"]] == [{"map": 0, "record": 2}, None]
    for name in ("excluded_schemas", "ws_excluded", "labeling_functions"):
        assert [one["id"] for one in held[name]] == sorted(one["id"] for one in FILLED[name]), name
    backwards = {name: list(reversed(value)) if isinstance(value, list) else value for name, value in FILLED.items()}
    assert canonical_dumps(TrainingManifest(**backwards).to_json()) == canonical_dumps(held)


def test_only_the_identifier_and_the_time_are_not_compared() -> None:
    manifest = TrainingManifest(**FILLED)
    assert NOT_REPRODUCIBLE == ("bundle_id", "created")
    assert comparable(manifest) == comparable(replace(manifest, bundle_id="bundle-2", created="later"))
    assert comparable(manifest).keys() == FILLED.keys() - {"bundle_id", "created"}
    for name, value in FILLED.items():
        other = value[1:] if isinstance(value, list) else {} if isinstance(value, dict) else value + 1 if isinstance(value, int) else value + "x"
        assert (comparable(manifest) == comparable(replace(manifest, **{name: other}))) == (name in NOT_REPRODUCIBLE), name


def test_a_manifest_has_exactly_its_fields() -> None:
    held = TrainingManifest(**FILLED).to_json()
    with pytest.raises(ValueError, match="extra"):
        TrainingManifest.from_json({**held, "extra": 1})
    del held["seed"]
    with pytest.raises(ValueError, match="seed"):
        TrainingManifest.from_json(held)


# --- the writer --------------------------------------------------------------------------------


def test_the_reader_loads_what_was_written(tmp_path: Path) -> None:
    model, matrix = trained_model()
    records = [record("dbscan.eps", 0.25), record("cooccur.min_confidence", 0.75)]
    identifier = write_bundle(tmp_path / "new" / "out", {MODEL: model}, records, EMPTY)
    directory = tmp_path / "new" / "out" / identifier
    assert re.fullmatch(r"bundle-[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", identifier)
    assert [path.name for path in directory.parent.iterdir()] == [identifier]

    read = ModelBundle.open(directory, feature_spec())
    assert read.bundle_id == identifier and read.artifact_names() == [MODEL] and read.threshold_names() == ["cooccur.min_confidence", "dbscan.eps"]
    for one in records:
        assert read.threshold(one.name) == one.value and read.threshold_record(one.name) == one.to_json()
    assert read.threshold_record("other") == Missing("missing")
    again = read.decision_model(KIND)
    assert np.array_equal(again.predict_proba(matrix), model.predict_proba(matrix))
    assert json.loads((directory / "feature_spec.json").read_bytes()) == json.loads(canonical_dumps(feature_spec()))

    written = TrainingManifest.from_json(json.loads((directory / "manifest.json").read_bytes()))
    assert written.bundle_id == identifier and written.trainer_version == jsinfer.__version__
    assert re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\+00:00", written.created)
    assert comparable(replace(written, artifacts={})) == comparable(EMPTY)


def test_every_artifact_has_its_file_and_the_digest_of_its_bytes(tmp_path: Path) -> None:
    source = tmp_path / "index.sqlite"
    source.write_bytes(b"SQLite format 3\x00")
    artifacts = {
        MODEL: {"a": 1}, decision_model_artifact(KIND, "weak"): {"a": 2}, SEMANTIC_CLASSIFIER: ["c"], SEMANTIC_MAPPING: {"b": 1, "a": 2},
        f"label_model.{KIND}": [1], CORPUS_INDEX: source, "corpus.paths": b"{}\n", "corpus.minhash.names": b"npz",
    }  # fmt: skip
    paths = {
        MODEL: f"models/dm.{KIND}.synthetic.joblib", decision_model_artifact(KIND, "weak"): f"models/dm.{KIND}.weak.joblib",
        SEMANTIC_CLASSIFIER: "models/semantic_type.joblib", SEMANTIC_MAPPING: "models/semantic_mapping.json",
        f"label_model.{KIND}": f"models/label_model.{KIND}.json", CORPUS_INDEX: "corpus/index.sqlite", "corpus.paths": "corpus/paths.jsonl",
        "corpus.minhash.names": "corpus/minhash.names.npz",
    }  # fmt: skip
    first, second = (tmp_path / "out" / write_bundle(tmp_path / "out", held, [], EMPTY) for held in (artifacts, dict(reversed(artifacts.items()))))
    listed = json.loads((first / "manifest.json").read_bytes())["artifacts"]
    assert {name: entry["path"] for name, entry in listed.items()} == paths
    assert all(hashlib.sha256((first / entry["path"]).read_bytes()).hexdigest() == entry["sha256"] for entry in listed.values())
    files = {path.relative_to(first).as_posix() for path in first.rglob("*") if path.is_file()}
    assert files == {*paths.values(), "manifest.json", "thresholds.json", "feature_spec.json"}
    assert first != second and json.loads((second / "manifest.json").read_bytes())["artifacts"] == listed
    assert (first / "corpus" / "index.sqlite").read_bytes() == source.read_bytes()
    assert (first / "models" / "semantic_mapping.json").read_bytes() == canonical_dumps({"a": 2, "b": 1})
    read = ModelBundle.open(first, feature_spec())
    assert read.corpus_index().path == first / "corpus" / "index.sqlite" and read.decision_model(KIND, "weak") == {"a": 2}


def test_a_model_trained_twice_has_one_digest(tmp_path: Path) -> None:
    digests = set()
    for _ in range(2):
        directory = tmp_path / write_bundle(tmp_path, {MODEL: trained_model()[0]}, [], EMPTY)
        digests.add(json.loads((directory / "manifest.json").read_bytes())["artifacts"][MODEL]["sha256"])
    assert len(digests) == 1


@pytest.mark.parametrize("name", ["", "dm", "dm.", "label_model.", "corpus.other", "other", "models/x"])
def test_a_name_no_artifact_has_is_refused(tmp_path: Path, name: str) -> None:
    with pytest.raises(KeyError):
        write_bundle(tmp_path, {name: 1}, [], EMPTY)
    assert list(tmp_path.iterdir()) == []


@pytest.mark.parametrize("failing", ["_write_artifact", "feature_spec", "rename"])
def test_a_failure_leaves_nothing(tmp_path: Path, monkeypatch, failing: str) -> None:
    def fail(*_: Any) -> None:
        assert any(tmp_path.iterdir()), "the failure comes while the bundle is being built"
        raise OSError("no space left")

    monkeypatch.setattr(*((Path, "rename", fail) if failing == "rename" else (bundle, failing, fail)))
    with pytest.raises(OSError, match="no space left"):
        write_bundle(tmp_path, {MODEL: 1}, [record("dbscan.eps", 0.5)], EMPTY)
    assert list(tmp_path.iterdir()) == []


@pytest.mark.parametrize("name", [MODEL, "dbscan.eps"])
def test_what_is_written_is_not_listed_as_omitted(tmp_path: Path, name: str) -> None:
    with pytest.raises(ValueError, match=re.escape(name)):
        write_bundle(tmp_path / "out", {MODEL: 1}, [record("dbscan.eps", 0.5)], replace(EMPTY, omitted_artifacts=[Omission(name, "r").to_json()]))
    assert not (tmp_path / "out").exists()


# --- the clock and the identifier --------------------------------------------------------------


def test_the_time_and_the_identifier_are_taken_in_this_module_only() -> None:
    sources = REPO_ROOT / "src" / "jsinfer" / "learn"
    text = {name: (sources / f"{name}.py").read_text(encoding="utf-8") for name in ("bundle", "trainer")}
    assert text["bundle"].count("uuid.uuid4()") == 1 and text["bundle"].count("datetime.now(") == 1
    assert lint_source(text["bundle"], "learn/bundle.py") == [] and lint_source(text["trainer"], "learn/trainer.py") == []
    for moved in ("\nimport uuid\nNAME = uuid.uuid4()\n", "\nfrom datetime import UTC, datetime\nCREATED = datetime.now(UTC)\n"):
        found = lint_source(text["trainer"] + moved, "learn/trainer.py")
        assert found and {violation.rule for violation in found} == {CLOCK}
