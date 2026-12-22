"""The Kernel's inclusion check through the compiled Python (task 65.2, Requirement 36.11).

Each rule has a pair that is included and a near miss. What a yes means is
proven (K11); these cases say for which schemas the check must answer yes.
"""

from __future__ import annotations

import time
from typing import Any

import pytest
from hypothesis import HealthCheck, event, given, settings
from hypothesis import strategies as st

from jsinfer.kernel import adapter
from tests.strategies import kernel_schema_documents

LIMIT = (100, 10_000)
INTEGER, NUMBER, STRING, NULL, BOOLEAN = ({"type": name} for name in ("integer", "number", "string", "null", "boolean"))
OBJECT, ARRAY = {"type": "object"}, {"type": "array"}


def obj(**keywords: Any) -> dict[str, Any]:
    return {"type": "object", **keywords}


def arr(**keywords: Any) -> dict[str, Any]:
    return {"type": "array", **keywords}


def holds(a: Any, b: Any, limit: tuple[int, int] = LIMIT) -> bool:
    return adapter.includes(adapter.to_root(a), adapter.to_root(b), limit)


TREE = {"$ref": "#/$defs/t", "$defs": {"t": obj(properties={"v": INTEGER, "kids": arr(items={"$ref": "#/$defs/t"})}, required=["v"])}}
WIDER_TREE = {"$ref": "#/$defs/n", "$defs": {"n": obj(properties={"v": NUMBER, "kids": {"items": {"$ref": "#/$defs/n"}}})}}
OTHER_TREE = {"$ref": "#/$defs/n", "$defs": {"n": obj(properties={"v": STRING, "kids": {"items": {"$ref": "#/$defs/n"}}})}}
CLICK = obj(properties={"kind": {"const": "click"}, "x": INTEGER}, required=["kind", "x"])
KEY = obj(properties={"kind": {"const": "key"}, "code": STRING}, required=["kind", "code"])

# The rule: the left schema, a right schema that includes it, and one that does not.
RULES: dict[str, tuple[Any, Any, Any]] = {
    "anything": (STRING, True, False),
    "the same schema": ({"anyOf": [STRING, {"minimum": 1}]}, {"anyOf": [STRING, {"minimum": 1}]}, {"anyOf": [STRING, {"minimum": 2}]}),
    "a left reference": ({"$ref": "#/$defs/a", "$defs": {"a": INTEGER}}, NUMBER, STRING),
    "a right reference": (INTEGER, {"$ref": "#/$defs/a", "$defs": {"a": NUMBER}}, {"$ref": "#/$defs/a", "$defs": {"a": STRING}}),
    "every left branch of anyOf": ({"anyOf": [INTEGER, STRING]}, {"type": ["number", "string"]}, INTEGER),
    "every left branch of oneOf": ({"oneOf": [INTEGER, STRING]}, {"type": ["number", "string"]}, INTEGER),
    "one left entry of allOf": ({"allOf": [INTEGER, {"minimum": 3}]}, {"minimum": 2}, {"minimum": 4}),
    "left entries of allOf together": (
        {"allOf": [obj(properties={"a": INTEGER}), obj(required=["a"])]}, obj(properties={"a": NUMBER}, required=["a"]), obj(required=["a", "b"]),
    ),
    "left if, then and else": ({"if": STRING, "then": {"minLength": 2}, "else": NULL}, {"type": ["string", "null"], "minLength": 1}, STRING),
    "every right entry of allOf": (INTEGER, {"allOf": [NUMBER, {"minLength": 1}]}, {"allOf": [NUMBER, STRING]}),
    "some right branch of anyOf": (INTEGER, {"anyOf": [STRING, NUMBER]}, {"anyOf": [STRING, NULL]}),
    "right branches by type": ({"type": ["integer", "string"]}, {"anyOf": [STRING, NUMBER]}, {"anyOf": [STRING, NULL]}),
    "a right oneOf with one branch": (INTEGER, {"oneOf": [NUMBER]}, {"oneOf": [STRING]}),
    "right oneOf branches that exclude each other": (CLICK, {"oneOf": [CLICK, KEY]}, {"oneOf": [CLICK, OBJECT]}),
    "a right not of a type": (INTEGER, {"not": STRING}, {"not": NUMBER}),
    "a right not of an object schema": (CLICK, {"not": KEY}, {"not": CLICK}),
    "a right if": (STRING, {"if": STRING, "then": {"type": "string"}, "else": False}, {"if": STRING, "then": {"minLength": 1}}),
    "a right else": (NULL, {"if": STRING, "else": NULL}, {"if": STRING, "else": INTEGER}),
    "integer in number": (INTEGER, NUMBER, {"type": ["string", "null"]}),
    "number is not integer": (NUMBER, NUMBER, INTEGER),
    "a const against type": ({"const": 2}, INTEGER, STRING),
    "an enum against type": ({"enum": [1, "a"]}, {"type": ["integer", "string"]}, INTEGER),
    "an enum against enum": ({"enum": [1, "a"]}, {"enum": ["a", None, 1]}, {"enum": ["a"]}),
    "a const against enum": ({"const": "a"}, {"enum": ["a", "b"]}, {"enum": ["b"]}),
    "listed values against bounds": ({"enum": [1, 2, "abc"]}, {"minimum": 1, "minLength": 3}, {"minimum": 2}),
    "listed objects value by value": ({"enum": [{"a": 1}, {"a": 2}]}, obj(properties={"a": {"maximum": 2}}), obj(properties={"a": {"maximum": 1}})),
    "boolean against its values": (BOOLEAN, {"enum": [False, True]}, {"enum": [True]}),
    "null against its value": (NULL, {"enum": [None]}, {"enum": [0]}),
    "an integer range against its values": ({"type": "integer", "minimum": 1, "maximum": 1}, {"type": "integer", "maximum": 1.5}, {"maximum": 0.5}),
    "minimum": ({"minimum": 2}, {"minimum": 1}, {"minimum": 3}),
    "exclusiveMinimum": ({"exclusiveMinimum": 1}, {"minimum": 1}, {"exclusiveMinimum": 2}),
    "minimum against exclusiveMinimum": ({"minimum": 2}, {"exclusiveMinimum": 1}, {"exclusiveMinimum": 2}),
    "maximum": ({"maximum": 2}, {"maximum": 3}, {"maximum": 1}),
    "exclusiveMaximum": ({"exclusiveMaximum": 1}, {"maximum": 1}, {"exclusiveMaximum": 0}),
    "minLength": ({"minLength": 2}, {"minLength": 1}, {"minLength": 3}),
    "maxLength": ({"maxLength": 2}, {"maxLength": 3}, {"maxLength": 1}),
    "format by equality": ({"format": "date"}, {"format": "date"}, {"format": "time"}),
    "pattern by equality": ({"pattern": "^a"}, {"pattern": "^a"}, {"pattern": "a"}),
    "minItems": (arr(minItems=2), {"minItems": 1}, {"minItems": 3}),
    "maxItems": (arr(maxItems=2), {"maxItems": 3}, {"maxItems": 1}),
    "the end of a tuple": (arr(prefixItems=[True, True], items=False), {"maxItems": 2}, {"maxItems": 1}),
    "uniqueItems": (arr(uniqueItems=True), {"uniqueItems": True}, {"uniqueItems": True, "maxItems": 1}),
    "at most one item": (arr(maxItems=1), {"uniqueItems": True}, {"maxItems": 0}),
    "items": (arr(items=INTEGER), {"items": NUMBER}, {"items": STRING}),
    "a tuple against a list": (arr(prefixItems=[INTEGER, NUMBER], items=False), {"items": NUMBER}, {"items": INTEGER}),
    "a list against a tuple": (arr(items=INTEGER), {"prefixItems": [NUMBER], "items": INTEGER}, {"prefixItems": [STRING]}),
    "positions no array reaches": (arr(items=INTEGER, maxItems=1), {"prefixItems": [NUMBER, STRING]}, {"prefixItems": [STRING]}),
    "contains the same": (arr(contains=INTEGER), {"contains": NUMBER}, {"contains": STRING}),
    "contains from items": (arr(items=INTEGER, minItems=1), {"contains": NUMBER}, {"contains": STRING}),
    "contains over no array": (STRING, {"contains": NUMBER}, arr(contains=NUMBER)),
    "required": (obj(required=["a", "b"]), {"required": ["a"]}, {"required": ["c"]}),
    "minProperties": (obj(minProperties=2), {"minProperties": 1}, {"minProperties": 3}),
    "minProperties from required": (obj(required=["a", "b"]), {"minProperties": 2}, {"minProperties": 3}),
    "maxProperties": (obj(maxProperties=2), {"maxProperties": 3}, {"maxProperties": 1}),
    "an object without members": (obj(maxProperties=0), {"additionalProperties": False}, {"required": ["a"]}),
    "a closed object without names": (obj(additionalProperties=False), {"maxProperties": 0, "properties": {"a": False}}, {"minProperties": 1}),
    "dependentRequired": (
        obj(dependentRequired={"a": ["b", "c"]}), {"dependentRequired": {"a": ["b"]}}, {"dependentRequired": {"b": ["a"]}},
    ),
    "dependentRequired from required": (obj(required=["b"]), {"dependentRequired": {"a": ["b"]}}, {"dependentRequired": {"a": ["c"]}}),
    "properties": (obj(properties={"a": INTEGER, "b": STRING}), {"properties": {"a": NUMBER}}, {"properties": {"a": STRING}}),
    "a property the left does not name": (obj(additionalProperties=INTEGER), {"properties": {"a": NUMBER}}, {"properties": {"a": STRING}}),
    "closed against open": (obj(properties={"a": INTEGER}, additionalProperties=False), {"properties": {"b": STRING}}, obj(additionalProperties=False)),
    "additionalProperties": (
        obj(properties={"a": INTEGER}, additionalProperties=INTEGER), {"additionalProperties": NUMBER}, {"additionalProperties": STRING},
    ),
    "patternProperties by equality": (
        obj(patternProperties={"^a": INTEGER}), {"patternProperties": {"^a": NUMBER}}, {"patternProperties": {"^b": NUMBER}},
    ),
    "patternProperties from every member": (
        obj(additionalProperties=INTEGER), {"patternProperties": {"^b": NUMBER}}, {"patternProperties": {"^b": STRING}},
    ),
    "propertyNames": (obj(propertyNames={"minLength": 2}), {"propertyNames": {"minLength": 1}}, {"propertyNames": {"minLength": 3}}),
    "propertyNames from a closed object": (
        obj(properties={"ab": True}, additionalProperties=False), {"propertyNames": {"minLength": 2}}, {"propertyNames": {"minLength": 3}},
    ),
    "keywords of a type the left does not take": (STRING, {"required": ["a"], "minItems": 2, "minimum": 4}, {"required": ["a"], "minLength": 1}),
    "recursive schemas": (TREE, WIDER_TREE, OTHER_TREE),
}  # fmt: skip

# Schemas that accept nothing are included in any schema. Beside each, one that accepts something.
EMPTY: dict[str, tuple[Any, Any]] = {
    "false": (False, True),
    "not of everything": ({"not": {}}, {"not": NULL}),
    "crossed bounds": ({"type": "integer", "minimum": 2, "maximum": 1}, {"type": "integer", "minimum": 1, "maximum": 1}),
    "no integer between": ({"type": "integer", "exclusiveMinimum": 1, "exclusiveMaximum": 2}, {"type": "number", "exclusiveMinimum": 1, "exclusiveMaximum": 2}),
    "crossed lengths": ({"type": "string", "minLength": 2, "maxLength": 1}, {"type": ["string", "null"], "minLength": 2, "maxLength": 1}),
    "crossed array lengths": (arr(minItems=2, prefixItems=[True], items=False), arr(minItems=1, prefixItems=[True], items=False)),
    "listed values of another type": ({"type": "integer", "enum": ["a"]}, {"type": "integer", "enum": ["a", 1]}),
    "a listed value that fails": ({"const": 1, "minimum": 2}, {"const": 2, "minimum": 2}),
    "entries of allOf with no common type": ({"allOf": [STRING, INTEGER]}, {"allOf": [NUMBER, INTEGER]}),
    "a value and its exclusion": ({"allOf": [INTEGER, {"not": NUMBER}]}, {"allOf": [NUMBER, {"not": INTEGER}]}),
    "a required field that cannot be": (obj(required=["a"], properties={"a": False}), obj(properties={"a": False})),
    "a required field of a closed object": (obj(required=["a"], additionalProperties=False), obj(required=["a"], properties={"a": {}}, additionalProperties=False)),
    "more required fields than members": (obj(required=["a", "b"], maxProperties=1), obj(required=["a"], maxProperties=1)),
    "an element that cannot be": (arr(minItems=1, items=False), arr(items=False)),
    "a recursion with no end": (
        {"$ref": "#/$defs/t", "$defs": {"t": obj(properties={"t": {"$ref": "#/$defs/t"}}, required=["t"])}},
        {"$ref": "#/$defs/t", "$defs": {"t": obj(properties={"t": {"$ref": "#/$defs/t"}})}},
    ),
}  # fmt: skip


@pytest.mark.parametrize("rule", RULES)
def test_an_included_pair_and_a_near_miss_for_each_rule(rule: str) -> None:
    left, included, missed = RULES[rule]
    assert holds(left, included)
    assert not holds(left, missed)


@pytest.mark.parametrize("case", EMPTY)
def test_a_schema_that_accepts_nothing_is_included_in_every_schema(case: str) -> None:
    empty, inhabited = EMPTY[case]
    assert holds(empty, False) and holds(empty, {"const": "some value"})
    assert not holds(inhabited, False)


def test_a_yes_of_the_widening_check_needs_no_comparison() -> None:
    old, new = obj(properties={"a": INTEGER}, required=["a"]), obj(properties={"a": INTEGER})
    assert adapter.widens(adapter.to_root(old), adapter.to_root(new)) and holds(old, new, (0, 0))


def test_either_limit_turns_a_yes_into_no_answer() -> None:
    left, right = INTEGER, NUMBER
    for _ in range(10):
        left, right = obj(properties={"a": left, "b": STRING}, required=["a"]), obj(properties={"a": right, "b": STRING})
    assert holds(left, right)
    assert not holds(left, right, (10, 10_000)) and not holds(left, right, (100, 10))
    assert holds(left, right, (15, 10_000)) and not holds(left, right, (10_000, 15))  # the depth comes first
    assert [holds(left, right, (100, n)) for n in (0, 1)] == [False, False] and not holds(left, right, (0, 10_000))


def test_nested_choices_stop_at_the_limit_on_comparisons() -> None:
    names = [[f"{place}{branch}" for branch in range(4)] for place in range(12)]
    left = {"allOf": [{"anyOf": [obj(required=[name]) for name in group]} for group in names]}
    right = {"allOf": [*left["allOf"][::-1], {"anyOf": [obj(minProperties=12), NULL]}]}  # true, but no rule counts across entries
    started = time.monotonic()
    assert not holds(left, right, (100, 2_000))  # without the limit, 4^12 combinations
    assert time.monotonic() - started < 60  # noqa: PLR2004 - a second or two on an idle machine


def test_an_error_of_either_document_is_reported() -> None:
    root, loop = adapter.to_root(True), adapter._Schema.Root_Root(adapter.to_root({"$ref": "#/$defs/a", "$defs": {"a": {}}}).schema, adapter._dafny.Map({}))
    for pair in ((loop, root), (root, loop)):
        with pytest.raises(adapter.KernelRefused, match="NotGuarded"):
            adapter.includes(*pair, LIMIT)


@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(a=kernel_schema_documents(), b=kernel_schema_documents())
def test_the_check_answers_for_schemas_of_every_shape(a: Any, b: Any) -> None:
    assert holds(a, b, (40, 500)) in (True, False)
    assert holds(a, a) and holds(a, True) and holds(False, b)


# --- a right `oneOf` and the disjointness check (task 51.16) ---------------------------------------
#
# The rule for a right `oneOf` with several branches asks that the left side lie in one branch and,
# together with each other branch, accept nothing. Whenever `Disjoint` accepts every pair of branches
# the second question has the answer yes, so the rule needs no call of `Disjoint`: these cases and the
# drawn lists below say so.


def closed(*names: str, **properties: Any) -> dict[str, Any]:
    return obj(properties={name: properties.get(name, True) for name in names}, required=list(names), additionalProperties=False)


def tagged(*tags: Any, **properties: Any) -> dict[str, Any]:
    return obj(properties={"kind": {"const": tags[0]} if len(tags) == 1 else {"enum": list(tags)}, **properties}, required=["kind"])


def only(name: str, *others: str) -> dict[str, Any]:
    """A branch of an Exclusion_Rule: the member, and none of the others."""
    return obj(properties=dict.fromkeys(others, False), required=[name])


def pairwise_disjoint(branches: list[Any]) -> bool:
    root = adapter.to_root({"anyOf": branches})
    return all(adapter.disjoint(root, f"/anyOf/{i}", f"/anyOf/{j}") for j in range(len(branches)) for i in range(j))


# The left schema, the branches of the right `oneOf`, and whether `Disjoint` accepts every pair of them.
ONE_OF: dict[str, tuple[Any, list[Any], bool]] = {
    "a Variant inside two closed Records": (closed("a", a=INTEGER), [closed("a", a=NUMBER), closed("b")], True),
    "a closed Record that is a branch": (closed("a", "c"), [closed("a", "c"), closed("b"), closed("a")], True),
    "a tagged Variant with more properties": (tagged("click", x=INTEGER), [tagged("click"), tagged("key"), tagged("scroll")], True),
    "a tag inside a branch that lists two": (tagged("a"), [tagged("a", "b"), tagged("c")], True),
    "a branch of an Exclusion_Rule": (only("a", "b", "c"), [only("a", "b", "c"), only("b", "a", "c"), only("c", "a", "b")], True),
    "a closed branch with propertyNames": (closed("a"), [closed("a"), {**closed("b"), "propertyNames": {"maxLength": 3}}], True),
    "a branch beside one with no type": (only("a", "b"), [only("a", "b"), {"required": ["b"], "properties": {"a": False}}], True),
    "overlapping closed Records": (closed("a", a=INTEGER), [closed("a", a=NUMBER), closed("a", "b") | {"required": ["a"]}], False),
    "a closed Record beside any object": (closed("a"), [closed("a"), OBJECT], False),
    "two branches with one tag": (tagged("a", x=INTEGER), [tagged("a"), tagged("a", "b")], False),
}  # fmt: skip


@pytest.mark.parametrize("case", ONE_OF)
def test_a_right_one_of_is_answered_wherever_disjoint_accepts_every_pair(case: str) -> None:
    left, branches, apart = ONE_OF[case]
    assert pairwise_disjoint(branches) is apart
    assert holds(left, {"anyOf": branches})
    assert holds(left, {"oneOf": branches}) is apart  # overlapping branches: no answer


_NAMES = st.sampled_from(["a", "b", "c", "d"])
_BRANCHES = st.one_of(
    st.lists(_NAMES, min_size=1, max_size=2, unique=True).map(lambda names: closed(*names)),
    st.lists(st.sampled_from(["x", "y", "z", 1, None]), min_size=1, max_size=2, unique=True).map(lambda tags: tagged(*tags)),
    st.lists(_NAMES, min_size=2, max_size=3, unique=True).map(lambda names: only(*names)),
    st.sampled_from([OBJECT, obj(required=["a"]), obj(properties={"a": INTEGER}, additionalProperties=False)]),
)


@settings(suppress_health_check=[HealthCheck.too_slow])
@given(branches=st.lists(_BRANCHES, min_size=2, max_size=4))
def test_no_list_disjoint_accepts_is_left_without_an_answer(branches: list[Any]) -> None:
    """Every branch of a `oneOf` whose pairs `Disjoint` accepts is included in the `oneOf`."""
    apart = pairwise_disjoint(branches)
    event(f"Disjoint accepts every pair: {apart}")
    if apart:
        for branch in branches:
            assert holds(branch, {"oneOf": branches})
