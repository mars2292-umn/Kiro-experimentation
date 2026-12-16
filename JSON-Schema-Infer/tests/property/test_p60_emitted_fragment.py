"""Property 60: Emitted schemas are in the Kernel_Fragment and Guarded (Requirements 2.13, 8.9).

Each whole run is made with inline provenance on and off. The adapter takes
both documents, and reading its result back gives the document, so no
keyword was passed over. In some runs a construct outside the Kernel_Fragment
is put into the model before the soundness stage; such a run fails there and
returns nothing.

Schemas with ``$defs`` come with task 46, and the clauses on Schema_Versions
and the combined schema wait for task 60.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.core.report import InferenceError
from jsinfer.core.schema_model import SchemaModel
from jsinfer.kernel import adapter
from jsinfer.kernel.certify import opaque_patterns
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, run, run_collections, run_settings

OUTSIDE: list[dict[str, Any]] = [
    {"multipleOf": 2}, {"unevaluatedProperties": False}, {"$ref": "#/$defs/nowhere"}, {"$anchor": "a"}, {"minLength": -1},
]  # fmt: skip
"""Constructs the Kernel does not take: keywords it has no meaning for, a reference to nothing, a malformed bound."""


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p60")) / "bundle", thresholds=full))


# Feature: json-schema-inference, Property 60: Emitted schemas are in the Kernel_Fragment and Guarded
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, outside=st.none() | st.sampled_from(OUTSIDE), data=st.data())
def test_every_emitted_schema_is_one_the_kernel_takes(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], outside: dict[str, Any] | None, data: st.DataObject
) -> None:  # fmt: skip
    if outside is not None:

        def change(model: SchemaModel) -> None:
            nodes = [node for _, node in model.nodes() if node.boolean is None]
            if not nodes:  # `true` has no keyword to add one beside
                model.root.boolean, nodes = None, [model.root]
            data.draw(st.sampled_from(nodes), label="node").kw.update(outside)

        with pytest.raises(InferenceError) as caught:
            run(documents, {**values, "model_bundle": bundle}, models, change=change)
        assert caught.value.stage == "Soundness" and isinstance(caught.value.__cause__, adapter.KernelUnsupported)
        assert caught.value.partial_report["status"]["state"] == "failed"
        return
    for inline in (False, True):
        result = run(documents, {**values, "model_bundle": bundle, "output.inline_provenance": inline}, models).result
        document = json.loads(result.schema_bytes)
        root = adapter.to_root(document)  # raises for a document outside the fragment or not Guarded
        read = adapter.from_root(root)
        if isinstance(document, dict):
            assert document.pop("$schema").endswith("2020-12/schema") and isinstance(read, dict)
            read.pop("$schema", None)
        assert read == document
        assert json.loads(result.certificate)["opaque_patterns"] == opaque_patterns(document)
