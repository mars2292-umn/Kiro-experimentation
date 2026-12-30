"""Views: the non-flagged Observations at a logical Path, and the FlagSet that leaves rows out.

A ``View`` names rows of the ObservationStore. The root view holds the
documents; every other view is derived from one by a step: the values under
one key of its objects (``child_key``), all values of its objects
(``child_map``, the Map wildcard), or the elements of its arrays
(``elements``). A view usually has one part, the rows of one column. A union
of Paths, as a Shared_Definition or a recursion needs, has several.

A row is left out of every view when it is flagged, belongs to a flagged
document, or has a flagged ancestor (Requirement 17.4). The first two are
filtered at each step; the third follows, because a child is in a view only
when its parent is in the view it was derived from. A view is a snapshot
under the flags of the moment: it records the ``FlagSet`` epoch it was taken
at. A flag added later makes it stale only when it leaves out one of the
view's own rows (the row, its document, or an ancestor of it); ``refreshed``
gives the view without those rows. Flags elsewhere, on the values below its
rows or at other Paths, leave it current: the walk raises flags at the Path
it is working on (17.2, 17.3), and what it holds of other Paths stays good.
"""

from __future__ import annotations

import hashlib
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Final

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import NONE, Column, ObservationStore
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, Path, ShapePath, Step, key_step, render
from jsinfer.core.sampling import SampleInfo, sample_indices

_NO_ROWS = np.empty(0, dtype=np.int64)


class FlagSet:
    """The Flagged_Documents and the flagged ``(column, row)`` items of a run.

    ``epoch`` increases with every change, so anything computed under one
    epoch can tell that it is out of date.
    """

    def __init__(self) -> None:
        self._documents: set[int] = set()
        self._items: dict[ShapePath, set[int]] = {}
        self._log: list[tuple[ShapePath | None, np.ndarray]] = []  # what each epoch added: documents (no column) or rows of a column
        self.epoch = 0

    def _added(self, column: ShapePath | None, new: list[int]) -> None:
        self._log.append((column, np.array(sorted(new), dtype=np.int64)))
        self.epoch += 1

    def flag_document(self, doc: int) -> bool:
        """Flag a document; returns whether that changed anything."""
        doc = int(doc)
        if doc in self._documents:
            return False
        self._documents.add(doc)
        self._added(None, [doc])
        return True

    def flag_item(self, column: ShapePath, row: int) -> bool:
        """Flag one row of a column; returns whether that changed anything."""
        return self.flag_items(column, [row]) == 1

    def flag_items(self, column: ShapePath, rows: Iterable[int]) -> int:
        """Flag several rows of a column; returns how many were not flagged before. One call is one epoch."""
        held = self._items.setdefault(tuple(column), set())
        new = sorted({int(row) for row in rows} - held)
        if new:
            held.update(new)
            self._added(tuple(column), new)
        return len(new)

    def since(self, epoch: int) -> list[tuple[ShapePath | None, np.ndarray]]:
        """What was flagged after ``epoch``: sorted document indices (no column) or sorted rows of a column, in order."""
        return self._log[epoch:]

    def n_items(self) -> int:
        """How many Flagged_Items there are: the flagged documents and the flagged rows."""
        return len(self._documents) + sum(len(rows) for rows in self._items.values())

    def documents(self) -> np.ndarray:
        """The flagged document indices, sorted."""
        return np.array(sorted(self._documents), dtype=np.int64)

    def rows(self, column: ShapePath) -> np.ndarray:
        """The flagged rows of a column, sorted."""
        return np.array(sorted(self._items.get(tuple(column), ())), dtype=np.int64)

    def items(self) -> list[tuple[ShapePath, int]]:
        """Every flagged item, in canonical order."""
        return [(column, row) for column in sorted(self._items) for row in sorted(self._items[column])]

    def is_flagged_document(self, doc: int) -> bool:
        return int(doc) in self._documents


# A part with this many times fewer rows than there are candidate children finds them by binary search.
_FEW: Final = 16


def _member(values: np.ndarray, sorted_set: np.ndarray) -> np.ndarray:
    """For each value, whether it is in ``sorted_set`` (sorted, distinct), by binary search."""
    if len(sorted_set) == 0:
        return np.zeros(len(values), dtype=bool)
    at = np.searchsorted(sorted_set, values)
    at[at == len(sorted_set)] = 0
    return sorted_set[at] == values


@dataclass(frozen=True, eq=False)
class ViewPart:
    """Rows of one column: sorted, distinct, never a flagged row."""

    column: ShapePath
    rows: np.ndarray  # int64


@dataclass(frozen=True, eq=False)
class View:
    """The non-flagged Observations at a logical Path (or, with several parts, at a union of Paths)."""

    path: Path
    parts: tuple[ViewPart, ...]
    store: ObservationStore = field(repr=False)
    flags: FlagSet = field(repr=False)
    epoch: int = 0  # the epoch of `flags` when the view was taken
    _checked: list[int] = field(default_factory=list, repr=False)  # the last epoch the view was found current at

    def __len__(self) -> int:
        return sum(len(part.rows) for part in self.parts)

    def is_current(self) -> bool:
        """Whether no flag added since the view was taken leaves out one of its rows."""
        known = max(self.epoch, self._checked[0] if self._checked else 0)
        if known == self.flags.epoch:
            return True
        if self._left_out(known).any():
            return False
        self._checked[:] = [self.flags.epoch]
        return True

    def _left_out(self, epoch: int) -> np.ndarray:
        """For each row, part after part, whether a flag added after ``epoch`` leaves it out: its own, its document's, or an ancestor's."""
        added = self.flags.since(epoch)
        found = []
        for part in self.parts:
            out = np.zeros(len(part.rows), dtype=bool)
            docs: np.ndarray | None = None
            for column, new in added:
                if column is None:
                    docs = self.store.column(part.column).doc[part.rows].astype(np.int64) if docs is None else docs
                    out |= _member(docs, new)
                elif part.column[: len(column)] == column:
                    rows, at = part.rows, part.column
                    while len(at) > len(column):  # up to the rows of the flagged column
                        rows, at = self.store.column(at).parent[rows].astype(np.int64), at[:-1]
                    out |= _member(rows, new)
            found.append(out)
        return np.concatenate(found) if found else np.zeros(0, dtype=bool)

    def refreshed(self) -> View:
        """The view under the flags as they are now: without the rows a flag added since leaves out."""
        if self.epoch == self.flags.epoch:
            return self
        kept = self.subset(~self._left_out(self.epoch))
        return View(self.path, kept.parts, self.store, self.flags, self.flags.epoch)

    # --- the rows ----------------------------------------------------------------------------

    def array(self, name: str) -> np.ndarray:
        """One field (``jtype``, ``value``, ``size``, ``doc``, ``key``, ``pos``, ``parent``) of the rows, part after part."""
        arrays = [getattr(self.store.column(part.column), name)[part.rows] for part in self.parts]
        if not arrays:
            return np.empty(0, dtype=np.int64)
        return arrays[0] if len(arrays) == 1 else np.concatenate(arrays)

    def digest(self) -> str:
        """An identifier of the view by its parts: equal for views that hold the same rows of the same columns."""
        hasher = hashlib.sha256()
        for part in sorted(self.parts, key=lambda part: part.column):
            hasher.update(render(part.column).encode("utf-8") + b"\0")
            hasher.update(len(part.rows).to_bytes(8, "little"))
            hasher.update(np.ascontiguousarray(part.rows, dtype=np.int64).tobytes())
        return hasher.hexdigest()

    # --- derived views -----------------------------------------------------------------------

    def _with(self, path: Path, parts: list[ViewPart]) -> View:
        merged: dict[ShapePath, np.ndarray] = {}
        for part in parts:
            held = merged.get(part.column)
            merged[part.column] = part.rows if held is None else np.union1d(held, part.rows)
        kept = tuple(ViewPart(column, merged[column]) for column in sorted(merged))
        return View(path, kept, self.store, self.flags, self.flags.epoch)

    def _children(self, step: Step, choose, key: int | None = NONE) -> list[ViewPart]:  # noqa: ANN001
        """The non-flagged rows one step below each part, among the candidates ``choose`` gives per column.

        ``key`` says what the candidates are: the rows of a key id, every row (``NONE``), or something else
        (``None``). For the first two, a part of few rows finds its children by binary search in the candidates'
        parents, which never decrease, and not by a pass over all of them: a view of one row is asked for its
        children once per row by the scorer (``_cheapest_branches``), which made that quadratic in the rows.
        """
        parts = []
        flagged_documents = self.flags.documents()
        for part in self.parts:
            below = (*part.column, step)
            column = self.store.column(below)
            candidates = choose(column)
            if key is not None and len(part.rows) * _FEW < len(candidates):
                parents = column.parents(key)
                low, high = np.searchsorted(parents, part.rows, side="left"), np.searchsorted(parents, part.rows, side="right")
                counts = high - low
                at = np.repeat(low - (np.cumsum(counts) - counts), counts) + np.arange(int(counts.sum()), dtype=np.int64)
                candidates = candidates[at]
                keep = np.ones(len(candidates), dtype=bool)
            else:
                keep = _member(column.parent[candidates], part.rows)
            if len(flagged_documents):
                keep &= ~_member(column.doc[candidates].astype(np.int64), flagged_documents)
            flagged_rows = self.flags.rows(below)
            if len(flagged_rows):
                keep &= ~_member(candidates, flagged_rows)
            parts.append(ViewPart(below, candidates[keep]))
        return parts

    def child_key(self, key: str) -> View:
        """The values under ``key`` of the objects in the view (a property of a Record)."""
        key_id = self.store.key_id(key)

        def choose(column: Column) -> np.ndarray:
            return column.by_key.get(key_id, _NO_ROWS)

        return self._with((*self.path, key_step(key)), self._children(MAPVAL_STEP, choose, key_id))

    def child_map(self) -> View:
        """Every member value of the objects in the view (the Map wildcard step)."""
        return self._with((*self.path, MAPVAL_STEP), self._children(MAPVAL_STEP, _all_rows))

    def elements(self, pos: int | None = None) -> View:
        """The elements of the arrays in the view, or only those at position ``pos``."""

        def choose(column: Column) -> np.ndarray:
            return _all_rows(column) if pos is None else np.flatnonzero(column.pos == pos).astype(np.int64, copy=False)

        return self._with((*self.path, ELEM_STEP), self._children(ELEM_STEP, choose, NONE if pos is None else None))

    def subset(self, mask: np.ndarray) -> View:
        """The rows the boolean ``mask`` selects; ``mask`` runs over the rows part after part."""
        mask = np.asarray(mask)
        if mask.dtype != bool or mask.shape != (len(self),):
            raise ValueError(f"the mask is a boolean array with one entry per row ({len(self)}), not {mask.dtype} {mask.shape}")
        parts, start = [], 0
        for part in self.parts:
            stop = start + len(part.rows)
            parts.append(ViewPart(part.column, part.rows[mask[start:stop]]))
            start = stop
        return View(self.path, tuple(parts), self.store, self.flags, self.epoch)

    def of_type(self, kind: JType) -> View:
        """The rows of one JType."""
        return self.subset(self.array("jtype") == int(kind))

    def union(self, other: View) -> View:
        """The rows of both views (a union of Paths); the Path of this one is kept as the representative."""
        if other.store is not self.store or other.flags is not self.flags:
            raise ValueError("views of different stores or flag sets cannot be united")
        return self._with(self.path, [*self.parts, *other.parts])


def _all_rows(column: Column) -> np.ndarray:
    return np.arange(len(column), dtype=np.int64)


def member_positions(objects: View, members: View) -> np.ndarray:
    """For each row of ``members``, the children of ``objects`` one step below, the position of its object among the rows of ``objects``."""
    offsets, at = {}, 0
    for part in objects.parts:
        offsets[part.column] = (at, part.rows)
        at += len(part.rows)
    found = []
    for part in members.parts:
        offset, rows = offsets[part.column[:-1]]
        found.append(np.searchsorted(rows, members.store.column(part.column).parent[part.rows]) + offset)
    return np.concatenate(found).astype(np.int64, copy=False) if found else np.empty(0, dtype=np.int64)


def root_view(store: ObservationStore, flags: FlagSet) -> View:
    """The view of the root Path: one row per document that is not flagged."""
    column = store.column(ROOT)
    rows = _all_rows(column)
    keep = ~_member(column.doc.astype(np.int64), flags.documents())
    flagged_rows = flags.rows(ROOT)
    if len(flagged_rows):
        keep &= ~_member(rows, flagged_rows)
    return View(ROOT, (ViewPart(ROOT, rows[keep]),), store, flags, flags.epoch)


def sample_rows(view: View, k: int, rng: np.random.Generator) -> tuple[View, SampleInfo | None]:
    """The view a super-linear Technique works on: ``sample_indices`` applied to the view's rows.

    Returns the whole view and ``None`` when it has at most ``k`` rows, and
    otherwise a subset of exactly ``k`` rows with the ``SampleInfo`` to record.
    """
    chosen, info = sample_indices(len(view), k, rng)
    if info is None:
        return view, None
    mask = np.zeros(len(view), dtype=bool)
    mask[chosen] = True
    return view.subset(mask), info
