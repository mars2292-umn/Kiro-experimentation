"""Base_Fields and Field_Groups: optional fields that come and go together (Requirement 6).

Within one Variant:

1. ``base_fields`` are the fields every non-flagged object holds. They are
   the Variant's ``required`` list; ``family_base_fields`` intersects them
   over the branches of one ``anyOf``.
2. ``transactions`` are the distinct key sets of the other fields, with how
   many objects hold each; of a seeded sample of the objects when the
   Variant has more than the Technique's sample size.
3. Two Techniques make candidate Field_Groups from them.
   ``groups.fpgrowth_slim``: ``fpgrowth`` mines the frequent key sets, in a
   canonical order, and ``code_table`` goes through those of two or more
   fields in that order and accepts one when the description length of the
   transactions under a Krimp code table drops. ``groups.bmf``:
   ``factorize`` factors the object-by-key presence matrix by tiling. A
   tile is a key set with the objects that hold all of it; the tile that
   lowers the description length of the factors and of what they leave
   uncovered the most is added, until none lowers it. The key sets of the
   factors with two or more keys are the candidates.
4. ``all_or_none`` drops and reports a candidate that some object of the
   whole Variant holds part of. When it drops one, the Technique runs a
   second time on the key sets no object breaks (the mined key sets, or the
   parts of the candidate tiles), and what that run accepts are the
   candidates. ``well_formed`` keeps, by description length gain, groups of
   two or more fields that hold no Base_Field and share no field.
5. ``select_groups`` resolves the ``field_groups`` Decision_Point among no
   groups and the set each Technique in effect retains, and ``emit_groups``
   writes each selected group as a ``dependentRequired`` clique.

The search limits
    A set of fields that always occur together has as many frequent subsets
    as it has subsets. ``fpgrowth`` keeps the supports of the best
    ``max_itemsets`` key sets found and stops looking below the last of
    them, which changes nothing in the result. When more than ``WORK_LIMIT``
    key sets (or ``WORK_FACTOR`` times ``max_itemsets``, if that is more)
    are at or above that support, it stops and returns the best of those
    it found; ``mine_itemsets`` says so. The
    code table stops considering key sets after ``COVER_BUDGET`` transaction
    covers. The factorization takes its candidate tiles from the ``TILE_ROWS``
    distinct key sets most objects hold and stops after ``FACTOR_BUDGET``
    evaluations of a tile. All of the limits depend on the transactions
    only, not on their order.
"""

from __future__ import annotations

import heapq
import itertools
import json
import math
from collections.abc import Callable, Iterable, Iterator, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import render
from jsinfer.core.provenance import Support
from jsinfer.core.sampling import SampleInfo, sample_indices
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.deps.cooccurrence import RuleScores, cooccurrence, emit_rules, given_entries
from jsinfer.deps.presence import Presence, emit_required, presence
from jsinfer.structure.nodes import Built

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext
    from jsinfer.mdl.scorer import MDLScorer

KIND: Final = "field_groups"
TECHNIQUE: Final = "groups.fpgrowth_slim"
BMF: Final = "groups.bmf"
NO_GROUPS: Final = "none"  # the constant of the kind's Fallback_Behavior
PARTIAL: Final = "an object holds some but not all of the fields"
MAX_SIZE: Final = 8
"""The most fields of a mined key set, and so of a Field_Group of this Technique."""
WORK_FACTOR: Final = 16
WORK_LIMIT: Final = 32_000
COVER_BUDGET: Final = 200_000
TILE_ROWS: Final = 64
"""The distinct key sets, those most objects hold first, that the candidate tiles of the factorization come from."""
FACTOR_BUDGET: Final = 200_000

Transaction = tuple[tuple[str, ...], int]
"""A key set, as its fields in code-point order, and how many objects hold exactly it."""
Itemset = tuple[tuple[str, ...], int]
"""A key set, as its fields in code-point order, and how many objects hold all of it."""


@dataclass(frozen=True)
class FieldGroup:
    """A candidate Field_Group: its fields in code-point order."""

    fields: tuple[str, ...]
    support: int  # the objects that hold all of them, among those mined or factored
    gain: float  # the bits the code table or the factorization saved by accepting it
    technique: str = TECHNIQUE


# --- Base_Fields (6.1) ---------------------------------------------------------------------------


def base_fields(variant: View) -> frozenset[str]:
    """The fields every non-flagged object of the Variant holds, whatever the value, ``null`` included."""
    return frozenset(presence(variant).required)


def family_base_fields(branches: Sequence[View]) -> frozenset[str]:
    """The fields that are Base_Fields of every Variant emitted as a branch of one ``anyOf`` or ``oneOf``."""
    if not branches:
        return frozenset()
    first, *others = (base_fields(branch) for branch in branches)
    return first.intersection(*others)


# --- the transactions ----------------------------------------------------------------------------


def transactions(held: Presence, rows: np.ndarray | None = None) -> list[Transaction]:
    """The distinct sets of non-base fields the objects hold, in code-point order, each with its object count.

    ``rows`` are the positions of the objects to read (default: all).
    """
    optional = [at for at, count in enumerate(held.counts) if count < held.n]
    if not optional or held.n == 0:
        return []
    rows = np.arange(held.n, dtype=np.int64) if rows is None else np.asarray(rows, dtype=np.int64)
    # One row per object and one column per optional field, read from the packed bitsets.
    table = ((held.bits[optional][:, rows >> 3] >> (7 - (rows & 7)).astype(np.uint8)) & 1).astype(bool).T
    distinct, counts = np.unique(np.packbits(table, axis=1), axis=0, return_counts=True)
    names = [held.fields[at] for at in optional]
    found = []
    for packed, count in zip(distinct, counts.tolist(), strict=True):
        members = np.flatnonzero(np.unpackbits(packed, count=len(names)))
        found.append((tuple(names[at] for at in members.tolist()), count))
    return sorted(found)


def _merged(rows: Iterable[Transaction]) -> dict[tuple[str, ...], int]:
    """The transactions with equal key sets added up, in code-point order of the key sets."""
    counts: dict[tuple[str, ...], int] = {}
    for fields, count in rows:
        key = tuple(sorted(set(fields)))
        counts[key] = counts.get(key, 0) + count
    return {key: counts[key] for key in sorted(counts)}


# --- FP-growth (6.3) -----------------------------------------------------------------------------


def canonical(itemsets: Iterable[Itemset]) -> list[Itemset]:
    """Descending support, then descending size, then code-point order of the sorted fields."""
    return sorted(itemsets, key=lambda found: (-found[1], -len(found[0]), found[0]))


class _Tree:
    """An FP-tree: the transactions as paths from the root, items in rank order, with a count on every node."""

    __slots__ = ("children", "count", "header", "item", "parent")

    def __init__(self) -> None:
        self.item, self.count, self.parent = [-1], [0], [-1]
        self.children: list[dict[int, int]] = [{}]
        self.header: dict[int, list[int]] = {}  # for each item, its nodes

    def add(self, items: Sequence[int], count: int) -> None:
        at = 0
        for item in items:
            below = self.children[at].get(item)
            if below is None:
                below = len(self.item)
                self.item.append(item)
                self.count.append(0)
                self.parent.append(at)
                self.children.append({})
                self.children[at][item] = below
                self.header.setdefault(item, []).append(below)
            self.count[below] += count
            at = below

    def support(self, item: int) -> int:
        return sum(self.count[node] for node in self.header[item])

    def base(self, item: int) -> Iterator[tuple[list[int], int]]:
        """The conditional pattern base of the item: what precedes it on each of its paths, with the path's count."""
        for node in self.header[item]:
            path, at = [], self.parent[node]
            while at:
                path.append(self.item[at])
                at = self.parent[at]
            if path:
                yield path[::-1], self.count[node]


def _tree(rows: Iterable[tuple[Sequence[int], int]], floor: int) -> _Tree:
    """The tree of the rows, without the items fewer than ``floor`` objects hold."""
    rows = list(rows)
    supports: dict[int, int] = {}
    for items, count in rows:
        for item in items:
            supports[item] = supports.get(item, 0) + count
    tree = _Tree()
    for items, count in rows:
        tree.add([item for item in items if supports[item] >= floor], count)
    return tree


@dataclass
class _Search:
    """What a mining run has found, and the support below which it no longer looks."""

    floor: int
    most: int
    max_size: int
    found: list[tuple[tuple[int, ...], int]] = field(default_factory=list)
    best: list[int] = field(default_factory=list)  # a heap of the `most` highest supports found
    stopped: bool = False

    def emit(self, items: tuple[int, ...], support: int) -> None:
        self.found.append((items, support))
        if len(self.best) < self.most:
            heapq.heappush(self.best, support)
        elif support > self.best[0]:
            heapq.heapreplace(self.best, support)
        if len(self.best) == self.most:
            self.floor = max(self.floor, self.best[0])
        limit = max(WORK_LIMIT, WORK_FACTOR * self.most)
        if len(self.found) > limit:
            self.found = [kept for kept in self.found if kept[1] >= self.floor]
            self.stopped = len(self.found) > limit


def _grow(tree: _Tree, suffix: tuple[int, ...], search: _Search) -> None:
    """Every frequent key set that ends in ``suffix``, the least frequent item first."""
    for item in sorted(tree.header, reverse=True):
        if search.stopped:
            return
        support = tree.support(item)
        if support < search.floor:
            continue
        found = (item, *suffix)
        search.emit(found, support)
        if len(found) < search.max_size:
            below = _tree(tree.base(item), search.floor)
            if below.header:
                _grow(below, found, search)


def mine_itemsets(rows: Iterable[Transaction], min_support: int, max_itemsets: int, max_size: int = MAX_SIZE) -> tuple[list[Itemset], bool]:
    """``fpgrowth``, and whether the search was complete (see the module docstring)."""
    if min_support < 1 or max_itemsets < 1 or max_size < 1:
        raise ValueError("the minimum support, the number of itemsets and their size are at least 1")
    merged = _merged(rows)
    supports: dict[str, int] = {}
    for fields, count in merged.items():
        for name in fields:
            supports[name] = supports.get(name, 0) + count
    # The rank of an item: the more objects hold it the lower, then code-point order.
    names = sorted((name for name in supports if supports[name] >= min_support), key=lambda name: (-supports[name], name))
    rank = {name: at for at, name in enumerate(names)}
    search = _Search(min_support, max_itemsets, max_size)
    _grow(_tree(((sorted(rank[name] for name in fields if name in rank), count) for fields, count in merged.items()), min_support), (), search)
    found = canonical((tuple(sorted(names[item] for item in items)), support) for items, support in search.found)
    return found[:max_itemsets], not search.stopped


def fpgrowth(rows: Iterable[Transaction], min_support: int, max_itemsets: int, max_size: int = MAX_SIZE) -> list[Itemset]:
    """The key sets of at most ``max_size`` fields that at least ``min_support`` objects hold, with their supports.

    They come in canonical order, and only the first ``max_itemsets`` of
    them, so what is cut off does not depend on the order of the rows.
    """
    return mine_itemsets(rows, min_support, max_itemsets, max_size)[0]


# --- the code table (6.3) ------------------------------------------------------------------------


def _bits(mask: int) -> Iterator[int]:
    while mask:
        low = mask & -mask
        yield low.bit_length() - 1
        mask ^= low


def _cover(row: int, table: Sequence[int]) -> list[int]:
    """The codes that spell a transaction: each key set of the table that fits what is left, then single fields."""
    used, left = [], row
    for mask in table:
        if mask & left == mask:
            used.append(mask)
            left ^= mask
            if not left:
                return used
    used.extend(1 << at for at in _bits(left))
    return used


def _length(usage: dict[int, int], standard: Sequence[float]) -> float:
    """The bits of the transactions under the code table, and of the code table itself.

    A code that is used ``u`` times out of ``U`` takes ``log2(U / u)`` bits.
    The table lists, for each code in use, the code and its fields in the
    code of the table of single fields.
    """
    used = sorted((mask, count) for mask, count in usage.items() if count > 0)
    total = sum(count for _, count in used)
    if total == 0:
        return 0.0
    terms = []
    for mask, count in used:
        code = math.log2(total) - math.log2(count)
        terms.append(count * code)
        terms.append(code)
        terms.extend(standard[at] for at in _bits(mask))
    return math.fsum(terms)


def code_table(rows: Iterable[Transaction], itemsets: Iterable[Itemset], budget: int = COVER_BUDGET) -> tuple[list[FieldGroup], bool]:
    """The key sets a Krimp code table accepts, in the order accepted, and whether every key set was considered.

    The table starts with the single fields. Each key set of two or more
    fields is tried in the order given and stays when the total description
    length drops. A transaction is covered by the key sets of the table that
    fit it, larger ones first, then those more objects hold, then in
    code-point order. No accepted key set is taken out again.
    """
    merged = _merged(rows)
    names = sorted({name for fields in merged for name in fields})
    bit = {name: 1 << at for at, name in enumerate(names)}
    masks = [sum(bit[name] for name in fields) for fields in merged]
    counts = list(merged.values())
    holders = [0] * len(names)  # for each field, the transactions that hold it
    supports = [0] * len(names)
    for row, (mask, count) in enumerate(zip(masks, counts, strict=True)):
        for at in _bits(mask):
            holders[at] |= 1 << row
            supports[at] += count
    held = sum(supports)
    standard = [math.log2(held) - math.log2(support) for support in supports]
    usage = {1 << at: support for at, support in enumerate(supports)}
    covers = [_cover(mask, ()) for mask in masks]
    table: list[tuple[tuple[int, int, tuple[str, ...]], int]] = []  # the key sets accepted, in cover order
    total = _length(usage, standard)
    accepted, spent = [], 0
    for fields, support in itemsets:
        if len(fields) < 2 or any(name not in bit for name in fields):  # noqa: PLR2004
            continue
        mask = sum(bit[name] for name in fields)
        with_all = (1 << len(masks)) - 1
        for at in _bits(mask):
            with_all &= holders[at]
        touched = list(_bits(with_all))
        spent += len(touched)
        if spent > budget:
            return accepted, False
        trial = sorted([*table, ((-len(fields), -support, fields), mask)])
        order = [entry[1] for entry in trial]
        changed, after = dict(usage), {}
        changed.setdefault(mask, 0)
        for row in touched:
            after[row] = _cover(masks[row], order)
            for code in covers[row]:
                changed[code] -= counts[row]
            for code in after[row]:
                changed[code] += counts[row]
        length = _length(changed, standard)
        if length < total:
            accepted.append(FieldGroup(fields, support, total - length))
            table, usage, total = trial, changed, length
            for row, cover in after.items():
                covers[row] = cover
    return accepted, True


# --- Boolean matrix factorization (6.4) ----------------------------------------------------------


@dataclass(frozen=True)
class _Matrix:
    """The presence matrix of the transactions: a row for each distinct key set, a column for each field."""

    names: list[str]  # the fields, in code-point order
    masks: list[int]  # for each row, its fields as bits over ``names``; the rows are in code-point order
    counts: list[int]  # for each row, the objects that hold exactly its fields


def _matrix(rows: Iterable[Transaction]) -> _Matrix:
    merged = _merged(rows)
    names = sorted({name for fields in merged for name in fields})
    bit = {name: 1 << at for at, name in enumerate(names)}
    return _Matrix(names, [sum(bit[name] for name in fields) for fields in merged], list(merged.values()))


def _fields(mask: int, names: Sequence[str]) -> tuple[str, ...]:
    return tuple(names[at] for at in _bits(mask))


def candidate_tiles(rows: Iterable[Transaction], limit: int = TILE_ROWS) -> tuple[list[tuple[str, ...]], bool]:
    """The key sets a factor may have, in code-point order, and whether every distinct key set was read.

    They are the distinct key sets of the transactions and what two of them
    have in common. Of more than ``limit`` distinct key sets, the ``limit``
    that most objects hold are read, equal counts in code-point order.
    """
    matrix = _matrix(rows)
    order = sorted((row for row, mask in enumerate(matrix.masks) if mask), key=lambda row: (-matrix.counts[row], row))
    first = [matrix.masks[row] for row in order[:limit]]
    tiles = dict.fromkeys(first)
    for one, other in itertools.combinations(first, 2):
        if one & other:
            tiles[one & other] = None
    return sorted(_fields(mask, matrix.names) for mask in tiles), len(order) <= limit


def factorize(rows: Iterable[Transaction], tiles: Iterable[Sequence[str]], scorer: MDLScorer, budget: int = FACTOR_BUDGET) -> tuple[list[FieldGroup], bool]:
    """The factors of the presence matrix of the transactions, in the order added, and whether the search came to its end.

    A factor is a tile: one of the key sets ``tiles``, with every object
    that holds all of its keys. The description length is
    ``MDLScorer.factor_bits`` of the factors and of the residual, the keys
    the objects hold under no factor. Each step adds the tile that lowers it
    the most (of equal ones the tile more objects hold, then the larger, then
    in code-point order) and the search ends when no tile lowers it, so the
    number of factors is what the description length selects. A step looks at
    every tile not yet added; after ``budget`` such looks the search stops
    with the factors it has.
    """
    matrix = _matrix(rows)
    names, objects = matrix.names, sum(matrix.counts)
    place = {name: at for at, name in enumerate(names)}
    # The objects of a set of rows: the counts are read a binary digit at a time, as bitsets over the rows.
    digits = [
        sum(1 << row for row, count in enumerate(matrix.counts) if count >> digit & 1)
        for digit in range(max(matrix.counts, default=0).bit_length())
    ]

    def weight(of: int) -> int:
        return sum((of & rows_with).bit_count() << digit for digit, rows_with in enumerate(digits))

    holders = [0] * len(names)  # for each field, the rows that hold it
    for row, mask in enumerate(matrix.masks):
        for at in _bits(mask):
            holders[at] |= 1 << row
    present = [weight(rows_with) for rows_with in holders]
    covered = [0] * len(names)  # for each field, the rows that hold it under a factor
    left = list(present)  # for each field, the objects that hold it under no factor
    costs: dict[tuple[int, int], float] = {}

    def column(at: int, fewer: int = 0) -> float:
        """The residual bits of a field once ``fewer`` more of its objects are under a factor."""
        key = (left[at] - fewer, objects - present[at])
        if key not in costs:
            costs[key] = scorer.factor_bits(len(names), objects, (), (key,))
        return costs[key]

    waiting: dict[int, tuple[int, float, tuple[Any, ...]]] = {}  # by key set: its rows, its own bits, its place among equal gains
    for tile in tiles:
        if not tile or any(name not in place for name in tile):
            continue
        mask, using = 0, (1 << len(matrix.masks)) - 1
        for name in tile:
            mask |= 1 << place[name]
            using &= holders[place[name]]
        support = weight(using)
        if support:
            bits = scorer.factor_bits(len(names), objects, ((mask.bit_count(), support),), ())
            waiting[mask] = (using, bits, (-support, -mask.bit_count(), _fields(mask, names)))

    def gain(mask: int) -> float:
        using, bits, _ = waiting[mask]
        terms = [-bits]
        for at in _bits(mask):
            fewer = weight(using & ~covered[at])
            if fewer:
                terms += (column(at), -column(at, fewer))
        return math.fsum(terms)

    gains: dict[int, float] = {}
    changed, factors, spent = list(waiting), [], 0
    while waiting:
        spent += len(waiting)
        if spent > budget:
            return factors, False
        for mask in changed:
            gains[mask] = gain(mask)
        best = min(waiting, key=lambda mask: (-gains[mask], waiting[mask][2]))
        if gains[best] <= 0.0:
            break
        using, _, (support, _, fields) = waiting.pop(best)
        factors.append(FieldGroup(fields, -support, gains.pop(best), BMF))
        for at in _bits(best):
            covered[at] |= using
            left[at] = present[at] - weight(covered[at])
        changed = [mask for mask in waiting if mask & best]
    return factors, True


def unbroken_parts(tiles: Iterable[Sequence[str]], held: Presence) -> list[tuple[str, ...]]:
    """The parts of the tiles that no object of the Variant breaks, in code-point order.

    Within a tile, the fields that exactly the same objects hold stay
    together; a part is two or more of them.
    """
    column = {name: held.bits[at].tobytes() for at, name in enumerate(held.fields)}
    parts: dict[tuple[str, ...], None] = {}
    for tile in tiles:
        together: dict[bytes, list[str]] = {}
        for name in tile:
            together.setdefault(column[name], []).append(name)
        for part in together.values():
            if len(part) >= 2:  # noqa: PLR2004
                parts[tuple(sorted(part))] = None
    return sorted(parts)


# --- the filters (6.7, 6.8) ----------------------------------------------------------------------


def violations(held: Presence, fields: Sequence[str]) -> int:
    """How many objects hold at least one but not all of the fields."""
    rows = [held.bits[held.fields.index(name)] for name in fields if name in held.fields]
    if not rows:
        return 0
    some = np.bitwise_or.reduce(rows)
    every = np.bitwise_and.reduce(rows) if len(rows) == len(fields) else np.zeros_like(some)
    return int(np.unpackbits(some & ~every).sum())


def all_or_none(candidates: Sequence[FieldGroup], held: Presence, variant: View, ctx: InferenceContext) -> list[FieldGroup]:
    """The candidates no object of the Variant breaks; each of the others is reported."""
    kept = []
    for group in candidates:
        broken = violations(held, group.fields)
        if not broken:
            kept.append(group)
            continue
        what = {"variant": held.variant, "fields": list(group.fields), "technique": group.technique}
        ctx.report.rejected(KIND, variant.path, what, PARTIAL, details={"violating_objects": broken})
    return kept


def well_formed(candidates: Sequence[FieldGroup], base: Iterable[str]) -> list[FieldGroup]:
    """The groups to retain, the highest gain first: two or more fields, no Base_Field, no field of a group before it."""
    base, taken, kept = set(base), set[str](), []
    for group in sorted(candidates, key=lambda group: (-group.gain, -group.support, -len(group.fields), group.fields)):
        members = set(group.fields)
        if len(members) >= 2 and len(members) == len(group.fields) and not members & base and not members & taken:  # noqa: PLR2004
            kept.append(group)
            taken |= members
    return kept


# --- the Technique -------------------------------------------------------------------------------


@dataclass(frozen=True)
class Mined:
    """What a Technique retains for one Variant."""

    groups: tuple[FieldGroup, ...]
    sample: SampleInfo | None
    details: dict[str, Any]


def mine_groups(variant: View, held: Presence, ctx: InferenceContext) -> Mined:
    """The retained Field_Groups of ``groups.fpgrowth_slim`` for a Variant; the excluded candidates are reported."""
    size = int(ctx.resources.read(ctx.registry.get(TECHNIQUE).sample_param))
    least, most = int(ctx.resources.read(resources.FPGROWTH_MIN_SUPPORT)), int(ctx.resources.read(resources.FPGROWTH_MAX_ITEMSETS))
    chosen, sample = sample_indices(held.n, size, ctx.rng(TECHNIQUE, render(variant.path)))
    rows = transactions(held, chosen if sample is not None else None)
    itemsets, complete = mine_itemsets(rows, least, most)
    accepted, considered = code_table(rows, itemsets)
    kept = all_or_none(accepted, held, variant, ctx)
    if len(kept) < len(accepted):
        # A key set some object breaks kept its subsets out of the table. The table is built again from the key
        # sets no object breaks, so that a group does not go unseen for a field that merely accompanies it.
        whole = [found for found in itemsets if len(found[0]) >= 2 and not violations(held, found[0])]  # noqa: PLR2004
        kept, again = code_table(rows, whole)
        considered = considered and again
    retained = well_formed(kept, held.required)
    details: dict[str, Any] = {
        "itemsets": len(itemsets), "code_table": len(accepted), "partial": len(accepted) - len(kept), "retained": len(retained),
    }  # fmt: skip
    if not complete:
        details["itemset_search_stopped"] = True
    if not considered:
        details["code_table_stopped"] = True
    if sample is not None:
        details["sampled_objects"], details["objects"] = sample.sampled, sample.total
    return Mined(tuple(retained), sample, details)


def factor_groups(variant: View, held: Presence, ctx: InferenceContext) -> Mined:
    """The retained Field_Groups of ``groups.bmf`` for a Variant; the excluded candidates are reported."""
    assert ctx.scorer is not None
    size = int(ctx.resources.read(ctx.registry.get(BMF).sample_param))
    chosen, sample = sample_indices(held.n, size, ctx.rng(BMF, render(variant.path)))
    rows = transactions(held, chosen if sample is not None else None)
    tiles, every = candidate_tiles(rows)
    factors, complete = factorize(rows, tiles, ctx.scorer)
    # The candidates in canonical order: descending support, descending size, code-point order.
    candidates = sorted((factor for factor in factors if len(factor.fields) >= 2), key=lambda factor: (-factor.support, -len(factor.fields), factor.fields))  # noqa: PLR2004
    kept = all_or_none(candidates, held, variant, ctx)
    partial = len(candidates) - len(kept)
    if partial:
        # A tile some object breaks covered the fields of a group inside it. The matrix is factored again with the
        # parts of the tiles that no object breaks, so that the group is not lost with the tile.
        kept, again = factorize(rows, unbroken_parts(tiles, held), ctx.scorer)
        complete = complete and again
    retained = well_formed(kept, held.required)
    details: dict[str, Any] = {"tiles": len(tiles), "factors": len(factors), "partial": partial, "retained": len(retained)}
    if not every:
        details["tiles_limited"] = True
    if not complete:
        details["factorization_stopped"] = True
    if sample is not None:
        details["sampled_objects"], details["objects"] = sample.sampled, sample.total
    return Mined(tuple(retained), sample, details)


MINERS: Final[dict[str, Callable[[View, Presence, InferenceContext], Mined]]] = {TECHNIQUE: mine_groups, BMF: factor_groups}
"""The step of each Field_Group Technique."""


# --- selection and emission (6.2, 6.6, 6.9) ------------------------------------------------------


def group_label(groups: Iterable[Sequence[str]]) -> str:
    """A set of groups as the decision entries name it: the JSON array of their field arrays, on one line."""
    return json.dumps(sorted(sorted(group) for group in groups), ensure_ascii=False, separators=(",", ":"))


@dataclass(frozen=True)
class Selected:
    """The Field_Groups of one Variant, in code-point order of their first fields, and the decision behind them."""

    groups: tuple[FieldGroup, ...] = ()
    decision: Decision | None = None  # None: the Decision_Point did not arise
    sample: SampleInfo | None = None

    @property
    def field_sets(self) -> list[tuple[str, ...]]:
        return [group.fields for group in self.groups]


def select_groups(variant: View, held: Presence, ctx: InferenceContext) -> Selected:
    """Resolve ``field_groups`` for a Variant: no groups, or the set a Technique in effect retains (6.2).

    The Decision_Point arises where two or more fields are not Base_Fields.
    With no Field_Group Technique in effect it is resolved by the
    Fallback_Behavior, which selects no groups. Each Technique in effect
    that retains a set offers it; a set two Techniques retain is offered
    once, by the one first in the priority order. With nothing retained
    there is one alternative, and nothing to resolve. The details of the
    entry hold, under the id of each Technique in effect, what it found.
    """
    assert ctx.in_effect is not None
    serving = [technique for technique in ctx.registry.decision_point(KIND).serving if ctx.in_effect(technique, KIND)[0]]
    for technique in serving:
        if technique not in MINERS:  # so that it cannot be skipped in silence
            raise NotImplementedError(f"Technique {technique} is registered as implemented and has no step at the {KIND} Decision_Point")
    if len(held.optional) < 2:  # noqa: PLR2004
        return Selected()
    engine, objects = ctx.engine, variant.of_type(JType.OBJECT)
    assert engine is not None
    details: dict[str, Any] = {"variant": held.variant}
    if not serving:
        return Selected(decision=engine.resolve(DecisionPoint(KIND, variant.path, details), [], objects))
    scores: RuleScores | None = None
    offered: list[Candidate] = []
    sets: dict[str, tuple[tuple[FieldGroup, ...], SampleInfo | None]] = {}  # by outcome: the groups and the sample behind them
    for technique in serving:
        mined = MINERS[technique](variant, held, ctx)
        details[technique] = dict(mined.details)
        if not mined.groups:
            continue
        groups = tuple(sorted(mined.groups, key=lambda group: group.fields))
        label = group_label(group.fields for group in groups)
        details[technique]["outcome"] = label
        if label in sets:
            continue
        if scores is None:
            scores = RuleScores(objects, held, {}, ctx)
            offered.append(Candidate(None, (0,), scores.without_node, NO_GROUPS, score=scores.without))
        node, score = scores.with_rules(given_entries(group.fields for group in groups))
        offered.append(Candidate(technique, (1,), node, label, score=score))
        sets[label] = (groups, mined.sample)
    if not offered:
        return Selected()
    decision = engine.resolve(DecisionPoint(KIND, variant.path, details), offered, objects)
    groups, sample = sets.get(decision.selected.label, ((), None)) if decision.selected is not None else ((), None)
    return Selected(groups, decision, sample)


def emit_groups(built: Built, node: SchemaNode, held: Presence, selected: Selected) -> None:
    """Write each selected group into the Variant's ``node`` as a clique: every member requires every other member."""
    # 6.5: the Base_Fields are under `required` already, in this and so in every branch of the family.
    assert set(held.required) <= set(node.kw.get("required") or ())
    if not selected.groups:
        return
    assert selected.decision is not None
    entries = dict(node.kw.get("dependentRequired") or {})
    for group in selected.groups:
        details = {"variant": held.variant, "group": list(group.fields), "support_count": held.count(group.fields[0]), "gain_bits": group.gain}
        record = selected.decision.template.record(Support(held.n, held.n), sample=selected.sample, details=details)
        for name in group.fields:
            entries[name] = [other for other in group.fields if other != name]
            built.record(node, "dependentRequired", record, item=name)
    node.kw["dependentRequired"] = {name: entries[name] for name in sorted(entries)}


def dependencies(built: Built, node: SchemaNode, variant: View, ctx: InferenceContext, index: int = 0) -> tuple[Presence, Selected]:
    """Give the Record node of one Variant its ``required`` list, its Field_Groups and its Co_Occurrence_Rules.

    The cliques of the selected Field_Groups are written first. The rules
    take them as given: none repeats one, and a rule whose antecedent a
    clique holds joins that entry, whose record then carries both. Returns
    the fields of the Variant and the Field_Groups selected for it.
    """
    held = presence(variant, index)
    emit_required(built, node, held)
    selected = select_groups(variant, held, ctx)
    emit_groups(built, node, held, selected)
    emit_rules(built, node, held, cooccurrence(variant, held, selected.field_sets, ctx))
    return held, selected


def add_dependencies(built: Built, node: SchemaNode, variant: View, ctx: InferenceContext, index: int = 0) -> Presence:
    """``dependencies``, for a caller that wants the fields of the Variant only."""
    return dependencies(built, node, variant, ctx, index)[0]
