"""View statistics (task 11.5)."""

from __future__ import annotations

import random
from typing import Any

import numpy as np
import pytest

from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.stats import StatsCache, histogram_dict, view_stats
from jsinfer.core.views import FlagSet, root_view

DOCS: list[Any] = [
    {"id": 1, "name": "ada", "tags": ["x", "y"]},
    {"id": 2.0, "name": "é😀", "tags": []},
    {"id": 1.0, "tags": ["x"], "note": None},
    {"id": "one", "name": "ada"},
    [1, 2, 3],
    {},
]


def by_value(stats) -> dict[Any, int]:
    return {stats.view.store.values[i]: n for i, n in histogram_dict(stats.value_counts).items()}


def by_key(stats) -> dict[str, int]:
    return {stats.view.store.keys[k]: n for k, n in stats.key_counts.items()}


def test_statistics_of_the_root_view() -> None:
    stats = view_stats(root_view(build_store(DOCS, 2), FlagSet()))
    assert stats.n_rows == 6 and stats.n_documents == 6 and stats.n_objects == 5
    assert stats.type_counts == {**dict.fromkeys(JType, 0), JType.OBJECT: 5, JType.ARRAY: 1}
    assert stats.types == {JType.OBJECT, JType.ARRAY}
    assert histogram_dict(stats.object_sizes) == {0: 1, 2: 1, 3: 3} and histogram_dict(stats.array_sizes) == {3: 1}
    assert histogram_dict(stats.string_lengths) == {} and histogram_dict(stats.value_counts) == {}
    assert by_key(stats) == {"id": 4, "name": 3, "note": 1, "tags": 3}
    assert [stats.view.store.keys[k] for k in stats.key_ids.tolist()] == ["id", "name", "note", "tags"]


def test_statistics_of_scalar_views() -> None:
    root = root_view(build_store(DOCS, 2), FlagSet())
    ids = view_stats(root.child_key("id"))
    assert ids.type_counts[JType.INTEGER] == 3 and ids.type_counts[JType.STRING] == 1 and ids.n_rows == 4
    assert by_value(ids) == {1: 2, 2: 1, "one": 1} and histogram_dict(ids.string_lengths) == {3: 1}
    names = view_stats(root.child_key("name"))
    assert by_value(names) == {"ada": 2, "é😀": 1} and histogram_dict(names.string_lengths) == {2: 1, 3: 2}
    assert names.n_documents == 3 and names.n_objects == 0 and names.key_counts == {}
    tags = view_stats(root.child_key("tags"))
    assert histogram_dict(tags.array_sizes) == {0: 1, 1: 1, 2: 1}
    elements = view_stats(root.child_key("tags").elements())
    assert by_value(elements) == {"x": 2, "y": 1} and elements.n_documents == 2
    assert view_stats(root.child_key("note")).type_counts[JType.NULL] == 1


def test_presence_bitsets_are_one_bit_per_object_in_view_order() -> None:
    stats = view_stats(root_view(build_store(DOCS, 2), FlagSet()))
    store = stats.view.store
    # The objects are documents 0, 1, 2, 3 and 5.
    assert stats.key_presence(store.key_id("id")).tolist() == [True, True, True, True, False]
    assert stats.key_presence(store.key_id("name")).tolist() == [True, True, False, True, False]
    assert stats.key_presence(store.key_id("note")).tolist() == [False, False, True, False, False]
    assert stats.key_presence(-1).tolist() == [False] * 5 and stats.key_presence(10**6).tolist() == [False] * 5
    bits = stats.presence_bits(store.key_id("name"))
    assert bits.dtype == np.uint8 and bits.tolist() == [0b11010000]
    both = np.unpackbits(bits & stats.presence_bits(store.key_id("id")))[:5]
    assert both.tolist() == [1, 1, 0, 1, 0]
    for key in stats.key_ids.tolist():
        assert int(stats.key_presence(key).sum()) == stats.key_counts[key]


def test_statistics_of_an_empty_view() -> None:
    stats = view_stats(root_view(build_store(DOCS, 2), FlagSet()).child_key("absent"))
    assert stats.n_rows == 0 and stats.n_documents == 0 and stats.types == frozenset()
    assert stats.key_counts == {} and len(stats.key_ids) == 0 and stats.key_presence(0).tolist() == []
    assert histogram_dict(stats.value_counts) == {} and sum(stats.type_counts.values()) == 0


def summary(stats) -> tuple:
    return (
        stats.n_rows, stats.n_documents, stats.type_counts, by_value(stats), by_key(stats),
        histogram_dict(stats.string_lengths), histogram_dict(stats.array_sizes), histogram_dict(stats.object_sizes),
    )  # fmt: skip


def test_statistics_are_equal_after_permuting_the_documents() -> None:
    def views(docs: list[Any]):
        root = root_view(build_store(docs, 2), FlagSet())
        return [root, root.child_key("id"), root.child_key("name"), root.child_key("tags"), root.child_key("tags").elements(), root.child_map()]

    reference = [summary(view_stats(view)) for view in views(DOCS)]
    for seed in range(6):
        docs = list(DOCS)
        random.Random(seed).shuffle(docs)
        assert [summary(view_stats(view)) for view in views(docs)] == reference


def test_statistics_of_a_union_of_paths() -> None:
    root = root_view(build_store(DOCS, 2), FlagSet())
    both = view_stats(root.child_key("name").union(root.child_key("tags").elements()))
    assert both.n_rows == 6 and by_value(both) == {"ada": 2, "x": 2, "y": 1, "é😀": 1}
    objects = view_stats(root.union(root.child_key("tags")))
    assert objects.n_objects == 5 and by_key(objects) == {"id": 4, "name": 3, "note": 1, "tags": 3}


def test_the_key_of_a_flagged_member_is_held() -> None:
    # 9.2: an object holds a key with any value. Flagging the value sets the value aside, not the key.
    store = build_store(DOCS, 2)
    flags = FlagSet()
    before = view_stats(root_view(store, flags))
    (part,) = root_view(store, flags).child_key("name").parts
    flags.flag_item(part.column, int(part.rows[0]))
    stats = view_stats(root_view(store, flags))
    assert by_key(stats) == by_key(before) == {"id": 4, "name": 3, "note": 1, "tags": 3}
    assert stats.key_presence(store.key_id("name")).tolist() == before.key_presence(store.key_id("name")).tolist() == [True, True, False, True, False]
    assert len(root_view(store, flags).child_key("name")) == 2  # the value itself is no longer among the values of the Path  # noqa: PLR2004
    # An object of a flagged document is not in the view, and its keys are not counted.
    flags.flag_document(0)
    assert by_key(view_stats(root_view(store, flags)))["name"] == 2  # noqa: PLR2004


def test_the_cache_returns_the_same_result_until_a_flag_is_added() -> None:
    store, flags, cache = build_store(DOCS, 2), FlagSet(), StatsCache()
    first = cache.get(root_view(store, flags))
    assert cache.get(root_view(store, flags)) is first and (cache.hits, cache.misses, len(cache)) == (1, 1, 1)
    assert cache.get(root_view(store, flags).child_key("id")) is not first
    stale = root_view(store, flags)
    flags.flag_document(3)
    with pytest.raises(ValueError, match="before a flag was added"):
        cache.get(stale)
    after = cache.get(root_view(store, flags))
    assert after is not first and after.n_rows == 5 and first.n_rows == 6
    assert by_key(after) == {"id": 3, "name": 2, "note": 1, "tags": 3}
    # Flagging a nested row leaves the root rows as they are; the epoch alone makes the result new.
    (part,) = root_view(store, flags).child_key("note").parts
    flags.flag_item(part.column, int(part.rows[0]))
    again = cache.get(root_view(store, flags))
    assert again is not after and again.view.digest() == after.view.digest()
    assert by_key(again) == by_key(after)  # the object still holds the key of the flagged member
