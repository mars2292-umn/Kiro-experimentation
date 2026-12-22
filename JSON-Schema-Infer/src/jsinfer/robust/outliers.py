"""The Outlier_Detector (Requirement 17): which documents and values are set aside instead of loosening the schema.

Documents (17.1)
    ``document_features`` gives one row of numbers per parsed document:

    - the raw key paths of its values (keys as they are, ``[*]`` for an array
      element) and the JSON type of each, hashed with BLAKE2b into
      ``outliers.hash_dims`` buckets, a bucket being 1 when a path or a
      path-and-type of the document falls into it;
    - its number of values, its depth, its number of object members and its
      number of arrays;
    - the mean and the maximum, over its values, of the rarity of a value's
      type at its path, ``-log2 P(type | path)``;
    - the maximum robust z-score of its numbers, and of the lengths of its
      strings, each against the median and the median absolute deviation of
      its path.

    The counts and the z-scores enter as ``log2(1 + x)``, so that no one of
    them outweighs the others in a distance.

    ``OutlierDetector.document_scores`` fits each Technique in effect on
    the rows in canonical order (sorted, so that the fit does not depend on
    the order of the documents) and gives every document its anomaly score,
    ``-score_samples``: larger is more anomalous. The Isolation Forest has
    ``iforest.n_estimators`` trees and takes its ``random_state`` from the
    stream ``robust.isolation_forest``. The Local Outlier Factor is fitted
    for novelty detection with ``lof.n_neighbors`` neighbours (at most one
    less than the rows it is fitted on), on a seeded sample of exactly
    ``sample.lof`` rows from the stream ``robust.lof`` when there are more,
    and scores every document. With fewer than two documents every score is
    0: nothing can be anomalous.

    ``flags_from_scores`` resolves ``document_outlier``: a document is
    flagged exactly when its score from at least one Technique in effect is
    strictly above that Technique's Learned_Threshold. The decision is
    recorded at the root Path; with neither Technique in effect it is the
    Fallback_Behavior, no document flagged (17.7).

Values and structural forms (17.2, 17.3)
    These are decided where the Path is analyzed, through candidates that
    reject rows (``values.inferrer``, ``values.bounds``,
    ``structure.variants``). What they share is here: ``exceptions_offered``
    says whether such candidates are built at a view, and ``flag_rows``
    makes the rows a winning candidate rejects Flagged_Items, with one
    Inference_Report entry each (17.5).

    Exception candidates are built only at a view of one column. A union of
    Paths (the body of a recursion, a Shared_Definition inferred from its
    sites) holds rows that are ancestors of other rows of it, and a flag
    there would not stay inside one subtree.

    A candidate may reject at most the share ``exceptions.max_share`` of
    the values it is decided over (``few``). Description length by itself
    sets aside whatever is too rare to pay for the schema that would
    describe it, and that depends on how many such values there are, not on
    their share: three arrays among twenty values are cheaper as exceptions
    than as a type of the Path. The share keeps a decision from setting
    aside more than a few of the values, and a Path with fewer than
    ``1 / exceptions.max_share`` values from setting aside any.

Abandonment (17.9)
    ``apply_document_flags`` puts the flagged documents into the run's
    ``FlagSet`` unless they are every document; ``abandon`` discards every
    Flagged_Item of a run and records that.
"""

from __future__ import annotations

import hashlib
import math
from collections.abc import Mapping, Sequence
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from sklearn.ensemble import IsolationForest
from sklearn.neighbors import LocalOutlierFactor

from jsinfer.config.resources import EXCEPTIONS_MAX_SHARE, IFOREST_N_ESTIMATORS, OUTLIERS_HASH_DIMS
from jsinfer.core.jsonvalue import JType, type_names
from jsinfer.core.observations import ObservationStore
from jsinfer.core.paths import MAPVAL_STEP, ROOT, ShapePath
from jsinfer.core.provenance import CandidateScore, Cutoff, ProvenanceRecord, Resolution, Support, to_json
from jsinfer.core.sampling import sample_indices
from jsinfer.core.schema_model import escape_token
from jsinfer.core.views import FlagSet, View
from jsinfer.decide.engine import EXCEPTIONS_TECHNIQUE, Decision, DecisionPoint

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

ISOLATION_FOREST: Final = "robust.isolation_forest"
LOF: Final = "robust.lof"
EXCEPTIONS: Final = EXCEPTIONS_TECHNIQUE
KIND: Final = "document_outlier"
EXCEPTION_KIND: Final = "value_exception"
FLAGGED: Final = "flagged"
NOT_FLAGGED: Final = "not_flagged"
WIDEN: Final = "widen"

IFOREST_SCORE: Final = "iforest.score"
LOF_SCORE: Final = "lof.score"
LOF_NEIGHBORS: Final = "lof.n_neighbors"
SCORE_THRESHOLD: Final = {ISOLATION_FOREST: IFOREST_SCORE, LOF: LOF_SCORE}
"""The Learned_Threshold each document Technique's score is compared with, in the priority order of the Decision_Point."""
SAMPLE_LOF: Final = "sample.lof"

DOCUMENT: Final = "document"
VALUE: Final = "value"
ALL_FLAGGED: Final = "every parsed document would be a Flagged_Document"

N_SUMMARIES: Final = 8
"""The features beside the hashed buckets: values, depth, members, arrays, mean and maximum type rarity, and the two z-scores."""
Z_CAP: Final = 1e6
_MAD_TO_SIGMA: Final = 1.4826  # the median absolute deviation of a normal sample, as a standard deviation
_MEAN_TO_SIGMA: Final = 1.2533  # the mean absolute deviation, used where the median one is 0


# ---------------------------------------------------------------------------
# Document features
# ---------------------------------------------------------------------------


def _bucket(text: str, dims: int) -> int:
    return int.from_bytes(hashlib.blake2b(text.encode("utf-8", "surrogatepass"), digest_size=8).digest(), "big") % dims


def robust_z(values: np.ndarray, groups: np.ndarray) -> np.ndarray:
    """For each value, its distance from the median of its group in robust standard deviations, at most ``Z_CAP``.

    The deviation is the median absolute deviation, or the mean absolute one where that is 0; a group all of whose
    values are equal gives 0.
    """
    out = np.zeros(len(values), dtype=np.float64)
    order = np.argsort(groups, kind="stable")
    bounds = np.flatnonzero(np.diff(groups[order])) + 1
    for rows in np.split(order, bounds):
        held = values[rows]
        distance = np.abs(held - np.median(held))
        scale = _MAD_TO_SIGMA * float(np.median(distance))
        if scale == 0.0:
            scale = _MEAN_TO_SIGMA * float(distance.mean())
        if scale > 0.0 and math.isfinite(scale):
            with np.errstate(over="ignore"):  # a quotient past the largest double is capped like any other
                out[rows] = np.minimum(distance / scale, Z_CAP)
    return out


def _as_float(value: Any) -> float:
    try:
        return float(value)
    except OverflowError:  # an integer beyond the floats
        return math.copysign(1.7e308, value)


def document_features(store: ObservationStore, ctx: InferenceContext) -> np.ndarray:
    """One row of features per parsed document, in document order (see the module text)."""
    dims, n = int(ctx.resources.read(OUTLIERS_HASH_DIMS)), store.n_docs
    bits = np.zeros((n, dims), dtype=np.float64)
    values, depth, members, arrays = (np.zeros(n, dtype=np.float64) for _ in range(4))
    rarity_sum, rarity_max, z_numbers, z_lengths = (np.zeros(n, dtype=np.float64) for _ in range(4))
    path_of: dict[ShapePath, np.ndarray] = {}  # for each row of a column, the number of its raw key path
    texts: dict[ShapePath, list[str]] = {}  # the raw key paths of a column, by number
    names = [kind.name.lower() for kind in JType]
    for shape in sorted(store.columns, key=lambda shape: (len(shape), shape)):  # a column after its parent
        column = store.columns[shape]
        if len(column) == 0:
            continue
        docs, kinds = column.doc.astype(np.int64), column.jtype.astype(np.int64)
        if not shape:
            paths, texts[shape] = np.zeros(len(column), dtype=np.int64), ["$"]
        else:
            above, keys = path_of[shape[:-1]][column.parent], column.key.astype(np.int64)
            pairs, paths = np.unique(np.stack([above, keys], axis=1), axis=0, return_inverse=True)
            paths = paths.reshape(-1)
            texts[shape] = [
                texts[shape[:-1]][parent] + ("[*]" if key < 0 else "\x00" + store.keys[key]) for parent, key in pairs.tolist()
            ]  # a separator no key path can imitate: U+0000 before each key
        path_of[shape] = paths
        np.add.at(values, docs, 1.0)
        np.maximum.at(depth, docs, float(len(shape)))
        if shape and shape[-1] == MAPVAL_STEP:
            np.add.at(members, docs, 1.0)
        np.add.at(arrays, docs, (kinds == int(JType.ARRAY)).astype(np.float64))
        # The type of a value at its path: how rare it is there, and the buckets of the path and of the pair.
        typed, of_row, counts = np.unique(paths * len(JType) + kinds, return_inverse=True, return_counts=True)
        of_row = of_row.reshape(-1)
        at_path = np.bincount(paths, minlength=len(texts[shape]))
        rarity = -np.log2(counts[of_row] / at_path[paths])
        np.add.at(rarity_sum, docs, rarity)
        np.maximum.at(rarity_max, docs, rarity)
        path_bucket = np.array([_bucket(text, dims) for text in texts[shape]], dtype=np.int64)
        type_bucket = np.array(
            [_bucket(f"{texts[shape][pair // len(JType)]}\x01{names[pair % len(JType)]}", dims) for pair in typed.tolist()], dtype=np.int64
        )  # fmt: skip
        bits[docs, path_bucket[paths]] = 1.0
        bits[docs, type_bucket[of_row]] = 1.0
        numeric = np.flatnonzero((kinds == int(JType.INTEGER)) | (kinds == int(JType.NUMBER)))
        if len(numeric):
            held = np.array([_as_float(store.values[value]) for value in column.value[numeric].tolist()], dtype=np.float64)
            np.maximum.at(z_numbers, docs[numeric], robust_z(held, paths[numeric]))
        strings = np.flatnonzero(kinds == int(JType.STRING))
        if len(strings):
            np.maximum.at(z_lengths, docs[strings], robust_z(column.size[strings].astype(np.float64), paths[strings]))
    mean_rarity = np.divide(rarity_sum, values, out=np.zeros(n), where=values > 0)
    summaries = [np.log2(1.0 + held) for held in (values, depth, members, arrays)]
    summaries += [mean_rarity, rarity_max, np.log2(1.0 + z_numbers), np.log2(1.0 + z_lengths)]
    return np.concatenate([bits, np.stack(summaries, axis=1)], axis=1)


def canonical_order(features: np.ndarray) -> np.ndarray:
    """The rows in sorted order, the first column most significant: equal rows are interchangeable, so no fit sees the document order."""
    return np.lexsort(features.T[::-1]) if features.shape[1] else np.arange(len(features))


# ---------------------------------------------------------------------------
# Document scores and flags
# ---------------------------------------------------------------------------


def isolation_forest_scores(rows: np.ndarray, n_estimators: int, random_state: int) -> np.ndarray:
    """The anomaly score of each row under an Isolation Forest fitted on all of them; ``rows`` are in canonical order."""
    forest = IsolationForest(n_estimators=n_estimators, random_state=random_state).fit(rows)
    return -forest.score_samples(rows)


def lof_scores(rows: np.ndarray, n_neighbors: int, fitted_on: np.ndarray) -> np.ndarray:
    """The Local Outlier Factor of each row against the rows ``fitted_on`` (indices into ``rows``), as novelty detection."""
    sample = rows[fitted_on]
    if len(sample) < 2:  # noqa: PLR2004  # no neighbour to compare with: every row has the factor of an inlier
        return np.ones(len(rows), dtype=np.float64)
    model = LocalOutlierFactor(n_neighbors=max(1, min(int(n_neighbors), len(sample) - 1)), novelty=True).fit(sample)
    return -model.score_samples(rows)


class OutlierDetector:
    """Scores and flags documents. ``samples`` and ``reasons`` hold what the last calls found."""

    def __init__(self) -> None:
        self.samples: dict[str, dict[str, int]] = {}  # by Technique: the rows it was fitted on, out of all
        self.reasons: dict[int, list[dict[str, Any]]] = {}  # by flagged document: each flagging Technique, its score and threshold

    def document_scores(self, store: ObservationStore, ctx: InferenceContext) -> dict[str, np.ndarray]:
        """The anomaly score of every parsed document under each of the two Techniques that is in effect (17.1)."""
        techniques = [technique for technique in SCORE_THRESHOLD if ctx.in_effect(technique, KIND)[0]]  # type: ignore[misc]
        self.samples = {}
        if not techniques:
            return {}
        n = store.n_docs
        if n < 2:  # noqa: PLR2004
            return {technique: np.zeros(n, dtype=np.float64) for technique in techniques}
        features = document_features(store, ctx)
        order = canonical_order(features)
        rows = features[order]
        scores: dict[str, np.ndarray] = {}
        for technique in techniques:
            if technique == ISOLATION_FOREST:
                state = int(ctx.rng(ISOLATION_FOREST).integers(0, 2**31 - 1))
                found = isolation_forest_scores(rows, int(ctx.resources.read(IFOREST_N_ESTIMATORS)), state)
                self.samples[technique] = {"sampled": n, "total": n}
            else:
                fitted_on, info = sample_indices(n, int(ctx.resources.read(SAMPLE_LOF)), ctx.rng(LOF))
                found = lof_scores(rows, int(ctx.thresholds.read(LOF_NEIGHBORS)), fitted_on)
                self.samples[technique] = {"sampled": n if info is None else info.sampled, "total": n}
            scores[technique] = np.empty(n, dtype=np.float64)
            scores[technique][order] = found
        return scores

    def flags_from_scores(self, scores: Mapping[str, np.ndarray], ctx: InferenceContext) -> FlagSet:
        """Resolve ``document_outlier``: the documents some Technique's score puts strictly above its Learned_Threshold."""
        engine = ctx.engine
        assert engine is not None
        self.reasons = {}
        flags = FlagSet()
        if not scores:
            engine.resolve(DecisionPoint(KIND, ROOT), [], None)  # type: ignore[arg-type]  # the Fallback_Behavior: not flagged
            return flags
        techniques = [technique for technique in SCORE_THRESHOLD if technique in scores]
        limits = {technique: ctx.thresholds.read(SCORE_THRESHOLD[technique]) for technique in techniques}
        by_technique: dict[str, Any] = {}
        for technique in techniques:
            held = np.asarray(scores[technique], dtype=np.float64)
            above = np.flatnonzero(held > limits[technique]).tolist()
            for doc in above:
                self.reasons.setdefault(doc, []).append({"technique": technique, "score": float(held[doc]), "threshold": limits[technique]})
            by_technique[technique] = {"threshold": SCORE_THRESHOLD[technique], "value": limits[technique], "flagged": len(above), **self.samples.get(technique, {})}
        for doc in sorted(self.reasons):
            flags.flag_document(doc)
        selected = FLAGGED if self.reasons else NOT_FLAGGED
        first = techniques[0]
        resolution = Resolution("priority", selected, (CandidateScore(first, FLAGGED), CandidateScore(first, NOT_FLAGGED)))
        cutoff = Cutoff(SCORE_THRESHOLD[first], value=limits[first])
        written = to_json(ProvenanceRecord(first, Support(0, 0), 0.5, None, resolution, cutoff))
        n = len(next(iter(scores.values())))
        ctx.report.decision(
            KIND, ROOT, "priority", selected, written["resolution"]["candidates"], cutoff=written["cutoff"],
            details={"documents": n, "flagged": len(self.reasons), "techniques": by_technique},
        )  # fmt: skip
        return flags


def apply_document_flags(detector: OutlierDetector, flagged: FlagSet, n_docs: int, ctx: InferenceContext) -> bool:
    """Make the flagged documents Flagged_Items of the run, one report entry each; ``False`` when that was abandoned (17.9).

    An abandoned run keeps no Flagged_Item at all: no exception candidate is offered from there on, so the walk
    flags no value of a run whose report says outlier exclusion was abandoned."""
    documents = flagged.documents().tolist()
    if not documents:
        return True
    if len(documents) >= n_docs:
        ctx.report.outliers_abandoned(ALL_FLAGGED, len(documents))
        ctx.exceptions_off = True
        return False
    for doc in documents:
        ctx.flags.flag_document(doc)
        ctx.report.outlier(DOCUMENT, ROOT, {"document": int(doc), "pointer": "", "techniques": detector.reasons[doc], "loosened": []})
    return True


# ---------------------------------------------------------------------------
# Values and structural forms
# ---------------------------------------------------------------------------


def exceptions_offered(view: View, ctx: InferenceContext) -> bool:
    """Whether exception candidates are built at a view: the Technique is in effect, the run has not abandoned
    outlier exclusion, and the view is of one column."""
    return not ctx.exceptions_off and len(view.parts) == 1 and bool(ctx.in_effect(EXCEPTIONS, EXCEPTION_KIND)[0])  # type: ignore[misc]


def few(count: int, total: int, ctx: InferenceContext) -> bool:
    """Whether ``count`` of ``total`` values are few enough for one candidate to reject: at most ``exceptions.max_share`` of them."""
    return 0 < count <= float(ctx.resources.read(EXCEPTIONS_MAX_SHARE)) * total


def exceptions_fallback(view: View, ctx: InferenceContext, step: str) -> None:
    """Record the Fallback_Behavior of ``value_exception`` at a Path, widen (17.8), where the disabled Technique's step would have run."""
    if not ctx.exceptions_off and len(view.parts) == 1 and not ctx.in_effect(EXCEPTIONS, EXCEPTION_KIND)[0]:  # type: ignore[misc]
        assert ctx.engine is not None
        ctx.engine.resolve(DecisionPoint(EXCEPTION_KIND, view.path, {"step": step}), [], view)


def pointer_of(store: ObservationStore, column: ShapePath, row: int) -> str:
    """The JSON Pointer, inside its document, of the value a row of a column holds."""
    tokens: list[str] = []
    at, row = tuple(column), int(row)
    while at:
        held = store.column(at)
        tokens.append(escape_token(store.keys[int(held.key[row])]) if at[-1] == MAPVAL_STEP else str(int(held.pos[row])))
        at, row = at[:-1], int(held.parent[row])
    return "".join(f"/{token}" for token in reversed(tokens))


def compared_lengths(decision: Decision) -> dict[str, float]:
    """The two description lengths an exception was selected by: its own, and the cheapest candidate that rejects nothing."""
    entries = decision.resolution.candidates
    selected = next(entry for entry in entries if entry.outcome == decision.resolution.selected)
    widening = [entry.score for entry in entries if not entry.n_rejected and entry.score is not None]
    return {"description_length": float(selected.score), "compared_with": float(min(widening))}  # type: ignore[arg-type]


def flag_rows(
    view: View, positions: Sequence[int] | np.ndarray, ctx: InferenceContext, decision: Decision, *, loosened: Sequence[str] = (),
    variant: Mapping[str, Any] | None = None,
) -> View:  # fmt: skip
    """Make rows of a view Flagged_Items (17.2, 17.3) and return the view without them.

    ``positions`` index the rows of the view, which is of one column. Each item gets one Inference_Report entry
    (17.5): its document, the Path, where the value stands in the document, the Technique with the two description
    lengths compared, and the Constraints the item would have loosened or the Variant it would have added.
    """
    (part,) = view.parts
    chosen = np.unique(np.asarray(positions, dtype=np.int64))
    rows, docs = part.rows[chosen], view.array("doc")[chosen]
    technique = {"technique": EXCEPTIONS, **compared_lengths(decision)}
    for row, doc in zip(rows.tolist(), docs.tolist(), strict=True):
        body: dict[str, Any] = {"document": int(doc), "pointer": pointer_of(view.store, part.column, row), "techniques": [dict(technique)], "loosened": list(loosened)}
        if variant is not None:
            body["variant"] = dict(variant)
        ctx.report.outlier(VALUE, view.path, body)
    view.flags.flag_items(part.column, rows.tolist())
    return view.refreshed()


def flagged_documents(store: ObservationStore, flags: FlagSet) -> set[int]:
    """The Flagged_Documents: every document that is a Flagged_Item or holds one."""
    found = {int(doc) for doc in flags.documents()}
    for column, row in flags.items():
        found.add(int(store.column(column).doc[row]))
    return found


def abandon(ctx: InferenceContext) -> int:
    """Discard every Flagged_Item of the run (17.9): a new, empty ``FlagSet``, no exception candidates from here on,
    and the abandonment recorded with how many items were discarded. Returns that number."""
    discarded = ctx.flags.n_items()
    ctx.report.forget_outliers()
    ctx.flags = FlagSet()
    ctx.exceptions_off = True
    ctx.report.outliers_abandoned(ALL_FLAGGED, discarded)
    return discarded
