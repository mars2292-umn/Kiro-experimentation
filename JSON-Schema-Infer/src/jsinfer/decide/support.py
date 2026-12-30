"""Document_Support: a closing candidate must not rest on a single document.

A Constraint that closes a set (a Closed_Enum, a closed Record, a Tuple, a
bound) says that what was not seen does not occur. When the only evidence
for one of its members is one document, leaving that document out would
have produced a schema that rejects it. Each check here is that
leave-one-document-out test in closed form, over the ``doc`` field of the
Observations: it returns ``None`` when the candidate is supported, and
otherwise the facts to record with the withheld candidate.

An induced Pattern closes the set of shapes a string may have. Its test
(``pattern_support``) holds out a fold of documents at a time, since the
Pattern of the remaining strings has to be induced again.

Document_Support is a validation and not a Technique: it has no registry
entry and no toggle, and it is never applied to the ``type`` and
``required`` Baseline_Rules. With a single document every closing candidate
is withheld; for a bound, every candidate but omitting it.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from fractions import Fraction
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import JType, canonical_value, value_order
from jsinfer.core.views import View
from jsinfer.mdl.codes import exact
from jsinfer.mdl.scorer import values_of
from jsinfer.values import induction, patterns

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

Facts = dict[str, Any]
MINIMUM: Final = "minimum"
MAXIMUM: Final = "maximum"
PATTERN_FOLDS: Final = 3


def _documents(view: View) -> int:
    return len(np.unique(view.array("doc")))


def enum_support(view: View) -> Facts | None:
    """A Closed_Enum over the view's values: supported iff every distinct value occurs in at least two documents."""
    docs, ids = view.array("doc"), view.array("value")
    single: list[Any] = []
    for value_id in np.unique(ids[ids >= 0]).tolist():
        if len(np.unique(docs[ids == value_id])) < 2:
            single.append(view.store.values[value_id])
    containers = np.flatnonzero(ids < 0)
    if len(containers):
        mask = np.zeros(len(view), dtype=bool)
        mask[containers] = True
        seen: dict[bytes, tuple[Any, set[int]]] = {}
        for value, doc in zip(values_of(view.subset(mask)), docs[containers].tolist(), strict=True):
            seen.setdefault(canonical_bytes(canonical_value(value)), (value, set()))[1].add(doc)
        single.extend(seen[key][0] for key in sorted(seen) if len(seen[key][1]) < 2)
    documents = _documents(view)
    if documents >= 2 and not single:
        return None
    return {"documents": documents, "single_document_values": sorted(single, key=value_order)}


def record_support(view: View, keys: Sequence[str]) -> Facts | None:
    """A closed Record with the properties ``keys``: supported iff objects of at least two documents hold each key."""
    objects = view.of_type(JType.OBJECT)
    single = [key for key in sorted(set(keys)) if _documents(objects.child_key(key)) < 2]
    documents = _documents(objects)
    if documents >= 2 and not single:
        return None
    return {"documents": documents, "single_document_keys": single}


def tuple_support(view: View, length: int) -> Facts | None:
    """A Tuple of ``length`` positions: supported iff the arrays of at least two documents reach the last position.

    An array reaches as far as it is long, flagged elements included, as the Tuple's own length is counted.
    """
    arrays = view.of_type(JType.ARRAY)
    sizes, docs = arrays.array("size"), arrays.array("doc")
    single = [position for position in range(length) if len(np.unique(docs[sizes > position])) < 2]
    documents = _documents(arrays)
    if documents >= 2 and not single:
        return None
    return {"documents": documents, "single_document_positions": single}


def bound_support(
    quantities: Sequence[Any], docs: Sequence[int], side: str, recompute: Callable[[Fraction], Any],
) -> Facts | None:  # fmt: skip
    """A bound on one side of the observed quantities, each with the document it comes from.

    ``recompute`` gives the candidate's limit as a function of the observed
    extreme (the candidate ladder supplies it). The candidate is supported
    iff at least two documents attain the observed extreme, or its limit
    recomputed from the extreme over the other documents still covers the
    observed extreme.
    """
    if side not in (MINIMUM, MAXIMUM):
        raise ValueError(f"a bound is on the {MINIMUM} or the {MAXIMUM} side, not {side!r}")
    values = [exact(quantity) for quantity in quantities]
    if len(values) != len(docs):
        raise ValueError("each quantity comes with its document")
    documents = len(set(docs))
    if not values:
        return {"documents": 0, "leave_one_out_value": None}
    pick = min if side == MINIMUM else max
    extreme = pick(values)
    attaining = sorted({doc for value, doc in zip(values, docs, strict=True) if value == extreme})
    if len(attaining) >= 2:
        return None
    others = [value for value, doc in zip(values, docs, strict=True) if doc != attaining[0]]
    if not others:
        return {"documents": documents, "leave_one_out_value": None}
    limit = recompute(pick(others))
    covered = limit is not None and (exact(limit) <= extreme if side == MINIMUM else exact(limit) >= extreme)
    if covered:
        return None
    return {"documents": documents, "leave_one_out_value": limit}


def strings_by_document(view: View) -> dict[int, set[str]]:
    """The strings each document holds among the string rows of ``view``."""
    held: dict[int, set[str]] = {}
    values = view.store.values
    for doc, value_id in zip(view.array("doc").tolist(), view.array("value").tolist(), strict=True):
        held.setdefault(doc, set()).add(values[value_id])
    return held


def pattern_support(
    held: View | Mapping[int, Collection[str]], candidates: Sequence[induction.Induced], ctx: InferenceContext
) -> dict[str, Facts | None]:
    """Induced Patterns over the strings the documents hold at a Path: the facts of each withheld one, by its Pattern.

    ``held`` is the view of the string rows, or the strings (the keys, at a
    Map Path) of each document. The documents are ordered by the sorted
    tuple of the strings each holds, never by their index, and dealt
    round-robin into ``min(3, documents)`` folds. For each fold that holds a
    string no other fold holds, the Pattern of the candidate's rung is
    induced from the strings of the other folds. The candidate is supported
    iff every such Pattern exists and matches every string only its fold
    holds. When no fold holds a string of its own, nothing can be held out
    and every candidate is withheld as untested.
    """
    by_document = strings_by_document(held) if isinstance(held, View) else held
    documents = sorted(tuple(sorted(set(strings))) for strings in by_document.values() if strings)
    count = min(PATTERN_FOLDS, len(documents))
    folds = [{text for strings in documents[index::count] for text in strings} for index in range(count)]
    tested: list[tuple[int, set[str], set[str]]] = []  # a fold, the strings only it holds, the strings of the others
    for index, own in enumerate(folds):
        others: set[str] = set().union(*(fold for other, fold in enumerate(folds) if other != index))
        if own - others:
            tested.append((index, own - others, others))
    if not tested:
        return {candidate.pattern: {"documents": len(documents), "held_out": 0, "untested": True} for candidate in candidates}
    induced: dict[tuple[int, induction.Rung], patterns.Ast | None] = {}
    mergers: dict[int, dict[int, induction.Merger]] = {}  # by fold: the merge its exact rungs share
    found: dict[str, Facts | None] = {}
    for candidate in candidates:
        facts: Facts | None = None
        for index, alone, others in tested:
            if (index, candidate.rung) not in induced:
                induced[index, candidate.rung] = induction.induce_at(others, candidate.rung, ctx.scorer, mergers.setdefault(index, {}))  # type: ignore[arg-type]
            ast = induced[index, candidate.rung]
            unmatched = len(alone) if ast is None else sum(1 for text in alone if patterns.match(ast, text) is None)
            if unmatched:
                facts = {"documents": len(documents), "fold": index, "held_out": len(alone), "unmatched": unmatched}
                break
        found[candidate.pattern] = facts
    return found
