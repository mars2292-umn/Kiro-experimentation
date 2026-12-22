"""Property 16: Shared definitions are faithful (Requirements 8.2, 8.4, 8.5).

Whole runs on collections that hold one substructure at several Paths,
near-duplicates of it, and recursive trees of a drawn depth.

Every ``$ref`` of the emitted document names an entry of the document's own
``$defs``, and the Kernel adapter converts the document, so it is Guarded.

The document with every reference to an entry that does not reach itself
replaced by the entry gives the same verdicts as the emitted one: on each
observed document, and on documents one or two changes away from them.

The names are compared with a reference implementation of the naming rule
made here. It walks the observed documents along the emitted document and
counts, for each entry, the values that reach a reference to it by the last
object key on their way. An entry is named after the key with the highest
count, the smallest of several, ``def`` without one; of the entries that
want one name the one with the highest total keeps it and the others take
the suffixes 2, 3, ... in descending total. The order among entries of equal
total, which the rule takes from the serialized subschemas, is not read here.

Where the tree stands under a reference to an entry that reaches itself, a
document whose tree is deeper than every observed one, with the same node
shape, is accepted.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, event, given, settings
from hypothesis import strategies as st

from jsinfer.core.schema_model import definition_name
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from tests.conftest import write_bundle
from tests.pipeline_runs import VALID_THRESHOLDS, definition_references, reaches_itself, run
from tests.strategies import schema_object_pointers, shared_collections

DEFAULT_NAME = "def"
CHANGED = [None, 0, "zzz", {}, [], {"v": 1}, True]


@pytest.fixture(scope="module")
def bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[bool, str]:
    root = Path(tmp_path_factory.mktemp("p16"))
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return {True: str(write_bundle(root / "full", thresholds=full)), False: str(write_bundle(root / "empty"))}


def expanded(document: Any, kept: set[str]) -> Any:
    """The document with each reference to an entry outside ``kept`` replaced by the entry, and those entries gone."""
    defs = document.get("$defs", {})

    def inline(schema: Any) -> Any:
        if isinstance(schema, list):
            return [inline(member) for member in schema]
        if not isinstance(schema, dict):
            return schema
        name = definition_name(schema.get("$ref"))
        if name is not None and name not in kept:
            rest = {keyword: value for keyword, value in schema.items() if keyword != "$ref"}
            body = inline(defs[name])
            return {"allOf": [body, inline(rest)]} if rest else body
        return {keyword: inline(value) if keyword not in ("enum", "const", "required", "type") else value for keyword, value in schema.items()}

    made = {keyword: value for keyword, value in document.items() if keyword != "$defs"}
    made = inline(made)
    if kept:
        made["$defs"] = {name: inline(defs[name]) for name in defs if name in kept}
    return made


def changed(value: Any, data: st.DataObject) -> Any:
    """A copy of a document with the value at a drawn place replaced or removed."""
    value = copy.deepcopy(value)
    holder, here = None, value
    for _ in range(data.draw(st.integers(0, 4), label="steps down")):
        inside = sorted(here) if isinstance(here, dict) else list(range(len(here))) if isinstance(here, list) else []
        if not inside:
            break
        at = data.draw(st.sampled_from(inside), label="step")
        holder, here = (here, at), here[at]
    if holder is None:
        return data.draw(st.sampled_from(CHANGED), label="the document")
    if isinstance(holder[0], dict) and data.draw(st.booleans(), label="remove"):
        del holder[0][holder[1]]
    else:
        holder[0][holder[1]] = data.draw(st.sampled_from(CHANGED), label="value")
    return value


class Reached:
    """The values that reach a reference to each entry, counted by the last object key on their way."""

    def __init__(self, validator: Validator, document: Any) -> None:
        self.validator, self.defs, self.counts = validator, document.get("$defs", {}), {name: {} for name in document.get("$defs", {})}  # type: ignore[var-annotated]

    def accepts(self, branch: Any, value: Any) -> bool:
        whole = {"$defs": self.defs, **branch} if isinstance(branch, dict) else branch
        return self.validator.is_valid(self.validator.compile(whole), value)

    def visit(self, schema: Any, value: Any, key: str | None) -> None:
        if isinstance(schema, bool):
            return
        name = definition_name(schema.get("$ref"))
        if name is not None:
            self.counts[name][key] = self.counts[name].get(key, 0) + 1
            self.visit(self.defs[name], value, key)
        for branch in [*schema.get("anyOf", []), *schema.get("oneOf", [])]:  # Variants stand under either (5.5)
            if self.accepts(branch, value):
                self.visit(branch, value, key)
        if isinstance(value, dict):
            for member_key, member in value.items():
                matched = [pattern for pattern in schema.get("patternProperties", {}) if self.validator.matches_pattern(pattern, member_key)]
                if member_key in schema.get("properties", {}):
                    self.visit(schema["properties"][member_key], member, member_key)
                elif matched:  # a Map entry of a partitioned object: not an object-key step either
                    for pattern in matched:
                        self.visit(schema["patternProperties"][pattern], member, key)
                elif "additionalProperties" in schema:
                    self.visit(schema["additionalProperties"], member, key)  # the step into a Map's value is not an object-key step
        if isinstance(value, list):
            prefix = schema.get("prefixItems", [])
            for index, element in enumerate(value):
                if index < len(prefix):
                    self.visit(prefix[index], element, key)
                elif "items" in schema:
                    self.visit(schema["items"], element, key)


def check_names(counts: dict[str, dict[str | None, int]]) -> None:
    """The names of the entries follow the naming rule, given the counts of each."""
    wanted, total = {}, {}
    for name, by_key in counts.items():
        keyed = {key: count for key, count in by_key.items() if key is not None}
        wanted[name] = min(keyed, key=lambda key: (-keyed[key], key)) if keyed else DEFAULT_NAME
        total[name] = sum(by_key.values())
    for base in set(wanted.values()):
        sharing = sorted((name for name in counts if wanted[name] == base), key=lambda name: -total[name])
        suffixes = [name.removeprefix(base) for name in sharing]
        # The first keeps the name; the others carry ascending numbers from 2 on, in descending total.
        assert suffixes[0] == "" and base in counts, (base, sharing)
        numbers = [int(suffix) for suffix in suffixes[1:]]
        assert all(number >= 2 for number in numbers) and len(set(numbers)) == len(numbers), (base, sharing)  # noqa: PLR2004
        for (first, low), (second, high) in zip(zip(sharing[1:], numbers, strict=True), zip(sharing[2:], numbers[1:], strict=True), strict=True):
            assert low < high or total[first] == total[second], (base, sharing)
        # A number is passed over only where the suffixed name is another entry's.
        for number in range(2, max(numbers, default=1)):
            assert number in numbers or f"{base}{number}" in counts, (base, sharing)


# Feature: json-schema-inference, Property 16: Shared definitions are faithful
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(held=shared_collections(), full=st.booleans(), data=st.data())
def test_shared_definitions_are_faithful(bundles: dict[bool, str], held: tuple[list[Any], list[Any], int], full: bool, data: st.DataObject) -> None:
    documents, deeper, _ = held
    result = run(documents, {"model_bundle": bundles[full], "workers": 1}).result
    document = json.loads(result.schema_bytes)
    defs = document.get("$defs", {})
    event(f"{len(defs)} definitions")

    # Every reference names an entry of the document's own $defs, and the document is Guarded.
    for pointer, below in schema_object_pointers(document):
        if "$ref" in below:
            assert definition_name(below["$ref"]) in defs, pointer
    adapter.to_root(document)

    # Expanding the references to the entries that do not reach themselves changes no verdict.
    refers = definition_references(document)
    recursive = {name for name in refers if reaches_itself(name, refers)}
    validator = Validator()
    emitted, inlined = validator.compile(document), validator.compile(expanded(document, recursive))
    assert all(validator.is_valid(emitted, value) and validator.is_valid(inlined, value) for value in documents)
    for _ in range(4):
        other = changed(data.draw(st.sampled_from(documents), label="document"), data)
        assert validator.is_valid(emitted, other) == validator.is_valid(inlined, other), other

    # The names, against the counts made here.
    reached = Reached(validator, document)
    for value in documents:
        reached.visit(document, value, None)
    check_names(reached.counts)

    # A tree deeper than every observed one is accepted where the tree is a definition that reaches itself.
    tree = document.get("properties", {}).get("tree", {})
    if deeper and definition_name(tree.get("$ref")) in recursive:
        event("a recursive tree")
        assert all(validator.is_valid(emitted, value) for value in deeper)
