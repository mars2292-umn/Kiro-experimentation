"""The Mutation_Operators and the Negative_Documents (task 36, Requirement 32)."""

from __future__ import annotations

import copy
import json
from collections.abc import Iterator
from typing import Any

import pytest

from jsinfer.config.resources import MUTATION_ATTEMPTS, MUTATION_SITE_LIMIT, MUTATION_TARGET
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.mutations import (
    OPERATOR_NAMES, OPERATORS, Mutated, Negative, Skip, Unproductive, at, generation_id, mutated_schemas, negatives, operator, schema_objects,
    select_sites,
)  # fmt: skip
from jsinfer.learn.synth import NO_DOCUMENT, Exclusion, SchemaExcluded

TAGGED = [
    {"properties": {"kind": {"const": "a"}, "x": {"type": "integer"}}, "required": ["kind", "x"]},
    {"properties": {"kind": {"enum": ["b"]}, "y": {"type": "string"}}, "required": ["kind", "y"]},
]
GROUPS = [{"required": ["a"], "properties": {"b": False}}, {"required": ["b", "c"]}]

# One schema per operator, with the sites the operator has in it.
SITES: dict[str, tuple[Any, list[str]]] = {
    "remove-required-field": ({"required": ["b", "a"], "properties": {"a": {"required": ["c"]}}}, ["/properties/a/required/0", "/required/0", "/required/1"]),
    "add-undeclared-property": ({"additionalProperties": False, "items": {"additionalProperties": False}, "contains": {"additionalProperties": {}}}, ["", "/items"]),
    "change-type": ({"type": "object", "properties": {"type": {"type": ["string", "null"]}}}, ["/properties/type/type", "/type"]),
    "enum-non-member": ({"enum": [1, 2], "items": {"const": "a"}, "$defs": {"d": {"enum": ["x"], "const": "x"}}}, ["/$defs/d/const", "/$defs/d/enum", "/enum", "/items/const"]),
    "violate-pattern": ({"pattern": "^a", "patternProperties": {"^b": {"pattern": "c"}}}, ["/pattern", "/patternProperties/^b/pattern"]),
    "violate-format": ({"format": "date", "anyOf": [{"format": "email"}, True]}, ["/anyOf/0/format", "/format"]),
    "violate-numeric-bound": (
        {"minimum": 0, "maximum": 9, "exclusiveMinimum": -1, "exclusiveMaximum": 10, "multipleOf": 3, "minLength": 1},
        ["/exclusiveMaximum", "/exclusiveMinimum", "/maximum", "/minimum", "/multipleOf"],
    ),
    "violate-length-bound": ({"minLength": 1, "maxLength": 0, "minItems": 4}, ["/maxLength", "/minLength"]),
    "violate-count-bound": ({"minItems": 1, "maxItems": 2, "minProperties": 3, "maxProperties": 4, "maxLength": 5}, ["/maxItems", "/maxProperties", "/minItems", "/minProperties"]),
    "reorder-tuple-positions": ({"prefixItems": [{"type": "integer"}, {"type": "string"}], "items": {"prefixItems": [True, False, True]}}, ["/items/prefixItems", "/prefixItems"]),
    "pair-discriminator": ({"oneOf": TAGGED, "properties": {"p": {"anyOf": TAGGED}}}, ["/oneOf", "/properties/p/anyOf"]),
    "break-co-occurrence": ({"dependentRequired": {"b": ["c"], "a": ["b", "c"], "e": []}}, ["/dependentRequired/a", "/dependentRequired/b"]),
    "combine-exclusive-fields": ({"not": {"required": ["a", "b"]}, "properties": {"p": {"oneOf": GROUPS}}}, ["/not", "/properties/p/oneOf"]),
    "duplicate-element": ({"uniqueItems": True, "items": {"uniqueItems": True}, "contains": {"uniqueItems": False}}, ["/items/uniqueItems", "/uniqueItems"]),
}


def canonical(value: Any) -> str:
    """Text that is equal for equal JSON documents only: ``1`` and ``true`` differ in it."""
    return json.dumps(value, sort_keys=True)


def restored(schema: Any, mutated: Any, pointer: str) -> Any:
    """The mutated document with the schema object at ``pointer`` put back as it was."""
    if pointer == "":
        return copy.deepcopy(schema)
    result = copy.deepcopy(mutated)
    parent, _, token = pointer.rpartition("/")
    holder = at(result, parent)
    holder[int(token) if isinstance(holder, list) else token.replace("~1", "/").replace("~0", "~")] = copy.deepcopy(at(schema, pointer))
    return result


# ---------------------------------------------------------------------------
# 36.1 The registry and the sites
# ---------------------------------------------------------------------------


def test_the_registry_holds_fourteen_operators_with_distinct_names() -> None:
    assert len(OPERATORS) == 14 and len(set(OPERATOR_NAMES)) == 14
    assert sorted(SITES) == sorted(OPERATOR_NAMES)
    assert operator("change-type") is OPERATORS[2]
    with pytest.raises(KeyError, match="not a Mutation_Operator"):
        operator("change-kind")


@pytest.mark.parametrize("name", OPERATOR_NAMES)
def test_an_operator_finds_its_sites_in_code_point_order(name: str) -> None:
    schema, sites = SITES[name]
    assert operator(name).sites(schema) == sites == sorted(sites)
    assert operator(name).sites(True) == [] and operator(name).sites({}) == []


@pytest.mark.parametrize("name", OPERATOR_NAMES)
def test_a_schema_of_another_operator_has_no_site(name: str) -> None:
    other = {"title": "t", "default": SITES[name][0], "examples": [SITES[name][0]], "enum": [None]}
    assert operator(name).sites(other) == []  # a schema that is only a value is not looked into


@pytest.mark.parametrize("name", OPERATOR_NAMES)
def test_nothing_below_a_not_or_an_if_is_a_site(name: str) -> None:
    schema = SITES[name][0]
    assert operator(name).sites({"not": {"items": schema}, "if": {"items": schema}}) == []
    assert operator(name).sites({"then": schema, "else": schema}) == [f"/else{site}" for site in SITES[name][1]] + [f"/then{site}" for site in SITES[name][1]]


@pytest.mark.parametrize(("name", "keyword"), [("violate-length-bound", "minLength"), ("violate-count-bound", "minItems"), ("violate-count-bound", "minProperties")])
def test_a_lower_bound_of_zero_is_not_a_site(name: str, keyword: str) -> None:
    assert operator(name).sites({keyword: 0}) == [] and operator(name).sites({keyword: 0.0}) == []
    assert operator(name).sites({keyword: 1}) == [f"/{keyword}"]
    assert operator(name).sites({"max" + keyword[3:]: 0}) == ["/max" + keyword[3:]]


def test_what_has_no_violation_form_is_not_a_site() -> None:
    assert operator("change-type").sites({"type": ["null", "boolean", "number", "string", "array", "object"]}) == []
    assert operator("change-type").sites({"type": "float"}) == []
    assert operator("enum-non-member").sites({"enum": [None], "items": {"enum": [True, False, None]}, "contains": {"const": None}}) == []
    assert operator("enum-non-member").sites({"enum": []}) == []
    assert operator("violate-numeric-bound").sites({"minimum": True, "exclusiveMaximum": True, "maximum": "3", "multipleOf": 0}) == []
    assert operator("remove-required-field").sites({"required": "a"}) == []
    assert operator("break-co-occurrence").sites({"dependentRequired": {"a": "b"}}) == []


def test_a_tuple_of_equal_positions_is_not_a_site() -> None:
    assert operator("reorder-tuple-positions").sites({"prefixItems": [{"type": "integer"}, {"type": "integer"}, {"type": "integer"}]}) == []
    assert operator("reorder-tuple-positions").sites({"prefixItems": [{"const": 1}, {"const": 1.0}]}) == []
    assert operator("reorder-tuple-positions").sites({"prefixItems": [{"type": "integer"}]}) == []
    assert operator("reorder-tuple-positions").sites({"prefixItems": [{"const": 1}, {"const": True}]}) == ["/prefixItems"]


def test_a_union_whose_branches_share_a_discriminator_value_is_not_a_site() -> None:
    shared = [TAGGED[0], {"properties": {"kind": {"enum": ["a"]}}}]
    assert operator("pair-discriminator").sites({"oneOf": shared}) == []
    assert operator("pair-discriminator").sites({"oneOf": [TAGGED[0]]}) == []
    assert operator("pair-discriminator").sites({"oneOf": [TAGGED[0], {"$ref": "#/$defs/b"}], "$defs": {"b": TAGGED[1]}}) == []
    assert operator("pair-discriminator").sites({"oneOf": [TAGGED[0], {"properties": {"kind": {"enum": ["b", "c"]}}}]}) == []


def test_an_exclusion_rule_is_a_not_over_two_fields_or_a_one_of_across_groups() -> None:
    find = operator("combine-exclusive-fields").sites
    assert find({"not": {"required": ["a"]}}) == [] and find({"not": {"required": ["a", "b"], "type": "object"}}) == []
    assert find({"oneOf": [{"required": ["a"]}, {"required": ["a"]}]}) == []  # one group twice
    assert find({"oneOf": [{"required": ["a"]}, {"required": ["b"], "properties": {"a": {"type": "null"}}}]}) == []
    assert find({"oneOf": [{"required": ["a"]}, {"required": ["b"], "minProperties": 1}]}) == [] and find({"oneOf": [{"required": ["a"], "type": "string"}, {"required": ["b"]}]}) == []
    # A branch may name the type `object`, as the branches the Inferrer emits do (11.5).
    assert find({"oneOf": [{"type": "object", "required": ["a"], "properties": {"b": False}}, {"type": ["object"], "required": ["b"], "properties": {"a": False}}]}) == ["/oneOf"]
    assert find({"oneOf": [{"required": ["a"]}, {"required": ["b"]}, {"required": ["c"], "properties": {"a": False, "b": False}}]}) == ["/oneOf"]


def test_the_sites_past_the_limit_are_a_seeded_subset_of_exactly_the_limit() -> None:
    schema = {"properties": {f"p{number}": {"type": "string"} for number in range(9)}}
    op = operator("change-type")
    every = op.sites(schema)
    assert select_sites(op, schema, "s", 3, 9) == every and select_sites(op, schema, "s", 3, 20) == every
    chosen = select_sites(op, schema, "s", 3, 4)
    assert len(chosen) == 4 and chosen == sorted(chosen) and set(chosen) < set(every)
    assert select_sites(op, schema, "s", 3, 4) == chosen
    others = {tuple(select_sites(op, schema, schema_id, seed, 4)) for schema_id in ("s", "t") for seed in range(6)}
    assert len(others) > 6  # the subset follows the seed and the schema identifier
    # Each operator has a stream of its own: two with sites in the same nine objects do not always choose the same objects.
    both = {"properties": {f"p{number}": {"type": "string", "maxLength": number} for number in range(9)}}
    picks = [[[site.split("/")[2] for site in select_sites(operator(name), both, "s", seed, 4)] for seed in range(6)] for name in ("change-type", "violate-length-bound")]
    assert picks[0] != picks[1]


def test_the_schema_objects_are_listed_in_code_point_order_of_their_pointers() -> None:
    schema = {"properties": {"b": {}, "a": {"items": {}}}, "allOf": [{}, True, {}], "$defs": {"é": {}, "Z": {}}, "items": [{}], "const": {"properties": {"x": {}}}}
    assert [pointer for pointer, _ in schema_objects(schema)] == ["", "/$defs/Z", "/$defs/é", "/allOf/0", "/allOf/2", "/items/0", "/properties/a", "/properties/a/items", "/properties/b"]


def test_an_operator_with_no_site_is_skipped_and_recorded() -> None:
    mutated, skips = mutated_schemas({"type": "string", "maxLength": 3}, "s", 0)
    assert [(one.operator, one.site) for one in mutated] == [("change-type", "/type"), ("violate-length-bound", "/maxLength")]
    assert skips == [Skip("s", name) for name in OPERATOR_NAMES if name not in ("change-type", "violate-length-bound")]
    assert mutated_schemas(True, "t", 0) == ([], [Skip("t", name) for name in OPERATOR_NAMES])


def test_the_site_limit_bounds_the_mutated_schemas_of_each_operator() -> None:
    schema = {"properties": {f"p{number}": {"type": "string", "maxLength": number} for number in range(5)}}
    mutated, _ = mutated_schemas(schema, "s", 1, {MUTATION_SITE_LIMIT: 2})
    assert [one.operator for one in mutated] == ["change-type"] * 2 + ["violate-length-bound"] * 2
    assert len(mutated_schemas(schema, "s", 1)[0]) == 10


# ---------------------------------------------------------------------------
# 36.2 and 36.3 The violation forms
# ---------------------------------------------------------------------------

BASE = {"title": "t", "type": "object", "properties": {"a": {"type": "integer"}, "k": {}}}

FORMS: list[tuple[str, Any, str, Any]] = [
    ("remove-required-field", {**BASE, "required": ["a", "b"]}, "/required/0", {**BASE, "required": ["b"], "properties": {"a": False, "k": {}}}),
    ("remove-required-field", {"title": "t", "required": ["a"]}, "/required/0", {"title": "t", "properties": {"a": False}}),
    ("add-undeclared-property", {**BASE, "additionalProperties": False}, "", {**BASE, "additionalProperties": False, "properties": {**BASE["properties"], "undeclared": True}, "required": ["undeclared"]}),
    (
        "add-undeclared-property",
        {"additionalProperties": False, "properties": {"undeclared": {}}, "patternProperties": {"_1$": {}}, "required": ["a"]},
        "",
        {"additionalProperties": False, "properties": {"undeclared": {}, "undeclared_2": True}, "patternProperties": {"_1$": {}}, "required": ["a", "undeclared_2"]},
    ),
    ("change-type", {"type": "string", "maxLength": 3}, "/type", {"type": ["null", "boolean", "integer", "number", "array", "object"], "maxLength": 3}),
    ("change-type", {"type": ["integer", "null"]}, "/type", {"type": ["boolean", "string", "array", "object"]}),
    ("change-type", {"type": ["null", "boolean", "number", "array", "object"]}, "/type", {"type": "string"}),
    ("enum-non-member", {"enum": ["a", "ax", 3], "title": "t"}, "/enum", {"const": "axx", "title": "t"}),
    ("enum-non-member", {"enum": [None, 2.5, 7]}, "/enum", {"const": 8}),
    ("enum-non-member", {"const": True}, "/const", {"const": False}),
    ("enum-non-member", {"const": [1]}, "/const", {"const": [1, None]}),
    ("enum-non-member", {"const": {"x": 1}}, "/const", {"const": {"x": None}}),
    ("enum-non-member", {"enum": [1, 2], "const": 1}, "/enum", {"const": 1, "enum": [3]}),
    ("enum-non-member", {"enum": [1, 2], "const": 1}, "/const", {"enum": [1, 2], "const": 2}),
    ("violate-pattern", {"type": "string", "pattern": "^a"}, "/pattern", {"type": "string", "not": {"pattern": "^a"}}),
    ("violate-pattern", {"pattern": "^a", "not": {"const": "ab"}}, "/pattern", {"not": {"const": "ab"}, "allOf": [{"not": {"pattern": "^a"}}]}),
    ("violate-format", {"format": "date", "maxLength": 20}, "/format", {"maxLength": 20, "type": "string", "not": {"format": "date"}}),
    ("violate-format", {"type": ["string", "null"], "format": "date", "allOf": [True]}, "/format", {"type": ["string", "null"], "allOf": [True, {"type": "string", "not": {"format": "date"}}]}),
    ("violate-numeric-bound", {"type": "number", "maximum": 5}, "/maximum", {"type": "number", "exclusiveMinimum": 5}),
    ("violate-numeric-bound", {"minimum": 5, "maximum": 9}, "/minimum", {"maximum": 9, "exclusiveMaximum": 5}),
    ("violate-numeric-bound", {"exclusiveMaximum": 1.5}, "/exclusiveMaximum", {"minimum": 1.5}),
    ("violate-numeric-bound", {"exclusiveMinimum": 0}, "/exclusiveMinimum", {"maximum": 0}),
    ("violate-numeric-bound", {"exclusiveMinimum": 0, "maximum": 9}, "/maximum", {"exclusiveMinimum": 0, "allOf": [{"exclusiveMinimum": 9}]}),
    ("violate-numeric-bound", {"multipleOf": 3, "minimum": 1}, "/multipleOf", {"minimum": 1, "not": {"multipleOf": 3}}),
    ("violate-length-bound", {"maxLength": 4, "minLength": 2}, "/maxLength", {"minLength": 2, "allOf": [{"minLength": 5}]}),
    ("violate-length-bound", {"maxLength": 4}, "/maxLength", {"minLength": 5}),
    ("violate-length-bound", {"minLength": 2, "type": "string"}, "/minLength", {"type": "string", "maxLength": 1}),
    ("violate-count-bound", {"maxItems": 0}, "/maxItems", {"minItems": 1}),
    ("violate-count-bound", {"minItems": 1}, "/minItems", {"maxItems": 0}),
    ("violate-count-bound", {"maxProperties": 2.0}, "/maxProperties", {"minProperties": 3}),
    ("violate-count-bound", {"minProperties": 3}, "/minProperties", {"maxProperties": 2}),
    ("duplicate-element", {"type": "array", "uniqueItems": True}, "/uniqueItems", {"type": "array", "not": {"uniqueItems": True}}),
    ("reorder-tuple-positions", {"prefixItems": [{"type": "integer"}, {"type": "string"}], "minItems": 2}, "/prefixItems", {"prefixItems": [{"type": "string"}, {"type": "integer"}], "minItems": 2}),
    ("break-co-occurrence", {"dependentRequired": {"a": ["b"], "c": ["d"]}}, "/dependentRequired/a", {"dependentRequired": {"c": ["d"]}, "required": ["a"], "not": {"required": ["b"]}}),
    ("break-co-occurrence", {"dependentRequired": {"a": ["b"]}, "required": ["z"]}, "/dependentRequired/a", {"required": ["z"], "allOf": [{"required": ["a"], "not": {"required": ["b"]}}]}),
    ("combine-exclusive-fields", {"type": "object", "not": {"required": ["a", "b"]}}, "/not", {"type": "object", "required": ["a", "b"]}),
    ("combine-exclusive-fields", {"required": ["c"], "not": {"required": ["a", "b"]}}, "/not", {"required": ["c"], "allOf": [{"required": ["a", "b"]}]}),
    ("combine-exclusive-fields", {"type": "object", "oneOf": GROUPS}, "/oneOf", {"type": "object", "oneOf": [{"required": ["a", "b", "c"]}]}),
]


@pytest.mark.parametrize(("name", "schema", "site", "expected"), FORMS, ids=[f"{form[0]}{form[2]}-{index}" for index, form in enumerate(FORMS)])
def test_a_violation_form_is_the_expected_document(name: str, schema: Any, site: str, expected: Any) -> None:
    before = copy.deepcopy(schema)
    mutated = operator(name).apply(schema, site)
    assert canonical(mutated) == canonical(expected)
    assert canonical(schema) == canonical(before)  # the original is not changed
    Validator().compile(mutated)


@pytest.mark.parametrize("name", OPERATOR_NAMES)
def test_a_mutation_changes_the_schema_object_of_its_site_and_nothing_else(name: str) -> None:
    inner, sites = SITES[name]
    schema = {"title": "t", "properties": {"before": {"description": "d"}, "here": inner, "z": {}}, "$defs": {"d": True}}
    op = operator(name)
    assert op.sites(schema) == [f"/properties/here{site}" for site in sites]
    for site in op.sites(schema):
        mutated = op.apply(schema, site)
        assert canonical(mutated) != canonical(schema)
        assert op.owner(site).startswith("/properties/here")
        assert canonical(restored(schema, mutated, op.owner(site))) == canonical(schema)
        owner, changed = at(schema, op.owner(site)), at(mutated, op.owner(site))
        assert isinstance(owner, dict) and isinstance(changed, dict)
        assert dict(schema_objects(schema))[op.owner(site)] is owner


def test_a_document_that_holds_one_object_twice_is_changed_in_one_place() -> None:
    shared = {"type": "string"}
    schema = {"properties": {"a": shared, "b": shared}}
    mutated = operator("change-type").apply(schema, "/properties/a/type")
    assert mutated["properties"]["b"] == {"type": "string"} and mutated["properties"]["a"] != {"type": "string"} and shared == {"type": "string"}


def test_a_closed_object_whose_patterns_declare_every_name_tried_is_not_a_site() -> None:
    op = operator("add-undeclared-property")
    assert op.sites({"additionalProperties": False, "patternProperties": {"": {}}}) == []
    assert op.apply({"additionalProperties": False, "patternProperties": {"^u": {}, "_1$": {}}}, "")["required"] == ["Undeclared"]


def test_apply_refuses_a_pointer_that_is_not_a_site() -> None:
    with pytest.raises(ValueError, match="not a site"):
        operator("violate-length-bound").apply({"minLength": 0, "maxLength": 2}, "/minLength")
    with pytest.raises(ValueError, match="not a site"):
        operator("change-type").apply({"type": "string"}, "/properties/a/type")


def test_the_tuple_positions_swapped_follow_the_stream_of_the_site() -> None:
    schema = {"prefixItems": [{"const": number} for number in range(5)]}
    seen = {canonical(one.schema) for seed in range(12) for one in mutated_schemas(schema, "s", seed)[0] if one.operator == "reorder-tuple-positions"}
    assert len(seen) > 3
    for text in seen:
        positions = [entry["const"] for entry in json.loads(text)["prefixItems"]]
        assert sorted(positions) == list(range(5)) and sum(a != b for a, b in zip(positions, range(5), strict=True)) == 2


def test_a_branch_takes_the_discriminator_value_of_another_branch() -> None:
    third = {"properties": {"kind": {"const": 3}}}
    schema = {"oneOf": [*TAGGED, third]}
    seen = set()
    for seed in range(20):
        (one,) = [entry for entry in mutated_schemas(schema, "s", seed)[0] if entry.operator == "pair-discriminator"]
        tags = [branch["properties"]["kind"] for branch in one.schema["oneOf"]]
        values = [tag["const"] if "const" in tag else tag["enum"][0] for tag in tags]
        assert ["const" in tag for tag in tags] == [True, False, True]  # each branch keeps its keyword
        assert len(set(map(canonical, values))) == 2 and sum(a != b for a, b in zip(values, ["a", "b", 3], strict=True)) == 1
        without = [{**branch, "properties": {k: v for k, v in branch["properties"].items() if k != "kind"}} for branch in one.schema["oneOf"]]
        assert canonical(without) == canonical([{**branch, "properties": {k: v for k, v in branch["properties"].items() if k != "kind"}} for branch in schema["oneOf"]])
        seen.add(tuple(map(canonical, values)))
    assert len(seen) > 2


def test_one_implied_field_and_two_groups_are_chosen_by_the_stream() -> None:
    schema = {"dependentRequired": {"a": ["b", "c", "d"]}, "properties": {"p": {"oneOf": [{"required": ["a"]}, {"required": ["b"]}, {"required": ["c"]}]}}}
    broken, combined = set(), set()
    for seed in range(20):
        mutated = {one.operator: one.schema for one in mutated_schemas(schema, "s", seed)[0]}
        rule = mutated["break-co-occurrence"]
        assert rule["required"] == ["a"] and "dependentRequired" not in rule and rule["not"]["required"][0] in "bcd" and len(rule["not"]["required"]) == 1
        broken.add(rule["not"]["required"][0])
        (branch,) = mutated["combine-exclusive-fields"]["properties"]["p"]["oneOf"]
        assert list(branch) == ["required"] and len(branch["required"]) == 2
        combined.add(tuple(branch["required"]))
    assert broken == {"b", "c", "d"} and combined == {("a", "b"), ("a", "c"), ("b", "c")}


# ---------------------------------------------------------------------------
# 36.4 Negative_Documents
# ---------------------------------------------------------------------------


class Scripted:
    """Stands in for the Synthetic_Generator: gives the documents it was told to, and records what it was asked."""

    def __init__(self, documents: list[Any], fails_after: int | None = None) -> None:
        self.given, self.fails_after = documents, fails_after
        self.asked: list[tuple[int, tuple[int, str, int]]] = []
        self.taken = 0

    def documents(self, schema: Any, n: int, seed_key: tuple[int, str, int]) -> Iterator[Any]:
        self.asked.append((n, seed_key))
        for number, document in enumerate(self.given[:n]):
            if self.fails_after is not None and number >= self.fails_after:
                raise SchemaExcluded(Exclusion(seed_key[1], NO_DOCUMENT, "scripted"))
            self.taken += 1
            yield document


TRUTH = {"type": "integer", "maximum": 5}  # two operators have a site: change-type and violate-numeric-bound


def run(documents: list[Any], fails_after: int | None = None, **resources: int) -> tuple[Any, Scripted]:
    generator = Scripted(documents, fails_after)
    named = {"target": MUTATION_TARGET, "attempts": MUTATION_ATTEMPTS, "limit": MUTATION_SITE_LIMIT}
    return negatives(TRUTH, "s", 4, {named[name]: value for name, value in resources.items()}, generator=generator), generator  # type: ignore[arg-type]


def test_only_what_the_ground_truth_rejects_is_retained() -> None:
    result, generator = run([1, 9, "a", 5, 6.5], attempts=5)
    assert [(n.document, n.operator, n.schema_id, n.site) for n in result.negatives] == [
        (9, "change-type", "s", "/type"), ("a", "change-type", "s", "/type"), (6.5, "change-type", "s", "/type"),
        (9, "violate-numeric-bound", "s", "/maximum"), ("a", "violate-numeric-bound", "s", "/maximum"), (6.5, "violate-numeric-bound", "s", "/maximum"),
    ]  # fmt: skip
    assert result.unproductive == () and [skip.operator for skip in result.skips] == [name for name in OPERATOR_NAMES if name not in ("change-type", "violate-numeric-bound")]
    assert [one.site for one in result.mutated] == ["/type", "/maximum"]
    assert generator.asked == [(5, (4, generation_id("s", "change-type", "/type"), 0)), (5, (4, generation_id("s", "violate-numeric-bound", "/maximum"), 0))]
    validator = Validator()
    assert not any(validator.is_valid(validator.compile(TRUTH), negative.document) for negative in result.negatives)


def test_format_is_asserted_when_a_candidate_is_checked() -> None:
    truth = {"type": "string", "format": "date"}
    result = negatives(truth, "s", 0, generator=Scripted(["2020-01-02", "tomorrow"]))  # type: ignore[arg-type]
    assert {negative.document for negative in result.negatives} == {"tomorrow"}


def test_equal_values_are_retained_once() -> None:
    result, _ = run([7, 7.0, [1, {"a": 1.0, "b": 2}], [1.0, {"b": 2, "a": 1}], True, 1, 7], target=10)
    assert [n.document for n in result.negatives if n.operator == "change-type"] == [7, [1, {"a": 1.0, "b": 2}], True]
    assert [type(n.document) for n in result.negatives if n.operator == "change-type"] == [int, list, bool]


def test_generation_stops_at_the_target() -> None:
    result, generator = run([6, 1, 7, 8, 9, 10], target=2, attempts=50)
    assert [n.document for n in result.negatives] == [6, 7, 6, 7]
    assert generator.taken == 6  # three candidates for each of the two mutated schemas, and no more


def test_generation_stops_at_the_attempt_budget() -> None:
    result, generator = run([1, 2, 3, 6, 7, 8, 9], target=3, attempts=5)
    assert [n.document for n in result.negatives] == [6, 7, 6, 7] and generator.taken == 10
    assert [n for n, _ in generator.asked] == [5, 5]


def test_an_operator_that_gives_nothing_is_recorded_as_unproductive() -> None:
    result, _ = run([1, 2, 3, 4, 5, 6], attempts=4)
    assert result.negatives == ()
    assert result.unproductive == (Unproductive("s", "change-type", 4), Unproductive("s", "violate-numeric-bound", 4))


def test_an_excluded_mutated_schema_counts_the_candidates_it_gave() -> None:
    result, _ = run([1, 2, 9], fails_after=2)
    assert result.unproductive == (Unproductive("s", "change-type", 2), Unproductive("s", "violate-numeric-bound", 2))
    result, _ = run([9], fails_after=0)
    assert result.unproductive == (Unproductive("s", "change-type", 0), Unproductive("s", "violate-numeric-bound", 0)) and result.negatives == ()


def test_the_attempts_of_every_mutated_schema_of_an_operator_are_counted() -> None:
    truth = {"properties": {"a": {"type": "integer"}, "b": {"type": "string"}}}
    result = negatives(truth, "s", 0, {MUTATION_ATTEMPTS: 3}, generator=Scripted([{}, {"a": 1}, {"b": "x"}, {"a": "no"}]))  # type: ignore[arg-type]
    assert result.unproductive == (Unproductive("s", "change-type", 6),)


def test_a_mutated_schema_the_loader_refuses_gives_no_candidate() -> None:
    truth = {"$schema": "http://json-schema.org/draft-04/schema#", "type": "integer", "maximum": 5}
    result = negatives(truth, "s", 0, {MUTATION_ATTEMPTS: 4, MUTATION_TARGET: 2})
    assert [negative.operator for negative in result.negatives] == ["change-type", "change-type"]
    assert result.unproductive == (Unproductive("s", "violate-numeric-bound", 0),)  # a numeric exclusiveMinimum is no draft 4 schema


def test_a_ground_truth_the_validator_cannot_compile_is_refused() -> None:
    with pytest.raises(CompileError):
        negatives({"type": "float"}, "s", 0)


REAL = {
    "type": "object", "additionalProperties": False, "required": ["id", "kind", "zip", "flags"],
    "properties": {
        "id": {"type": "integer", "minimum": 0, "maximum": 100}, "kind": {"enum": ["a", "b"]}, "zip": {"type": "string", "pattern": "^[0-9]{5}$"},
        "flags": {"type": "array", "items": {"type": "boolean"}, "uniqueItems": True}, "when": {"type": "string", "format": "date"},
        "pair": {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "string"}], "minItems": 2},
        "c": {"type": "integer"}, "d": {"type": "integer"}, "name": {"type": "string", "minLength": 2},
        "u": {"oneOf": [
            {"type": "object", "properties": {"t": {"const": "x"}, "p": {"type": "integer"}}, "required": ["t", "p"]},
            {"type": "object", "properties": {"t": {"const": "y"}, "q": {"type": "string"}}, "required": ["t", "q"]},
        ]},
    },
    "dependentRequired": {"c": ["d"]}, "not": {"required": ["name", "when"]},
}  # fmt: skip


def test_every_operator_gives_negatives_of_a_schema_with_all_fourteen_sites_and_a_rerun_is_identical() -> None:
    resources = {MUTATION_TARGET: 2, MUTATION_ATTEMPTS: 25, MUTATION_SITE_LIMIT: 2}
    first = negatives(REAL, "real", 11, resources)
    assert first.skips == () and first.unproductive == ()
    assert list(dict.fromkeys(negative.operator for negative in first.negatives)) == list(OPERATOR_NAMES)
    validator = Validator()
    compiled = validator.compile(REAL)
    for negative in first.negatives:
        assert not validator.is_valid(compiled, negative.document)
        assert negative.schema_id == "real" and negative.site in operator(negative.operator).sites(REAL)
    counts: dict[tuple[str, str], list[str]] = {}
    for negative in first.negatives:
        counts.setdefault((negative.operator, negative.site), []).append(canonical(negative.document))
    assert all(len(documents) <= 2 and len(set(documents)) == len(documents) for documents in counts.values())
    assert [key for key in counts] == sorted(counts, key=lambda key: (OPERATOR_NAMES.index(key[0]), key[1]))
    again = negatives(REAL, "real", 11, resources)
    assert canonical([vars(n) for n in again.negatives]) == canonical([vars(n) for n in first.negatives])
    assert canonical([vars(m) for m in again.mutated]) == canonical([vars(m) for m in first.mutated])
    other = negatives(REAL, "real", 12, resources)
    assert canonical([vars(n) for n in other.negatives]) != canonical([vars(n) for n in first.negatives])
    renamed = negatives(REAL, "other", 11, resources)
    assert canonical([n.document for n in renamed.negatives]) != canonical([n.document for n in first.negatives])


def test_a_partially_supported_mutated_schema_is_generated_from_its_loaded_part() -> None:
    truth = {"type": "object", "required": ["n"], "properties": {"n": {"type": "integer", "multipleOf": 4, "minimum": 0}}}
    result = negatives(truth, "s", 2, {MUTATION_TARGET: 3, MUTATION_ATTEMPTS: 30})
    # The Schema_Loader leaves multipleOf out, so what is loaded of ``not: {multipleOf: 4}`` accepts nothing.
    assert [one.schema["properties"]["n"] for one in result.mutated if one.site == "/properties/n/multipleOf"] == [{"type": "integer", "minimum": 0, "not": {"multipleOf": 4}}]
    assert not [negative for negative in result.negatives if negative.site == "/properties/n/multipleOf"]
    kept = [negative.document for negative in result.negatives if negative.site == "/properties/n/minimum"]
    assert kept and all(document["n"] < 0 for document in kept)
    assert "violate-numeric-bound" not in [entry.operator for entry in result.unproductive]
    assert isinstance(result.mutated[0], Mutated) and isinstance(result.negatives[0], Negative)
