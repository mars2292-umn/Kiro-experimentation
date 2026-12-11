"""Property 61: the Validator and the Kernel's checker agree (Requirements 29.3, 36.3, 38.4, 39.6).

A Guarded schema of the Kernel_Fragment is generated with values of three
kinds: built to fit the schema, arbitrary, and one step away from a value
built to fit. For each value the Validator, with ``format`` asserted, and the
Kernel's ``Check``, with the Validator as its oracles, must return the same
verdict, and a ``Reject`` must name a keyword the Validator reports.

Every generated ``pattern`` is decided by the pattern oracle, which is the
Validator, until the Kernel holds the reference matcher. The legs over
schemas the Inferrer emits and over corpus schemas use the same helper,
``tests.conformance.assert_verdicts_agree``, from their own tests.
"""

from __future__ import annotations

from typing import Any

from hypothesis import given, reject
from hypothesis import strategies as st

from jsinfer.core.schema_model import SchemaModel
from jsinfer.io.validator import CompileError, Validator
from tests.conformance import assert_verdicts_agree
from tests.strategies import json_values, kernel_models_with_values

VALIDATOR = Validator()


# Feature: json-schema-inference, Property 61: The Validator and the Kernel's checker agree
@given(case=kernel_models_with_values(), more=st.lists(json_values(max_leaves=4, max_depth=3), max_size=3))
def test_the_validator_and_the_kernels_checker_agree(case: tuple[SchemaModel, Any, Any, str], more: list[Any]) -> None:
    _, document, value, _ = case
    try:
        VALIDATOR.compile(document)
    except CompileError:
        reject()  # a `pattern` jsonschema-rs cannot compile has no verdict (29.10); there is nothing to compare
    checked = assert_verdicts_agree(document, [value, *more, None, 0, "", [], {}], VALIDATOR)
    assert checked, "a generated Guarded Kernel_Fragment schema was refused by the adapter"
