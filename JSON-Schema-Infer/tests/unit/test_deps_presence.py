"""Field presence and the ``required`` Baseline_Rule (task 23.1)."""

from __future__ import annotations

from typing import Any

import numpy as np

from jsinfer.core.observations import build_store
from jsinfer.core.provenance import Support, laplace
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.deps.presence import emit_required, presence
from jsinfer.structure.nodes import Built


def view(documents: list[Any], flags: FlagSet | None = None) -> View:
    return root_view(build_store(documents, 3), flags or FlagSet())


def emitted(variant: View) -> Built:
    built = Built(SchemaNode(kw={"type": ["object"]}))
    emit_required(built, built.node, presence(variant))
    return built


def test_a_field_that_holds_null_in_every_object_is_required() -> None:
    held = presence(view([{"b": None, "a": 1}, {"b": None}, {"b": None, "a": None}]))
    assert held.fields == ("a", "b") and held.counts == (2, 3) and held.n == 3
    assert held.required == ("b",) and held.optional == ("a",)
    assert held.count("a") == 2 and held.count("nowhere") == 0
    assert np.unpackbits(held.bits, axis=1)[:, :3].tolist() == [[1, 0, 1], [1, 1, 1]]


def test_a_field_missing_once_is_optional() -> None:
    held = presence(view([{"a": 1, "b": 1}] * 9 + [{"a": 1}]))
    assert held.required == ("a",) and held.optional == ("b",)


def test_only_the_non_flagged_objects_of_the_variant_count() -> None:
    flags = FlagSet()
    flags.flag_document(2)
    held = presence(view([{"a": 1}, {"a": 2, "b": 1}, {"z": 0}, 5, [1]], flags))
    assert held.fields == ("a", "b") and held.n == 2 and held.required == ("a",)


def test_two_variants_have_their_own_required_lists_and_baseline_records() -> None:
    objects = view([{"k": 1, "é": 1, "a": 1}, {"k": 1, "é": 2, "a": 1}, {"k": 2, "z": 1}, {"k": 2}, {"k": 3}])
    first, second = objects.subset(np.array([1, 1, 0, 0, 0], dtype=bool)), objects.subset(np.array([0, 0, 1, 1, 1], dtype=bool))
    one, two = emitted(first), emitted(second)
    assert one.node.kw["required"] == ["a", "k", "é"] and two.node.kw["required"] == ["k"]
    for built, n in ((one, 2), (two, 3)):
        assert [constraint.item for constraint in built.records] == built.node.kw["required"]
        for record in built.records.values():
            assert (record.technique, record.support, record.confidence) == ("baseline:required", Support(n, n), laplace(n, n))
            assert record.fallback is None and record.resolution is None and record.cutoff is None
    assert ConstraintId(two.node.nid, "required", "k") in two.records


def test_no_required_field_gives_an_empty_list_and_no_record() -> None:
    for documents in ([{"a": 1}, {"b": 1}], [{}, {}], [1, 2]):
        built = emitted(view(documents))
        assert built.node.kw["required"] == [] and built.records == {}
