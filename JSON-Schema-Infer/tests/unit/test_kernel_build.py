"""The reference constructors of the closing Constraints, through the adapter (task 51.1).

The first part pins what each constructor of ``kernel/Build.dfy`` returns. The second is the differential test: for
small generated value sets, the ``enum``, ``required`` and bound keywords the Value_Inferrer and the
Dependency_Miner produce are ones the matching constructor returns for the same values.
"""

from __future__ import annotations

import random
from typing import Any

import pytest

from jsinfer.core.observations import build_store
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.deps.presence import presence
from jsinfer.kernel import adapter
from jsinfer.kernel.adapter import KernelRefused
from jsinfer.mdl.scorer import QUANTITY_KEYWORDS
from jsinfer.values.bounds import decide_bounds
from jsinfer.values.enums import decide_enum
from jsinfer.values.types import scalars_of, type_constraint


def build(constructor: str, values: list[Any], *given: Any) -> Any:
    return adapter.build(constructor, [adapter.to_json(value) for value in values], *given)


def refused(constructor: str, values: list[Any], *given: Any) -> str:
    with pytest.raises(KernelRefused) as raised:
        build(constructor, values, *given)
    return raised.value.error


class NoOracle:
    """The Constraints here hold no Format and no Pattern, so no oracle is asked."""

    def satisfies_format(self, fmt: str, text: str) -> bool:
        raise AssertionError(fmt)

    def matches_pattern(self, pattern: str, text: str) -> bool:
        raise AssertionError(pattern)


def accepted(constraint: Any, values: list[Any]) -> bool:
    """Whether the Kernel's checker accepts every value under the Constraint: what K5 proves, seen on an example."""
    root, oracle = adapter.to_root(constraint), adapter.oracles(NoOracle())
    return adapter.check_all(root, [adapter.to_json(value) for value in values], oracle) == [None] * len(values)


# --- what each constructor returns ---------------------------------------------------------------


def test_enum_of_is_a_const_for_one_distinct_value_and_an_enum_otherwise() -> None:
    assert build("EnumOf", ["only", "only"]) == {"const": "only"}
    assert build("EnumOf", [1, 1.0, True]) == {"enum": [1, True]}  # by Number_Value: `1` and `1.0` are one value, `true` another
    assert build("EnumOf", ["b", 2, "a", 2.0, "b", None]) == {"enum": ["b", 2, "a", None]}  # in the order of first occurrence
    assert build("EnumOf", [{"b": 1, "a": [1]}, {"a": [1.0], "b": 1}]) == {"const": {"a": [1], "b": 1}}
    assert build("EnumOf", []) == {"enum": []}


def test_bound_ok_returns_a_candidate_no_observed_quantity_violates() -> None:
    values = [3, 7.5, "abc", [1, 2], {"a": 1}]
    assert build("BoundOk", values, "minimum", 3) == {"minimum": 3} and build("BoundOk", values, "maximum", 7.5) == {"maximum": 7.5}
    assert build("BoundOk", values, "minLength", 3) == {"minLength": 3} and build("BoundOk", values, "maxLength", 10) == {"maxLength": 10}
    assert build("BoundOk", values, "minItems", 0) == {"minItems": 0} and build("BoundOk", values, "maxItems", 2) == {"maxItems": 2}
    assert build("BoundOk", values, "minProperties", 1) == {"minProperties": 1} and build("BoundOk", values, "maxProperties", 1) == {"maxProperties": 1}
    assert build("BoundOk", ["text", None], "maximum", -5) == {"maximum": -5}  # no number is observed: nothing violates it


@pytest.mark.parametrize(
    ("keyword", "candidate"),
    [("minimum", 3.5), ("maximum", 7), ("minLength", 4), ("maxLength", 2), ("minItems", 3), ("maxItems", 1), ("minProperties", 2), ("maxProperties", 0)],
)
def test_bound_ok_refuses_a_candidate_an_observed_quantity_violates(keyword: str, candidate: Any) -> None:
    assert refused("BoundOk", [3, 7.5, "abc", [1, 2], {"a": 1}], keyword, candidate) == "Refused"


def test_bound_ok_refuses_what_is_no_candidate() -> None:
    assert refused("BoundOk", [], "minLength", -1) == "Refused"  # a count is not negative
    assert refused("BoundOk", [], "maxItems", 1.5) == "Refused"  # nor fractional
    assert refused("BoundOk", [], "multipleOf", 1) == "Refused"  # no bound keyword
    assert build("BoundOk", [], "minimum", -1.5) == {"minimum": -1.5}


def test_required_of_is_the_keys_every_observed_object_holds() -> None:
    assert build("RequiredOf", [{"b": 1, "a": 1, "c": 1}, {"c": None, "a": 2}, "no object", {"a": 3, "c": 4, "z": 5}]) == {"required": ["a", "c"]}
    assert build("RequiredOf", [{"a": 1}, {}]) == {"required": []}
    assert build("RequiredOf", [1, "x"]) == {"required": []}


def test_closed_over_needs_properties_that_list_every_observed_key() -> None:
    values = [{"a": 1}, {"a": 2, "b": "x"}, 5]
    properties = {"a": {"type": "integer"}, "b": True}
    assert build("ClosedOver", values, properties) == {"properties": properties, "additionalProperties": False}
    assert refused("ClosedOver", values, {"a": True}) == "Refused"
    assert accepted(build("ClosedOver", values, properties), values)


def test_tuple_over_needs_one_position_per_index_of_the_longest_array() -> None:
    values = [[1, "x"], [2], [], "no array"]
    assert build("TupleOver", values, [{"type": "integer"}, True]) == {"items": False, "prefixItems": [{"type": "integer"}, True]}
    assert refused("TupleOver", values, [True]) == "Refused" and refused("TupleOver", values, [True, True, True]) == "Refused"
    assert build("TupleOver", [[], 1], []) == {"items": False}  # an empty `prefixItems` is no schema
    assert accepted(build("TupleOver", values, [{"type": "integer"}, True]), values)


def test_unique_ok_needs_arrays_without_two_equal_elements() -> None:
    assert build("UniqueOk", [[1, "1", [1]], [], "x"]) == {"uniqueItems": True}
    assert refused("UniqueOk", [[1, 2], [1, "a", 1.0]]) == "Refused"  # `1` and `1.0` are equal
    assert refused("UniqueOk", [[{"a": 1, "b": 2}, {"b": 2, "a": 1}]]) == "Refused"


def test_names_over_gives_the_key_count_bounds_of_the_observed_objects() -> None:
    values = [{"ab": 1, "cd": 2, "ef": 3}, {"gh": 1}, [1, 2, 3, 4, 5]]
    names = {"maxLength": 2}
    assert build("NamesOver", values, names) == {"propertyNames": names, "minProperties": 1, "maxProperties": 3}
    assert build("NamesOver", ["x"], names) == {"propertyNames": names}  # no object: no count to bound
    assert accepted(build("NamesOver", values, names), values)


def test_a_value_that_is_not_well_formed_is_an_error() -> None:
    unsorted = adapter._Json.Json_Obj(adapter._seq([(adapter._text("b"), adapter.to_json(1)), (adapter._text("a"), adapter.to_json(1))]))
    for constructor, given in (("EnumOf", ()), ("RequiredOf", ()), ("UniqueOk", ()), ("BoundOk", ("minimum", 0)), ("NamesOver", (True,))):
        with pytest.raises(KernelRefused) as raised:
            adapter.build(constructor, [unsorted], *given)
        assert raised.value.error == "NotWellFormed"


# --- the differential test -----------------------------------------------------------------------

SEEDS = range(40)


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def scalar(rng: random.Random) -> Any:
    return rng.choice([None, True, False, 0, 1, 1.0, 2, -3, 2.5, "a", "b", "", "ab"])


@pytest.mark.parametrize("seed", SEEDS)
def test_an_emitted_enum_is_the_one_the_constructor_returns(seed: int, make_ctx: Any) -> None:
    rng = random.Random(seed)
    pool = [scalar(rng) for _ in range(rng.randint(1, 4))]
    documents = [rng.choice(pool) for _ in range(rng.randint(4, 12))] * rng.randint(2, 4)  # each value in two or more documents
    scalars = scalars_of(view(documents))
    decision = decide_enum(scalars, type_constraint(scalars)[0], make_ctx())  # type: ignore[index]
    if not decision.closed:
        return
    built = build("EnumOf", documents)
    assert list(built) == [decision.keyword]
    if decision.keyword == "const":
        assert adapter.to_json(built["const"]) == adapter.to_json(decision.value)
    else:  # the same values; the Value_Inferrer lists them in canonical order, the constructor as first seen
        emitted, reference = ([adapter.to_json(value) for value in held] for held in (decision.value, built["enum"]))
        assert len(emitted) == len(reference) and all(value in reference for value in emitted)
    assert accepted({decision.keyword: decision.value}, documents)


@pytest.mark.parametrize("seed", SEEDS)
def test_an_emitted_required_list_is_the_one_the_constructor_returns(seed: int) -> None:
    rng = random.Random(seed)
    keys = ["a", "b", "c", "d", "é", ""]
    always = [key for key in keys if rng.random() < 0.4]
    documents = [{key: rng.randint(0, 3) for key in keys if key in always or rng.random() < 0.5} for _ in range(rng.randint(1, 8))]
    required = list(presence(view(documents)).required)
    assert build("RequiredOf", documents) == {"required": required}  # both in code-point order of the keys
    assert accepted({"required": required}, documents)


def quantities(family: str, rng: random.Random) -> tuple[list[Any], list[Any]]:
    """Observed values of the family's type, repeated so that a bound pays, and the quantity of each."""
    n = rng.randint(2, 6)
    if family == "number":
        values = [rng.choice([rng.randint(-5, 300), rng.randint(0, 9), rng.randint(0, 40) / 4]) for _ in range(n)] * 25
        return values, values
    sizes = [rng.randint(0, 9) for _ in range(n)] * 25
    if family == "length":
        return ["x" * size for size in sizes], sizes
    if family == "items":
        return [[0] * size for size in sizes], sizes
    return [{f"k{index}": 0 for index in range(size)} for size in sizes], sizes


@pytest.mark.parametrize("family", sorted(QUANTITY_KEYWORDS))
@pytest.mark.parametrize("seed", SEEDS)
def test_an_emitted_bound_is_one_the_constructor_returns(seed: int, family: str, make_ctx: Any) -> None:
    values, observed = quantities(family, random.Random(seed))
    for decision in decide_bounds(observed, list(range(len(observed))), family, make_ctx()):
        if decision.limit is not None:
            assert build("BoundOk", values, decision.keyword, decision.limit) == {decision.keyword: decision.limit}


def test_the_differential_test_sees_every_keyword(make_ctx: Any) -> None:
    """The generated sets do produce the keywords compared above: each bound keyword, ``const`` and ``enum``."""
    seen: set[str] = set()
    for family in QUANTITY_KEYWORDS:
        for seed in SEEDS:
            _, observed = quantities(family, random.Random(seed))
            seen |= {d.keyword for d in decide_bounds(observed, list(range(len(observed))), family, make_ctx()) if d.limit is not None}
    for seed in SEEDS:
        rng = random.Random(seed)
        pool = [scalar(rng) for _ in range(rng.randint(1, 4))]
        documents = [rng.choice(pool) for _ in range(rng.randint(4, 12))] * rng.randint(2, 4)
        scalars = scalars_of(view(documents))
        decision = decide_enum(scalars, type_constraint(scalars)[0], make_ctx())  # type: ignore[index]
        seen |= {decision.keyword} if decision.closed else set()
    assert seen == {keyword for pair in QUANTITY_KEYWORDS.values() for keyword in pair} | {"const", "enum"}
