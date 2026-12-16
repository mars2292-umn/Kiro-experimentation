"""Property 3: schema emit/load round trip (Requirements 2.4, 2.7, 2.8).

A Schema_Model is emitted and the emitted document is loaded. The loaded
model must be fully supported and equal to the original under the equality of
Requirement 2 criterion 7, and emitting it again must give the same bytes.

Three legs run here: generated Schema_Models in the supported keyword
grammar; the schema a whole run emits for a generated collection under
generated settings; and every schema the ``corpus_schemas`` fixture yields,
loaded once and then taken through the same check. The leg over each
Schema_Version waits for task 60.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, assume, given, settings
from hypothesis import strategies as st

from jsinfer.core.schema_model import SchemaModel
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from tests.conftest import corpus_schemas, write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, run, run_collections, run_settings
from tests.strategies import schema_models

VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)
EMITTER = SchemaEmitter()


def assert_round_trip(model: SchemaModel) -> None:
    """Emitting ``model`` and loading the result gives a fully supported model equal to it."""
    emitted = EMITTER.emit(model)
    loaded = LOADER.load(emitted)
    assert loaded.fully_supported and loaded.unsupported == [] and loaded.ignored == []
    # An emitted schema object names its draft; a boolean schema has nowhere to name one.
    assert loaded.dialect_assumed is (model.root.boolean is not None)
    assert loaded == model
    assert EMITTER.emit(loaded) == emitted


_CORPUS_CHECKED: list[str] = []


def _corpus_leg() -> None:
    """Each fully supported schema of the fixture, loaded once: the leg does not depend on the generated model."""
    if _CORPUS_CHECKED:
        return
    for name, schema, _, _ in corpus_schemas():
        model = LOADER.load(schema)
        if model.fully_supported:
            assert_round_trip(model)
            _CORPUS_CHECKED.append(name)
    assert _CORPUS_CHECKED


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p03")) / "bundle", thresholds=full))


def _inferred_leg(documents: list[Any], values: dict[str, Any], models: dict[str, Any], bundle: str) -> None:
    """The schema a run emits loads to a fully supported model equal to the run's."""
    result = run(documents, {**values, "model_bundle": bundle}, models).result
    assert result.schema is not None
    assert_round_trip(result.schema)
    assert EMITTER.emit(result.schema, inline_provenance=result.config.output.inline_provenance) == result.schema_bytes
    loaded = LOADER.load(json.loads(result.schema_bytes))  # from the bytes, as a reader of `schema.json` has them
    assert loaded.fully_supported and loaded == result.schema


# Feature: json-schema-inference, Property 3: Schema emit/load round trip
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(data=st.data())
def test_schema_emit_load_round_trip(bundle: str, data: st.DataObject) -> None:
    _corpus_leg()
    _inferred_leg(data.draw(run_collections(), label="documents"), data.draw(run_settings(), label="settings"), data.draw(MODELS, label="models"), bundle)
    model = data.draw(schema_models(), label="model")
    document: Any = EMITTER.layout(model)[0]
    assume(VALIDATOR.meta_errors(document, "2020-12") == [])  # the strategy writes a few values no schema may hold
    assert_round_trip(model)
