"""Whole runs on small files (tasks 25.6 and 46.6)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.schema_model import definition_name
from jsinfer.io.ingest import documents_to_jsonl
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.kernel.certify import certify
from jsinfer.pipeline.infer import Emission, run_pipeline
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
