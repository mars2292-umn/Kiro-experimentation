"""The certification of the Inferrer's benchmark runs, with an injected ``certify`` (task 38.5)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.baselines import inferrer
from jsinfer.bench.baselines.base import CERTIFICATION_FAILED, NOT_CHECKED, BaselineAdapter, Certification, Failure, Measurement, Schema, Timeout, failure_kind
from jsinfer.bench.baselines.inferrer import InferrerAdapter, default_configuration
from jsinfer.bench.measure import Measured
from jsinfer.config.run_config import ConfigError, RunConfiguration
from jsinfer.kernel.certify import CAUSES, CertifyError, CertifyResult

SCHEMA = {"$schema": "https://json-schema.org/draft/2020-12/schema", "type": "object"}


class Recorder:
    """Stands in for ``certify``: returns or raises what it was given, and keeps what it was called with."""

    def __init__(self, answer: CertifyResult | Exception) -> None:
        self.answer = answer
        self.calls: list[tuple[Any, Any, Any, dict[str, Any]]] = []

    def __call__(self, certificate: Any, inputs: Any, out_dir: Any, **options: Any) -> CertifyResult:
        self.calls.append((certificate, inputs, out_dir, options))
        if isinstance(self.answer, Exception):
            raise self.answer
        return self.answer


def run(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, certify: Recorder, *, status: int = 0, documents: int = 12, schema: Any = SCHEMA, **options: Any) -> Any:
    """One run of the adapter in which the child process is replaced by what it would have left behind."""

    def child(argv: list[str], timeout_s: float, cwd: Any = None, env: Any = None) -> Measured:
        directory = Path(argv[argv.index("--out") + 1])
        directory.mkdir(parents=True, exist_ok=True)
        if status == 0:
            (directory / "schema.json").write_text(json.dumps(schema), encoding="utf-8")
            (directory / "certificate.json").write_text(json.dumps({"documents": documents}), encoding="utf-8")
        return Measured(status, b"", b"jsinfer: Soundness: KernelUnsupported: /not\n" if status else b"", 3.0, 80.0)

    monkeypatch.setattr(inferrer, "run_measured", child)
    adapter = InferrerAdapter(RunConfiguration(), certify=certify, **options)
    return adapter.run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)


def test_a_certified_run_keeps_its_schema_and_the_figures_of_the_check(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    certify = Recorder(CertifyResult(documents=12, schemas=1, seconds=0.25, verified=True, verdict_differences=0))
    found = run(tmp_path, monkeypatch, certify)
    assert isinstance(found, Schema) and found.schema == SCHEMA and failure_kind(found) is None
    assert found.certification == Certification("certified", 12, 1, 0, 0.25)
    assert found.measurement == Measurement(3.0, 80.0)  # the seconds of the check are no part of the run's
    directory = tmp_path / "out" / "outputs"
    assert certify.calls == [(directory / "certificate.json", [str(tmp_path / "docs.jsonl")], directory, {"cross_check": True})]


@pytest.mark.parametrize("cause", [cause for cause in CAUSES if cause != "verdict-difference"])
def test_a_run_that_fails_certification_is_a_failure(cause: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    error = CertifyError([(cause, "what was found")], CertifyResult(documents=7, schemas=1, seconds=0.5))
    found = run(tmp_path, monkeypatch, Recorder(error))
    assert isinstance(found, Failure) and found.kind == CERTIFICATION_FAILED and failure_kind(found) == "certification failed"
    assert found.certification == Certification("failed", 7, 1, NOT_CHECKED, 0.5, cause, f"{cause}: what was found")
    assert found.detail.startswith(f"{cause}: ") and found.measurement == Measurement(3.0, 80.0) and found.exit_status == 0


def test_a_verdict_difference_is_a_failure_with_the_number_of_differences(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    raised = CertifyError([("verdict-difference", "3 differ")], CertifyResult(documents=12, schemas=1, seconds=0.5, verdict_differences=3))
    found = run(tmp_path, monkeypatch, Recorder(raised))
    assert isinstance(found, Failure) and found.certification is not None
    assert (found.certification.state, found.certification.cause, found.certification.verdict_differences) == ("failed", "verdict-difference", 3)
    returned = run(tmp_path, monkeypatch, Recorder(CertifyResult(documents=12, schemas=1, seconds=0.5, verdict_differences=2)))
    assert isinstance(returned, Failure) and returned.kind == CERTIFICATION_FAILED and returned.certification is not None
    assert (returned.certification.state, returned.certification.cause, returned.certification.verdict_differences) == ("failed", "verdict-difference", 2)


def test_a_run_that_exits_with_an_error_is_not_passed_to_certify(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    certify = Recorder(CertifyResult())
    found = run(tmp_path, monkeypatch, certify, status=1)
    assert isinstance(found, Failure) and (found.kind, found.exit_status, found.certification) == ("error exit", 1, None)
    assert found.stderr == "jsinfer: Soundness: KernelUnsupported: /not\n" and certify.calls == []
    unloadable = run(tmp_path, monkeypatch, certify, schema={"type": "float"})
    assert isinstance(unloadable, Failure) and unloadable.kind == "invalid output" and certify.calls == []


def test_with_cross_checking_off_the_differences_are_not_checked_and_never_zero(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    certify = Recorder(CertifyResult(documents=12, schemas=1, seconds=0.25, verdict_differences=None))
    found = run(tmp_path, monkeypatch, certify, cross_check=False)
    assert isinstance(found, Schema) and found.certification == Certification("certified", 12, 1, "not checked", 0.25)
    assert found.certification.verdict_differences != 0 and certify.calls[0][3] == {"cross_check": False}


def test_a_cross_check_that_is_not_built_is_not_recorded_as_anything(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    with pytest.raises(NotImplementedError):
        run(tmp_path, monkeypatch, Recorder(NotImplementedError("the cross-check")))


def test_a_run_above_the_document_limit_is_skipped(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    certify = Recorder(CertifyResult(documents=12, schemas=1))
    skipped = run(tmp_path, monkeypatch, certify, certify_max_documents=11)
    assert isinstance(skipped, Schema) and skipped.schema == SCHEMA and certify.calls == []
    assert skipped.certification is not None and (skipped.certification.state, skipped.certification.documents) == ("skipped", 12)
    assert skipped.certification.detail == "the collection holds 12 documents, more than bench.certify_max_documents = 11"
    at_the_limit = run(tmp_path, monkeypatch, certify, certify_max_documents=12)
    assert isinstance(at_the_limit, Schema) and at_the_limit.certification is not None and at_the_limit.certification.state == "certified"
    no_limit = run(tmp_path, monkeypatch, certify, documents=10**9)
    assert isinstance(no_limit, Schema) and no_limit.certification is not None and no_limit.certification.state == "certified"


def test_a_certificate_that_cannot_be_read_is_a_failed_certification(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    found = run(tmp_path, monkeypatch, Recorder(ConfigError("certificate.json: cannot be read")))
    assert isinstance(found, Failure) and found.kind == CERTIFICATION_FAILED and found.certification is not None
    assert (found.certification.state, found.certification.cause) == ("failed", "unreadable")


def test_a_timeout_is_not_certified(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    certify = Recorder(CertifyResult())
    monkeypatch.setattr(inferrer, "run_measured", lambda argv, timeout_s, cwd=None, env=None: Measured(None, b"", b"", 60.0, 80.0, True))
    found = InferrerAdapter(RunConfiguration(), certify=certify).run(tmp_path / "docs.jsonl", tmp_path / "out", 60.0)
    assert isinstance(found, Timeout) and certify.calls == []


def test_the_adapter_describes_the_effective_configuration_and_the_bundle() -> None:
    adapter = InferrerAdapter(default_configuration(5, "bundles/default", workers=2))
    assert isinstance(adapter, BaselineAdapter) and (adapter.name, adapter.label) == ("inferrer", "jsinfer") and adapter.available().available
    info = adapter.describe()
    assert info.options["seed"] == 5 and info.options["workers"] == 2 and info.options["model_bundle"] == "bundles/default"
    assert isinstance(info.options["model_bundle_id"], str) and info.options["model_bundle_id"]
    assert set(RunConfiguration().settings()) < set(info.options) and info.runtime.startswith("CPython 3.")
    assert info.arguments == ("-m", "jsinfer", "infer", "<documents>", "-c", "<configuration>", "--out", "<directory>")
    missing = InferrerAdapter(default_configuration(0, "bundles/none"))
    assert not missing.available().available and "bundles/none" in missing.available().reason and missing.describe().options["model_bundle_id"] is None
    assert adapter.effective(["a/b", "c"]).corpus.exclude_ids == ("a/b", "c") and adapter.effective() is adapter.config
