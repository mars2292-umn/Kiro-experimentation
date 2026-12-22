"""The fixture of the benchmark smoke tests: a corpus of five hand-written schemas laid out as a SchemaStore checkout,
with test files and a catalog that has one versioned entry, a Real_Dataset manifest, and stub Baselines.

Nothing here is SchemaStore or JSONSchemaBench content.
"""

from __future__ import annotations

import inspect
import json
import sys
import time
from pathlib import Path
from typing import Any

import tomli_w

from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineAdapter, BaselineInfo, RunOutcome, outcome_of, unavailable
from jsinfer.bench.baselines.naive import read_schema
from jsinfer.bench.measure import run_measured
from jsinfer.bench.splits import SchemaSplit
from jsinfer.learn.bundle import TrainingManifest, write_bundle

REVISION = "fixture-1"

SCHEMAS: dict[str, Any] = {
    "order": {
        "type": "object",
        "properties": {
            "id": {"type": "integer", "minimum": 0, "maximum": 5000},
            "state": {"enum": ["new", "paid", "sent"]},
            "tags": {"type": "array", "items": {"type": "string", "maxLength": 5}, "maxItems": 3},
        },
        "required": ["id", "state"],
        "additionalProperties": False,
    },
    "point": {
        "type": "object",
        "properties": {
            "x": {"type": "number", "minimum": -100, "maximum": 100},
            "y": {"type": "number", "minimum": -100, "maximum": 100},
            "label": {"type": "string", "minLength": 1, "maxLength": 8},
        },
        "required": ["x", "y"],
    },
    "event": {
        "type": "object",
        "properties": {"kind": {"enum": ["open", "close"]}, "at": {"type": "integer", "minimum": 0}, "by": {"type": "string", "maxLength": 12}},
        "required": ["kind", "at"],
    },
    "person": {
        "type": "object",
        "properties": {"name": {"type": "string", "minLength": 1}, "age": {"type": "integer", "minimum": 0, "maximum": 130}, "email": {"type": "string"}},
        "required": ["name"],
    },
    "settings": {
        "type": "object",
        "properties": {"verbose": {"type": "boolean"}, "retries": {"type": "integer", "minimum": 0, "maximum": 9}, "mode": {"enum": ["fast", "safe"]}},
        "additionalProperties": False,
    },
}
# The test files of a schema are a Real_Dataset of it, which holds the schema out: three schemas have none.
POSITIVE: dict[str, list[Any]] = {
    "order": [{"id": 1, "state": "new"}, {"id": 20, "state": "paid", "tags": ["a", "b"]}],
    "person": [{"name": "Ada", "age": 36}],
}
NEGATIVE: dict[str, list[Any]] = {"order": [{"id": "one", "state": "new"}], "person": [{"age": 3}]}
CATALOG = {
    "schemas": [
        {"name": "Order", "url": "https://json.schemastore.org/order.json", "versions": {"1": "https://json.schemastore.org/order.json", "2": "https://json.schemastore.org/order-2.json"}},
        {"name": "Point", "url": "https://json.schemastore.org/point.json"},
    ]
}  # fmt: skip
ORDERS = [{"id": 1, "state": "new"}, {"id": 2, "state": "paid", "tags": ["a"]}, {"id": 3, "state": "sent", "tags": ["b", "c"]}]
KNOWN = "schemastore:order"

STUB = '''
import json, sys, time
mode, documents, schema = sys.argv[1:]
count = sum(1 for line in open(documents, encoding="utf-8") if line.strip())
if mode == "slow":
    time.sleep(60)
if mode == "failing":
    sys.stderr.write("the stub fails\\n")
    sys.exit(3)
with open(schema, "w", encoding="utf-8") as target:
    target.write("{not json" if mode == "invalid" else json.dumps({"type": "object", "description": f"{count} documents"}))
'''
STUB_LIMIT_S = 1.0
"""The limit of the stub that times out, so that the suite does not wait a full run's limit for it."""
MODES = ("succeeding", "failing", "invalid", "slow")
OUTCOMES = {"succeeding": "schema", "failing": "error exit", "invalid": "invalid output", "slow": "timeout", "absent": "unavailable"}


class StubBaseline:
    """A Baseline that is a child process which ends as its mode says."""

    def __init__(self, mode: str, script: Path) -> None:
        self.name, self.label, self.mode, self.script = mode, f"{mode} (stub)", mode, script

    def available(self) -> Availability:
        return unavailable("the stub is not installed") if self.mode == "absent" else AVAILABLE

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        out.mkdir(parents=True, exist_ok=True)
        limit = min(timeout_s, STUB_LIMIT_S) if self.mode == "slow" else timeout_s
        measured = run_measured([sys.executable, str(self.script), self.mode, str(docs_jsonl), str(out / "schema.json")], limit)
        return outcome_of(measured, read_schema(out / "schema.json"), limit)

    def describe(self) -> BaselineInfo:
        return BaselineInfo("stub-1", (self.mode,), {"mode": self.mode}, f"CPython {sys.version.split()[0]}")


class Watched:
    """A system whose runs are written down: what it read, and when it started and ended."""

    def __init__(self, inner: BaselineAdapter, log: list[dict[str, Any]]) -> None:
        self.inner, self.log = inner, log
        self.name, self.label = inner.name, inner.label
        self.configuration = getattr(inner, "configuration", "default")

    def __getattr__(self, name: str) -> Any:
        return getattr(self.inner, name)  # as `resume_identity`

    def available(self) -> Availability:
        return self.inner.available()

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float, exclude_ids: tuple[str, ...] = ()) -> RunOutcome:
        entry = {"system": self.name, "file": docs_jsonl, "content": docs_jsonl.read_bytes(), "start": time.monotonic()}
        self.log.append(entry)
        try:
            if "exclude_ids" in inspect.signature(self.inner.run).parameters:
                return self.inner.run(docs_jsonl, out, timeout_s, exclude_ids=exclude_ids)  # type: ignore[call-arg]
            return self.inner.run(docs_jsonl, out, timeout_s)
        finally:
            entry["end"] = time.monotonic()

    def describe(self) -> BaselineInfo:
        return self.inner.describe()


def stubs(directory: Path) -> list[StubBaseline]:
    script = directory / "stub.py"
    script.write_text(STUB, encoding="utf-8")
    return [StubBaseline(mode, script) for mode in (*MODES, "absent")]


def build(directory: Path) -> Path:
    """Write the checkout, the Real_Dataset and ``bench.toml`` below ``directory``; the path of the configuration."""
    source = directory / "schemastore" / "src"
    for name, schema in SCHEMAS.items():
        (source / "schemas" / "json").mkdir(parents=True, exist_ok=True)
        (source / "schemas" / "json" / f"{name}.json").write_text(json.dumps(schema, indent=1), encoding="utf-8")
        for kind, documents in (("test", POSITIVE.get(name, [])), ("negative_test", NEGATIVE.get(name, []))):
            for number, document in enumerate(documents):
                (source / kind / name).mkdir(parents=True, exist_ok=True)
                (source / kind / name / f"{number}.json").write_text(json.dumps(document), encoding="utf-8")
    (source / "api" / "json").mkdir(parents=True)
    (source / "api" / "json" / "catalog.json").write_text(json.dumps(CATALOG), encoding="utf-8")
    (directory / "schemastore" / "REVISION").write_text(REVISION + "\n", encoding="utf-8")
    (directory / "orders.jsonl").write_text("".join(json.dumps(document) + "\n" for document in ORDERS), encoding="utf-8")
    (directory / "real.json").write_text(json.dumps({"datasets": [{"id": "orders", "documents": "orders.jsonl", "corpus_schema": KNOWN}]}), encoding="utf-8")
    return configure(directory, "bundle", "out")


def configure(directory: Path, bundle: str, out: str) -> Path:
    tables = {
        "run": {"model_bundle": bundle, "workers": 1, "seed": 7, "out": out, "systems": ["inferrer", "naive_merge"]},
        "corpus": {"manifest": "corpus/manifest.json", "split": "split.json", "schemastore": "schemastore", "schemastore_revision": REVISION},
        "data": {"real_datasets": "real.json", "training_sizes": [8], "heldout_documents": 20, "folds": 2},
        "certify": {"cross_check": True},
        "resources": {"bench.run_timeout_s": 300.0, "bootstrap.resamples": 50, "split.train": 0.4, "split.val": 0.2, "split.heldout": 0.4},
    }
    target = directory / f"bench-{out}.toml"
    target.write_text(tomli_w.dumps(tables), encoding="utf-8")
    return target


def bundle(directory: Path, name: str, split: SchemaSplit, trained_on: list[str]) -> None:
    """A Model_Bundle with no artifacts whose training manifest lists the schemas given."""
    manifest = TrainingManifest({}, 0, {"id": split.id, "seed": split.seed}, {"train": trained_on, "val": split.ids("val")})
    (directory / write_bundle(directory, {}, [], manifest)).rename(directory / name)
