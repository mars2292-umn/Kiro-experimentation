"""A whole run on a small file (task 25.6)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from jsinfer.config.run_config import RunConfiguration
from jsinfer.io.validator import Validator
from jsinfer.pipeline.infer import Emission, run_pipeline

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
