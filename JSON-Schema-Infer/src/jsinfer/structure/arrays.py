"""Lists and Tuples (Requirement 7): the Tuple-or-List Judgment_Call of an array Path, and the node it gives.

``tuple_or_list`` judges whether position matters in the arrays at a Path.
It is resolved only when some non-flagged array there holds a non-flagged
element; a Path whose arrays are all empty resolves nothing and gets
neither ``items`` nor ``prefixItems``.

Array lengths count every element, flagged ones included, so a Tuple's
prefix spans the longest array and ``items: false`` never rejects a
non-flagged array. A position whose elements are all flagged has an empty
view, and its subschema is that of an empty view.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import Support
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.decide.support import tuple_support
from jsinfer.structure.nodes import Built, Slot, type_record, typed
from jsinfer.values.inferrer import ValueInferrer

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "tuple_or_list"
LIST: Final = "list"
TUPLE: Final = "tuple"
EMPTY: Final = "empty"
NO_ELEMENT: Final = "no element was observed"


@dataclass
class ArrayOutcome:
    """How an array Path was classified."""

    kind: str  # LIST, TUPLE, or EMPTY when no non-flagged element was observed
    length: int  # the maximum array length, flagged elements counted
    decision: Decision | None  # None for EMPTY: no Judgment_Call was resolved
    details: Mapping[str, Any] = field(default_factory=dict)  # what the `type` record of the Path notes


def list_candidate() -> SchemaNode:
    """The List schema that is scored: one element schema."""
    return SchemaNode(kw={**typed(JType.ARRAY), "items": SchemaNode()})


def tuple_candidate(length: int) -> SchemaNode:
    """The Tuple schema that is scored: one schema per position up to the maximum length, and nothing after."""
    return SchemaNode(kw={**typed(JType.ARRAY), "prefixItems": [SchemaNode() for _ in range(length)], "items": SchemaNode(boolean=False)})


def _statistics(arrays: View, elements: View) -> dict[str, Any]:
    sizes, counts = view_stats(arrays).array_sizes
    return {
        "arrays": len(arrays), "elements": len(elements), "distinct_lengths": len(sizes),
        "maximum_length": int(sizes.max()), "modal_length_arrays": int(counts.max()),
    }  # fmt: skip


def tuple_or_list(view: View, ctx: InferenceContext) -> ArrayOutcome:
    """Classify the arrays of ``view`` as a List or a Tuple (7.1, 7.10, 7.11)."""
    arrays = view.of_type(JType.ARRAY)
    elements = arrays.elements()
    length = int(arrays.array("size").max()) if len(arrays) else 0
    if len(elements) == 0:
        return ArrayOutcome(EMPTY, length, None, {KIND: NO_ELEMENT})
    statistics = _statistics(arrays, elements)
    candidates = [
        Candidate(None, (0,), list_candidate(), LIST),
        Candidate(None, (1,), tuple_candidate(length), TUPLE, withheld=tuple_support(arrays, length)),
    ]
    engine = ctx.engine
    assert engine is not None

    def features() -> np.ndarray:
        return np.array([[float(statistics[name]) for name in sorted(statistics)]], dtype=float)

    decision = engine.resolve(DecisionPoint(KIND, view.path, statistics), candidates, arrays, features)
    return ArrayOutcome(decision.outcome, length, decision)


def array_node(view: View, outcome: ArrayOutcome, ctx: InferenceContext) -> Built:
    """The node of an array Path: a List's ``items``, a Tuple's ``prefixItems`` and ``items: false``, or neither.

    ``minItems`` and ``maxItems`` are decided over the element counts of
    the arrays (16.4).
    """
    arrays = view.of_type(JType.ARRAY)
    n = len(arrays)
    node = SchemaNode(kw=typed(JType.ARRAY))
    built = Built(node)
    built.record(node, "type", type_record(n, outcome.details))
    if outcome.decision is not None:
        record = outcome.decision.template.record(Support(n, n), details={"judgment": outcome.kind})
        if outcome.kind == TUPLE:
            node.kw["prefixItems"] = []
            for position in range(outcome.length):
                node.kw["prefixItems"].append(SchemaNode())
                built.slots.append(Slot(node, "prefixItems", position, arrays.elements(position)))
            built.record(node, "prefixItems", record)
            # The prefix spans the longest array, so no non-flagged array is longer than it (7.4).
            node.kw["items"] = SchemaNode(boolean=False)
            built.record(node, "items", record)
        else:
            node.kw["items"] = SchemaNode()
            built.slots.append(Slot(node, "items", None, arrays.elements()))
            built.record(node, "items", record)
    for bound in ValueInferrer().decide_array_bounds(arrays, ctx):
        if bound.limit is not None and bound.record is not None:
            node.kw[bound.keyword] = bound.limit
            built.record(node, bound.keyword, bound.record)
    return built
