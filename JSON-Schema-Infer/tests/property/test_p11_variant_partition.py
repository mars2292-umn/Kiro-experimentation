"""Property 11: Variant partition invariant (Requirements 5.1, 5.2, 5.9).

Object sets with two or more Object_Signatures are generated from planted
Variants. Each grouping Technique runs on its own and all four run
together, with hand-set Learned_Thresholds drawn per example and sample
sizes small enough that DBSCAN and HDBSCAN often cluster a sample.

For every grouping offered, the candidate Variants partition the
non-flagged objects, objects with equal signatures (computed here from the
documents) share a candidate Variant, and the count lies between 1 and the
number of signatures. The same holds for the Variants that remain after a
grouping is selected and Merge-or-Split is resolved. No object is flagged:
clustering noise is assigned, never set aside.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.variants import GROUPING_TECHNIQUES, find_variants, object_signatures, variant_groupings
from tests.conftest import write_bundle
from tests.strategies import MDL_OFF, variant_collections

THRESHOLDS = st.fixed_dictionaries({
    "lsh.keyset_jaccard": st.sampled_from([0.0, 0.25, 0.5, 0.8, 1.0]),
    "dbscan.eps": st.sampled_from([0.05, 0.3, 0.6, 1.0]),
    "dbscan.min_samples": st.integers(1, 6),
    "hdbscan.min_cluster_size": st.integers(2, 5),
})  # fmt: skip
SETTINGS = st.fixed_dictionaries({
    "sample.dbscan": st.integers(1, 6), "sample.hdbscan": st.integers(1, 6), "variants.max_components": st.integers(1, 4),
    "minhash.perm": st.sampled_from([16, 64]), "lsh.bands": st.sampled_from([1, 4, 16]), "seed": st.integers(0, 3),
    "techniques.decide.mdl": st.booleans(),
})  # fmt: skip


class WithThresholds:
    """A Model_Bundle whose Learned_Thresholds are the given values. Everything else is the bundle's."""

    def __init__(self, bundle: ModelBundle, values: dict[str, Any]) -> None:
        self._bundle, self._values = bundle, values

    def threshold(self, name: str) -> Any:
        return self._values[name] if name in self._values else self._bundle.threshold(name)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._bundle, name)


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p11")) / "bundle"))


def signature_of(value: dict[str, Any]) -> tuple[tuple[str, str], ...]:
    """The reference Object_Signature: the keys with the JSON type under each, integers counted as numbers."""

    def kind(member: Any) -> str:
        if member is None:
            return "null"
        if isinstance(member, bool):
            return "boolean"
        if isinstance(member, int | float):
            return "number"
        return {str: "string", list: "array", dict: "object"}[type(member)]

    return tuple(sorted((key, kind(member)) for key, member in value.items()))


def check_partition(parts: list[list[int]], objects: list[dict[str, Any]], n_signatures: int) -> None:
    """``parts`` holds the object indices of each Variant."""
    assert 1 <= len(parts) <= n_signatures and all(parts)
    assert sorted(index for part in parts for index in part) == list(range(len(objects)))  # each object in exactly one
    home = {}
    for at, part in enumerate(parts):
        for index in part:
            assert home.setdefault(signature_of(objects[index]), at) == at  # equal signatures share a Variant


# Feature: json-schema-inference, Property 11: Variant partition invariant
@given(variant_collections(), THRESHOLDS, SETTINGS, st.sampled_from([None, *GROUPING_TECHNIQUES]))
def test_variant_partition_invariant(
    bundle: ModelBundle, case: tuple[list[dict[str, Any]], list[int]], thresholds: dict[str, Any], settings: dict[str, Any], alone: str | None
) -> None:  # fmt: skip
    objects, _ = case
    reference = sorted({signature_of(value) for value in objects})
    assume(len(reference) >= 2)  # noqa: PLR2004
    if settings["minhash.perm"] % settings["lsh.bands"]:
        settings = {**settings, "lsh.bands": 1}
    switched = {f"techniques.{technique}": False for technique in GROUPING_TECHNIQUES if alone is not None and technique != alone}
    flags = FlagSet()
    ctx = make_context(RunConfiguration.resolve({**({} if settings["techniques.decide.mdl"] else MDL_OFF), **settings, **switched}), WithThresholds(bundle, thresholds))  # type: ignore[arg-type]
    view = root_view(build_store(objects, 3), flags)

    signatures = object_signatures(view)
    assert list(signatures.entries) == reference
    assert [reference[index] for index in signatures.of_object.tolist()] == [signature_of(value) for value in objects]
    assert list(signatures.counts) == [sum(1 for value in objects if signature_of(value) == entry) for entry in reference]

    groupings = variant_groupings(view, ctx)
    assert [grouping.technique for grouping in groupings] == [technique for technique in GROUPING_TECHNIQUES if alone in (None, technique)]
    for grouping in groupings:
        assert len(grouping.labels) == len(reference)
        parts = [[index for index, at in enumerate(signatures.of_object.tolist()) if at in group] for group in grouping.groups()]
        check_partition(parts, objects, len(reference))
        assert grouping.cutoff is not None
        if grouping.sample is not None:
            assert grouping.sample.total == len(reference) and grouping.sample.sampled == settings[ctx.registry.get(grouping.technique).sample_param]

    outcome = find_variants(view, ctx)
    # The documents are the objects, so a row of a Variant's view is the index of its object.
    check_partition([variant.parts[0].rows.tolist() for variant in outcome.views], objects, len(reference))
    assert outcome.grouping is not None and outcome.grouping.technique == outcome.selection.outcome
    assert len(outcome.views) in (1, outcome.grouping.n_groups)  # all merged, or all kept
    assert flags.items() == [] and len(flags.documents()) == 0 and ctx.report.build()["outliers"] == {"items": []}
