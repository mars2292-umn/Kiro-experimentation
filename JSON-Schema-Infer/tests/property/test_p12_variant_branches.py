"""Property 12: Variant branch emission (Requirements 5.4, 5.5, 5.6).

Object sets with planted Variants are run through the grouping Techniques,
the selection of a grouping, Merge-or-Split, and node construction. A stub
Merge-or-Split Decision_Model forces each outcome in turn, and a stub
Closed-or-Open-Record Decision_Model sometimes closes the Record.

With two or more Variants there is exactly one branch per Variant, each
declaring exactly the fields its own objects hold, each closed inside when
the Record is closed. A merged Variant has the union of the fields, and each
field's child is inferred from every value of the field, so it accepts every
type observed for it.

``oneOf``: until the Kernel's disjointness check decides it (task 51), the
clause is checked in the form "no ``oneOf`` is emitted and every branch set
is under ``anyOf``". ``required``: each Variant's node is given its list by
the Baseline_Rule, as the walk does, and the list is exactly the fields
every object of that Variant holds.
"""

from __future__ import annotations

import dataclasses
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaModel, node_to_document, walk
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.deps.presence import emit_required, presence
from jsinfer.learn.bundle import ModelBundle
from jsinfer.pipeline.naive_merge import naive_merge, naive_node
from jsinfer.structure.record_map import closed_or_open, record_or_map
from jsinfer.structure.variants import find_variants, variant_nodes
from tests.conftest import write_bundle
from tests.pipeline_runs import PATH_BY_PATH
from tests.strategies import variant_collections

EVERY_TECHNIQUE = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
PROBABILITIES = st.sampled_from([None, (0.9, 0.1), (0.2, 0.8)])  # no model in effect, the first class, the second class
THRESHOLDS = {"lsh.keyset_jaccard": 0.5, "dbscan.eps": 0.4, "dbscan.min_samples": 2, "hdbscan.min_cluster_size": 2}


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    directory = Path(tmp_path_factory.mktemp("p12")) / "bundle"
    return ModelBundle.open(write_bundle(directory, thresholds={name: {"value": value} for name, value in THRESHOLDS.items()}))


class Model:
    def __init__(self, probabilities: tuple[float, float]) -> None:
        self.probabilities = probabilities

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


# Feature: json-schema-inference, Property 12: Variant branch emission
@given(variant_collections(), PROBABILITIES, PROBABILITIES, st.booleans(), st.sampled_from([(), ("variants.minhash_lsh",), ("variants.bernoulli_mixture", "variants.dbscan")]))
def test_variant_branch_emission(
    bundle: ModelBundle, case: tuple[list[dict[str, Any]], list[int]], merge_model: tuple[float, float] | None,
    close_model: tuple[float, float] | None, mdl: bool, without: tuple[str, ...],
) -> None:  # fmt: skip
    objects, _ = case
    off = [technique for technique, held in (("decide.dm_merge_split", merge_model), ("decide.dm_closed_record", close_model)) if held is None]
    off += ["decide.dm_record_map", *without] + ([] if mdl else ["decide.mdl", "structure.hybrid_record_map"])
    models = {f"dm.{kind}.synthetic": Model(held) for kind, held in (("merge_or_split", merge_model), ("closed_or_open_record", close_model)) if held}
    with mock.patch.object(registry, "TECHNIQUES", EVERY_TECHNIQUE):
        ctx = make_context(RunConfiguration.resolve({**PATH_BY_PATH, **{f"techniques.{technique}": False for technique in off}}), bundle, models=models)
        view = root_view(build_store(objects, 3), FlagSet())
        record = record_or_map(view, ctx)
        if not record.is_record:
            return  # a Map has one value schema and no Variant branches
        closed = closed_or_open(view, record, ctx)
        variants = find_variants(view, ctx)
        built = variant_nodes(view, record, variants)
        nodes = built.node.kw["anyOf"] if "anyOf" in built.node.kw else [built.node]
        for index, (variant_node, variant) in enumerate(zip(nodes, variants.views, strict=True)):
            emit_required(built, variant_node, presence(variant, index))

    # The documents are the objects, so a row of a Variant's view is the index of its object.
    members = [[objects[row] for row in variant.parts[0].rows.tolist()] for variant in variants.views]
    node = built.node
    for slot in built.slots:
        slot.fill(naive_node(slot.view))
    document = node_to_document(node)
    assert all("oneOf" not in held.kw for _, held in walk(node))
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in objects)

    if variants.decision is not None and merge_model is not None:
        assert variants.merged == (merge_model[0] > merge_model[1])
    if len(members) >= 2:  # noqa: PLR2004
        # Exactly one branch per Variant, under `anyOf`, each with the fields of its own objects only.
        assert list(node.kw) == ["anyOf"] and len(node.kw["anyOf"]) == len(members) == variants.grouping.n_groups
        for index, (branch, held) in enumerate(zip(node.kw["anyOf"], members, strict=True)):
            fields = {key for value in held for key in value}
            assert set(branch.kw["properties"]) == fields and branch.kw["type"] == ["object"]
            assert branch.kw["required"] == sorted(set.intersection(*(set(value) for value in held)))
            # A closed Record is closed inside each branch.
            assert ("additionalProperties" in branch.kw) == closed and (not closed or branch.kw["additionalProperties"].boolean is False)
            one = ctx.validator.compile(node_to_document(branch))
            assert all(ctx.validator.is_valid(one, value) for value in held)
            record_of = next(held for constraint, held in built.records.items() if constraint.nid == node.nid and constraint.item == index)
            assert record_of.details == {"variant": index} and record_of.support.consistent == len(held) and record_of.support.total == len(objects)
            inside = [held for constraint, held in built.records.items() if constraint.nid == branch.nid]
            assert len(inside) == len(branch.kw) - 1 + len(branch.kw["required"]) and all(held.support.total == len(members[index]) for held in inside)
    else:
        # One Variant, merged or never split: the union of the fields, and every type observed for each field.
        assert "anyOf" not in node.kw and sorted(node.kw["properties"]) == sorted({key for value in objects for key in value})
        assert node.kw["required"] == sorted(set.intersection(*(set(value) for value in objects)))
        for key, child in node.kw["properties"].items():
            assert SchemaModel(child) == naive_merge([value[key] for value in objects if key in value])
        assert ("additionalProperties" in node.kw) == closed
        if variants.merged:
            held = next(held for constraint, held in built.records.items() if constraint.keyword == "properties")
            assert held.details["merge_or_split"] == "merged" and held.details["candidate_variants"] == variants.grouping.n_groups >= 2  # noqa: PLR2004
