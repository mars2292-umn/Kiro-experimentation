"""The shared Hypothesis strategies generate what they say (task 11.9)."""

from __future__ import annotations

import json
from collections import Counter
from typing import Any
from urllib.parse import unquote

from hypothesis import given, settings
from hypothesis import strategies as st

from jsinfer.core.jsonvalue import jtype
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_from_document, node_to_document, walk
from jsinfer.kernel import adapter
from jsinfer.values import patterns
from tests import strategies
from tests.strategies import (
    VALUE_KINDS,
    document_collections,
    json_values,
    kernel_models_with_values,
    schema_models,
    supported_schema_documents,
)


class Oracle:
    def satisfies_format(self, fmt: str, text: str) -> bool:
        return True

    def matches_pattern(self, pattern: str, text: str) -> bool:
        return True


@given(json_values())
def test_json_values_are_json_with_distinct_keys(value: Any) -> None:
    jtype(value)
    text = json.dumps(value, ensure_ascii=False)
    seen: list[int] = []
    json.loads(text, object_pairs_hook=lambda pairs: seen.append(len(pairs) - len(dict(pairs))) or dict(pairs))
    assert not any(seen)


@given(document_collections(), document_collections(min_size=2, max_size=3))
def test_collections_have_the_size_asked_for_and_can_be_stored(documents: list[Any], small: list[Any]) -> None:
    assert 1 <= len(documents) <= 8 and 2 <= len(small) <= 3
    store = build_store(documents, 3)
    assert store.n_docs == len(documents) and build_store(documents, 1).same_as(store)


def _references(model: SchemaModel) -> list[str]:
    return [node.kw["$ref"] for _, node in walk(model.root) if node.boolean is None and "$ref" in node.kw]


FORMS: Counter[str] = Counter()


@settings(max_examples=300)
@given(schema_models(), supported_schema_documents())
def test_schema_models_are_fully_supported_and_their_references_resolve(model: SchemaModel, document: Any) -> None:
    assert isinstance(model, SchemaModel) and model.fully_supported and model == model
    assert SchemaModel(node_from_document(node_to_document(model.root))) == model
    for held in (model, SchemaModel(node_from_document(document))):
        for reference in _references(held):
            assert reference == "#" or reference.startswith("#/")
            held.resolve(unquote(reference[1:]))  # raises KeyError when it does not resolve within the document
            FORMS["#" if reference == "#" else reference.split("/")[1]] += 1
        FORMS["boolean" if held.root.boolean is not None else "object"] += 1


def test_every_form_of_local_reference_and_both_kinds_of_root_are_generated() -> None:
    test_schema_models_are_fully_supported_and_their_references_resolve()
    assert all(FORMS[form] > 0 for form in ("#", "properties", "$defs", "boolean", "object")), FORMS


VERDICTS: Counter[tuple[str, bool]] = Counter()


@settings(max_examples=400)
@given(kernel_models_with_values())
def test_kernel_models_are_guarded_fragment_documents_with_a_value(case: tuple[SchemaModel, Any, Any, str]) -> None:
    model, document, value, kind = case
    assert kind in VALUE_KINDS and node_to_document(model.root) == document
    for reference in _references(model):
        assert reference.startswith("#/$defs/") and reference != "#"
    root = adapter.to_root(document)  # raises KernelUnsupported for a document outside the fragment or not Guarded
    verdict = adapter.check(root, adapter.to_json(value), adapter.oracles(Oracle()))
    VERDICTS[(kind, verdict is None)] += 1


def test_each_kind_of_value_is_generated_and_both_verdicts_occur() -> None:
    test_kernel_models_are_guarded_fragment_documents_with_a_value()
    for kind in VALUE_KINDS:
        assert VERDICTS[(kind, True)] + VERDICTS[(kind, False)] > 20, VERDICTS
    assert VERDICTS[("rejected", False)] > 0 and VERDICTS[("mutated", False)] > 0
    accepted, total = VERDICTS[("accepted", True)], VERDICTS[("accepted", True)] + VERDICTS[("accepted", False)]
    # "Likely": most values built to fit are accepted. They are not compared with the arbitrary values:
    # many generated schemas accept nearly everything, so on a random draw either rate can be the higher.
    assert accepted / total > 0.5, VERDICTS


# --- Patterns ----------------------------------------------------------------------------------


@given(st.data())
def test_a_member_string_is_in_the_language_of_its_ast(data: st.DataObject) -> None:
    ast = data.draw(strategies.pattern_asts())
    member = data.draw(strategies.member_strings(ast))
    assert patterns.match(ast, member) is not None, (patterns.print_pattern(ast), member)
    assert strategies.nullable(ast) == (patterns.match(ast, "") is not None)
    assert patterns.parse_pattern(patterns.print_pattern(ast)) is not None  # inside the fragment's limits


def test_the_backtracking_budget_refuses_what_a_backtracking_engine_cannot_finish() -> None:
    nested = patterns.parse_pattern("^(?:(?:(?:[a-r]{0,2})*)+[A-Z]{17,300})$(?!\\n)")
    flat = patterns.parse_pattern("^(?:[a-z]{0,1000}[0-9]{2})$(?!\\n)")
    assert nested is not None and flat is not None
    assert strategies.backtracking_steps(nested, "a" * 17) is None
    assert strategies.backtracking_steps(nested, "a") is not None
    steps = strategies.backtracking_steps(flat, "a" * 900 + "!")
    assert steps is not None and steps < strategies.BACKTRACKING_BUDGET
    assert strategies.backtracking_steps(flat, "a" * 900 + "!", budget=100) is None
