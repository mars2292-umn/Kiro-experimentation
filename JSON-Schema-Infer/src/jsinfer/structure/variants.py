"""Object Variants (Requirement 5): signatures, candidate groupings, Merge-or-Split, and the Variant nodes.

The objects at a Path are described by their distinct Object_Signatures:
the keys an object holds, each with the JSON type of its value (integers
count as numbers). Every step works on the distinct signatures in canonical
order, weighted by how many objects have each, so nothing depends on the
order of the documents.

A *grouping* assigns every signature to one candidate Variant. Each
grouping Technique in effect offers one (``variant_groupings``); one is
selected through the DecisionEngine (``select_grouping``), by description
length or by the registry's priority order; and the Merge-or-Split
Judgment_Call then keeps its candidate Variants apart or merges them all
(``judge_merge_or_split``).

The description length of a grouping is that of the schema it stands for:
one branch per group under ``anyOf``, each the Naive_Merge schema of the
group's objects, with the objects assigned to the branch of their group; a
grouping of one group is the Naive_Merge schema of all the objects.
``GroupingLengths`` computes it from one scoring per distinct group, which
is what makes the greedy merges and the noise assignment affordable.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from datasketch import MinHash, MinHashLSH
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components
from scipy.special import logsumexp
from sklearn.cluster import DBSCAN, HDBSCAN

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import Path, render
from jsinfer.core.provenance import Cutoff, Support
from jsinfer.core.sampling import SampleInfo, sample_indices
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import View, member_positions
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.learn.features import featurize
from jsinfer.mdl.codes import CAT, LN0, UNI
from jsinfer.mdl.scorer import KEYWORDS, MDLScorer, Score, universal_bits
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.robust.outliers import EXCEPTION_KIND, EXCEPTIONS, WIDEN, exceptions_fallback, exceptions_offered, few, flag_rows
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import RecordMapOutcome, record_node

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "variant_grouping"
MERGE_KIND: Final = "merge_or_split"
SPLIT: Final = "split"
MERGED: Final = "merged"
ONE_VARIANT: Final = "one_variant"

MINHASH_LSH: Final = "variants.minhash_lsh"
DBSCAN_TECHNIQUE: Final = "variants.dbscan"
HDBSCAN_TECHNIQUE: Final = "variants.hdbscan"
BERNOULLI_MIXTURE: Final = "variants.bernoulli_mixture"

KEYSET_JACCARD: Final = "lsh.keyset_jaccard"
DBSCAN_EPS: Final = "dbscan.eps"
DBSCAN_MIN_SAMPLES: Final = "dbscan.min_samples"
HDBSCAN_MIN_CLUSTER_SIZE: Final = "hdbscan.min_cluster_size"
BIC: Final = "BIC"

NOISE: Final = -1

_TYPE_NAMES: Final = ("null", "boolean", "number", "number", "string", "array", "object")  # by JType: integers are numbers
_TYPE_CLASS: Final = np.array([_TYPE_NAMES.index(name) for name in _TYPE_NAMES], dtype=np.int64)  # by JType: the first JType of the name

Signature = tuple[tuple[str, str], ...]
"""An Object_Signature: ``(key, type)`` entries in code-point order of the keys."""


# --- signatures ----------------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Signatures:
    """The distinct Object_Signatures of the objects of a view, in canonical order."""

    objects: View  # the object rows
    entries: tuple[Signature, ...]  # each distinct signature once, sorted
    counts: tuple[int, ...]  # how many objects have each
    of_object: np.ndarray  # for each object row, the index of its signature

    def __len__(self) -> int:
        return len(self.entries)

    def keys(self, index: int) -> frozenset[str]:
        """The key set of one signature."""
        return frozenset(key for key, _ in self.entries[index])

    def rows(self, members: Sequence[int]) -> np.ndarray:
        """Which object rows have one of the signatures ``members``."""
        return np.isin(self.of_object, np.asarray(members, dtype=np.int64))


def object_signatures(view: View) -> Signatures:
    """The distinct Object_Signatures of the objects of ``view``, with their counts (5.1)."""
    objects = view.of_type(JType.OBJECT)
    members = objects.child_map()
    positions, keys = member_positions(objects, members), members.array("key").astype(np.int64)
    kinds = _TYPE_CLASS[members.array("jtype").astype(np.int64)]  # INTEGER and NUMBER are one type of a signature
    order = np.lexsort((kinds, keys, positions))
    positions, keys, kinds = positions[order], keys[order].tolist(), kinds[order].tolist()
    starts = np.searchsorted(positions, np.arange(len(objects) + 1)).tolist()
    names = objects.store.keys
    seen: dict[tuple[tuple[int, int], ...], int] = {}
    by_object = []
    for row in range(len(objects)):
        raw = tuple(zip(keys[starts[row] : starts[row + 1]], kinds[starts[row] : starts[row + 1]], strict=True))
        by_object.append(seen.setdefault(raw, len(seen)))
    named = [tuple(sorted((names[key], _TYPE_NAMES[kind]) for key, kind in raw)) for raw in seen]  # in first-seen order
    ranked = sorted(range(len(named)), key=lambda index: named[index])
    place = np.empty(len(named), dtype=np.int64)
    place[ranked] = np.arange(len(named))
    of_object = place[np.asarray(by_object, dtype=np.int64)] if by_object else np.empty(0, dtype=np.int64)
    counts = np.bincount(of_object, minlength=len(named)).tolist()
    return Signatures(objects, tuple(named[index] for index in ranked), tuple(counts), of_object)


# --- groupings -----------------------------------------------------------------------------------


def canonical_labels(labels: Sequence[int]) -> tuple[int, ...]:
    """The same partition with the groups numbered in the order of their smallest signature."""
    renamed: dict[int, int] = {}
    return tuple(renamed.setdefault(int(label), len(renamed)) for label in labels)


@dataclass(frozen=True)
class Grouping:
    """An assignment of every distinct signature to exactly one candidate Variant.

    Objects are assigned through their signatures, so each object is in
    exactly one candidate Variant and objects with equal signatures share
    one.
    """

    technique: str | None  # the producing Technique; None for the Fallback_Behavior's one Variant
    labels: tuple[int, ...]  # for each signature, in canonical order, its candidate Variant
    cutoff: Cutoff | None = None  # the cut-off the Technique applied
    details: Mapping[str, Any] = field(default_factory=dict)
    sample: SampleInfo | None = None  # the signatures a super-linear Technique clustered, out of all

    def __post_init__(self) -> None:
        if self.labels != canonical_labels(self.labels):
            raise ValueError("the candidate Variants of a grouping are numbered in the order of their smallest signature")

    @property
    def n_groups(self) -> int:
        return len(set(self.labels))

    def groups(self) -> list[tuple[int, ...]]:
        """The signatures of each candidate Variant."""
        return [tuple(index for index, label in enumerate(self.labels) if label == group) for group in range(self.n_groups)]


# The model bits of the `anyOf` keyword of a split node, and the node's exception flag.
_SPLIT_OVERHEAD: Final = LN0(1) + UNI(len(KEYWORDS)) + 1.0


class GroupingLengths:
    """The description length of groupings of one set of signatures, from one scoring per distinct group."""

    def __init__(self, signatures: Signatures, scorer: MDLScorer) -> None:
        self.signatures, self.scorer = signatures, scorer
        self._groups: dict[tuple[int, ...], float] = {}
        self._totals: dict[tuple[int, ...], float] = {}

    def group(self, members: Sequence[int]) -> float:
        """The description length of the objects of the signatures ``members`` under their Naive_Merge schema."""
        key = tuple(sorted(members))
        if key not in self._groups:
            rows = self.signatures.objects.subset(self.signatures.rows(key))
            self._groups[key] = self.scorer.score(naive_node(rows), rows).total
        return self._groups[key]

    def total(self, labels: Sequence[int]) -> float:
        """The description length of the grouping ``labels`` (one group index per signature; any numbering)."""
        key = canonical_labels(labels)
        if key not in self._totals:
            groups = [tuple(index for index, label in enumerate(key) if label == group) for group in range(len(set(key)))]
            if len(groups) == 1:
                self._totals[key] = self.group(groups[0])
            else:
                sizes = [sum(self.signatures.counts[index] for index in group) for group in groups]
                self._totals[key] = math.fsum([_SPLIT_OVERHEAD, LN0(len(groups)), CAT(sizes), *(self.group(group) for group in groups)])
        return self._totals[key]


def split_candidate(signatures: Signatures, labels: Sequence[int], scorer: MDLScorer) -> tuple[SchemaNode, Score]:
    """The schema a grouping stands for, and its score on the objects: the exact description length of the grouping."""
    objects, labels = signatures.objects, canonical_labels(labels)
    if len(set(labels)) == 1:
        node = naive_node(objects)
        return node, scorer.score(node, objects)
    of_object = np.asarray(labels, dtype=np.int64)[signatures.of_object]
    node = SchemaNode(kw={"anyOf": [naive_node(objects.subset(of_object == group)) for group in range(len(set(labels)))]})
    return node, scorer.score(node, objects, assignments={node.nid: of_object})


# --- structural forms as exceptions (17.3) -------------------------------------------------------

FORM_STEP: Final = "form"
FLAG_FORM: Final = "flag"
OWN_VARIANT: Final = "variant"


def form_exceptions(objects: View, ctx: InferenceContext) -> View:
    """Flag-or-keep for the rare structural forms of a Record Path (17.3); returns the objects without the flagged ones.

    A form is an Object_Signature. The forms held by few enough of the objects still there (``exceptions.max_share``) are taken rarest
    first (ties in canonical order), at most ``exceptions.max_forms`` of them, one ``value_exception`` decision
    each, and never the last form of the Path. Keeping a form is scored as the cheaper of the two ways the walk can
    keep it: a Variant of its own beside the other objects, or one schema for all of them (the Naive_Merge schema
    in each case, as in Variant grouping). Flagging it is the schema of the other objects with the form's objects
    coded as exceptions, ``CAT(kept, flagged) + sum U(object)``. A tie keeps the form.

    While the Technique is not in effect the Fallback_Behavior, widen, is recorded where the step would have decided.
    """
    signatures = object_signatures(objects)
    if len(signatures) < 2:  # noqa: PLR2004
        return objects
    if not exceptions_offered(objects, ctx):
        exceptions_fallback(objects, ctx, FORM_STEP)
        return objects
    if not any(few(count, len(signatures.objects), ctx) for count in signatures.counts):
        return objects
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None
    cap = int(ctx.resources.value(resources.EXCEPTIONS_MAX_FORMS))
    scores: dict[tuple[int, ...], Score] = {}

    def score(members: Sequence[int]) -> Score:
        key = tuple(sorted(members))
        if key not in scores:
            rows = signatures.objects.subset(signatures.rows(key))
            scores[key] = scorer.score(naive_node(rows), rows)
        return scores[key]

    alive = list(range(len(signatures)))
    rarest = sorted(alive, key=lambda index: (signatures.counts[index], index))
    kept, flagged = signatures.objects, False
    for tried, index in enumerate(rarest):
        n, count = sum(signatures.counts[at] for at in alive), signatures.counts[index]
        if len(alive) < 2 or not few(count, n, ctx):  # noqa: PLR2004
            break
        if tried == cap:
            break
        rest = [at for at in alive if at != index]
        others, own, merged = score(rest), score([index]), score(alive)
        split = CAT((n - count, count))
        variant = Score(_SPLIT_OVERHEAD + LN0(2) + others.model_bits + own.model_bits, split + others.data_bits + own.data_bits, 0.0, 0, n)
        keep, kept_as = (merged, MERGED) if merged.total <= variant.total else (variant, OWN_VARIANT)
        rows = signatures.rows([index])
        exception_bits = split + universal_bits(signatures.objects.subset(rows))
        flag = Score(others.model_bits, others.data_bits + exception_bits, exception_bits, count, n)
        details = {
            "step": FORM_STEP, "form": [list(pair) for pair in signatures.entries[index]], "objects": count, "of": n, "kept_as": kept_as,
            "lengths": {MERGED: merged.total, OWN_VARIANT: variant.total}, "forms": len(signatures), "cap": cap, "cap_reached": len(rarest) > cap,
        }  # fmt: skip
        candidates = [
            Candidate(EXCEPTIONS, (0,), None, WIDEN, score=keep),
            Candidate(EXCEPTIONS, (1,), None, FLAG_FORM, rejects=member_rows(kept, signatures.objects, rows), score=flag),
        ]
        decision = engine.resolve(DecisionPoint(EXCEPTION_KIND, objects.path, details), candidates, kept)
        if len(decision.rejects):
            kept, flagged = flag_rows(kept, decision.rejects, ctx, decision, variant={"form": details["form"], "objects": count}), True
            alive = rest
    return kept if flagged else objects


def member_rows(view: View, of: View, mask: np.ndarray) -> np.ndarray:
    """The positions in ``view`` of the rows of ``of`` under ``mask``; both are of one column, and ``view`` holds them."""
    (part,), (whole,) = view.parts, of.parts
    return np.flatnonzero(np.isin(part.rows, whole.rows[mask]))


# --- MinHash and LSH (5.7) -----------------------------------------------------------------------


def minhash_sketches(key_sets: Sequence[frozenset[str]], perm: int, seed: int) -> list[MinHash]:
    """One seeded MinHash per key set, over the UTF-8 bytes of the keys."""
    sketches = []
    for keys in key_sets:
        sketch = MinHash(num_perm=perm, seed=seed)
        for key in sorted(keys):
            sketch.update(key.encode("utf-8"))
        sketches.append(sketch)
    return sketches


def lsh_pairs(key_sets: Sequence[frozenset[str]], perm: int, bands: int, seed: int) -> list[tuple[int, int, float]]:
    """The pairs ``(i, j, estimated Jaccard)``, ``i < j``, that LSH retrieves as candidates, in order.

    The index has ``bands`` bands of ``perm // bands`` permutations each.
    With one band the candidates are the pairs with equal sketches.
    """
    if perm % bands:
        raise ValueError(f"{bands} bands do not divide {perm} permutations")
    sketches = minhash_sketches(key_sets, perm, seed)
    found: list[tuple[int, int]] = []
    if bands == 1:
        equal: dict[bytes, list[int]] = {}
        for index, sketch in enumerate(sketches):
            equal.setdefault(sketch.hashvalues.tobytes(), []).append(index)
        found = [(a, b) for members in equal.values() for at, a in enumerate(members) for b in members[at + 1 :]]
    else:
        index_of = MinHashLSH(num_perm=perm, params=(bands, perm // bands))
        for index, sketch in enumerate(sketches):
            index_of.insert(str(index), sketch)
        for index, sketch in enumerate(sketches):
            found += [(index, other) for other in sorted(int(name) for name in index_of.query(sketch)) if other > index]
    return [(a, b, float(np.count_nonzero(sketches[a].hashvalues == sketches[b].hashvalues)) / perm) for a, b in sorted(found)]


def components(n: int, links: Sequence[tuple[int, int]]) -> tuple[int, ...]:
    """The connected components of ``n`` points under the links, as canonical labels."""
    if not links:
        return tuple(range(n))
    rows, cols = [a for a, _ in links], [b for _, b in links]
    graph = coo_matrix((np.ones(len(links), dtype=np.int8), (rows, cols)), shape=(n, n))
    return canonical_labels(connected_components(graph, directed=False)[1].tolist())


def lsh_groups(key_sets: Sequence[frozenset[str]], threshold: float, perm: int, bands: int, seed: int) -> tuple[int, ...]:
    """The initial groups: the components of the retrieved pairs whose estimated Jaccard is at or above the threshold."""
    pairs = lsh_pairs(key_sets, perm, bands, seed)
    return components(len(key_sets), [(a, b) for a, b, estimate in pairs if estimate >= threshold])


def spanning_links(n: int, pairs: Sequence[tuple[int, int, float]]) -> list[tuple[int, int, float]]:
    """The links of the maximum spanning forest of the pairs, strongest first (ties by signature pair)."""
    root = list(range(n))

    def find(index: int) -> int:
        while root[index] != index:
            root[index] = root[root[index]]
            index = root[index]
        return index

    kept = []
    for a, b, weight in sorted(pairs, key=lambda pair: (-pair[2], pair[0], pair[1])):
        first, second = find(a), find(b)
        if first != second:
            root[max(first, second)] = min(first, second)
            kept.append((a, b, weight))
    return kept


def greedy_merges(labels: Sequence[int], links: Sequence[tuple[int, int, float]], lengths: GroupingLengths) -> tuple[tuple[int, ...], int]:
    """Merge the groups a link joins while that lowers the description length; passes repeat until one merges nothing."""
    held, merges = list(labels), 0
    while True:
        merged = False
        for a, b, _ in links:
            if held[a] == held[b]:
                continue
            trial = [held[a] if label == held[b] else label for label in held]
            if lengths.total(trial) < lengths.total(held):
                held, merged, merges = trial, True, merges + 1
        if not merged:
            return canonical_labels(held), merges


def _minhash_lsh(signatures: Signatures, lengths: GroupingLengths, ctx: InferenceContext, path: Path) -> Grouping:
    perm, bands = int(ctx.resources.read(resources.MINHASH_PERM)), int(ctx.resources.read(resources.LSH_BANDS))
    threshold = ctx.thresholds.read(KEYSET_JACCARD)
    seed = int(ctx.rng(MINHASH_LSH).integers(0, 2**32))
    key_sets = [signatures.keys(index) for index in range(len(signatures))]
    pairs = lsh_pairs(key_sets, perm, bands, seed)
    linked = [(a, b) for a, b, estimate in pairs if estimate >= threshold]
    initial = components(len(signatures), linked)
    labels, merges = greedy_merges(initial, spanning_links(len(signatures), pairs), lengths)
    details = {
        "permutations": perm, "bands": bands, "retrieved_pairs": len(pairs), "linked_pairs": len(linked),
        "initial_groups": len(set(initial)), "merges": merges,
    }  # fmt: skip
    return Grouping(MINHASH_LSH, labels, Cutoff(KEYSET_JACCARD, value=threshold), details)


# --- DBSCAN and HDBSCAN (5.8, 5.9) ---------------------------------------------------------------


def jaccard_distances(signatures: Signatures) -> np.ndarray:
    """The Jaccard distance matrix of the signatures, each read as a set of ``(key, type)`` entries."""
    entries = sorted({entry for signature in signatures.entries for entry in signature})
    column = {entry: index for index, entry in enumerate(entries)}
    held = np.zeros((len(signatures), max(len(entries), 1)), dtype=np.int64)
    for row, signature in enumerate(signatures.entries):
        held[row, [column[entry] for entry in signature]] = 1
    shared = held @ held.T
    sizes = held.sum(axis=1)
    union = sizes[:, None] + sizes[None, :] - shared
    return np.where(union > 0, 1.0 - shared / np.maximum(union, 1), 0.0)


def assign_noise(labels: Sequence[int], lengths: GroupingLengths) -> tuple[int, ...]:
    """Give every noise signature a candidate Variant (5.9).

    The noise objects are grouped by signature. Each signature group, in
    canonical order, goes to the one candidate Variant, among those the
    clustering formed and a new one of its own, that gives the lowest
    description length; on a tie, to a Variant the clustering formed.
    """
    formed = sorted({label for label in labels if label != NOISE})
    held, fresh = list(labels), max(formed, default=NOISE) + 1
    noise = [index for index, label in enumerate(labels) if label == NOISE]
    for index in noise:
        held[index], fresh = fresh, fresh + 1
    for index in noise:
        best = (lengths.total(held), 1, held[index])
        for group in formed:
            trial = list(held)
            trial[index] = group
            best = min(best, (lengths.total(trial), 0, group))
        held[index] = best[2]
    return canonical_labels(held)


def _clustered(
    technique: str, signatures: Signatures, lengths: GroupingLengths, ctx: InferenceContext, path: Path,
    cluster: Callable[[np.ndarray, np.ndarray], np.ndarray],
) -> tuple[tuple[int, ...], dict[str, Any], SampleInfo | None]:  # fmt: skip
    """Cluster the signatures, or a seeded sample of them, and assign the unsampled and the noise signatures."""
    distances = jaccard_distances(signatures)
    size = int(ctx.resources.read(ctx.registry.get(technique).sample_param))
    chosen, sample = sample_indices(len(signatures), size, ctx.rng(technique, render(path)))
    counts = np.asarray(signatures.counts, dtype=np.int64)
    found = np.asarray(cluster(distances[np.ix_(chosen, chosen)], counts[chosen]), dtype=np.int64)
    labels = np.full(len(signatures), NOISE, dtype=np.int64)
    labels[chosen] = found
    if sample is not None:
        # An unsampled signature takes the label of its nearest sampled signature, the first on a tie.
        left_out = np.setdiff1d(np.arange(len(signatures)), chosen)
        labels[left_out] = found[np.argmin(distances[np.ix_(left_out, chosen)], axis=1)]
    details: dict[str, Any] = {"clusters": len(set(labels[labels != NOISE].tolist())), "noise_signatures": int((labels == NOISE).sum())}
    if sample is not None:
        details["sampled_signatures"], details["signatures"] = sample.sampled, sample.total
    return assign_noise(labels.tolist(), lengths), details, sample


def _dbscan(signatures: Signatures, lengths: GroupingLengths, ctx: InferenceContext, path: Path) -> Grouping:
    eps, min_samples = float(ctx.thresholds.read(DBSCAN_EPS)), int(ctx.thresholds.read(DBSCAN_MIN_SAMPLES))

    def cluster(distances: np.ndarray, counts: np.ndarray) -> np.ndarray:
        # The weights make `min_samples` count objects, not distinct signatures.
        return DBSCAN(eps=eps, min_samples=min_samples, metric="precomputed").fit(distances, sample_weight=counts).labels_

    labels, details, sample = _clustered(DBSCAN_TECHNIQUE, signatures, lengths, ctx, path, cluster)
    return Grouping(DBSCAN_TECHNIQUE, labels, Cutoff(DBSCAN_EPS, value=eps), {DBSCAN_MIN_SAMPLES: min_samples, **details}, sample)


def _hdbscan(signatures: Signatures, lengths: GroupingLengths, ctx: InferenceContext, path: Path) -> Grouping:
    min_cluster_size = int(ctx.thresholds.read(HDBSCAN_MIN_CLUSTER_SIZE))

    def cluster(distances: np.ndarray, counts: np.ndarray) -> np.ndarray:
        if len(distances) < min_cluster_size:
            return np.full(len(distances), NOISE, dtype=np.int64)  # too few signatures to form one cluster
        return HDBSCAN(min_cluster_size=min_cluster_size, metric="precomputed", copy=True).fit(distances).labels_

    labels, details, sample = _clustered(HDBSCAN_TECHNIQUE, signatures, lengths, ctx, path, cluster)
    return Grouping(HDBSCAN_TECHNIQUE, labels, Cutoff(HDBSCAN_MIN_CLUSTER_SIZE, value=min_cluster_size), details, sample)


# --- the Bernoulli mixture (5.2, 5.8) ------------------------------------------------------------


def presence_matrix(signatures: Signatures) -> np.ndarray:
    """One row per signature, one column per key in code-point order: whether the signature holds the key."""
    keys = sorted({key for signature in signatures.entries for key, _ in signature})
    column = {key: index for index, key in enumerate(keys)}
    held = np.zeros((len(signatures), len(keys)), dtype=float)
    for row, signature in enumerate(signatures.entries):
        held[row, [column[key] for key, _ in signature]] = 1.0
    return held


def fit_mixture(
    bits: np.ndarray, weights: np.ndarray, k: int, rng: np.random.Generator, max_iter: int, tol: float
) -> tuple[np.ndarray, float, int]:  # fmt: skip
    """Weighted EM for a mixture of ``k`` products of Bernoullis.

    Returns the responsibilities (rows × components), the weighted
    log-likelihood in nats, and the iterations run. The components start at
    ``k`` distinct rows drawn from ``rng``. Each M step is the mean under a
    Dirichlet(½) prior, so no probability is 0 or 1.
    """
    n, total = len(bits), float(weights.sum())
    centers = np.sort(rng.choice(n, size=k, replace=False))
    theta = (bits[centers] + 0.5) / 2.0
    mixing = np.full(k, 1.0 / k)
    likelihood, responsibilities, iterations = -math.inf, np.full((n, k), 1.0 / k), 0
    for iterations in range(1, max_iter + 1):  # noqa: B007
        log_joint = np.log(mixing)[None, :] + bits @ np.log(theta).T + (1.0 - bits) @ np.log1p(-theta).T
        log_row = logsumexp(log_joint, axis=1)
        responsibilities = np.exp(log_joint - log_row[:, None])
        updated = float(weights @ log_row)
        gain, likelihood = updated - likelihood, updated
        if gain < tol:
            break
        mass = weights[:, None] * responsibilities
        per_component = mass.sum(axis=0)
        theta = (mass.T @ bits + 0.5) / (per_component[:, None] + 1.0)
        mixing = (per_component + 0.5) / (total + k / 2.0)
    return responsibilities, likelihood, iterations


def mixture_bic(likelihood: float, k: int, n_keys: int, n_objects: int) -> float:
    """``-2 ln L + p ln n`` with ``p = k * #keys + (k - 1)`` free parameters."""
    return -2.0 * likelihood + (k * n_keys + k - 1) * math.log(n_objects)


def _bernoulli_mixture(signatures: Signatures, lengths: GroupingLengths, ctx: InferenceContext, path: Path) -> Grouping:
    cap = min(len(signatures), int(ctx.resources.read(resources.MAX_COMPONENTS)))
    max_iter, tol = int(ctx.resources.read(resources.EM_MAX_ITER)), float(ctx.resources.read(resources.EM_TOL))
    bits, weights = presence_matrix(signatures), np.asarray(signatures.counts, dtype=float)
    rng = ctx.rng(BERNOULLI_MIXTURE, render(path))
    scores: dict[str, float] = {}
    best: tuple[float, int, np.ndarray] | None = None
    for k in range(1, cap + 1):
        responsibilities, likelihood, _ = fit_mixture(bits, weights, k, rng, max_iter, tol)
        bic = mixture_bic(likelihood, k, bits.shape[1], int(weights.sum()))
        scores[f"k={k}"] = bic
        if best is None or bic < best[0]:
            best = (bic, k, responsibilities)
    assert best is not None
    labels = canonical_labels(np.argmax(best[2], axis=1).tolist())  # the most probable component, the first on a tie
    return Grouping(BERNOULLI_MIXTURE, labels, Cutoff(BIC, scores=scores), {"components": best[1], "max_components": cap})


TECHNIQUES: Final[dict[str, Callable[[Signatures, GroupingLengths, InferenceContext, Path], Grouping]]] = {
    MINHASH_LSH: _minhash_lsh,
    DBSCAN_TECHNIQUE: _dbscan,
    HDBSCAN_TECHNIQUE: _hdbscan,
    BERNOULLI_MIXTURE: _bernoulli_mixture,
}
"""The grouping Techniques. Each is asked only while it is in effect at ``variant_grouping``."""

GROUPING_TECHNIQUES: Final = tuple(TECHNIQUES)
"""Their ids, in the registry's priority order."""


def variant_groupings(view: View, ctx: InferenceContext, signatures: Signatures | None = None) -> list[Grouping]:
    """One grouping per grouping Technique in effect, in registry priority order (5.7, 5.8).

    Empty when the objects have fewer than two distinct signatures, and
    when no grouping Technique is in effect.
    """
    signatures = object_signatures(view) if signatures is None else signatures
    if len(signatures) < 2:  # noqa: PLR2004
        return []
    assert ctx.scorer is not None and ctx.in_effect is not None
    lengths = GroupingLengths(signatures, ctx.scorer)
    return [
        TECHNIQUES[technique](signatures, lengths, ctx, view.path)
        for technique in ctx.registry.decision_point(KIND).serving
        if ctx.in_effect(technique, KIND)[0]
    ]


# --- selecting a grouping, and Merge-or-Split ----------------------------------------------------


@dataclass
class VariantOutcome:
    """The Variants of an object Path and how they were arrived at."""

    views: list[View]  # one view per final Variant, in the order of their smallest signature
    signatures: Signatures
    grouping: Grouping | None = None  # the selected grouping; None when the objects have one signature
    selection: Decision | None = None  # the `variant_grouping` decision
    decision: Decision | None = None  # the Merge-or-Split decision, when the grouping has two or more candidates
    merged: bool = False  # two or more candidate Variants were merged into one

    @property
    def candidates(self) -> int:
        return 1 if self.grouping is None else self.grouping.n_groups


def select_grouping(view: View, groupings: Sequence[Grouping], ctx: InferenceContext, signatures: Signatures | None = None) -> tuple[Grouping, Decision]:
    """Select one of the groupings offered (5.2, 5.11); with none offered, the Fallback_Behavior's one Variant (5.10)."""
    signatures = object_signatures(view) if signatures is None else signatures
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None
    candidates, lengths = [], {}
    for grouping in groupings:
        node, score = split_candidate(signatures, grouping.labels, scorer)
        lengths[grouping.technique] = score.total
        candidates.append(Candidate(grouping.technique, (grouping.n_groups, grouping.labels), node, grouping.technique, score=score, cutoff=grouping.cutoff))
    details: dict[str, Any] = {
        "signatures": len(signatures), "objects": len(signatures.objects),
        "groupings": {str(grouping.technique): {"variants": grouping.n_groups, "description_length": lengths[grouping.technique], **grouping.details} for grouping in groupings},
    }  # fmt: skip
    decision = engine.resolve(DecisionPoint(KIND, view.path, details), candidates, signatures.objects)
    selected = next((grouping for grouping in groupings if grouping.technique == decision.outcome), None)
    return selected if selected is not None else Grouping(None, (0,) * len(signatures)), decision


def _group_views(signatures: Signatures, grouping: Grouping) -> list[View]:
    return [signatures.objects.subset(signatures.rows(group)) for group in grouping.groups()]


def judge_merge_or_split(view: View, grouping: Grouping, ctx: InferenceContext, signatures: Signatures | None = None) -> VariantOutcome:
    """Resolve Merge-or-Split for a grouping (5.3): all its candidate Variants merge into one, or all stay separate."""
    signatures = object_signatures(view) if signatures is None else signatures
    objects = signatures.objects
    if grouping.n_groups < 2:  # noqa: PLR2004
        return VariantOutcome([objects], signatures, grouping)
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None
    split_node, split_score = split_candidate(signatures, grouping.labels, scorer)
    merged_node, merged_score = split_candidate(signatures, (0,) * len(signatures), scorer)
    candidates = [
        Candidate(None, (0,), split_node, SPLIT, score=split_score, groups=np.asarray(grouping.labels, dtype=np.int64)[signatures.of_object]),
        Candidate(None, (1,), merged_node, MERGED, score=merged_score),
    ]
    details: dict[str, Any] = {"candidate_variants": grouping.n_groups, "signatures": len(signatures), "objects": len(objects)}
    if grouping.technique:
        details["grouping"] = grouping.technique
    decision = engine.resolve(DecisionPoint(MERGE_KIND, view.path, details), candidates, objects, lambda: featurize(MERGE_KIND, objects, candidates, ctx))
    if decision.outcome == MERGED:
        return VariantOutcome([objects], signatures, grouping, decision=decision, merged=True)
    return VariantOutcome(_group_views(signatures, grouping), signatures, grouping, decision=decision)


def merge_or_split(view: View, grouping: Grouping, ctx: InferenceContext) -> list[View]:
    """One sub-view per final Variant of the grouping, in the order of their smallest signature."""
    return judge_merge_or_split(view, grouping, ctx).views


def find_variants(view: View, ctx: InferenceContext) -> VariantOutcome:
    """The Variants of the objects of ``view``: groupings, the selection among them, and Merge-or-Split."""
    signatures = object_signatures(view)
    if len(signatures) < 2:  # noqa: PLR2004
        return VariantOutcome([signatures.objects], signatures)
    grouping, selection = select_grouping(view, variant_groupings(view, ctx, signatures), ctx, signatures)
    outcome = judge_merge_or_split(view, grouping, ctx, signatures)
    outcome.selection = selection
    return outcome


# --- the nodes (5.4, 5.6) ------------------------------------------------------------------------


def variant_nodes(view: View, record: RecordMapOutcome, variants: VariantOutcome, total: int | None = None) -> Built:
    """The node of a Record Path given its Variants.

    Two or more Variants: one object-schema branch per Variant under
    ``anyOf``, each declaring only the fields its own objects hold, each
    with ``additionalProperties: false`` inside when the Record is closed.
    The Structure_Analyzer moves them under ``oneOf`` when the Kernel finds
    every pair disjoint (5.5). One Variant, merged or not: one object
    schema whose ``properties`` are the union of the fields of all the
    objects, each child inferred from all of that field's values.

    ``total`` is what the Support of a branch is counted among: the rows of
    the Path, when it holds values of other types too (default: its objects).
    """
    if len(variants.views) == 1:
        details = {MERGE_KIND: MERGED, "candidate_variants": variants.candidates} if variants.merged else None
        return record_node(view, record, details=details)
    assert variants.decision is not None
    total = sum(len(variant) for variant in variants.views) if total is None else total
    node = SchemaNode(kw={"anyOf": []})
    built = Built(node)
    for index, variant in enumerate(variants.views):
        branch = record_node(variant, record, details={"variant": index})
        node.kw["anyOf"].append(branch.node)
        built.absorb(branch)
        built.record(node, "anyOf", variants.decision.template.record(Support(len(variant), total), details={"variant": index}), item=index)
    return built
