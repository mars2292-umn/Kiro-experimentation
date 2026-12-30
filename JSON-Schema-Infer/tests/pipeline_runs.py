"""Whole runs of the pipeline for the property tests: settings, collections, stub Decision_Models, and what a run did.

``run`` calls ``run_pipeline`` with three places a test may reach into:
stub Decision_Models stand in for the bundle's, documents can be flagged as
the Outlier_Detector will flag them (task 48), and the model the
Structure_Analyzer stage returns, after its pass over the Shared_Definitions,
can be changed before the soundness stage sees it. Everything else is the run itself.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Iterable, Mapping, Sequence
from typing import Any, Final
from unittest import mock

import numpy as np
from hypothesis import strategies as st

from jsinfer.config import resources
from jsinfer.config.resources import ResourceReader
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.config.thresholds import ThresholdReader
from jsinfer.core.paths import ROOT
from jsinfer.core.provenance import BASELINE_RULES, ProvenanceRecord, Support, fallback_technique
from jsinfer.core.schema_model import SchemaModel, definition_name, escape_token
from jsinfer.core.views import FlagSet
from jsinfer.decide.context import make_context
from jsinfer.pipeline import infer
from jsinfer.pipeline.infer import Emission, InferenceResult, ValueSource, run_pipeline
from jsinfer.learn.trainer import CROSS_PATH_TECHNIQUES
from jsinfer.robust.outliers import DOCUMENT, KIND, SCORE_THRESHOLD, OutlierDetector
from jsinfer.structure.shared_defs import SharedDefinitionPass
from tests.strategies import document_collections, json_values, schema_object_pointers, setting_values, shared_collections, tagged_objects, variant_collections

JUDGMENTS = {
    "decide.dm_record_map": "record_or_map", "decide.dm_closed_record": "closed_or_open_record", "decide.dm_tuple_list": "tuple_or_list",
    "decide.dm_closed_enum": "closed_or_open_enum", "decide.dm_merge_split": "merge_or_split",
}  # fmt: skip
"""The Decision_Model Technique of each Judgment_Call kind."""

VALID_THRESHOLDS: dict[str, float] = {
    "lsh.keyset_jaccard": 0.5, "dbscan.eps": 0.5, "dbscan.min_samples": 2, "hdbscan.min_cluster_size": 2,
    "cooccur.min_support": 2, "cooccur.min_confidence": 0.8, "tagged.branch_support": 0.2, "exclusion.min_confidence": 0.9,
    "iforest.score": 0.6, "lof.score": 2.0, "lof.n_neighbors": 3, "keys.min_confidence": 0.9, "ind.min_confidence": 0.9, "fd.min_confidence": 0.9,
}  # fmt: skip


PATH_BY_PATH: Final = {TECHNIQUES_PREFIX + technique: False for technique in CROSS_PATH_TECHNIQUES}
"""The settings of a run whose structure is read Path by Path: no Shared_Definition and no recursive one."""

KEEP_ALL: Final = {TECHNIQUES_PREFIX + technique: False for technique in ("robust.isolation_forest", "robust.lof", "robust.mdl_exceptions")}
"""The settings of a run that flags nothing: for a test whose statement is about every document it gave."""


class Model:
    """A stub Decision_Model that always gives the same two probabilities."""

    def __init__(self, first: float, second: float) -> None:
        self.probabilities = (first, second)

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


class Classifier:
    """A stub of the model of the Semantic_Type_Classifier: one semantic type at one probability, whatever the strings.
    A Model_Bundle can hold it: it is pickled by reference to this module."""

    def __init__(self, semantic_type: str, probability: float) -> None:
        self.classes = (semantic_type, "none", "rest")
        self.probabilities = (probability, (1 - probability) / 2, (1 - probability) / 2)

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


def artifact(kind: str) -> str:
    return f"dm.{kind}.synthetic"


MODELS = st.fixed_dictionaries(
    {}, optional={artifact(kind): st.sampled_from([(0.9, 0.1), (0.2, 0.8), (0.5, 0.5)]).map(lambda held: Model(*held)) for kind in JUDGMENTS.values()}
)
"""Stub Decision_Models for a random subset of the Judgment_Call kinds."""


@st.composite
def run_settings(draw: st.DrawFn) -> dict[str, Any]:
    """Valid settings of a small run: random toggles and options, samples small enough to be drawn, one worker, few passes.

    ``output.certify`` is left out: a test that wants the Certificate checked inside the run turns it on itself
    (Property 63), since many tests change a run by hand in ways the check would refuse."""
    held = draw(setting_values())
    values = {name: value for name, value in held.items() if name not in resources.RESOURCES and name not in ("model_bundle", "output.certify")}
    for name in sorted(resources.RESOURCES):
        if name.startswith("sample.") and draw(st.booleans()):
            values[name] = draw(st.integers(1, 5))  # below the number of distinct values or signatures of many Paths
    perm = draw(st.sampled_from([8, 16, 128]))
    return {
        **values, resources.MINHASH_PERM: perm, resources.LSH_BANDS: draw(st.sampled_from([1, 4, 8])), "variants.em_max_iter": draw(st.integers(1, 30)),
        "variants.max_components": draw(st.integers(1, 4)), "ingest.chunk_size": draw(st.integers(1, 60)),
        "soundness.max_passes": draw(st.integers(1, 3)), "workers": 1,
        # At the default share a candidate sets nothing aside among fewer than a hundred values.
        resources.EXCEPTIONS_MAX_SHARE: draw(st.sampled_from([0.01, 0.1, 0.5])), resources.EXCEPTIONS_MAX_FORMS: draw(st.sampled_from([1, 16])),
        resources.IFOREST_N_ESTIMATORS: draw(st.sampled_from([5, 20])), resources.OUTLIERS_HASH_DIMS: draw(st.sampled_from([8, 64])),
    }  # fmt: skip


@st.composite
def _linked(draw: st.DrawFn) -> list[Any]:
    """Two kinds of object, each seen many times, with two fields that only ever come together: groupings and rules to find."""
    kinds = [{"id": 1, "street": "s", "zip": "z"}, {"id": 2}, {"id": "x", "at": True}, {"at": None, "zip": "y", "street": "t"}]
    first, second = draw(st.lists(st.sampled_from(kinds), min_size=2, max_size=2, unique_by=repr))
    documents = [dict(first) for _ in range(draw(st.integers(3, 20)))] + [dict(second) for _ in range(draw(st.integers(3, 20)))]
    return [{"of": document} for document in documents] if draw(st.booleans()) else documents


ODD: Final = (
    {"zzz": [[1], [2]], "yyy": {"a": {"b": 1}}, "more": None}, {"id": "text", "name": "n1", "score": 3}, {"id": 1, "name": "n2", "score": 10**9},
    {"id": 2, "name": None, "score": 1}, {"id": 3, "name": "n3", "score": 2, "at": "not a date"}, [1, 2, 3], "text",
)  # fmt: skip
"""Documents that do not belong among those of ``outlier_collections``: another shape, another type, a number far from the others."""


@st.composite
def outlier_collections(draw: st.DrawFn) -> list[Any]:
    """Many documents of one shape, and one or two that do not belong (Requirement 17)."""
    n = draw(st.integers(10, 45))
    dated = draw(st.booleans())
    documents: list[Any] = [
        {"id": index, "name": f"n{index % 5}", "score": index % 10, **({"at": f"2024-01-{1 + index % 28:02d}"} if dated else {})} for index in range(n)
    ]  # fmt: skip
    for odd in draw(st.lists(st.sampled_from(ODD), min_size=1, max_size=2)):
        documents.insert(draw(st.integers(0, len(documents))), odd)
    return documents


def run_collections() -> st.SearchStrategy[list[Any]]:
    """Document_Collections of at most 50 shallow documents: records, Variants, linked fields, arbitrary values, documents seen several times,
    and documents with one substructure at several Paths, near-duplicates of it, and recursive trees."""
    arbitrary = st.lists(json_values(max_leaves=6, max_depth=2), min_size=1, max_size=12)
    repeated = st.tuples(st.lists(json_values(max_leaves=5, max_depth=1), min_size=1, max_size=5), st.integers(2, 10)).map(lambda held: held[0] * held[1])
    variants = variant_collections(max_objects=12).map(lambda held: held[0])
    tagged = tagged_objects(max_per_value=6).map(lambda held: held[0])
    shared = shared_collections().map(lambda held: held[0])
    return st.one_of(document_collections(max_size=50), _linked(), variants, tagged, arbitrary, repeated, shared, outlier_collections())


def _record_of(keyword: str) -> ProvenanceRecord:
    """A record for a Constraint the test put into the model: a producer that may stand on any keyword."""
    if keyword in BASELINE_RULES:
        return ProvenanceRecord.baseline(keyword, Support(0, 0))
    return ProvenanceRecord(fallback_technique("relaxation"), Support(0, 0), 0.5)


@dataclasses.dataclass
class Run:
    """A finished run and what was seen of it."""

    result: InferenceResult
    emission: Emission
    token: Any  # of the last clean validation pass
    thresholds: dict[str, Any]  # every Learned_Threshold read, by name
    resources: dict[str, Any]  # every Resource_Parameter read, by name


def run(
    documents: Iterable[Any], values: Mapping[str, Any], models: Mapping[str, Any] | None = None, *,
    flagged: Iterable[int] = (), change: Callable[[SchemaModel], None] | None = None, files: Sequence[str] | None = None,
    scores: Mapping[str, Any] | None = None,
) -> Run:  # fmt: skip
    """One run under ``values``. ``models`` are Decision_Models by artifact name that stand in for the bundle's.
    With ``files`` the run reads those inputs, and ``documents`` is not used. ``flagged`` documents are put into
    the run's FlagSet in place of the Outlier_Detector stage; ``scores`` are anomaly scores by Technique that
    stand in for the ones the stage computes, for the Techniques in effect."""
    thresholds_read: dict[str, Any] = {}
    resources_read: dict[str, Any] = {}
    tokens: list[Any] = []
    emissions: list[Emission] = []
    read_threshold, read_resource, share, emit = ThresholdReader.read, ResourceReader.read, SharedDefinitionPass.run, infer.emit_checked

    def threshold(self: Any, name: str) -> Any:
        return thresholds_read.setdefault(name, read_threshold(self, name))

    def resource(self: Any, name: str) -> Any:
        return resources_read.setdefault(name, read_resource(self, name))

    def context(config: Any, bundle: Any, report: Any, **given: Any) -> Any:
        return make_context(config, bundle, report, models, **given)

    def detect(store: Any, ctx: Any) -> None:
        # As the Outlier_Detector does it: a Flagged_Item has its report entry (17.5), which the walk checks.
        flags: FlagSet = ctx.flags
        for index in sorted(flagged):
            flags.flag_document(index)
            ctx.report.outlier(DOCUMENT, ROOT, {"document": int(index), "pointer": "", "techniques": [], "loosened": []})

    def analyzed(self: Any, model: SchemaModel, views: Any, ctx: Any) -> SchemaModel:
        model = share(self, model, views, ctx)
        if change is not None:
            change(model)
            records = {constraint: model.provenance.get(constraint) or _record_of(constraint.keyword) for constraint in model.constraints()}
            model.provenance.clear()
            model.provenance.update(records)
        return model

    def checked(model: Any, token: Any, report: Any, **given: Any) -> bytes:
        tokens.append(token)
        return emit(model, token, report, **given)

    patches = [
        mock.patch.object(ThresholdReader, "read", threshold), mock.patch.object(ResourceReader, "read", resource),
        mock.patch.object(SharedDefinitionPass, "run", analyzed), mock.patch.object(infer, "emit_checked", checked),
    ]  # fmt: skip
    if models is not None:
        patches.append(mock.patch.object(infer, "make_context", context))
    if flagged:
        patches.append(mock.patch.object(infer, "_detect_outliers", detect))
    if scores is not None:
        stub = lambda self, store, ctx: {name: np.asarray(scores[name], dtype=np.float64) for name in SCORE_THRESHOLD if ctx.in_effect(name, KIND)[0]}  # noqa: E731
        patches.append(mock.patch.object(OutlierDetector, "document_scores", stub))
    for patch in patches:
        patch.start()
    try:
        result = run_pipeline(ValueSource(documents) if files is None else files, RunConfiguration.resolve(dict(values)), observers=(emissions.append,))
    finally:
        for patch in reversed(patches):
            patch.stop()
    (token,), (emission,) = tokens, emissions
    return Run(result, emission, token, thresholds_read, resources_read)


# ---------------------------------------------------------------------------
# A reference reading of the design's Constraint table
# ---------------------------------------------------------------------------

_ONE: Final = frozenset({"properties", "additionalProperties", "propertyNames", "items", "not", "contains"})  # a Constraint that holds subschemas
_EACH: Final = frozenset({"prefixItems", "allOf", "anyOf", "oneOf"})
_VALUE: Final = frozenset({
    "type", "enum", "const", "format", "pattern", "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "minLength", "maxLength", "minItems",
    "maxItems", "minProperties", "maxProperties", "uniqueItems", "$ref", "x-latent-type", "x-array-pattern", "x-key", "x-references", "x-functional-dependency",
})  # fmt: skip


def constraint_places(document: Any, pointer: str = "") -> list[str]:
    """The JSON Pointer of every Constraint of an emitted schema document, by the design's table."""
    if isinstance(document, bool):
        return []
    found = []
    for keyword, value in document.items():
        at = f"{pointer}/{keyword}"
        if keyword in _VALUE or keyword in _ONE or keyword in ("prefixItems", "allOf", "patternProperties"):
            found.append(at)
        elif keyword in ("required", "anyOf", "oneOf"):
            found += [f"{at}/{index}" for index in range(len(value))]
        elif keyword == "dependentRequired":
            found += [f"{at}/{escape_token(name)}" for name in value]
        if keyword in _EACH:
            found += [place for index, below in enumerate(value) for place in constraint_places(below, f"{at}/{index}")]
        elif keyword in ("properties", "patternProperties", "$defs"):
            found += [place for name, below in value.items() for place in constraint_places(below, f"{at}/{escape_token(name)}")]
        elif keyword in _ONE or keyword in ("if", "then", "else"):
            found += constraint_places(value, at)
        else:
            assert keyword in (*_VALUE, "required", "dependentRequired", "$schema", "x-provenance"), keyword
    return found


def definition_references(document: Any) -> dict[str, set[str]]:
    """The ``$defs`` entries each entry of a schema document refers to, by name."""
    return {
        name: {definition_name(below["$ref"]) for _, below in schema_object_pointers(body) if "$ref" in below}
        for name, body in document.get("$defs", {}).items()
    }  # fmt: skip


def reaches_itself(name: str, refers: dict[str, set[str]]) -> bool:
    seen: set[str] = set()
    waiting = sorted(refers[name])
    while waiting:
        other = waiting.pop()
        if other == name:
            return True
        if other not in seen:
            seen.add(other)
            waiting += sorted(refers[other])
    return False
