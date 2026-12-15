"""Which fields the objects of a Variant hold, and the ``required`` Baseline_Rule (Requirement 9, criteria 1, 2 and 7).

``presence`` reads one packed bitset per field from the non-flagged objects
of one Variant. A field is present in an object that holds its key, whatever
the value, ``null`` included. A field every object holds is required, and
every other field some object holds is optional; nothing outside the Variant
is looked at.

``emit_required`` puts the ``required`` list into the Variant's node. The
rule runs in every run: it has no registry entry, resolves no
Decision_Point, and is never withheld.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.structure.nodes import Built


@dataclass(frozen=True, eq=False)
class Presence:
    """The fields of one Variant and the objects that hold each."""

    fields: tuple[str, ...]  # the fields at least one object holds, in code-point order
    bits: np.ndarray  # one row per field: its objects, packed eight to a byte
    counts: tuple[int, ...]  # how many objects hold each field
    n: int  # the objects of the Variant
    variant: int = 0  # which Variant of its Path this is, as the records and the report name it

    @property
    def required(self) -> tuple[str, ...]:
        """The fields every object holds."""
        return tuple(name for name, count in zip(self.fields, self.counts, strict=True) if count == self.n)

    @property
    def optional(self) -> tuple[str, ...]:
        """The fields some but not all objects hold."""
        return tuple(name for name, count in zip(self.fields, self.counts, strict=True) if count < self.n)

    def count(self, field: str) -> int:
        """How many objects hold the field; 0 for one that none holds."""
        return self.counts[self.fields.index(field)] if field in self.fields else 0


def presence(variant: View, index: int = 0) -> Presence:
    """The fields of the non-flagged objects of ``variant``, which is Variant ``index`` of its Path."""
    objects = variant.of_type(JType.OBJECT)
    stats = view_stats(objects)
    ids = stats.key_ids.tolist()  # increasing ids are code-point order of the keys
    width = (len(objects) + 7) // 8
    bits = np.stack([stats.presence_bits(key) for key in ids]) if ids else np.empty((0, width), dtype=np.uint8)
    return Presence(tuple(objects.store.keys[key] for key in ids), bits, tuple(stats.key_counts[key] for key in ids), len(objects), index)


def emit_required(built: Built, node: SchemaNode, held: Presence) -> None:
    """Give the Variant's ``node`` its ``required`` list, empty when no field is required, with one record per entry.

    An empty list is written as Naive_Merge writes it; it holds no Constraint.
    """
    node.kw["required"] = list(held.required)
    for name in held.required:
        built.record(node, "required", ProvenanceRecord.baseline("required", Support(held.n, held.n)), item=name)
