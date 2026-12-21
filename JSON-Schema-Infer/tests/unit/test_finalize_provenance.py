"""Provenance finalization (tasks 26.1 and 26.2): Supports over the final schema, default Confidences, one sound record per Constraint."""

from __future__ import annotations

from dataclasses import replace
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from tests.strategies import MDL_OFF
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP
from jsinfer.core.provenance import (
    CandidateScore,
    ProvenanceError,
    ProvenanceRecord,
    Resolution,
    Support,
    check_records,
    fallback_technique,
    laplace,
)
from jsinfer.core.report import InferenceError
from jsinfer.core.sampling import SampleInfo
from jsinfer.core.schema_model import ConstraintId, SchemaModel, node_from_document
from jsinfer.core.views import FlagSet
from jsinfer.io.emit import SchemaEmitter, model_digest
from jsinfer.io.ingest import DocumentStore
from jsinfer.pipeline import infer
from jsinfer.pipeline.infer import ValueSource, run_pipeline
from jsinfer.pipeline.soundness import finalize_provenance

INTEGER, STRING = {"type": "integer"}, {"type": "string"}
PLAIN = ProvenanceRecord(fallback_technique("relaxation"), Support(0, 0), 0.5)


def model_of(schema: Any) -> SchemaModel:
    model = SchemaModel(node_from_document(schema))
    for constraint in model.constraints():
        baseline = constraint.keyword in ("type", "required")
        model.provenance[constraint] = ProvenanceRecord.baseline(constraint.keyword, Support(0, 0)) if baseline else PLAIN
    return model


def finalized(schema: Any, documents: list[Any], flags: FlagSet | None = None, **given: Any) -> dict[str, ProvenanceRecord]:
    """The records by pointer after finalization."""
    model = schema if isinstance(schema, SchemaModel) else model_of(schema)
    digest = model_digest(model)
    finalize_provenance(model, DocumentStore.of([canonical_bytes(document) for document in documents]), flags or FlagSet(), **given)
    assert model_digest(model) == digest  # only Provenance_Records change
    return {pointer: model.provenance[constraint] for constraint, pointer in SchemaEmitter().layout(model)[1].items()}


def supports(records: dict[str, ProvenanceRecord]) -> dict[str, tuple[int, int]]:
    return {pointer: (record.support.consistent, record.support.total) for pointer, record in records.items()}


# --- 26.1 Supports ---------------------------------------------------------------------------------


def test_the_support_of_a_required_entry_is_the_objects() -> None:
    seen = supports(finalized({"properties": {"a": {**STRING, "maxLength": 3}}, "required": ["a"]}, [{"a": "x"}, {"a": "y", "b": 1}, 5]))
    assert seen == {"/properties": (2, 2), "/required/0": (2, 2), "/properties/a/type": (2, 2), "/properties/a/maxLength": (2, 2)}


def test_a_branch_counts_every_value_it_accepts_when_branches_overlap() -> None:
    schema = {"anyOf": [{**INTEGER, "minimum": 2}, {"type": ["integer", "string"]}]}
    records = finalized(schema, [1, 2, 3, "a"])
    assert supports(records) == {"/anyOf/0": (2, 4), "/anyOf/1": (4, 4), "/anyOf/0/type": (2, 2), "/anyOf/0/minimum": (2, 2), "/anyOf/1/type": (4, 4)}
    assert records["/anyOf/0"].confidence == laplace(2, 4) == 0.5


def test_constraints_under_not_count_nothing_and_those_under_if_what_they_see() -> None:
    schema = {"not": {"type": "null"}, "if": {**INTEGER, "minimum": 5}, "then": {"maximum": 9}}
    assert supports(finalized(schema, [1, 7, "a"])) == {"/not": (3, 3), "/not/type": (0, 0), "/if/type": (3, 3), "/if/minimum": (2, 2), "/then/maximum": (1, 1)}


def test_a_shared_definition_counts_every_referencing_site_and_an_unused_one_nothing() -> None:
    schema = {"properties": {"a": {"$ref": "#/$defs/d"}, "b": {"items": {"$ref": "#/$defs/d"}}}, "$defs": {"d": INTEGER, "unused": STRING}}
    seen = supports(finalized(schema, [{"a": 1, "b": [2, 3]}, {"b": [4]}]))
    assert seen["/$defs/d/type"] == (4, 4) and seen["/$defs/unused/type"] == (0, 0)
    assert seen["/properties/a/$ref"] == (1, 1) and seen["/properties/b/items/$ref"] == (3, 3)


def test_the_constraint_inside_property_names_shares_its_record_over_the_keys() -> None:
    model = model_of({"propertyNames": {"pattern": "^[a-z]$"}})
    names = model.root.kw["propertyNames"]
    del model.provenance[ConstraintId(names.nid, "pattern")]  # the key constraint has one record
    records = finalized(model, [{"a": 1, "b": 2}, {"a": 3}, 4])
    assert records["/propertyNames"] == records["/propertyNames/pattern"] and records["/propertyNames"].support == Support(3, 3)


def test_a_document_with_a_flagged_value_counts_what_holds_without_it() -> None:
    """Such a document is not validated, so what is left of it may violate a Constraint."""
    flags = FlagSet()
    flags.flag_item((MAPVAL_STEP,), 1)  # the second document's "a"
    flags.flag_item((MAPVAL_STEP, ELEM_STEP), 1)  # the "x" in the third document's "b"
    schema = {
        "properties": {"a": INTEGER, "b": {"prefixItems": [INTEGER, STRING, INTEGER], "items": False, "minItems": 3}, "c": {"maximum": 1}}, "required": ["a"],
    }  # fmt: skip
    seen = supports(finalized(schema, [{"a": 1}, {"a": "odd"}, {"a": 2, "b": [1, "x", 3]}, {"a": 3, "c": 1}], flags))
    assert seen["/required/0"] == (4, 4) and seen["/properties/a/type"] == (3, 3)  # the flagged member's key is held, its value is not counted
    assert seen["/properties/b/prefixItems"] == seen["/properties/b/items"] == seen["/properties/b/minItems"] == (1, 1)
    flags = FlagSet()
    flags.flag_item((MAPVAL_STEP,), 0)
    schema = {"properties": {"a": INTEGER, "c": {"maximum": 1}}, "required": ["c"]}
    seen = supports(finalized(schema, [{"a": "odd", "c": 5}, {"c": 1}, {"a": 1, "c": 0}], flags))
    assert seen["/properties/c/maximum"] == (2, 3) and seen["/properties"] == (2, 3) and seen["/required/0"] == (3, 3)


def test_covered_documents_chunks_and_workers() -> None:
    schema, documents = {"anyOf": [INTEGER, STRING]}, [1, "a", 2, "b", 3] * 4
    assert supports(finalized(schema, documents, indices=[0, 1, 2]))["/anyOf/0"] == (2, 3)
    assert finalized(schema, documents, chunk_size=3, workers=2) == finalized(schema, documents)


def test_which_confidences_follow_the_support() -> None:
    def resolved(method: str, scores: tuple[float | None, float | None], technique: str = "values.bounds") -> ProvenanceRecord:
        candidates = tuple(CandidateScore(None, o, s) for o, s in zip("xy", scores, strict=True))
        return ProvenanceRecord(technique, Support(0, 0), 0.25, resolution=Resolution(method, "x", candidates))

    for record, kept in (
        (resolved("mdl", (1.0, 2.0)), True), (resolved("decision_model", (0.9, 0.1)), True), (resolved("priority", (None, None), "rules.cooccurrence"), True),
        (resolved("priority", (None, None)), False), (resolved("fallback", (None, None), fallback_technique("bound")), False), (PLAIN, False),
    ):  # fmt: skip
        model = model_of({"maximum": 5})
        model.provenance[ConstraintId(model.root.nid, "maximum")] = replace(record, sample=SampleInfo(2, 3))
        held = finalized(model, [1, 2, 3])["/maximum"]
        assert held.confidence == (0.25 if kept else laplace(3, 3)) and held.support == Support(3, 3) and held.sample == SampleInfo(2, 3)


# --- 26.2 one record per Constraint ----------------------------------------------------------------


def test_a_missing_and_an_orphan_record_are_errors() -> None:
    model = model_of({"type": "integer", "maximum": 5})
    del model.provenance[ConstraintId(model.root.nid, "maximum")]
    with pytest.raises(ProvenanceError, match="1 of 2 Constraints have no Provenance_Record.*maximum"):
        finalized(model, [1])
    for orphan in (ConstraintId(-1, "type"), "minimum"):
        model = model_of({"type": "integer"})
        model.provenance[orphan if isinstance(orphan, ConstraintId) else ConstraintId(model.root.nid, orphan)] = PLAIN
        with pytest.raises(ProvenanceError, match="belong to no emitted Constraint"):
            finalized(model, [1])


def test_a_record_that_says_what_it_may_not_is_an_error() -> None:
    def checked(keyword: str, record: ProvenanceRecord, **given: Any) -> None:
        check_records({ConstraintId(1, keyword): record}, **given)

    def resolution(method: str, *scores: float | None) -> Resolution:
        return Resolution(method, "0", tuple(CandidateScore("values.bounds", str(i), score) for i, score in enumerate(scores)))

    sound = ProvenanceRecord("values.bounds", Support(1, 1), 0.9, resolution=resolution("mdl", 1.0, 2.0))
    checked("maximum", sound)
    checked("type", ProvenanceRecord.baseline("type", Support(2, 3)))
    for keyword, record, message in (
        ("maximum", ProvenanceRecord.baseline("type", Support(1, 1)), "baseline:type produces no 'maximum'"),
        ("type", ProvenanceRecord.baseline("required", Support(1, 1)), "baseline:required produces no 'type'"),
        ("type", replace(ProvenanceRecord.baseline("type", Support(1, 1)), confidence=0.5), "Laplace"),
        ("maximum", replace(sound, resolution=resolution("mdl", 1.0, None)), "has no score"),
        ("maximum", replace(sound, resolution=resolution("decision_model", 1.5, 0.1)), "no probability"),
        ("maximum", replace(sound, confidence=laplace(1, 1), resolution=resolution("priority", 1.0, None)), "compares no scores"),
    ):
        with pytest.raises(ProvenanceError, match=message):
            checked(keyword, record)
    with pytest.raises(ProvenanceError, match="names values.bounds, which is disabled"):
        checked("maximum", sound, enabled=lambda technique: technique != "values.bounds")


def test_a_provenance_error_fails_the_run_in_the_soundness_stage(monkeypatch: pytest.MonkeyPatch, empty_bundle: Path) -> None:
    analyze = infer.StructureAnalyzer.infer

    def forgetful(self: Any, view: Any, ctx: Any) -> SchemaModel:
        model = analyze(self, view, ctx)
        model.provenance.popitem()
        return model

    monkeypatch.setattr(infer.StructureAnalyzer, "infer", forgetful)
    with pytest.raises(InferenceError) as caught:
        run_pipeline(ValueSource([{"a": 1}]), RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle)}))
    assert caught.value.stage == "Soundness" and isinstance(caught.value.__cause__, ProvenanceError)


def test_an_enum_names_the_estimation_when_mdl_is_off(empty_bundle: Path) -> None:
    config = RunConfiguration.resolve({"workers": 1, "model_bundle": str(empty_bundle), **MDL_OFF})
    result = run_pipeline(ValueSource([{"a": "xy"[i % 2]} for i in range(30)]), config)
    records = {result.pointers[constraint]: record for constraint, record in result.schema.provenance.items()}  # type: ignore[union-attr]
    assert records["/properties/a/enum"].technique == "values.enum_estimation"
