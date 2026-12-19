"""The JSONoid Baseline_Adapter on hand-written outputs and a stand-in for the Java runtime (task 38.6)."""

from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import INVALID_OUTPUT, BaselineAdapter, Failure, Schema, Timeout, probe
from jsinfer.bench.baselines.jsonoid import JsonoidAdapter, accept_jsonoid, jsonoid_adapters, remove_empty_items
from jsinfer.bench.measure import Measured
from jsinfer.bench.runner import BaselineSettings, BenchConfig, Variant

DRAFT_2020 = "https://json-schema.org/draft/2020-12/schema"
OUTPUT = {
    "type": "object",
    "properties": {
        "tags": {"type": "array", "items": [], "maxItems": 0},
        "items": {"type": "array", "items": {"type": "array", "items": []}},
        "pair": {"type": "array", "prefixItems": [{"type": "array", "items": []}, {"type": "string"}]},
        "kept": {"enum": [{"items": []}], "default": {"items": []}, "examples": [{"items": []}]},
    },
    "$defs": {"d": {"items": []}},
}
REMOVED = ["/$defs/d/items", "/properties/items/items/items", "/properties/pair/prefixItems/0/items", "/properties/tags/items"]

# Stands in for `java`: answers `-version`, and for a run writes the output it was told to after `-w`.
FAKE_JAVA = """#!{python}
import json, os, sys
arguments = sys.argv[1:]
if arguments == ["-version"]:
    sys.stderr.write('openjdk version "21.0.0" 2026-01-01\\nOpenJDK Runtime Environment (build 21.0.0+1)\\n')
    sys.exit(int(os.environ.get("FAKE_JAVA_VERSION_STATUS", "0")))
open(os.environ["FAKE_JAVA_LOG"], "w").write(json.dumps(arguments))
if "FAKE_JAVA_SILENT" in os.environ:
    sys.exit(0)
open(arguments[arguments.index("-w") + 1], "w").write(os.environ["FAKE_JAVA_OUTPUT"])
"""


def measured(status: int | None = 0, timed_out: bool = False) -> Measured:
    return Measured(status, b"", b"log", 2.0, 300.0, timed_out)


def raw(document: Any) -> bytes:
    return json.dumps(document).encode()


@pytest.fixture
def installed(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> BaselineSettings:
    """A jar, pinned, and a Java runtime that starts."""
    java = tmp_path / "java"
    java.write_text(FAKE_JAVA.format(python=sys.executable), encoding="utf-8")
    java.chmod(0o755)
    jar = tmp_path / "jsonoid.jar"
    jar.write_bytes(b"not really a jar")
    monkeypatch.setenv("FAKE_JAVA_LOG", str(tmp_path / "arguments.json"))
    monkeypatch.setenv("FAKE_JAVA_OUTPUT", json.dumps(OUTPUT))
    return BaselineSettings(jar=jar, sha256=hashlib.sha256(b"not really a jar").hexdigest(), release="v0.40.1", java=str(java))


def test_every_empty_items_is_removed_and_its_pointer_recorded() -> None:
    repaired, removed = remove_empty_items(OUTPUT)
    assert removed == REMOVED
    assert repaired["properties"]["tags"] == {"type": "array", "maxItems": 0}
    assert repaired["properties"]["items"] == {"type": "array", "items": {"type": "array"}}  # a property named `items` is none
    assert repaired["properties"]["pair"]["prefixItems"] == [{"type": "array"}, {"type": "string"}]
    assert repaired["properties"]["kept"] == OUTPUT["properties"]["kept"]  # values are not schemas
    assert "items" in OUTPUT["properties"]["tags"]  # the output itself is not changed
    assert remove_empty_items({"items": [{"type": "integer"}], "additionalItems": {"items": []}}) == ({"items": [{"type": "integer"}], "additionalItems": {}}, ["/additionalItems/items"])
    assert remove_empty_items({"required": [], "enum": [], "items": []}) == ({"required": [], "enum": []}, ["/items"])  # nothing else that is empty
    assert remove_empty_items(True) == (True, []) and remove_empty_items({"items": {}}) == ({"items": {}}, [])


def test_the_repair_is_made_before_the_meta_schema_check_and_recorded_with_the_run() -> None:
    found = accept_jsonoid(measured(), raw(OUTPUT), 60.0)
    assert isinstance(found, Schema) and found.repairs == tuple(REMOVED)
    assert found.returned == OUTPUT and found.schema["properties"]["tags"] == {"type": "array", "maxItems": 0}
    # Without the repair the same output is no draft 2020-12 schema.
    from jsinfer.bench.baselines.base import outcome_of

    unrepaired = outcome_of(measured(), raw(OUTPUT), 60.0)
    assert isinstance(unrepaired, Failure) and unrepaired.kind == INVALID_OUTPUT


def test_no_other_repair_is_applied() -> None:
    wrong = accept_jsonoid(measured(), raw({"type": "array", "items": [], "minItems": "1"}), 60.0)
    assert isinstance(wrong, Failure) and wrong.kind == INVALID_OUTPUT and wrong.repairs == ("/items",) and wrong.exit_status == 0 and wrong.stderr == "log"
    broken = accept_jsonoid(measured(), b'{"items": [], ', 60.0)
    assert isinstance(broken, Failure) and broken.kind == INVALID_OUTPUT and broken.repairs == ()
    clean = accept_jsonoid(measured(), raw({"type": "string"}), 60.0)
    assert isinstance(clean, Schema) and clean.repairs == () and clean.schema == clean.returned == {"type": "string"}


def test_the_other_outcomes_are_those_of_any_system() -> None:
    assert isinstance(accept_jsonoid(measured(None, timed_out=True), raw(OUTPUT), 60.0), Timeout)
    failed = accept_jsonoid(measured(1), raw(OUTPUT), 60.0)
    assert isinstance(failed, Failure) and (failed.kind, failed.exit_status, failed.repairs) == ("error exit", 1, ())
    missing = accept_jsonoid(measured(), None, 60.0)
    assert isinstance(missing, Failure) and missing.kind == "no schema"


def test_an_output_of_an_older_draft_is_translated() -> None:
    declared = {"$schema": "http://json-schema.org/draft-07/schema#", "type": "array", "items": [{"type": "integer"}], "additionalItems": False}
    found = accept_jsonoid(measured(), raw(declared), 60.0)
    assert isinstance(found, Schema) and found.schema == {"$schema": DRAFT_2020, "type": "array", "prefixItems": [{"type": "integer"}], "items": False}
    assert found.translation.source_draft == "draft-07" and not found.translation.draft_from_configuration
    configured = accept_jsonoid(measured(), raw({"type": "array", "items": [{"type": "integer"}]}), 60.0, "2019-09")
    assert isinstance(configured, Schema) and configured.schema["prefixItems"] == [{"type": "integer"}]
    assert configured.translation.source_draft == "2019-09" and configured.translation.draft_from_configuration
    empty = accept_jsonoid(measured(), raw({"type": "array", "items": [], "maxItems": 0}), 60.0, "draft-07")
    assert isinstance(empty, Schema) and empty.repairs == ("/items",) and empty.schema == {"$schema": DRAFT_2020, "type": "array", "maxItems": 0}


def test_a_run_passes_the_seed_and_the_arguments_and_reads_what_was_written(installed: BaselineSettings, tmp_path: Path) -> None:
    adapter = JsonoidAdapter(installed, 7)
    assert isinstance(adapter, BaselineAdapter) and adapter.available().available and (adapter.name, adapter.label) == ("jsonoid", "JSONoid")
    docs = tmp_path / "docs.jsonl"
    docs.write_text('{"tags": []}\n', encoding="utf-8")
    found = adapter.run(docs, tmp_path / "out", 60.0)
    assert isinstance(found, Schema) and found.repairs == tuple(REMOVED) and found.measurement is not None and found.measurement.seconds > 0
    schema = str(tmp_path / "out" / "schema.json")
    assert json.loads((tmp_path / "arguments.json").read_text()) == ["-jar", str(installed.jar), "--random-seed", "7", str(docs), "-w", schema]
    info = adapter.describe()
    assert info.version == f"v0.40.1 (sha256 {installed.sha256})" and info.runtime.startswith('openjdk version "21.0.0"')
    assert info.arguments == ("-jar", str(installed.jar), "--random-seed", "7", "<documents>", "-w", "<schema>")
    assert info.options == {"release": "v0.40.1", "sha256": installed.sha256, "java": installed.java, "output_draft": "2020-12", "random_seed": 7}


def test_a_stale_schema_file_is_not_read_as_the_output_of_a_run(installed: BaselineSettings, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    (tmp_path / "out").mkdir()
    (tmp_path / "out" / "schema.json").write_text('{"type": "string"}', encoding="utf-8")
    monkeypatch.setenv("FAKE_JAVA_SILENT", "1")  # the stand-in exits with 0 and writes nothing
    found = JsonoidAdapter(installed, 0).run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)
    assert isinstance(found, Failure) and found.kind == "no schema"


def test_an_output_without_a_declared_draft_is_read_as_the_configured_one(installed: BaselineSettings, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from dataclasses import replace

    monkeypatch.setenv("FAKE_JAVA_OUTPUT", json.dumps({"type": "array", "items": [{"type": "integer"}]}))
    found = JsonoidAdapter(replace(installed, draft="draft-07"), 0).run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)
    assert isinstance(found, Schema) and found.translation.source_draft == "draft-07" and found.schema["prefixItems"] == [{"type": "integer"}]
    native = JsonoidAdapter(installed, 0).run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)
    assert isinstance(native, Failure) and native.kind == INVALID_OUTPUT


def test_each_reason_jsonoid_is_unavailable(installed: BaselineSettings, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    from dataclasses import replace

    def reason(settings: BaselineSettings) -> str:
        state = JsonoidAdapter(settings, 0).available()
        assert not state.available
        return state.reason

    assert reason(BaselineSettings()) == "no JSONoid jar is configured (baselines.jsonoid.jar)"
    assert reason(replace(installed, jar=tmp_path / "gone.jar")) == f"the JSONoid jar {tmp_path / 'gone.jar'} is missing"
    assert reason(replace(installed, sha256=None)).startswith("the JSONoid jar is not pinned")
    assert reason(replace(installed, sha256="0" * 64)) == f"the SHA-256 of the JSONoid jar {installed.jar} is {installed.sha256}, not the pinned {'0' * 64}"
    assert reason(replace(installed, java=str(tmp_path / "no-java"))).startswith("no Java runtime starts: ")
    monkeypatch.setenv("FAKE_JAVA_VERSION_STATUS", "1")  # as the macOS stub that only says where to get Java
    assert "exited with status 1" in reason(installed)
    monkeypatch.delenv("FAKE_JAVA_VERSION_STATUS")
    unavailable = probe([JsonoidAdapter(replace(installed, sha256="0" * 64), 0), JsonoidAdapter(installed, 0)])
    assert [(system.name, system.label) for system in unavailable] == [("jsonoid", "JSONoid")]


def test_a_variant_is_a_system_of_its_own(installed: BaselineSettings, tmp_path: Path) -> None:
    from dataclasses import replace

    settings = replace(installed, args=("--max-examples", "0"), variants=(Variant("open", None, ("--additional-properties",)), Variant("simple", "JSONoid (Simple)", ("--prop", "Simple"))))
    adapters = jsonoid_adapters(settings, 3)
    assert [(adapter.name, adapter.label) for adapter in adapters] == [("jsonoid", "JSONoid"), ("jsonoid-open", "JSONoid (open)"), ("jsonoid-simple", "JSONoid (Simple)")]
    assert [adapter.args for adapter in adapters] == [("--max-examples", "0"), ("--max-examples", "0", "--additional-properties"), ("--max-examples", "0", "--prop", "Simple")]
    assert adapters[2].describe().arguments == ("-jar", str(installed.jar), "--random-seed", "3", "--max-examples", "0", "--prop", "Simple", "<documents>", "-w", "<schema>")
    adapters[2].run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)
    assert json.loads((tmp_path / "arguments.json").read_text())[4:8] == ["--max-examples", "0", "--prop", "Simple"]
    config = BenchConfig.from_tables({"baselines": {"jsonoid": {"jar": "j.jar", "variants": {"b": {}, "a": {"label": "A"}}}}}, tmp_path)
    assert [(adapter.name, adapter.label) for adapter in jsonoid_adapters(config.baseline("jsonoid"), 0)] == [("jsonoid", "JSONoid"), ("jsonoid-a", "A"), ("jsonoid-b", "JSONoid (b)")]
