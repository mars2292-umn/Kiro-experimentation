"""The Certificate and its check (tasks 28.1 to 28.4)."""

from __future__ import annotations

import json
import os
from collections.abc import Callable
from importlib import metadata
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer import CertifyError, ConfigError, InferenceError, RunConfiguration, certify, cli
from jsinfer.core.schema_model import SchemaModel, SchemaNode, node_from_document
from jsinfer.io.ingest import documents_to_jsonl, sha256
from jsinfer.kernel import adapter
from jsinfer.kernel import certify as module
from jsinfer.kernel.stamp import KernelStamp, kernel_stamp
from tests.pipeline_runs import run

DOCUMENTS: list[Any] = [{"id": i, "tags": ["a"] * (i % 3)} for i in range(12)]
Edit = Callable[[dict[str, Any]], None]


class Made:
    """The inputs and outputs of a run on disk, with ways to change them."""

    def __init__(self, folder: Path, bundle: Path, **given: Any) -> None:
        self.folder, self.inputs, self.out = folder, folder / "in", folder / "out"
        (self.inputs / "sub").mkdir(parents=True)
        self.out.mkdir()
        (self.inputs / "a.jsonl").write_bytes(documents_to_jsonl(DOCUMENTS[:8]))
        (self.inputs / "sub/b.json").write_text(json.dumps(DOCUMENTS[8:]), encoding="utf-8")
        self.settings = {"workers": 1, "model_bundle": str(bundle), "input.unwrap_arrays": True}
        self.result = run([], self.settings, files=[str(self.inputs)], **given).result
        for name, content in self.result.files().items():
            (self.out / name).write_bytes(content)
        self.certificate = self.out / "certificate.json"

    def edit(self, change: Edit, *, file: str = "certificate.json") -> None:
        held = json.loads((self.out / file).read_bytes())
        change(held)
        (self.out / file).write_text(json.dumps(held), encoding="utf-8")

    def edit_schema(self, change: Edit) -> None:
        """Change the schema file and its digest in the Certificate."""
        self.edit(change, file="schema.json")
        digest = sha256((self.out / "schema.json").read_bytes())
        self.edit(lambda held: held["schemas"][0].update(sha256=digest))

    def check(self, **given: Any) -> jsinfer.CertifyResult:
        return certify(self.certificate, [self.inputs], self.out, **{"workers": 1, **given})

    def failure(self, **given: Any) -> CertifyError:
        with pytest.raises(CertifyError) as caught:
            self.check(**given)
        return caught.value


@pytest.fixture
def made(tmp_path: Path, empty_bundle: Path) -> Made:
    return Made(tmp_path / "run", empty_bundle)


# --- 28.1 the Certificate ------------------------------------------------------------------------


def test_the_fields_of_the_certificate_of_a_file_run(made: Made) -> None:
    stamp = kernel_stamp()
    assert json.loads(made.result.certificate) == {
        "format": 1, "claim": module.CLAIM,
        "inputs": [{"path": name, "sha256": sha256((made.inputs / name).read_bytes())} for name in ("a.jsonl", "sub/b.json")],
        "options": {"unwrap_arrays": True}, "documents": 12, "flagged": [],
        "schemas": [{"file": "schema.json", "sha256": sha256(made.result.schema_bytes), "covers": [[0, 11]]}], "combined": None,
        "kernel": {"version": stamp.version, "source_sha256": stamp.digest, "verified": stamp.verified},
        "format_oracle": {"name": "jsonschema-rs", "version": metadata.version("jsonschema-rs")}, "opaque_patterns": [],
    }  # fmt: skip
    assert made.result.report["kernel"] == json.loads(made.result.certificate)["kernel"]


def test_documents_given_as_values_are_one_virtual_input_matched_by_digest(tmp_path: Path, empty_bundle: Path) -> None:
    result = jsinfer.infer(DOCUMENTS, RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle)}))
    data = documents_to_jsonl(DOCUMENTS)
    assert json.loads(result.certificate)["inputs"] == [{"path": "<documents>", "sha256": sha256(data)}]
    (tmp_path / "any-name.jsonl").write_bytes(data)
    (tmp_path / "schema.json").write_bytes(result.schema_bytes)
    checked = certify(result.certificate, [tmp_path / "any-name.jsonl"], tmp_path, workers=1)
    assert (checked.documents, checked.schemas, checked.flagged, checked.rejected, checked.verdict_differences) == (12, 1, 0, 0, None)
    (tmp_path / "any-name.jsonl").write_bytes(data + b"\n")
    with pytest.raises(CertifyError, match="^input-digest: the input is not one file"):
        certify(result.certificate, [tmp_path / "any-name.jsonl"], tmp_path, workers=1)


def test_every_pattern_is_listed_by_its_pointer() -> None:
    document = {
        "patternProperties": {"^a/b~": {"pattern": "x"}, "^z": True}, "properties": {"pattern": {"type": "string"}, "p": {"pattern": "y"}},
        "enum": [{"pattern": "no"}], "default": {"pattern": "no"}, "anyOf": [{"items": {"pattern": "z"}}, True], "$defs": {"d": {"pattern": "w"}},
    }  # fmt: skip
    assert module.opaque_patterns(document) == [
        "/$defs/d/pattern", "/anyOf/0/items/pattern", "/patternProperties/^a~1b~0", "/patternProperties/^a~1b~0/pattern", "/patternProperties/^z",
        "/properties/p/pattern",
    ]  # fmt: skip


def test_a_pattern_of_a_run_is_listed(tmp_path: Path, empty_bundle: Path) -> None:
    def change(model: SchemaModel) -> None:
        model.root.kw["patternProperties"] = {"^t": SchemaNode()}
        model.root.kw["properties"]["id"].kw["pattern"] = "x"

    result = Made(tmp_path / "run", empty_bundle, change=change).result
    assert json.loads(result.certificate)["opaque_patterns"] == ["/patternProperties/^t", "/properties/id/pattern"]


def test_a_construct_outside_the_fragment_fails_the_run_in_the_soundness_stage(empty_bundle: Path) -> None:
    def change(model: SchemaModel) -> None:
        model.root.kw["multipleOf"] = 1

    with pytest.raises(InferenceError, match="multipleOf") as caught:
        run(DOCUMENTS, {"workers": 1, "model_bundle": str(empty_bundle)}, change=change)
    assert caught.value.stage == "Soundness"


# --- 28.2 digests, counts, ranges, schemas -------------------------------------------------------


def replace_digest(held: dict[str, Any]) -> None:
    held["kernel"]["source_sha256"] = "0" * 64


def cover(*ranges: list[int]) -> Edit:
    return lambda held: held["schemas"][0].update(covers=list(ranges))


def test_a_changed_input_is_named(made: Made) -> None:
    file = made.inputs / "a.jsonl"
    file.write_bytes(file.read_bytes().replace(b'"id":3', b'"id":4'))
    failure = made.failure()
    assert failure.cause == "input-digest" and str(failure) == "input-digest: a.jsonl has another content" and failure.result.documents == 0
    (made.inputs / "c.json").write_text("{}", encoding="utf-8")
    assert made.failure().failures == (
        ("input-digest", "the input files are a.jsonl, c.json, sub/b.json, and the Certificate lists a.jsonl, sub/b.json"),
        ("document-count", "the inputs hold 13 documents, and the Certificate says 12"),
    )
    for path in (file, made.inputs / "c.json", made.inputs / "sub/b.json"):
        path.write_text("", encoding="utf-8")
    assert [cause for cause, _ in made.failure().failures] == ["input-digest", "document-count"]


def test_a_changed_or_missing_schema_file_is_named(made: Made) -> None:
    (made.out / "schema.json").write_bytes(made.result.schema_bytes + b"\n")
    assert str(made.failure()) == "schema-digest: schema.json has another content"
    (made.out / "schema.json").unlink()
    assert made.failure().cause == "schema-digest" and "schema.json cannot be read" in str(made.failure())


def test_another_kernel_is_named(made: Made) -> None:
    made.edit(replace_digest)
    assert made.failure().cause == "kernel-digest" and kernel_stamp().digest in str(made.failure())


def test_another_number_of_documents_is_named(made: Made) -> None:
    made.edit(lambda held: (held.update(documents=13), cover([0, 12])(held)))
    assert str(made.failure()) == "document-count: the inputs hold 12 documents, and the Certificate says 13"


@pytest.mark.parametrize(("ranges", "message"), [
    ([[0, 4], [6, 11]], "no schema covers document 5"), ([[0, 9]], "no schema covers documents 10 to 11"), ([[2, 11]], "no schema covers documents 0 to 1"),
    ([], "no schema covers documents 0 to 11"), ([[0, 6], [5, 11]], "documents 5 to 6 covered twice"), ([[0, 11], [3, 3]], "document 3 covered twice"),
    ([[0, 12]], r"\[0, 12\] of schema.json is not a range of the 12 documents"), ([[0, 11], [5, 4]], r"\[5, 4\] of schema.json is not a range"),
])  # fmt: skip
def test_ranges_that_leave_out_or_repeat_a_document_are_named(made: Made, ranges: list[list[int]], message: str) -> None:
    made.edit(cover(*ranges))
    with pytest.raises(CertifyError, match=f"^covers: {message}") as caught:
        made.check()
    assert caught.value.cause == "covers"
    made.edit(cover([6, 11], [0, 5]))  # the order does not matter
    assert made.check().documents == 12


def test_several_schemas_and_a_combined_one_are_checked(made: Made) -> None:
    strict = json.dumps({"properties": {"id": {"maximum": 5}}}).encode()
    (made.out / "first.json").write_bytes(strict)

    def split(held: dict[str, Any]) -> None:
        held["schemas"][0]["covers"] = [[6, 11]]
        held["schemas"].append({"file": "first.json", "sha256": sha256(strict), "covers": [[0, 5]]})
        held["combined"] = {"file": "schema.json", "sha256": held["schemas"][0]["sha256"]}

    made.edit(split)
    assert (made.check().documents, made.check().schemas) == (12, 3)
    made.edit(lambda held: held["combined"].update(file="first.json", sha256=sha256(strict)))
    failure = made.failure()
    assert failure.cause == "rejected-document" and [(r.file, r.index) for r in failure.result.rejections] == [("first.json", i) for i in range(6, 12)]


@pytest.mark.parametrize(("change", "message"), [
    (lambda schema: schema.update(multipleOf=2), "multipleOf at /multipleOf"),
    (lambda schema: schema.update(minProperties=-1), "minProperties at /minProperties"),
    (lambda schema: schema.update({"$defs": {"a": {"$ref": "#/$defs/a"}}}), "unguarded cycle at /$defs/a"),
])  # fmt: skip
def test_a_schema_the_kernel_does_not_take_is_named(made: Made, change: Edit, message: str) -> None:
    made.edit_schema(change)
    assert made.failure().cause == "unsupported-schema" and message in str(made.failure())


def test_a_schema_that_is_no_json_or_has_a_pattern_without_a_verdict_is_unsupported(made: Made) -> None:
    made.edit_schema(lambda schema: schema["properties"]["tags"]["items"].update(pattern="("))
    assert made.failure().cause == "unsupported-schema" and made.failure().result.documents == 0
    # With two workers the CompileError comes back from a worker process: the cause is the same, not a broken pool.
    assert (made.failure(workers=2).cause, str(made.failure(workers=2))) == ("unsupported-schema", str(made.failure()))
    (made.out / "schema.json").write_text("{", encoding="utf-8")
    assert [cause for cause, _ in made.failure().failures] == ["schema-digest", "unsupported-schema"]


def test_several_failures_are_all_named_in_the_order_of_the_causes(made: Made) -> None:
    (made.inputs / "a.jsonl").write_text("1\n", encoding="utf-8")
    made.edit(lambda held: (replace_digest(held), cover([0, 1])(held)))
    (made.out / "schema.json").write_text('{"multipleOf": 1}', encoding="utf-8")
    assert [cause for cause, _ in made.failure().failures] == list(module.CAUSES[:6])


# --- 52.1 the cross-check ------------------------------------------------------------------------


def stub_validator(monkeypatch: pytest.MonkeyPatch, verdict: Callable[[Any], bool | None]) -> None:
    """A Validator whose verdict on a document is the one given, and its own where that is None."""

    class Stub(module.Validator):
        def is_valid(self, compiled: Any, instance: Any) -> bool:
            said = verdict(instance)
            return super().is_valid(compiled, instance) if said is None else said

    monkeypatch.setattr(module, "Validator", Stub)


def command_of(made: Made) -> list[str]:
    return ["certify", str(made.certificate), "--input", str(made.inputs), "--out", str(made.out), "--set", "workers=1", "--cross-check"]


def test_the_cross_check_with_a_validator_that_agrees(made: Made, capsys: pytest.CaptureFixture[str]) -> None:
    checked = made.check(cross_check=True)
    assert (checked.documents, checked.rejected, checked.verdict_differences, checked.differences) == (12, 0, 0, ())
    assert made.check().verdict_differences is None
    assert cli.main(command_of(made)) == 0 and "\nverdict differences: 0\n" in capsys.readouterr().out
    assert cli.main(command_of(made)[:-1]) == 0 and "verdict differences" not in capsys.readouterr().out


def test_a_validator_that_rejects_what_the_kernel_accepts(made: Made, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    """Every verdict of the Kernel is accept, and the check fails all the same."""
    stub_validator(monkeypatch, lambda document: False if document["id"] in (3, 9) else None)
    failed = made.failure(cross_check=True)
    assert (failed.result.rejected, failed.result.verdict_differences) == (0, 2)
    assert failed.result.differences == (
        module.Difference("schema.json", 3, "a.jsonl line 4", "accept", "reject"), module.Difference("schema.json", 9, "sub/b.json element 1", "accept", "reject"),
    )  # fmt: skip
    assert list(failed.failures) == [("verdict-difference", str(difference)) for difference in failed.result.differences]
    assert str(failed.result.differences[0]) == "document 3 (a.jsonl line 4), schema.json: the Kernel's verdict is accept and the Validator's is reject"
    assert made.check().verdict_differences is None
    assert cli.main(command_of(made)) == 4
    out, err = capsys.readouterr()
    assert out == "" and err.startswith("jsinfer: verdict-difference: document 3 ") and "document 9 " in err
    assert made.failure(cross_check=True, max_rejections=1).failures[1] == ("verdict-difference", "1 more differences are not listed")


def test_a_validator_that_accepts_what_the_kernel_rejects(made: Made, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    made.edit_schema(lambda held: held["properties"]["id"].update(maximum=10))
    assert [cause for cause, _ in made.failure(cross_check=True).failures] == ["rejected-document"]
    stub_validator(monkeypatch, lambda document: True)
    failed = made.failure(cross_check=True)
    assert (failed.result.rejected, failed.result.verdict_differences) == (1, 1)
    assert failed.result.differences == (module.Difference("schema.json", 11, "sub/b.json element 3", "reject", "accept"),)
    assert [cause for cause, _ in failed.failures] == ["rejected-document", "verdict-difference"]
    assert cli.main(command_of(made)) == 4 and "the Kernel's verdict is reject and the Validator's is accept" in capsys.readouterr().err


@pytest.mark.parametrize("change", [
    lambda held: held.update(format=2), lambda held: held.update(inputs={}), lambda held: held.pop("options"), lambda held: held.update(documents=0),
    lambda held: held.update(flagged=[12]), lambda held: held.update(flagged=[1, 1]), lambda held: held.update(schemas=[]), lambda held: held.pop("kernel"),
    lambda held: held["schemas"][0].update(file="../schema.json"), lambda held: held["schemas"][0].update(covers=[[0]]),
    lambda held: held.update(combined={"file": "schema.json"}),
])  # fmt: skip
def test_what_is_no_certificate_is_a_config_error(made: Made, change: Edit) -> None:
    made.edit(change)
    with pytest.raises(ConfigError, match="^the Certificate "):
        made.check()


def test_a_certificate_or_an_input_that_cannot_be_read_is_a_config_error(made: Made) -> None:
    for source, why in ((Path("absent.json"), "absent.json: cannot be read"), (b"{", "is not JSON"), (b"\xff", "is not JSON"), (b"[]", "is not a Cert")):
        with pytest.raises(ConfigError, match=why):
            certify(source, [made.inputs], made.out)
    with pytest.raises(ConfigError, match="does not exist"):
        certify(made.certificate, ["absent.json"], made.out)
    with pytest.raises(TypeError, match="as a path or as bytes"):
        certify(str(made.certificate), [made.inputs], made.out)  # type: ignore[arg-type]
    for given in ({"workers": 0}, {"max_rejections": 0}):
        with pytest.raises(ConfigError, match="not an integer|outside"):
            made.check(**given)


def test_an_unverified_kernel_is_reported_and_fails_nothing(made: Made, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    stamp = kernel_stamp()
    monkeypatch.setattr(module, "kernel_stamp", lambda: KernelStamp(stamp.version, "1" * 64, False))
    made.edit(lambda held: held["kernel"].update(source_sha256="1" * 64))  # the changed Kernel made the run too
    assert made.check().verified is False
    command = ["certify", str(made.certificate), "--input", str(made.inputs), "--out", str(made.out), "--set", "workers=1"]
    assert cli.main(command) == 0 and capsys.readouterr().err == "jsinfer: the Kernel in use is not the last verified build\n"
    made.edit(replace_digest)
    assert cli.main(command) == 4 and capsys.readouterr().err.endswith("jsinfer: the Kernel in use is not the last verified build\n")


# --- 28.3 the claim ------------------------------------------------------------------------------


def tighten(schema: dict[str, Any]) -> None:
    schema["properties"]["id"]["maximum"] = 8


def test_a_tightened_bound_rejects_the_right_documents_at_the_right_places(made: Made) -> None:
    made.edit_schema(tighten)
    failure = made.failure()
    assert failure.cause == "rejected-document" and [cause for cause, _ in failure.failures] == ["rejected-document"] * 3
    assert [(r.index, r.keyword, r.instance, r.origin) for r in failure.result.rejections] == [
        (index, "/properties/id/maximum", "/id", f"sub/b.json element {index - 8}") for index in (9, 10, 11)
    ]
    assert str(failure).splitlines()[0] == (
        "rejected-document: document 9 (sub/b.json element 1) is rejected by schema.json at /properties/id/maximum, for /id"
    )  # fmt: skip
    result = failure.result
    assert (result.documents, result.schemas, result.rejected) == (12, 1, 3) and result.seconds > 0 and result.documents_per_second > 0


def test_the_rejections_stop_at_the_limit_and_do_not_depend_on_the_workers(made: Made, monkeypatch: pytest.MonkeyPatch) -> None:
    made.edit_schema(lambda schema: schema["properties"]["id"].update(minimum=3, maximum=8))
    found = {workers: made.failure(workers=workers, max_rejections=4) for workers in (1, 4)}
    assert str(found[1]) == str(found[4]) and str(found[1]).splitlines()[-1] == "rejected-document: 2 more rejections are not listed"
    assert [r.index for r in found[1].result.rejections] == [0, 1, 2, 9] and found[1].result.rejections == found[4].result.rejections
    assert found[1].result.rejected == 6 and len(made.failure().result.rejections) == 6
    # Also when the documents are cut into many chunks.
    real = module.chunks
    monkeypatch.setattr(module, "chunks", lambda count, size: real(count, 1))
    assert str(made.failure(workers=4, max_rejections=4)) == str(found[1])


def test_a_flagged_document_is_not_checked_and_is_counted(tmp_path: Path, empty_bundle: Path) -> None:
    made = Made(tmp_path / "run", empty_bundle, flagged=[2, 9])
    assert json.loads(made.result.certificate)["flagged"] == [2, 9]
    assert (made.check().documents, made.check().flagged) == (10, 2)
    made.edit_schema(tighten)
    assert [r.index for r in made.failure().result.rejections] == [10, 11]


def test_the_deepest_documents_are_checked(tmp_path: Path, empty_bundle: Path) -> None:
    def nested(depth: int, wrap: Callable[[Any], Any]) -> Any:
        value: Any = 1
        for _ in range(depth):
            value = wrap(value)
        return value

    config = RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle)})
    for number, wrap in enumerate((lambda value: [value], lambda value: {"a": value, "b": 1})):
        documents = [nested(119, wrap), nested(119, wrap)]
        folder = tmp_path / str(number)
        folder.mkdir()
        result = jsinfer.infer(documents, config)
        (folder / "d.jsonl").write_bytes(documents_to_jsonl(documents))
        (folder / "schema.json").write_bytes(result.schema_bytes)
        for workers in (1, 2):
            assert certify(result.certificate, [folder / "d.jsonl"], folder, workers=workers).documents == 2


# --- 28.4 the command ----------------------------------------------------------------------------


def test_the_command_prints_what_was_checked(made: Made, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(module, "kernel_stamp", lambda: kernel_stamp()._replace(verified=True))
    command = ["certify", str(made.certificate), "--out", str(made.out), "--input", str(made.inputs)]
    assert cli.main([*command, "--set", "workers=2"]) == 0
    out, err = capsys.readouterr()
    lines = dict(line.split(": ") for line in out.splitlines())
    assert err == "" and list(lines) == ["documents checked", "flagged documents, not checked", "schemas checked", "runtime", "documents per second"]
    assert (lines["documents checked"], lines["flagged documents, not checked"], lines["schemas checked"]) == ("12", "0", "1")
    made.edit_schema(tighten)
    assert cli.main([*command, "--set", "workers=1", "--set", "certify.max_rejections=1"]) == 4
    out, err = capsys.readouterr()
    assert out == "" and err.startswith("jsinfer: rejected-document: document 9 ") and "2 more rejections are not listed" in err
    for flag, why in (("seed=1", "is not a setting of certify"), ("workers=0", "outside the accepted range"), ("workers", "is not of the form")):
        assert cli.main([*command, "--set", flag]) == 2 and why in capsys.readouterr().err
    assert cli.main(["certify", "absent", "--input", "a", "--out", "b"]) == 2 and "absent: cannot be read" in capsys.readouterr().err
    monkeypatch.setattr(module.adapter, "check_all", lambda *given: 1 / 0)
    assert cli.main([*command, "--set", "workers=1"]) == 1 and "Certify: ZeroDivisionError" in capsys.readouterr().err


def test_the_claim_is_about_the_documents_and_not_the_loaded_model(made: Made) -> None:
    """The file is checked as it is written: the Kernel's schema is that of the document, annotations aside."""
    written = json.loads((made.out / "schema.json").read_bytes())
    assert adapter.from_root(adapter.to_root(written)) == written and node_from_document(written).kw.keys() >= {"type", "properties"}
    assert os.listdir(made.out) and made.check().verified == kernel_stamp().verified
