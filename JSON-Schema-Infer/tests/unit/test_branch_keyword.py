"""``branch_keyword``: the one place that decides between ``oneOf`` and ``anyOf`` (task 51.5)."""

from __future__ import annotations

from typing import Any

import pytest

from jsinfer.io import emit
from jsinfer.io.emit import SchemaEmitter, branch_keyword
from jsinfer.io.load import SchemaLoader
from jsinfer.kernel import adapter


def node(schema: Any) -> Any:
    return SchemaLoader().load(schema).root


def closed(*names: str) -> dict[str, Any]:
    return {"type": "object", "properties": dict.fromkeys(names, {"type": "integer"}), "required": list(names), "additionalProperties": False}


def tagged(tag: Any) -> dict[str, Any]:
    return {"type": "object", "properties": {"kind": {"const": tag}, "x": {}}, "required": ["kind"]}


def keyword(*schemas: Any, defs: dict[str, Any] | None = None) -> str:
    return branch_keyword([node(schema) for schema in schemas], {name: node(entry) for name, entry in (defs or {}).items()})


def test_closed_branches_with_distinct_required_fields_are_one_of() -> None:
    assert keyword(closed("a", "b"), closed("a", "c")) == "oneOf"
    assert keyword(closed("a"), closed("b"), closed("c")) == "oneOf"


def test_branches_that_fix_a_common_required_field_to_other_values_are_one_of() -> None:
    assert keyword(tagged("a"), tagged("b"), tagged(1)) == "oneOf"
    assert keyword(tagged(1), tagged(1.0)) == "anyOf"  # one value


def test_open_branches_are_any_of() -> None:
    opened = [{key: value for key, value in closed(*names).items() if key != "additionalProperties"} for names in (("a", "b"), ("a", "c"))]
    assert keyword(*opened) == "anyOf"


def test_one_pair_that_is_not_disjoint_is_enough_for_any_of() -> None:
    assert keyword(closed("a"), closed("b"), closed("a")) == "anyOf"
    assert keyword(tagged("a"), tagged("b"), {"type": "string"}) == "anyOf"  # a branch for another type: a mixed node


def test_a_reference_branch_is_any_of() -> None:
    defs = {"c": closed("c")}
    assert keyword(closed("a"), {"$ref": "#/$defs/c"}, defs=defs) == "anyOf"
    assert keyword(closed("a"), closed("b"), defs=defs) == "oneOf"


def test_branches_outside_the_kernel_fragment_are_any_of() -> None:
    outside = node(closed("b"))
    outside.kw["properties"]["b"].kw["multipleOf"] = 2  # a keyword of the draft the Kernel gives no meaning to
    with pytest.raises(adapter.KernelUnsupported):
        adapter.to_root(SchemaEmitter().layout(outside)[0])
    assert branch_keyword([node(closed("a")), outside]) == "anyOf"
    assert branch_keyword([node(closed("a")), node(closed("b"))]) == "oneOf"


def test_every_pair_is_asked_in_canonical_order_until_one_is_refused(monkeypatch: pytest.MonkeyPatch) -> None:
    asked: list[tuple[str, str]] = []
    answers = {("/anyOf/0", "/anyOf/2"): False}

    def disjoint(root: Any, first: str, second: str) -> bool:
        asked.append((first, second))
        return answers.get((first, second), True)

    monkeypatch.setattr(adapter, "disjoint", disjoint)
    branches = [node(closed(name)) for name in "abcd"]
    assert branch_keyword(branches) == "anyOf"
    assert asked == [("/anyOf/0", "/anyOf/1"), ("/anyOf/0", "/anyOf/2")]
    asked.clear()
    answers.clear()
    assert branch_keyword(branches) == "oneOf"
    assert asked == [(f"/anyOf/{i}", f"/anyOf/{j}") for j in range(4) for i in range(j)]


def test_no_other_code_writes_the_keyword_of_a_variant_list() -> None:
    """The analyzer takes the keyword from ``branch_keyword``; it holds no test of its own for disjointness."""
    import inspect

    from jsinfer.structure import analyzer

    source = inspect.getsource(analyzer._settle_variants)
    assert "branch_keyword(branches)" in source and analyzer.branch_keyword is emit.branch_keyword
