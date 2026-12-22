"""The ReCG reimplementation and its Baseline_Adapter (tasks 53.1 and 53.2; Requirements 34.1, 34.6, 34.10, 34.11)."""

from __future__ import annotations

import json
import platform
import sys
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench import metrics, reporting
from jsinfer.bench.baselines.base import ERROR_EXIT, INVALID_OUTPUT, Failure, Schema, Timeout
from jsinfer.bench.baselines.recg import (
    DRAFT_2020_12, MODULE, OFFICIAL_LABEL, REIMPLEMENTATION_LABEL, VERSION, RecgAdapter, main, read_documents, recg_infer, schema_bytes,
)  # fmt: skip
from jsinfer.bench.runner import BaselineSettings, BenchConfig, Combination, Evaluation, ResultSet, run_combination
from jsinfer.bench.synthetic import HARMONIC, METRICS, NEGATIVE_REJECTION, RECALL
from jsinfer.io.validator import Validator

RECORDS = [{"id": i, "name": f"n{i}", "tags": ["a", "b"][: i % 3], **({"note": None} if i % 4 == 0 else {})} for i in range(40)]
MAPS = [{"counts": {f"key-{i}-{j}": i + j for j in range(1 + i % 5)}} for i in range(40)]
KINDS = [{"event": {"kind": "click", "x": i, "y": 2 * i}} if i % 2 else {"event": {"kind": "purchase", "sku": f"s{i}", "price": i + 0.5, "currency": "EUR"}} for i in range(40)]
MIXED = [1, "a", None, True, 2.5, [1, "x", [2]], {"a": {"b": [{"c": 1}, {"c": "x", "d": None}]}}, {}, []]


def valid(schema: Any, documents: list[Any]) -> bool:
    return all(metrics.verdicts(schema, documents, Validator()))


@pytest.mark.parametrize("documents", [RECORDS, MAPS, KINDS, MIXED], ids=["records", "maps", "kinds", "mixed"])
def test_every_input_is_valid_and_two_runs_give_the_same_bytes(documents: list[Any]) -> None:
    schema = recg_infer(documents, 3)
    assert schema["$schema"] == DRAFT_2020_12 and valid(schema, documents)
    assert schema_bytes(schema) == schema_bytes(recg_infer(json.loads(json.dumps(documents)), 3))


def keywords(schema: Any) -> set[str]:
    if isinstance(schema, list):
        return set().union(*map(keywords, schema)) if schema else set()
    if not isinstance(schema, dict):
        return set()
    found = set(schema)
    for keyword, value in schema.items():
        found |= set().union(*map(keywords, value.values())) if keyword == "properties" else keywords(value) if keyword in ("items", "additionalProperties", "anyOf") else set()
    return found


def test_uniform_records_give_a_record_with_its_optional_field() -> None:
    schema = recg_infer(RECORDS, 0)
    assert schema["type"] == "object" and sorted(schema["properties"]) == ["id", "name", "note", "tags"]
    assert schema["required"] == ["id", "name", "tags"] and schema["additionalProperties"] is False
    assert schema["properties"]["tags"] == {"type": "array", "items": {"type": "string"}} and schema["properties"]["id"] == {"type": "integer"}
    assert not valid(schema, [{"id": 1, "name": "x", "tags": [], "other": 1}, {"id": "1", "name": "x", "tags": []}, {"name": "x", "tags": []}])


def test_a_collection_with_many_distinct_keys_gives_a_map() -> None:
    counts = recg_infer(MAPS, 0)["properties"]["counts"]
    assert counts == {"type": "object", "additionalProperties": {"type": "integer"}}
    assert valid(recg_infer(MAPS, 0), [{"counts": {"never seen": 1}}]) and not valid(recg_infer(MAPS, 0), [{"counts": {"a": "x"}}])


def test_two_object_kinds_at_one_path_give_a_union_of_two_records() -> None:
    event = recg_infer(KINDS, 0)["properties"]["event"]
    assert sorted(sorted(branch["properties"]) for branch in event["anyOf"]) == [["currency", "kind", "price", "sku"], ["kind", "x", "y"]]
    assert all(branch["required"] == sorted(branch["properties"]) and branch["additionalProperties"] is False for branch in event["anyOf"])
    assert not valid(recg_infer(KINDS, 0), [{"event": {"kind": "click", "x": 1, "sku": "s"}}])


def test_only_the_keywords_of_the_task_are_used_and_the_seed_breaks_ties_the_same_way() -> None:
    for documents in (RECORDS, MAPS, KINDS, MIXED):
        assert keywords(recg_infer(documents, 1)) <= {"$schema", "type", "properties", "required", "additionalProperties", "items", "anyOf"}
    tied = [{"a": 1}, {"b": 1}] * 3
    assert all(schema_bytes(recg_infer(tied, seed)) == schema_bytes(recg_infer(tied, seed)) and valid(recg_infer(tied, seed), tied) for seed in range(8))
    assert recg_infer([], 0) == {"$schema": DRAFT_2020_12} and recg_infer([1, 2.5], 0)["type"] == "number"


def test_the_module_is_a_command(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    docs = tmp_path / "docs.jsonl"
    docs.write_text("".join(json.dumps(one) + "\n" for one in RECORDS), encoding="utf-8")
    assert main([str(docs), str(tmp_path / "s.json"), "5"]) == 0 and (tmp_path / "s.json").read_bytes() == schema_bytes(recg_infer(read_documents(docs), 5))
    assert main([str(docs)]) == 2 and MODULE in capsys.readouterr().err


# ---------------------------------------------------------------------------
# The adapter
# ---------------------------------------------------------------------------

STUB = """
import json, sys, time
mode, source, target = sys.argv[1], sys.argv[2], sys.argv[3].removeprefix("--out=")
if mode == "fail":
    sys.stderr.write("no license\\n"); sys.exit(3)
if mode == "slow":
    time.sleep(60)
text = "{ not json" if mode == "invalid" else json.dumps({"$schema": "http://json-schema.org/draft-07/schema#", "definitions": {"n": {"type": "integer"}},
    "type": "object", "properties": {"id": {"$ref": "#/definitions/n"}}, "lines": sum(1 for _ in open(source))})
open(target, "w").write(text)
"""


@pytest.fixture
def docs(tmp_path: Path) -> Path:
    path = tmp_path / "docs.jsonl"
    path.write_text("".join(json.dumps(one) + "\n" for one in RECORDS), encoding="utf-8")
    return path


def official(tmp_path: Path, mode: str, **more: Any) -> RecgAdapter:
    script = tmp_path / "recg_stub.py"
    script.write_text(STUB, encoding="utf-8")
    return RecgAdapter(BaselineSettings(command=(sys.executable, str(script), mode, "{input}", "--out={output}"), release="abc1234", runtime="g++ 13.2", **more), 0)


def test_the_reimplementation_runs_as_a_child_process(tmp_path: Path, docs: Path) -> None:
    adapter = RecgAdapter(BaselineSettings(), 4)
    assert (adapter.name, adapter.label, adapter.available().available) == ("recg", REIMPLEMENTATION_LABEL, True)
    outcome = adapter.run(docs, tmp_path / "run", 120.0)
    assert isinstance(outcome, Schema) and outcome.schema == recg_infer(RECORDS, 4) and outcome.measurement is not None
    info = adapter.describe()
    assert info.version == VERSION and info.runtime == f"CPython {platform.python_version()}" and info.arguments == ("-m", MODULE, "<documents>", "<schema>", "4")
    assert info.options == {"implementation": "reimplementation", "random_seed": 4, "max_clusters": 24}


def test_an_official_command_succeeds_and_its_older_draft_is_translated(tmp_path: Path, docs: Path) -> None:
    adapter = official(tmp_path, "ok")
    assert (adapter.name, adapter.label, adapter.available().available) == ("recg", OFFICIAL_LABEL, True)
    outcome = adapter.run(docs, tmp_path / "run", 120.0)
    assert isinstance(outcome, Schema) and outcome.returned["lines"] == len(RECORDS)  # it read the file it was given
    assert outcome.translation.source_draft == "draft-07" and "$defs" in outcome.schema and "definitions" not in outcome.schema
    info = adapter.describe()
    assert info.version == "abc1234" and info.runtime == "g++ 13.2" and info.arguments[2:] == ("ok", "<documents>", "--out=<schema>")
    assert info.options == {"command": list(adapter.command), "output_draft": None, "release": "abc1234", "runtime": "g++ 13.2"}


def test_an_official_command_that_fails_writes_nonsense_or_does_not_end(tmp_path: Path, docs: Path) -> None:
    failed = official(tmp_path, "fail").run(docs, tmp_path / "a", 120.0)
    assert isinstance(failed, Failure) and (failed.kind, failed.exit_status) == (ERROR_EXIT, 3) and "no license" in failed.stderr
    invalid = official(tmp_path, "invalid").run(docs, tmp_path / "b", 120.0)
    assert isinstance(invalid, Failure) and invalid.kind == INVALID_OUTPUT
    assert isinstance(official(tmp_path, "slow").run(docs, tmp_path / "c", 0.5), Timeout)


def test_an_official_command_whose_program_is_missing_is_unavailable(tmp_path: Path) -> None:
    adapter = RecgAdapter(BaselineSettings(command=(str(tmp_path / "bin" / "recg"), "{input}", "{output}")), 0)
    state = adapter.available()
    assert adapter.label == OFFICIAL_LABEL and not state.available and "bin/recg" in state.reason
    assert not RecgAdapter(BaselineSettings(command=("no-such-recg-command", "{input}")), 0).available().available


def test_the_configuration_gives_the_command(tmp_path: Path) -> None:
    tables = {"baselines": {"recg": {"command": ["recg", "--in", "{input}", "--out", "{output}"], "draft": "draft-07", "release": "v1", "runtime": "gcc 13"}}}
    settings = BenchConfig.from_tables(tables, tmp_path).baseline("recg")
    assert settings.command == ("recg", "--in", "{input}", "--out", "{output}") and (settings.draft, settings.release, settings.runtime) == ("draft-07", "v1", "gcc 13")
    assert RecgAdapter(settings, 0).label == OFFICIAL_LABEL and RecgAdapter(BenchConfig.from_tables({}, tmp_path).baseline("recg"), 0).label == REIMPLEMENTATION_LABEL


def test_the_reimplementation_label_is_in_all_four_output_formats(tmp_path: Path, docs: Path) -> None:
    adapter = RecgAdapter(BaselineSettings(), 0)
    judged = lambda returned: Evaluation({RECALL: 1.0, NEGATIVE_REJECTION: 0.5, HARMONIC: 2 / 3})  # noqa: E731
    result = run_combination(adapter, docs, Combination("orders", "synthetic-40", 0, training_size=40), tmp_path / "out", 120.0, judged, METRICS)
    assert result.outcome == "schema" and result.label == REIMPLEMENTATION_LABEL
    written = reporting.write_report(tmp_path / "report", reporting.build_report(0, 20, synthetic=ResultSet((result,))))
    texts = {path.name: path.read_text(encoding="utf-8") for path in written}
    for name in ("per-schema.csv", "per-schema.json", "aggregates.csv", "aggregates.json", reporting.SUMMARY_MARKDOWN, reporting.SUMMARY_LATEX):
        assert REIMPLEMENTATION_LABEL in texts[name], name
