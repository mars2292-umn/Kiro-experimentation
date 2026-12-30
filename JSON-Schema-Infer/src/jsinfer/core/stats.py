"""Statistics of a view, computed once and cached.

``ViewStats`` holds what the inference components read about the
Observations at a Path: how many there are of each JType, how often each
scalar value occurs, the lengths of the strings, the sizes of the arrays and
objects, how many documents the rows come from, and, for the objects, which
of them hold each key.

Every statistic is a count or a multiset over the rows. None depends on the
order of the rows, so the statistics of a collection are the same for every
order of its documents (Requirements 27.5, 27.6). The one exception is by
design: a presence bitset has one bit per object *in view order*, which is
what makes two bitsets of the same view comparable position by position.
Its population count does not depend on the order.

Results are cached by ``(view digest, flag epoch)``: adding a flag starts a
new epoch, so nothing computed before the flag is returned after it.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from fractions import Fraction
from functools import cached_property
from typing import Any

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import MAPVAL_STEP
from jsinfer.core.views import View

Histogram = tuple[np.ndarray, np.ndarray]
"""Distinct values in increasing order, and how often each occurs."""


def _histogram(values: np.ndarray) -> Histogram:
    distinct, counts = np.unique(values, return_counts=True)
    return distinct.astype(np.int64, copy=False), counts.astype(np.int64, copy=False)


def histogram_dict(histogram: Histogram) -> dict[int, int]:
    """A histogram as a dict from value to count, in increasing order of the value."""
    return {int(value): int(count) for value, count in zip(*histogram, strict=True)}


@dataclass(eq=False)
class ViewStats:
    """The statistics of one view. Build it with ``view_stats`` or ``StatsCache.get``."""

    view: View = field(repr=False)

    @cached_property
    def n_rows(self) -> int:
        return len(self.view)

    @cached_property
    def type_counts(self) -> dict[JType, int]:
        """The number of rows of each JType, every JType listed."""
        counts = np.bincount(self.view.array("jtype"), minlength=len(JType))
        return {kind: int(counts[kind]) for kind in JType}

    @cached_property
    def types(self) -> frozenset[JType]:
        """The JTypes that occur."""
        return frozenset(kind for kind in JType if self.type_counts[kind])

    @cached_property
    def value_counts(self) -> Histogram:
        """The scalar value ids that occur, in increasing order, and the number of rows of each."""
        ids = self.view.array("value")
        return _histogram(ids[ids >= 0])

    def _sizes(self, kind: JType) -> Histogram:
        return _histogram(self.view.array("size")[self.view.array("jtype") == int(kind)])

    @cached_property
    def string_lengths(self) -> Histogram:
        """The lengths, in code points, of the strings, with the number of strings of each length."""
        return self._sizes(JType.STRING)

    @cached_property
    def array_sizes(self) -> Histogram:
        """The numbers of elements of the arrays, with the number of arrays of each size."""
        return self._sizes(JType.ARRAY)

    @cached_property
    def object_sizes(self) -> Histogram:
        """The numbers of keys of the objects, with the number of objects of each size."""
        return self._sizes(JType.OBJECT)

    @cached_property
    def n_documents(self) -> int:
        """The number of distinct documents the rows come from."""
        return len(np.unique(self.view.array("doc")))

    # --- keys of the objects -----------------------------------------------------------------

    @cached_property
    def n_objects(self) -> int:
        return self.type_counts[JType.OBJECT]

    @cached_property
    def _members(self) -> tuple[np.ndarray, list[np.ndarray]]:
        """The key ids that occur, in increasing order, and for each the positions of the objects that hold it.

        A position is the index of an object among the objects of the view,
        part after part. An object holds a key with any value (9.2), so a
        member that is a Flagged_Item is counted: flagging a value sets the
        value aside, not the key of the object that holds it.
        """
        objects = self.view.of_type(JType.OBJECT)
        key_ids: list[np.ndarray] = []
        positions: list[np.ndarray] = []
        offset = 0
        for part in objects.parts:
            column = objects.store.column((*part.column, MAPVAL_STEP))
            if len(part.rows) and len(column):
                parents = column.parent.astype(np.int64, copy=False)
                at = np.minimum(np.searchsorted(part.rows, parents), len(part.rows) - 1)
                held = np.flatnonzero(part.rows[at] == parents)
                key_ids.append(column.key[held])
                positions.append(at[held] + offset)
            offset += len(part.rows)
        if not key_ids or not sum(len(ids) for ids in key_ids):
            return np.empty(0, dtype=np.int64), []
        keys, where = np.concatenate(key_ids), np.concatenate(positions)
        order = np.lexsort((where, keys))
        distinct, starts = np.unique(keys[order], return_index=True)
        return distinct.astype(np.int64, copy=False), np.split(where[order].astype(np.int64, copy=False), starts[1:])

    @cached_property
    def key_ids(self) -> np.ndarray:
        """The ids of the keys the objects hold, in increasing order (which is code-point order of the keys)."""
        return self._members[0]

    @cached_property
    def key_counts(self) -> dict[int, int]:
        """For each key id, the number of objects that hold the key."""
        ids, groups = self._members
        return {int(key): len(group) for key, group in zip(ids, groups, strict=True)}

    def key_presence(self, key_id: int) -> np.ndarray:
        """Which objects hold the key: one boolean per object of the view, in view order."""
        present = np.zeros(self.n_objects, dtype=bool)
        ids, groups = self._members
        at = int(np.searchsorted(ids, key_id))
        if at < len(ids) and ids[at] == key_id:
            present[groups[at]] = True
        return present

    def presence_bits(self, key_id: int) -> np.ndarray:
        """``key_presence`` packed eight objects to a byte (``np.packbits``); the bitset of the key."""
        return np.packbits(self.key_presence(key_id))


def view_stats(view: View) -> ViewStats:
    """The statistics of a view, not cached."""
    return ViewStats(view)


class StatsCache:
    """The statistics computed so far in a run, by ``(view digest, flag epoch)``."""

    def __init__(self) -> None:
        self._held: dict[tuple[str, int], ViewStats] = {}
        self.hits = 0
        self.misses = 0

    def get(self, view: View) -> ViewStats:
        """The statistics of ``view`` under the flags as they are now.

        A view taken before the last flag was added is refused: its rows may
        include what the flag leaves out.
        """
        if not view.is_current():
            raise ValueError("the view was taken before a flag was added; derive it again from root_view")
        key = (view.digest(), view.flags.epoch)
        held = self._held.get(key)
        if held is None:
            self.misses += 1
            held = self._held[key] = ViewStats(view)
        else:
            self.hits += 1
        return held

    def __len__(self) -> int:
        return len(self._held)


def chao1(distinct: int, f1: int, f2: int) -> float:
    """The Chao1 estimate of how many distinct items there are, from those seen, seen once and seen twice."""
    return float(distinct + (Fraction(f1 * f1, 2 * f2) if f2 else Fraction(f1 * (f1 - 1), 2)))


@dataclass(frozen=True)
class EnumStatistics:
    """The six statistics of Requirement 15.1."""

    n: int  # the scalar Observations
    s_obs: int  # the distinct values
    f1: int  # the values observed exactly once
    f2: int  # the values observed exactly twice
    good_turing: float  # the unseen mass, f1 / n
    chao1: float  # S_obs + f1^2 / (2 f2), or S_obs + f1 (f1 - 1) / 2 when f2 is 0

    def as_details(self) -> dict[str, Any]:
        return {"n": self.n, "S_obs": self.s_obs, "f1": self.f1, "f2": self.f2, "good_turing": self.good_turing, "chao1": self.chao1}


def enum_statistics(view: View) -> EnumStatistics | None:
    """The statistics over the scalar Observations of the view, or ``None`` when it holds none."""
    ids = view.array("value")
    ids = ids[ids >= 0]
    if len(ids) == 0:
        return None
    counts = np.unique(ids, return_counts=True)[1]
    n, s_obs, f1, f2 = len(ids), len(counts), int((counts == 1).sum()), int((counts == 2).sum())  # noqa: PLR2004
    return EnumStatistics(n, s_obs, f1, f2, f1 / n, chao1(s_obs, f1, f2))
