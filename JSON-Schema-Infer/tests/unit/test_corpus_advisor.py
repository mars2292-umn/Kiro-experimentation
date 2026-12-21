"""The Corpus_Advisor: where it suggests, what it accepts, and how a suggestion is resolved (tasks 50.2 to 50.4)."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import KIND_SPECIFIC_CONFIDENCE, Support
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.corpus.advisor import CONDITIONS, NAME_SUGGEST, CorpusAdvisor, constraint_label, failed_condition, field_of, in_kernel_fragment
from jsinfer.corpus.index import FieldCounts, IndexedSchema, Suggestion, indexed_schema
from jsinfer.decide.context import MISSING_MODEL, MISSING_THRESHOLD, make_context
from jsinfer.io.load import load_schema
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.inferrer import ValueInferrer
from tests.conftest import write_bundle, write_corpus_bundle
from tests.strategies import MDL_OFF

EMAIL, CUSTOMER = ("email",), ("customer",)
SHOP = {
    "properties": {
        "email": {"format": "email"},
        "customer": {"properties": {"email": {"format": "idn-email", "maxLength": 254}}},
        "id": {"format": "hostname"},
        "name": {"minLength": 1, "maxLength": 255},
        "n": {"minimum": 0, "maximum": 100},
        "code": {"pattern": "^(?:[A-Z]{2}[0-9]+)$(?!\\n)"},
        "state": {"enum": ["on", "off"]},
    }
}  # fmt: skip
CRM = {"properties": {"Email": {"format": "email", "maxLength": 254}, "e_mail": {"format": "email"}, "id": {"type": "string"}, "state": {"enum": ["on", "off"]}}}
UUIDS = ["123e4567-e89b-12d3-a456-426614174000", "00000000-0000-4000-8000-000000000001", "9f8e7d6c-5b4a-4321-8fed-cba987654321"] * 4
NAMES = ["ann", "bob", "carol", "dave", "eve", "frank", "gil", "hana", "ines", "jo", "kai", "lu"]
ENUM_OFF = {"techniques.values.enum_estimation": False}


def held(schema_id: str, document: Any) -> IndexedSchema:
    return indexed_schema(schema_id, "fixture", load_schema(document), 8, 1000)


SCHEMAS = [held("shop", SHOP), held("crm", CRM)]


def context(directory: Path, cut: float | None = 0.0, schemas: list[IndexedSchema] | None = None, **settings: Any) -> Any:
    bundle = write_corpus_bundle(directory / f"bundle-{len(list(directory.iterdir()))}", SCHEMAS if schemas is None else schemas, cut)
    return make_context(RunConfiguration.resolve(settings), ModelBundle.open(bundle))


def at(values: list[Any], *keys: str) -> View:
    """The view of a Path below nested objects, one document per value."""
    documents = values
    for key in reversed(keys):
        documents = [{key: value} for value in documents]
    view = root_view(build_store(documents, 3), FlagSet())
    for key in keys:
        view = view.child_key(key)
    return view


def offers(ctx: Any, view: View) -> list[tuple[str, Any, float]]:
    return [(offer.keyword, offer.value, offer.confidence) for offer in ctx.advisor.suggest(view, ctx)]


def rejected(ctx: Any) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["rejected"] if entry["kind"] == "suggestion"]


def decisions(ctx: Any, kind: str) -> list[dict[str, Any]]:
    return [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == kind]


def infer(ctx: Any, view: View) -> tuple[dict[str, Any], dict[str, Any]]:
    found = ValueInferrer().infer_scalar(view, ctx)
    return node_to_document(found.node), found.records


# --- 50.2 where a suggestion is made --------------------------------------------------------------


def test_the_field_of_a_path_is_its_last_key_and_the_key_before_it() -> None:
    assert field_of(at(["x"], "emailAddress").path) == (("email", "address"), None)
    assert field_of(at(["x"], "Customer", "e-mail").path) == (("e", "mail"), ("customer",))
    below_elements = root_view(build_store([{"customers": [{"email": "x"}]}], 3), FlagSet()).child_key("customers").elements().child_key("email")
    assert field_of(below_elements.path) == (EMAIL, ("customers",))  # the nearest object-key step before it
    assert field_of(()) is None


def test_a_name_with_and_without_a_matching_parent_context(tmp_path: Path) -> None:
    ctx = context(tmp_path)
    # `email`, `Email`: two definitions with no context, both `format: email`, one `maxLength`.
    assert offers(ctx, at(["x"], "EMAIL")) == [("format", "email", 1.0), ("maxLength", 254, 0.5)]
    # Below `customer` one definition has that context, and it alone counts.
    assert offers(ctx, at(["x"], "customer", "email")) == [("format", "idn-email", 1.0), ("maxLength", 254, 1.0)]
    # No definition of `email` has the context `order`: every definition of the name counts, whatever its context.
    assert offers(ctx, at(["x"], "order", "email")) == [("format", "email", 2 / 3), ("maxLength", 254, 2 / 3), ("format", "idn-email", 1 / 3)]
    assert offers(ctx, at(["x"], "unheard_of")) == []


def test_a_path_ending_in_an_element_or_a_map_wildcard_gets_no_suggestion(tmp_path: Path) -> None:
    ctx = context(tmp_path)
    root = root_view(build_store([{"email": ["a@b.example"], "name": {"email": "a@b.example"}}], 3), FlagSet())
    assert offers(ctx, root.child_key("email")) != []
    assert offers(ctx, root.child_key("email").elements()) == [] and offers(ctx, root.child_key("email").elements(0)) == []
    assert offers(ctx, root.child_key("name").child_map()) == [] and offers(ctx, root) == []
    _, records = infer(ctx, root.child_key("email").elements())
    assert records["format"].technique == "values.format" and rejected(ctx) == [] and decisions(ctx, "suggestion") == []


def test_an_excluded_schema_identifier_changes_the_counts(tmp_path: Path) -> None:
    ctx = context(tmp_path, **{"corpus.exclude_ids": ["crm"]})
    assert ctx.advisor.exclude == {"crm"}
    assert offers(ctx, at(["x"], "email")) == [("format", "email", 1.0)]
    assert offers(ctx, at(["x"], "order", "email")) == [("format", "email", 0.5), ("format", "idn-email", 0.5), ("maxLength", 254, 0.5)]  # a tie, in keyword order
    assert offers(context(tmp_path, **{"corpus.exclude_ids": ["crm", "shop"]}), at(["x"], "email")) == []


# --- 50.3 the five conditions --------------------------------------------------------------------


def test_one_case_for_each_failed_condition(tmp_path: Path) -> None:
    validator = Validator()
    emails = at(["a@b.example", "c@d.example", "a@b.example"], "email")
    fine = Suggestion("format", "email", 0.5, 1, 2)
    assert failed_condition(fine, emails, validator, 0.5) is None and failed_condition(fine, emails, validator, None) is None
    assert failed_condition(fine, emails, validator, 0.51) == ("confidence", 0)
    assert failed_condition(fine, emails.subset(np.zeros(len(emails), dtype=bool)), validator, 0.5) == ("values", 0)
    assert failed_condition(fine, at(["a@b.example", 3], "email"), validator, 0.5) == ("type", 0)
    assert failed_condition(Suggestion("minimum", 0, 1.0, 1, 1), at([1, 2.5, "3"], "n"), validator, 0.5) == ("type", 0)
    assert failed_condition(fine, at(["a@b.example", "nobody", "nobody", "x"], "email"), validator, 0.5) == ("validator", 3)
    assert failed_condition(Suggestion("pattern", "^a", 1.0, 1, 1), at(["ab", "ba"], "code"), validator, 0.5) == ("validator", 1)
    assert failed_condition(Suggestion("maximum", 2, 1.0, 1, 1), at([1, 2, 2.5, 7], "n"), validator, 0.5) == ("validator", 2)
    # `enum` applies to every type; an array or an object is a value it is not compared with.
    assert failed_condition(Suggestion("enum", ["on", 1], 1.0, 1, 1), at(["on", 1.0, "on"], "state"), validator, 0.5) is None
    assert failed_condition(Suggestion("enum", ["on", 1], 1.0, 1, 1), at(["on", None, ["on"], {}], "state"), validator, 0.5) == ("validator", 3)
    # A keyword outside the Kernel_Fragment that every value satisfies fails the last condition; a Constraint that does not compile fails the fourth.
    assert not in_kernel_fragment("multipleOf") and in_kernel_fragment("format") and CONDITIONS[-1] == "keyword"
    assert failed_condition(Suggestion("multipleOf", 1, 1.0, 1, 1), at([1, 2], "n"), validator, 0.5) == ("keyword", 0)
    assert failed_condition(Suggestion("multipleOf", 2, 1.0, 1, 1), at([1, 2], "n"), validator, 0.5) == ("validator", 1)
    assert failed_condition(Suggestion("pattern", "(", 1.0, 1, 1), at(["a", "b"], "code"), validator, 0.5) == ("validator", 2)


def test_a_rejected_suggestion_is_listed_with_its_condition(tmp_path: Path) -> None:
    other = IndexedSchema("m", "hand", FieldCounts({(None, ("n",)): 2}, {(None, ("n",), ("multipleOf", "1")): 2, (None, ("n",), ("maximum", "5")): 1}))
    ctx = context(tmp_path, 0.6, [*SCHEMAS, other], **ENUM_OFF)
    found, records = infer(ctx, at([3, 4, 5, 6, 7, 8, 9, 10], "n"))
    # Of the three definitions of `n`: `multipleOf: 1` in two, `minimum: 0`, `maximum: 100` and `maximum: 5` in one each.
    order = lambda entries: sorted(entries, key=str)  # noqa: E731 - the report has its own order
    assert order(rejected(ctx)) == order([
        {"kind": "suggestion", "path": "$.n", "candidate": {"multipleOf": 1}, "reason": "keyword",
         "details": {"technique": NAME_SUGGEST, "confidence": 2 / 3, "condition": "keyword"}},
        *(
            {"kind": "suggestion", "path": "$.n", "candidate": {keyword: value}, "reason": "confidence",
             "details": {"technique": NAME_SUGGEST, "confidence": 1 / 3, "condition": "confidence"}}
            for keyword, value in (("minimum", 0), ("maximum", 5), ("maximum", 100))
        ),
    ])  # fmt: skip
    assert "multipleOf" not in found and all(record.technique != NAME_SUGGEST for record in records.values())

    low = context(tmp_path, 0.0, [*SCHEMAS, other], **ENUM_OFF)
    infer(low, at([3, 4, 5, 6, 7, 8, 9, 10], "n"))
    entry = next(entry for entry in rejected(low) if entry["candidate"] == {"maximum": 5})
    assert entry["reason"] == "validator" and entry["details"] == {"technique": NAME_SUGGEST, "confidence": 1 / 3, "condition": "validator", "rejected_values": 5}

    strings = context(tmp_path, **ENUM_OFF)
    found, _ = infer(strings, at(["a", "b", "c", "d"] * 3, "n"))
    assert {(entry["candidate"].popitem()[0], entry["reason"]) for entry in rejected(strings)} == {("minimum", "type"), ("maximum", "type")}
    assert "minimum" not in found and "maximum" not in found


# --- 50.3 resolving ------------------------------------------------------------------------------


@pytest.mark.parametrize("settings", [{}, MDL_OFF], ids=["decide.mdl on", "decide.mdl off"])
def test_a_suggested_format_competes_with_a_detected_format(tmp_path: Path, settings: dict[str, bool]) -> None:
    """Every UUID is a host name too. `string_constraint` is resolved in bits whatever the state of `decide.mdl` (28.7),
    and the detected Format, which fewer strings satisfy, is the shorter description."""
    ctx = context(tmp_path, **settings)
    found, records = infer(ctx, at(UUIDS, "id"))
    assert found["format"] == "uuid" and records["format"].technique == "values.format" and records["format"].resolution.method == "mdl"
    (decision,) = decisions(ctx, "string_constraint")
    assert [(c["technique"], c["outcome"]) for c in decision["candidates"]] == [("values.format", "format: uuid"), (NAME_SUGGEST, "format: hostname")]
    assert decision["candidates"][0]["score"] < decision["candidates"][1]["score"]
    # `id` has two definitions, one with the Format.
    assert rejected(ctx) == [
        {"kind": "suggestion", "path": "$.id", "candidate": {"format": "hostname"}, "reason": "not selected", "details": {"technique": NAME_SUGGEST, "confidence": 0.5}}
    ]


def test_a_suggested_format_without_a_competitor_is_emitted_with_its_confidence(tmp_path: Path) -> None:
    documents = ["ann@a.example", "bob@b.example", "cy@c.example", "di@d.example"] * 3
    state = {"techniques.values.format": False, "techniques.values.latent_type": False, "techniques.values.pattern": False, **ENUM_OFF}
    ctx = context(tmp_path, **state)
    found, records = infer(ctx, at(documents, "order", "email"))
    record = records["format"]
    # The Value_Inferrer's own length bounds stay away from a Format; the suggested `maxLength` is a Constraint of its own.
    assert found == {"type": ["string"], "format": "email", "maxLength": 254}
    assert (record.technique, record.support, record.confidence) == (NAME_SUGGEST, Support(12, 12), 2 / 3)
    assert (records["maxLength"].technique, records["maxLength"].confidence) == (NAME_SUGGEST, 2 / 3) and NAME_SUGGEST in KIND_SPECIFIC_CONFIDENCE
    (decision,) = decisions(ctx, "string_constraint")
    assert decision["selected"] == "format: email" and [c["outcome"] for c in decision["candidates"]] == ["format: email", "format: idn-email"]
    assert [(constraint_label(*next(iter(entry["candidate"].items()))), entry["reason"]) for entry in rejected(ctx)] == [("format: idn-email", "not selected")]

    disabled = context(tmp_path, **state, **{"techniques.corpus.name_suggest": False})
    found, records = infer(disabled, at(documents, "order", "email"))
    assert "format" not in found and rejected(disabled) == [] and decisions(disabled, "suggestion") == []
    assert NAME_SUGGEST not in str(disabled.report.build())


def test_a_suggested_pattern_outside_the_fragment_is_marked(tmp_path: Path) -> None:
    """The fragment holds the anchored form the Pattern induction writes; most Patterns of real schemas are outside it."""
    look = IndexedSchema("p", "hand", FieldCounts({(None, ("code",)): 1}, {(None, ("code",), ("pattern", '"^(?=[A-Z])[A-Z0-9]+$"')): 1}))
    state = {"techniques.values.format": False, "techniques.values.latent_type": False, "techniques.values.pattern": False, **ENUM_OFF}
    for schemas, pattern, inside in (([look], "^(?=[A-Z])[A-Z0-9]+$", False), (SCHEMAS, "^(?:[A-Z]{2}[0-9]+)$(?!\\n)", True)):
        ctx = context(tmp_path, schemas=schemas, **state)
        found, records = infer(ctx, at(["AB12", "CD345", "EF6", "GH78"] * 3, "code"))
        assert found["pattern"] == pattern and records["pattern"].technique == NAME_SUGGEST and records["pattern"].confidence == 1.0
        assert records["pattern"].details.get("pattern_fragment", True) is inside


def test_an_accepted_max_length_beside_a_bound_candidate(tmp_path: Path) -> None:
    state = {"techniques.values.pattern": False, **ENUM_OFF}
    ctx = context(tmp_path, **state)
    found, records = infer(ctx, at(NAMES, "name"))
    # The observed lengths give `minLength: 2` and no `maxLength`. In bits the tighter `minLength` wins; the suggested `maxLength` has no other.
    assert (found["minLength"], found["maxLength"]) == (2, 255)
    assert (records["minLength"].technique, records["maxLength"].technique) == ("values.bounds", NAME_SUGGEST)
    assert (records["maxLength"].support, records["maxLength"].confidence, records["maxLength"].resolution.method) == (Support(12, 12), 1.0, "mdl")
    by_keyword = {entry["details"]["keyword"]: entry for entry in decisions(ctx, "suggestion")}
    assert [(c.get("technique"), c["outcome"]) for c in by_keyword["minLength"]["candidates"]] == [(NAME_SUGGEST, "minLength: 1"), (None, "minLength: 2")]
    assert by_keyword["minLength"]["selected"] == "minLength: 2" and by_keyword["maxLength"]["selected"] == "maxLength: 255"
    assert [c["outcome"] for c in by_keyword["maxLength"]["candidates"]] == ["maxLength: 255"]
    assert rejected(ctx) == [
        {"kind": "suggestion", "path": "$.name", "candidate": {"minLength": 1}, "reason": "not selected", "details": {"technique": NAME_SUGGEST, "confidence": 1.0}}
    ]

    # Without description lengths the candidate of a Technique goes before the analyzer's own.
    by_priority = context(tmp_path, **state, **MDL_OFF)
    found, records = infer(by_priority, at(NAMES, "name"))
    assert (found["minLength"], found["maxLength"]) == (1, 255) and records["minLength"].technique == NAME_SUGGEST
    assert records["minLength"].resolution.method == "priority"
    assert rejected(by_priority) == [
        {"kind": "suggestion", "path": "$.name", "candidate": {"minLength": 2}, "reason": "not selected", "details": {"technique": "values.bounds"}}
    ]
    # Every emitted Constraint accepts every value.
    whole = Validator().compile(found)
    assert all(Validator().is_valid(whole, name) for name in NAMES)


def test_a_suggestion_of_the_constraint_the_path_has_is_nothing_to_choose(tmp_path: Path) -> None:
    ctx = context(tmp_path, **ENUM_OFF)
    found, records = infer(ctx, at(list(range(3, 40)), "n"))
    assert (found["minimum"], found["maximum"]) == (0, 40) and records["minimum"].technique == "values.bounds"
    assert [entry["details"]["keyword"] for entry in decisions(ctx, "suggestion")] == ["maximum"]
    assert [entry["candidate"] for entry in rejected(ctx)] == [{"maximum": 100}]


# --- 50.4 the fallbacks --------------------------------------------------------------------------


def test_without_an_index_or_a_valid_threshold_nothing_is_suggested(tmp_path: Path, make_ctx) -> None:
    emails = at(["ann@a.example", "bob@b.example"] * 6, "order", "email")
    no_index = make_ctx(None, write_bundle(tmp_path / "no-index", thresholds={"corpus.suggest_min_confidence": {"value": 0.5}}))
    assert no_index.in_effect(NAME_SUGGEST, "suggestion") == no_index.in_effect(NAME_SUGGEST, "string_constraint") == (False, MISSING_MODEL)
    spoiled = write_corpus_bundle(tmp_path / "spoiled", SCHEMAS, 0.5)
    (spoiled / "corpus" / "index.sqlite").write_bytes(b"not the bytes of the manifest")
    assert make_ctx(None, spoiled).in_effect(NAME_SUGGEST, "suggestion") == (False, MISSING_MODEL)
    for cut in (None, 1.5):
        ctx = context(tmp_path, cut)
        assert ctx.in_effect(NAME_SUGGEST, "suggestion") == (False, MISSING_THRESHOLD)
        assert isinstance(ctx.advisor, CorpusAdvisor) and ctx.advisor.suggest(emails, ctx) == [] and ctx.advisor.accepted(emails, ctx) == []
    for ctx in (no_index, make_ctx(None, spoiled), make_ctx()):
        assert ctx.advisor.suggest(emails, ctx) == [] and ctx.advisor.lookup(emails.path) == []
        infer(ctx, emails)
        assert rejected(ctx) == [] and decisions(ctx, "suggestion") == []
    entries = [(e["name"], e["technique"], e["kind"], e["reason"]) for e in no_index.report.build()["substitutions"]]
    assert ("corpus.index", NAME_SUGGEST, "suggestion", "missing") in entries
