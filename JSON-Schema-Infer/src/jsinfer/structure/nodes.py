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
from typing import TYPE_CHECKING, Any

from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.paths import Path
from jsinfer.core.provenance import ProvenanceRecord, Support, baseline_technique, laplace
from jsinfer.core.report import Mark
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import View

if TYPE_CHECKING:
    from jsinfer.decide.engine import RecordTemplate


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


@dataclass(frozen=True, eq=False)
class Analyzed:
    """What the walk analyzed a node from (8.1): its view, and the report entries its analysis recorded.

    The node of a Path holds the entries recorded from the start of its analysis to the end, those of its
    descendants included. A Variant branch holds the objects of its Variant and no entries of its own: what was
    recorded about it stands among the entries of its Path, and its children hold theirs.
    """

    view: View
    entries: tuple[Mark, Mark] | None = None  # from, up to: marks of the run's ReportBuilder


@dataclass(frozen=True, eq=False)
class Reference:
    """A position that refers to a Shared_Definition: its node, the Path it stands at, and the objects it describes there."""

    node: SchemaNode  # an empty schema object while the walk runs, a `$ref` once the definition has its name
    path: Path
    count: int


@dataclass(eq=False)
class Definition:
    """A Shared_Definition: its body, the positions that refer to it, and what it was made from."""

    body: SchemaNode
    references: list[Reference]  # as they were made; a later merge may have replaced some
    sites: tuple[tuple[Path, int], ...]  # the Paths whose subschema it is, each with its non-flagged Observations
    origin: str  # the Technique that made it: `structure.recursion` or `structure.shared_defs`
    template: RecordTemplate  # the decision behind it: the record of every `$ref` to it, short of the Support


@dataclass
class Built:
    """A node a component built, the Provenance_Record of each of its Constraints, and the slots the walk fills."""

    node: SchemaNode
    records: dict[ConstraintId, ProvenanceRecord] = field(default_factory=dict)
    slots: list[Slot] = field(default_factory=list)
    analyzed: dict[int, Analyzed] = field(default_factory=dict)  # by node id: every node the walk inferred from a view
    definitions: list[Definition] = field(default_factory=list)  # the recursive definitions found below, not yet in `$defs`
    variants: list[View] = field(default_factory=list)  # of a finished node: the objects of each branch of its Path, when it has two or more
    entries: tuple[Mark, Mark] | None = None  # of a finished node: the report entries its analysis recorded, as marks

    def record(self, node: SchemaNode, keyword: str, record: ProvenanceRecord, item: str | int | None = None) -> None:
        self.records[ConstraintId(node.nid, keyword, item)] = record

    def absorb(self, other: Built) -> None:
        """Take the records and slots of a node built inside this one."""
        self.records.update(other.records)
        self.slots.extend(other.slots)
        self.analyzed.update(other.analyzed)
        self.definitions.extend(other.definitions)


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
        self.analyzed.update(other.analyzed)
        self.definitions.extend(other.definitions)


def type_record(n: int, details: Mapping[str, Any] | None = None) -> ProvenanceRecord:
    """The record of a ``type`` Constraint over ``n`` Observations: the Baseline_Rule's, with what a component notes on it."""
    return ProvenanceRecord(baseline_technique("type"), Support(n, n), laplace(n, n), details=details or {})


def typed(kind: JType) -> dict[str, Any]:
    """The keywords a node of one structured type starts from."""
    return {"type": type_names([kind])}
