"""Naive_Merge: the baseline schema of a collection, as a join over its documents (Requirement 34.4).

The Naive_Merge schema of a collection says, at each Path, which JSON types
were observed (``integer`` when every observed number has a zero fraction,
``number`` otherwise, never both), which keys the objects there held, which of
those keys every one of the objects held, and one subschema for all the
elements of the arrays there. It uses no keyword other than ``type``,
``properties``, ``required`` and ``items`` (and ``$schema`` when written).

It is computed two ways, which must agree:

- ``naive_merge(documents)`` is the fold of ``join`` over ``naive_of``. The
  join is associative, commutative and idempotent, so the result is the same
  for every order of the documents and every split into chunks.
- ``naive_node(view)`` reads the same schema off an ObservationStore view,
  from its statistics, without walking documents. The pipeline uses it for
  the subschemas of descendants and for schemas built from failing values.

The layout follows the Kernel's ``NaiveOf`` and ``Join`` exactly, edge cases
included: a schema whose types include ``object`` has ``properties`` and
``required``, empty when no object held a key; a schema whose types include
``array`` has ``items`` only when some array held an element; a Path seen
only as ``null`` is ``{"type": "null"}``. The Kernel proves the laws of its
join and that the join of a value's schema accepts the value; the conformance
check of Property 62 compares this module with it on generated collections.
"""

from __future__ import annotations

from collections.abc import Sequence
from functools import reduce
from typing import Any, Final

from jsinfer.core.jsonvalue import JType, jtype, type_names
from jsinfer.core.schema_model import SchemaModel, SchemaNode, node_from_document, node_to_document
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.core.workers import chunks, run_chunks
from jsinfer.io.emit import TYPE_ORDER, SchemaEmitter

STAGE: Final = "Naive_Merge"
KEYWORDS: Final = ("type", "properties", "required", "items")


def _types(node: SchemaNode) -> list[str]:
    held = node.kw.get("type", [])
    return [held] if isinstance(held, str) else list(held)


def _type_list(names: Sequence[str]) -> list[str]:
    """Type names in the fixed order, with `integer` left out beside `number`, which accepts the integers too."""
    present = set(names)
    if "number" in present:
        present.discard("integer")
    return [name for name in TYPE_ORDER if name in present]


def naive_of(value: Any) -> SchemaNode:
    """The Naive_Merge schema of one JSON value."""
    kind = jtype(value)
    kw: dict[str, Any] = {"type": type_names([kind])}
    if kind is JType.OBJECT:
        kw["properties"] = {key: naive_of(member) for key, member in value.items()}
        kw["required"] = sorted(value)
    elif kind is JType.ARRAY and value:
        kw["items"] = reduce(join, (naive_of(element) for element in value))
    return SchemaNode(kw=kw)


def join(a: SchemaNode, b: SchemaNode) -> SchemaNode:
    """The join of two Naive_Merge schemas: the least schema of that form that takes in both.

    Neither argument is changed, and the result shares no node with them.
    """
    kw: dict[str, Any] = {"type": _type_list([*_types(a), *_types(b)])}
    ours, theirs = a.kw.get("properties"), b.kw.get("properties")
    if ours is not None or theirs is not None:
        ours, theirs = ours or {}, theirs or {}
        merged = {}
        for key in sorted({*ours, *theirs}):
            if key in ours and key in theirs:
                merged[key] = join(ours[key], theirs[key])
            else:
                merged[key] = _copy(ours[key] if key in ours else theirs[key])
        kw["properties"] = merged
    needed, also = a.kw.get("required"), b.kw.get("required")
    if needed is not None or also is not None:
        # A side that holds no object leaves the other side's list as it is.
        kw["required"] = sorted(needed if also is None else also if needed is None else set(needed).intersection(also))
    items, more = a.kw.get("items"), b.kw.get("items")
    if items is not None or more is not None:
        kw["items"] = join(items, more) if items is not None and more is not None else _copy(items if items is not None else more)
    return SchemaNode(kw=kw)


def _copy(node: SchemaNode) -> SchemaNode:
    return node_from_document(node_to_document(node))


def _merge_chunk(documents: Sequence[Any]) -> Any:
    """The Naive_Merge schema of a chunk, as a document: node ids are a process's own and do not cross to another."""
    return node_to_document(reduce(join, (naive_of(document) for document in documents)))


def naive_merge(documents: Sequence[Any], chunk_size: int = 2_000, workers: int = 1) -> SchemaModel:
    """The Naive_Merge schema of a collection: the fold of ``join`` over ``naive_of``.

    The documents are folded in chunks of ``chunk_size`` through
    ``run_chunks`` and the chunk results are joined; the result does not
    depend on the chunk size, the worker count, or the order of the
    documents. ``ValueError`` for an empty collection, which has no schema.
    """
    if len(documents) == 0:
        raise ValueError("Naive_Merge of an empty collection is not defined")
    units = [documents[span.start : span.stop] for span in chunks(len(documents), chunk_size)]
    parts = [node_from_document(part) for part in run_chunks(_merge_chunk, units, workers, STAGE)]
    return SchemaModel(reduce(join, parts) if len(parts) > 1 else parts[0])


def naive_merge_bytes(documents: Sequence[Any], chunk_size: int = 2_000, workers: int = 1) -> bytes:
    """The Naive_Merge schema of a collection as the bytes of a schema file, written by the Schema_Emitter."""
    return SchemaEmitter().emit(naive_merge(documents, chunk_size, workers))


def naive_node(view: View) -> SchemaNode:
    """The Naive_Merge schema of the Observations in a view, read off the view's statistics.

    It equals ``naive_merge`` of the values the view holds. Flagged rows are
    in no view, so they do not count. An empty view gives the schema ``{}``.
    """
    stats = view_stats(view)
    if stats.n_rows == 0:
        return SchemaNode()
    kw: dict[str, Any] = {"type": type_names(stats.types)}
    if stats.n_objects:
        keys = view.store.keys
        counts = stats.key_counts
        kw["properties"] = {keys[key]: naive_node(view.child_key(keys[key])) for key in sorted(counts)}
        kw["required"] = sorted(keys[key] for key in sorted(counts) if counts[key] == stats.n_objects)
    if stats.type_counts[JType.ARRAY]:
        elements = view.elements()
        if len(elements):
            kw["items"] = naive_node(elements)
    return SchemaNode(kw=kw)
