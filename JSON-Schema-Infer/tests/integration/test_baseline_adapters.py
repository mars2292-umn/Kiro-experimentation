"""The Baseline_Adapters on real child processes (tasks 38.3 to 38.6)."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import tomllib
from pathlib import Path

import pytest

from jsinfer.bench.baselines.base import Failure, Schema, probe
from jsinfer.bench.baselines.inferrer import InferrerAdapter, default_configuration
from jsinfer.bench.baselines.jsonoid import JsonoidAdapter
from jsinfer.bench.baselines.naive import NaiveMergeAdapter
from jsinfer.bench.runner import BaselineSettings
from jsinfer.io.validator import Validator
from jsinfer.pipeline.infer import JsonlSource, run_pipeline
from jsinfer.pipeline.naive_merge import naive_merge_bytes

DOCUMENTS = [{"id": number, "name": f"n{number}", "tags": ["a"] * (number % 3), "price": number + 0.5, **({"note": None} if number % 4 == 0 else {})} for number in range(40)]
DOCUMENTS.append({"id": 40, "name": "last", "tags": [], "price": 1.5, "last": True})  # the last line of the file adds a key


@pytest.fixture
def docs(tmp_path: Path) -> Path:
    path = tmp_path / "docs.jsonl"
    path.write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    return path


def test_the_naive_merge_adapter_gives_the_schema_of_naive_merge(docs: Path, tmp_path: Path) -> None:
    adapter = NaiveMergeAdapter()
    assert probe([adapter]) == [] and (adapter.name, adapter.label) == ("naive_merge", "Naive merge")
    found = adapter.run(docs, tmp_path / "out", 120.0)
    assert isinstance(found, Schema) and found.schema == json.loads(naive_merge_bytes(DOCUMENTS)) == found.returned
    assert (tmp_path / "out" / "schema.json").read_bytes() == naive_merge_bytes(DOCUMENTS)
    assert found.translation.source_draft == "2020-12" and found.measurement is not None and found.measurement.seconds > 0 and found.measurement.peak_rss_mb > 1
    info = adapter.describe()
    assert info.arguments == ("-m", "jsinfer.bench.baselines.naive", "<documents>", "<schema>") and info.runtime.startswith("CPython 3.")


def test_a_naive_merge_run_that_fails_is_an_error_exit(tmp_path: Path) -> None:
    found = NaiveMergeAdapter().run(tmp_path / "missing.jsonl", tmp_path / "out", 120.0)
    assert isinstance(found, Failure) and found.kind == "error exit" and found.exit_status not in (0, None) and "missing.jsonl" in found.stderr


def test_an_inferrer_run_returns_the_schema_the_command_line_writes_and_is_certified(docs: Path, tmp_path: Path) -> None:
    adapter = InferrerAdapter(default_configuration(3, "bundles/default", workers=1), cross_check=False)
    found = adapter.run(docs, tmp_path / "out", 300.0, exclude_ids=["schemastore/a", "jsonschemabench/b"])
    assert isinstance(found, Schema)
    outputs = tmp_path / "out" / "outputs"
    assert found.schema == json.loads((outputs / "schema.json").read_bytes()) == found.returned
    expected = run_pipeline(JsonlSource(docs.read_bytes()), adapter.effective(["schemastore/a", "jsonschemabench/b"]))
    assert (outputs / "schema.json").read_bytes() == expected.schema_bytes
    # The excluded schemas and the seed reach the configuration the run was made under.
    effective = tomllib.loads((outputs / "effective-config.toml").read_text(encoding="utf-8"))
    assert effective["corpus"]["exclude_ids"] == ["schemastore/a", "jsonschemabench/b"] and effective["run"]["seed"] == 3
    # One real certification: every document, against the one schema, without the Validator comparison.
    assert found.certification is not None
    assert (found.certification.state, found.certification.documents, found.certification.schemas) == ("certified", len(DOCUMENTS), 1)
    assert found.certification.verdict_differences == "not checked" and found.certification.seconds > 0
    validator = Validator()
    assert all(validator.is_valid(validator.compile(found.schema), document) for document in DOCUMENTS)


def test_a_tampered_schema_fails_the_certification_of_the_run(docs: Path, tmp_path: Path) -> None:
    adapter = InferrerAdapter(default_configuration(0, "bundles/default", workers=1), cross_check=False)
    found = adapter.run(docs, tmp_path / "out", 300.0)
    assert isinstance(found, Schema)
    outputs = tmp_path / "out" / "outputs"
    (outputs / "schema.json").write_bytes((outputs / "schema.json").read_bytes() + b"\n")
    again = adapter.certified(found, docs, outputs)
    assert isinstance(again, Failure) and again.kind == "certification failed" and again.certification is not None and again.certification.cause == "schema-digest"


def test_a_forced_stage_error_is_recorded_as_a_failure(docs: Path, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    hook = tmp_path / "hook"
    hook.mkdir()
    (hook / "sitecustomize.py").write_text(
        "from jsinfer.pipeline import infer\n\ndef fail(*given):\n    raise LookupError('broken')\n\ninfer._analyze = fail\n", encoding="utf-8"
    )
    monkeypatch.setenv("PYTHONPATH", os.pathsep.join(filter(None, [str(hook), os.environ.get("PYTHONPATH")])))
    found = InferrerAdapter(default_configuration(0, "bundles/default", workers=1), cross_check=False).run(docs, tmp_path / "out", 300.0)
    assert isinstance(found, Failure) and (found.kind, found.exit_status) == ("error exit", 1)
    assert found.stderr == "jsinfer: Structure_Analyzer: LookupError: broken\n" and found.certification is None and found.measurement is not None


def jsonoid_settings() -> BaselineSettings | None:
    """The JSONoid jar and Java runtime of this machine: ``JSINFER_JSONOID_JAR`` and ``JSINFER_JAVA``, or the local checkouts."""
    checkouts = Path(__file__).resolve().parents[2] / "checkouts"
    jars = sorted(checkouts.glob("jsonoid-discovery-*.jar"))
    jar = os.environ.get("JSINFER_JSONOID_JAR") or (str(jars[-1]) if jars else None)
    local = sorted(checkouts.glob("*jre*/Contents/Home/bin/java")) + sorted(checkouts.glob("*jre*/bin/java"))
    java = os.environ.get("JSINFER_JAVA") or (str(local[0]) if local else shutil.which("java"))
    if jar is None or java is None or not Path(jar).is_file():
        return None
    settings = BaselineSettings(jar=Path(jar), sha256=hashlib.sha256(Path(jar).read_bytes()).hexdigest(), release="local", java=java)
    return settings if JsonoidAdapter(settings, 0).available().available else None


def test_a_real_jsonoid_run_returns_a_schema_of_the_documents(docs: Path, tmp_path: Path) -> None:
    settings = jsonoid_settings()
    if settings is None:
        pytest.skip("no JSONoid jar or no Java runtime on this machine")
    adapter = JsonoidAdapter(settings, 0)
    with_empty = tmp_path / "with-empty.jsonl"
    with_empty.write_text("".join(json.dumps({**document, "none": []}) + "\n" for document in DOCUMENTS), encoding="utf-8")
    found = adapter.run(with_empty, tmp_path / "out", 600.0)
    assert isinstance(found, Schema), found
    assert found.repairs == ("/properties/none/items",) and "items" in found.returned["properties"]["none"] and "items" not in found.schema["properties"]["none"]
    validator = Validator()
    assert all(validator.is_valid(validator.compile(found.schema), {**document, "none": []}) for document in DOCUMENTS)
    assert found.measurement is not None and found.measurement.seconds > 0 and found.measurement.peak_rss_mb > 10
    assert "21" in adapter.describe().runtime or "version" in adapter.describe().runtime
    again = adapter.run(with_empty, tmp_path / "again", 600.0)
    assert isinstance(again, Schema) and again.schema == found.schema  # one seed, one schema
