"""Naive_Merge over documents and over a view (tasks 16.1 and 16.2)."""

from __future__ import annotations

import itertools
import json
import random
from functools import reduce
from typing import Any

import pytest

from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, SchemaNode, node_from_document, walk
from jsinfer.core.views import FlagSet, root_view
from jsinfer.io.emit import SCHEMA_URI, SchemaEmitter
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.pipeline.naive_merge import KEYWORDS, join, naive_merge, naive_merge_bytes, naive_node, naive_of


def form(node: SchemaNode) -> Any:
    """A schema as it is written: the emitted layout, without the `$schema` of the root object."""
    document = SchemaEmitter().layout(node)[0]
    return {key: value for key, value in document.items() if key != "$schema"} if isinstance(document, dict) else document


def merged(documents: list[Any], **options: Any) -> Any:
    return form(naive_merge(documents, **options).root)


def test_the_schema_of_one_value() -> None:
    assert form(naive_of(None)) == {"type": "null"}
    assert form(naive_of(True)) == {"type": "boolean"}
    assert form(naive_of("s")) == {"type": "string"}
    assert form(naive_of(1.5)) == {"type": "number"}
    assert form(naive_of({})) == {"type": "object", "properties": {}, "required": []}
    assert form(naive_of([])) == {"type": "array"}
    assert form(naive_of({"b": [1, "x"], "a": None})) == {
        "type": "object",
        "properties": {"b": {"type": "array", "items": {"type": ["integer", "string"]}}, "a": {"type": "null"}},
        "required": ["a", "b"],
    }


def test_a_single_document() -> None:
    assert merged([{"a": 1}]) == {"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}
    assert merged([7]) == {"type": "integer"} and merged([[]]) == {"type": "array"}


def test_integers_with_a_zero_fraction_and_never_both_number_types() -> None:
    assert merged([1, 1.0, 1e3, -0.0, 2**70]) == {"type": "integer"}
    assert merged([1, 1.5]) == {"type": "number"} and merged([1.5, 1]) == {"type": "number"} and merged([0.5, 2.5]) == {"type": "number"}
    assert merged([{"n": 1}, {"n": 1.0}, {"n": 1e3}])["properties"]["n"] == {"type": "integer"}
    assert merged([{"n": 1}, {"n": 2.5}, {"n": "x"}])["properties"]["n"] == {"type": ["number", "string"]}
    assert merged([True, 1]) == {"type": ["boolean", "integer"]}


def test_a_field_absent_from_one_object_is_not_required_and_null_counts_as_present() -> None:
    assert merged([{"a": 1, "b": 2}, {"a": 3}]) == {"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}}, "required": ["a"]}
    assert merged([{"a": 1, "b": None}, {"a": None, "b": "x"}]) == {
        "type": "object", "properties": {"a": {"type": ["null", "integer"]}, "b": {"type": ["null", "string"]}}, "required": ["a", "b"],
    }  # fmt: skip
    assert merged([{"a": 1}, {"b": 1}, {}])["required"] == [] and merged([{}, {}]) == {"type": "object", "properties": {}, "required": []}


def test_mixed_scalar_array_and_object_values_at_one_path_stand_side_by_side() -> None:
    assert merged([{"v": 1}, {"v": [1, "a"]}, {"v": {"k": None}}, {"v": None}])["properties"]["v"] == {
        "type": ["null", "integer", "array", "object"],
        "properties": {"k": {"type": "null"}},
        "required": ["k"],
        "items": {"type": ["integer", "string"]},
    }
    # A side that holds no object leaves the other side's `required` as it is.
    assert merged([{"a": 1}, 5, "s"]) == {"type": ["integer", "string", "object"], "properties": {"a": {"type": "integer"}}, "required": ["a"]}


def test_arrays() -> None:
    assert merged([[], [], []]) == {"type": "array"}
    assert merged([{"t": []}, {"t": []}])["properties"]["t"] == {"type": "array"}
    assert merged([[], [1], [None, "x"]]) == {"type": "array", "items": {"type": ["null", "integer", "string"]}}
    assert merged([[[1], []], [[2.5]]]) == {"type": "array", "items": {"type": "array", "items": {"type": "number"}}}
    assert merged([[{"a": 1}, {"a": 2, "b": 3}], [{"a": 4}]])["items"]["required"] == ["a"]


def test_only_the_four_keywords_are_used_and_the_bytes_name_the_draft() -> None:
    documents = [{"a": [1, {"b": None}], "c": "x"}, {"a": [], "d": 1.5}, [1], None]
    model = naive_merge(documents)
    assert all(set(node.kw) <= set(KEYWORDS) for _, node in walk(model.root))
    written = json.loads(naive_merge_bytes(documents))
    assert written["$schema"] == SCHEMA_URI and {k: v for k, v in written.items() if k != "$schema"} == form(model.root)
    validator = Validator()
    assert validator.meta_errors(written, "2020-12") == []
    compiled = validator.compile(written)
    assert all(validator.is_valid(compiled, document) for document in documents)


DOCUMENTS: list[Any] = [
    {"id": 1, "name": "ada", "tags": ["x", "y"], "geo": {"lat": 1.5, "lon": -2}},
    {"id": 2.0, "name": None, "tags": [], "extra": {"deep": [[1], [2.5, None]]}},
    {"id": "three", "geo": {"lat": 1}},
    [1, "x", [True, {"deep": 1e3}]],
    "ada",
    {},
    7,
    None,
]


def test_the_join_is_associative_commutative_and_idempotent() -> None:
    schemas = [naive_of(document) for document in DOCUMENTS]
    for a, b, c in itertools.product(schemas[:6], repeat=3):
        assert form(join(a, b)) == form(join(b, a))
        assert form(join(join(a, b), c)) == form(join(a, join(b, c)))
    for a in schemas:
        assert form(join(a, a)) == form(a)


def test_the_join_changes_neither_argument_and_shares_no_node_with_them() -> None:
    a, b = naive_of(DOCUMENTS[0]), naive_of(DOCUMENTS[1])
    before = (json.dumps(form(a)), json.dumps(form(b)))
    result = join(a, b)
    assert (json.dumps(form(a)), json.dumps(form(b))) == before
    ids = {node.nid for _, node in walk(result)}
    assert ids.isdisjoint({node.nid for _, node in walk(a)} | {node.nid for _, node in walk(b)})


@pytest.mark.parametrize(("chunk_size", "workers"), [(1, 1), (3, 1), (1000, 1), (2, 2), (1, 3)])
def test_the_result_does_not_depend_on_the_chunking_the_workers_or_the_order(chunk_size: int, workers: int) -> None:
    reference = naive_merge(DOCUMENTS, 1000)
    assert naive_merge(DOCUMENTS, chunk_size, workers) == reference
    assert naive_merge_bytes(DOCUMENTS, chunk_size, workers) == naive_merge_bytes(DOCUMENTS)
    for seed in range(4):
        shuffled = list(DOCUMENTS)
        random.Random(seed).shuffle(shuffled)
        assert naive_merge_bytes(shuffled, chunk_size, workers) == naive_merge_bytes(DOCUMENTS)


def test_an_empty_collection_has_no_schema() -> None:
    with pytest.raises(ValueError, match="empty collection"):
        naive_merge([])


def test_the_layout_is_the_kernels() -> None:
    """Conformance check (b) on hand-built collections; Property 62 does it on generated ones."""
    for documents in (DOCUMENTS, [{}], [[]], [None], [[], [[]]], [{"a": {}}, {"a": []}, {"a": None}], [1, 1.5], [{"n": 1.0}, {"n": 2**70}]):
        ours = adapter.strip(adapter.to_root(naive_merge(documents, 3)))
        theirs = reduce(adapter.join, [adapter.naive_of(adapter.to_json(document)) for document in documents])
        assert ours == theirs
        for document in documents:
            assert adapter.strip(adapter.to_root(SchemaModel(naive_of(document)))) == adapter.naive_of(adapter.to_json(document))


# --- 16.2 over a view ------------------------------------------------------------------------


def of_view(documents: list[Any], chunk_size: int = 3, flags: FlagSet | None = None) -> Any:
    return form(naive_node(root_view(build_store(documents, chunk_size), flags or FlagSet())))


@pytest.mark.parametrize(
    "documents",
    [DOCUMENTS, [{"a": 1}], [1, 1.0, 1e3], [1, 2.5], [{}], [[]], [[], []], [None], [{"a": None}, {}], [[{"a": 1}, {"a": 2, "b": 3}], [{"a": 4}]],
     [{"v": 1}, {"v": [1, "a"]}, {"v": {"k": None}}], [{"a": {"b": {"c": [[], [1.5]]}}}, {"a": {"b": {}}}], ["s", True, 0]],  # fmt: skip
)
def test_the_view_gives_the_schema_of_the_documents(documents: list[Any]) -> None:
    expected = merged(documents)
    for chunk_size in (1, 2, 1000):
        assert of_view(documents, chunk_size) == expected
    assert SchemaModel(node_from_document(of_view(documents))) == naive_merge(documents)


def test_a_flagged_document_counts_on_neither_side() -> None:
    for flagged in range(len(DOCUMENTS)):
        flags = FlagSet()
        flags.flag_document(flagged)
        rest = [document for index, document in enumerate(DOCUMENTS) if index != flagged]
        assert of_view(DOCUMENTS, 3, flags) == merged(rest)
    # Flagging the one object that lacks a key makes the key required.
    documents = [{"a": 1, "b": 2}, {"a": 3}, {"a": 4, "b": 5}]
    flags = FlagSet()
    flags.flag_document(1)
    assert of_view(documents, 2, flags)["required"] == ["a", "b"] and of_view(documents)["required"] == ["a"]


def test_an_empty_view_gives_the_empty_schema() -> None:
    store = build_store(DOCUMENTS, 3)
    flags = FlagSet()
    root = root_view(store, flags)
    assert form(naive_node(root.child_key("absent"))) == {}
    for index in range(len(DOCUMENTS)):
        flags.flag_document(index)
    assert form(naive_node(root_view(store, flags))) == {}
    assert isinstance(naive_node(root.child_key("absent")), SchemaNode)


def test_the_schema_of_a_descendant_view() -> None:
    root = root_view(build_store(DOCUMENTS, 3), FlagSet())
    assert form(naive_node(root.child_key("geo"))) == merged([{"lat": 1.5, "lon": -2}, {"lat": 1}])
    assert form(naive_node(root.child_key("tags").elements())) == {"type": "string"}
    assert form(naive_node(root.child_key("id"))) == {"type": ["integer", "string"]}
    assert form(naive_node(root.elements(2))) == merged([[True, {"deep": 1e3}]])
