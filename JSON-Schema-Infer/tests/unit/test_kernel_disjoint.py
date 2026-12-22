"""The Kernel's disjointness check, through the adapter (task 51.3)."""

from __future__ import annotations

from typing import Any

import pytest

from jsinfer.kernel import adapter
from jsinfer.kernel.adapter import KernelRefused


def tagged(*tags: Any, **more: Any) -> dict[str, Any]:
    """An object schema that requires ``kind`` and constrains it to the tags."""
    kind = {"const": tags[0]} if len(tags) == 1 else {"enum": list(tags)}
    return {"type": "object", "properties": {"kind": kind}, "required": ["kind"], **more}


def closed(*names: str, **more: Any) -> dict[str, Any]:
    """A closed object schema that lists and requires the names."""
    return {"type": "object", "properties": dict.fromkeys(names, True), "required": list(names), "additionalProperties": False, **more}


def disjoint(first: Any, second: Any, defs: dict[str, Any] | None = None) -> bool:
    """The answer for two branches of one document, which is the same in either order."""
    root = adapter.to_root({"anyOf": [first, second], **({"$defs": defs} if defs else {})})
    answer = adapter.disjoint(root, "/anyOf/0", "/anyOf/1")
    assert adapter.disjoint(root, "/anyOf/1", "/anyOf/0") is answer
    return answer


# --- the two cases -------------------------------------------------------------------------------


def test_case_one_a_common_required_property_with_value_sets_that_share_no_value() -> None:
    assert disjoint(tagged("a"), tagged("b"))
    assert disjoint(tagged("a", "b"), tagged("c", "d"))
    assert disjoint(tagged("a"), tagged("b", "c", None))
    assert disjoint(tagged({"x": [1]}), tagged({"x": [2]}))


def test_overlapping_enum_sets_are_not_disjoint() -> None:
    assert not disjoint(tagged("a", "b"), tagged("b", "c"))
    assert not disjoint(tagged("a"), tagged("a"))
    assert not disjoint(tagged({"y": 1, "x": [1]}), tagged({"x": [1.0], "y": 1}))


def test_one_and_one_point_zero_are_the_same_value() -> None:
    assert not disjoint(tagged(1), tagged(1.0))
    assert not disjoint(tagged(1, 2), tagged(3.5, 2.0))
    assert disjoint(tagged(1), tagged(True)) and disjoint(tagged(0), tagged(False)) and disjoint(tagged(1), tagged("1"))


def test_const_and_enum_together_are_intersected() -> None:
    both = {"type": "object", "properties": {"kind": {"const": "a", "enum": ["a", "b"]}}, "required": ["kind"]}
    assert disjoint(both, tagged("b")) and not disjoint(both, tagged("a"))
    nothing = {"type": "object", "properties": {"kind": {"const": "a", "enum": ["b"]}}, "required": ["kind"]}
    assert disjoint(nothing, tagged("a"))  # the first accepts no value for `kind`


def test_case_one_needs_the_property_required_and_constrained_in_both() -> None:
    assert not disjoint(tagged("a"), {**tagged("b"), "required": []})
    assert not disjoint(tagged("a"), {"type": "object", "properties": {"kind": {"type": "string"}}, "required": ["kind"]})
    assert not disjoint(tagged("a"), {"type": "object", "required": ["kind"]})
    assert not disjoint(tagged("a"), {"type": "object", "properties": {"kind": True}, "required": ["kind"]})


def test_case_two_one_branch_requires_a_property_the_other_cannot_hold() -> None:
    assert disjoint(closed("a"), closed("b"))  # unlisted, and `additionalProperties: false`
    assert disjoint(closed("a", "b"), closed("a", "c"))
    assert disjoint(closed("a", "b"), closed("a"))  # the second cannot hold `b`
    forbidding = {"type": "object", "properties": {"b": False}}
    assert disjoint({"type": "object", "required": ["b"]}, forbidding)  # its `properties` entry is `false`
    assert disjoint({"required": ["b"]}, forbidding)  # one of the two accepts objects only


def test_one_open_branch_is_not_disjoint() -> None:
    opened = {key: value for key, value in closed("b").items() if key != "additionalProperties"}
    assert not disjoint(closed("a", "b"), opened)  # nothing the first requires is forbidden, and nothing it lacks is required
    assert disjoint(closed("a"), opened)  # the open branch requires `b`, which the closed one cannot hold
    assert not disjoint({**closed("a"), "additionalProperties": True}, {**closed("b"), "additionalProperties": {}})
    assert not disjoint(closed("a"), closed("a"))


def test_branches_that_accept_other_types_are_not_disjoint() -> None:
    untyped = lambda schema: {key: value for key, value in schema.items() if key != "type"}  # noqa: E731
    assert not disjoint(untyped(closed("a")), untyped(closed("b")))  # a number is accepted by both
    assert not disjoint({**closed("a"), "type": ["object", "null"]}, {**closed("b"), "type": ["object", "null"]})
    assert disjoint(closed("a"), untyped(closed("b")))


# --- what the check cannot read ------------------------------------------------------------------


def test_a_reference_branch_is_disjoint_from_nothing() -> None:
    defs = {"a": closed("a")}
    assert not disjoint({"$ref": "#/$defs/a"}, closed("b"), defs)
    assert not disjoint({**closed("a"), "$ref": "#/$defs/a"}, closed("b"), defs)
    root = adapter.to_root({"anyOf": [closed("b")], "$defs": defs})
    assert adapter.disjoint(root, "/$defs/a", "/anyOf/0")  # the entry itself is read like any branch


def test_a_boolean_branch_is_disjoint_from_nothing() -> None:
    assert not disjoint(True, closed("a")) and not disjoint(False, closed("a"))


def test_a_property_behind_a_reference_constrains_nothing() -> None:
    defs = {"tag": {"const": "a"}}
    referring = {"type": "object", "properties": {"kind": {"$ref": "#/$defs/tag"}}, "required": ["kind"]}
    assert not disjoint(referring, tagged("b"), defs)


@pytest.mark.parametrize("patterns", [{"^x-": True}, {"^b$": False}, {"^zzz$": {"type": "string"}}])
def test_a_branch_with_an_opaque_pattern_properties_pattern_is_disjoint_from_nothing(patterns: dict[str, Any]) -> None:
    assert not disjoint(closed("a"), closed("b", patternProperties=patterns))  # the Pattern could match `a`
    assert not disjoint(tagged("a"), tagged("b", patternProperties=patterns))
    assert not disjoint({"type": "object", "required": ["b"]}, {"type": "object", "properties": {"b": False}, "patternProperties": patterns})
    assert disjoint(closed("a"), closed("b", patternProperties={}))  # no Pattern at all


def test_a_branch_with_a_pattern_under_property_names_is_disjoint_from_nothing() -> None:
    assert not disjoint(closed("a"), closed("b", propertyNames={"pattern": "^[a-z]$"}))
    assert not disjoint(tagged("a", propertyNames={"pattern": "^k"}), tagged("b"))
    assert disjoint(closed("a"), closed("b", propertyNames={"maxLength": 3}))


# --- the entry point -----------------------------------------------------------------------------


def test_the_pointers_name_any_subschema_of_the_document() -> None:
    root = adapter.to_root({"properties": {"a/b": {"oneOf": [tagged("a"), tagged("b")]}}, "$defs": {"é": {"not": tagged("c")}}})
    assert adapter.disjoint(root, "/properties/a~1b/oneOf/0", "/properties/a~1b/oneOf/1")
    assert adapter.disjoint(root, "/properties/a~1b/oneOf/0", "/$defs/é/not")
    assert not adapter.disjoint(root, "", "/properties/a~1b/oneOf/0")  # the root schema is no object schema


@pytest.mark.parametrize("pointer", ["/anyOf/2", "/anyOf", "/oneOf/0", "/anyOf/00", "/$defs/missing", "/anyOf/0/properties/other", "/anyOf/0/required"])
def test_a_pointer_that_names_no_subschema_is_an_error(pointer: str) -> None:
    root = adapter.to_root({"anyOf": [tagged("a"), tagged("b")]})
    for pair in ((pointer, "/anyOf/0"), ("/anyOf/0", pointer)):
        with pytest.raises(KernelRefused) as raised:
            adapter.disjoint(root, *pair)
        assert raised.value.error == "BadPointer"


def test_the_checker_agrees_on_values_built_for_each_pair() -> None:
    """K6 on examples: for branches the check finds disjoint, no value below is accepted by both."""

    class NoOracle:
        def satisfies_format(self, fmt: str, text: str) -> bool:
            raise AssertionError(fmt)

        def matches_pattern(self, pattern: str, text: str) -> bool:
            raise AssertionError(pattern)

    branches = [tagged("a"), tagged("b", "c"), tagged(1), closed("a"), closed("a", "b"), closed("kind"), {"type": "object", "properties": {"b": False}}]
    values = [{"kind": tag, **rest} for tag in ("a", "b", "c", 1, 1.0, None) for rest in ({}, {"a": 1}, {"a": 1, "b": 2})]
    values += [{}, {"a": 1}, {"a": 1, "b": 2}, {"b": 1}, 1, "a", None, []]
    oracle, held = adapter.oracles(NoOracle()), [adapter.to_json(value) for value in values]
    accepts = [[verdict is None for verdict in adapter.check_all(adapter.to_root(branch), held, oracle)] for branch in branches]
    found = 0
    for i, first in enumerate(branches):
        for j in range(i):
            if disjoint(first, branches[j]):
                found += 1
                assert not any(a and b for a, b in zip(accepts[i], accepts[j], strict=True))
    assert found >= 8
