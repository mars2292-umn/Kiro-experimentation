"""Property 18: Required means always present (Requirements 6.1, 9.1, 9.2, 9.7).

Object sets with planted Variants are partitioned by the planted family, and
each part is taken as one Variant. ``required`` must equal the set of fields
every object of the Variant holds, computed here from the objects themselves;
a field that holds ``null`` is present. That set is the Variant's
Base_Fields: ``base_fields`` of the Field_Group component returns it, and
every field of ``family_base_fields`` is under ``required`` in the node of
every Variant of the family.
"""

from __future__ import annotations

from typing import Any

import numpy as np
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.observations import build_store
from jsinfer.core.provenance import Support, laplace
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import FlagSet, root_view
from jsinfer.deps.presence import emit_required, presence
from jsinfer.structure.field_groups import base_fields, family_base_fields
from jsinfer.structure.nodes import Built
from tests.strategies import implication_objects, variant_collections


# Feature: json-schema-inference, Property 18: Required means always present
@given(variant_collections() | implication_objects().map(lambda objects: (objects, [0] * len(objects))), st.data())
def test_required_means_always_present(case: tuple[list[dict[str, Any]], list[int]], data: st.DataObject) -> None:
    objects, planted = case
    flags = FlagSet()
    flagged = sorted(data.draw(st.sets(st.integers(0, len(objects) - 1), max_size=2), label="flagged"))
    for doc in flagged:
        flags.flag_document(doc)
    view = root_view(build_store(objects, 3), flags)
    rows = view.parts[0].rows.tolist() if view.parts else []
    variants, nodes = [], []
    for index in sorted({planted[row] for row in rows}):
        held = [objects[row] for row in rows if planted[row] == index]
        variant = view.subset(np.array([planted[row] == index for row in rows], dtype=bool))
        fields = presence(variant, index)
        always = sorted(set.intersection(*(set(value) for value in held)))
        seen = sorted({key for value in held for key in value})
        # Every field is exactly one of required or optional.
        assert list(fields.required) == always and list(fields.fields) == seen
        assert sorted([*fields.required, *fields.optional]) == seen
        assert fields.counts == tuple(sum(1 for value in held if key in value) for key in seen) and fields.n == len(held)
        built = Built(SchemaNode(kw={"type": ["object"]}))
        emit_required(built, built.node, fields)
        assert built.node.kw["required"] == always
        # The Base_Fields of the Variant are exactly its required fields (6.1, 6.5).
        assert base_fields(variant) == frozenset(always) == frozenset(built.node.kw["required"])
        variants.append(variant)
        nodes.append((built.node, held))
        assert sorted(constraint.item for constraint in built.records) == always
        for record in built.records.values():
            assert record.technique == "baseline:required" and record.resolution is None and record.fallback is None
            assert record.support == Support(len(held), len(held)) and record.confidence == laplace(len(held), len(held))
    # The Base_Fields of the family: held by every object of every Variant, and required in every branch.
    if variants:
        family = family_base_fields(variants)
        assert family == frozenset.intersection(*(frozenset(node.kw["required"]) for node, _ in nodes))
        assert family == frozenset(set.intersection(*(set(value) for _, held in nodes for value in held)))
        assert all(family <= set(node.kw["required"]) for node, _ in nodes)
