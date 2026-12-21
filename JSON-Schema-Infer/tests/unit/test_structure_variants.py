"""Object_Signatures, the grouping Techniques, Merge-or-Split, and the Variant nodes (tasks 22.4 to 22.11)."""

from __future__ import annotations

import itertools
import math
import random
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config import registry
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import Cutoff, FallbackInfo, Support
from jsinfer.core.sampling import SampleInfo
from jsinfer.core.schema_model import ConstraintId, node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.features import feature_spec
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.structure import variants
from jsinfer.structure.record_map import closed_or_open, record_or_map
from jsinfer.structure.variants import (
    BERNOULLI_MIXTURE,
    DBSCAN_TECHNIQUE,
    HDBSCAN_TECHNIQUE,
    MINHASH_LSH,
    Grouping,
    GroupingLengths,
    assign_noise,
    canonical_labels,
    components,
    find_variants,
    fit_mixture,
    greedy_merges,
    jaccard_distances,
    judge_merge_or_split,
    lsh_groups,
    lsh_pairs,
    merge_or_split,
    mixture_bic,
    object_signatures,
    presence_matrix,
    select_grouping,
    spanning_links,
    split_candidate,
    variant_groupings,
    variant_nodes,
)
from tests.conftest import write_bundle

GROUPING = (MINHASH_LSH, DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE, BERNOULLI_MIXTURE)
THRESHOLDS = {"lsh.keyset_jaccard": 0.3, "dbscan.eps": 0.3, "dbscan.min_samples": 4, "hdbscan.min_cluster_size": 2}
DM = "dm.merge_or_split.synthetic"
_numbers = itertools.count()


def family(keys: str, n: int) -> list[Any]:
    return [{key: i for key in keys} for i in range(n)]


A: list[Any] = family("abcd", 6) + family("abc", 5) + family("abce", 4)
B: list[Any] = family("xyz", 6) + family("xyzw", 5)


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def off(*ids: str, **settings: Any) -> RunConfiguration:
    return RunConfiguration.resolve({**{f"techniques.{id}": False for id in ids}, **{name.replace("__", "."): value for name, value in settings.items()}})


def only(*kept: str) -> tuple[str, ...]:
    return tuple(technique for technique in GROUPING if technique not in kept)


@pytest.fixture
def bundle_of(tmp_path: Path):  # noqa: ANN201
    def build(thresholds: dict[str, Any] | None = None) -> ModelBundle:
        held = THRESHOLDS if thresholds is None else thresholds
        return ModelBundle.open(write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds={name: {"value": value} for name, value in held.items()}))

    return build


def dimension(kind: str) -> int:
    return feature_spec()["entries"][kind]["dimension"]


class Model:
    def __init__(self, first: float, second: float) -> None:
        self.probabilities, self.asked = (first, second), []

    def predict_proba(self, features: Any) -> np.ndarray:
        self.asked.append(features)
        return np.array([self.probabilities])


def entry_of(ctx: Any, kind: str) -> dict[str, Any]:
    (entry,) = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]
    return entry


# --- 22.4 signatures and the grouping interface --------------------------------------------------


def test_signatures_that_differ_only_in_a_values_type() -> None:
    found = object_signatures(view([{"a": 1}, {"a": "x"}, {"a": 2.5}, {"a": 10**30}, {"a": None}, 7, [{"a": True}]]))
    assert found.entries == ((("a", "null"),), (("a", "number"),), (("a", "string"),))  # integers count as numbers
    assert found.counts == (1, 3, 1) and found.of_object.tolist() == [1, 2, 1, 1, 0] and len(found.objects) == 5
    assert found.keys(1) == frozenset({"a"}) and found.rows([0, 2]).tolist() == [False, True, False, False, True]


def test_signatures_are_in_canonical_order_whatever_the_document_order() -> None:
    documents = [{"b": 1, "a": "s"}, {}, {"a": "s", "b": 2}, {"a": [1]}, {"z": {}}, {"a": {"k": 1}}, {}]
    first = object_signatures(view(documents))
    assert first.entries == ((), (("a", "array"),), (("a", "object"),), (("a", "string"), ("b", "number")), (("z", "object"),))
    assert first.counts == (2, 1, 1, 2, 1)
    shuffled = list(documents)
    random.Random(4).shuffle(shuffled)
    second = object_signatures(view(shuffled))
    assert (second.entries, second.counts) == (first.entries, first.counts)


def test_a_grouping_assigns_every_signature_to_one_variant() -> None:
    held = Grouping(DBSCAN_TECHNIQUE, (0, 1, 0, 2))
    assert held.n_groups == 3 and held.groups() == [(0, 2), (1,), (3,)]
    assert canonical_labels([5, 5, 2, 5, -1]) == (0, 0, 1, 0, 2)
    with pytest.raises(ValueError, match="smallest signature"):
        Grouping(None, (1, 0))


def test_one_signature_offers_no_grouping_and_resolves_nothing(make_ctx) -> None:
    ctx, rows = make_ctx(), view(family("ab", 5))
    assert variant_groupings(rows, ctx) == []
    outcome = find_variants(rows, ctx)
    assert len(outcome.views) == 1 and len(outcome.views[0]) == 5 and outcome.grouping is None and outcome.candidates == 1
    assert outcome.selection is None and outcome.decision is None and ctx.report.build()["decisions"] == []


def test_groupings_come_in_registry_priority_order(make_ctx, bundle_of) -> None:
    ctx = make_ctx(bundle=bundle_of())
    assert [grouping.technique for grouping in variant_groupings(view(A + B), ctx)] == list(GROUPING)
    assert registry.decision_point("variant_grouping").serving == GROUPING
    ctx = make_ctx(off(DBSCAN_TECHNIQUE, MINHASH_LSH), bundle=bundle_of())
    assert [grouping.technique for grouping in variant_groupings(view(A + B), ctx)] == [HDBSCAN_TECHNIQUE, BERNOULLI_MIXTURE]


def test_with_every_grouping_technique_off_all_objects_are_one_variant(make_ctx) -> None:
    ctx, rows = make_ctx(off(*GROUPING)), view(A + B)
    assert variant_groupings(rows, ctx) == []
    outcome = find_variants(rows, ctx)
    assert len(outcome.views) == 1 and len(outcome.views[0]) == 26 and outcome.grouping == Grouping(None, (0, 0, 0, 0, 0))
    assert outcome.decision is None and not outcome.merged
    entry = entry_of(ctx, "variant_grouping")
    assert (entry["method"], entry["selected"]) == ("fallback", "one_variant")
    assert entry["details"]["fallback"] == {"technique": MINHASH_LSH, "reason": "disabled"} and entry["details"]["signatures"] == 5


def test_the_fast_description_length_of_a_grouping_is_the_scorers(make_ctx) -> None:
    ctx = make_ctx()
    signatures = object_signatures(view(A + B + [{}, {"a": "text", "x": [1]}]))
    lengths = GroupingLengths(signatures, ctx.scorer)
    for labels in ((0,) * 7, (0, 1, 2, 3, 4, 5, 6), (0, 0, 0, 0, 1, 1, 1), (0, 1, 1, 0, 2, 2, 1)):
        node, score = split_candidate(signatures, labels, ctx.scorer)
        assert math.isclose(lengths.total(labels), score.total, rel_tol=1e-12)
        assert ("anyOf" in node.kw) == (len(set(labels)) > 1)
    assert lengths.total((3, 3, 9, 9, 9, 9, 9)) == lengths.total((0, 0, 1, 1, 1, 1, 1))  # any numbering


# --- 22.5 MinHash and LSH ------------------------------------------------------------------------


def test_two_key_set_families_under_a_strict_and_a_loose_threshold(make_ctx, bundle_of) -> None:
    rows = view(A + B)
    found = {}
    for threshold in (1.0, 0.3):
        ctx = make_ctx(off(*only(MINHASH_LSH)), bundle=bundle_of({"lsh.keyset_jaccard": threshold}))
        (grouping,) = variant_groupings(rows, ctx)
        found[threshold] = grouping
        assert grouping.technique == MINHASH_LSH and grouping.cutoff == Cutoff("lsh.keyset_jaccard", value=threshold)
        assert grouping.details["permutations"] == 128 and grouping.details["bands"] == 32
        assert ctx.report.build()["thresholds"] == [{"name": "lsh.keyset_jaccard", "value": threshold, "bundle": "test-bundle"}]
        assert [entry["name"] for entry in ctx.report.build()["resources"]] == ["lsh.bands", "minhash.perm"]
    # Strict: no pair of different key sets is linked, so every signature starts alone; the merges then join each family.
    assert found[1.0].details["linked_pairs"] == 0 and found[1.0].details["initial_groups"] == 5 and found[1.0].details["merges"] == 3
    # Loose: the pairs inside a family are linked from the start.
    assert found[0.3].details["initial_groups"] == 2 and found[0.3].details["merges"] == 0
    assert found[1.0].labels == found[0.3].labels == (0, 0, 0, 1, 1)


def test_the_sketches_are_seeded_and_estimate_the_jaccard_similarity() -> None:
    key_sets = [frozenset("abcd"), frozenset("abce"), frozenset("wxyz"), frozenset("abcd")]
    pairs = lsh_pairs(key_sets, 256, 64, seed=7)
    assert pairs == lsh_pairs(key_sets, 256, 64, seed=7)
    by_pair = {(a, b): estimate for a, b, estimate in pairs}
    assert by_pair[(0, 3)] == 1.0 and abs(by_pair[(0, 1)] - 3 / 5) < 0.15 and (0, 2) not in by_pair
    assert lsh_groups(key_sets, 0.4, 256, 64, seed=7) == (0, 0, 1, 0)
    assert lsh_groups(key_sets, 0.9, 256, 64, seed=7) == (0, 1, 2, 0)
    with pytest.raises(ValueError, match="do not divide"):
        lsh_pairs(key_sets, 128, 5, seed=7)


def test_with_one_band_the_candidates_are_the_equal_sketches(make_ctx, bundle_of) -> None:
    documents = [{"a": 1, "b": 1}, {"a": "s", "b": 1}, {"a": 1, "b": 1, "c": 1}] * 4
    signatures = object_signatures(view(documents))
    key_sets = [signatures.keys(index) for index in range(len(signatures))]
    assert key_sets == [frozenset("ab"), frozenset("abc"), frozenset("ab")]
    assert lsh_pairs(key_sets, 16, 1, seed=3) == [(0, 2, 1.0)]  # the two signatures with one key set, and no other pair
    ctx = make_ctx(off(*only(MINHASH_LSH), minhash__perm=16, lsh__bands=1), bundle=bundle_of({"lsh.keyset_jaccard": 0.0}))
    (grouping,) = variant_groupings(view(documents), ctx)
    assert grouping.labels == (0, 1, 0) and grouping.details["retrieved_pairs"] == 1  # groups that LSH never links stay separate


def test_components_and_the_spanning_forest() -> None:
    assert components(5, []) == (0, 1, 2, 3, 4) and components(5, [(3, 4), (0, 2)]) == (0, 1, 0, 2, 2)
    pairs = [(0, 1, 0.5), (1, 2, 0.9), (0, 2, 0.5), (3, 4, 0.2)]
    assert spanning_links(5, pairs) == [(1, 2, 0.9), (0, 1, 0.5), (3, 4, 0.2)]  # strongest first; the tie goes to the pair (0, 1)


def test_a_greedy_merge_that_lowers_the_description_length_and_one_that_does_not(make_ctx) -> None:
    ctx = make_ctx()
    signatures = object_signatures(view(family("ab", 20) + family("abc", 20) + family("vwxyz", 30)))
    lengths = GroupingLengths(signatures, ctx.scorer)
    apart, near_merged, all_merged = lengths.total((0, 1, 2)), lengths.total((0, 0, 1)), lengths.total((0, 0, 0))
    assert near_merged < apart < all_merged
    labels, merges = greedy_merges((0, 1, 2), [(0, 1, 0.6), (1, 2, 0.1)], lengths)
    assert (labels, merges) == ((0, 0, 1), 1)
    assert greedy_merges((0, 1, 2), [(1, 2, 0.1)], lengths) == ((0, 1, 2), 0)  # this merge alone would cost bits
    assert greedy_merges((0, 1, 2), [], lengths) == ((0, 1, 2), 0)


def test_a_bundle_without_the_threshold_offers_no_lsh_grouping(make_ctx, bundle_of) -> None:
    ctx = make_ctx(off(*only(MINHASH_LSH)), bundle=bundle_of({}))
    rows = view(A + B)
    assert variant_groupings(rows, ctx) == []
    outcome = find_variants(rows, ctx)
    assert len(outcome.views) == 1
    assert entry_of(ctx, "variant_grouping")["details"]["fallback"] == {"technique": MINHASH_LSH, "reason": "missing-threshold"}
    assert ctx.report.build()["substitutions"] == [
        {"name": "lsh.keyset_jaccard", "technique": MINHASH_LSH, "kind": "variant_grouping", "reason": "missing", "fallback": "one Variant"}
    ]
    out_of_range = make_ctx(off(*only(MINHASH_LSH)), bundle=bundle_of({"lsh.keyset_jaccard": 1.5}))
    assert variant_groupings(rows, out_of_range) == [] and out_of_range.report.build()["substitutions"][0]["reason"] == "invalid"


# --- 22.7 DBSCAN and HDBSCAN ---------------------------------------------------------------------

NOISY: list[Any] = family("abcd", 6) + family("abc", 5) + family("xyz", 6) + family("xyzw", 5) + family("abq", 1) + family("mnopqr", 1)


def test_the_jaccard_distance_reads_a_signature_as_key_type_entries() -> None:
    signatures = object_signatures(view([{"a": 1, "b": 1}, {"a": "s", "b": 1}, {"a": 1, "b": 1, "c": 1}, {}]))
    assert signatures.entries[0] == () and signatures.entries[1] == (("a", "number"), ("b", "number"))
    distances = jaccard_distances(signatures)
    assert distances.shape == (4, 4) and np.allclose(distances, distances.T) and not distances.diagonal().any()
    assert distances[1, 2] == 1 - 2 / 3 and distances[1, 3] == 1 - 1 / 3 and distances[0, 1] == 1.0  # same keys, another type


def test_dbscan_counts_objects_and_noise_joins_the_cheapest_variant(make_ctx, bundle_of) -> None:
    ctx = make_ctx(off(*only(DBSCAN_TECHNIQUE)), bundle=bundle_of())
    rows = view(NOISY)
    (grouping,) = variant_groupings(rows, ctx)
    signatures = object_signatures(rows)
    assert signatures.counts == (5, 6, 1, 1, 5, 6)
    # The two single objects are noise under a neighbor count of 4 objects; each joins a clustered Variant.
    assert grouping.details == {"dbscan.min_samples": 4, "clusters": 2, "noise_signatures": 2}
    assert grouping.labels == (0, 0, 0, 0, 1, 1) and grouping.cutoff == Cutoff("dbscan.eps", value=0.3) and grouping.sample is None
    assert sorted(entry["name"] for entry in ctx.report.build()["thresholds"]) == ["dbscan.eps", "dbscan.min_samples"]
    assert ctx.report.build()["outliers"] == {"items": []}  # noise objects never become Flagged_Items
    alone = make_ctx(off(*only(DBSCAN_TECHNIQUE)), bundle=bundle_of({"dbscan.eps": 0.3, "dbscan.min_samples": 100}))
    assert variant_groupings(rows, alone)[0].details["clusters"] == 0  # every signature is noise, and each is placed


def test_a_noise_signature_joins_a_group_or_forms_a_new_one(make_ctx) -> None:
    ctx = make_ctx()
    signatures = object_signatures(view(family("abc", 10) + family("abcd", 10) + family("abq", 1) + family("vwxyz", 30)))
    assert [len(entry) for entry in signatures.entries] == [3, 4, 3, 5]
    lengths = GroupingLengths(signatures, ctx.scorer)
    # One object with a near signature joins the group the clustering formed.
    assert assign_noise([0, 0, -1, 1], lengths) == (0, 0, 0, 1)
    # Thirty objects with other keys are cheaper as a Variant of their own.
    assert assign_noise([0, 0, 0, -1], lengths) == (0, 0, 0, 1)
    assert lengths.total((0, 0, 0, 1)) < lengths.total((0, 0, 0, 0))
    # With no group formed, every signature is its own.
    assert assign_noise([-1, -1, -1, -1], lengths) == (0, 1, 2, 3)


def test_hdbscan_counts_signatures(make_ctx, bundle_of) -> None:
    ctx = make_ctx(off(*only(HDBSCAN_TECHNIQUE)), bundle=bundle_of())
    (grouping,) = variant_groupings(view(NOISY), ctx)
    assert grouping.technique == HDBSCAN_TECHNIQUE and grouping.cutoff == Cutoff("hdbscan.min_cluster_size", value=2)
    assert grouping.labels == (0, 0, 0, 0, 1, 1) and grouping.details["clusters"] == 2
    few = make_ctx(off(*only(HDBSCAN_TECHNIQUE)), bundle=bundle_of({"hdbscan.min_cluster_size": 50}))
    (grouping,) = variant_groupings(view(NOISY), few)
    assert grouping.details == {"clusters": 0, "noise_signatures": 6} and grouping.n_groups == 6


def test_more_signatures_than_the_sample_size_are_clustered_from_a_sample(make_ctx, bundle_of) -> None:
    config = off(*only(DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE), sample__dbscan=3, sample__hdbscan=4)
    ctx = make_ctx(config, bundle=bundle_of())
    rows = view(NOISY)
    dbscan, hdbscan = variant_groupings(rows, ctx)
    assert dbscan.sample == SampleInfo(3, 6) and hdbscan.sample == SampleInfo(4, 6)
    assert dbscan.details["sampled_signatures"] == 3 and dbscan.details["signatures"] == 6
    assert len(dbscan.labels) == len(hdbscan.labels) == 6  # the unsampled signatures are assigned too
    again = variant_groupings(rows, make_ctx(config, bundle=bundle_of()))
    assert [grouping.labels for grouping in again] == [dbscan.labels, hdbscan.labels]  # the sample is the seed's
    assert {entry["name"] for entry in ctx.report.build()["resources"]} == {"sample.dbscan", "sample.hdbscan"}


def test_a_clustering_technique_without_a_threshold_offers_no_grouping(make_ctx, bundle_of) -> None:
    ctx = make_ctx(off(MINHASH_LSH, BERNOULLI_MIXTURE), bundle=bundle_of({"dbscan.eps": 0.3, "hdbscan.min_cluster_size": 1}))
    assert variant_groupings(view(NOISY), ctx) == []
    reasons = {(entry["name"], entry["reason"]) for entry in ctx.report.build()["substitutions"]}
    assert reasons == {("dbscan.min_samples", "missing"), ("hdbscan.min_cluster_size", "invalid")}


# --- 22.8 the Bernoulli mixture ------------------------------------------------------------------


def test_two_well_separated_families_give_two_components(make_ctx) -> None:
    ctx = make_ctx(off(*only(BERNOULLI_MIXTURE)))
    (grouping,) = variant_groupings(view(A + B), ctx)
    assert grouping.technique == BERNOULLI_MIXTURE and grouping.labels == (0, 0, 0, 1, 1)
    assert grouping.details == {"components": 2, "max_components": 5}
    assert grouping.cutoff.source == "BIC" and grouping.cutoff.value is None and sorted(grouping.cutoff.scores) == ["k=1", "k=2", "k=3", "k=4", "k=5"]
    assert min(grouping.cutoff.scores, key=grouping.cutoff.scores.get) == "k=2"
    assert sorted(entry["name"] for entry in ctx.report.build()["resources"]) == ["variants.em_max_iter", "variants.em_tol", "variants.max_components"]
    assert ctx.report.build()["thresholds"] == []


def test_one_family_gives_one_component(make_ctx) -> None:
    ctx = make_ctx(off(*only(BERNOULLI_MIXTURE)))
    (grouping,) = variant_groupings(view(A), ctx)
    assert grouping.labels == (0, 0, 0) and grouping.details["components"] == 1


def test_the_component_count_is_capped(make_ctx) -> None:
    ctx = make_ctx(off(*only(BERNOULLI_MIXTURE), variants__max_components=1))
    (grouping,) = variant_groupings(view(A + B), ctx)
    assert grouping.labels == (0, 0, 0, 0, 0) and list(grouping.cutoff.scores) == ["k=1"] and grouping.details["max_components"] == 1


def test_the_mixture_does_not_depend_on_the_document_order(make_ctx) -> None:
    shuffled = A + B
    random.Random(11).shuffle(shuffled)
    found = [variant_groupings(view(documents), make_ctx(off(*only(BERNOULLI_MIXTURE))))[0] for documents in (A + B, shuffled)]
    assert found[0].labels == found[1].labels and found[0].cutoff == found[1].cutoff


def test_the_em_fit_and_its_bic() -> None:
    signatures = object_signatures(view(A + B))
    bits, weights = presence_matrix(signatures), np.asarray(signatures.counts, dtype=float)
    assert bits.shape == (5, 9) and bits[0].tolist() == [1, 1, 1, 0, 0, 0, 0, 0, 0]
    from jsinfer.core.determinism import rng

    one, likelihood_one, _ = fit_mixture(bits, weights, 1, rng(0, "test"), 100, 1e-6)
    two, likelihood_two, iterations = fit_mixture(bits, weights, 2, rng(0, "test"), 100, 1e-6)
    assert one.shape == (5, 1) and np.allclose(one, 1.0) and two.shape == (5, 2) and np.allclose(two.sum(axis=1), 1.0)
    assert likelihood_two > likelihood_one and 1 <= iterations <= 100
    assert mixture_bic(likelihood_one, 1, 9, 26) == -2 * likelihood_one + 9 * math.log(26)
    assert mixture_bic(likelihood_two, 2, 9, 26) == -2 * likelihood_two + 19 * math.log(26)
    capped = fit_mixture(bits, weights, 2, rng(0, "test"), 1, 1e-6)
    assert capped[2] == 1


# --- 22.9 selecting a grouping, and Merge-or-Split -----------------------------------------------


def test_two_disjoint_key_families_stay_split(make_ctx) -> None:
    ctx, rows = make_ctx(), view(A + B)
    outcome = find_variants(rows, ctx)
    assert [len(variant) for variant in outcome.views] == [15, 11] and not outcome.merged and outcome.candidates == 2
    assert outcome.selection.method == "mdl" and outcome.grouping.technique == BERNOULLI_MIXTURE
    assert outcome.selection.cutoff.source == "MDL comparison"
    assert (outcome.decision.method, outcome.decision.outcome) == ("mdl", "split")
    entry = entry_of(ctx, "merge_or_split")
    scores = {c["outcome"]: c["score"] for c in entry["candidates"]}
    assert scores["split"] < scores["merged"] and entry["details"]["candidate_variants"] == 2 and entry["details"]["grouping"] == BERNOULLI_MIXTURE
    # One sub-view per Variant, in the order of their smallest signature.
    assert [sorted(naive_node(variant).kw["properties"]) for variant in outcome.views] == [["a", "b", "c", "d", "e"], ["w", "x", "y", "z"]]
    assert [len(variant) for variant in merge_or_split(rows, outcome.grouping, make_ctx())] == [15, 11]


def test_near_identical_signatures_merge(make_ctx, bundle_of) -> None:
    documents = family("abc", 10) + family("abcd", 10)
    ctx = make_ctx(off(*only(HDBSCAN_TECHNIQUE)), bundle=bundle_of({"hdbscan.min_cluster_size": 5}))
    rows = view(documents)
    outcome = find_variants(rows, ctx)
    # HDBSCAN finds no cluster of five signatures, so each signature is a candidate Variant; they merge.
    assert outcome.grouping.labels == (0, 1) and outcome.merged and len(outcome.views) == 1 and len(outcome.views[0]) == 20
    assert (outcome.decision.method, outcome.decision.outcome) == ("mdl", "merged")


def test_with_mdl_off_the_first_technique_in_priority_order_selects(make_ctx, bundle_of) -> None:
    ctx = make_ctx(off("decide.mdl", "structure.hybrid_record_map", MINHASH_LSH), bundle=bundle_of({"dbscan.eps": 0.3, "dbscan.min_samples": 100, "hdbscan.min_cluster_size": 2}))
    rows = view(A + B)
    offered = variant_groupings(rows, ctx)
    assert [grouping.technique for grouping in offered] == [DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE, BERNOULLI_MIXTURE]
    grouping, decision = select_grouping(rows, offered, ctx)
    assert grouping is offered[0] and decision.method == "priority" and decision.cutoff == Cutoff("dbscan.eps", value=0.3)
    assert decision.fallback == FallbackInfo("decide.mdl", "disabled")
    entry = entry_of(ctx, "variant_grouping")
    assert [c["outcome"] for c in entry["candidates"]] == [DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE, BERNOULLI_MIXTURE]
    # Every grouping offered was scored, whatever selects.
    assert sorted(entry["details"]["groupings"]) == sorted([DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE, BERNOULLI_MIXTURE])
    assert all(held["description_length"] > 0 and held["variants"] >= 1 for held in entry["details"]["groupings"].values())
    # Merge-or-Split without its Decision_Model and without MDL: the candidate Variants stay separate (5.11).
    outcome = judge_merge_or_split(rows, grouping, ctx)
    assert len(outcome.views) == grouping.n_groups == 5 and outcome.decision.method == "fallback" and outcome.decision.outcome == "split"

    alone = make_ctx(off("decide.mdl", "structure.hybrid_record_map", MINHASH_LSH, DBSCAN_TECHNIQUE, HDBSCAN_TECHNIQUE))
    grouping, decision = select_grouping(rows, variant_groupings(rows, alone), alone)
    assert decision.method == "priority" and decision.cutoff.source == "BIC" and decision.fallback is None  # one candidate: no comparison was skipped


def test_with_every_decision_technique_off_the_candidates_stay_separate(make_ctx, all_techniques, bundle_of) -> None:
    model = Model(1.0, 0.0)  # the model would merge
    config = off("decide.dm_merge_split", "decide.mdl", "structure.hybrid_record_map")
    ctx = make_ctx(config, bundle=bundle_of(), models={DM: model})
    outcome = find_variants(view(family("abc", 10) + family("abcd", 10) + family("xy", 4)), ctx)
    assert outcome.selection.method == "priority" and outcome.grouping.technique == MINHASH_LSH
    assert outcome.decision.method == "fallback" and not outcome.merged and len(outcome.views) == outcome.grouping.n_groups >= 2
    assert outcome.decision.fallback == FallbackInfo("decide.dm_merge_split", "disabled") and not model.asked


def test_the_merge_or_split_decision_model_decides_when_it_is_in_effect(make_ctx, all_techniques, bundle_of) -> None:
    for probabilities, merged in (((0.1, 0.9), False), ((0.8, 0.2), True)):
        model = Model(*probabilities)
        ctx = make_ctx(bundle=bundle_of(), models={DM: model})
        outcome = find_variants(view(A + B), ctx)
        assert outcome.merged is merged and outcome.decision.method == "decision_model" and model.asked[0].shape == (1, dimension("merge_or_split"))
        assert len(outcome.views) == (1 if merged else 2)
        held = dict(zip(feature_spec()["entries"]["merge_or_split"]["features"], model.asked[0][0].tolist(), strict=True))
        sizes = [15 / 26, 11 / 26]  # the objects of the two groups, which have three and two signatures
        assert held["groups"] == 2 and math.isclose(held["group_entropy"], -sum(share * math.log2(share) for share in sizes))
        assert held["jaccard_max"] == 0  # no key is in both


def test_the_variant_count_is_never_read_from_the_configuration() -> None:
    from jsinfer.config import resources

    assert not [name for name in resources.RESOURCES if "variant" in name and name not in ("variants.max_components", "variants.em_max_iter", "variants.em_tol")]


# --- 22.11 the nodes -----------------------------------------------------------------------------

THREE: list[Any] = family("abcd", 12) + family("abc", 8) + family("xyz", 12) + family("xyzw", 9) + family("mnopq", 15)


def branches_of(ctx: Any, documents: list[Any], close: bool = False) -> tuple[Any, Any, Any]:
    rows = view(documents)
    record = record_or_map(rows, ctx)
    if close:
        closed_or_open(rows, record, ctx)
    outcome = find_variants(rows, ctx)
    return variant_nodes(rows, record, outcome), record, outcome


def test_three_variants_are_three_branches_each_with_its_own_fields(make_ctx) -> None:
    ctx = make_ctx()
    built, record, outcome = branches_of(ctx, THREE)
    assert record.kind == "record" and [len(variant) for variant in outcome.views] == [20, 15, 21]
    document = node_to_document(built.node)
    assert list(document) == ["anyOf"] and "oneOf" not in document
    assert [sorted(branch["properties"]) for branch in document["anyOf"]] == [["a", "b", "c", "d"], ["m", "n", "o", "p", "q"], ["w", "x", "y", "z"]]
    assert all(branch["type"] == ["object"] and "additionalProperties" not in branch for branch in document["anyOf"])
    for index, branch in enumerate(built.node.kw["anyOf"]):
        held = built.records[ConstraintId(built.node.nid, "anyOf", index)]
        assert held.technique == "decide.mdl" and held.details == {"variant": index} and held.resolution.selected == "split"
        assert held.support == Support(len(outcome.views[index]), 56)
        # Constraints inside a branch are supported by the Variant's own objects.
        inside = built.records[ConstraintId(branch.nid, "properties")]
        assert inside.support == Support(len(outcome.views[index]), len(outcome.views[index])) and inside.details == {"judgment": "record", "variant": index}
        assert built.records[ConstraintId(branch.nid, "type")].details == {"variant": index}
    assert len(built.slots) == 13 and {len(slot.view) for slot in built.slots if slot.item == "d"} == {12}
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in THREE)


def test_a_merge_of_two_candidates_has_the_union_of_fields_and_types(make_ctx, bundle_of) -> None:
    documents = [{"a": i, "b": "s", "c": True} for i in range(10)] + [{"a": i, "b": 7, "c": True, "d": None} for i in range(10)]
    ctx = make_ctx(off(*only(HDBSCAN_TECHNIQUE)), bundle=bundle_of({"hdbscan.min_cluster_size": 5}))
    built, record, outcome = branches_of(ctx, documents)
    assert outcome.merged and outcome.candidates == 2
    document = node_to_document(built.node)
    assert sorted(document["properties"]) == ["a", "b", "c", "d"] and "anyOf" not in document and "required" not in document
    by_field = {slot.item: slot.view for slot in built.slots}
    assert len(by_field["b"]) == 20 and naive_node(by_field["b"]).kw["type"] == ["integer", "string"]  # every type observed for the field
    assert len(by_field["d"]) == 10
    held = built.records[ConstraintId(built.node.nid, "properties")]
    assert held.details == {"judgment": "record", "merge_or_split": "merged", "candidate_variants": 2} and held.support == Support(20, 20)
    for slot in built.slots:
        slot.fill(naive_node(slot.view))
    compiled = ctx.validator.compile(node_to_document(built.node))
    assert all(ctx.validator.is_valid(compiled, value) for value in documents)


def test_a_closed_split_record_closes_each_branch(make_ctx) -> None:
    ctx = make_ctx()
    built, record, outcome = branches_of(ctx, THREE, close=True)
    assert record.closed and len(outcome.views) == 3
    document = node_to_document(built.node)
    assert list(document) == ["anyOf"]  # never beside the `anyOf`
    assert all(branch["additionalProperties"] is False for branch in document["anyOf"])
    for index, branch in enumerate(built.node.kw["anyOf"]):
        held = built.records[ConstraintId(branch.nid, "additionalProperties")]
        assert held.details == {"judgment": "closed", "variant": index} and held.support.total == len(outcome.views[index])
    compiled = ctx.validator.compile(document)
    assert all(ctx.validator.is_valid(compiled, value) for value in THREE)
    assert not ctx.validator.is_valid(compiled, {"a": 1, "x": 1}) and not ctx.validator.is_valid(compiled, {"a": 1, "b": 1, "c": 1, "unknown": 1})


def test_one_signature_is_a_plain_record_node(make_ctx) -> None:
    ctx = make_ctx()
    built, _, outcome = branches_of(ctx, family("ab", 4))
    assert node_to_document(built.node) == {"type": ["object"], "properties": {"a": {}, "b": {}}} and outcome.grouping is None
    assert built.records[ConstraintId(built.node.nid, "properties")].details == {"judgment": "record"}
    assert variants.MERGED == "merged" and variants.SPLIT == "split"
