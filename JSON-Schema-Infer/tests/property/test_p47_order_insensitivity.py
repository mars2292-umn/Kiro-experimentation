"""Property 47: Order-insensitivity (Requirement 27.6).

Every sample size is above what a collection holds, so no Technique samples,
and change-point detection is off. The Schema_Models are compared and not the
Provenance_Records: a relaxation lists the indices of its documents.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import resources
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, run, run_collections, run_settings

UNSAMPLED = {name: 10**6 for name in resources.RESOURCES if name.startswith("sample.")}


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p47")) / "bundle", thresholds=full))


# Feature: json-schema-inference, Property 47: Order-insensitivity
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, data=st.data())
def test_the_schema_does_not_depend_on_the_order_of_the_documents(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], data: st.DataObject
) -> None:  # fmt: skip
    values = {**values, **UNSAMPLED, "model_bundle": bundle}
    order = data.draw(st.permutations(range(len(documents))), label="order")
    first, second = (run(given_, values, models).result for given_ in (documents, [documents[index] for index in order]))
    assert first.config.techniques["robust.change_point"] is False
    assert first.schema is not None and first.schema == second.schema
