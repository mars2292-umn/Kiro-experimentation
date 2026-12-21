"""The Model_Bundle trained from the fixture corpus: what it holds, its manifest, and runs on it (task 33.6)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

import jsinfer
from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, SchemaSplit
from jsinfer.config.resources import SYNTH_COLLECTIONS
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import THRESHOLDS
from jsinfer.io.validator import Validator
from jsinfer.kernel.certify import certify
from jsinfer.learn.bundle import Missing, ModelBundle, TrainingManifest
from jsinfer.learn.decision_models import ONE_ANSWER, DecisionModel
from jsinfer.learn.features import feature_spec
from jsinfer.learn.fitting import NO_EXAMPLE
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.trainer import TrainingConfig
from tests.conftest import TINY_TRAINING, write_bundle
from tests.integration.test_pipeline import DOCUMENTS

SPLIT = SchemaSplit.load(TINY_TRAINING.parent / "corpus" / "split.json")
UNUSABLE = {"bad-pattern": "cannot compile", "impossible-order": "no attempt at a document was accepted"}


@pytest.fixture
def bundle(tiny_bundle: Path) -> ModelBundle:
    return ModelBundle.open(tiny_bundle, feature_spec())


@pytest.fixture
def manifest(tiny_bundle: Path) -> TrainingManifest:
    return TrainingManifest.from_json(json.loads((tiny_bundle / "manifest.json").read_bytes()))


def omissions(manifest: TrainingManifest) -> dict[str, dict[str, Any]]:
    return {one["artifact"]: one for one in manifest.omitted_artifacts}


# --- what the bundle holds ---------------------------------------------------------------------


def test_each_kind_has_a_calibrated_model_or_a_reason(bundle: ModelBundle, manifest: TrainingManifest) -> None:
    omitted, there = omissions(manifest), []
    for kind in JUDGMENT_CLASSES:
        name, model = f"dm.{kind}.synthetic", bundle.decision_model(kind)
        assert (name in omitted) == isinstance(model, Missing) == (name not in manifest.metrics), kind
        if isinstance(model, Missing):
            assert model == Missing("missing") and omitted[name]["reason"] and omitted[name]["class_counts"].keys() == set(JUDGMENT_CLASSES[kind])
            continue
        there.append(kind)
        assert isinstance(model, DecisionModel) and model.kind == kind
        found = model.predict_proba(np.zeros((1, feature_spec()["entries"][kind]["dimension"])))
        assert found.shape == (1, 2) and found.sum() == pytest.approx(1)
        # Calibrated: the stored model is not the classifier that was fitted to the training split alone.
        assert "Calibrated" in type(model.classifier).__name__
    # The fixture corpus is too small for the others at this size. The Record model gives one class only.
    assert {"record_or_map", "tuple_or_list"} <= set(there)
    assert omitted["dm.closed_or_open_record.synthetic"]["reason"] == ONE_ANSWER


def test_each_threshold_has_its_whole_record_or_a_reason(bundle: ModelBundle, manifest: TrainingManifest) -> None:
    omitted = omissions(manifest)
    assert set(bundle.threshold_names()) == THRESHOLDS.keys() - omitted.keys() and bundle.threshold_names()
    used = set()
    for name in bundle.threshold_names():
        record, spec = bundle.threshold_record(name), THRESHOLDS[name]
        assert isinstance(record, dict)
        assert record.keys() == {"technique", "decision_point", "objective", "admissible", "value", "objective_value", "n_examples", "training_data"}
        assert (record["technique"], record["decision_point"], record["objective"]) == (spec.technique, spec.decision_point, spec.objective)
        assert record["admissible"] == list(spec.admissible) and spec.problem(record["value"]) is None and record["n_examples"] >= 1
        used.add(record["training_data"])
    # No schema of the validation split declares a `dependentRequired` rule.
    assert omitted["cooccur.min_confidence"]["reason"] == NO_EXAMPLE
    assert len(used) == 1 and all(omitted[name]["reason"] for name in THRESHOLDS.keys() & omitted.keys())


def test_the_other_artifacts_are_there_and_whole_or_omitted_with_a_reason(bundle: ModelBundle, manifest: TrainingManifest) -> None:
    # The Corpus_Index is built from the training split (50). The Semantic_Type_Classifier is omitted until its stage is more than a placeholder (57).
    # The label models and the weakly supervised Decision_Models are omitted here because this configuration does not
    # enable weak supervision; `test_train_weak.py` trains with it.
    omitted = omissions(manifest)
    for name in ("corpus.index", "semantic_type", *(f"label_model.{kind}" for kind in JUDGMENT_CLASSES)):
        assert (name in manifest.artifacts) != (name in omitted), name
        assert name not in omitted or omitted[name]["reason"]
    for name in manifest.artifacts:
        assert not isinstance(bundle._verified(name), Missing), name
    assert not omitted.keys() & (manifest.artifacts.keys() | set(bundle.threshold_names()))


# --- its manifest ------------------------------------------------------------------------------


def test_the_manifest_says_what_the_bundle_was_made_from(manifest: TrainingManifest, tiny_bundle: Path) -> None:
    cfg = TrainingConfig.load(TINY_TRAINING)
    assert (manifest.bundle_id, manifest.trainer_version, manifest.seed) == (tiny_bundle.name, jsinfer.__version__, cfg.seed)
    assert manifest.training_config == cfg.to_json() and manifest.schema_split == {"id": SPLIT.id, "seed": SPLIT.seed}
    assert manifest.schemas == {name: [schema_id for schema_id in SPLIT.ids(name) if schema_id not in UNUSABLE] for name in (TRAIN, VAL)}
    assert [one["id"] for one in manifest.excluded_schemas] == list(UNUSABLE)
    assert all(UNUSABLE[one["id"]] in one["reason"] for one in manifest.excluded_schemas)

    used, count = {*manifest.schemas[TRAIN], *manifest.schemas[VAL]}, cfg.resources[SYNTH_COLLECTIONS]
    assert [(one["schema_id"], one["k"], one["split"]) for one in manifest.collections] == [
        (schema_id, k, SPLIT.split_of(schema_id)) for schema_id in sorted(used) for k in range(int(count))
    ]
    for one in manifest.collections:
        sampled = one["sampled_params"]
        assert sampled.keys() == {"size", "presence", "array_length", "enum_skew", "undeclared"} and 1 <= sampled["size"] <= 12  # noqa: PLR2004
        assert all(0 <= rate <= 1 for rate in sampled["presence"].values())

    assert manifest.example_exclusions.keys() == set(JUDGMENT_CLASSES)
    assert all(counts.keys() == {"unknown-label", "no-observation"} for counts in manifest.example_exclusions.values())
    assert any(counts["unknown-label"] for counts in manifest.example_exclusions.values())
    for metrics in manifest.metrics.values():
        assert metrics.keys() == {"n_val", "acc", "macro_f1", "ece_before", "ece_after"} and metrics["n_val"] >= 1
        assert all(0 <= metrics[name] <= 1 for name in ("acc", "macro_f1", "ece_before", "ece_after"))


def test_nothing_held_out_is_in_the_manifest(manifest: TrainingManifest) -> None:
    written = json.dumps(manifest.to_json())
    assert SPLIT.ids(HELDOUT) and not [schema_id for schema_id in SPLIT.ids(HELDOUT) if json.dumps(schema_id) in written]


# --- runs on it --------------------------------------------------------------------------------


def test_runs_with_and_without_the_models_are_sound_and_certified(tmp_path: Path, tiny_bundle: Path, empty_bundle: Path) -> None:
    data = tmp_path / "data.jsonl"
    data.write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    validator, found = Validator(), {}
    for name, held in (("tiny", tiny_bundle), ("empty", empty_bundle)):
        config = RunConfiguration.resolve({"model_bundle": str(held), "workers": 1})
        found[name] = result = jsinfer.infer_files([data], config)
        out = tmp_path / name
        out.mkdir()
        for file, content in result.files().items():
            (out / file).write_bytes(content)
        checked = certify(out / "certificate.json", [data], out, workers=1)
        # The tiny bundle holds outlier Learned_Thresholds, fitted on very little: its run sets documents aside. The empty one flags none.
        flagged = json.loads(result.certificate)["flagged"]
        assert (checked.documents, checked.flagged) == (len(DOCUMENTS) - len(flagged), len(flagged)) and len(flagged) < len(DOCUMENTS)
        assert name == "tiny" or flagged == []
        assert flagged == sorted({item["document"] for item in result.report["outliers"]["items"]})
        compiled = validator.compile(result.document)
        assert all(validator.is_valid(compiled, document) for index, document in enumerate(DOCUMENTS) if index not in flagged)
        assert jsinfer.infer_files([data], config).schema_bytes == result.schema_bytes

    sources = {name: [entry["cutoff"]["source"] for entry in result.report["decisions"] if entry.get("cutoff")] for name, result in found.items()}
    assert "Decision_Model comparison" in sources["tiny"] and "Decision_Model comparison" not in sources["empty"]
    missing = {name: {entry["name"] for entry in result.report["substitutions"]} for name, result in found.items()}
    assert {f"dm.{kind}.synthetic" for kind in JUDGMENT_CLASSES} <= missing["empty"]
    assert missing["tiny"] < missing["empty"]


def test_a_written_empty_bundle_is_read_as_a_hand_built_one(tmp_path: Path, empty_bundle: Path) -> None:
    built = write_bundle(tmp_path / "by-hand")
    reports = []
    for directory in (empty_bundle, built):
        read = ModelBundle.open(directory, feature_spec())
        assert (read.bundle_id == directory.name or directory == built) and read.artifact_names() == read.threshold_names() == []
        assert read.corpus_index() == read.semantic_classifier() == Missing("missing")
        assert all(read.decision_model(kind, trained) == Missing("missing") for kind in JUDGMENT_CLASSES for trained in ("synthetic", "weak"))
        result = jsinfer.infer(DOCUMENTS, RunConfiguration.resolve({"model_bundle": str(directory), "workers": 1}))
        reports.append((result.schema_bytes, result.report["substitutions"]))
    assert reports[0] == reports[1] and reports[0][1]
