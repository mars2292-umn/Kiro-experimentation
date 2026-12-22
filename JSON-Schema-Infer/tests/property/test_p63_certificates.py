"""Property 63: Certificates check, and only when true (Requirements 38.1, 38.2, 38.3, 38.5, 38.6).

Every example is run twice, in two processes with different hash seeds, with
1 and with 2 workers, into different directories. Both write the same
Certificate, and ``certify`` takes it. Then one thing is tampered with and
``certify`` must name the cause. Where the checker is to find the tampering,
the digest of the changed file is corrected in the Certificate first.

The Flagged_Documents are three values the test adds to the collection and
flags by hand.

The second test is the clause on certification inside a run (38.5). The
``infer`` command is run in this process with ``output.certify`` on: it
completes, and its report says how many documents and schemas were checked.
Run again with one thing tampered with between the emission and the check
(the Certificate's digest of the schema, its digest of the Kernel, or a
Constraint the checker loads), it exits 1 with the cause, and the output
directory holds the partial report and no other file.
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
from unittest import mock

import pytest
from hypothesis import HealthCheck, assume, given, settings
from hypothesis import strategies as st

from jsinfer import CertifyError, certify, cli
from jsinfer.kernel import adapter
from jsinfer.kernel import certify as certify_module
from jsinfer.pipeline import infer as pipeline
from jsinfer.core.schema_model import split_pointer
from jsinfer.io.ingest import documents_to_jsonl, sha256
from jsinfer.io.validator import Validator
from tests.conftest import REPO_ROOT, write_bundle
from tests.pipeline_runs import KEEP_ALL, VALID_THRESHOLDS, run, run_collections, run_settings

ODD: list[Any] = ["an odd string", -98765.5, [["odd"]]]
"""The documents added and flagged. A schema of the others rejects at least one of them, unless it takes every type."""

RUNNER = """
import json, sys
from pathlib import Path
from tests.pipeline_runs import run
for line in sys.stdin:
    asked = json.loads(line)
    result = run([], asked["values"], {}, files=[asked["input"]], flagged=asked["flagged"]).result
    Path(asked["out"]).mkdir()
    for name, content in result.files().items():
        (Path(asked["out"]) / name).write_bytes(content)
    print("done", flush=True)
"""


class Runner:
    """A process that makes runs, with a hash seed of its own."""

    def __init__(self, seed: int) -> None:
        environment = {**os.environ, "PYTHONHASHSEED": str(seed)}
        pipes = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE}
        self.process = subprocess.Popen([sys.executable, "-c", RUNNER], cwd=REPO_ROOT, env=environment, text=True, **pipes)  # type: ignore[call-overload]

    def run(self, **asked: Any) -> None:
        assert self.process.stdin is not None and self.process.stdout is not None
        self.process.stdin.write(json.dumps(asked) + "\n")
        self.process.stdin.flush()
        assert self.process.stdout.readline() == "done\n"


class Setting:
    def __init__(self, folder: Path) -> None:
        self.folder, self.numbers = folder, itertools.count()
        self.bundle = str(write_bundle(folder / "bundle", thresholds={name: {"value": value} for name, value in VALID_THRESHOLDS.items()}))
        self.runners = [Runner(1), Runner(2)]


@pytest.fixture(scope="module")
def setting(tmp_path_factory: pytest.TempPathFactory) -> Iterator[Setting]:
    held = Setting(Path(tmp_path_factory.mktemp("p63")))
    yield held
    for runner in held.runners:
        runner.process.stdin.close()  # type: ignore[union-attr]
        assert runner.process.wait(timeout=60) == 0
        runner.process.stdout.close()  # type: ignore[union-attr]


def at(document: Any, pointer: str) -> Any:
    for token in split_pointer(pointer):
        document = document[int(token)] if isinstance(document, list) else document[token]
    return document


def fails_there(schema: Any, keyword: str, value: Any, instance: str) -> bool:
    """Whether the keyword's schema object (or the ``false`` the pointer names) rejects the value the instance pointer names."""
    validator = Validator()
    owner = False if at(schema, keyword) is False else at(schema, keyword.rpartition("/")[0])
    if isinstance(owner, dict) and isinstance(schema, dict) and "$defs" in schema:
        owner = {"$defs": schema["$defs"], **owner}  # the object may refer to a Shared_Definition of the document
    return not validator.is_valid(validator.compile(owner), at(value, instance))


# Feature: json-schema-inference, Property 63: Certificates check, and only when true
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), flag=st.booleans(), data=st.data(),
       tampering=st.sampled_from(["input byte", "schema byte", "kernel", "flagged", "document", "constraint"]))  # fmt: skip
def test_a_certificate_checks_exactly_when_its_claim_holds(
    setting: Setting, documents: list[Any], values: dict[str, Any], flag: bool, data: st.DataObject, tampering: str
) -> None:  # fmt: skip
    folder = setting.folder / str(next(setting.numbers))
    folder.mkdir()
    flag = flag or tampering == "flagged"
    held = [*documents, *ODD] if flag else list(documents)
    flagged = list(range(len(documents), len(held)))
    source = folder / "in.jsonl"
    source.write_bytes(documents_to_jsonl(held))
    for runner, workers, name in zip(setting.runners, (1, 2), ("first", "second"), strict=True):
        runner.run(input=str(source), flagged=flagged, out=str(folder / name), values={**values, **KEEP_ALL, "model_bundle": setting.bundle, "workers": workers})
    out = folder / "first"
    certificate = (out / "certificate.json").read_bytes()
    assert certificate == (folder / "second/certificate.json").read_bytes()

    # It checks, and says how much was checked.
    result = certify(certificate, [source], out, workers=1)
    assert (result.documents, result.flagged, result.schemas, result.rejected) == (len(documents), len(flagged), 1, 0)
    command = ["certify", str(out / "certificate.json"), "--input", str(source), "--out", str(out), "--set", "workers=1"]
    assert cli.main(command) == 0

    # Tampered with, it does not.
    listed, schema = json.loads(certificate), json.loads((out / "schema.json").read_bytes())
    validator = Validator()
    compiled = validator.compile(schema)
    refused = [index for index, value in enumerate(ODD) if not validator.is_valid(compiled, value)]
    expected: list[int] | None = None
    if tampering in ("input byte", "schema byte"):
        file, cause = (source, "input-digest") if tampering == "input byte" else (out / "schema.json", "schema-digest")
        content = bytearray(file.read_bytes())
        content[data.draw(st.integers(0, len(content) - 1), label="position")] ^= data.draw(st.integers(1, 255), label="change")
        file.write_bytes(content)
    elif tampering == "kernel":
        cause, digest = "kernel-digest", listed["kernel"]["source_sha256"]
        listed["kernel"]["source_sha256"] = digest[:-1] + ("0" if digest[-1] != "0" else "1")
    else:
        cause = "rejected-document"
        if tampering == "constraint":
            chosen = data.draw(st.integers(0, len(documents) - 1), label="document")
            schema = banning(schema, documents[chosen])
            compiled = validator.compile(schema)
            expected = [index for index, value in enumerate(documents) if not validator.is_valid(compiled, value)]
            assert chosen in expected
            (out / "schema.json").write_text(json.dumps(schema), encoding="utf-8")
            listed["schemas"][0]["sha256"] = sha256((out / "schema.json").read_bytes())
        else:
            assume(refused)
            chosen = data.draw(st.sampled_from(refused), label="refused value")
            if tampering == "flagged":
                expected = [len(documents) + chosen]
                listed["flagged"].remove(expected[0])
            else:
                expected = [data.draw(st.integers(0, len(documents) - 1), label="document")]
                held[expected[0]] = ODD[chosen]
                source.write_bytes(documents_to_jsonl(held))
                listed["inputs"][0]["sha256"] = sha256(source.read_bytes())
    (out / "certificate.json").write_text(json.dumps(listed), encoding="utf-8")
    assert cli.main(command) == 4
    with pytest.raises(CertifyError) as caught:
        certify(out / "certificate.json", [source], out, workers=1, max_rejections=100)
    assert caught.value.cause == cause and str(caught.value).startswith(f"{cause}: ")
    rejections = caught.value.result.rejections
    assert [rejection.index for rejection in rejections] == (expected or [])
    assert all(fails_there(schema, rejection.keyword, held[rejection.index], rejection.instance) for rejection in rejections)


def banning(schema: Any, value: Any) -> Any:
    """The schema with one more Constraint: it refuses the value, beside a ``not`` it holds already (an Exclusion_Rule's)."""
    given_schema = schema if isinstance(schema, dict) else {}
    banned: dict[str, Any] = {"const": value}
    return {**given_schema, "not": {"anyOf": [given_schema["not"], banned]} if "not" in given_schema else banned}


class Tightening:
    """The adapter as the check of a Certificate sees it, loading every schema with one document banned."""

    def __init__(self, value: Any) -> None:
        self.value = value

    def __getattr__(self, name: str) -> Any:
        return getattr(adapter, name)

    def to_root(self, document: Any) -> Any:
        return adapter.to_root(banning(document, self.value))


# Feature: json-schema-inference, Property 63: Certificates check, and only when true
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large, HealthCheck.function_scoped_fixture])
@given(documents=run_collections(), values=run_settings(), flag=st.booleans(), data=st.data(), tampering=st.sampled_from(["schema digest", "kernel", "constraint"]))
def test_a_run_that_certifies_itself_completes_exactly_when_the_check_passes(
    setting: Setting, capsys: pytest.CaptureFixture[str], documents: list[Any], values: dict[str, Any], flag: bool, data: st.DataObject, tampering: str
) -> None:  # fmt: skip
    folder = setting.folder / f"in-run-{next(setting.numbers)}"
    folder.mkdir()
    held = [*documents, *ODD] if flag else list(documents)
    flagged = list(range(len(documents), len(held)))
    source = folder / "in.jsonl"
    source.write_bytes(documents_to_jsonl(held))
    asked = {**values, **KEEP_ALL, "model_bundle": setting.bundle, "workers": 1, "output.certify": True}

    def command(out: Path) -> int:
        """The ``infer`` command, its run made under the drawn settings with the documents flagged by hand."""
        made = lambda paths, config: run([], asked, {}, files=[str(path) for path in paths], flagged=flagged).result  # noqa: E731
        with mock.patch.object(pipeline, "infer_files", made):
            return cli.main(["infer", str(source), "--out", str(out), "--set", f"model_bundle={setting.bundle}"])

    assert command(folder / "out") == 0
    report = json.loads((folder / "out/report.json").read_bytes())
    assert report["status"] == {"state": "ok"} and report["kernel"]["certified"] == {"documents": len(documents), "schemas": 1}
    certificate = (folder / "out/certificate.json").read_bytes()
    assert certify(certificate, [source], folder / "out", workers=1).documents == len(documents)
    unchecked = run([], {**asked, "output.certify": False}, {}, files=[str(source)], flagged=flagged).result
    assert unchecked.certificate == certificate and "certified" not in unchecked.report["kernel"]

    made = pipeline.certificate_of

    def altered(*given: Any) -> bytes:
        listed = json.loads(made(*given))
        digest = listed["kernel"]["source_sha256"] if tampering == "kernel" else listed["schemas"][0]["sha256"]
        changed = digest[:-1] + ("0" if digest[-1] != "0" else "1")
        if tampering == "kernel":
            listed["kernel"]["source_sha256"] = changed
        else:
            listed["schemas"][0]["sha256"] = changed
        return json.dumps(listed).encode()

    if tampering == "constraint":
        chosen = data.draw(st.integers(0, len(documents) - 1), label="document")
        cause, patch = "rejected-document", mock.patch.object(certify_module, "adapter", Tightening(documents[chosen]))
    else:
        cause, patch = ("kernel-digest" if tampering == "kernel" else "schema-digest"), mock.patch.object(pipeline, "certificate_of", altered)
    capsys.readouterr()
    with patch:
        assert command(folder / "failed") == 1
    assert capsys.readouterr().err.startswith(f"jsinfer: {pipeline.CERTIFICATION}: CertifyError: {cause}: ")
    assert [path.name for path in (folder / "failed").iterdir()] == ["report.json"]
    status = json.loads((folder / "failed/report.json").read_bytes())["status"]
    assert (status["state"], status["stage"]) == ("failed", pipeline.CERTIFICATION) and f"{cause}: " in status["error"]
