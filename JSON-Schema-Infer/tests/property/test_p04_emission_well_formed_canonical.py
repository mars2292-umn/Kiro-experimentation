"""Property 4: emitted schemas are well-formed and canonical (Requirements 2.1, 2.2, 2.3).

A Schema_Model in the supported keyword grammar is emitted. The output must
be a valid draft 2020-12 schema that names the draft in its root object and
nowhere else, with no keyword outside the draft's vocabularies that does not
start with ``x-``, and in the one canonical form: the same model built in any
order of its keywords and of the members of its set-like lists, with members
repeated, gives the same bytes.
"""

from __future__ import annotations

import json
from typing import Any

from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.core.jsonvalue import value_order
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.io.emit import KEYWORD_ORDER, SCHEMA_URI, TYPE_ORDER, VOCABULARY, SchemaEmitter
from jsinfer.io.validator import Validator
from tests.strategies import reordered, schema_object_pointers, supported_schema_documents

VALIDATOR = Validator()
EMITTER = SchemaEmitter()
_RANK = {keyword: rank for rank, keyword in enumerate(KEYWORD_ORDER)}


def _group(keyword: str) -> tuple[int, Any]:
    if keyword in _RANK:
        return (0, _RANK[keyword])
    if keyword == "$defs":
        return (2, 0)
    if keyword == "x-provenance":
        return (4, 0)
    return (3, keyword) if keyword.startswith("x-") else (1, keyword)


# Feature: json-schema-inference, Property 4: Emitted schemas are well-formed and canonical
@given(document=supported_schema_documents(), data=st.data())
def test_emitted_schemas_are_well_formed_and_canonical(document: Any, data: st.DataObject) -> None:
    assume(VALIDATOR.meta_errors(document, "2020-12") == [])  # the strategy writes a few patterns and bounds no schema may hold
    model = SchemaModel(node_from_document(document))
    emitted = EMITTER.emit(model)

    # Well-formed: UTF-8 JSON, a valid draft 2020-12 schema, the draft named in the root object only (2.1).
    text = emitted.decode("utf-8")
    written = json.loads(text)
    assert emitted.endswith(b"\n") and not emitted.endswith(b"\n\n")
    assert VALIDATOR.meta_errors(written, "2020-12") == []
    objects = schema_object_pointers(written)
    if isinstance(written, dict):
        assert next(iter(written)) == "$schema" and written["$schema"] == SCHEMA_URI
    assert ["$schema" in node for pointer, node in objects if pointer != ""].count(True) == 0

    # No keyword outside the draft's vocabularies without the `x-` prefix (2.2).
    for _, node in objects:
        assert all(keyword in VOCABULARY or keyword.startswith("x-") for keyword in node)

    # Canonical (2.3): keyword order, key order, set-like lists, integers.
    for _, node in objects:
        keywords = list(node)
        assert keywords == sorted(keywords, key=_group)
        for keyed in ("properties", "patternProperties", "$defs", "dependentRequired"):
            if isinstance(node.get(keyed), dict):
                assert list(node[keyed]) == sorted(node[keyed])
        if "required" in node:
            assert node["required"] == sorted(set(node["required"]))
        for needed in (node.get("dependentRequired") or {}).values():
            assert needed == sorted(set(needed))
        if isinstance(node.get("type"), list):
            assert len(node["type"]) != 1 and node["type"] == [name for name in TYPE_ORDER if name in node["type"]]
        if "enum" in node:
            keys = [value_order(member) for member in node["enum"]]
            assert keys == sorted(set(keys))
    assert '.0,' not in text.replace('".0,"', "") or all(not (isinstance(v, float) and v.is_integer()) for v in _numbers(written))

    # The form does not depend on the order the model was built in.
    for _ in range(2):
        other = reordered(document, data.draw)
        assert SchemaModel(node_from_document(other)) == model
        assert EMITTER.emit(SchemaModel(node_from_document(other))) == emitted
    # Emitting what was emitted changes nothing.
    assert EMITTER.emit(SchemaModel(node_from_document(written))) == emitted


def _numbers(value: Any) -> list[Any]:
    if isinstance(value, dict):
        return [number for member in value.values() for number in _numbers(member)]
    if isinstance(value, list):
        return [number for member in value for number in _numbers(member)]
    return [value] if isinstance(value, float) else []
