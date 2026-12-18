"""The Baseline_Adapter protocol and the acceptance of returned schemas (task 38.2)."""

from __future__ import annotations

import json
import platform
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines.base import (
    AVAILABLE, CERTIFICATION_FAILED, ERROR_EXIT, FAILURE_KINDS, INVALID_OUTPUT, NO_SCHEMA, TIMEOUT, UNLOADABLE_SCHEMA, Availability, BaselineAdapter,
    BaselineInfo, Failure, Measurement, RunOutcome, Schema, Timeout, Translation, UnavailableSystem, accept_output, failure_kind, outcome_of, probe,
    unavailable,
)  # fmt: skip
from jsinfer.bench.measure import Measured
from jsinfer.io.validator import Validator

DRAFT_2020 = "https://json-schema.org/draft/2020-12/schema"
DRAFT_07 = "http://json-schema.org/draft-07/schema#"
PLAIN = {"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}


def raw(document: Any) -> bytes:
    return json.dumps(document).encode()


class Stub:
    """A Baseline_Adapter that returns what it was told to, as an adapter around a child process would."""

    def __init__(self, name: str, measured: Measured | None = None, written: bytes | None = None, state: Availability = AVAILABLE, draft: str = "2020-12") -> None:
        self.name, self.label = name, f"{name} (stub)"
        self.measured, self.written, self.state, self.draft = measured, written, state, draft
        self.asked = self.runs = 0

    def available(self) -> Availability:
        self.asked += 1
        return self.state

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        self.runs += 1
        assert self.measured is not None
        return outcome_of(self.measured, self.written, timeout_s, self.draft)

    def describe(self) -> BaselineInfo:
        return BaselineInfo("1.2.3", ("--seed", "0"), {"output_draft": self.draft}, platform.python_version())


def ended(status: int | None = 0, stderr: bytes = b"", timed_out: bool = False) -> Measured:
    return Measured(status, b"", stderr, 1.5, 64.0, timed_out)


def run(stub: Stub) -> RunOutcome:
    return stub.run(Path("docs.jsonl"), Path("out"), 30.0)


def test_a_stub_is_a_baseline_adapter_and_says_what_it_ran() -> None:
    stub = Stub("naive", ended(), raw(PLAIN))
    assert isinstance(stub, BaselineAdapter) and not isinstance(object(), BaselineAdapter)
    info = stub.describe()
    assert (info.version, info.arguments, info.options, info.runtime) == ("1.2.3", ("--seed", "0"), {"output_draft": "2020-12"}, platform.python_version())


def test_a_run_that_returns_a_schema() -> None:
    found = run(Stub("s", ended(), raw({"$schema": DRAFT_2020, **PLAIN})))
    assert isinstance(found, Schema) and failure_kind(found) is None
    assert found.schema == found.returned == {"$schema": DRAFT_2020, **PLAIN}
    assert found.translation == Translation("2020-12", False) and found.measurement == Measurement(1.5, 64.0)


def test_the_failure_kinds_are_the_six() -> None:
    assert FAILURE_KINDS == ("error exit", "timeout", "no schema", "invalid output", "unloadable schema", "certification failed")
    with pytest.raises(ValueError, match="not a failure kind"):
        Failure("slow", "x")
    with pytest.raises(ValueError, match="not a failure kind"):
        Failure(TIMEOUT, "x")  # a timeout is its own outcome
    assert failure_kind(Failure(CERTIFICATION_FAILED, "the Kernel rejects document 3")) == "certification failed"


def test_an_error_exit_carries_the_status_and_the_error_output() -> None:
    found = run(Stub("s", ended(2, b"Traceback: it broke"), raw(PLAIN)))  # what it wrote is not looked at
    assert found == Failure(ERROR_EXIT, "the run exited with status 2", 2, "Traceback: it broke", Measurement(1.5, 64.0))
    assert failure_kind(found) == "error exit"
    assert failure_kind(run(Stub("s", ended(-9, b"\xff killed")))) == "error exit"
    assert run(Stub("s", ended(-9, b"\xff killed"))).stderr == "\ufffd killed"  # type: ignore[union-attr]


def test_a_timeout_is_recorded_with_the_limit() -> None:
    found = run(Stub("s", ended(None, b"still working", timed_out=True), raw(PLAIN)))
    assert found == Timeout(30.0, "still working", Measurement(1.5, 64.0)) and failure_kind(found) == "timeout"


@pytest.mark.parametrize("written", [None, b"", b"  \n"])
def test_a_run_that_wrote_nothing_has_no_schema(written: bytes | None) -> None:
    found = run(Stub("s", ended(0, b"warning"), written))
    assert isinstance(found, Failure) and (found.kind, found.exit_status, found.stderr) == (NO_SCHEMA, 0, "warning")


@pytest.mark.parametrize(
    ("written", "says"),
    [
        (b"{not json", "not one JSON document"),
        (b'{"type": "object"} {"type": "string"}', "not one JSON document"),
        (b'{"minimum": NaN}', "not one JSON document"),
        (b"\xff\xfe", "not one JSON document"),
        (raw([PLAIN]), "not a schema of 2020-12"),
        (raw({"type": "float"}), "not a schema of 2020-12"),
        (raw({"$schema": DRAFT_07, "required": "a"}), "not a schema of draft-07"),
        (raw({"$schema": "https://example.test/my-dialect", "type": "object"}), "names no supported draft"),
        (raw({"$schema": 7}), "names no supported draft"),
    ],
)
def test_output_that_is_no_schema_of_its_draft_is_invalid(written: bytes, says: str) -> None:
    found = run(Stub("s", ended(0, b"notes"), written))
    assert isinstance(found, Failure) and found.kind == INVALID_OUTPUT and says in found.detail
    assert (found.exit_status, found.stderr, found.measurement) == (0, "notes", Measurement(1.5, 64.0))


def test_a_schema_the_validator_cannot_compile_is_unloadable() -> None:
    native = accept_output(raw({"$ref": "#/$defs/missing"}), exit_status=0, stderr=b"e")
    assert isinstance(native, Failure) and native.kind == UNLOADABLE_SCHEMA and (native.exit_status, native.stderr) == (0, "e")
    older = accept_output(raw({"$schema": DRAFT_07, "$ref": "#/definitions/missing"}))
    assert isinstance(older, Failure) and older.kind == UNLOADABLE_SCHEMA


def test_a_draft_07_schema_is_translated_and_the_translation_is_recorded() -> None:
    returned = {
        "$schema": DRAFT_07, "type": "object",
        "properties": {"pair": {"type": "array", "items": [{"type": "integer"}, {"type": "string"}], "additionalItems": False}, "n": {"$ref": "#/definitions/n"}},
        "dependencies": {"a": ["b"]}, "definitions": {"n": {"type": "number", "multipleOf": 2}},
    }  # fmt: skip
    found = accept_output(raw(returned))
    assert isinstance(found, Schema) and found.returned == returned
    assert found.schema["$schema"] == DRAFT_2020
    assert found.schema["properties"]["pair"] == {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "string"}], "items": False}
    assert found.schema["dependentRequired"] == {"a": ["b"]} and found.schema["properties"]["n"] == {"$ref": "#/$defs/n"}
    assert "definitions" not in found.schema and "dependencies" not in found.schema
    record = found.translation
    assert record.source_draft == "draft-07" and not record.draft_from_configuration and not record.not_loaded
    assert {keyword for keyword, _, _ in record.translated} >= {"items", "additionalItems", "dependencies", "definitions"}
    assert ("dependencies", "/dependencies/a", "/dependentRequired/a") in record.translated
    assert record.unsupported == (("/definitions/n/multipleOf", "multipleOf"),) and "multipleOf" not in found.schema["$defs"]["n"]
    # The metrics use the translated schema: it says of these documents what the returned one says under its own draft.
    validator = Validator()
    documents = [{"pair": [1, "a"]}, {"pair": [1, "a", 2]}, {"a": 1}, {"a": 1, "b": 2}, {"n": "x"}]
    assert [validator.is_valid(validator.compile(found.schema), document) for document in documents] == [True, False, False, True, False]
    assert [validator.is_valid(validator.compile(returned), document) for document in documents] == [True, False, False, True, False]


def test_a_schema_without_a_declared_draft_is_read_as_the_configured_one() -> None:
    returned = {"type": "array", "items": [{"type": "integer"}], "additionalItems": {"type": "string"}}
    found = run(Stub("s", ended(), raw(returned), draft="draft-07"))
    assert isinstance(found, Schema) and found.returned == returned
    assert found.schema == {"$schema": DRAFT_2020, "type": "array", "prefixItems": [{"type": "integer"}], "items": {"type": "string"}}
    assert found.translation.source_draft == "draft-07" and found.translation.draft_from_configuration
    # Read as draft 2020-12, the same output is no schema: there `items` is not an array.
    native = run(Stub("s", ended(), raw(returned)))
    assert isinstance(native, Failure) and native.kind == INVALID_OUTPUT
    plain = accept_output(raw(PLAIN))
    assert isinstance(plain, Schema) and plain.schema == PLAIN and plain.translation == Translation("2020-12", True)
    with pytest.raises(ValueError, match="not a supported draft"):
        accept_output(raw(PLAIN), "draft-03")


def test_the_declared_draft_goes_before_the_configured_one() -> None:
    found = accept_output(raw({"$schema": DRAFT_2020, "prefixItems": [{"type": "integer"}]}), "draft-04")
    assert isinstance(found, Schema) and found.translation == Translation("2020-12", False) and found.schema == found.returned


def test_a_native_schema_is_evaluated_as_returned_with_what_is_unsupported_recorded() -> None:
    returned = {"type": "integer", "multipleOf": 3, "minimum": 0}
    found = accept_output(raw(returned))
    assert isinstance(found, Schema) and found.schema == returned  # multipleOf stays: the Validator knows it
    assert found.translation.unsupported == (("/multipleOf", "multipleOf"),) and found.translation.translated == ()
    assert accept_output(b"true") == Schema(True, True, Translation("2020-12", True))


def test_a_probe_asks_each_adapter_once_and_returns_the_unavailable_ones() -> None:
    class Broken(Stub):
        def available(self) -> Availability:
            self.asked += 1
            raise FileNotFoundError("java")

    adapters = [Stub("naive"), Stub("jsonoid", state=unavailable("no Java runtime was found")), Broken("recg"), Stub("inferrer")]
    assert probe(adapters) == [
        UnavailableSystem("jsonoid", "jsonoid (stub)", "no Java runtime was found"),
        UnavailableSystem("recg", "recg (stub)", "the availability check failed: FileNotFoundError: java"),
    ]
    assert [adapter.asked for adapter in adapters] == [1, 1, 1, 1] and [adapter.runs for adapter in adapters] == [0, 0, 0, 0]
    assert probe([]) == []


def test_an_availability_has_a_reason_exactly_when_it_is_unavailable() -> None:
    assert AVAILABLE.available and not unavailable("x").available and unavailable("x").reason == "x"
    for wrong in ((True, "why"), (False, "")):
        with pytest.raises(ValueError, match="reason"):
            Availability(*wrong)
