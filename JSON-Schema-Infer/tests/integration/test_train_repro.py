"""Training again gives the same Model_Bundle, also in another process and with another worker count (task 33.7)."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import VAL
from jsinfer.core.determinism import rng
from jsinfer.learn.bundle import Missing, ModelBundle, TrainingManifest, comparable
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.trainer import Trainer, TrainingConfig, TrainingState
from tests.conftest import TINY_TRAINING

PROBES = 20  # of each kind, or all there are


def in_a_process(file: Path, out: Path, hash_seed: str) -> Path:
    command = [sys.executable, "-m", "jsinfer", "train", "-c", str(file), "--out", str(out)]
    environment = {**os.environ, "PYTHONHASHSEED": hash_seed}
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=300, check=True, env=environment)
    return out / done.stdout.splitlines()[-1].removeprefix("Model_Bundle: ")


@pytest.fixture(scope="module")
def runs(tmp_path_factory: pytest.TempPathFactory) -> tuple[list[Path], dict[str, np.ndarray]]:
    """Three bundles and a probe set: a run here, the same run in a process that hashes otherwise, and one with one worker."""
    root = tmp_path_factory.mktemp("repro")
    states: list[TrainingState] = []
    first = root / Trainer().run(TrainingConfig.load(TINY_TRAINING), root, lambda *told: states.append(told[2]))
    # The paths in the file are relative to it, and the manifest records them as written: the copy needs the corpus beside it.
    text = TINY_TRAINING.read_text()
    assert "workers = 4" in text
    other = root / "one-worker.toml"
    other.write_text(text.replace("workers = 4", "workers = 1"))
    (root / "corpus").symlink_to(TINY_TRAINING.parent / "corpus")
    directories = [first, in_a_process(TINY_TRAINING, root, "1"), in_a_process(other, root, "2")]

    assert states[-1].examples is not None
    probes = {}
    for kind in JUDGMENT_CLASSES:
        rows = states[-1].examples.kinds[kind].part(VAL).features
        picked = rng(0, "test.probes", kind).choice(len(rows), size=min(PROBES, len(rows)), replace=False)
        probes[kind] = rows[np.sort(picked)]
    return directories, probes


def manifest_of(directory: Path) -> dict[str, Any]:
    return comparable(TrainingManifest.from_json(json.loads((directory / "manifest.json").read_bytes())))


def without_workers(manifest: dict[str, Any]) -> dict[str, Any]:
    config = manifest["training_config"]
    return {**manifest, "training_config": {**config, "run": {name: value for name, value in config["run"].items() if name != "workers"}}}


@pytest.mark.parametrize("other", [1, 2], ids=["the same configuration", "another worker count"])
def test_two_runs_give_equal_bundles(runs: tuple[list[Path], dict[str, np.ndarray]], other: int) -> None:
    directories, probes = runs
    first, second = (ModelBundle.open(directories[at], feature_spec()) for at in (0, other))
    assert first.bundle_id != second.bundle_id
    compared = 0
    for kind, rows in probes.items():
        one, two = first.decision_model(kind), second.decision_model(kind)
        if isinstance(one, Missing):
            assert one == two
            continue
        expected, found = one.predict_proba(rows), two.predict_proba(rows)
        assert np.array_equal(expected, found) and np.array_equal(expected.argmax(axis=1), found.argmax(axis=1))
        compared += len(rows)
    assert compared >= PROBES

    assert first.threshold_names() == second.threshold_names() != []
    assert all(first.threshold_record(name) == second.threshold_record(name) for name in first.threshold_names())

    # Every file under `corpus/` has the same bytes: its digest is part of the manifests compared below.
    corpus = {name: entry for name, entry in first.manifest["artifacts"].items() if entry["path"].startswith("corpus/")}
    assert corpus.keys() == {"corpus.index", "corpus.paths"}
    for name, entry in corpus.items():
        assert second.manifest["artifacts"][name] == entry
        assert (directories[0] / entry["path"]).read_bytes() == (directories[other] / entry["path"]).read_bytes()

    ours, theirs = (manifest_of(directories[at]) for at in (0, other))
    if other == 1:
        assert ours == theirs
    else:
        assert ours != theirs and without_workers(ours) == without_workers(theirs)
