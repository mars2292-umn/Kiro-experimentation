"""The Path-set index of the Corpus_Index: signatures, LSH retrieval and the ranking of the nearest schemas (task 50.8)."""

from __future__ import annotations

from pathlib import Path

import numpy as np
import pytest

from jsinfer.corpus.index import CorpusIndex, FieldCounts, IndexedSchema, PathSetIndex, indexed_schema, jaccard, paths_bytes, read_path_sets
from jsinfer.io.load import load_schema

TREE = {"type": "object", "properties": {"name": {"type": "string"}, "children": {"type": "array", "items": {"$ref": "#"}}}}
A, B, C, D = {"$", "$.a", "$.b"}, {"$", "$.a", "$.c"}, {"$", "$.a", "$.d"}, {"$", "$.x", "$.y", "$.z"}
SETS = {"b": ("src", B), "c": ("src", C), "a": ("other", A), "d": ("src", D)}
EVERY = {"perm": 64, "bands": 64}  # a band per permutation: two sets that share a Path are candidates but for a chance of (1 - J) ** 64


def ranked(index: PathSetIndex, query: set[str], k_next: int = 5) -> list[tuple[str, float]]:
    return [(one.id, one.similarity) for one in index.nearest(query, k_next)]


def test_a_recursive_schemas_path_set_is_finite_and_stable() -> None:
    first = indexed_schema("tree", "fixture", load_schema(TREE), 3, 1000)
    assert first.paths == indexed_schema("tree", "fixture", load_schema(TREE), 3, 1000).paths == tuple(sorted(first.paths))
    # The reference stands at `$.children[*]`, a Path of two steps, and is followed there; at four steps it is not.
    assert first.paths == ("$", "$.children", "$.children[*]", "$.children[*].children", "$.children[*].children[*]", "$.children[*].name", "$.name")
    deeper = indexed_schema("tree", "fixture", load_schema(TREE), 4, 1000).paths
    assert set(first.paths) < set(deeper) and "$.children[*].children[*].name" in deeper and len(deeper) == 10
    assert indexed_schema("tree", "fixture", load_schema(TREE), 1, 1000).paths == ("$", "$.children", "$.children[*]", "$.name")
    assert len(indexed_schema("tree", "fixture", load_schema(TREE), 50, 7).paths) == 7  # no Path is opened past the limit


def test_a_query_equal_to_an_indexed_set_returns_it_with_one() -> None:
    for perm, bands in ((128, 32), (64, 64), (16, 1), (8, 8)):
        for seed in (0, 7):
            index = PathSetIndex(SETS, perm, bands, seed)
            for schema_id, (source, paths) in SETS.items():
                first = index.nearest(set(paths), 0)[0]
                assert (first.id, first.source, first.similarity, first.paths) == (schema_id, source, 1.0, frozenset(paths))
            assert np.array_equal(index.signature(A), index.signature(sorted(A))) and not np.array_equal(index.signature(A), index.signature(B))
    assert not np.array_equal(PathSetIndex(SETS, 16, 1, 0).signature(A), PathSetIndex(SETS, 16, 1, 1).signature(A))  # the seed gives the hash functions


def test_the_similarity_is_the_exact_jaccard_and_ties_rank_by_identifier() -> None:
    index = PathSetIndex(SETS, seed=0, **EVERY)
    assert len(index) == 4 and list(index.sets) == ["a", "b", "c", "d"]
    # A query with `$` and `$.a` beside a Path of its own: 2 of 4 shared with `a`, `b` and `c`, 1 of 6 with `d`.
    assert ranked(index, {"$", "$.a", "$.q"}) == [("a", 0.5), ("b", 0.5), ("c", 0.5), ("d", 1 / 6)]
    assert ranked(index, C) == [("c", 1.0), ("a", 0.5), ("b", 0.5), ("d", 1 / 6)]
    assert jaccard(A, B) == 0.5 and jaccard(A, A) == 1.0 and jaccard(A, {"$.n"}) == 0.0 and jaccard((), ()) == 0.0


def test_k_next_bounds_what_follows_the_nearest() -> None:
    index = PathSetIndex(SETS, seed=0, **EVERY)
    assert ranked(index, C, 0) == [("c", 1.0)] and ranked(index, C, 1) == [("c", 1.0), ("a", 0.5)] and len(ranked(index, C, 99)) == 4
    with pytest.raises(ValueError, match="not negative"):
        index.nearest(C, -1)


def test_a_set_that_shares_no_path_and_the_empty_set_find_nothing() -> None:
    index = PathSetIndex(SETS, seed=0, **EVERY)
    assert index.nearest({"$.elsewhere", "$.nowhere"}, 5) == [] and index.nearest(set(), 5) == []
    assert PathSetIndex({}, 8, 4, 0).nearest(A, 5) == []
    # With one band a candidate has the whole signature of the query: here the equal set alone.
    assert ranked(PathSetIndex(SETS, 64, 1, 0), C) == [("c", 1.0)] and PathSetIndex(SETS, 64, 1, 0).candidates({"$", "$.a", "$.q"}) == []
    for perm, bands in ((8, 3), (0, 1), (8, 0)):
        with pytest.raises(ValueError, match="do not divide"):
            PathSetIndex(SETS, perm, bands, 0)


def test_the_index_of_a_bundle_reads_its_path_sets_and_leaves_out_the_excluded(tmp_path: Path) -> None:
    schemas = [IndexedSchema(schema_id, source, FieldCounts({}, {}), tuple(sorted(paths))) for schema_id, (source, paths) in SETS.items()]
    (tmp_path / "paths.jsonl").write_bytes(paths_bytes(schemas))
    assert read_path_sets(tmp_path / "paths.jsonl") == {schema_id: (source, frozenset(paths)) for schema_id, (source, paths) in SETS.items()}
    index = CorpusIndex(tmp_path / "no-database-is-opened.sqlite", tmp_path / "paths.jsonl")
    found = index.nearest(C, 5, seed=0, **EVERY)
    assert [(one.id, one.similarity) for one in found] == [("c", 1.0), ("a", 0.5), ("b", 0.5), ("d", 1 / 6)]
    assert [one.id for one in index.nearest(C, 5, ("c", "a", "unknown"), seed=0, **EVERY)] == ["b", "d"]
    assert index.nearest(C, 5, tuple(SETS), seed=0, **EVERY) == [] and sorted(index.path_sets(("a",))) == ["b", "c", "d"]
    assert index.path_index(64, 64, 0) is index.path_index(64, 64, 0) is not index.path_index(64, 64, 1)  # built once per seed
    assert CorpusIndex(tmp_path / "x.sqlite").path_sets() == {} and CorpusIndex(tmp_path / "x.sqlite").nearest(C, 5, seed=0, **EVERY) == []
