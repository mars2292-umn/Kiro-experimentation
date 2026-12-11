"""Property 62: the adapter and the pipeline conform to the Kernel (Requirements 36.4, 36.5, 39.6).

This test covers the clauses that need only the adapter and the Kernel:

- a JSON value converted to the Kernel and back is the same value, by
  Number_Value: a number with a zero fraction comes back as an ``int``, and
  every other value comes back identical, type for type;
- a Guarded schema document of the Kernel_Fragment converted to the Kernel
  and back is equal under the equality of Requirement 2 criterion 7, and the
  Kernel accepts or rejects any value against it without an error;
- a document with a construct the Kernel cannot hold, or with an unguarded
  cycle of references, raises ``KernelUnsupported`` naming the construct and
  its JSON Pointer;
- the fold of ``Join`` over ``NaiveOf`` is the same schema for every order
  and every chunking of a collection, and it accepts every document of it.

- a Schema_Model of the Kernel_Fragment converted to the Kernel and back is
  an equal model, and a model in the full grammar that is outside the
  fragment raises ``KernelUnsupported`` naming the construct and its pointer
  in the emitted document;
- the Schema_Emitter's output, loaded back and converted, is the ``Root`` of
  the model's canonical form (``tests.conformance.canonical_root``, a
  stand-in until the Kernel holds ``Canon``).

- the pipeline's ``naive_merge`` of a collection, converted with the adapter,
  is the Kernel's fold of ``Join`` over ``NaiveOf`` of the same values, for a
  permutation of the documents and for a split into chunks, and
  ``naive_node`` over the collection's root view gives the same schema
  (conformance check (b)).

A later task adds the Pattern clause to this same test (61).
"""

from __future__ import annotations

import json
from functools import reduce
from typing import Any

import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.kernel.adapter import KernelUnsupported
from jsinfer.pipeline.naive_merge import naive_merge, naive_node
from tests.conformance import canonical_root
from tests.strategies import (
    json_values,
    kernel_schema_documents,
    supported_schema_documents,
    unguarded_schema_documents,
    unsupported_schema_documents,
)

_ONE = ("additionalProperties", "propertyNames", "items", "contains", "not", "if", "then", "else")
_MANY = ("prefixItems", "anyOf", "oneOf", "allOf")
_KEYED = ("properties", "patternProperties", "$defs")


def by_number_value(value: Any) -> Any:
    """The value with every number that has a zero fraction written as an ``int``."""
    if isinstance(value, float) and value.is_integer():
        return int(value)
    if isinstance(value, list):
        return [by_number_value(item) for item in value]
    if isinstance(value, dict):
        return {key: by_number_value(member) for key, member in value.items()}
    return value


def identical(a: Any, b: Any) -> bool:
    """Equal with equal types at every depth, so that ``1`` is neither ``True`` nor ``1.0``."""
    if type(a) is not type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(identical(x, y) for x, y in zip(a, b, strict=True))
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(identical(a[key], b[key]) for key in a)
    return a == b


def as_set(values: list[Any]) -> list[str]:
    return sorted({json.dumps(by_number_value(value), sort_keys=True) for value in values})


def model_form(doc: Any) -> Any:
    """A schema document in a form that is the same for documents equal under Requirement 2 criterion 7.

    `required`, `enum`, `type` and each `dependentRequired` list are sets,
    `$schema` is left out, numbers compare by Number_Value, and an empty
    `$defs` is no `$defs`.
    """
    if not isinstance(doc, dict):
        return doc
    out: dict[str, Any] = {}
    for key, value in doc.items():
        if key == "$schema" or (key == "$defs" and not value):
            continue
        if key in _ONE:
            out[key] = model_form(value)
        elif key in _MANY:
            out[key] = [model_form(schema) for schema in value]
        elif key in _KEYED:
            out[key] = {name: model_form(schema) for name, schema in value.items()}
        elif key == "type":
            out[key] = sorted({value} if isinstance(value, str) else set(value))
        elif key in ("required", "enum"):
            out[key] = as_set(value)
        elif key == "dependentRequired":
            out[key] = {name: as_set(needed) for name, needed in value.items()}
        else:
            out[key] = by_number_value(value)
    return out


class NoOracle:
    """A Naive_Merge schema holds no `format` and no `pattern`, so no oracle is asked."""

    def satisfies_format(self, fmt: str, text: str) -> bool:
        raise AssertionError("the format oracle was asked")

    matches_pattern = satisfies_format


class AnyOracle:
    """A fixed function of its arguments, as an oracle must be."""

    def satisfies_format(self, fmt: str, text: str) -> bool:
        return (len(fmt) + len(text)) % 2 == 0

    matches_pattern = satisfies_format


VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)
EMITTER = SchemaEmitter()


def fold(schemas: list[Any]) -> Any:
    return reduce(adapter.join, schemas)


# Feature: json-schema-inference, Property 62: The adapter and the pipeline conform to the Kernel
@given(
    value=json_values(),
    document=kernel_schema_documents(),
    outside=unsupported_schema_documents(),
    cyclic=unguarded_schema_documents(),
    collection=st.lists(json_values(max_leaves=6, max_depth=4), min_size=1, max_size=6),
    full=supported_schema_documents(),
    data=st.data(),
)
def test_the_adapter_and_the_pipeline_conform_to_the_kernel(
    value: Any,
    document: Any,
    outside: tuple[Any, str, str],
    cyclic: tuple[Any, str, str],
    collection: list[Any],
    full: Any,
    data: st.DataObject,
) -> None:
    # A value converted to the Kernel and back.
    held = adapter.to_json(value)
    assert adapter._K.WellFormedValue(held) is True
    back = adapter.from_json(held)
    assert identical(back, by_number_value(value))
    assert adapter.to_json(back) == held

    # A Guarded document of the Kernel_Fragment converted to the Kernel and back.
    root = adapter.to_root(document)
    again = adapter.from_root(root)
    assert model_form(again) == model_form(document)
    assert adapter.to_root(again) == root
    assert adapter.keyword_count(root) >= 0
    assert adapter.widens(root, root) is True
    verdict = adapter.check(root, held, adapter.oracles(AnyOracle()))
    assert verdict is None or (len(verdict) == 2 and all(isinstance(pointer, str) for pointer in verdict))

    # A Schema_Model of the Kernel_Fragment converted to the Kernel and back, and the Schema_Emitter's output.
    if VALIDATOR.meta_errors(document, "2020-12") == []:  # the strategy writes a few values no schema may hold
        model = SchemaModel(node_from_document(document))
        assert adapter.to_root(model) == adapter.to_root(EMITTER.layout(model)[0])
        assert adapter.model_from_root(adapter.to_root(model)) == model
        loaded = LOADER.load(EMITTER.emit(model))
        assert adapter.to_root(loaded) == canonical_root(model)

    # A model in the full grammar: inside the fragment it converts, outside it is refused at the reference.
    full_model = SchemaModel(node_from_document(full))
    self_reference = isinstance(full, dict) and full.get("properties", {}).get("self") == {"$ref": "#"}
    pointer_reference = isinstance(full, dict) and str(full.get("items", {}).get("$ref", "") if isinstance(full.get("items"), dict) else "").startswith("#/properties/")
    if self_reference or pointer_reference:
        with pytest.raises(KernelUnsupported) as raised:
            adapter.to_root(full_model)
        # The adapter reads the keywords of a schema object in code-point order: `items` before `properties`.
        assert raised.value.construct == "$ref"
        assert raised.value.pointer == ("/items/$ref" if pointer_reference else "/properties/self/$ref")
    else:
        assert adapter.to_root(full_model) == adapter.to_root(EMITTER.layout(full_model)[0])

    # A document the Kernel cannot hold.
    unsupported, pointer, construct = outside
    with pytest.raises(KernelUnsupported) as raised:
        adapter.to_root(unsupported)
    assert (raised.value.pointer, raised.value.construct) == (pointer, construct)

    unguarded, entry, target = cyclic
    with pytest.raises(KernelUnsupported) as raised:
        adapter.to_root(unguarded)
    assert raised.value.pointer == "/$defs/" + entry.replace("~", "~0").replace("/", "~1")  # a pointer, not a URI fragment
    assert raised.value.construct == f"$ref to #/$defs/{target} on an unguarded cycle"

    # The Kernel side of Naive_Merge: one schema for every order and chunking.
    schemas = [adapter.naive_of(adapter.to_json(doc)) for doc in collection]
    merged = fold(schemas)
    assert fold(data.draw(st.permutations(schemas), label="order")) == merged
    cuts = sorted(data.draw(st.sets(st.integers(1, len(schemas) - 1)), label="cuts")) if len(schemas) > 1 else []
    chunks = [schemas[start:stop] for start, stop in zip([0, *cuts], [*cuts, len(schemas)], strict=True)]
    assert fold([fold(chunk) for chunk in chunks]) == merged
    oracle = adapter.oracles(NoOracle())
    for doc in collection:
        assert adapter.check(merged, adapter.to_json(doc), oracle) is None
    assert adapter.to_root(adapter.from_root(merged)) == merged

    # The pipeline's Naive_Merge is the Kernel's: over the documents, in another order, in chunks, and over a view.
    chunk_size = data.draw(st.integers(1, len(collection)), label="chunk size")
    ours = naive_merge(collection, chunk_size)
    assert adapter.strip(adapter.to_root(ours)) == merged  # `strip` takes off the `$schema` the emitted form names
    reordered = data.draw(st.permutations(collection), label="document order")
    assert naive_merge(reordered, data.draw(st.integers(1, len(collection)), label="other chunk size")) == ours
    over_view = SchemaModel(naive_node(root_view(build_store(collection, chunk_size), FlagSet())))
    assert over_view == ours and adapter.strip(adapter.to_root(over_view)) == merged
