"""Property 51: split integrity (Requirements 30.2, 30.3, 30.4, 30.10).

A corpus is made of families. A family is a set of twelve fields, and its members leave out or add a few of them, so
that members are near-duplicates, less alike, or equal. Some schemas are versions of one catalog entry however little
they share. The known schemas of the Real_Datasets are members of the corpus or come from outside it.

The test computes every similarity itself, by comparing all pairs. The harness finds its pairs with LSH, which misses
a pair at 0.9 with a probability below 1e-14, but may miss one at a lower cut-off. So a pair at 0.9 or more must be in
one group, and what is in one group must be connected by pairs that reach the cut-off in effect.
"""

from __future__ import annotations

import json
import tempfile
from collections import Counter
from fractions import Fraction
from itertools import combinations
from pathlib import Path
from typing import Any

from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.bench.splits import HELDOUT, SPLITS, CorpusManifest, ManifestEntry, SchemaSplit, SplitError, build_split
from jsinfer.config import resources

NAMES = ("split.train", "split.val", "split.heldout")
members = st.tuples(st.integers(0, 7), st.sets(st.integers(0, 11), max_size=2), st.sets(st.integers(12, 15), max_size=2))
"""A family, the fields left out, and the fields added."""
valid = st.integers(1, 97).flatmap(lambda a: st.tuples(st.just(a), st.integers(1, 98 - a), st.integers(-1, 1))).map(
    lambda p: (p[0] / 100, p[1] / 100, (1000 - 10 * p[0] - 10 * p[1] + p[2]) / 1000)
)  # fmt: skip
"""Three proportions whose sum is 0.999, 1 or 1.001."""
invalid = st.one_of(
    st.sampled_from([(0.0, 0.5, 0.5), (0.5, 0.0, 0.5), (0.6, 0.4, 0.0), (1.0, 0.5, 0.5), (0.5, -0.5, 1.0), (0.5, 0.5, -0.1)]),
    st.tuples(st.integers(1, 99), st.integers(1, 99), st.integers(1, 99)).filter(lambda p: sum(p) != 100).map(lambda p: tuple(x / 100 for x in p)),
)


def names_of(member: tuple[int, set[int], set[int]]) -> list[str]:
    family, without, extra = member
    return [f"f{family}k{i}" for i in sorted((set(range(12)) - without) | extra)]


def schema_of(member: tuple[int, set[int], set[int]]) -> dict[str, Any]:
    return {"properties": {name: {} for name in names_of(member)}}


def similarity(a: Any, b: Any) -> Fraction:
    one, other = ({"$", *names_of(member)} for member in (a, b))
    return Fraction(len(one & other), len(one | other))


def connected(group: list[int], linked: Any) -> bool:
    reached, waiting = {group[0]}, [group[0]]
    while waiting:
        at = waiting.pop()
        more = [other for other in group if other not in reached and linked(at, other)]
        reached.update(more)
        waiting += more
    return len(reached) == len(group)


# Feature: json-schema-inference, Property 51: Split integrity
@given(
    corpus=st.lists(st.tuples(members, st.sets(st.sampled_from(["t", "u"]), max_size=1)), min_size=3, max_size=14),
    known=st.sets(st.integers(0, 13), max_size=2), outside=st.lists(members, max_size=2), seed=st.integers(0, 2**32), given_proportions=valid, bad=invalid,
)  # fmt: skip
def test_split_integrity(corpus: list[Any], known: set[int], outside: list[Any], seed: int, given_proportions: Any, bad: Any) -> None:
    schemas, catalog = [member for member, _ in corpus], [entry for _, entry in corpus]
    known = {at for at in known if at < len(corpus)}
    ids = [f"s{at:02}" for at in range(len(corpus))]
    with tempfile.TemporaryDirectory() as directory:
        base = Path(directory)
        for id, member in zip(ids, schemas, strict=True):
            (base / f"{id}.json").write_text(json.dumps(schema_of(member)))
        entries = (ManifestEntry(id, "fixture", f"{id}.json", catalog=tuple(sorted(entry))) for id, entry in zip(ids, catalog, strict=True))
        manifest = CorpusManifest(tuple(entries), base / "manifest.json")

        def build(name: str, proportions: Any) -> SchemaSplit:
            parameters = {**resources.defaults(), **dict(zip(NAMES, proportions, strict=True))}
            return build_split(base / name, manifest, parameters, seed, [ids[at] for at in sorted(known)], [json.dumps(schema_of(one)).encode() for one in outside])

        try:
            build("bad.json", bad)
            raise AssertionError(f"{bad} was accepted")
        except SplitError as error:
            assert all(str(value) in str(error) for value in bad) and not (base / "bad.json").exists()
        try:
            split = build("1.json", given_proportions)
        except SplitError as error:
            assert "no schema is left for the split" in str(error) and not (base / "1.json").exists()
            event("a split would be empty")
            return
        assert build("2.json", given_proportions) == split == SchemaSplit.load(base / "1.json")
        assert (base / "1.json").read_bytes() == (base / "2.json").read_bytes()

    event("assigned")
    assert [entry.id for entry in split.schemas] == ids and split.cutoff is not None
    limit = Fraction(split.cutoff.effective)
    assert 0 < limit <= Fraction(0.9)
    group, place = [entry.group for entry in split.schemas], [entry.split for entry in split.schemas]

    def linked(a: int, b: int) -> bool:
        return bool(catalog[a] & catalog[b]) or similarity(schemas[a], schemas[b]) >= limit

    for a, b in combinations(range(len(ids)), 2):
        if catalog[a] & catalog[b] or similarity(schemas[a], schemas[b]) >= Fraction(0.9):
            assert group[a] == group[b]
        if group[a] == group[b]:
            assert place[a] == place[b]
    for name in sorted(set(group)):
        held = [at for at in range(len(ids)) if group[at] == name]
        assert name == ids[held[0]] and connected(held, linked)
    for at in sorted(known):
        assert place[at] == HELDOUT
    for one in outside:
        assert all(place[at] == HELDOUT for at in range(len(ids)) if similarity(one, schemas[at]) >= limit)

    counts = Counter(place)
    assert all(counts[name] for name in SPLITS) and sorted(one.id for one in split.proportions) == sorted(SPLITS)
    for one in split.proportions:
        configured = Fraction(str(dict(zip(("train", "val", "heldout"), given_proportions, strict=True))[one.id]))
        share = Fraction(counts[one.id], len(ids))
        assert one.realized == float(share) and one.configured == float(configured)
        assert one.deviates is (abs(share - configured) > Fraction(1, 20))
        event("a share is flagged" if one.deviates else "a share is not flagged")
