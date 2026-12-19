"""The Naive_Merge Baseline_Adapter (Requirements 34.1, 34.2, 34.11).

Naive_Merge is run like every other system: in a child process, through
``run_measured``. The child is this module, ``python -m
jsinfer.bench.baselines.naive DOCS OUT``: it reads the newline-delimited file
with the Ingestor, calls ``naive_merge``, and writes one draft 2020-12 schema
document to ``OUT``.
"""

from __future__ import annotations

import os
import platform
import sys
from collections.abc import Sequence
from pathlib import Path

import jsinfer
from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineInfo, RunOutcome, outcome_of
from jsinfer.bench.measure import run_measured
from jsinfer.bench.runner import NAIVE_MERGE
from jsinfer.config.run_config import InputOptions
from jsinfer.io.ingest import Ingestor
from jsinfer.pipeline.naive_merge import naive_merge_bytes

MODULE = "jsinfer.bench.baselines.naive"
SCHEMA_FILE = "schema.json"


def child_environment() -> dict[str, str]:
    """The environment of a child that runs a module of this package: the package it finds is the one running now."""
    root = str(Path(jsinfer.__file__).resolve().parent.parent)
    held = os.environ.get("PYTHONPATH")
    return {**os.environ, "PYTHONPATH": root + (os.pathsep + held if held else "")}


def read_schema(path: Path) -> bytes | None:
    """The bytes a run wrote, ``None`` when it wrote no file."""
    try:
        return path.read_bytes()
    except OSError:
        return None


class NaiveMergeAdapter:
    """Naive_Merge as a system of the benchmark."""

    name = NAIVE_MERGE
    label = "Naive merge"

    def available(self) -> Availability:
        return AVAILABLE

    def arguments(self, docs_jsonl: str = "<documents>", schema: str = "<schema>") -> tuple[str, ...]:
        return ("-m", MODULE, docs_jsonl, schema)

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        out.mkdir(parents=True, exist_ok=True)
        written = out / SCHEMA_FILE
        written.unlink(missing_ok=True)
        measured = run_measured([sys.executable, *self.arguments(str(docs_jsonl), str(written))], timeout_s, env=child_environment())
        return outcome_of(measured, read_schema(written), timeout_s)

    def describe(self) -> BaselineInfo:
        return BaselineInfo(jsinfer.__version__, self.arguments(), {}, f"CPython {platform.python_version()}")


def main(argv: Sequence[str] | None = None) -> int:
    """Write the Naive_Merge schema of the documents in one file to another."""
    arguments = list(sys.argv[1:] if argv is None else argv)
    if len(arguments) != 2:  # noqa: PLR2004
        print(f"usage: python -m {MODULE} DOCUMENTS SCHEMA", file=sys.stderr)
        return 2
    store = Ingestor(InputOptions()).ingest([arguments[0]]).store
    Path(arguments[1]).write_bytes(naive_merge_bytes([store[index] for index in range(len(store))]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
