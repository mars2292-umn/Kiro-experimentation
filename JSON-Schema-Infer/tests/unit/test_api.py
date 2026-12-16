"""The public API: the lazy exports, ``InferenceResult``, ``infer`` and ``infer_files`` (tasks 27.1 and 27.2)."""

from __future__ import annotations

import dataclasses
import json
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.provenance import to_json
from jsinfer.pipeline import infer as pipeline

DOCUMENTS: list[Any] = [{"id": i, "name": f"n{i}"} for i in range(6)]


@pytest.fixture
def config(empty_bundle: Path) -> RunConfiguration:
    return RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle)})


def test_importing_the_package_loads_nothing_heavy_and_every_name_resolves() -> None:
    script = """
import sys, jsinfer
assert not [name for name in sys.modules if name.startswith("jsinfer.")] and "numpy" not in sys.modules and "joblib" not in sys.modules
assert set(jsinfer.__all__) <= set(dir(jsinfer)) and not hasattr(jsinfer, "no_such_name")
from jsinfer import *
for name in jsinfer.__all__:
    assert getattr(jsinfer, name) is globals()[name] and globals()[name].__name__ == name
"""
    subprocess.run([sys.executable, "-c", script], check=True, timeout=120)


def test_the_result_holds_the_outputs_by_name(config: RunConfiguration) -> None:
    result = jsinfer.infer(DOCUMENTS, config)
    files = result.files()
    assert list(files) == ["schema.json", "explanation.json", "report.json", "effective-config.toml", "certificate.json"]
    assert files["schema.json"] == result.schema_bytes == jsinfer.emit_schema(result.schema) and json.loads(files["schema.json"]) == result.document
    assert files["explanation.json"] == result.provenance.to_bytes() and jsinfer.load_explanation(files["explanation.json"]) == result.provenance
    assert json.loads(files["report.json"]) == result.report.to_json()
    assert RunConfiguration.from_toml(files["effective-config.toml"].decode()) == result.config == config
    assert tomllib.loads(files["effective-config.toml"].decode())["run"]["workers"] == 1
    assert {pointer: to_json(record) for pointer, record in result.provenance.records.items()} == {
        result.pointers[constraint]: to_json(record) for constraint, record in result.schema.provenance.items()
    }
    assert jsinfer.load_schema(result.schema_bytes) == result.schema
    with pytest.raises(dataclasses.FrozenInstanceError):
        result.document = {}  # type: ignore[misc]


def test_infer_files_writes_no_file_and_takes_the_defaults(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "a.jsonl").write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(pipeline, "RunConfiguration", lambda: RunConfiguration(workers=1))  # every other setting at its default
    result = jsinfer.infer_files(["a.jsonl"])
    assert result.config == RunConfiguration(workers=1) and result.document["required"] == ["id", "name"]
    assert jsinfer.infer(DOCUMENTS).schema == result.schema
    assert [path.name for path in tmp_path.iterdir()] == ["a.jsonl"]


def test_values_that_are_not_json_are_refused_before_any_stage(config: RunConfiguration, monkeypatch: pytest.MonkeyPatch) -> None:
    stages: list[str] = []
    monkeypatch.setattr(pipeline.StageRunner, "run", lambda self, name, work: stages.append(name))
    looped: list[Any] = [1]
    looped.append({"a": looped})
    with pytest.raises(TypeError, match="document 1, /a/0: tuple is not a JSON value"):
        jsinfer.infer([{}, {"a": [(1, 2)]}], config)
    with pytest.raises(TypeError, match="the key 1 is int, not str"):
        jsinfer.infer([{1: 2}], config)
    with pytest.raises(ValueError, match="document 0, /1/a: the value contains itself"):
        jsinfer.infer([looped], config)
    assert stages == []


def test_a_value_json_cannot_carry_is_skipped_at_its_line(config: RunConfiguration) -> None:
    report = jsinfer.infer([{"a": 1.5}, {"a": float("nan")}, {"a": 2.5}], config).report
    (error,) = report["ingestion"]["errors"]
    assert (error["source"], error["line"], report["ingestion"]["skipped"]) == ("<documents>", 2, 1) and "NaN" in error["message"]


def test_no_document_raises_with_the_report_so_far(config: RunConfiguration) -> None:
    with pytest.raises(jsinfer.NoDocumentsError, match="no documents were supplied") as caught:
        jsinfer.infer(iter(()), config)
    report = caught.value.partial_report
    assert list(report["timings"]) == ["Model_Bundle", "Run_Configuration"] and report["run"]["configuration"]["seed"] == 0
    assert report["status"] == {"state": "failed", "stage": "Ingestor", "error": "no documents were supplied"}
    with pytest.raises(jsinfer.NoDocumentsError, match="no valid documents were found"):
        jsinfer.infer([float("inf")], config)


def test_a_failing_stage_raises_inference_error_naming_it(config: RunConfiguration, monkeypatch: pytest.MonkeyPatch) -> None:
    def fail(*_: Any) -> None:
        raise LookupError("broken")

    monkeypatch.setattr(pipeline, "_flatten", fail)
    with pytest.raises(jsinfer.InferenceError, match="ObservationStore: LookupError: broken") as caught:
        jsinfer.infer(DOCUMENTS, config)
    assert caught.value.stage == "ObservationStore" and isinstance(caught.value.__cause__, LookupError)
    assert list(caught.value.partial_report["timings"]) == ["Ingestor", "Model_Bundle", "Run_Configuration"]
