"""What a Structure_Analyzer component hands back: a node, the records of its Constraints, and the child positions.

A component builds the keywords it decides and leaves each child position
(a property, the Map's value schema, ``items``, an entry of ``prefixItems``)
as an empty schema object with the view the child is inferred from: a
``Slot``. The walk fills the slots by recursion. Until it does, the node is
a schema that accepts every value at those positions, which is sound, and
the MDL_Scorer reads an empty schema object there as the Naive_Merge
subschema of the Observations (local scoring).
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass, field, replace
from typing import Any

from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.provenance import ProvenanceRecord, Support, baseline_technique, laplace
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import View


@dataclass(frozen=True, eq=False)
class Slot:
    """One child position of a built node, and the view its subschema is inferred from."""

    parent: SchemaNode
    keyword: str  # "properties", "additionalProperties", "items" or "prefixItems"
    item: str | int | None  # the property name or the position; None for a keyword that holds one subschema
    view: View

    def held(self) -> SchemaNode:
        """The node at the position now."""
        value = self.parent.kw[self.keyword]
        return value if self.item is None else value[self.item]

    def fill(self, node: SchemaNode) -> None:
        """Put the inferred subschema at the position."""
        if self.item is None:
            self.parent.kw[self.keyword] = node
        else:
            self.parent.kw[self.keyword][self.item] = node


@dataclass
class Built:
    """A node a component built, the Provenance_Record of each of its Constraints, and the slots the walk fills."""

    node: SchemaNode
    records: dict[ConstraintId, ProvenanceRecord] = field(default_factory=dict)
    slots: list[Slot] = field(default_factory=list)

    def record(self, node: SchemaNode, keyword: str, record: ProvenanceRecord, item: str | int | None = None) -> None:
        self.records[ConstraintId(node.nid, keyword, item)] = record

    def absorb(self, other: Built) -> None:
        """Take the records and slots of a node built inside this one."""
        self.records.update(other.records)
        self.slots.extend(other.slots)


    def take(self, other: Built) -> None:
        """Move the keywords of another node onto this one, with their records and slots; ``type`` is left to the caller.

        The two nodes constrain different JSON types, so they share no keyword but ``type``.
        """
        clash = [keyword for keyword in other.node.kw if keyword != "type" and keyword in self.node.kw]
        if clash:
            raise ValueError(f"both nodes hold {', '.join(clash)}")
        self.node.kw.update({keyword: value for keyword, value in other.node.kw.items() if keyword != "type"})
        for constraint, record in other.records.items():
            if constraint.nid != other.node.nid:
                self.records[constraint] = record
            elif constraint.keyword != "type":
                self.records[replace(constraint, nid=self.node.nid)] = record
        self.slots += [replace(slot, parent=self.node) if slot.parent is other.node else slot for slot in other.slots]


def type_record(n: int, details: Mapping[str, Any] | None = None) -> ProvenanceRecord:
    """The record of a ``type`` Constraint over ``n`` Observations: the Baseline_Rule's, with what a component notes on it."""
    return ProvenanceRecord(baseline_technique("type"), Support(n, n), laplace(n, n), details=details or {})


def typed(kind: JType) -> dict[str, Any]:
    """The keywords a node of one structured type starts from."""
    return {"type": type_names([kind])}
