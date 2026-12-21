"""The explanation file, inline provenance and ``explain`` (tasks 26.3 to 26.5)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core import provenance
from jsinfer.core.provenance import ProvenanceError, to_json
from jsinfer.core.schema_model import SchemaModel
from jsinfer.io.emit import SchemaEmitter, emit_schema
from jsinfer.io.explain import ExplainError, ExplanationFile, explain, load_explanation
from jsinfer.io.load import SchemaLoader, SchemaLoadError
from jsinfer.pipeline.infer import InferenceResult, ValueSource, run_pipeline
from tests.conftest import write_bundle
from tests.strategies import MDL_OFF

DOCUMENTS: list[Any] = [
    {"id": i, "n/a~": ["x", i], "kind": "ab"[i % 2], **({"street": "s", "zip": "z"} if i % 2 else {}), "rest": [None, 1.5, {"k": 1}][i % 3]} for i in range(40)
]


@pytest.fixture(scope="module")
def result(tmp_path_factory: pytest.TempPathFactory) -> InferenceResult:
    folder = Path(tmp_path_factory.mktemp("explain")) / "b"
    bundle = write_bundle(folder, thresholds={"cooccur.min_support": {"value": 2}, "cooccur.min_confidence": {"value": 0.5}})
    return run_pipeline(ValueSource(DOCUMENTS), RunConfiguration.resolve({"workers": 1, "model_bundle": str(bundle)}))


def records_of(result: InferenceResult) -> dict[str, Any]:
    return json.loads(result.explanation_bytes)["records"]


# --- 26.3 the explanation file -----------------------------------------------------------------------


def test_the_explanation_file_has_one_entry_per_constraint(result: InferenceResult) -> None:
    written = json.loads(result.explanation_bytes)
    assert list(written) == ["format", "records"] and written["format"] == 1 and result.schema is not None
    assert list(written["records"]) == sorted(result.pointers.values())
    assert {pointer: written["records"][pointer] for pointer in result.pointers.values()} == {
        pointer: to_json(result.schema.provenance[constraint]) for constraint, pointer in result.pointers.items()
    }
    assert load_explanation(result.explanation_bytes).to_bytes() == result.explanation_bytes


def test_numbers_are_written_as_they_were_loaded(result: InferenceResult) -> None:
    written = json.loads(result.explanation_bytes)
    record = written["records"]["/type"]
    record["confidence"], record["details"] = 1, {"a": 1.0, "b": 10**400, "c": 1e-7, "d": -0.0}
    text = json.dumps(written, indent=2, ensure_ascii=False) + "\n"
    assert load_explanation(text).to_bytes() == text.encode()


def test_a_model_without_its_records_is_not_explained(result: InferenceResult) -> None:
    assert result.schema is not None
    for provenance_held in ({}, dict(list(result.schema.provenance.items())[1:])):
        model = SchemaModel(result.schema.root, provenance=provenance_held)
        with pytest.raises(ProvenanceError):
            SchemaEmitter().explanation(model, SchemaEmitter().layout(model)[1])
        with pytest.raises(ProvenanceError):
            emit_schema(model, inline_provenance=True)


# --- 26.4 inline provenance ---------------------------------------------------------------------------


def schema_objects(document: Any, pointer: str = "") -> list[tuple[str, dict[str, Any]]]:
    """Every object of the document with an `x-provenance`, which is on schema objects only."""
    found = [(pointer, document)] if isinstance(document, dict) and "x-provenance" in document else []
    for key, member in document.items() if isinstance(document, dict) else enumerate(document) if isinstance(document, list) else ():
        if key != "x-provenance":
            found += schema_objects(member, f"{pointer}/{str(key).replace('~', '~0').replace('/', '~1')}")
    return found


def test_inline_records_are_those_of_the_explanation_file(result: InferenceResult) -> None:
    assert result.schema is not None
    document, pointers = SchemaEmitter().layout(result.schema, inline_provenance=True)
    assert pointers == dict(result.pointers) and emit_schema(result.schema) == result.schema_bytes
    held = {}
    for pointer, node in schema_objects(document):
        assert list(node)[-1] == "x-provenance" and list(node["x-provenance"]) == sorted(node["x-provenance"]) and node["x-provenance"]
        held.update({pointer + key: record for key, record in node["x-provenance"].items()})
    assert held == records_of(result) and any("n~1a~0" in pointer for pointer in held)
    assert {"/dependentRequired/street", "/required/0"} <= set(document["x-provenance"])
    # Loading keeps the annotation, equality leaves it out, and emitting the loaded schema gives the same bytes.
    written = emit_schema(result.schema, inline_provenance=True)
    loaded = SchemaLoader().load(written)
    assert loaded == result.schema and emit_schema(loaded) == written


# --- schemas of deep documents --------------------------------------------------------------------------


def test_a_schema_nested_deeper_than_a_document_may_be_is_loaded(empty_bundle: Path) -> None:
    value: Any = 1
    for _ in range(120):
        value = {"a": value}
    for inline in (False, True):
        config = RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle), "output.inline_provenance": inline, **MDL_OFF})
        deep = run_pipeline(ValueSource([value, value]), config)
        pointer = "/properties/a" * 120 + "/type"
        assert SchemaLoader().load(deep.schema_bytes) == deep.schema
        assert explain(deep.schema_bytes, deep.explanation_bytes, pointer).startswith("producer: baseline:type\nsupport.consistent: 2\n")
    with pytest.raises(SchemaLoadError, match="nesting deeper than 255 levels"):
        SchemaLoader().load(b'{"not":' * 256 + b"{}" + b"}" * 256)


# --- 26.5 explain -----------------------------------------------------------------------------------------


def test_every_field_of_the_record_is_shown(result: InferenceResult, tmp_path: Path) -> None:
    assert provenance.explain is explain
    for pointer, record in records_of(result).items():
        lines = explain(result.schema_bytes, result.explanation_bytes, pointer).splitlines()
        assert lines[0] == f"producer: {record['technique']}" and all(": " in line for line in lines)
        assert lines[1:4] == [f"support.{name}: {json.dumps(record['support'][name])}" for name in ("consistent", "total", "ratio")]
        assert lines[4] == f"confidence: {json.dumps(record['confidence'])}"
        names = [line.split(": ", 1)[0] for line in lines]
        assert len(set(names)) == len(names)
        for index, candidate in enumerate(record.get("resolution", {}).get("candidates", [])):
            assert f"resolution.candidates[{index}].outcome: {candidate['outcome']}" in lines
            if "score" in candidate:
                assert f"resolution.candidates[{index}].score: {json.dumps(candidate['score'])}" in lines
        for group in ("fallback", "resolution", "cutoff", "sample", "changes", "details"):
            assert any(name.startswith(group) for name in names) == (group in record)


def test_the_inputs_may_be_files_content_or_values(result: InferenceResult, tmp_path: Path) -> None:
    schema, explanation = tmp_path / "s.json", tmp_path / "e.json"
    schema.write_bytes(result.schema_bytes)
    explanation.write_bytes(result.explanation_bytes)
    text = explain(schema, explanation, "/type")
    for given in (
        (result.schema_bytes, result.explanation_bytes), (result.schema_bytes.decode(), result.explanation_bytes.decode()),
        (result.document, json.loads(result.explanation_bytes)), (schema, load_explanation(explanation)),
    ):  # fmt: skip
        assert explain(*given, "/type") == text


def test_sample_changes_and_odd_text_are_shown_on_one_line_each() -> None:
    record = {
        "technique": "values.bounds", "support": {"consistent": 1, "total": 2, "ratio": 0.5}, "confidence": 0.5, "sample": {"sampled": 2, "total": 9},
        "changes": [{"kind": "re\nplace", "before": {"a": [1.0]}, "removed": True, "documents": [3, 4], "monotonicity": "next-pass"}],
        "details": {"d": {"x": "é"}},
    }  # fmt: skip
    assert explain({"maximum": 1}, {"format": 1, "records": {"/maximum": record}}, "/maximum").splitlines()[5:] == [
        "sample.sampled: 2", "sample.total: 9", 'changes[0].kind: "re\\nplace"', 'changes[0].before: {"a":[1.0]}', "changes[0].removed: true",
        "changes[0].documents: [3,4]", "changes[0].monotonicity: next-pass", 'details.d: {"x":"é"}',
    ]  # fmt: skip


@pytest.mark.parametrize(
    ("schema", "explanation", "pointer", "check", "message"),
    [
        (Path("no-such.json"), "{", "x", "read", "the schema no-such.json: "),
        (b"{}", Path("no-such.json"), "x", "read", "the explanation file no-such.json: "),
        ("{", "{", "x", "parse", "the schema: Expecting property name"),
        ("no-such.json", b"{}", "x", "parse", "the schema: "),  # text is content, never a path
        ("[]", "{}", "x", "parse", "the schema: root: "),
        ('{"type": 5}', "{}", "x", "parse", "the schema: meta: "),
        ("{}", "{", "x", "parse", "the explanation file: "),
        ("{}", b"\xff", "x", "parse", "the explanation file: "),
        ("{}", '{"format": 2, "records": {}}', "x", "parse", "reads format 1"),
        ("{}", '{"records": {}}', "x", "parse", "members"),
        ("{}", '{"format": 1, "records": {"/type": {"confidence": NaN}}}', "x", "parse", "NaN"),
        ("{}", '{"format": 1, "records": {"/type": {"confidence": 1}}}', "x", "parse", "the record of '/type'"),
        ("{}", ExplanationFile({}), "x", "syntax", "the JSON Pointer 'x': "),
        ("{}", ExplanationFile({}), "/a~2", "syntax", "~ must be followed by 0 or 1"),
        ("{}", ExplanationFile({}), "/type", "resolve", "the root has no 'type'"),
        ('{"type": "null"}', ExplanationFile({}), "/type", "entry", "the explanation file: it has no record for '/type'"),
    ],
)  # fmt: skip
def test_each_check_names_the_input_and_the_cause(schema: Any, explanation: Any, pointer: str, check: str, message: str) -> None:
    with pytest.raises(ExplainError) as caught:
        explain(schema, explanation, pointer)
    assert caught.value.check == check and message in str(caught.value)


RICH = {
    "title": "t", "type": "object", "required": ["b", "a"], "dependentRequired": {"a": ["b"]}, "x-provenance": {"/type": {}},
    "properties": {"a": {"type": "string"}, "b": True}, "prefixItems": [{"minimum": 1}], "anyOf": [{"type": "object"}, {}], "if": {"type": "null"},
    "$defs": {"d": {"enum": [[1]]}}, "x-note": 1,
}  # fmt: skip


@pytest.mark.parametrize(
    ("pointer", "message"),
    [
        ("", "the root schema and not a Constraint; the Constraints there are: '/anyOf/0', '/anyOf/1', '/dependentRequired/a', '/prefixItems', '/properties'"),
        ("/properties/a", "'/properties/a/type'"), ("/$defs/d", "'/$defs/d/enum'"), ("/prefixItems/0", "'/prefixItems/0/minimum'"), ("/if", "'/if/type'"),
        ("/properties/b", "the Constraints there are: none"), ("/properties/b/type", "'/properties/b' is the boolean schema true"),
        ("/x-provenance", "inline provenance"), ("/x-provenance/~1type", "inline provenance"),
        ("/title", "'title', which is no Constraint"), ("/$defs", "'$defs', which is no Constraint"), ("/x-note", "'x-note', which is no Constraint"),
        ("/required", "the whole 'required', whose entries are the Constraints: '/required/0', '/required/1'"),
        ("/dependentRequired", "'/dependentRequired/a'"), ("/anyOf", "'/anyOf/0', '/anyOf/1'"),
        ("/dependentRequired/a/0", "a place inside the value of '/dependentRequired'"), ("/$defs/d/enum/0/0", "a place inside the value of '/$defs/d/enum'"),
        ("/required/2", "names nothing"), ("/required/00", "names nothing"), ("/type/0", "names nothing"),
        ("/properties/c", "has no entry 'c'"), ("/anyOf/2", "has no entry '2'"),
    ],
)  # fmt: skip
def test_a_pointer_that_names_no_constraint_says_what_it_names(pointer: str, message: str) -> None:
    with pytest.raises(ExplainError) as caught:
        explain(RICH, ExplanationFile({}), pointer)
    assert caught.value.check == "resolve" and message in caught.value.cause, caught.value.cause
