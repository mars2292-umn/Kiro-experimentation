"""Whole runs of the pipeline for the property tests: settings, collections, stub Decision_Models, and what a run did.

``run`` calls ``run_pipeline`` with three places a test may reach into:
stub Decision_Models stand in for the bundle's, documents can be flagged as
the Outlier_Detector will flag them (task 48), and the model the
Structure_Analyzer returns can be changed before the soundness stage sees
it. Everything else is the run itself.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Callable, Iterable, Mapping, Sequence
from typing import Any, Final
from unittest import mock

import numpy as np
from hypothesis import strategies as st

from jsinfer.config import registry, resources
from jsinfer.config.resources import ResourceReader
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import ThresholdReader
from jsinfer.core.provenance import BASELINE_RULES, ProvenanceRecord, Support, fallback_technique
from jsinfer.core.schema_model import SchemaModel, escape_token
from jsinfer.core.views import FlagSet
from jsinfer.decide.context import make_context
from jsinfer.pipeline import infer
from jsinfer.pipeline.infer import Emission, InferenceResult, ValueSource, run_pipeline
from jsinfer.structure.analyzer import StructureAnalyzer
from tests.strategies import document_collections, json_values, setting_values, variant_collections

JUDGMENTS = {
    "decide.dm_record_map": "record_or_map", "decide.dm_closed_record": "closed_or_open_record", "decide.dm_tuple_list": "tuple_or_list",
    "decide.dm_closed_enum": "closed_or_open_enum", "decide.dm_merge_split": "merge_or_split",
}  # fmt: skip
"""The Decision_Model Technique of each Judgment_Call kind."""

VALID_THRESHOLDS: dict[str, float] = {
    "lsh.keyset_jaccard": 0.5, "dbscan.eps": 0.5, "dbscan.min_samples": 2, "hdbscan.min_cluster_size": 2,
    "cooccur.min_support": 2, "cooccur.min_confidence": 0.8,
}  # fmt: skip


class Model:
    """A stub Decision_Model that always gives the same two probabilities."""

    def __init__(self, first: float, second: float) -> None:
        self.probabilities = (first, second)

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


def artifact(kind: str) -> str:
    return f"dm.{kind}.synthetic"


MODELS = st.fixed_dictionaries(
    {}, optional={artifact(kind): st.sampled_from([(0.9, 0.1), (0.2, 0.8), (0.5, 0.5)]).map(lambda held: Model(*held)) for kind in JUDGMENTS.values()}
)
"""Stub Decision_Models for a random subset of the Judgment_Call kinds."""


def judgments_implemented() -> Any:
    """A patch under which the Decision_Model Techniques are registered as implemented, and so on by default (task 32)."""
    specs = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) if id in JUDGMENTS else spec for id, spec in registry.TECHNIQUES.items()}
    return mock.patch.object(registry, "TECHNIQUES", specs)


@st.composite
def run_settings(draw: st.DrawFn) -> dict[str, Any]:
    """Valid settings of a small run: random toggles and options, samples small enough to be drawn, one worker, few passes."""
    with judgments_implemented():
        held = draw(setting_values())
    values = {name: value for name, value in held.items() if name not in resources.RESOURCES and name != "model_bundle"}
    for name in sorted(resources.RESOURCES):
        if name.startswith("sample.") and draw(st.booleans()):
            values[name] = draw(st.integers(1, 5))  # below the number of distinct values or signatures of many Paths
    perm = draw(st.sampled_from([8, 16, 128]))
    return {
        **values, resources.MINHASH_PERM: perm, resources.LSH_BANDS: draw(st.sampled_from([1, 4, 8])), "variants.em_max_iter": draw(st.integers(1, 30)),
        "variants.max_components": draw(st.integers(1, 4)), "ingest.chunk_size": draw(st.integers(1, 60)),
        "soundness.max_passes": draw(st.integers(1, 3)), "workers": 1,
    }  # fmt: skip


@st.composite
def _linked(draw: st.DrawFn) -> list[Any]:
    """Two kinds of object, each seen many times, with two fields that only ever come together: groupings and rules to find."""
    kinds = [{"id": 1, "street": "s", "zip": "z"}, {"id": 2}, {"id": "x", "at": True}, {"at": None, "zip": "y", "street": "t"}]
    first, second = draw(st.lists(st.sampled_from(kinds), min_size=2, max_size=2, unique_by=repr))
    documents = [dict(first) for _ in range(draw(st.integers(3, 20)))] + [dict(second) for _ in range(draw(st.integers(3, 20)))]
    return [{"of": document} for document in documents] if draw(st.booleans()) else documents


def run_collections() -> st.SearchStrategy[list[Any]]:
    """Document_Collections of at most 50 shallow documents: records, Variants, linked fields, arbitrary values, and documents seen several times."""
    arbitrary = st.lists(json_values(max_leaves=6, max_depth=2), min_size=1, max_size=12)
    repeated = st.tuples(st.lists(json_values(max_leaves=5, max_depth=1), min_size=1, max_size=5), st.integers(2, 10)).map(lambda held: held[0] * held[1])
    variants = variant_collections(max_objects=12).map(lambda held: held[0])
    return st.one_of(document_collections(max_size=50), _linked(), variants, arbitrary, repeated)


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
) -> Run:  # fmt: skip
    """One run under ``values``. ``models`` are Decision_Models by artifact name; without them the Techniques stay as registered.
    With ``files`` the run reads those inputs, and ``documents`` is not used."""
    thresholds_read: dict[str, Any] = {}
    resources_read: dict[str, Any] = {}
    tokens: list[Any] = []
    emissions: list[Emission] = []
    read_threshold, read_resource, analyze, emit = ThresholdReader.read, ResourceReader.read, StructureAnalyzer.infer, infer.emit_checked

    def threshold(self: Any, name: str) -> Any:
        return thresholds_read.setdefault(name, read_threshold(self, name))

    def resource(self: Any, name: str) -> Any:
        return resources_read.setdefault(name, read_resource(self, name))

    def context(config: Any, bundle: Any, report: Any, **given: Any) -> Any:
        return make_context(config, bundle, report, models, **given)

    def detect(store: Any, ctx: Any) -> None:
        flags: FlagSet = ctx.flags
        for index in flagged:
            flags.flag_document(index)

    def analyzed(self: Any, view: Any, ctx: Any) -> SchemaModel:
        model = analyze(self, view, ctx)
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
        mock.patch.object(StructureAnalyzer, "infer", analyzed), mock.patch.object(infer, "emit_checked", checked),
    ]  # fmt: skip
    if models is not None:
        patches += [judgments_implemented(), mock.patch.object(infer, "make_context", context)]
    if flagged:
        patches.append(mock.patch.object(infer, "_detect_outliers", detect))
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
    "maxItems", "minProperties", "maxProperties", "uniqueItems", "$ref", "x-latent-type",
})  # fmt: skip


def constraint_places(document: Any, pointer: str = "") -> list[str]:
    """The JSON Pointer of every Constraint of an emitted schema document, by the design's table."""
    if isinstance(document, bool):
        return []
    found = []
    for keyword, value in document.items():
        at = f"{pointer}/{keyword}"
        if keyword in _VALUE or keyword in _ONE or keyword in ("prefixItems", "allOf"):
            found.append(at)
        elif keyword in ("required", "anyOf", "oneOf"):
            found += [f"{at}/{index}" for index in range(len(value))]
        elif keyword == "dependentRequired":
            found += [f"{at}/{escape_token(name)}" for name in value]
        if keyword in _EACH:
            found += [place for index, below in enumerate(value) for place in constraint_places(below, f"{at}/{index}")]
        elif keyword in ("properties", "$defs"):
            found += [place for name, below in value.items() for place in constraint_places(below, f"{at}/{escape_token(name)}")]
        elif keyword in _ONE or keyword in ("if", "then", "else"):
            found += constraint_places(value, at)
        else:
            assert keyword in (*_VALUE, "required", "dependentRequired", "$schema", "x-provenance"), keyword
    return found
