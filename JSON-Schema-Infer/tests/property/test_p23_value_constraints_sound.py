"""Property 23: Value Constraints are sound (Requirements 13.6, 13.8, 14.1, 14.3, 14.7, 15.3, 16.6, 24.5).

The Observations of a scalar Path are generated as documents that are
arrays of scalars, the four value Techniques are switched on and off at
random, and ``infer_scalar`` runs. Every emitted ``format``, ``pattern``,
``enum`` or ``const`` and bound, each as a schema of its own and all of them
together, must accept every value of the Path under the Validator with
formats asserted. At most one of ``format`` and ``pattern`` is emitted, and
a disabled Technique emits nothing.

The clauses on induced Patterns, on ``propertyNames`` and
``patternProperties`` keys and on accepted corpus suggestions have no
producer yet; the tasks that add them extend this test.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from hypothesis import given

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.inferrer import ValueInferrer
from tests.conftest import write_bundle
from tests.strategies import scalar_documents, value_technique_states

VALIDATOR = Validator()
BOUNDS = ("minimum", "maximum", "minLength", "maxLength")
PRODUCED_BY = {
    "x-latent-type": "values.latent_type", "enum": "values.enum_estimation", "const": "values.enum_estimation",
    **dict.fromkeys(BOUNDS, "values.bounds"),
}  # fmt: skip


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p23")) / "bundle"))


# Feature: json-schema-inference, Property 23: Value Constraints are sound
@given(scalar_documents(), value_technique_states())
def test_value_constraints_are_sound(bundle: ModelBundle, documents: list[list[Any]], state: dict[str, bool]) -> None:
    values = [value for document in documents for value in document]
    ctx = make_context(RunConfiguration.resolve(state), bundle)
    view = root_view(build_store(documents, 3), FlagSet()).elements()
    found = ValueInferrer().infer_scalar(view, ctx)
    document = node_to_document(found.node)
    assert set(found.records) == set(document)  # every Constraint has its record

    whole = VALIDATOR.compile(document)
    for value in values:
        assert VALIDATOR.is_valid(whole, value), (document, value)
    for keyword, held in document.items():
        alone = VALIDATOR.compile({keyword: held})
        for value in values:
            assert VALIDATOR.is_valid(alone, value), (keyword, held, value)

    assert not ("format" in document and "pattern" in document)
    assert not ("enum" in document and "const" in document)
    for keyword, technique in PRODUCED_BY.items():
        if not state[f"techniques.{technique}"]:
            assert keyword not in document
    if not state["techniques.values.latent_type"] and not state["techniques.values.format"]:
        assert "format" not in document and "pattern" not in document
    if found.closed_enum:
        assert ("enum" in document or "const" in document) and not any(keyword in document for keyword in BOUNDS)
    if "format" in document:
        assert "minLength" not in document and "maxLength" not in document
