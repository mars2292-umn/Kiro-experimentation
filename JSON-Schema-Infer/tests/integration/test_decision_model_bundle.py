"""Runs on a Model_Bundle that holds a Decision_Model (task 32.9): read from its file, asked, and replaced when it cannot be used."""

from __future__ import annotations

import dataclasses
import io
from pathlib import Path
from typing import Any

import joblib
import numpy as np
import pytest

from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.provenance import to_json
from jsinfer.learn.decision_models import DecisionModel, calibrate, train_decision_model
from jsinfer.learn.features import FEATURE_VERSION, feature_spec
from jsinfer.learn.trainer import KindExamples
from jsinfer.pipeline.infer import InferenceResult, infer
from tests.conftest import write_bundle

KIND, TECHNIQUE, ARTIFACT = "record_or_map", "decide.dm_record_map", "dm.record_or_map.synthetic"
FILE = "models/dm.record_or_map.synthetic.joblib"
OTHERS = {"closed_or_open_record", "closed_or_open_enum", "tuple_or_list", "merge_or_split"}
DOCUMENTS = [{"name": f"n{i}", "size": i} for i in range(30)]


class Even:
    """A classifier that cannot tell the classes apart."""

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        return np.full((len(x), 2), 0.5)


def trained() -> DecisionModel:
    """A Record-or-Map model of made-up examples in which many objects are those of a Map: wrong about DOCUMENTS."""
    names = feature_spec()["entries"][KIND]["features"]
    rows = np.zeros((80, len(names)))
    rows[:, names.index("objects")] = np.tile([1.0, 30.0], 40)
    held = KindExamples(KIND, rows, ("record", "map") * 40, (TRAIN,) * 40 + (VAL,) * 40, ("s",) * 80, (0,) * 80)
    model = train_decision_model(KIND, held, 0)
    assert isinstance(model, DecisionModel)
    found = calibrate(model, held.part(VAL))
    assert isinstance(found, DecisionModel)
    return found


def bundle(directory: Path, model: DecisionModel, spec: dict[str, Any] | None = None) -> Path:
    written = io.BytesIO()
    joblib.dump(model, written)
    return write_bundle(directory, files={FILE: written.getvalue()}, artifacts={ARTIFACT: FILE}, feature_spec=spec or feature_spec())


def run(directory: Path, **techniques: bool) -> InferenceResult:
    flags = {f"techniques.{name.replace('__', '.')}": state for name, state in techniques.items()}
    return infer(DOCUMENTS, RunConfiguration.resolve({"model_bundle": str(directory), "workers": 1, **flags}))


def decision(result: InferenceResult) -> dict[str, Any]:
    (found,) = [entry for entry in result.report["decisions"] if entry["kind"] == KIND]
    return found


def substitutions(result: InferenceResult) -> dict[tuple[str, str], str]:
    """The reason of each Decision_Model that is missing, by its artifact and Technique."""
    return {(entry["name"], entry["technique"]): entry["reason"] for entry in result.report["substitutions"] if entry["name"].startswith("dm.")}


def test_the_class_of_the_model_is_selected_and_recorded(tmp_path: Path) -> None:
    model = trained()
    result = run(bundle(tmp_path / "held", model))
    found = decision(result)
    assert (found["method"], found["selected"]) == ("decision_model", "map")
    # Both probabilities, the higher one as the Confidence, and the artifact as the cut-off.
    scores = {candidate["outcome"]: candidate["score"] for candidate in found["candidates"]}
    assert set(scores) == {"record", "map"} and sum(scores.values()) == pytest.approx(1) and scores["map"] > 0.9
    assert found["cutoff"]["source"] == "Decision_Model comparison" and found["cutoff"]["scores"] == scores
    assert found["details"]["decision_model"] == ARTIFACT
    # Of the choice of the model, not of the call: weak supervision is on and this bundle has no weakly supervised model.
    assert found["details"]["fallback"] == {"technique": "decide.weak_supervision", "reason": "missing-model"}
    off = decision(run(bundle(tmp_path / "off", model), decide__weak_supervision=False))
    assert off["details"]["fallback"] == {"technique": "decide.weak_supervision", "reason": "disabled"} and off["details"]["decision_model"] == ARTIFACT
    document = result.document
    assert "properties" not in document and isinstance(document["additionalProperties"], dict)
    record = to_json(next(held for constraint, held in result.schema.provenance.items() if constraint.keyword == "additionalProperties"))  # type: ignore[union-attr]
    assert record["technique"] == TECHNIQUE and record["confidence"] == scores["map"] and record["resolution"]["method"] == "decision_model"
    # The model that is there is not missing; the four that are not are named once each.
    missing = substitutions(result)
    assert len(missing) == len(OTHERS) and {name.split(".")[1] for name, _ in missing} == OTHERS and set(missing.values()) == {"missing"}


def test_equal_probabilities_fall_to_description_length(tmp_path: Path) -> None:
    result = run(bundle(tmp_path / "even", DecisionModel(KIND, "synthetic", FEATURE_VERSION, Even())))
    found = decision(result)
    assert (found["method"], found["selected"], found["cutoff"]["source"]) == ("mdl", "record", "MDL comparison")
    assert set(found["cutoff"]["scores"]) == {"record", "map"} and found["cutoff"]["scores"]["record"] < found["cutoff"]["scores"]["map"]
    assert (ARTIFACT, TECHNIQUE) not in substitutions(result)


@pytest.mark.parametrize("state", ["missing", "checksum", "feature-spec"])
def test_a_model_that_cannot_be_used_is_replaced_and_named(tmp_path: Path, state: str) -> None:
    spec = {**feature_spec(), "version": "0"} if state == "feature-spec" else None
    directory = bundle(tmp_path / state, trained(), spec) if state != "missing" else write_bundle(tmp_path / state, feature_spec=feature_spec())
    if state == "checksum":
        content = bytearray((directory / FILE).read_bytes())
        content[len(content) // 2] ^= 1
        (directory / FILE).write_bytes(content)
    result = run(directory)
    found = decision(result)
    assert (found["method"], found["selected"]) == ("mdl", "record")
    assert found["details"]["fallback"] == {"technique": TECHNIQUE, "reason": "missing-model"}
    named = [entry for entry in result.report["substitutions"] if entry["name"] == ARTIFACT]
    assert [(entry["technique"], entry["kind"], entry["reason"], entry["fallback"]) for entry in named] == [(TECHNIQUE, KIND, state, "decide.mdl")]
    # What is emitted is what a run without the Technique emits.
    off = run(directory, decide__dm_record_map=False)
    assert off.schema_bytes == result.schema_bytes and (ARTIFACT, TECHNIQUE) not in substitutions(off)
    assert decision(off)["details"]["fallback"] == {"technique": TECHNIQUE, "reason": "disabled"}


def test_the_model_is_not_asked_while_its_technique_is_off(tmp_path: Path) -> None:
    found = decision(run(bundle(tmp_path / "off", trained()), decide__dm_record_map=False))
    assert (found["method"], found["selected"]) == ("mdl", "record")


def test_every_worker_reads_the_model(tmp_path: Path) -> None:
    """Below the root the Judgment_Calls are made in other processes, with the same model."""
    held = bundle(tmp_path / "shared", trained())
    documents = [{"a": document, "b": document} for document in DOCUMENTS]
    alone, shared = (infer(documents, RunConfiguration.resolve({"model_bundle": str(held), "workers": workers})) for workers in (1, 2))
    assert alone.schema_bytes == shared.schema_bytes and alone.explanation_bytes == shared.explanation_bytes
    asked = [entry["path"] for entry in shared.report["decisions"] if entry["kind"] == KIND and entry["method"] == "decision_model"]
    assert len(asked) >= 2  # noqa: PLR2004
    assert dataclasses.replace(alone.config, workers=2) == shared.config
