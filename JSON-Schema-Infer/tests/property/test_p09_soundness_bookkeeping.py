"""Property 9: Soundness bookkeeping (Requirements 3.4, 3.6, 3.8).

The Naive_Merge model of a collection accepts every document. Over-tight
Constraints are injected into it, some inside a ``oneOf`` branch, beside an
``anyOf`` or in a ``$defs`` entry, and the soundness stage runs with a small
``soundness.max_passes`` and a hand-built set of flags (task 48 supplies the
detected ones). The counts, the change records, the recomputed Supports and
the bound of the removal loop are checked against counts made here.
"""

from __future__ import annotations

from typing import Any
from unittest import mock

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import JType, jtype
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.schema_model import SchemaModel, SchemaNode, node_from_document, split_pointer
from jsinfer.core.views import FlagSet
from jsinfer.io.emit import SchemaEmitter, emit_checked, model_digest
from jsinfer.io.ingest import DocumentStore
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter as kernel
from jsinfer.pipeline.naive_merge import naive_merge
from jsinfer.pipeline.soundness import recompute_support, run_soundness
from tests.strategies import MDL_OFF, document_collections

TIGHT: list[dict[str, Any]] = [
    {"maximum": -2}, {"exclusiveMinimum": 0}, {"maxLength": 0}, {"minItems": 2}, {"maxProperties": 1}, {"enum": [1, "a"]}, {"const": None},
    {"format": "date"}, {"pattern": "^b"}, {"uniqueItems": True}, {"contains": {"type": "null"}}, {"propertyNames": {"maxLength": 0}},
    {"not": {"type": ["integer", "string"]}}, {"if": {"type": "integer"}, "then": False}, {"dependentRequired": {"a": ["zz", "b"]}},
    {"oneOf": [{"type": "integer", "maximum": 1}, {"type": ["string", "object"], "maxProperties": 0}]}, {"anyOf": [{"type": "null"}, False]},
    {"anyOf": [True], "oneOf": [{"maxLength": 1}, {"type": "number"}]}, {"allOf": [{"type": "string"}, {"$ref": "#/$defs/tight"}]},
    {"oneOf": [{"$ref": "#/$defs/tight"}, {"type": "boolean"}]},
]  # fmt: skip


def tighten(root: SchemaNode, data: st.DataObject) -> None:
    """Add over-tight Constraints to some nodes of a Naive_Merge tree, in place."""
    model = SchemaModel(root)
    nodes = [node for _, node in model.nodes() if node.boolean is None]  # a boolean schema holds no keyword
    if not nodes:
        return
    for _ in range(data.draw(st.integers(1, 3), label="injections")):
        node = data.draw(st.sampled_from(nodes), label="node")
        way = data.draw(st.sampled_from(["keyword", "keyword", "type", "required", "closed", "items", "false"]), label="way")
        if way == "keyword":
            for keyword, value in node_from_document(data.draw(st.sampled_from(TIGHT), label="tight")).kw.items():
                node.kw.setdefault(keyword, value)
        elif way == "type":
            node.kw["type"] = data.draw(st.sampled_from(["null", "integer", "object"]), label="type")
        elif way == "required" and "required" in node.kw:
            node.kw["required"] = sorted({*node.kw["required"], "zz", "a"})
        elif way == "closed" and "properties" in node.kw:
            node.kw["properties"] = dict(list(node.kw["properties"].items())[1:])
            node.kw["additionalProperties"] = SchemaNode(boolean=False)
        elif way == "items" and "items" in node.kw:
            node.kw["items"] = SchemaNode(boolean=False)
        elif way == "false" and node.kw.get("properties"):
            node.kw["properties"][sorted(node.kw["properties"])[0]] = SchemaNode(boolean=False)
    root.kw.setdefault("$defs", {})["tight"] = node_from_document({"type": ["integer", "string", "array"], "maxLength": 1, "maxItems": 1})


def reached(pointer: str, document: Any) -> list[Any] | None:
    """The values at a schema location reached through ``properties`` and ``items`` alone, or ``None`` for another location."""
    values, tokens = [document], split_pointer(pointer)
    while tokens:
        keyword = tokens.pop(0)
        if keyword == "properties":
            name = tokens.pop(0)
            values = [value[name] for value in values if isinstance(value, dict) and name in value]
        elif keyword == "items":
            values = [element for value in values if isinstance(value, list) for element in value]
        else:
            return None
    return values


SPEAKS = {
    "maximum": (JType.INTEGER, JType.NUMBER), "exclusiveMinimum": (JType.INTEGER, JType.NUMBER), "maxLength": (JType.STRING,), "pattern": (JType.STRING,),
    "minItems": (JType.ARRAY,), "items": (JType.ARRAY,), "maxProperties": (JType.OBJECT,), "properties": (JType.OBJECT,), "additionalProperties": (JType.OBJECT,),
}  # fmt: skip


# Feature: json-schema-inference, Property 9: Soundness bookkeeping
@settings(suppress_health_check=[HealthCheck.function_scoped_fixture, HealthCheck.too_slow])
@given(documents=document_collections(), max_passes=st.integers(1, 3), mdl=st.booleans(), data=st.data())
def test_the_soundness_records_add_up(make_ctx: Any, documents: list[Any], max_passes: int, mdl: bool, data: st.DataObject) -> None:
    ctx = make_ctx(RunConfiguration.resolve({"soundness.max_passes": max_passes, **({} if mdl else MDL_OFF), "workers": 1}, None))
    root = naive_merge(documents).root
    tighten(root, data)
    model = SchemaModel(root)
    model.provenance.update({constraint: ProvenanceRecord.baseline("type", Support(0, 0)) for constraint in model.constraints()})
    given_bytes, flags = SchemaEmitter().emit(model), FlagSet()
    flagged = sorted(data.draw(st.sets(st.integers(0, len(documents) - 1), max_size=2), label="flagged"))
    for doc in flagged:
        flags.flag_document(doc)
    kept = [document for index, document in enumerate(documents) if index not in flagged]
    validator = Validator()
    at_first = validator.compile(SchemaEmitter().layout(model)[0])
    failing = [index for index, document in enumerate(documents) if index not in flagged and not validator.is_valid(at_first, document)]

    counted: list[int] = []
    count = kernel.keyword_count
    with mock.patch.object(kernel, "keyword_count", lambda held: counted.append(count(held)) or counted[-1]):
        docs = DocumentStore.of([canonical_bytes(document) for document in documents])
        sound = run_soundness(model, docs, flags, ctx)[0]
    recompute_support(sound.model, docs, flags)

    # Every document that is not flagged validates, the token is that of the model returned, and the model given is as it was.
    at_last = validator.compile(SchemaEmitter().layout(sound.model)[0])
    assert all(validator.is_valid(at_last, document) for document in kept)
    assert sound.token.digest == model_digest(sound.model) and emit_checked(sound.model, sound.token, ctx.report) == SchemaEmitter().emit(sound.model)
    assert SchemaEmitter().emit(model) == given_bytes

    entries = ctx.report.build()["soundness"]
    counts = next(entry for entry in entries if entry["kind"] == "counts")
    assert counts["flagged"] == len(flagged) and counts["validated"] == len(kept) == len(documents) - len(flagged)
    assert counts["failed_first_pass"] == len(failing) <= counts["validated"]
    relaxed = [entry for entry in entries if entry["kind"] == "relaxation"]
    removed = [entry for entry in entries if entry["kind"] == "removed"]
    assert (counts["relaxations"], counts["removals"]) == (len(relaxed), len(removed))
    assert (counts["passes"] == 1) == (not failing) and (not failing) == (not relaxed and not removed)
    for entry in [*relaxed, *removed]:
        assert entry["documents"] and not {*entry["documents"]} & {*flagged}
        assert entry["monotonicity"] == "widening-check" and "before" in entry and ("after" in entry) != entry.get("removed", False)
    assert all(entry["removed"] for entry in removed)

    # The removal loop: at most KeywordCount rounds, each lowering the count.
    assert counts["limit_reached"] == bool(counted) and (counts["limit_reached"] or counts["passes"] <= max_passes)
    if counts["limit_reached"]:
        rounds = counts["passes"] - max_passes
        assert 1 <= rounds <= counted[0] and len(counted) == 1 + 2 * rounds
        assert all(after < before for before, after in zip(counted[1::2], counted[2::2], strict=True))

    # Every Constraint has a record, and its Support is that of the final schema.
    pointers = SchemaEmitter().layout(sound.model)[1]
    assert set(sound.model.provenance) == set(sound.model.constraints())
    for constraint, record in sound.model.provenance.items():
        if constraint.keyword not in ("anyOf", "oneOf"):
            assert record.support.consistent == record.support.total
        owner = pointers[constraint].removesuffix(f"/{constraint.keyword}")
        seen = [reached(owner, document) for document in kept]
        if constraint.item is None and all(values is not None for values in seen):
            kinds = SPEAKS.get(constraint.keyword)
            total = sum(1 for values in seen for value in values or () if kinds is None or jtype(value) in kinds)
            if constraint.keyword in ("type", "enum", "const", "allOf", *SPEAKS):
                assert record.support == Support(total, total)
