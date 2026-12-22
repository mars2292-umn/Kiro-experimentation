"""The check of the Certificate inside a run, under ``output.certify`` (task 52.2)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer import InferenceError, RunConfiguration, cli
from jsinfer.kernel import adapter
from jsinfer.kernel import certify as module
from jsinfer.pipeline.infer import CERTIFICATION

DOCUMENTS: list[Any] = [{"id": i, "name": f"n{i}", "tags": ["a", "b"][: i % 3]} for i in range(50)]


class Tightening:
    """The adapter, but for a schema loaded with one Constraint tightened: ``id`` is below 40."""

    def __getattr__(self, name: str) -> Any:
        return getattr(adapter, name)

    def to_root(self, document: Any) -> Any:
        return adapter.to_root({**document, "properties": {**document["properties"], "id": {**document["properties"]["id"], "maximum": 39}}})


@pytest.fixture
def data(tmp_path: Path) -> Path:
    folder = tmp_path / "data"
    folder.mkdir()
    (folder / "a.jsonl").write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS[:30]), encoding="utf-8")
    (folder / "b.json").write_text(json.dumps(DOCUMENTS[30:]), encoding="utf-8")
    return folder


def command(data: Path, out: Path, bundle: Path, certify: bool) -> list[str]:
    settings = [f"model_bundle={bundle}", "workers=1", "input.unwrap_arrays=true", f"output.certify={str(certify).lower()}"]
    return ["infer", str(data), "--out", str(out), *(part for setting in settings for part in ("--set", setting))]


def test_a_run_with_the_setting_on_completes_and_reports_what_was_checked(data: Path, tmp_path: Path, empty_bundle: Path) -> None:
    on, off = tmp_path / "on", tmp_path / "off"
    assert cli.main(command(data, on, empty_bundle, True)) == 0 and cli.main(command(data, off, empty_bundle, False)) == 0
    checked, plain = json.loads((on / "report.json").read_bytes()), json.loads((off / "report.json").read_bytes())
    assert checked["status"] == {"state": "ok"} and checked["kernel"]["certified"] == {"documents": 50, "schemas": 1}
    assert "certified" not in plain["kernel"] and {name: value for name, value in checked["kernel"].items() if name != "certified"} == plain["kernel"]
    assert CERTIFICATION in checked["timings"] and CERTIFICATION not in plain["timings"]
    # The setting changes neither the Certificate nor the schema.
    for name in ("certificate.json", "schema.json", "explanation.json"):
        assert (on / name).read_bytes() == (off / name).read_bytes()
    assert not list(on.glob(".jsinfer-*"))


def test_documents_given_in_memory_are_checked_against_the_virtual_input(empty_bundle: Path) -> None:
    settings = {"model_bundle": str(empty_bundle), "workers": 2}
    result = jsinfer.infer(DOCUMENTS, RunConfiguration.resolve({**settings, "output.certify": True}))
    assert result.report["kernel"]["certified"] == {"documents": 50, "schemas": 1}
    assert json.loads(result.certificate)["inputs"][0]["path"] == "<documents>"
    assert result.certificate == jsinfer.infer(DOCUMENTS, RunConfiguration.resolve(settings)).certificate


def test_a_failed_check_ends_the_run_and_no_schema_is_written(
    data: Path, tmp_path: Path, empty_bundle: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(module, "adapter", Tightening())
    out = tmp_path / "out"
    assert cli.main(command(data, out, empty_bundle, True)) == 1
    assert capsys.readouterr().err.startswith(f"jsinfer: {CERTIFICATION}: CertifyError: rejected-document: document 40 (")
    assert [path.name for path in out.iterdir()] == ["report.json"]
    report = json.loads((out / "report.json").read_bytes())
    assert (report["status"]["state"], report["status"]["stage"]) == ("failed", CERTIFICATION) and "rejected-document" in report["status"]["error"]
    assert "certified" not in report["kernel"] and CERTIFICATION not in report["timings"]

    with pytest.raises(InferenceError, match="rejected-document") as caught:
        jsinfer.infer(DOCUMENTS, RunConfiguration.resolve({"model_bundle": str(empty_bundle), "workers": 1, "output.certify": True}))
    assert caught.value.partial_report["status"]["stage"] == CERTIFICATION
    # Without the setting the same fault goes unseen by the run: only the check finds it.
    assert cli.main(command(data, tmp_path / "unchecked", empty_bundle, False)) == 0
