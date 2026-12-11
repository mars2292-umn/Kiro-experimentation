"""Property 6: loader accounting (Requirements 2.6, 2.10, 2.11).

Into a supported schema are injected, at random keyword positions,
unsupported constructs, keywords no draft defines, annotations and ``x-``
keywords; its ``$schema`` is a recognized URI, an unrecognized one, or
absent. The loader must record exactly the injected unsupported constructs
and exactly the injected unknown keywords, each with its keyword and JSON
Pointer; mark the model partially supported exactly when a construct is
unsupported; record an assumed dialect exactly when ``$schema`` is absent or
unrecognized; keep the annotations; and load the rest unchanged.
"""

from __future__ import annotations

from typing import Any

from hypothesis import assume, given

from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from tests.strategies import schemas_with_injections

VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)


# Feature: json-schema-inference, Property 6: Loader accounting
@given(case=schemas_with_injections())
def test_loader_accounting(case: tuple[Any, Any, list[tuple[str, str]], list[tuple[str, str]], bool]) -> None:
    injected, expected, unsupported, ignored, assumed = case
    assume(VALIDATOR.meta_errors(injected, "2020-12") == [])
    model = LOADER.load(injected)

    assert model.unsupported == unsupported
    assert model.ignored == ignored
    assert model.fully_supported is (unsupported == [])
    assert model.dialect_assumed is assumed
    # The remainder is loaded: the base schema with the retained annotations, and nothing that was left out.
    assert model == SchemaModel(node_from_document(expected), unsupported=unsupported)
    # What was loaded is a schema the emitter can write and the loader reads back as fully supported.
    again = LOADER.load(SchemaEmitter().emit(model))
    assert again.fully_supported and again.ignored == [] and again == SchemaModel(node_from_document(expected))
