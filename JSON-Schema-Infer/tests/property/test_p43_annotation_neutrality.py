"""Property 43: Annotation and report neutrality (Requirements 25.5, 26.6, 26.11).

The same run is made with inline provenance on and off. The two schemas
accept and reject the same documents: those of the collection, others, and
the collection's with one member or element changed. They load to equal
Schema_Models, differ in ``x-provenance`` alone, and each inline record is
the entry of the explanation file. Some runs have over-tight Constraints put
into the model, so that records quote subschemas.

The clause on disabling the nearest-schema lookup waits for task 50.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.io.emit import SchemaEmitter, emit_schema
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, constraint_places, run, run_collections, run_settings
from tests.property.test_p09_soundness_bookkeeping import tighten
from tests.strategies import json_values

LOADER = SchemaLoader()


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p43")) / "bundle", thresholds=full))


class Choices:
    """What ``tighten`` draws, drawn for the first run and given again for the second, where a node is the one at the same place."""

    def __init__(self, data: st.DataObject) -> None:
        self.data, self.drawn, self.runs, self.at, self.nodes = data, [], 0, 0, []  # type: ignore[var-annotated]

    def begin(self, model: Any) -> None:
        self.runs, self.at = self.runs + 1, 0
        self.nodes = [node for _, node in model.nodes()]

    def draw(self, strategy: Any, label: str | None = None) -> Any:
        if self.runs == 1:
            value = self.data.draw(strategy, label=label)
            self.drawn.append([node is value for node in self.nodes].index(True) if label == "node" else value)
            return value
        value = self.drawn[self.at]
        self.at += 1
        return self.nodes[value] if label == "node" else value


def altered(value: Any, data: st.DataObject) -> Any:
    """The value with one place in it replaced, added or left out."""
    other = data.draw(json_values(max_leaves=3, max_depth=1), label="other")
    if isinstance(value, dict) and value and data.draw(st.booleans(), label="inside"):
        out, key = dict(value), data.draw(st.sampled_from(sorted(value)), label="key")
        if data.draw(st.booleans(), label="leave out"):
            del out[key]
        else:
            out[key] = altered(value[key], data)
        return out
    if isinstance(value, dict):
        return {**value, "not observed": other}
    if isinstance(value, list) and value:
        at = data.draw(st.integers(0, len(value) - 1), label="position")
        return [*value[:at], altered(value[at], data), *value[at + 1 :]]
    return other


def strip(document: Any, pointer: str, records: dict[str, Any]) -> Any:
    """The schema document without its inline provenance, whose records are collected by absolute pointer."""
    if isinstance(document, list):
        return [strip(member, f"{pointer}/{index}", records) for index, member in enumerate(document)]
    if not isinstance(document, dict):
        return document
    out = {}
    for key, member in document.items():
        if key == "x-provenance" and not pointer.endswith(("/properties", "/$defs")):
            assert list(document)[-1] == key and member and list(member) == sorted(member)
            records.update({pointer + name: record for name, record in member.items()})
        elif key in ("enum", "const"):
            out[key] = member
        else:
            out[key] = strip(member, f"{pointer}/{key.replace('~', '~0').replace('/', '~1')}", records)
    return out


# Feature: json-schema-inference, Property 43: Annotation and report neutrality
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, tight=st.booleans(), others=st.lists(json_values(4, 2), max_size=3), data=st.data())
def test_inline_provenance_changes_no_verdict(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], tight: bool, others: list[Any], data: st.DataObject
) -> None:  # fmt: skip
    choices = Choices(data)

    def change(model: Any) -> None:
        """The same over-tight Constraints in both runs."""
        choices.begin(model)
        tighten(model.root, choices)  # type: ignore[arg-type]

    settings_of = {**values, "model_bundle": bundle}
    off = run(documents, {**settings_of, "output.inline_provenance": False}, models, change=change if tight else None).result
    on = run(documents, {**settings_of, "output.inline_provenance": True}, models, change=change if tight else None).result
    plain, inline = json.loads(off.schema_bytes), json.loads(on.schema_bytes)

    # Without the annotation the two are one document, and the records are those of the explanation file.
    records: dict[str, Any] = {}
    assert strip(inline, "", records) == plain and b"x-provenance" not in off.schema_bytes.replace(b'"x-provenance": {"', b"")
    assert on.explanation_bytes == off.explanation_bytes and records == json.loads(on.explanation_bytes)["records"]
    assert sorted(on.pointers.values()) == sorted(off.pointers.values()) == sorted(constraint_places(plain))
    assert on.document == inline and SchemaEmitter().dumps(on.document) == on.schema_bytes

    # Equal models, from either file.
    loaded = LOADER.load(on.schema_bytes)
    assert loaded == LOADER.load(off.schema_bytes) == off.schema == on.schema and loaded.fully_supported
    assert emit_schema(loaded) == on.schema_bytes

    # The same verdicts.
    validator = Validator()
    with_records, without = validator.compile(inline), validator.compile(plain)
    asked = [*documents, *others, *(altered(value, data) for value in documents[:4])]
    assert [validator.is_valid(with_records, value) for value in asked] == [validator.is_valid(without, value) for value in asked]
