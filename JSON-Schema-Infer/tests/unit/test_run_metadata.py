"""The run metadata and the Kernel stamp in the Inference_Report (task 25.7)."""

from __future__ import annotations

import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tomllib
from importlib import metadata
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.report import SECTIONS, InferenceError
from jsinfer.kernel.stamp import kernel_stamp
from jsinfer.pipeline import infer as pipeline
from jsinfer.pipeline.infer import LOCKED_PACKAGES, ValueSource, run_pipeline
from tests.conftest import REPO_ROOT

TIMESTAMP = re.compile(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{6}Z")
DOCUMENTS: list[Any] = [{"id": i, "tags": ["a", "b"][: i % 3], "at": {"x": i / 2, "y": f"v{i}"}} for i in range(30)]


def configured(bundle: Path, **flags: Any) -> RunConfiguration:
    return RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **flags})


def test_locked_packages_is_the_runtime_closure_of_the_lock_file() -> None:
    held = {package["name"]: package for package in tomllib.loads((REPO_ROOT / "uv.lock").read_text(encoding="utf-8"))["package"]}
    reached, waiting = set(), ["jsinfer"]
    while waiting:
        name = waiting.pop()
        if name not in reached:
            reached.add(name)
            waiting += [needed["name"] for needed in held[name].get("dependencies", [])]  # under every marker; the dev group is elsewhere
    assert list(LOCKED_PACKAGES) == sorted(reached - {"jsinfer"})


def test_the_run_section_holds_the_metadata_of_the_run(empty_bundle: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(pipeline, "LOCKED_PACKAGES", (*LOCKED_PACKAGES, "no-such-package"))
    config = configured(empty_bundle, seed=7)
    report = run_pipeline(ValueSource(DOCUMENTS), config).report
    run = report["run"]
    assert (run["seed"], run["model_bundle"], run["workers"]) == (7, empty_bundle.name, 1)
    assert run["jsinfer_version"] == jsinfer.__version__ and run["cpython_version"] == platform.python_version()
    installed = {str(found.metadata["Name"]).lower().replace("_", "-"): found.version for found in metadata.distributions()}
    assert run["packages"] == {name: installed[name] for name in LOCKED_PACKAGES if name in installed}  # one that is not installed is left out
    assert set(LOCKED_PACKAGES) - set(installed) <= {"typing-extensions"}  # needed below CPython 3.13 only
    settings = {name: list(value) if isinstance(value, tuple) else value for name, value in config.settings().items()}
    assert run["configuration"] == {name: value for name, value in settings.items() if name != "workers"}
    assert TIMESTAMP.fullmatch(run["started"]) and TIMESTAMP.fullmatch(run["finished"]) and run["started"] <= run["finished"]


def test_every_section_is_written_as_canonical_json(empty_bundle: Path) -> None:
    report = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle)).report
    assert tuple(json.loads(report.to_bytes())) == SECTIONS and json.loads(report.to_bytes()) == report.to_json()
    assert {entry["name"] for entry in report["resources"]} >= {"ingest.chunk_size", "soundness.max_passes", "workers"}
    # Pattern induction ran, and read its sample size; no other Technique that samples did.
    assert {entry["name"] for entry in report["resources"] if entry["name"].startswith("sample.")} <= {"sample.patterns"}


def test_a_failed_run_carries_both_timestamps(empty_bundle: Path) -> None:
    with pytest.raises(InferenceError) as caught:
        run_pipeline(ValueSource([{1, 2}]), configured(empty_bundle))
    run = caught.value.partial_report["run"]
    assert TIMESTAMP.fullmatch(run["started"]) and TIMESTAMP.fullmatch(run["finished"])
    assert run["model_bundle"] == empty_bundle.name and caught.value.partial_report["kernel"]["verified"] is kernel_stamp().verified


def test_the_kernel_section_is_the_stamp_of_the_installed_kernel(empty_bundle: Path) -> None:
    stamp = kernel_stamp()
    assert run_pipeline(ValueSource([1]), configured(empty_bundle)).report["kernel"] == {
        "version": stamp.version, "source_sha256": stamp.digest, "verified": stamp.verified,
    }  # fmt: skip


RUN = """
import json, sys
import jsinfer
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.report import comparable_json
from jsinfer.pipeline.infer import run_pipeline

if __name__ == "__main__":
    config = RunConfiguration.resolve({"workers": int(sys.argv[2]), "model_bundle": sys.argv[3]})
    result = run_pipeline([sys.argv[1]], config)
    print(json.dumps({"file": jsinfer.__file__, "schema": result.schema_bytes.decode(), "report": comparable_json(result.report)}))
"""


def in_a_process(tmp_path: Path, bundle: Path, workers: int, **environment: str) -> dict[str, Any]:
    script, documents = tmp_path / "run.py", tmp_path / "documents.jsonl"
    script.write_text(RUN, encoding="utf-8")
    documents.write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    done = subprocess.run(
        [sys.executable, str(script), str(documents), str(workers), str(bundle)], cwd=tmp_path, capture_output=True, text=True, check=False,
        stdin=subprocess.DEVNULL, timeout=300, env={**os.environ, **environment},
    )  # fmt: skip
    assert done.returncode == 0, done.stderr
    return json.loads(done.stdout)


def test_reports_differ_in_the_exempt_items_only(tmp_path: Path, empty_bundle: Path) -> None:
    runs = [in_a_process(tmp_path, empty_bundle, workers, PYTHONHASHSEED=seed) for workers, seed in ((1, "0"), (2, "1"))]
    assert runs[0] == runs[1]


def test_a_changed_kernel_file_is_reported_and_stops_nothing(tmp_path: Path, empty_bundle: Path) -> None:
    copied = tmp_path / "changed" / "jsinfer"
    shutil.copytree(REPO_ROOT / "src" / "jsinfer", copied, ignore=shutil.ignore_patterns("__pycache__"))
    changed = copied / "kernel" / "_generated" / "Api.py"
    content = changed.read_bytes()
    at = content.index(b"# ")  # a blank in a comment: the Kernel does what it did
    changed.write_bytes(content[: at + 1] + b"_" + content[at + 2 :])
    found = in_a_process(tmp_path, empty_bundle, 1, PYTHONPATH=str(copied.parent))
    assert Path(found["file"]).is_relative_to(copied.resolve()) or Path(found["file"]).is_relative_to(copied)
    assert found["report"]["kernel"]["verified"] is False and found["report"]["status"] == {"state": "ok"}
    assert found["report"]["kernel"]["source_sha256"] != kernel_stamp().digest
