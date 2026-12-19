"""The result records and the shared run step (task 39.1)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import (
    AVAILABLE, CERTIFICATION_FAILED, Availability, BaselineInfo, Certification, Failure, Measurement, RunOutcome, Schema, Timeout, Translation,
    UnavailableSystem, outcome_of, probe, unavailable,
)  # fmt: skip
from jsinfer.bench.measure import Measured
from jsinfer.bench.metrics import Unavailable
from jsinfer.bench.runner import (
    COST_METRICS, MISSING_REASONS, Combination, Evaluation, Missing, Result, metric_names, result_file, result_key, run_combination, unavailable_result,
    write_result,
)  # fmt: skip

NAMES = ("recall", "negative_rejection", "size")
PLAIN = {"type": "object", "properties": {"a": {"type": "integer"}}}
DRAFT_07 = {"$schema": "http://json-schema.org/draft-07/schema#", "definitions": {"x": {"type": "integer"}}, "properties": {"a": {"$ref": "#/definitions/x"}}}
ONE = Combination("orders", "synthetic-10", 7, training_size=10)


class Stub:
    """An adapter around a child process that ended as it was told to."""

    def __init__(self, name: str, measured: Measured | None = None, written: bytes | None = None, state: Availability = AVAILABLE) -> None:
        self.name, self.label = name, f"{name} (stub)"
        self.measured, self.written, self.state = measured, written, state
        self.seen: list[tuple[bytes, Path, float]] = []

    def available(self) -> Availability:
        return self.state

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        self.seen.append((docs_jsonl.read_bytes(), out, timeout_s))
        assert self.measured is not None
        return outcome_of(self.measured, self.written, timeout_s)

    def describe(self) -> BaselineInfo:
        return BaselineInfo("1.2.3", ("--seed", "0"), {"draft": "2020-12"}, "CPython 3.14")


def ended(status: int | None = 0, stderr: bytes = b"", timed_out: bool = False) -> Measured:
    return Measured(status, b"", stderr, 1.5, 64.0, timed_out)


def evaluation(returned: Schema) -> Evaluation:
    return Evaluation({"recall": 0.75, "negative_rejection": None, "size": Unavailable("too large")}, {"inclusion": {"relation": "subset"}})


def never(returned: Schema) -> Evaluation:
    raise AssertionError("a run without a schema is not evaluated")


@pytest.fixture
def docs(tmp_path: Path) -> Path:
    path = tmp_path / "docs.jsonl"
    path.write_bytes(b'{"a":1}\n{"a":2}\n')
    return path


def stored(out: Path, result: Result) -> dict[str, Any]:
    return json.loads(result_file(out, result.key).read_text(encoding="utf-8"))


def test_a_run_that_returns_a_schema(docs: Path, tmp_path: Path) -> None:
    stub = Stub("merge", ended(), json.dumps(DRAFT_07).encode())
    out = tmp_path / "results"
    result = run_combination(stub, docs, ONE, out, 30.0, evaluation, NAMES)
    assert (result.system, result.label, result.combination, result.configuration, result.outcome) == ("merge", "merge (stub)", ONE, "default", "schema")
    assert result.metrics == {
        "recall": 0.75, "negative_rejection": None, "size": Missing("metric not computable", "too large"), "runtime_s": 1.5, "peak_memory_mb": 64.0,
    }  # fmt: skip
    assert list(result.metrics) == [*NAMES, *COST_METRICS] and (result.seconds, result.peak_rss_mb) == (1.5, 64.0)
    assert result.info == stub.describe() and result.details == {"inclusion": {"relation": "subset"}}
    assert result.translation is not None and result.translation.source_draft == "draft-07" and result.translation.translated
    assert result.schema["$defs"] == {"x": {"type": "integer"}} and result.certification is None
    # The adapter was given the file, a directory of the run's own, and the time limit.
    assert stub.seen == [(docs.read_bytes(), out / "runs" / result.key, 30.0)]
    held = stored(out, result)
    assert list(held)[-1] == "complete" and held["complete"] is True and held["key"] == result.key == result_file(out, result.key).stem
    assert (held["system"], held["dataset"], held["group"], held["seed"], held["training_size"], held["fold"]) == ("merge", "orders", "synthetic-10", 7, 10, None)
    assert held["metrics"] == {
        "recall": {"value": 0.75}, "negative_rejection": {"undefined": True}, "size": {"missing": "metric not computable", "detail": "too large"},
        "runtime_s": {"value": 1.5}, "peak_memory_mb": {"value": 64.0},
    }  # fmt: skip
    assert held["info"] == {"version": "1.2.3", "arguments": ["--seed", "0"], "options": {"draft": "2020-12"}, "runtime": "CPython 3.14"}
    assert held["translation"]["source_draft"] == "draft-07" and held["translation"]["translated"][0][0] == "definitions"
    assert held["schema"] == result.schema and held["details"] == result.details and held["outcome"] == "schema"
    assert not list(out.glob("*.tmp"))


def test_a_metric_the_evaluation_leaves_out_is_missing_and_not_a_number(docs: Path, tmp_path: Path) -> None:
    result = run_combination(Stub("merge", ended(), json.dumps(PLAIN).encode()), docs, ONE, tmp_path, 30.0, lambda returned: Evaluation({"recall": 1.0}), NAMES)
    assert result.metrics["size"] == Missing("metric not computable", "it was not computed") and result.metrics["recall"] == 1.0


@pytest.mark.parametrize(
    ("measured", "written", "kind", "status"),
    [
        (ended(3, b"boom"), None, "error exit", 3),
        (ended(), None, "no schema", 0),
        (ended(), b"{", "invalid output", 0),
        (ended(), b'{"$ref": "#/nowhere"}', "unloadable schema", 0),
    ],
)
def test_a_failure_leaves_every_metric_missing_with_its_kind(docs: Path, tmp_path: Path, measured: Measured, written: bytes | None, kind: str, status: int) -> None:
    result = run_combination(Stub("broken", measured, written), docs, ONE, tmp_path, 30.0, never, NAMES)
    assert result.outcome == kind and result.exit_status == status and result.schema is None and result.detail
    assert result.metrics == dict.fromkeys(metric_names(NAMES), Missing("error", kind))
    assert (result.seconds, result.peak_rss_mb) == (1.5, 64.0) and result.stderr == measured.stderr.decode()
    held = stored(tmp_path, result)
    assert held["outcome"] == kind and held["metrics"]["recall"] == {"missing": "error", "detail": kind} and held["complete"] is True
    assert held["stderr"] == result.stderr and held["exit_status"] == status


def test_a_timeout_leaves_every_metric_missing(docs: Path, tmp_path: Path) -> None:
    result = run_combination(Stub("slow", ended(None, b"still going", timed_out=True)), docs, ONE, tmp_path, 0.5, never, NAMES)
    assert result.outcome == "timeout" and result.detail == "the run was ended after 0.5 seconds" and result.stderr == "still going"
    assert result.metrics == dict.fromkeys(metric_names(NAMES), Missing("timeout", "timeout")) and result.seconds == 1.5
    assert stored(tmp_path, result)["metrics"]["runtime_s"] == {"missing": "timeout", "detail": "timeout"}


def test_an_unavailable_system_has_results_and_no_file(docs: Path, tmp_path: Path) -> None:
    stub = Stub("absent", state=unavailable("java is not installed"))
    (system,) = probe([stub])
    result = unavailable_result(system, ONE, NAMES)
    assert (result.system, result.label, result.outcome, result.detail) == ("absent", "absent (stub)", "unavailable", "java is not installed")
    assert result.metrics == dict.fromkeys(metric_names(NAMES), Missing("unavailable", "java is not installed"))
    assert result.info is None and result.seconds is None and stub.seen == [] and not list(tmp_path.glob("*.json"))


def test_the_run_goes_on_past_each_outcome(docs: Path, tmp_path: Path) -> None:
    """One loop over four systems, as a benchmark makes it: every combination has its result."""
    stubs = [
        Stub("broken", ended(1)), Stub("slow", ended(None, timed_out=True)), Stub("absent", state=unavailable("not installed")),
        Stub("merge", ended(), json.dumps(PLAIN).encode()),
    ]  # fmt: skip
    missing = {system.name: system for system in probe(stubs)}
    results = [
        unavailable_result(missing[stub.name], ONE, NAMES) if stub.name in missing else run_combination(stub, docs, ONE, tmp_path, 30.0, evaluation, NAMES)
        for stub in stubs
    ]  # fmt: skip
    assert [result.outcome for result in results] == ["error exit", "timeout", "unavailable", "schema"]
    assert sorted(path.stem for path in tmp_path.glob("*.json")) == sorted(result.key for result in results if result.outcome != "unavailable")
    assert len({result.key for result in results}) == 4


def test_an_adapter_that_takes_them_is_given_the_excluded_schemas(docs: Path, tmp_path: Path) -> None:
    class Advised(Stub):
        configuration = "ablation-3"

        def run(self, docs_jsonl: Path, out: Path, timeout_s: float, exclude_ids: tuple[str, ...] = ()) -> RunOutcome:  # type: ignore[override]
            self.excluded = exclude_ids
            return super().run(docs_jsonl, out, timeout_s)

    advised, plain = Advised("inferrer", ended(), json.dumps(PLAIN).encode()), Stub("merge", ended(), json.dumps(PLAIN).encode())
    result = run_combination(advised, docs, ONE, tmp_path, 30.0, evaluation, NAMES, ["a", "b"])
    assert advised.excluded == ("a", "b") and result.configuration == "ablation-3" and stored(tmp_path, result)["configuration"] == "ablation-3"
    assert run_combination(plain, docs, ONE, tmp_path, 30.0, evaluation, NAMES, ["a", "b"]).outcome == "schema"


def test_a_run_that_cannot_be_started_is_a_failure(docs: Path, tmp_path: Path) -> None:
    class Gone(Stub):
        def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
            raise FileNotFoundError(2, "No such file or directory", "jsonoid.jar")

    result = run_combination(Gone("gone"), docs, ONE, tmp_path, 30.0, never, NAMES)
    assert result.outcome == "error exit" and "jsonoid.jar" in result.detail and result.seconds is None
    assert result.metrics["recall"] == Missing("error", "error exit")


def test_a_failed_certification_and_repairs_are_kept(docs: Path, tmp_path: Path) -> None:
    failed = Certification("failed", 3, 1, 2, 0.4, "verdict-difference", "they differ")

    class Uncertified(Stub):
        def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
            return Failure(CERTIFICATION_FAILED, "verdict-difference: they differ", 0, "", Measurement(2.0, 10.0), failed, ("/items",))

    class Certified(Stub):
        def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
            return Schema(PLAIN, PLAIN, Translation("2020-12", False), Measurement(2.0, 10.0), Certification("certified", 2, 1, "not checked", 0.1), ("/items",))

    result = run_combination(Uncertified("inferrer"), docs, ONE, tmp_path, 30.0, never, NAMES)
    assert (result.outcome, result.certification, result.repairs, result.seconds) == ("certification failed", failed, ("/items",), 2.0)
    assert stored(tmp_path, result)["certification"]["verdict_differences"] == 2
    kept = run_combination(Certified("other"), docs, ONE, tmp_path, 30.0, evaluation, NAMES)
    held = stored(tmp_path, kept)
    assert held["certification"] == {"state": "certified", "documents": 2, "schemas": 1, "verdict_differences": "not checked", "seconds": 0.1, "cause": "", "detail": ""}
    assert held["repairs"] == ["/items"] and kept.metrics["runtime_s"] == 2.0


def test_a_run_that_measured_nothing_has_no_cost(docs: Path, tmp_path: Path) -> None:
    class Unmeasured(Stub):
        def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
            return Schema(PLAIN, PLAIN, Translation("2020-12", False))

    result = run_combination(Unmeasured("x"), docs, ONE, tmp_path, 30.0, evaluation, NAMES)
    assert result.seconds is None and result.metrics["runtime_s"] == Missing("metric not computable", "it was not computed")


def test_the_key_covers_the_system_the_dataset_the_configuration_and_the_seed() -> None:
    base = result_key("merge", ONE, "default")
    others = [
        result_key("other", ONE, "default"), result_key("merge", ONE, "ablated"),
        *(result_key("merge", one, "default") for one in (
            Combination("items", "synthetic-10", 7, training_size=10), Combination("orders", "synthetic-100", 7, training_size=10),
            Combination("orders", "synthetic-10", 8, training_size=10), Combination("orders", "synthetic-10", 7, training_size=100),
            Combination("orders", "synthetic-10", 7, training_size=10, fold=0), Combination("orders", "synthetic-10", 7, fold=10),
        )),
    ]  # fmt: skip
    assert len({base, *others}) == 9 and base == result_key("merge", ONE, "default") and len(base) == 32


def test_a_result_replaces_the_file_of_an_earlier_one(tmp_path: Path) -> None:
    first = Result("merge", "m", ONE, "default", "timeout", {"recall": Missing("timeout", "timeout")})
    second = Result("merge", "m", ONE, "default", "schema", {"recall": 1.0})
    assert write_result(tmp_path, first) == write_result(tmp_path, second) and stored(tmp_path, second)["outcome"] == "schema"
    assert [path.name for path in tmp_path.iterdir()] == [f"{first.key}.json"]


def test_a_number_that_is_no_json_number_is_not_written(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="Out of range"):
        write_result(tmp_path, Result("merge", "m", ONE, "default", "schema", {"recall": float("nan")}))
    assert not list(tmp_path.glob("*.json"))


def test_a_missing_metric_has_one_of_the_four_reasons() -> None:
    assert MISSING_REASONS == ("unavailable", "timeout", "error", "metric not computable")
    with pytest.raises(ValueError, match="no reason"):
        Missing("unknown")
    assert metric_names(("a", "runtime_s", "b")) == ("a", "b", "runtime_s", "peak_memory_mb")
    assert isinstance(UnavailableSystem("a", "A", "gone"), UnavailableSystem) and isinstance(Timeout(1.0), Timeout)
