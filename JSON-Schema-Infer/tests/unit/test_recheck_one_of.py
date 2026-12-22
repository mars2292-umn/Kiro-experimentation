"""Asking the Kernel again after later passes, and the guard of a run's emission (task 51.7; 5.5, 11.5, 36.7)."""

from __future__ import annotations

import dataclasses
import json
from typing import Any

import pytest

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.report import InferenceError, ReportBuilder
from jsinfer.core.schema_model import ConstraintId, SchemaModel, node_from_document, walk
from jsinfer.core.views import FlagSet
from jsinfer.io.emit import (
    CONVERTED,
    NO_LONGER_DISJOINT,
    REWRITTEN,
    CleanPass,
    SchemaEmitter,
    emit_checked,
    model_digest,
    recheck_one_of,
    unaccepted_one_ofs,
)
from jsinfer.io.ingest import DocumentStore
from jsinfer.pipeline.soundness import FAILS_BRANCHES, run_soundness
from tests.unit.test_soundness import configured


def tagged(value: Any) -> dict[str, Any]:
    return {"type": "object", "properties": {"k": {"const": value}}, "required": ["k"]}


def member(name: str, other: str) -> dict[str, Any]:
    return {"type": "object", "properties": {other: False}, "required": [name]}


RULE = {"form": "oneOf", "members": [["a"], ["b"]], "exactly_one": True}


def model_of(schema: Any, details: dict[str, Any] | None = None) -> SchemaModel:
    """The model of a schema, each Constraint with a record; ``details`` are those of the records of the root's ``oneOf``."""
    model = SchemaModel(node_from_document(schema))
    for constraint in model.constraints():
        model.provenance[constraint] = ProvenanceRecord.baseline("type", Support(0, 0))
        if details is not None and constraint.nid == model.root.nid and constraint.keyword == "oneOf":
            model.provenance[constraint] = dataclasses.replace(model.provenance[constraint], details={**details, "branch": details["members"][constraint.item]})
    return model


def written(model: SchemaModel) -> Any:
    document = SchemaEmitter().layout(model)[0]
    del document["$schema"]
    return document


def test_an_accepted_one_of_is_left_alone() -> None:
    model = model_of({"type": "object", "oneOf": [tagged(1), tagged(2)]})
    before = written(model)
    assert unaccepted_one_ofs(model) == [] and recheck_one_of(model) == [] and written(model) == before


def test_a_branch_that_became_a_reference_falls_back_to_any_of() -> None:
    model = model_of({"type": "object", "oneOf": [{"$ref": "#/$defs/A"}, tagged(2)], "$defs": {"A": tagged(1)}})
    records = [model.provenance[ConstraintId(model.root.nid, "oneOf", index)] for index in range(2)]
    [change] = recheck_one_of(model)
    assert (change.kind, change.pointer) == (CONVERTED, "/oneOf") and change.before == [{"$ref": "#/$defs/A"}, tagged(2)] == change.after
    assert written(model) == {"type": "object", "anyOf": [{"$ref": "#/$defs/A"}, tagged(2)], "$defs": {"A": tagged(1)}}
    # The records of the branches moved with them, and name the change and its reason.
    assert change.constraints == tuple(ConstraintId(model.root.nid, "anyOf", index) for index in range(2))
    for constraint, record in zip(change.constraints, records, strict=True):
        assert model.provenance[constraint].details == {**record.details, "branch_form": {"from": "oneOf", "reason": NO_LONGER_DISJOINT}}
    assert not any(constraint.keyword == "oneOf" for constraint in model.provenance)
    SchemaEmitter().explanation(model, SchemaEmitter().layout(model)[1])  # every Constraint has its record, and no record is left over
    assert recheck_one_of(model) == []


def test_a_reference_inside_a_branch_falls_back_to_any_of() -> None:
    first = {"type": "object", "properties": {"k": {"$ref": "#/$defs/K"}}, "required": ["k"]}
    model = model_of({"type": "object", "oneOf": [first, tagged(2)], "$defs": {"K": {"const": 1}}})
    [change] = recheck_one_of(model)
    assert change.kind == CONVERTED and written(model)["anyOf"] == [first, tagged(2)] and "oneOf" not in written(model)


def test_a_one_of_in_a_definition_and_one_beside_an_any_of() -> None:
    inner = {"type": "object", "oneOf": [tagged(1), {"type": "object"}]}
    model = model_of({"properties": {"p": {"$ref": "#/$defs/D"}}, "$defs": {"D": inner}})
    [change] = recheck_one_of(model)
    assert change.pointer == "/$defs/D/oneOf" and written(model)["$defs"]["D"] == {"type": "object", "anyOf": inner["oneOf"]}
    # Beside an `anyOf` of the same schema object the list goes into a new `allOf` entry, with a record for `allOf`.
    model = model_of({"type": "object", "anyOf": [{"required": ["x"]}, {"required": ["y"]}], "oneOf": [tagged(1), {"type": "object"}]})
    [change] = recheck_one_of(model)
    assert written(model) == {"type": "object", "allOf": [{"anyOf": [tagged(1), {"type": "object"}]}], "anyOf": [{"required": ["x"]}, {"required": ["y"]}]}
    assert change.constraints[-1] == ConstraintId(model.root.nid, "allOf")
    SchemaEmitter().explanation(model, SchemaEmitter().layout(model)[1])


def test_the_branch_form_of_a_rule_is_rewritten_as_not_and_never_as_any_of() -> None:
    schema = {"type": "object", "oneOf": [member("a", "b"), member("b", "a")]}
    assert recheck_one_of(model_of(schema, RULE)) == []
    # One side of a pair is enough for the check: with `b` behind a reference in the first branch alone, the second
    # still forbids the `a` the first requires.
    one_side = [{"type": "object", "properties": {"b": {"$ref": "#/$defs/F"}}, "required": ["a"]}, member("b", "a")]
    assert recheck_one_of(model_of({"type": "object", "oneOf": one_side, "$defs": {"F": False}}, RULE)) == []
    both = [one_side[0], {"type": "object", "properties": {"a": {"$ref": "#/$defs/F"}}, "required": ["b"]}]
    for branches in ([{"$ref": "#/$defs/A"}, member("b", "a")], both):
        model = model_of({"type": "object", "oneOf": branches, "$defs": {"A": member("a", "b"), "F": False}}, RULE)
        [change] = recheck_one_of(model)
        assert (change.kind, change.pointer, change.after) == (REWRITTEN, "/oneOf", {"required": ["a", "b"]})
        document = written(model)
        assert document["not"] == {"required": ["a", "b"]} and "oneOf" not in document and "anyOf" not in document
        record = model.provenance[ConstraintId(model.root.nid, "not")]
        assert record.details["form"] == "not" and record.details["reason"] == NO_LONGER_DISJOINT and change.constraints == (ConstraintId(model.root.nid, "not"),)
        held = {node.nid for _, node in walk(model.root)}
        assert all(constraint.nid in held for constraint in model.provenance)
        SchemaEmitter().explanation(model, SchemaEmitter().layout(model)[1])


def test_the_entry_point_of_a_run_refuses_an_unchecked_one_of() -> None:
    model = model_of({"type": "object", "properties": {"p": {"oneOf": [tagged(1), {"type": "object"}]}}})
    report = ReportBuilder()
    with pytest.raises(InferenceError, match="disjointness check does not accept") as raised:
        emit_checked(model, CleanPass(model_digest(model)), report)
    assert "/properties/p/oneOf" in str(raised.value) and raised.value.stage == "Schema_Emitter"
    # In a `$defs` entry too; and an accepted one is written.
    model = model_of({"$ref": "#/$defs/D", "$defs": {"D": {"oneOf": [tagged(1), {"type": "object"}]}}})
    with pytest.raises(InferenceError, match="/\\$defs/D/oneOf"):
        emit_checked(model, CleanPass(model_digest(model)), ReportBuilder())
    model = model_of({"type": "object", "oneOf": [tagged(1), tagged(2)]})
    assert json.loads(emit_checked(model, CleanPass(model_digest(model)), ReportBuilder()))["oneOf"] == [tagged(1), tagged(2)]


def test_a_loaded_schema_with_an_overlapping_one_of_is_written_as_it_is() -> None:
    schema = {"$schema": "https://json-schema.org/draft/2020-12/schema", "oneOf": [{"type": "object"}, {"required": ["a"]}, True]}
    first = SchemaEmitter().emit(SchemaModel(node_from_document(schema)))
    assert json.loads(first) == schema and SchemaEmitter().emit(SchemaModel(node_from_document(json.loads(first)))) == first


# --- in the soundness stage -----------------------------------------------------------------------


def stage(make_ctx: Any, model: SchemaModel, documents: list[Any]) -> tuple[Any, list[dict[str, Any]], SchemaModel]:
    ctx = make_ctx(configured())
    (sound,) = run_soundness(model, DocumentStore.of([canonical_bytes(document) for document in documents]), FlagSet(), ctx)
    assert unaccepted_one_ofs(sound.model) == [] and sound.token == CleanPass(model_digest(sound.model))
    return written(sound.model), [entry for entry in ctx.report.build()["soundness"] if entry["kind"] == "relaxation"], sound.model


def test_a_failure_at_the_branch_form_of_a_rule_is_answered_by_the_not_form(make_ctx: Any) -> None:
    schema = {"type": "object", "oneOf": [member("a", "b"), member("b", "a")]}
    # A document with neither member fails the `oneOf`; the `not` form accepts it.
    document, [entry], model = stage(make_ctx, model_of(schema, RULE), [{"a": 1}, {"b": 1}, {"c": 1}])
    assert document == {"type": "object", "not": {"required": ["a", "b"]}}
    assert (entry["change"], entry["constraint"], entry["monotonicity"], entry["documents"]) == (REWRITTEN, "/oneOf", "next-pass", [2])
    assert entry["reason"] == FAILS_BRANCHES and entry["before"] == schema["oneOf"] and entry["after"] == {"required": ["a", "b"]}
    [change] = model.provenance[ConstraintId(model.root.nid, "not")].changes
    assert (change.kind, change.monotonicity, change.documents) == (REWRITTEN, "next-pass", (2,))
    # A document with both fails the `not` form in the next pass, which is then relaxed as any other Constraint is.
    document, entries, _ = stage(make_ctx, model_of(schema, RULE), [{"a": 1}, {"b": 1}, {"a": 1, "b": 1}])
    assert entries[0]["change"] == REWRITTEN and len(entries) > 1 and "oneOf" not in document and "anyOf" not in document


def test_the_check_is_asked_again_after_a_relaxation(make_ctx: Any) -> None:
    # The two branches are references, which the check accepts in no pair: the first change of the stage finds it.
    schema = {
        "type": "object", "properties": {"n": {"type": "integer"}}, "oneOf": [{"$ref": "#/$defs/A"}, {"$ref": "#/$defs/B"}],
        "$defs": {"A": tagged(1), "B": tagged(2)},
    }  # fmt: skip
    document, entries, model = stage(make_ctx, model_of(schema), [{"k": 1, "n": 1}, {"k": 2, "n": "x"}])
    assert document["anyOf"] == schema["oneOf"] and "oneOf" not in document
    converted = [entry for entry in entries if entry["change"] == CONVERTED]
    assert len(converted) == 1 and converted[0]["reason"] == NO_LONGER_DISJOINT and converted[0]["monotonicity"] == "widening-check"
    assert model.provenance[ConstraintId(model.root.nid, "anyOf", 0)].changes[-1].kind == CONVERTED
