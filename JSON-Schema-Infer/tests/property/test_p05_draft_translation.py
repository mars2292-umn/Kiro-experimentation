"""Property 5: draft translation preserves verdicts (Requirements 2.5, 2.9, 34.5).

A schema of draft-04, draft-06, draft-07 or draft 2019-09 is loaded and
emitted as draft 2020-12. The Validator must give the emitted form the same
verdict on every instance as it gives the original under its declared draft,
with ``format`` asserted for both.

One difference between the drafts cannot be translated and is left out of
the comparison. Draft-04 defines ``integer`` by how a number is written, and
jsonschema-rs under draft-04 does not accept a float with a zero fraction
(``1.0``) as an integer; from draft-06 on such a number is an integer. No
draft 2020-12 keyword says "an integer, not written with a fraction", so for
a draft-04 schema the instances compared hold no float with a zero fraction.
``tests/unit/test_load.py`` records the difference.

Two legs run here: generated schemas that use every construct translation
rewrites or discards, with generated instances; and every schema the
``corpus_schemas`` fixture yields, with every test document it comes with.
"""

from __future__ import annotations

import json
from typing import Any

from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.io.emit import SCHEMA_URI, SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import CompileError, Validator
from tests.conftest import corpus_schemas
from tests.strategies import json_values, older_draft_schemas

VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)
EMITTER = SchemaEmitter()

_NAMES = st.sampled_from(["a", "b", "c", "d"])
_SCALARS = st.none() | st.booleans() | st.integers(-4, 4) | st.sampled_from([0.5, -1.5, 1.0, "a", "ab", "b1", "", "a@b.example", "1.2.3.4", "::1"])
shaped_values = st.recursive(_SCALARS, lambda inner: st.lists(inner, max_size=3) | st.dictionaries(_NAMES, inner, max_size=3), max_leaves=6)
"""Instances over the names and values the older-draft schemas talk about, so that both verdicts occur."""


def assert_same_verdicts(schema: Any, instances: list[Any]) -> None:
    """The emitted form of a loaded schema gives every instance the verdict the original gives under its draft."""
    model = LOADER.load(schema)
    if not model.fully_supported:
        return
    emitted = json.loads(EMITTER.emit(model))
    if isinstance(emitted, dict):
        assert emitted["$schema"] == SCHEMA_URI
    original, translated = VALIDATOR.compile(schema), VALIDATOR.compile(emitted)
    if original.draft == "draft-04":
        instances = [instance for instance in instances if not _holds_an_integral_float(instance)]
    for instance in instances:
        before, after = VALIDATOR.is_valid(original, instance), VALIDATOR.is_valid(translated, instance)
        assert before is after, (
            f"the verdict changed from {before} under {original.draft} to {after} after translation\n"
            f"schema:   {json.dumps(schema, sort_keys=True)}\nemitted:  {json.dumps(emitted, sort_keys=True)}\ninstance: {json.dumps(instance)}"
        )


def _holds_an_integral_float(value: Any) -> bool:
    if isinstance(value, float):
        return value.is_integer()
    if isinstance(value, dict):
        return any(_holds_an_integral_float(member) for member in value.values())
    return isinstance(value, list) and any(_holds_an_integral_float(member) for member in value)


_CORPUS_CHECKED: list[str] = []


def _corpus_leg() -> None:
    if _CORPUS_CHECKED:
        return
    for name, schema, positives, negatives in corpus_schemas():
        assert_same_verdicts(schema, [*positives, *negatives])
        _CORPUS_CHECKED.append(name)


# Feature: json-schema-inference, Property 5: Draft translation preserves verdicts
@given(case=older_draft_schemas(), shaped=st.lists(shaped_values, max_size=6), others=st.lists(json_values(max_leaves=4, max_depth=2), max_size=2))
def test_draft_translation_preserves_verdicts(case: tuple[str, dict[str, Any]], shaped: list[Any], others: list[Any]) -> None:
    _corpus_leg()
    draft, schema = case
    assume(VALIDATOR.meta_errors(schema, draft) == [])
    try:
        VALIDATOR.compile(schema)
    except CompileError:
        assume(False)  # no verdict to preserve
    assert_same_verdicts(schema, [*shaped, *others, None, 0, 1, 2.5, "a", [], {}, ["a", 1], {"a": 1, "b": "b"}])
