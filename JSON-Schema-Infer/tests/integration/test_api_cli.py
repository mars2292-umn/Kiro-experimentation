"""The API against the CLI, standard input, the worker count, failed runs, and ``explain``, in processes of their own (task 27.7)."""

from __future__ import annotations

import json
import os
import pty
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.report import InferenceReport, comparable_json
from tests.integration.test_pipeline import DOCUMENTS

OUTPUTS = ["certificate.json", "effective-config.toml", "explanation.json", "report.json", "schema.json"]


@pytest.fixture
def data(tmp_path: Path) -> Path:
    folder = tmp_path / "data"
    folder.mkdir()
    (folder / "a.jsonl").write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    return folder


def command(*arguments: Any) -> list[str]:
    return [sys.executable, "-m", "jsinfer", *map(str, arguments)]


def run(*arguments: Any, cwd: Path, **given: Any) -> subprocess.CompletedProcess[str]:
    return subprocess.run(command(*arguments), cwd=cwd, capture_output=True, text=True, timeout=120, check=False, **{"stdin": subprocess.DEVNULL, **given})


def files(directory: Path) -> dict[str, bytes]:
    return {path.name: path.read_bytes() for path in sorted(directory.iterdir())}


def comparable(report: bytes) -> dict[str, Any]:
    return comparable_json(InferenceReport(json.loads(report)))


# --- API and CLI ---------------------------------------------------------------------------------


def test_the_api_and_the_command_line_give_the_same_files(data: Path, tmp_path: Path) -> None:
    (data / "sub").mkdir()
    (data / "sub/b.json").write_text('{"id": 50, "kind": "late"}', encoding="utf-8")
    (data / "bad.json").write_text("{", encoding="utf-8")
    out = tmp_path / "out"
    result = run("infer", data, "--set", "workers=2", "--set", "output.inline_provenance=true", "--technique", "values.bounds=off", "--out", out, cwd=tmp_path)
    assert (result.returncode, result.stdout, result.stderr) == (0, "", "")
    config = RunConfiguration.resolve({"workers": 2, "output.inline_provenance": True, "techniques.values.bounds": False})
    written, returned = files(out), jsinfer.infer_files([data], config).files()
    assert sorted(written) == sorted(returned) == OUTPUTS
    assert {name: content for name, content in written.items() if name != "report.json"} == {n: c for n, c in returned.items() if n != "report.json"}
    assert comparable(written["report.json"]) == comparable(returned["report.json"])
    assert str(out).encode() not in b"".join(written.values())


def test_parsed_documents_give_the_schema_of_the_file_and_only_paths_are_needed(data: Path, tmp_path: Path) -> None:
    assert run("infer", "data/a.jsonl", cwd=tmp_path).returncode == 0
    result = jsinfer.infer(DOCUMENTS)
    assert jsinfer.load_schema((tmp_path / "schema.json").read_bytes()) == result.schema and (tmp_path / "schema.json").read_bytes() == result.schema_bytes
    effective = RunConfiguration.from_toml((tmp_path / "effective-config.toml").read_text(encoding="utf-8"))
    assert effective == RunConfiguration() and effective.workers == os.cpu_count()


# --- standard input ------------------------------------------------------------------------------


@pytest.mark.parametrize("workers", [1, 2])
def test_the_outputs_do_not_depend_on_standard_input(data: Path, tmp_path: Path, workers: int) -> None:
    def arguments(out: str) -> list[str]:
        return command("infer", data, "--set", f"workers={workers}", "--out", tmp_path / out)

    master, terminal = pty.openpty()
    reading, writing = os.pipe()  # nothing is ever written to it
    closed = ["/bin/sh", "-c", 'exec "$@" <&-', "sh"]
    try:
        ways: dict[str, tuple[list[str], Any]] = {"null": ([], subprocess.DEVNULL), "terminal": ([], terminal), "pipe": ([], reading), "closed": (closed, None)}
        for way, (prefix, given) in ways.items():
            done = subprocess.run([*prefix, *arguments(way)], stdin=given, capture_output=True, text=True, timeout=120, check=False)
            assert (done.returncode, done.stdout, done.stderr) == (0, "", ""), way
    finally:
        for descriptor in (master, terminal, reading, writing):
            os.close(descriptor)
    first, *others = [files(tmp_path / way) for way in ways]
    for other in others:
        assert all(other[name] == first[name] for name in OUTPUTS if name != "report.json")
        assert comparable(other["report.json"]) == comparable(first["report.json"])


def test_the_api_runs_without_a_descriptor_0_and_gives_it_back() -> None:
    script = """
import os, threading
import jsinfer
from jsinfer.core.workers import reserved_stdin

def closed():
    try:
        os.fstat(0)
    except OSError:
        return True
    return False

assert closed()
for _ in range(2):
    result = jsinfer.infer([{"a": i} for i in range(9)], jsinfer.RunConfiguration(workers=2))
    assert result.document["required"] == ["a"] and closed()

with reserved_stdin():                      # shared: the last user gives it back
    with reserved_stdin():
        assert not closed() and os.get_inheritable(0)
    assert not closed()
assert closed()

inside, leave = threading.Event(), threading.Event()
def hold():
    with reserved_stdin():
        inside.set(); leave.wait()
thread = threading.Thread(target=hold)
with reserved_stdin():
    thread.start(); inside.wait()
assert not closed()                         # the other thread still needs it
leave.set(); thread.join()
assert closed()

with reserved_stdin():                      # the program replaces it: not ours to close
    os.close(0)
    mine = os.open(__import__("sys").executable, os.O_RDONLY)
    assert mine == 0
assert not closed()
with reserved_stdin():                      # the program's own
    pass
assert not closed()
"""
    done = subprocess.run(["/bin/sh", "-c", 'exec "$@" <&-', "sh", sys.executable, "-c", script], capture_output=True, text=True, timeout=120, check=False)
    assert done.returncode == 0, done.stderr


# --- the worker count ----------------------------------------------------------------------------


def live_workers(parent: int) -> int:
    """The worker processes below a process, by the process table."""
    listed = subprocess.run(["ps", "-A", "-o", "pid=,ppid=,command="], capture_output=True, text=True, check=True).stdout
    table = [line.split(None, 2) for line in listed.splitlines()]
    return sum(1 for row in table if len(row) == 3 and row[1] == str(parent) and "popen_loky" in row[2])  # noqa: PLR2004


@pytest.mark.parametrize("workers", [1, 2, 3])
def test_no_more_worker_processes_live_than_the_worker_count(data: Path, tmp_path: Path, workers: int) -> None:
    arguments = command("infer", data, "--set", f"workers={workers}", "--set", "ingest.chunk_size=1", "--out", tmp_path / "out")
    process, seen = subprocess.Popen(arguments, stdin=subprocess.DEVNULL), []
    while process.poll() is None:
        seen.append(live_workers(process.pid))
        time.sleep(0.01)
    assert process.returncode == 0 and max(seen) == (0 if workers == 1 else workers)


# --- failed runs ---------------------------------------------------------------------------------


def test_a_failed_run_leaves_the_partial_report_and_a_good_one_replaces_it(data: Path, tmp_path: Path) -> None:
    out = tmp_path / "out"
    script = """
import sys
import jsinfer
from jsinfer.pipeline import infer

def fail(*given):
    raise LookupError("broken")

infer._analyze = fail
try:
    jsinfer.infer([1], jsinfer.RunConfiguration(workers=1))
except jsinfer.InferenceError as error:
    assert error.stage == "Structure_Analyzer" and error.partial_report["status"]["error"] == "LookupError: broken"
else:
    raise AssertionError("no error")
from jsinfer.cli import main
sys.exit(main(sys.argv[1:]))
"""
    arguments = ["infer", str(data), "--set", "workers=1", "--out", str(out)]
    failed = subprocess.run([sys.executable, "-c", script, *arguments], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, check=False)
    assert (failed.returncode, failed.stdout, failed.stderr) == (1, "", "jsinfer: Structure_Analyzer: LookupError: broken\n")
    report = json.loads(files(out).pop("report.json"))
    assert list(files(out)) == ["report.json"] and report["status"]["stage"] == "Structure_Analyzer"
    assert sorted(report["timings"]) == ["Ingestor", "Model_Bundle", "ObservationStore", "Outlier_Detector", "Run_Configuration", "Version_Detector"]
    for _ in range(2):
        assert run(*arguments, cwd=tmp_path).returncode == 0 and list(files(out)) == OUTPUTS
    assert json.loads(files(out)["report.json"])["status"] == {"state": "ok"}


# --- explain -------------------------------------------------------------------------------------


def test_explain_prints_every_field_or_exits_two_with_no_output(data: Path, tmp_path: Path) -> None:
    assert run("infer", data, "--out", "out", cwd=tmp_path).returncode == 0
    schema, explanation = tmp_path / "out/schema.json", tmp_path / "out/explanation.json"
    records = json.loads(explanation.read_bytes())["records"]
    pointer = max(records, key=lambda name: len(json.dumps(records[name])))
    shown = run("explain", schema, explanation, pointer, cwd=tmp_path)
    assert (shown.returncode, shown.stderr) == (0, "") and shown.stdout == jsinfer.explain(schema, explanation, pointer)
    assert f"producer: {records[pointer]['technique']}\n" in shown.stdout
    assert all(f"{name}" in shown.stdout for name in records[pointer] if name != "technique")

    (tmp_path / "broken.json").write_text("{", encoding="utf-8")
    (tmp_path / "none.json").write_text('{"format": 1, "records": {}}', encoding="utf-8")
    for arguments, named in (
        (("absent.json", explanation, pointer), "the schema absent.json: "), ((schema, "absent.json", pointer), "the explanation file absent.json: "),
        (("broken.json", explanation, pointer), "the schema broken.json: "), ((schema, "broken.json", pointer), "the explanation file broken.json: "),
        ((schema, explanation, "type"), "the JSON Pointer 'type': "), ((schema, explanation, "/nowhere"), "the JSON Pointer '/nowhere': "),
        ((schema, "none.json", pointer), "the explanation file none.json: it has no record for "),
    ):  # fmt: skip
        refused = run("explain", *arguments, cwd=tmp_path)
        assert (refused.returncode, refused.stdout) == (2, "") and refused.stderr.startswith(f"jsinfer: {named}"), refused.stderr


def test_explain_writes_what_the_encoding_of_the_output_lacks_as_an_escape(tmp_path: Path) -> None:
    written = jsinfer.infer([{"\u00e9": "\u00e9"}] * 9).files()
    record = json.loads(written["explanation.json"])
    record["records"]["/type"]["details"] = {"odd": "\u00e9"}
    (tmp_path / "s.json").write_bytes(written["schema.json"])
    (tmp_path / "e.json").write_text(json.dumps(record), encoding="utf-8")
    shown = run("explain", "s.json", "e.json", "/type", cwd=tmp_path, env={**os.environ, "PYTHONIOENCODING": "ascii"})
    assert shown.returncode == 0 and "details.odd: \\xe9\n" in shown.stdout
