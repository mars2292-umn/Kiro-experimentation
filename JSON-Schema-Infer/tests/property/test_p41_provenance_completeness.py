"""Property 41: Provenance completeness (Requirements 4.1, 4.7, 7.1, 15.8, 26.1, 26.2, 26.13).

The Constraints of the emitted document are enumerated here by the design's
table, and each must have exactly one record. The Support of every record is
compared with a count made here, which walks the documents along the emitted
document and asks a Validator of the test's own which branch accepts what.

In some runs over-tight Constraints are put into the model, so that records
of relaxed and of newly made Constraints are read as well; those schemas hold
keywords the count does not know, and only the form of their records is
checked. A stub Closed-or-Open-Record Decision_Model closes Records in part
of the runs.

The count follows a ``$ref`` into the ``$defs`` entry it names, so a Constraint
of an entry counts the values of every site that refers to it, a ``$ref``
those of its own site, and an entry nothing refers to none. The collections
with one substructure at several Paths and with recursive trees give the
entries, and the over-tight runs add one that nothing refers to. The entry of
the report that extracts a definition stands at the Path of its first site,
and names its sites by pointers that hold a ``$ref`` to it.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.core.provenance import KIND_SPECIFIC_CONFIDENCE, to_json
from jsinfer.core.schema_model import definition_name, definition_ref, escape_token, split_pointer
from jsinfer.io.validator import Validator
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, constraint_places, run, run_collections, run_settings
from tests.property.test_p09_soundness_bookkeeping import tighten
from tests.strategies import schema_object_pointers

STATISTICS = ("n", "S_obs", "f1", "f2", "good_turing", "chao1")


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p41")) / "bundle", thresholds=full))


def kind_of(value: Any) -> str:
    if value is None or isinstance(value, bool):
        return "other"
    return {str: "string", int: "number", float: "number", list: "array", dict: "object"}[type(value)]


SPEAKS = {
    "string": ("format", "pattern", "minLength", "maxLength", "x-latent-type"), "number": ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"),
    "object": ("properties", "patternProperties", "additionalProperties", "required", "dependentRequired", "minProperties", "maxProperties"),
    "array": ("items", "prefixItems", "minItems", "maxItems"),
}  # fmt: skip


class Count:
    """The values each schema object of a document is evaluated on, by the object's pointer and the kind of value."""

    def __init__(self, validator: Validator, defs: dict[str, Any]) -> None:
        self.validator, self.defs, self.seen = validator, defs, {}  # type: ignore[var-annotated]

    def accepts(self, branch: Any, value: Any) -> bool:
        """Whether a subschema of the document accepts a value; its references are those of the document."""
        whole = {"$defs": self.defs, **branch} if isinstance(branch, dict) and self.defs else branch
        return self.validator.is_valid(self.validator.compile(whole), value)

    def visit(self, schema: Any, value: Any, at: str, where: str = "", skip: frozenset[str] = frozenset()) -> None:
        """Count a value, at the pointer ``where`` of its document; the values at the ``skip`` pointers (the document's
        Flagged_Items) and beneath them are not counted."""
        if where in skip:
            return
        kinds = self.seen.setdefault(at, {})
        kinds[kind_of(value)] = kinds.get(kind_of(value), 0) + 1
        if isinstance(schema, bool):
            return
        if "$ref" in schema:  # the entry is evaluated on the values of every site that refers to it
            name = definition_name(schema["$ref"])
            self.visit(self.defs[name], value, f"/$defs/{escape_token(name)}", where, skip)
        for index, branch in enumerate(schema.get("anyOf", [])):
            if self.accepts(branch, value):
                self.visit(branch, value, f"{at}/anyOf/{index}", where, skip)
        if isinstance(value, dict):
            for key, member in value.items():
                below = f"{where}/{escape_token(key)}"
                if "propertyNames" in schema:  # the keys are what a key Constraint is evaluated on
                    self.visit(schema["propertyNames"], key, f"{at}/propertyNames")
                matched = [pattern for pattern in schema.get("patternProperties", {}) if self.validator.matches_pattern(pattern, key)]
                if key in schema.get("properties", {}):
                    self.visit(schema["properties"][key], member, f"{at}/properties/{escape_token(key)}", below, skip)
                elif matched:  # a partitioned object: its Map entries are those the Pattern matches
                    for pattern in matched:
                        self.visit(schema["patternProperties"][pattern], member, f"{at}/patternProperties/{escape_token(pattern)}", below, skip)
                elif "additionalProperties" in schema:
                    self.visit(schema["additionalProperties"], member, f"{at}/additionalProperties", below, skip)
        if isinstance(value, list):
            prefix = schema.get("prefixItems", [])
            for index, element in enumerate(value):
                if index < len(prefix):
                    self.visit(prefix[index], element, f"{at}/prefixItems/{index}", f"{where}/{index}", skip)
                elif "items" in schema:
                    self.visit(schema["items"], element, f"{at}/items", f"{where}/{index}", skip)

    def support(self, pointer: str) -> dict[str, Any]:
        """The Support of the Constraint at a pointer: every value counted is consistent, except under a branch."""
        owner, last = pointer.rsplit("/", 1)
        if owner.endswith(("/required", "/dependentRequired", "/anyOf")) and (owner.endswith("/dependentRequired") or last.isdigit()):
            owner, last = owner.rsplit("/", 1)
        kinds = self.seen.get(owner, {})
        total = next((kinds.get(kind, 0) for kind, keywords in SPEAKS.items() if last in keywords), sum(kinds.values()))
        if last == "propertyNames":  # its Support counts the keys, as the Constraint inside it does
            total = sum(self.seen.get(pointer, {}).values())
        consistent = sum(self.seen.get(pointer, {}).values()) if last == "anyOf" else total
        return {"consistent": consistent, "total": total, "ratio": consistent / total if total else 1.0}


def keyword_of(pointer: str) -> str:
    """The keyword of a Constraint a Baseline_Rule may have made: the last token, or the one before an index of ``required``."""
    *_, owner, last = pointer.split("/")
    return owner if owner == "required" and last.isdigit() else last


# Feature: json-schema-inference, Property 41: Provenance completeness
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, tight=st.integers(0, 3).map(lambda drawn: drawn == 0), data=st.data())
def test_every_constraint_has_one_sound_record(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], tight: bool, data: st.DataObject
) -> None:  # fmt: skip
    done = run(documents, {**values, "model_bundle": bundle}, models, change=(lambda model: tighten(model.root, data)) if tight else None)
    result = done.result
    assert result.schema is not None
    places = constraint_places(json.loads(result.schema_bytes))
    records = {result.pointers[constraint]: to_json(record) for constraint, record in result.schema.provenance.items()}
    assert len(set(places)) == len(places) == len(result.schema.provenance) and sorted(records) == sorted(places)

    enabled = result.config.techniques
    markers = [f"fallback:{kind}" for kind in registry.decision_point_kinds()]
    for pointer, record in records.items():
        producer, support = record["technique"], record["support"]
        if producer in ("baseline:type", "baseline:required"):
            assert keyword_of(pointer) == producer.removeprefix("baseline:") and "fallback" not in record and "resolution" not in record
        else:
            assert producer in markers or enabled[producer]
        assert 0 <= support["consistent"] <= support["total"] and 0 <= record["confidence"] <= 1
        assert support["ratio"] == (support["consistent"] / support["total"] if support["total"] else 1.0)
        method = record.get("resolution", {}).get("method")
        if method in (None, "priority", "fallback") and producer not in KIND_SPECIFIC_CONFIDENCE:
            assert record["confidence"] == (support["consistent"] + 1) / (support["total"] + 2)
        if method in ("mdl", "decision_model"):
            assert all("score" in candidate for candidate in record["resolution"]["candidates"])
    document = json.loads(result.schema_bytes)
    defs = document.get("$defs", {})
    referred = {definition_name(below["$ref"]) for _, below in schema_object_pointers(document) if "$ref" in below}
    assert referred <= set(defs)
    for pointer, record in records.items():
        tokens = split_pointer(pointer)
        if tokens[0] == "$defs" and tokens[1] not in referred:  # an entry nothing refers to is evaluated on nothing
            assert (record["support"]["consistent"], record["support"]["total"]) == (0, 0), pointer
    # A definition is extracted at the Path of its first site, and its sites are named by pointers that refer to it.
    for entry in result.report["decisions"]:
        if entry["kind"] == "shared_definition" and entry["selected"] == "extracted":
            details = entry["details"]
            assert entry["path"] == details["site_paths"][0] and details["definition"] in defs and len(details["sites"]) >= 2  # noqa: PLR2004
            if not tight:
                assert all(result.schema.resolve(site).kw["$ref"] == definition_ref(details["definition"]) for site in details["sites"])
    if tight:
        return

    # Every Support, against the count made here.
    count = Count(Validator(), defs)
    # A Support is counted on what the schema was inferred from: not a Flagged_Item (a document, or a value and what it holds).
    skipped: dict[int, set[str]] = {}
    for item in result.report["outliers"]["items"]:
        skipped.setdefault(item["document"], set()).add(item["pointer"])
    for index, value in enumerate(documents):
        count.visit(document, value, "", "", frozenset(skipped.get(index, ())))
    assert {pointer: record["support"] for pointer, record in records.items()} == {pointer: count.support(pointer) for pointer in places}

    # The outcome of every Judgment_Call stands on the Constraint it led to, and the statistics on every Closed_Enum.
    for pointer, record in records.items():
        owner, last = pointer.rsplit("/", 1)
        parts = owner.split("/")
        if len(parts) > 1 and parts[-1] in ("properties", "patternProperties", "dependentRequired", "required", "anyOf"):
            continue  # a property or an entry that happens to be named like a keyword
        details = record.get("details", {})
        here = result.schema.resolve(pointer)
        # A partitioned object holds its fields beside a Map part, and both stand on the partition decision.
        schema_for_the_rest = f"{owner}/additionalProperties" in records and result.schema.resolve(f"{owner}/additionalProperties").boolean is None
        hybrid = f"{owner}/properties" in records and (f"{owner}/patternProperties" in records or schema_for_the_rest)
        if last == "properties":
            assert details["judgment"] == ("hybrid" if hybrid else "record")
        elif last == "patternProperties":
            assert hybrid and details["judgment"] == "hybrid" and list(here) == [details["pattern"]]
        elif last == "additionalProperties":
            assert details["judgment"] == ("closed" if here.boolean is False else "hybrid" if hybrid else "map")
        elif last in ("prefixItems", "items"):
            assert details["judgment"] == ("tuple" if f"{owner}/prefixItems" in records else "list")
        elif last in ("enum", "const") and "discriminator" in details:
            # The value set of a Tagged_Union branch: the Discriminator's decision stands on it, not a Closed_Enum's.
            assert record["technique"] == "rules.decision_trees" and "branch" in details
        elif last in ("enum", "const"):
            assert all(name in details for name in STATISTICS) and details["outcome"] == "closed" and details["technique"] == record["technique"]
    # A Path judged open under the enum estimation is reported with its statistics.
    rejected = {entry["path"]: entry["details"] for entry in result.report["rejected"] if entry["kind"] == "enum"}
    for entry in result.report["decisions"]:
        if entry["kind"] == "closed_or_open_enum" and entry["selected"] == "open" and enabled["values.enum_estimation"]:
            assert all(name in rejected[entry["path"]] for name in STATISTICS)
