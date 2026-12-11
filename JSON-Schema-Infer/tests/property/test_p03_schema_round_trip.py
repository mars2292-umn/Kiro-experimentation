"""Property 3: schema emit/load round trip (Requirements 2.4, 2.7, 2.8).

A Schema_Model is emitted and the emitted document is loaded. The loaded
model must be fully supported and equal to the original under the equality of
Requirement 2 criterion 7, and emitting it again must give the same bytes.

Two legs run here: generated Schema_Models in the supported keyword grammar,
and every schema the ``corpus_schemas`` fixture yields, loaded once and then
taken through the same check. The legs over models the Inferrer produces and
over each Schema_Version reuse ``assert_round_trip`` from their own tests.
"""

from __future__ import annotations

from typing import Any

from hypothesis import assume, given

from jsinfer.core.schema_model import SchemaModel
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from tests.conftest import corpus_schemas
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


# Feature: json-schema-inference, Property 3: Schema emit/load round trip
@given(model=schema_models())
def test_schema_emit_load_round_trip(model: SchemaModel) -> None:
    _corpus_leg()
    document: Any = EMITTER.layout(model)[0]
    assume(VALIDATOR.meta_errors(document, "2020-12") == [])  # the strategy writes a few values no schema may hold
    assert_round_trip(model)
