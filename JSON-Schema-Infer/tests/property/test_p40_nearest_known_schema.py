"""Property 40: Nearest known schema (Requirements 25.1, 25.2, 25.3, 25.7, 30.6).

A corpus of schemas is generated as sets of key Paths with planted overlaps
(``path_set_corpora``), indexed as the Trainer indexes it, and written into
a Model_Bundle. Each query is a schema: every indexed one, a few drawn the
same way, and one that shares only the root with the rest. The
Corpus_Advisor reports the nearest known schema of each under drawn
permutation and band counts, a seed, ``nearest.next`` and excluded
identifiers.

- Every listed schema is an indexed one that is not excluded, listed once,
  with the exact Jaccard similarity of the two normalized Path sets, which
  is in (0, 1]. The sets are recomputed here from the key Paths.
- The list is in descending similarity, ties by ascending identifier, and at
  most ``nearest.next`` schemas follow the first.
- The shared Paths and the Paths only in either schema are the sorted set
  operations on the two sets.
- A query whose Path set is that of an indexed schema left in the run is
  ``found`` with similarity 1.0, under every permutation and band count.
- With no schema left after exclusion the status is ``empty_index``.
- With a band for every one of 1,024 permutations LSH retrieves every schema
  that shares a Path with the query (it misses one of similarity J with
  probability (1 - J) ** 1024, and J is at least 1/40 here): there the list
  is the exact ranking over all indexed sets, cut at ``nearest.next``.
"""

from __future__ import annotations

import itertools
from pathlib import Path
from typing import Any

import pytest
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.corpus.index import indexed_schema
from jsinfer.decide.context import make_context
from jsinfer.io.load import load_schema
from jsinfer.learn.bundle import ModelBundle
from tests.conftest import write_corpus_bundle
from tests.strategies import path_set_corpora, path_set_of_key_paths, schema_of_key_paths

EXHAUSTIVE = (1024, 1024)
_count = itertools.count()


@pytest.fixture(scope="module")
def directory(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return Path(tmp_path_factory.mktemp("p40"))


def similarity(one: frozenset[str], other: frozenset[str]) -> float:
    return len(one & other) / len(one | other)


# Feature: json-schema-inference, Property 40: Nearest known schema
@given(
    path_set_corpora(), st.sampled_from([EXHAUSTIVE, EXHAUSTIVE, (128, 32), (16, 4), (8, 1)]), st.integers(0, 6), st.integers(0, 2**31 - 1),
)  # fmt: skip
def test_the_nearest_known_schema(
    directory: Path, generated: tuple[dict[str, frozenset[tuple[str, ...]]], tuple[str, ...], list[frozenset[tuple[str, ...]]]], sizes: tuple[int, int],
    k_next: int, seed: int,
) -> None:  # fmt: skip
    corpus, excluded, queries = generated
    perm, bands = sizes
    schemas = [indexed_schema(schema_id, "generated", load_schema(schema_of_key_paths(keys)), 8, 1000) for schema_id, keys in corpus.items()]
    sets = {schema_id: path_set_of_key_paths(keys) for schema_id, keys in corpus.items()}
    assert {schema.id: frozenset(schema.paths) for schema in schemas} == sets  # what is indexed is the set written out here
    bundle = ModelBundle.open(write_corpus_bundle(directory / f"bundle-{next(_count)}", schemas))
    settings = {"corpus.exclude_ids": list(excluded), "minhash.perm": perm, "lsh.bands": bands, "nearest.next": k_next, "seed": seed}
    ctx = make_context(RunConfiguration.resolve(settings), bundle)
    left = {schema_id: paths for schema_id, paths in sets.items() if schema_id not in excluded}

    for query in queries:
        paths = path_set_of_key_paths(query)
        body = ctx.advisor.nearest_known(load_schema(schema_of_key_paths(query)), ctx)
        if not left:
            assert body == {"status": "empty_index"}
            continue
        listed: list[dict[str, Any]] = [body["nearest"], *body["next"]] if body["status"] == "found" else []
        assert body["status"] == ("found" if listed else "not_found") and (body["indexed"], body["paths"]) == (len(left), len(paths))
        assert "next" in body or body.keys() == {"status", "indexed", "paths"}
        event(body["status"])

        # Indexed, not excluded, once each, with the exact similarity.
        ids = [one["id"] for one in listed]
        assert len(set(ids)) == len(ids) and set(ids) <= left.keys() and not set(ids) & set(excluded)
        for one in listed:
            assert one["similarity"] == similarity(paths, left[one["id"]]) and 0 < one["similarity"] <= 1 and one["source"] == "generated"
        # Ranked, and no more than asked for.
        order = [(-one["similarity"], one["id"]) for one in listed]
        assert order == sorted(order) and len(listed) <= 1 + k_next
        # The three lists of the nearest.
        if listed:
            nearest = left[listed[0]["id"]]
            assert body["nearest"]["shared"] == sorted(paths & nearest)
            assert (body["nearest"]["only_inferred"], body["nearest"]["only_nearest"]) == (sorted(paths - nearest), sorted(nearest - paths))
            assert all(one.keys() == {"id", "source", "similarity"} for one in body["next"])
        # Self-retrieval.
        if paths in left.values():
            assert body["status"] == "found" and body["nearest"]["similarity"] == 1.0
            assert body["nearest"]["id"] == min(schema_id for schema_id, held in left.items() if held == paths)
            assert body["nearest"]["only_inferred"] == body["nearest"]["only_nearest"] == []
            event("a query equal to an indexed set")
        # Against the exact ranking over every indexed set.
        if sizes == EXHAUSTIVE:
            exact = sorted((-similarity(paths, held), schema_id) for schema_id, held in left.items() if paths & held)
            assert order == exact[: 1 + k_next]
    # One entry of the report for each query.
    entries = ctx.report.build()["nearest"]
    assert len(entries) == len(queries) and all(entry["kind"] == "schema" and "path" not in entry for entry in entries)
