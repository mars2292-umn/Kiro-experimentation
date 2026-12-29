"""Property 48: Technique isolation (Requirements 26.10, 28.2, 28.4, 28.11, 28.12).

A drawn configuration is changed by a drawn set of toggles over the Techniques
registered as implemented; the Decision_Models are stubs. The toggles respect the prerequisites. The run is then read back:
the report's decisions, and every Provenance_Record of the schema.

A Technique that is disabled may be named in a fallback indicator and nowhere
else. The reason a fallback indicator gives is ``disabled`` when every serving
Technique is, or ``withheld`` when the collection itself refuted a candidate
(Document_Support), which the entry then lists.

With pattern induction disabled no induced Pattern is emitted, and where the
step would have run its entry records the Fallback_Behavior, naming the
Technique and ``disabled``.

With ``groups.fpgrowth_slim`` and ``groups.bmf`` both disabled no Field_Group
entry is emitted and every ``field_groups`` entry records the
Fallback_Behavior, which selects no groups. With one of them disabled no
record and no entry names it, and the entry is resolved among no groups and
what the other retains.

With ``rules.decision_trees`` disabled no branch is constrained by a
Discriminator, no record names the Technique, and every ``discriminator``
entry records the Fallback_Behavior, which selects no Discriminator.

With ``rules.exclusion`` disabled no ``not`` and no ``oneOf`` branch of an
Exclusion_Rule is emitted, no record names the Technique, and every
``exclusion_rule`` entry records the Fallback_Behavior, which selects no
rule.

With ``structure.shared_defs`` disabled every ``$defs`` entry refers to
itself, and no ``shared_definition`` entry is recorded. With
``structure.recursion`` disabled no ``$defs`` entry reaches itself through
references. With both disabled the schema holds no ``$defs``. No record and no
entry names either while it is disabled. The grouping they make over a
union of sites or levels is recorded as a ``variant_grouping`` entry under
their own name, and is not a decision of the Variant Techniques.

With ``structure.hybrid_record_map`` disabled no object schema is partitioned:
none holds ``patternProperties``, and none holds ``properties`` beside a
schema under ``additionalProperties``. No record names the Technique, and
every ``record_map_partition`` entry records the Fallback_Behavior, which
partitions nothing. The Technique is never on without its prerequisite
``decide.mdl``.

The three robustness Techniques (Requirement 17) are toggled with the others,
on collections part of which hold documents that do not belong. With all
three disabled the report holds no Flagged_Item. With Isolation Forest and
Local Outlier Factor disabled no whole document is flagged, with MDL
exception encoding disabled no value is, and the entry of a Flagged_Item names
no disabled Technique. ``document_outlier`` is recorded once, at the root
Path, and it and every ``value_exception`` entry record the Fallback_Behavior
while no Technique that serves the kind is enabled.
"""

from __future__ import annotations

import dataclasses
import json
from collections import Counter
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.core.provenance import to_json
from jsinfer.decide.context import every_answer, make_context
from jsinfer.learn.bundle import ModelBundle
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, definition_references, reaches_itself, run, run_collections, run_settings
from tests.strategies import schema_object_pointers

IMPLEMENTED = sorted(name for name, spec in registry.TECHNIQUES.items() if spec.implemented)
PATTERN = "values.pattern"
GROUPS = ("groups.fpgrowth_slim", "groups.bmf")
TREES = "rules.decision_trees"
EXCLUSION = "rules.exclusion"
SHARED = "structure.shared_defs"
RECURSION = "structure.recursion"
HYBRID = "structure.hybrid_record_map"
SCORES = ("robust.isolation_forest", "robust.lof")
EXCEPTIONS = "robust.mdl_exceptions"
WITH_A_CONSTRAINT = ("record_or_map", "tuple_or_list")
"""The kinds whose Fallback_Behavior leads to a Constraint, ``properties`` or ``items``: one for each Variant it holds for."""


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p48")) / "bundle", thresholds=full))


def toggled(states: dict[str, bool], flipped: list[str]) -> dict[str, bool]:
    """The new state of each flipped Technique, and of each that loses a prerequisite by it."""
    after = {**states, **{name: not states[name] for name in flipped}}
    while broken := [name for name, on in after.items() if on and not all(after[needed] for needed in registry.TECHNIQUES[name].prerequisites)]:
        after.update(dict.fromkeys(broken, False))
    return {name: on for name, on in after.items() if on != states[name]}


def named(held: Any) -> Iterator[str]:
    """Every registered Technique id a record or an entry holds outside its fallback indicators."""
    if isinstance(held, dict):
        for key, value in held.items():
            if key != "fallback":
                yield from named(value)
    elif isinstance(held, list):
        for value in held:
            yield from named(value)
    elif isinstance(held, str) and held in registry.TECHNIQUES:
        yield held


# Feature: json-schema-inference, Property 48: Technique isolation
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, flipped=st.lists(st.sampled_from(IMPLEMENTED), unique=True))
def test_a_toggle_reaches_its_own_technique_only_and_a_disabled_one_takes_no_part(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], flipped: list[str]
) -> None:  # fmt: skip
    values = {**values, "model_bundle": bundle}
    before = RunConfiguration.resolve(values)
    changes = toggled(dict(before.techniques), flipped)
    after = before.with_flags({TECHNIQUES_PREFIX + name: on for name, on in changes.items()})
    assert {name: on for name, on in after.techniques.items() if name not in changes} == {
        name: on for name, on in before.techniques.items() if name not in changes
    }
    assert dataclasses.replace(after, techniques=before.techniques) == before
    # Being in effect follows the Technique's own state, and that of its serving gate.
    contexts = [make_context(config, models=models) for config in (before, after)]  # type: ignore[arg-type]
    answers = [every_answer(ctx.in_effect, ctx.registry) for ctx in contexts]
    for technique, kind in answers[0]:
        if technique not in changes and registry.serving_gate(technique, kind) not in changes:
            assert answers[0][technique, kind] == answers[1][technique, kind], (technique, kind)

    result = run(documents, after.settings(), models).result
    in_effect = make_context(after, ModelBundle.open(bundle), models=models).in_effect  # as the run found it, with its own Model_Bundle
    states = result.config.techniques
    assert states == after.techniques
    disabled = {name for name, on in states.items() if not on}
    off = {
        kind for kind, spec in registry.DECISION_POINTS.items()
        if not any(states[name] and states.get(registry.serving_gate(name, kind) or name) for name in spec.serving)
    }  # fmt: skip

    def check_fallback(kind: str, held: dict[str, Any] | None, withheld: bool) -> None:
        assert held == {"technique": registry.decision_point(kind).serving[0], "reason": "withheld" if withheld else "disabled"}

    fallen: Counter[str] = Counter()
    withheld_at: dict[str, set[bool]] = {}
    for entry in result.report["decisions"]:
        assert not disabled & set(named(entry)), entry
        kind, details = entry["kind"], entry["details"]
        if details.get("step") == "pattern induction":
            # The pattern-selection decision: by description length while the Technique is on, its Fallback_Behavior while it is off.
            assert kind == "string_constraint" and (entry["method"] == "fallback") == (PATTERN in disabled)
            if PATTERN in disabled:
                assert entry["selected"] == "none" and details["fallback"]["reason"] == "disabled"
                # The indicator names the kind's first serving Technique where none of them is in effect, which is also so
                # where one is on and the Model_Bundle lacks what it needs (the Corpus_Index of `corpus.name_suggest`).
                serving = registry.decision_point(kind).serving
                assert details["fallback"]["technique"] == (serving[0] if not any(in_effect(name, kind)[0] for name in serving) else PATTERN)
        if kind == "field_groups":
            # Selected among no groups and the retained sets while a Technique is on, the Fallback_Behavior while both are off.
            assert (entry["method"] == "fallback" and "candidates" in entry and entry["selected"] == "none") == disabled.issuperset(GROUPS), entry
            if disabled.issuperset(GROUPS):
                assert details["fallback"] == {"technique": GROUPS[0], "reason": "disabled"} and kind in off
            else:
                offering = {candidate.get("technique") for candidate in entry["candidates"]} - {None}
                assert offering and offering <= set(GROUPS) - disabled
                # What each Technique in effect found is under its id, and a disabled one has no part in the entry.
                assert {name for name in GROUPS if name in details} == set(GROUPS) - disabled
        if kind == "discriminator":
            # Compared by description length while the Technique is on; where no candidate may compete nothing is selected and no fallback is named.
            if TREES in disabled:
                assert (entry["method"], entry["selected"]) == ("fallback", "none") and kind in off
                assert details == {"fallback": {"technique": TREES, "reason": "disabled"}}
            else:
                assert "fallback" not in details and details["candidates"] and (entry["method"] == "mdl") == (entry["selected"] != "none")
        if kind == "exclusion_rule":
            # Judged by description length and by the Confidence while the Technique is on; its Fallback_Behavior while it is off.
            if EXCLUSION in disabled:
                assert (entry["method"], entry["selected"]) == ("fallback", "none") and kind in off
                assert details == {"fallback": {"technique": EXCLUSION, "reason": "disabled"}}
            else:
                assert "fallback" not in details and details["members"] and entry["method"] in ("mdl", "priority")
        if kind == "record_map_partition":
            # Compared with the cheaper pure encoding while the Technique is on; its Fallback_Behavior while it is off.
            if HYBRID in disabled:
                assert (entry["method"], entry["selected"]) == ("fallback", "no_partition") and kind in off
                assert details == {"fallback": {"technique": HYBRID, "reason": "disabled"}}
            else:
                assert "fallback" not in details and entry["method"] == "mdl" and details["replaces"] in ("record", "map")
        if kind == "variant_grouping" and "origin" in details:
            # The grouping of a union of sites or recursion levels: made by the cross-Path Technique that asked, whatever the Variant Techniques are.
            assert entry["method"] == "priority" and entry["selected"] == details["origin"] and details["origin"] in (SHARED, RECURSION)
        elif kind in off:
            assert entry["method"] == "fallback" and "cutoff" not in entry, entry
            assert entry["selected"] == registry.decision_point(kind).fallback(None)
            check_fallback(kind, details.get("fallback"), "withheld" in details)
            fallen[kind] += 1
            withheld_at.setdefault(kind, set()).add("withheld" in details)

    # Flagged_Items (17.6 to 17.8): none of a disabled Technique, and the two kinds record their Fallback_Behaviors.
    items = result.report["outliers"]["items"]
    for item in items:
        assert not disabled & {reason["technique"] for reason in item["techniques"]}, item
        assert item["kind"] == ("value" if {reason["technique"] for reason in item["techniques"]} == {EXCEPTIONS} else "document"), item
    assert not disabled >= {*SCORES, EXCEPTIONS} or (items == [] and "abandoned" not in result.report["outliers"])
    assert not disabled >= set(SCORES) or not [item for item in items if item["kind"] == "document"]
    assert EXCEPTIONS not in disabled or not [item for item in items if item["kind"] == "value"]
    (outlier,) = [entry for entry in result.report["decisions"] if entry["kind"] == "document_outlier"]
    assert outlier["path"] == "$" and (outlier["method"] == "fallback") == ("fallback" in outlier["details"])
    assert ("document_outlier" in off) == (disabled >= set(SCORES)) and ("value_exception" in off) == (EXCEPTIONS in disabled)
    assert EXCEPTIONS in disabled or not [entry for entry in result.report["decisions"] if entry["kind"] == "value_exception" and entry["method"] == "fallback"]

    assert result.schema is not None
    recorded: Counter[str] = Counter()
    for record in map(to_json, result.schema.provenance.values()):
        assert not disabled & set(named(record)), record
        assert PATTERN not in disabled or not record.get("details", {}).get("pattern_fragment")  # no induced Pattern
        assert not disabled.issuperset(GROUPS) or "group" not in record.get("details", {})  # no Field_Group entry
        assert TREES not in disabled or "discriminator" not in record.get("details", {})  # no branch of a Discriminator
        assert EXCLUSION not in disabled or "expected_copresence" not in record.get("details", {})  # no Exclusion_Rule
        kind = record["technique"].removeprefix("fallback:")
        if kind in off and "resolution" in record:
            assert record["resolution"]["method"] == "fallback"
            assert (record["fallback"]["reason"] == "withheld") in withheld_at[kind]
            check_fallback(kind, record["fallback"], record["fallback"]["reason"] == "withheld")
            recorded[kind] += 1
    for kind in WITH_A_CONSTRAINT:
        assert recorded[kind] >= fallen[kind]
    refers = definition_references(json.loads(result.schema_bytes))
    if SHARED in disabled:
        # The only definitions there are then are those of recursion: each refers to itself, and nothing was compared for extraction.
        assert all(name in refers[name] for name in refers), refers
        assert not [entry for entry in result.report["decisions"] + result.report["rejected"] if entry["kind"] == "shared_definition"]
    assert states["decide.mdl"] or HYBRID in disabled
    if HYBRID in disabled:
        for pointer, node in schema_object_pointers(json.loads(result.schema_bytes)):
            assert "patternProperties" not in node, pointer
            assert "properties" not in node or not isinstance(node.get("additionalProperties"), dict), pointer
    if RECURSION in disabled:
        assert not [name for name in refers if reaches_itself(name, refers)], refers
    if EXCLUSION in disabled:
        # The only `not` there is then is the one in the fallback branch of a Tagged_Union, on its Discriminator.
        assert all(len(tokens) > 2 and tokens[-3] == "properties" for pointer in result.pointers.values() for tokens in [pointer.split("/")] if tokens[-1] == "not")  # noqa: PLR2004
        # A `oneOf` there is then holds Variant or Tagged_Union branches (5.5, 10.7), and none the branch form of a rule.
        assert not [record for record in json.loads(result.explanation_bytes)["records"].values() if record.get("details", {}).get("form") == "oneOf"]
