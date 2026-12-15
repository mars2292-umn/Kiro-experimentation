"""Property 8: Relaxation monotonicity (Requirement 3.5).

A generated schema is taken through a sequence of entries of the relaxation
table, each drawn among all the candidates of a failing Constraint and not
only the one a run would select. After each:

- every value accepted before is accepted after, by the Validator, over the
  documents and a set of further values;
- the Kernel's Widening check accepts the change, unless the candidate holds
  a re-induced Pattern or adds a property a Pattern of the schema governs;
- no value of the failure group fails at the changed Constraint any more.

Edits that narrow the schema (a change inside a ``not``, a removal inside a
``oneOf`` branch without the conversion) are injected, and the Widening
check must refuse them.
"""

from __future__ import annotations

from typing import Any

import pytest
from hypothesis import HealthCheck, assume, event, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.core.views import FlagSet
from jsinfer.decide import relax
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.ingest import DocumentStore
from jsinfer.io.validator import CompileError, Validator
from jsinfer.kernel import adapter as kernel
from jsinfer.pipeline.soundness import validate_pass
from tests.strategies import json_values, kernel_models_with_values, kernel_schema_documents

# Keywords that reject a string, each with one such string: inside a `not` or a `oneOf` branch, removing one narrows.
TIGHT = {"maxLength": (2, "abc"), "pattern": ("^a", "zz"), "format": ("date", "zz"), "const": ("a", "zz"), "enum": (["a"], "zz"), "minLength": (3, "zz")}


def any_string(strings: Any) -> str:
    """A stub inducer: a Pattern that matches every string."""
    return "^" if len(strings) % 2 else ""


def verdicts(validator: Validator, model: SchemaModel, values: list[Any]) -> list[bool]:
    compiled = validator.compile(SchemaEmitter().layout(model)[0])
    return [validator.is_valid(compiled, value) for value in values]


# Feature: json-schema-inference, Property 8: Relaxation monotonicity
@settings(suppress_health_check=[HealthCheck.function_scoped_fixture, HealthCheck.filter_too_much, HealthCheck.too_slow])
@given(case=kernel_models_with_values(), more=st.lists(json_values(max_leaves=4, max_depth=3), max_size=5), data=st.data())
def test_a_relaxation_loses_no_accepted_document(all_techniques: dict, make_ctx: Any, case: Any, more: list[Any], data: st.DataObject) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"workers": 1}, None))
    model, _, value, _ = case
    values = [value, *more]
    docs = DocumentStore.of([canonical_bytes(held) for held in values])
    try:
        before = verdicts(ctx.validator, model, values)
    except CompileError:
        assume(False)
    for _ in range(data.draw(st.integers(1, 4), label="steps")):
        result = validate_pass(model, docs, FlagSet(), ctx)[0]
        if not result.groups:
            break
        group = data.draw(st.sampled_from(result.groups), label="group")
        offered = relax.candidates(group, model, ctx, inducer=any_string)
        assert offered[-1].kind == relax.REMOVE and [c.order_key for c in offered] == sorted(c.order_key for c in offered)
        chosen = data.draw(st.sampled_from(offered), label="candidate")
        changed = SchemaModel(chosen.root)
        after = verdicts(ctx.validator, changed, values)
        assert all(now for was, now in zip(before, after, strict=True) if was)
        widening = kernel.widens(kernel.to_root(model), kernel.to_root(changed))
        # The check cannot see which Patterns match an added property's name, so beside `patternProperties` it may refuse one.
        assert widening or chosen.reinduced or any("patternProperties" in node.kw for _, node in model.nodes())
        event(f"{group.keyword}: {'b' if not widening else 'a'}{' re-induced' if chosen.reinduced else ''}")
        if chosen.kind == relax.REMOVE:
            assert widening
        assert relax.still_failing(group, changed, ctx) is None or group.keyword not in ("anyOf", "oneOf", "not", "contains")
        assert not [
            left for left in validate_pass(changed, docs, FlagSet(), ctx)[0].groups
            if (left.nid, left.keyword, left.item) == (group.nid, group.keyword, group.item)
            and {repr(failure) for failure in left.failures} & {repr(failure) for failure in group.failures}
        ]  # fmt: skip
        model, before = changed, after


@given(kernel_schema_documents(depth=2), st.sampled_from(sorted(TIGHT)), st.sampled_from(["not", "oneOf", "if"]))
def test_an_edit_that_narrows_is_refused(beside: Any, keyword: str, where: str) -> None:
    tight, rejected = TIGHT[keyword]

    if isinstance(beside, dict):
        beside = {key: value for key, value in beside.items() if key not in ("$id", "$schema")}
    bare = {name: value for name, value in beside.items() if name != "$defs"} if isinstance(beside, dict) else beside
    defs = beside.get("$defs") if isinstance(beside, dict) else None

    def whole(inner: dict[str, Any]) -> Any:
        guarded = {"not": {"not": inner}, "oneOf": {"oneOf": [inner, {"type": "string"}]}, "if": {"if": inner, "then": False}}[where]
        return {"anyOf": [bare, True], "properties": {"p": guarded}, **({"$defs": defs} if defs is not None else {})}

    old, new = whole({"type": "string", keyword: tight}), whole({"type": "string"})
    roots = [kernel.to_root(old), kernel.to_root(new)]
    assert not kernel.widens(*roots)
    assert not kernel.is_monotone(roots[0], f"/properties/p/{where}{'/0' if where == 'oneOf' else ''}/{keyword}")
    validator, value = Validator(), {"p": rejected}
    try:
        before, after = (verdicts(validator, SchemaModel(node_from_document(document)), [value])[0] for document in (old, new))
    except CompileError:
        return  # the schema beside it holds a Pattern the Validator cannot compile
    assert before and not after


@pytest.mark.parametrize("keyword", sorted(TIGHT))
def test_each_tight_keyword_rejects_its_string(keyword: str) -> None:
    tight, rejected = TIGHT[keyword]
    assert verdicts(Validator(), SchemaModel(node_from_document({keyword: tight})), [rejected]) == [False]
