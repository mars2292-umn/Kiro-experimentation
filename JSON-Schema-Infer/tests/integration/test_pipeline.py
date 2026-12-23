"""Whole runs on small files (tasks 25.6 and 46.6)."""

from __future__ import annotations

import json
import random
from pathlib import Path
from typing import Any

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.schema_model import definition_name
from jsinfer.decide import relax
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.ingest import documents_to_jsonl
from jsinfer.io.load import load_schema
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.kernel.certify import certify
from jsinfer.pipeline.infer import Emission, run_pipeline
from tests.conftest import write_bundle
from tests.strategies import schema_object_pointers

DOCUMENTS: list[Any] = [
    {"id": i, "kind": "user", "name": f"n{i}", "address": {"street": f"s{i}", "zip": f"{i:05d}"}, "tags": ["a", "b", "c"][: i % 4]}
    if i % 3 else {"id": i, "kind": "event", "at": f"2025-02-{i % 28 + 1:02d}T10:00:00Z", "point": [i / 7, i / 3], "extra": [None, 1, {"x": i}][i % 2]}
    for i in range(50)
]  # fmt: skip


def test_a_run_on_a_small_file_accepts_every_document(tmp_path: Path, empty_bundle: Path) -> None:
    file = tmp_path / "documents.jsonl"
    file.write_text("".join(json.dumps(document) + "\n" for document in DOCUMENTS), encoding="utf-8")
    seen: list[Emission] = []
    # Every default but the Model_Bundle: the worker count is the machine's.
    result = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(empty_bundle)}), observers=(seen.append,))

    validator = Validator()
    compiled = validator.compile(result.document)
    assert all(validator.is_valid(compiled, document) for document in DOCUMENTS)
    assert not validator.is_valid(compiled, {"id": "not a number"})
    assert json.loads(result.schema_bytes) == result.document and sorted(result.pointers) == sorted(result.schema.provenance)
    assert result.report["status"] == {"state": "ok"} and result.report["outliers"]["items"] == []

    (emission,) = seen
    assert emission.document == result.document and emission.indices == tuple(range(50)) and emission.flagged == ()
    assert [emission.docs[index] for index in emission.indices] == DOCUMENTS


# --- a repeated address and a comment tree (task 46.6) ------------------------------------------------------------------


def _address(i: int) -> dict[str, Any]:
    return {"street": f"{i % 9 + 1} Main St", "city": ["Oslo", "Lima", "Pune"][i % 3], "zip": f"{10000 + i % 7}", "geo": {"lat": i % 5 * 1.5, "lon": i % 4 * 2.5}}


def _comment(depth: int) -> dict[str, Any]:
    return {"text": "t", "replies": [_comment(depth - 1) for _ in range(2)] if depth else []}


ORDERS: list[Any] = [{"id": i, "billing": _address(i), "shipping": _address(i + 11), "comments": [_comment(i % 4)]} for i in range(40)]


def test_a_repeated_address_and_a_comment_tree_are_two_definitions(tmp_path: Path, empty_bundle: Path) -> None:
    file = tmp_path / "orders.jsonl"
    file.write_bytes(documents_to_jsonl(ORDERS))
    result = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(empty_bundle), "workers": 1}))
    document = result.document
    assert sorted(document["$defs"]) == ["billing", "replies"]
    assert document["properties"]["billing"] == document["properties"]["shipping"] == {"$ref": "#/$defs/billing"}
    assert document["properties"]["comments"]["items"] == document["$defs"]["replies"]["properties"]["replies"]["items"] == {"$ref": "#/$defs/replies"}

    # Every document validates, and so does a tree deeper than any observed one; an address without its street does not.
    validator = Validator()
    compiled = validator.compile(document)
    assert all(validator.is_valid(compiled, order) for order in ORDERS)
    assert validator.is_valid(compiled, {**ORDERS[0], "comments": [_comment(7)]})
    assert not validator.is_valid(compiled, {**ORDERS[0], "shipping": {"city": "Oslo"}})

    # Every `$ref` names an entry of the document's own `$defs`, and each has one record with the instances of its own site.
    references = [(pointer, below["$ref"]) for pointer, below in schema_object_pointers(document) if "$ref" in below]
    assert len(references) == 4 and all(definition_name(reference) in document["$defs"] for _, reference in references)  # noqa: PLR2004
    records = json.loads(result.explanation_bytes)["records"]
    for site in ("/properties/billing/$ref", "/properties/shipping/$ref"):
        assert (records[site]["technique"], records[site]["support"]["total"], records[site]["resolution"]["selected"]) == ("structure.shared_defs", 40, "extracted")
    # A Constraint of the definition counts the instances of every site that refers to it.
    assert records["/$defs/billing/type"]["support"] == {"consistent": 80, "total": 80, "ratio": 1.0}
    assert records["/$defs/replies/type"]["support"]["total"] == sum(2 ** (i % 4 + 1) - 1 for i in range(40))
    assert sorted(records) == sorted(result.pointers.values())

    (entry,) = [entry for entry in result.report["decisions"] if entry["kind"] == "shared_definition" and entry["selected"] == "extracted"]
    assert (entry["details"]["definition"], entry["details"]["sites"]) == ("billing", ["/properties/billing", "/properties/shipping"])
    assert entry["details"]["site_paths"] == ["$.billing", "$.shipping"] and entry["path"] == "$.billing"
    assert not [entry for entry in result.report["decisions"] if entry["path"].startswith("$.shipping")]

    # The soundness stage converted the schema for the Kernel, which is Guarded, and the run's Certificate checks.
    adapter.to_root(document)
    assert result.report["status"] == {"state": "ok"}
    (tmp_path / "schema.json").write_bytes(result.schema_bytes)
    checked = certify(result.certificate, [file], tmp_path, workers=1)
    assert (checked.documents, checked.rejected, checked.schemas) == (40, 0, 1)


# --- Array_Patterns (task 55.4) -------------------------------------------------------------------------------------------

_DRAWN = random.Random(55)
READINGS: list[Any] = [
    {
        "row": [f"n{_DRAWN.randrange(100, 1000)}", *(_DRAWN.randrange(10) for _ in range(_DRAWN.randrange(1, 25)))],
        "pairs": [value for _ in range(_DRAWN.randrange(0, 9)) for value in (f"k{_DRAWN.randrange(100, 1000)}", _DRAWN.randrange(10))],
    }
    for _ in range(150)
]


def test_array_patterns_in_a_whole_run(tmp_path: Path, empty_bundle: Path, make_ctx: Any) -> None:
    file = tmp_path / "readings.jsonl"
    file.write_bytes(documents_to_jsonl(READINGS))
    result = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(empty_bundle), "workers": 1}))
    document = result.document
    plain = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(empty_bundle), "workers": 1, "techniques.structure.array_grammar": False})).document
    row, pairs = document["properties"]["row"], document["properties"]["pairs"]

    def below(schema: Any) -> Any:
        return document["$defs"][definition_name(schema["$ref"])] if "$ref" in schema else schema

    # A string and then integers: `prefixItems`, `items`, and `contains` since one integer is always there.
    assert [key for key in row if key in ("prefixItems", "items", "contains")] == ["prefixItems", "items", "contains"] and "x-array-pattern" not in row
    assert len(row["prefixItems"]) == 1 and below(row["prefixItems"][0])["type"] == "string" and below(row["items"])["type"] == "integer" and row["contains"] == {"type": "integer"}
    # Alternating pairs: the schema the Path has without the Technique, and the pattern as an annotation after its keywords.
    assert {key: value for key, value in pairs.items() if key != "x-array-pattern"} == plain["properties"]["pairs"] and "contains" not in pairs
    assert pairs["x-array-pattern"]["pattern"] == "(string integer)*" and list(pairs)[-1] == "x-array-pattern"
    assert "contains" not in plain["properties"]["row"] and len(plain["properties"]["row"]["prefixItems"]) > 1

    # Both passed the soundness check: no relaxation, every document valid, and the kind sequences are enforced on `row` only.
    assert result.report["status"] == {"state": "ok"} and result.report["outliers"]["items"] == []
    validator = Validator()
    compiled = validator.compile(document)
    assert all(validator.is_valid(compiled, reading) for reading in READINGS)
    assert not validator.is_valid(compiled, {**READINGS[0], "row": ["n100"]}) and not validator.is_valid(compiled, {**READINGS[0], "row": ["n100", "n101"]})
    assert validator.is_valid(compiled, {**READINGS[0], "row": ["n100", *range(10), *range(10)]})
    adapter.to_root(document)

    records = json.loads(result.explanation_bytes)["records"]
    for keyword in ("prefixItems", "items", "contains"):
        held = records[f"/properties/row/{keyword}"]
        assert (held["technique"], held["resolution"]["selected"], held["details"]["rejected"]["outcome"]) == ("structure.array_grammar", "grammar", "plain_array")
    assert records["/properties/pairs/x-array-pattern"]["technique"] == "structure.array_grammar" and sorted(records) == sorted(result.pointers.values())
    chosen = {entry["path"]: entry["selected"] for entry in result.report["decisions"] if entry["kind"] == "array_pattern"}
    assert chosen == {"$.row": "grammar", "$.pairs": "plain_array"}

    # The Schema_Loader returns the annotation unchanged, and the relaxation table can remove `contains`.
    again = load_schema(document)
    assert again.fully_supported and SchemaEmitter().layout(again)[0] == document
    holder = again.root.kw["properties"]["row"]
    group = relax.group_of("/properties/row", "contains", None, holder.nid, [(0, ["n100"])])
    last = relax.candidates(group, again, make_ctx(RunConfiguration.resolve({"workers": 1})))[-1]
    relaxed = SchemaEmitter().layout(last.root)[0]["properties"]["row"]
    assert last.kind == relax.REMOVE and relaxed == {key: value for key, value in row.items() if key != "contains"}



# --- keys, references and Functional_Dependencies (task 56.4) -----------------------------------------------------------

LEDGER: list[Any] = [
    {
        "id": i, "parent": i // 3, "country": ["NO", "PE", "IN"][i % 3], "currency": ["NOK", "PEN", "INR"][i % 3], "labels": [f"l{(i + j) % 7}" for j in range(i % 4)],
        "lines": [{"no": j + 1, "amount": (i * 3 + j) % 11} for j in range(i % 3 + 1)],
    }
    for i in range(80)
]  # fmt: skip


def test_keys_references_and_dependencies_in_a_whole_run(tmp_path: Path) -> None:
    file = tmp_path / "ledger.jsonl"
    file.write_bytes(documents_to_jsonl(LEDGER))
    cuts = {"keys.min_confidence": 0.9, "ind.min_confidence": 0.9, "fd.min_confidence": 0.9}
    bundle = write_bundle(tmp_path / "bundle", thresholds={name: {"value": value} for name, value in cuts.items()})
    result = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1}))
    document = result.document
    properties = document["properties"]

    def below(schema: Any) -> Any:
        return document["$defs"][definition_name(schema["$ref"])] if "$ref" in schema else schema

    # A key of the collection, a reference to it, and two fields that determine one another.
    assert properties["id"]["x-key"] == "collection" and properties["parent"]["x-references"] == "$.id" and "x-key" not in properties["parent"]
    assert {"determinant": "$.country", "dependent": "$.currency"} in document["x-functional-dependency"]
    assert {"determinant": "$.currency", "dependent": "$.country"} in document["x-functional-dependency"]
    # A List of scalars that no array repeats one of: `uniqueItems`. A key at a field of object elements: the annotation alone.
    assert properties["labels"]["uniqueItems"] is True and below(properties["labels"]["items"])["type"] == "string" and properties["labels"]["items"]["x-key"] == "array"
    lines = properties["lines"]
    assert lines["items"]["properties"]["no"]["x-key"] == "array" and "uniqueItems" not in lines

    # The soundness check relaxed nothing, the Kernel takes the schema, and the Certificate of the run checks.
    (counts,) = result.report["soundness"]
    assert (counts["relaxations"], counts["removals"], counts["failed_first_pass"]) == (0, 0, 0) and result.report["status"] == {"state": "ok"}
    validator = Validator()
    compiled = validator.compile(document)
    assert all(validator.is_valid(compiled, entry) for entry in LEDGER)
    assert not validator.is_valid(compiled, {**LEDGER[5], "labels": ["l1", "l1"]})  # `uniqueItems` asserts; the annotations do not
    assert validator.is_valid(compiled, {**LEDGER[5], "id": LEDGER[6]["id"]})
    adapter.to_root(document)
    (tmp_path / "schema.json").write_bytes(result.schema_bytes)
    checked = certify(result.certificate, [file], tmp_path, workers=1)
    assert (checked.documents, checked.rejected, checked.schemas) == (80, 0, 1)

    records = json.loads(result.explanation_bytes)["records"]
    assert sorted(records) == sorted(result.pointers.values())
    for pointer, technique, source in (
        ("/properties/id/x-key", "rules.keys", "keys.min_confidence"), ("/properties/labels/uniqueItems", "rules.keys", "keys.min_confidence"),
        ("/properties/parent/x-references", "rules.fd_ind", "ind.min_confidence"), ("/x-functional-dependency", "rules.fd_ind", "fd.min_confidence"),
    ):  # fmt: skip
        assert (records[pointer]["technique"], records[pointer]["cutoff"]) == (technique, {"source": source, "value": 0.9})
        assert records[pointer]["support"]["consistent"] == records[pointer]["support"]["total"] == 80

    # The Schema_Loader returns the annotations unchanged.
    again = load_schema(document)
    assert again.fully_supported and SchemaEmitter().layout(again)[0] == document

    # With the default Model_Bundle of the tests, which holds none of the three thresholds, the run writes none of them.
    plain = run_pipeline([file], RunConfiguration.resolve({"model_bundle": str(write_bundle(tmp_path / "plain")), "workers": 1}))
    assert not any(keyword in json.dumps(plain.document) for keyword in ('"x-key"', '"x-references"', '"x-functional-dependency"', '"uniqueItems"'))
    assert {"keys.min_confidence", "ind.min_confidence", "fd.min_confidence"} <= {entry["name"] for entry in plain.report["substitutions"]}
