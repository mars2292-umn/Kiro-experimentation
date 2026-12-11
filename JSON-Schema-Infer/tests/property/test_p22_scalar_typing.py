"""Property 22: Scalar typing (Requirements 13.1, 13.2, 13.3, 13.4).

The Observations of a scalar Path are generated as documents that are
arrays of scalars, and ``infer_scalar`` runs on them with every value
Technique on.

* ``type`` must list exactly the JSON types that occur, with ``integer``
  exactly when every number has a zero fractional part and never beside
  ``number``.
* ``x-latent-type`` must be the common Latent_Type a reference classifier
  written here gives the strings (regular expressions for the numbers and
  booleans, the Validator's Formats for the three time types), with a mix
  of integer and decimal strings reported as decimal, and absent when the
  strings have no common one.
* The Format candidates must be the Formats at least one string satisfies
  under the Validator; ``hostname`` among them exactly when a satisfying
  string has two or more labels, the last holding a letter (Requirement
  13.10).
"""

from __future__ import annotations

import re
from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest
from hypothesis import given

from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.inferrer import ValueInferrer, format_source
from tests.conftest import write_bundle
from tests.strategies import scalar_documents

VALIDATOR = Validator()
FORMATS = ["date-time", "date", "time", "duration", "email", "hostname", "ipv4", "ipv6", "uri", "uuid"]
NUMBER = r"-?(0|[1-9][0-9]*)"


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p22")) / "bundle"))


def reference_latent(text: str) -> str | None:
    if text in ("true", "false"):
        return "boolean"
    if re.fullmatch(NUMBER, text, re.ASCII):
        return "integer"
    if re.fullmatch(NUMBER + r"\.[0-9]+", text, re.ASCII):
        return "decimal"
    for name in ("date-time", "date", "time"):
        if VALIDATOR.is_valid(VALIDATOR.compile({"format": name}), text):
            return name
    return None


def reference_common(strings: list[str]) -> str | None:
    kinds = {reference_latent(text) for text in strings}
    if not kinds or None in kinds:
        return None
    if kinds <= {"integer", "decimal"}:
        return "decimal" if "decimal" in kinds else "integer"
    return kinds.pop() if len(kinds) == 1 else None


def reference_host(text: str) -> bool:
    """Two or more labels, the last holding a letter."""
    return re.fullmatch(r"(?s).*\.[^.]*[^\W\d_][^.]*\.*", text) is not None


# Feature: json-schema-inference, Property 22: Scalar typing
@given(scalar_documents())
def test_scalar_typing(bundle: ModelBundle, documents: list[list[Any]]) -> None:
    values = [value for document in documents for value in document]
    ctx = make_context(bundle=bundle)
    view = root_view(build_store(documents, 3), FlagSet()).elements()
    found = ValueInferrer().infer_scalar(view, ctx)
    document = node_to_document(found.node)
    if not values:
        assert document == {}
        return

    # The types.
    numbers = [value for value in values if isinstance(value, int | float) and not isinstance(value, bool)]
    expected = set()
    if any(value is None for value in values):
        expected.add("null")
    if any(isinstance(value, bool) for value in values):
        expected.add("boolean")
    if any(isinstance(value, str) for value in values):
        expected.add("string")
    if numbers:
        expected.add("integer" if all(Fraction(value).denominator == 1 for value in numbers) else "number")
    assert set(document["type"]) == expected and len(document["type"]) == len(expected)
    assert found.records["type"].technique == "baseline:type"

    # The Latent_Type.
    strings = [value for value in values if isinstance(value, str)]
    common = reference_common(strings)
    assert document.get("x-latent-type") == common and found.latent_type == common
    assert "string" in document["type"] or common is None

    # The Format candidates.
    satisfied = {name for name in FORMATS if any(VALIDATOR.is_valid(VALIDATOR.compile({"format": name}), text) for text in strings)}
    dotted = any(reference_host(text) and VALIDATOR.is_valid(VALIDATOR.compile({"format": "hostname"}), text) for text in strings)
    offered = {candidate.value for candidate in format_source(dict.fromkeys(strings, 1), ctx)}
    assert offered == satisfied - (set() if dotted else {"hostname"})
