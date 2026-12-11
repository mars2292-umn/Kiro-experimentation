"""Flattening and the ObservationStore (task 11.3)."""

from __future__ import annotations

import itertools
import random
from typing import Any

import numpy as np
import pytest

from jsinfer.core.jsonvalue import JType, canonical_key
from jsinfer.core.observations import FIELDS, NONE, build_store, flatten_chunk, merge_partials
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT
from jsinfer.core.workers import StageError

OBJ, ARR = (MAPVAL_STEP,), (ELEM_STEP,)

DOCS: list[Any] = [
    {"id": 1, "name": "ada", "tags": ["x", "y"], "geo": {"lat": 1.5, "lon": -2}},
    {"id": 2.0, "name": "é😀", "tags": [], "extra": None},
    [1, "x", [True, {"deep": 1e3}]],
    {"id": 2**70, "name": "ada", "tags": ["x"], "geo": {"lat": 1.5, "lon": 0.1}},
    "ada",
    {"name": "bob", "id": 1.0},
    7,
]


def test_one_row_per_value_in_the_column_of_its_shape() -> None:
    store = build_store(DOCS, 1000)
    assert store.n_docs == 7
    assert sorted(store.columns) == sorted([ROOT, OBJ, ARR, OBJ + OBJ, OBJ + ARR, ARR + ARR, ARR + ARR + OBJ])
    assert len(store.columns[ROOT]) == 7
    assert len(store.columns[OBJ]) == 4 + 4 + 4 + 2
    assert len(store.columns[OBJ + ARR]) == 3
    assert len(store.columns[ARR + ARR + OBJ]) == 1
    assert store.n_observations() == 7 + 14 + 3 + 4 + 3 + 2 + 1


def test_the_fields_of_a_row() -> None:
    store = build_store(DOCS, 3)
    root = store.columns[ROOT]
    assert root.parent.tolist() == [NONE] * 7 and root.doc.tolist() == list(range(7))
    assert root.jtype.tolist() == [JType.OBJECT, JType.OBJECT, JType.ARRAY, JType.OBJECT, JType.STRING, JType.OBJECT, JType.INTEGER]
    assert root.size.tolist() == [4, 4, 3, 4, 3, 2, NONE]
    assert root.key.tolist() == [NONE] * 7 and root.pos.tolist() == [NONE] * 7
    assert [store.values[i] if i >= 0 else None for i in root.value.tolist()] == [None, None, None, None, "ada", None, 7]
    members = store.columns[OBJ]
    first = [row for row in range(len(members)) if members.parent[row] == 0]
    assert [store.keys[members.key[row]] for row in first] == ["id", "name", "tags", "geo"]
    assert members.pos[first].tolist() == [NONE] * 4 and members.doc[first].tolist() == [0] * 4
    elements = store.columns[ARR]
    assert elements.pos.tolist() == [0, 1, 2] and elements.parent.tolist() == [2, 2, 2] and elements.key.tolist() == [NONE] * 3
    for name, kind in FIELDS.items():
        assert getattr(root, name).dtype == kind


def test_the_parent_of_a_nested_row_is_a_row_of_the_parent_column() -> None:
    store = build_store(DOCS, 2)
    for shape in sorted(store.columns):
        column = store.columns[shape]
        if shape:
            above = store.columns[shape[:-1]]
            assert np.all(np.diff(column.parent) >= 0)
            assert np.array_equal(above.doc[column.parent], column.doc)
            wanted = JType.ARRAY if shape[-1] == ELEM_STEP else JType.OBJECT
            assert np.all(above.jtype[column.parent] == wanted)
        assert np.all(np.diff(column.doc) >= 0)
    lat = store.columns[OBJ + OBJ]
    assert [store.keys[k] for k in lat.key.tolist()] == ["lat", "lon", "lat", "lon"]


def test_keys_and_values_are_interned_in_canonical_order() -> None:
    store = build_store(DOCS, 1000)
    assert store.keys == tuple(sorted({"id", "name", "tags", "geo", "lat", "lon", "extra", "deep"}))
    assert list(store.values) == [None, True, -2, 0.1, 1, 1.5, 2, 7, 1000, 2**70, "ada", "bob", "x", "y", "é😀"]
    assert [type(v) for v in store.values[2:10]] == [int, float, int, float, int, int, int, int]
    # 1 and 1.0 are one value; true is another.
    assert store.value_id(1) == store.value_id(1.0) != store.value_id(True)
    assert store.value_id(2.0) == store.value_id(2) and store.value_id(1e3) == store.value_id(1000)
    assert store.value_id("absent") == NONE and store.key_id("absent") == NONE
    assert store.key_id("id") == store.keys.index("id")
    ids = store.columns[OBJ].by_key[store.key_id("id")]
    assert [store.values[i] for i in store.columns[OBJ].value[ids].tolist()] == [1, 2, 2**70, 1]


def test_by_key_lists_the_sorted_rows_of_each_key() -> None:
    column = build_store(DOCS, 2).columns[OBJ]
    by_key = column.by_key
    assert sorted(by_key) == sorted(set(column.key.tolist()))
    for key, rows in by_key.items():
        assert rows.dtype == np.int64 and np.all(np.diff(rows) > 0)
        assert rows.tolist() == [row for row in range(len(column)) if column.key[row] == key]
    assert column.by_key is by_key


@pytest.mark.parametrize(("chunk_size", "workers"), [(1, 1), (3, 1), (1000, 1), (1, 2), (3, 2), (1000, 2)])
def test_the_store_does_not_depend_on_the_chunk_size_or_the_worker_count(chunk_size: int, workers: int) -> None:
    reference = build_store(DOCS, len(DOCS))
    assert build_store(DOCS, chunk_size, workers).same_as(reference)


def test_same_as_sees_a_difference() -> None:
    reference = build_store(DOCS, 3)
    assert not build_store(DOCS[:-1], 3).same_as(reference)
    assert not build_store([*DOCS[:-1], 8], 3).same_as(reference)
    assert not build_store(list(reversed(DOCS)), 3).same_as(reference)


def test_permuting_the_documents_permutes_doc_and_changes_no_id() -> None:
    reference = build_store(DOCS, 2)
    for seed in range(5):
        order = list(range(len(DOCS)))
        random.Random(seed).shuffle(order)
        store = build_store([DOCS[i] for i in order], 3)
        assert store.keys == reference.keys
        assert [canonical_key(v) for v in store.values] == [canonical_key(v) for v in reference.values]
        for shape in sorted(reference.columns):
            ours, theirs = store.columns[shape], reference.columns[shape]

            def rows(column: Any, document: int) -> list[tuple[int, ...]]:
                picked = np.flatnonzero(column.doc == document)
                return [tuple(int(getattr(column, name)[row]) for name in ("jtype", "key", "pos", "value", "size")) for row in picked]

            for new, old in enumerate(order):
                assert rows(ours, new) == rows(theirs, old)


def test_a_map_with_thousands_of_keys_is_one_column() -> None:
    docs = [{f"key{i:05d}": i % 3 for i in range(start, start + 2500)} for start in (0, 1000)]
    store = build_store(docs, 1)
    assert sorted(store.columns) == [ROOT, OBJ]
    assert len(store.columns[OBJ]) == 5000 and len(store.keys) == 3500
    assert store.keys == tuple(sorted(store.keys)) and len(store.values) == 3


def test_an_empty_collection_and_empty_containers() -> None:
    empty = build_store([], 10)
    assert empty.n_docs == 0 and empty.columns == {} and empty.keys == () and empty.values == ()
    assert len(empty.column(ROOT)) == 0 and empty.column(ROOT).by_key == {}
    store = build_store([{}, []], 10)
    assert sorted(store.columns) == [ROOT] and store.columns[ROOT].size.tolist() == [0, 0]


def test_partials_are_merged_in_chunk_order() -> None:
    parts = [flatten_chunk(DOCS[:3], 0), flatten_chunk(DOCS[3:], 3)]
    assert merge_partials(parts).same_as(build_store(DOCS, 1000))
    assert parts[1].first_index == 3 and parts[1].n_docs == 4 and parts[1].columns[ROOT].doc.tolist() == [3, 4, 5, 6]
    with pytest.raises(ValueError, match="in order"):
        merge_partials(list(reversed(parts)))
    with pytest.raises(ValueError, match="in order"):
        merge_partials([parts[0], flatten_chunk(DOCS[3:], 4)])


def test_string_sizes_are_code_points_and_numbers_are_classified_by_value() -> None:
    store = build_store(["é😀", "", 1.0, 1.5, -0.0, True], 10)
    root = store.columns[ROOT]
    assert root.size.tolist() == [2, 0, NONE, NONE, NONE, NONE]
    assert root.jtype.tolist() == [JType.STRING, JType.STRING, JType.INTEGER, JType.NUMBER, JType.INTEGER, JType.BOOLEAN]
    assert [store.values[i] for i in root.value.tolist()] == ["é😀", "", 1, 1.5, 0, True]


def test_a_value_that_is_not_json_is_refused() -> None:
    for bad in ([{1: 2}], [(1, 2)], [float("nan")], [{"a": object()}]):
        with pytest.raises((TypeError, ValueError)):
            flatten_chunk(bad, 0)
    with pytest.raises(StageError, match="ObservationStore"):
        build_store([{"a": {1, 2}}], 1)


def test_every_pair_of_chunkings_of_a_larger_collection_agrees() -> None:
    generator = random.Random(3)

    def value(depth: int) -> Any:
        roll = generator.random()
        if depth == 0 or roll < 0.4:
            return generator.choice([None, True, 1, 1.0, 2.5, "a", "b", 10**30])
        if roll < 0.7:
            return [value(depth - 1) for _ in range(generator.randrange(4))]
        return {generator.choice("abcdef"): value(depth - 1) for _ in range(generator.randrange(4))}

    docs = [value(4) for _ in range(60)]
    stores = [build_store(docs, size, workers) for size, workers in itertools.product((1, 7, 60), (1, 2))]
    assert all(store.same_as(stores[0]) for store in stores)
