"""A training run on the fixture corpus: the Model_Bundle it writes, and two runs of it (tasks 33.1 to 33.4)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from jsinfer.bench.splits import TRAIN, VAL, SchemaSplit
from jsinfer.config.thresholds import THRESHOLDS
from jsinfer.learn.bundle import ModelBundle, TrainingManifest, comparable
from jsinfer.learn.decision_models import DecisionModel
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.trainer import Trainer, TrainingConfig
from tests.conftest import REPO_ROOT

CORPUS = REPO_ROOT / "tests" / "fixtures" / "corpus"


@pytest.fixture(scope="module")
def two_runs(tmp_path_factory: pytest.TempPathFactory) -> list[Path]:
    out = tmp_path_factory.mktemp("bundles")
    cfg = TrainingConfig({"inputs.corpus_manifest": "manifest.json", "inputs.schema_split": "split.json", "run.workers": 4}, CORPUS)
    return [out / Trainer().run(cfg, out) for _ in range(2)]


def test_the_bundle_of_the_fixture_corpus(two_runs: list[Path]) -> None:
    bundle = ModelBundle.open(two_runs[0], feature_spec())
    held = TrainingManifest.from_json(json.loads((two_runs[0] / "manifest.json").read_bytes()))
    models = [f"dm.{kind}.synthetic" for kind in JUDGMENT_CLASSES]
    assert bundle.artifact_names() == sorted(models) and held.metrics.keys() == set(models)
    for kind in JUDGMENT_CLASSES:
        model = bundle.decision_model(kind)
        assert isinstance(model, DecisionModel) and model.kind == kind
        assert held.metrics[f"dm.{kind}.synthetic"].keys() == {"n_val", "acc", "macro_f1", "ece_before", "ece_after"}

    split = SchemaSplit.load(CORPUS / "split.json")
    excluded = [one["id"] for one in held.excluded_schemas]
    assert excluded == ["bad-pattern", "impossible-order"]
    assert held.schemas == {name: [schema_id for schema_id in split.ids(name) if schema_id not in excluded] for name in (TRAIN, VAL)}
    # What is fitted and what is omitted are every Learned_Threshold. No fixture schema of the validation split declares `dependentRequired`.
    omitted = {one["artifact"] for one in held.omitted_artifacts}
    assert omitted & THRESHOLDS.keys() == {"cooccur.min_confidence", "cooccur.min_support"}
    assert set(bundle.threshold_names()) == THRESHOLDS.keys() - omitted


def test_two_runs_differ_in_the_identifier_and_the_time_only(two_runs: list[Path]) -> None:
    first, second = ({path.relative_to(run).as_posix(): path.read_bytes() for path in run.rglob("*") if path.is_file()} for run in two_runs)
    assert two_runs[0].name != two_runs[1].name and first.keys() == second.keys()
    assert [name for name in first if first[name] != second[name]] == ["manifest.json"]
    one, other = (TrainingManifest.from_json(json.loads(files["manifest.json"])) for files in (first, second))
    assert comparable(one) == comparable(other)
