"""``jsinfer train`` in a process of its own (task 33.5)."""

from __future__ import annotations

import json
import os
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.features import feature_spec
from jsinfer.learn.trainer import STAGES
from tests.conftest import REPO_ROOT

CORPUS = REPO_ROOT / "tests" / "fixtures" / "corpus"
THREE = ["address-book", "feature-flags", "chat-export"]  # two of the training split, one of the validation split
FAILING = """
import sys
from jsinfer import cli
from jsinfer.learn import trainer

def fail(state):
    raise MemoryError("no room")

trainer.STAGES[trainer.CALIBRATE] = fail
sys.exit(cli.main(sys.argv[1:]))
"""


@pytest.fixture
def silent() -> Iterator[int]:
    """An input nothing is ever written to: a command that reads it waits until the test fails."""
    reading, writing = os.pipe()
    yield reading
    os.close(reading)
    os.close(writing)


def configured(directory: Path, schemas: list[str], more: str = "") -> Path:
    file = directory / "train.toml"
    paths = f"corpus_manifest = {json.dumps(str(CORPUS / 'manifest.json'))}\nschema_split = {json.dumps(str(CORPUS / 'split.json'))}\n"
    file.write_text(f'[inputs]\n{paths}schemas = {json.dumps(schemas)}\n[run]\nworkers = 1\n[generator]\nsize = {{distribution = "constant", value = 3}}\n{more}')
    return file


def train(file: Path, out: Path, stdin: Any, program: tuple[str, ...] = ("-m", "jsinfer")) -> subprocess.CompletedProcess[str]:
    command = [sys.executable, *program, "train", "-c", str(file), "--out", str(out)]
    return subprocess.run(command, stdin=stdin, capture_output=True, text=True, timeout=120, check=False)


def test_a_run_prints_its_stages_what_it_came_to_and_the_bundle(tmp_path: Path, silent: int) -> None:
    done = train(configured(tmp_path, THREE), tmp_path / "out", silent)
    assert (done.returncode, done.stderr) == (0, "")
    (directory,) = (tmp_path / "out").iterdir()
    lines = done.stdout.splitlines()
    assert lines[-1] == f"Model_Bundle: {directory.name}" and [line.split(": ")[0] for line in lines[: len(STAGES)]] == list(STAGES)
    assert {"schemas used: 3", "collections: 9", "documents: 27"} <= set(lines)
    assert ModelBundle.open(directory, feature_spec()).bundle_id == directory.name

    manifest = json.loads((directory / "manifest.json").read_bytes())
    printed = [line.removeprefix("omitted ") for line in lines if line.startswith("omitted ")]
    assert [line.split(": ")[0] for line in printed] == [one["artifact"] for one in manifest["omitted_artifacts"]]
    for line, one in zip(printed, manifest["omitted_artifacts"], strict=True):
        assert line.startswith(f"{one['artifact']}: {one['reason']}")
        assert all(f"{name}: {count}" in line for name, count in (one["class_counts"] or {}).items())
    assert any(one["class_counts"] for one in manifest["omitted_artifacts"])


def test_every_schema_that_may_not_be_trained_on_is_named(tmp_path: Path, silent: int) -> None:
    held_out = next(entry["id"] for entry in json.loads((CORPUS / "split.json").read_bytes())["schemas"] if entry["split"] == "heldout")
    for schemas in ([held_out], ["no-such-schema"], [held_out, "no-such-schema"]):
        done = train(configured(tmp_path, [*THREE, *schemas]), tmp_path / "out", silent)
        assert (done.returncode, done.stdout) == (1, "") and "verify the inputs" in done.stderr
        assert all(f"schema {name!r} " in done.stderr for name in schemas) and THREE[0] not in done.stderr
        assert not (tmp_path / "out").exists()


def test_a_stage_that_fails_is_named(tmp_path: Path, silent: int) -> None:
    (tmp_path / "out").mkdir()
    done = train(configured(tmp_path, THREE), tmp_path / "out", silent, ("-c", FAILING))
    assert done.returncode == 1 and done.stderr == "jsinfer: training failed in the stage 'calibrate': MemoryError: no room\n"
    assert "Model_Bundle: " not in done.stdout and list((tmp_path / "out").iterdir()) == []


def test_a_command_that_cannot_start_exits_two(tmp_path: Path, silent: int) -> None:
    (tmp_path / "file").write_text("")
    invalid = configured(tmp_path, THREE, "[resources]\nno_such = 1\n[other]\na = 1\n")
    done = train(invalid, tmp_path / "file", silent)  # every problem in one message
    assert (done.returncode, done.stdout) == (2, "") and all(part in done.stderr for part in ("resources.no_such", "other.a", "is not a directory"))
    done = train(tmp_path / "absent.toml", tmp_path / "out", silent)
    assert done.returncode == 2 and "absent.toml" in done.stderr and "Traceback" not in done.stderr and not (tmp_path / "out").exists()
    done = train(configured(tmp_path, THREE), tmp_path / "file" / "below", silent)
    assert done.returncode == 2 and "is not a directory" in done.stderr
