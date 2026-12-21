"""A training run with weak supervision over the fixture corpus and two fixture unlabeled collections, and runs on its
Model_Bundle (tasks 49.6 and 49.8): both Decision_Models of a kind are stored, a second run gives the same models, and
an inference run names the model that resolved each Judgment_Call."""

from __future__ import annotations

import hashlib
import json
import shutil
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import VAL
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import rng
from jsinfer.learn.bundle import Missing, ModelBundle, TrainingManifest, comparable
from jsinfer.learn.features import feature_spec
from jsinfer.learn.label_model import DawidSkene
from jsinfer.learn.labeling_functions import LABELING_FUNCTIONS
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.trainer import Trainer, TrainingConfig, TrainingState
from jsinfer.pipeline.infer import InferenceResult, infer_files
from tests.conftest import TINY_TRAINING

FIXTURES = TINY_TRAINING.parent
WEAK_SUPERVISION = "decide.weak_supervision"
TABLE = """
[weak_supervision]
enabled = true
unlabeled_manifest = "unlabeled/manifest.json"
real_datasets_manifest = "unlabeled/real.json"
slice_sizes = [8]
slices_per_size = 2
"""


@pytest.fixture(scope="module")
def runs(tmp_path_factory: pytest.TempPathFactory) -> tuple[list[Path], dict[str, np.ndarray]]:
    """Two bundles of the same configuration and seed, and validation-split feature vectors of each kind to probe them with."""
    root = tmp_path_factory.mktemp("weak")
    for name in ("corpus", "unlabeled"):
        (root / name).symlink_to(FIXTURES / name)
    (root / "train.toml").write_text(TINY_TRAINING.read_text() + TABLE)
    states: list[TrainingState] = []
    directories = [root / at / Trainer().run(TrainingConfig.load(root / "train.toml"), root / at, lambda *told: states.append(told[2])) for at in ("a", "b")]
    assert states[-1].examples is not None
    probes = {}
    for kind in JUDGMENT_CLASSES:
        rows = states[-1].examples.kinds[kind].part(VAL).features
        probes[kind] = rows[np.sort(rng(0, "test.probes", kind).choice(len(rows), size=min(20, len(rows)), replace=False))]
    return directories, probes


def manifest_of(directory: Path) -> TrainingManifest:
    return TrainingManifest.from_json(json.loads((directory / "manifest.json").read_bytes()))


def both(directory: Path) -> list[str]:
    """The kinds whose two Decision_Models the bundle holds."""
    held = manifest_of(directory).artifacts
    return [kind for kind in JUDGMENT_CLASSES if f"dm.{kind}.weak" in held and f"dm.{kind}.synthetic" in held]


# --- what the bundle holds (49.6, 49.7) ----------------------------------------------------------


def test_both_models_of_a_kind_are_stored_with_the_label_model(runs: tuple[list[Path], dict[str, np.ndarray]]) -> None:
    directory = runs[0][0]
    bundle, manifest = ModelBundle.open(directory, feature_spec()), manifest_of(directory)
    omitted = {one["artifact"]: one["reason"] for one in manifest.omitted_artifacts}
    assert manifest.unlabeled_collections == ["catalog", "logs"] and manifest.ws_excluded == [] and manifest.ws_removed_docs == 0
    assert both(directory)
    for kind in JUDGMENT_CLASSES:
        weak, label_model = f"dm.{kind}.weak", f"label_model.{kind}"
        # Each is there, listed with the digest of its file, or omitted with a reason.
        for name in (weak, label_model):
            assert (name in manifest.artifacts) != (name in omitted) and (name in manifest.artifacts or omitted[name])
            if name in manifest.artifacts:
                entry = manifest.artifacts[name]
                assert entry["path"] == f"models/{name}.{'joblib' if name == weak else 'json'}"
                assert hashlib.sha256((directory / entry["path"]).read_bytes()).hexdigest() == entry["sha256"]
        assert (label_model in manifest.artifacts) == (manifest.ws_examples[kind] > 0)
        assert weak not in manifest.artifacts or label_model in manifest.artifacts
        if label_model in manifest.artifacts:
            model = DawidSkene.load(directory / manifest.artifacts[label_model]["path"])
            assert model.to_json() == bundle.label_model(kind) and len(model.accuracies()) == sum(1 for function in LABELING_FUNCTIONS if function.kind == kind)
        else:
            assert bundle.label_model(kind) == Missing("missing")
        found = bundle.decision_model(kind, "synthetic+weak")
        assert isinstance(found, Missing) == (weak not in manifest.artifacts) == (weak not in manifest.metrics)
        if not isinstance(found, Missing):
            assert (found.kind, found.trained_with) == (kind, "synthetic+weak")
    for kind in both(directory):
        # The two models of a kind are measured on the same validation-split examples.
        assert manifest.metrics[f"dm.{kind}.weak"]["n_val"] == manifest.metrics[f"dm.{kind}.synthetic"]["n_val"]
        assert bundle.decision_model(kind).trained_with == "synthetic"
    assert set(manifest.ws_examples) == set(JUDGMENT_CLASSES) and sorted(one["id"] for one in manifest.labeling_functions) == sorted(function.id for function in LABELING_FUNCTIONS)
    for entry in manifest.labeling_functions:
        assert entry.keys() == {"id", "kind", "source", "coverage", "conflict", "est_acc", "measured_acc"}
        assert all(entry[name] is None or 0 <= entry[name] <= 1 for name in ("coverage", "conflict", "est_acc", "measured_acc"))
        assert (entry["coverage"] is None) == (entry["est_acc"] is None) and (entry["conflict"] is None) == (not entry["coverage"])


def test_a_second_run_gives_the_same_models(runs: tuple[list[Path], dict[str, np.ndarray]]) -> None:
    (one, two), probes = runs
    first, second = ModelBundle.open(one, feature_spec()), ModelBundle.open(two, feature_spec())
    assert first.bundle_id != second.bundle_id and comparable(manifest_of(one)) == comparable(manifest_of(two))
    compared = 0
    for kind, rows in probes.items():
        for trained_with in ("synthetic", "synthetic+weak"):
            ours, theirs = first.decision_model(kind, trained_with), second.decision_model(kind, trained_with)
            if isinstance(ours, Missing):
                assert ours == theirs
                continue
            expected, found = ours.predict_proba(rows), theirs.predict_proba(rows)
            assert np.array_equal(expected, found) and np.array_equal(expected.argmax(axis=1), found.argmax(axis=1))
            compared += trained_with != "synthetic"
        assert first.label_model(kind) == second.label_model(kind)
    assert compared


# --- runs on the bundle (49.8) -------------------------------------------------------------------


def run(directory: Path, on: bool) -> InferenceResult:
    return infer_files([FIXTURES / "unlabeled" / "catalog.jsonl"], RunConfiguration.resolve({"model_bundle": str(directory), "workers": 1, f"techniques.{WEAK_SUPERVISION}": on}))


def by_a_model(result: InferenceResult, kinds: list[str]) -> list[dict[str, Any]]:
    """The Judgment_Calls of the kinds that a Decision_Model resolved."""
    return [entry for entry in result.report["decisions"] if entry["kind"] in kinds and entry["method"] == "decision_model"]


def without_the_weak_models(directory: Path, to: Path, how: str) -> Path:
    """A copy of the bundle whose weakly supervised models are not listed, are not there, or are not the files the manifest lists."""
    shutil.copytree(directory, to)
    manifest = json.loads((to / "manifest.json").read_bytes())
    for name in [name for name in manifest["artifacts"] if name.endswith(".weak")]:
        file = to / manifest["artifacts"][name]["path"]
        if how == "unlisted":
            del manifest["artifacts"][name]
        elif how == "absent":
            file.unlink()
        else:
            file.write_bytes(file.read_bytes() + b"\0")
    (to / "manifest.json").write_text(json.dumps(manifest))
    return to


def test_the_weak_model_resolves_while_its_technique_is_on(runs: tuple[list[Path], dict[str, np.ndarray]]) -> None:
    directory = runs[0][0]
    kinds = both(directory)
    found = by_a_model(run(directory, True), kinds)
    assert found
    for entry in found:
        # The cut-off is the comparison of the probabilities, and the artifact that gave them is named beside it.
        assert entry["cutoff"]["source"] == "Decision_Model comparison" and set(entry["cutoff"]["scores"]) == set(JUDGMENT_CLASSES[entry["kind"]])
        assert entry["details"]["decision_model"] == f"dm.{entry['kind']}.weak" and entry["details"]["judgment_model"] == "weak"
        assert "fallback" not in entry["details"]


def test_the_synthetic_model_resolves_while_the_technique_is_off(runs: tuple[list[Path], dict[str, np.ndarray]]) -> None:
    directory = runs[0][0]
    found = by_a_model(run(directory, False), both(directory))
    assert found
    for entry in found:
        assert entry["cutoff"]["source"] == "Decision_Model comparison"
        assert entry["details"]["decision_model"] == f"dm.{entry['kind']}.synthetic" and entry["details"]["judgment_model"] == "synthetic"
        assert entry["details"]["fallback"] == {"technique": WEAK_SUPERVISION, "reason": "disabled"}


@pytest.mark.parametrize("how", ["unlisted", "absent", "altered"])
def test_the_synthetic_model_resolves_when_the_bundle_lacks_the_weak_one(runs: tuple[list[Path], dict[str, np.ndarray]], tmp_path: Path, how: str) -> None:
    directory = runs[0][0]
    kinds = both(directory)
    lacking = without_the_weak_models(directory, tmp_path / directory.name, how)
    # The reader reports the model as a missing artifact: not listed, or not the file whose digest the manifest holds.
    cause = "missing" if how == "unlisted" else "checksum"
    bundle = ModelBundle.open(lacking, feature_spec())
    assert all(bundle.decision_model(kind, "synthetic+weak") == Missing(cause) and not isinstance(bundle.decision_model(kind), Missing) for kind in kinds)
    found = by_a_model(run(lacking, True), kinds)
    assert found
    for entry in found:
        assert entry["details"]["decision_model"] == f"dm.{entry['kind']}.synthetic" and entry["details"]["judgment_model"] == "synthetic"
        assert entry["details"]["fallback"] == {"technique": WEAK_SUPERVISION, "reason": "missing-model"}
    # The same Judgment_Calls, resolved by the same model as with the Technique off.
    off = by_a_model(run(directory, False), kinds)
    assert [(entry["kind"], entry["path"], entry["selected"], entry["cutoff"]["scores"]) for entry in found] == [
        (entry["kind"], entry["path"], entry["selected"], entry["cutoff"]["scores"]) for entry in off
    ]
