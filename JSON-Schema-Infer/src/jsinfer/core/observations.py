"""Flattening and the ObservationStore: every value of every document as one row of a column.

A document is walked once, and each value in it (the document itself, each
object member's value, each array element) becomes one Observation: a row in
the column of its shape path. A shape path has one wildcard step per level,
``{*}`` for a value held by an object and ``[*]`` for an array element, so an
object with thousands of distinct keys fills one column, not one per key.

A row records where the value sits (its parent's row in the parent column,
its document, its key or its array position) and what it is (its JType, its
interned scalar value, and its size). Rows of a column are in document order
and, inside a document, in the order of the walk; the rows of the children of
one parent are therefore contiguous, and ``parent`` never decreases.

Keys and scalar values are interned. Their ids are assigned in a canonical
sort order when the partial stores of the chunks are merged (code-point order
for keys, ``value_order`` for scalars), so an id depends on the set of keys
or values in the collection and on nothing else: not on how the documents
were chunked, not on their order, not on the worker count (Requirements 27.5,
27.6, 29.4). Scalars are interned by ``canonical_key``, which is JSON Schema
instance equality, and each id maps to one canonical representative: an
integral number is the ``int`` it denotes.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, field
from typing import Any, Final

import numpy as np

from jsinfer.core.jsonvalue import JType, canonical_key, jtype, value_order
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, ShapePath
from jsinfer.core.workers import chunks, run_chunks

STAGE: Final = "ObservationStore"

# The fields of a row, with the type each is stored as.
FIELDS: Final[dict[str, type]] = {
    "parent": np.int64,
    "doc": np.int32,
    "jtype": np.uint8,
    "key": np.int32,
    "pos": np.int32,
    "value": np.int32,
    "size": np.int32,
}
NONE: Final = -1  # no parent, no key, no position, no scalar value, no size


@dataclass(eq=False)
class Column:
    """The Observations of one shape path, one array entry per row."""

    parent: np.ndarray  # int64 row in the parent column, -1 at the root; never decreases
    doc: np.ndarray  # int32 document index
    jtype: np.ndarray  # uint8 JType
    key: np.ndarray  # int32 interned key id of an object member's value, or -1
    pos: np.ndarray  # int32 position of an array element, or -1
    value: np.ndarray  # int32 interned scalar id, or -1 for an array or an object
    size: np.ndarray  # int32: code points of a string, elements of an array, keys of an object, else -1
    _by_key: dict[int, np.ndarray] | None = field(default=None, repr=False)
    _parents: dict[int, np.ndarray] = field(default_factory=dict, repr=False)

    def __len__(self) -> int:
        return len(self.parent)

    @property
    def by_key(self) -> dict[int, np.ndarray]:
        """The rows of each key id, sorted; built on first use."""
        if self._by_key is None and len(self.key) == 0:
            self._by_key = {}
        if self._by_key is None:
            order = np.argsort(self.key, kind="stable")
            ids, starts = np.unique(self.key[order], return_index=True)
            groups = np.split(order.astype(np.int64, copy=False), starts[1:])
            self._by_key = {int(key): rows for key, rows in zip(ids, groups, strict=True) if key != NONE}
        return self._by_key

    def parents(self, key: int = NONE) -> np.ndarray:
        """The parent rows of the rows of a key id, or of every row for ``NONE``: int64, never decreasing; kept once built."""
        found = self._parents.get(key)
        if found is None:
            rows = self.parent if key == NONE else self.parent[self.by_key.get(key, np.empty(0, dtype=np.int64))]
            found = self._parents[key] = rows.astype(np.int64, copy=False)
        return found

    def same_rows(self, other: Column) -> bool:
        """Whether two columns hold the same rows, field for field."""
        return all(np.array_equal(getattr(self, name), getattr(other, name)) for name in FIELDS)


def _empty_column() -> Column:
    return Column(**{name: np.empty(0, dtype=kind) for name, kind in FIELDS.items()})


@dataclass(eq=False)
class PartialStore:
    """The Observations of one chunk of documents, with ids local to the chunk.

    ``parent`` holds rows of this chunk's own parent column and ``doc`` holds
    indices in the whole collection. ``key`` and ``value`` index the chunk's
    own tables, in order of first appearance.
    """

    first_index: int
    n_docs: int
    columns: dict[ShapePath, Column]
    keys: list[str]
    values: list[Any]  # canonical representatives


@dataclass(eq=False)
class ObservationStore:
    """Every Observation of a Document_Collection, by shape path."""

    n_docs: int
    columns: dict[ShapePath, Column]
    keys: tuple[str, ...]  # key id -> key, in code-point order
    values: tuple[Any, ...]  # scalar id -> canonical representative, in `value_order`
    _key_ids: dict[str, int] = field(default_factory=dict, repr=False)
    _value_ids: dict[Any, int] = field(default_factory=dict, repr=False)

    def __post_init__(self) -> None:
        self._key_ids = {key: i for i, key in enumerate(self.keys)}
        self._value_ids = {canonical_key(value): i for i, value in enumerate(self.values)}

    def column(self, shape: ShapePath) -> Column:
        """The column of a shape path; an empty one when no value has that shape."""
        found = self.columns.get(shape)
        return _empty_column() if found is None else found

    def key_id(self, key: str) -> int:
        """The id of an object key, or -1 when no object of the collection has it."""
        return self._key_ids.get(key, NONE)

    def value_id(self, scalar: Any) -> int:
        """The id of a scalar value, or -1 when the collection does not hold it. ``1`` and ``1.0`` share an id."""
        return self._value_ids.get(canonical_key(scalar), NONE)

    def n_observations(self) -> int:
        return sum(len(self.columns[shape]) for shape in sorted(self.columns))

    def same_as(self, other: ObservationStore) -> bool:
        """Whether two stores hold the same documents' Observations with the same ids."""
        return (
            self.n_docs == other.n_docs
            and self.keys == other.keys
            and [canonical_key(v) for v in self.values] == [canonical_key(v) for v in other.values]
            and sorted(self.columns) == sorted(other.columns)
            and all(self.columns[shape].same_rows(other.columns[shape]) for shape in sorted(self.columns))
        )


class _Builder:
    """Rows being appended while a chunk is walked."""

    def __init__(self) -> None:
        self.rows: dict[ShapePath, dict[str, list[int]]] = {}
        self.keys: dict[str, int] = {}
        self.values: dict[Any, int] = {}
        self.representatives: list[Any] = []

    def add(self, shape: ShapePath, value: Any, parent: int, doc: int, key: int, pos: int) -> None:
        rows = self.rows.get(shape)
        if rows is None:
            rows = self.rows[shape] = {name: [] for name in FIELDS}
        row = len(rows["parent"])
        kind = jtype(value)
        rows["parent"].append(parent)
        rows["doc"].append(doc)
        rows["jtype"].append(int(kind))
        rows["key"].append(key)
        rows["pos"].append(pos)
        if kind is JType.OBJECT:
            rows["value"].append(NONE)
            rows["size"].append(len(value))
            below = (*shape, MAPVAL_STEP)
            for name, member in value.items():
                if not isinstance(name, str):
                    raise TypeError(f"an object key is a str, not {type(name).__name__}")
                key_id = self.keys.get(name)
                if key_id is None:
                    key_id = self.keys[name] = len(self.keys)
                self.add(below, member, row, doc, key_id, NONE)
        elif kind is JType.ARRAY:
            rows["value"].append(NONE)
            rows["size"].append(len(value))
            below = (*shape, ELEM_STEP)
            for position, item in enumerate(value):
                self.add(below, item, row, doc, NONE, position)
        else:
            scalar = canonical_key(value)
            value_id = self.values.get(scalar)
            if value_id is None:
                value_id = self.values[scalar] = len(self.representatives)
                self.representatives.append(scalar[1])
            rows["value"].append(value_id)
            rows["size"].append(len(value) if kind is JType.STRING else NONE)


def flatten_chunk(docs: Sequence[Any], first_index: int) -> PartialStore:
    """Walk each document once and append one row per value to the column of its shape path.

    ``first_index`` is the index in the whole collection of the chunk's first
    document.
    """
    builder = _Builder()
    for offset, document in enumerate(docs):
        builder.add(ROOT, document, NONE, first_index + offset, NONE, NONE)
    columns = {
        shape: Column(**{name: np.array(rows[name], dtype=kind) for name, kind in FIELDS.items()})
        for shape, rows in builder.rows.items()
    }
    return PartialStore(first_index, len(docs), columns, list(builder.keys), builder.representatives)


def _renumber(local_ids: np.ndarray, table: np.ndarray) -> np.ndarray:
    """Local ids replaced by the ids ``table`` gives them; -1 stays -1."""
    if len(table) == 0:
        return local_ids
    return np.where(local_ids == NONE, NONE, table[np.maximum(local_ids, 0)]).astype(np.int32, copy=False)


def merge_partials(parts: Sequence[PartialStore]) -> ObservationStore:
    """Merge the partial stores of consecutive chunks, in chunk order, into one store.

    Keys and scalar values are interned again, with ids in canonical sort
    order (code point for keys, ``value_order`` for scalars), so the ids do
    not depend on the chunking or on the order of the documents.
    """
    expected = parts[0].first_index if parts else 0
    for part in parts:
        if part.first_index != expected:
            raise ValueError(f"chunks are merged in order: expected a chunk starting at {expected}, got {part.first_index}")
        expected += part.n_docs
    keys = sorted({key for part in parts for key in part.keys})
    key_ids = {key: i for i, key in enumerate(keys)}
    by_scalar = {canonical_key(value): value for part in parts for value in part.values}
    values = sorted(by_scalar.values(), key=value_order)
    value_ids = {canonical_key(value): i for i, value in enumerate(values)}

    shapes = sorted({shape for part in parts for shape in part.columns})
    pieces: dict[ShapePath, dict[str, list[np.ndarray]]] = {shape: {name: [] for name in FIELDS} for shape in shapes}
    rows_so_far = dict.fromkeys(shapes, 0)
    for part in parts:
        key_table = np.array([key_ids[key] for key in part.keys], dtype=np.int32)
        value_table = np.array([value_ids[canonical_key(value)] for value in part.values], dtype=np.int32)
        added = {}
        for shape in sorted(part.columns):
            column = part.columns[shape]
            parent = column.parent if not shape else column.parent + rows_so_far[shape[:-1]]
            pieces[shape]["parent"].append(parent)
            pieces[shape]["key"].append(_renumber(column.key, key_table))
            pieces[shape]["value"].append(_renumber(column.value, value_table))
            for name in ("doc", "jtype", "pos", "size"):
                pieces[shape][name].append(getattr(column, name))
            added[shape] = len(column)
        for shape, count in added.items():  # after the whole part: a parent offset is the rows of earlier parts
            rows_so_far[shape] += count
    columns = {
        shape: Column(**{name: np.concatenate(pieces[shape][name]).astype(kind, copy=False) for name, kind in FIELDS.items()})
        for shape in shapes
    }
    n_docs = sum(part.n_docs for part in parts)
    return ObservationStore(n_docs, columns, tuple(keys), tuple(values))


def _flatten_unit(unit: tuple[Sequence[Any], int]) -> PartialStore:
    return flatten_chunk(*unit)


def build_store(documents: Sequence[Any], chunk_size: int, workers: int = 1) -> ObservationStore:
    """The ObservationStore of a collection, flattened in chunks of ``chunk_size`` documents.

    ``chunk_size`` is the Resource_Parameter ``ingest.chunk_size``. The chunks
    depend on the documents and on that size only, and the result is the same
    for every chunk size and every worker count.
    """
    units = [(documents[span.start : span.stop], span.start) for span in chunks(len(documents), chunk_size)]
    return merge_partials(run_chunks(_flatten_unit, units, workers, STAGE))
