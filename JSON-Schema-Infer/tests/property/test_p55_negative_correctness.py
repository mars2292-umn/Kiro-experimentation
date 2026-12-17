"""Property 55: Negative correctness and mutation discipline (Requirements 32.2, 32.3, 32.4, 32.5, 32.9, 32.10).

A ground-truth schema is a schema of the supported keyword grammar to which
properties are added that give a random subset of the fourteen operators at
least one site each, sometimes several. With a seed and a site limit:

- each mutated schema differs from the ground truth, and putting back the
  schema object of its site gives the ground truth again;
- an operator has one mutated schema per site, or as many as the limit, at
  sites of its own in pointer order, the same ones in a second run;
- every Negative_Document is rejected by the ground truth when a Validator
  of its own is asked, carries the operator, the schema identifier and a
  selected site, is distinct among those of its mutated schema, and those
  are no more than the target;
- an operator is skipped exactly when it has no site, and is unproductive
  exactly when it has sites and no Negative_Document;
- a second run gives the same mutated schemas and the same documents.
"""

from __future__ import annotations

import copy
import json
from typing import Any

from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.config.resources import MUTATION_ATTEMPTS, MUTATION_SITE_LIMIT, MUTATION_TARGET, SYNTH_DOC_ATTEMPTS, SYNTH_MAX_NODES
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.mutations import OPERATOR_NAMES, at, negatives, operator
from tests.strategies import supported_schema_documents

_INTEGER, _STRING = {"type": "integer"}, {"type": "string"}

# For each operator, schemas that hold a site of it.
FRAGMENTS: dict[str, list[Any]] = {
    "remove-required-field": [{"type": "object", "required": ["r"], "properties": {"r": _INTEGER}}, {"type": "object", "required": ["r", "s"]}],
    "add-undeclared-property": [{"type": "object", "additionalProperties": False, "properties": {"k": _STRING}}, {"additionalProperties": False}],
    "change-type": [_STRING, _INTEGER, {"type": ["number", "null"]}, {"type": "array", "items": {"type": "boolean"}}],
    "enum-non-member": [{"enum": [1, "a"]}, {"const": "v"}, {"enum": [True], "const": True}, {"const": [1, {"a": None}]}],
    "violate-pattern": [{"type": "string", "pattern": "^[0-9]+$"}, {"pattern": "a", "not": {"const": "ab"}}],
    "violate-format": [{"type": "string", "format": "date"}, {"format": "ipv4"}, {"type": ["string", "null"], "format": "uuid"}],
    "violate-numeric-bound": [
        {"type": "integer", "minimum": 3}, {"type": "number", "maximum": 2.5}, {"type": "integer", "exclusiveMinimum": 0, "maximum": 9},
        {"exclusiveMaximum": 4}, {"type": "integer", "multipleOf": 5},
    ],
    "violate-length-bound": [{"type": "string", "minLength": 2}, {"type": "string", "maxLength": 3, "minLength": 0}, {"minLength": 1, "maxLength": 4}],
    "violate-count-bound": [
        {"type": "array", "maxItems": 2, "items": {"type": "boolean"}}, {"type": "array", "minItems": 1}, {"type": "object", "maxProperties": 1},
        {"type": "object", "minProperties": 2, "maxProperties": 3},
    ],
    "reorder-tuple-positions": [
        {"type": "array", "prefixItems": [_INTEGER, _STRING], "minItems": 2}, {"type": "array", "prefixItems": [_INTEGER, _INTEGER, {"type": "null"}], "minItems": 3},
    ],
    "pair-discriminator": [
        {"oneOf": [
            {"type": "object", "properties": {"t": {"const": "x"}, "p": _INTEGER}, "required": ["t", "p"]},
            {"type": "object", "properties": {"t": {"enum": ["y"]}, "q": _STRING}, "required": ["t", "q"]},
            {"type": "object", "properties": {"t": {"const": 3}}, "required": ["t"], "additionalProperties": False},
        ]},
        {"anyOf": [{"properties": {"t": {"const": 1}}, "required": ["t"]}, {"properties": {"t": {"const": 2}, "z": {"type": "null"}}, "required": ["t", "z"]}]},
    ],
    "break-co-occurrence": [
        {"type": "object", "properties": {"a": _INTEGER, "b": _INTEGER}, "dependentRequired": {"a": ["b"]}},
        {"type": "object", "dependentRequired": {"a": ["b", "c"], "b": ["c"]}, "required": ["a"]},
    ],
    "combine-exclusive-fields": [
        {"type": "object", "properties": {"a": _INTEGER, "b": _INTEGER}, "not": {"required": ["a", "b"]}},
        {"type": "object", "oneOf": [{"required": ["a"], "properties": {"b": False}}, {"required": ["b"], "properties": {"a": False}}, {"required": ["c", "d"]}]},
    ],
    "duplicate-element": [{"type": "array", "items": {"type": "boolean"}, "uniqueItems": True}, {"uniqueItems": True, "minItems": 2}],
}

RESOURCES = {MUTATION_TARGET: 2, MUTATION_ATTEMPTS: 4, SYNTH_DOC_ATTEMPTS: 8, SYNTH_MAX_NODES: 60}


def canonical(value: Any) -> str:
    return json.dumps(value, sort_keys=True)


def compiles(document: Any) -> bool:
    try:
        Validator().compile(document)
    except CompileError:
        return False
    return True


@st.composite
def ground_truths(draw: st.DrawFn) -> tuple[Any, list[str]]:
    """A schema document and the operators that were given a site in it."""
    base = draw(st.just({"type": "object"}) | supported_schema_documents(depth=2))
    truth: dict[str, Any] = copy.deepcopy(base) if isinstance(base, dict) else {"type": "object"}
    chosen = draw(st.lists(st.sampled_from(OPERATOR_NAMES), min_size=1, max_size=5, unique=True))
    properties = dict(truth.get("properties", {}))
    for name in chosen:
        for copy_number in range(draw(st.integers(1, 3))):
            properties[f"m{OPERATOR_NAMES.index(name)}_{copy_number}"] = copy.deepcopy(draw(st.sampled_from(FRAGMENTS[name])))
    truth["properties"] = properties
    added = [name for name in properties if name.startswith("m")]
    required = draw(st.lists(st.sampled_from(added), unique=True, max_size=3))
    if required:
        truth["required"] = [*truth.get("required", []), *(name for name in required if name not in truth.get("required", []))]
    return truth, chosen


def put_back(truth: Any, mutated: Any, pointer: str) -> Any:
    """The mutated document with the schema object at the pointer as the ground truth has it."""
    if pointer == "":
        return truth
    result = copy.deepcopy(mutated)
    parent, _, token = pointer.rpartition("/")
    holder = at(result, parent)
    holder[int(token) if isinstance(holder, list) else token.replace("~1", "/").replace("~0", "~")] = at(truth, pointer)
    return result


@given(ground_truths(), st.integers(0, 2**32), st.integers(1, 3), st.sampled_from(["s", "schemas/a.json"]))
def test_negative_correctness_and_mutation_discipline(case: tuple[Any, list[str]], seed: int, limit: int, schema_id: str) -> None:
    truth, chosen = case
    assume(compiles(truth))
    before = canonical(truth)
    resources = {**RESOURCES, MUTATION_SITE_LIMIT: limit}
    result = negatives(truth, schema_id, seed, resources)
    assert canonical(truth) == before

    # One operator at one site, and nothing else changed (32.2); one mutated schema per site, or the limit (32.9).
    assert [one.operator for one in result.mutated] == sorted((one.operator for one in result.mutated), key=OPERATOR_NAMES.index)
    for name in OPERATOR_NAMES:
        op = operator(name)
        sites = op.sites(truth)
        selected = [one.site for one in result.mutated if one.operator == name]
        assert name not in chosen or sites
        assert selected == sorted(selected) and len(set(selected)) == len(selected) and set(selected) <= set(sites)
        assert len(selected) == min(len(sites), limit)
        assert (name in [skip.operator for skip in result.skips]) == (not sites)
        produced = [negative for negative in result.negatives if negative.operator == name]
        assert (name in [entry.operator for entry in result.unproductive]) == (bool(sites) and not produced)
        assert {negative.site for negative in produced} <= set(selected)
    for one in result.mutated:
        assert one.schema_id == schema_id
        assert canonical(one.schema) != before
        assert canonical(put_back(truth, one.schema, operator(one.operator).owner(one.site))) == before

    # Every negative is rejected by the ground truth, format asserted, and labeled (32.3, 32.4, 32.5).
    validator = Validator()
    compiled = validator.compile(truth)
    by_schema: dict[tuple[str, str], list[str]] = {}
    for negative in result.negatives:
        assert not validator.is_valid(compiled, negative.document)
        assert negative.schema_id == schema_id and negative.operator in OPERATOR_NAMES
        by_schema.setdefault((negative.operator, negative.site), []).append(canonical(negative.document))
    for documents in by_schema.values():
        assert len(documents) <= RESOURCES[MUTATION_TARGET] and len(set(documents)) == len(documents)
    assert list(by_schema) == sorted(by_schema, key=lambda key: (OPERATOR_NAMES.index(key[0]), key[1]))
    assert all(entry.attempted <= limit * RESOURCES[MUTATION_ATTEMPTS] for entry in result.unproductive)

    # A second run is the same (32.10).
    again = negatives(truth, schema_id, seed, resources)
    assert canonical([vars(one) for one in again.mutated]) == canonical([vars(one) for one in result.mutated])
    assert canonical([vars(negative) for negative in again.negatives]) == canonical([vars(negative) for negative in result.negatives])
    assert again.skips == result.skips and again.unproductive == result.unproductive
