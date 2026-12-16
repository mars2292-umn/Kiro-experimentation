"""Property 42: Explanation file integrity (Requirements 26.5, 26.7, 26.8).

The keys of the explanation file are compared with the Constraints of the
emitted document, enumerated here by the design's table, and each key is
followed in the parsed document. Reading the file and writing it again gives
the same bytes, also for runs whose records hold relaxations.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.core.provenance import to_json
from jsinfer.core.schema_model import split_pointer
from jsinfer.io.explain import explain, load_explanation
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, constraint_places, run, run_collections, run_settings
from tests.property.test_p09_soundness_bookkeeping import tighten


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p42")) / "bundle", thresholds=full))


# Feature: json-schema-inference, Property 42: Explanation file integrity
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, tight=st.booleans(), data=st.data())
def test_the_explanation_file_names_each_constraint_once(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], tight: bool, data: st.DataObject
) -> None:  # fmt: skip
    result = run(documents, {**values, "model_bundle": bundle}, models, change=(lambda model: tighten(model.root, data)) if tight else None).result
    schema, written = json.loads(result.schema_bytes), json.loads(result.explanation_bytes)
    keys = list(written["records"])
    assert list(written) == ["format", "records"] and written["format"] == 1 and keys == sorted(constraint_places(schema))
    for key in keys:
        here: Any = schema
        for token in split_pointer(key):
            here = here[int(token)] if isinstance(here, list) else here[token]  # every key resolves in the document
    assert ["/x-provenance" in key for key in keys].count(True) == 0

    loaded = load_explanation(result.explanation_bytes)
    assert loaded.to_bytes() == result.explanation_bytes
    assert result.schema is not None
    assert {key: to_json(record) for key, record in loaded.records.items()} == {
        result.pointers[constraint]: to_json(record) for constraint, record in result.schema.provenance.items()
    }
    if keys:
        key = data.draw(st.sampled_from(keys), label="explained")
        assert explain(result.schema_bytes, loaded, key).startswith(f"producer: {written['records'][key]['technique']}\n")
