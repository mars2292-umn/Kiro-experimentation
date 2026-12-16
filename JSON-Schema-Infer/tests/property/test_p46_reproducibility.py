"""Property 46: Byte-identical reproducibility (Requirements 27.5 and 27.12).

Each example is run by three processes that call ``cli.main``: one with hash
seed 0 and 1 worker, one with hash seed 1 and 2 workers, one with a random
hash seed and 4 workers, each into a directory of its own. The processes live
on from example to example and are started again after 7, 11 and 17 runs, so
that a run in a fresh process is compared with runs in used ones.

The clause on Schema_Versions, diffs and the combined schema waits for task 60.
"""

from __future__ import annotations

import itertools
import json
import os
import subprocess
import sys
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.core.report import InferenceReport, comparable_json
from jsinfer.io.ingest import documents_to_jsonl
from tests.conftest import write_bundle
from tests.pipeline_runs import VALID_THRESHOLDS, run_collections, run_settings

OUTPUTS = ["certificate.json", "effective-config.toml", "explanation.json", "report.json", "schema.json"]
DRIVER = """
import json, sys
from jsinfer import cli
for line in sys.stdin:
    print("status", cli.main(json.loads(line)), flush=True)
"""


class Driver:
    """A process that makes runs through the command line, started again after every ``lifetime`` of them."""

    def __init__(self, hash_seed: str, workers: int, lifetime: int, folder: Path) -> None:
        self.hash_seed, self.workers, self.lifetime, self.folder = hash_seed, workers, lifetime, folder
        self.process: subprocess.Popen[str] | None = None
        self.runs = 0

    def start(self, *arguments: str) -> None:
        """Ask for a run; ``finish`` waits for it."""
        if self.process is None or self.runs == self.lifetime:
            self.close()
            self.process = subprocess.Popen(
                [sys.executable, "-c", DRIVER], cwd=self.folder, env={**os.environ, "PYTHONHASHSEED": self.hash_seed}, text=True,
                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            )  # fmt: skip
            self.runs = 0
        self.runs += 1
        self.process.stdin.write(json.dumps([*arguments, "--set", f"workers={self.workers}"]) + "\n")  # type: ignore[union-attr]
        self.process.stdin.flush()  # type: ignore[union-attr]

    def finish(self) -> None:
        assert self.process is not None and self.process.stdout is not None
        assert self.process.stdout.readline() == "status 0\n"

    def close(self) -> None:
        if self.process is not None:
            self.process.stdin.close()  # type: ignore[union-attr]
            assert self.process.wait(timeout=60) == 0
            self.process.stdout.close()  # type: ignore[union-attr]
            self.process = None


class Setting:
    def __init__(self, folder: Path) -> None:
        self.folder, self.numbers = folder, itertools.count()
        self.bundle = str(write_bundle(folder / "bundle", thresholds={name: {"value": value} for name, value in VALID_THRESHOLDS.items()}))
        self.drivers = [Driver("0", 1, 7, folder), Driver("1", 2, 11, folder), Driver("random", 4, 17, folder)]


@pytest.fixture(scope="module")
def setting(tmp_path_factory: pytest.TempPathFactory) -> Iterator[Setting]:
    held = Setting(Path(tmp_path_factory.mktemp("p46")))
    yield held
    for driver in held.drivers:
        driver.close()


def available(values: dict[str, Any]) -> dict[str, Any]:
    """The settings without the Techniques the registry does not hold as implemented: the command line refuses those."""
    missing = [TECHNIQUES_PREFIX + name for name, spec in registry.TECHNIQUES.items() if not spec.implemented]
    return {name: value for name, value in values.items() if name not in missing and name != "workers"}


def comparable(report: bytes) -> dict[str, Any]:
    return comparable_json(InferenceReport(json.loads(report)))


# Feature: json-schema-inference, Property 46: Byte-identical reproducibility
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), cut=st.integers(0, 50))
def test_runs_differ_in_nothing_but_the_exempt_items(setting: Setting, documents: list[Any], values: dict[str, Any], cut: int) -> None:
    folder = setting.folder / str(next(setting.numbers))
    (folder / "in").mkdir(parents=True)
    for name, part in (("a.jsonl", documents[:cut]), ("b.jsonl", documents[cut:])):
        (folder / "in" / name).write_bytes(documents_to_jsonl(part))
    config = RunConfiguration.resolve({**available(values), "model_bundle": setting.bundle})
    (folder / "run.toml").write_text(config.to_toml(), encoding="utf-8")
    outs = [folder / f"out{number}" / ("x" * number) for number in (1, 2, 3)]
    for driver, out in zip(setting.drivers, outs, strict=True):
        driver.start("infer", str(folder / "in"), "-c", str(folder / "run.toml"), "--out", str(out))
    for driver in setting.drivers:
        driver.finish()

    runs = [{path.name: path.read_bytes() for path in sorted(out.iterdir())} for out in outs]
    first = runs[0]
    assert all(sorted(written) == OUTPUTS for written in runs)
    for driver, written in zip(setting.drivers, runs, strict=True):
        for name in ("schema.json", "explanation.json", "certificate.json"):
            assert written[name] == first[name], name
        assert comparable(written["report.json"]) == comparable(first["report.json"])
        effective = RunConfiguration.from_toml(written["effective-config.toml"].decode())
        assert effective.workers == driver.workers and effective == config.with_flags({"workers": driver.workers})
