"""Property 19: Emitted rules hold and are irredundant (Requirements 9.5, 9.6, 11.5, 11.6, 12.6, 12.7, 12.8).

This file holds the Co_Occurrence_Rule clauses. The Exclusion_Rule clauses are
added by task 45, and the ``x-key``, ``x-references``,
``x-functional-dependency`` and ``uniqueItems`` clauses by task 56.

Variants with planted implications, cycles and required fields go through
mining, the Support filter, selection, reduction and emission, with the MDL
selection Technique on and off and Model_Bundles that hold hand-set
thresholds. What was selected is read from the Inference_Report. The rules
to emit for it are computed again here, from the definition: the fields that
reach each other by selected rules are one set, each set gives one
code-point cycle, and between two sets a rule is kept when no third set lies
between them.

Where Field_Groups meet the rules (task 43), a Variant with planted groups
and planted implications goes through both steps. The cliques of the
selected groups count as given: no rule repeats one, the rules with
``required`` and the cliques derive every selected rule, none follows from
the rest, and a set of mutually implying fields that no group touches still
gives its one code-point cycle.
"""

from __future__ import annotations

import itertools
import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import SchemaNode, node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.deps.cooccurrence import add_dependencies, given_entries, reduce_rules
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure import field_groups
from jsinfer.structure.nodes import Built
from tests.conftest import write_bundle
from tests.strategies import group_objects, implication_objects

Pairs = set[tuple[str, str]]
MIN_SUPPORTS, MIN_CONFIDENCES = (1, 2, 4), (0.0, 0.7, 0.8)


@pytest.fixture(scope="module")
def bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[tuple[int, float], ModelBundle]:
    directory = Path(tmp_path_factory.mktemp("p19"))
    held = {}
    for number, (support, confidence) in enumerate(itertools.product(MIN_SUPPORTS, MIN_CONFIDENCES)):
        values = {"cooccur.min_support": {"value": support}, "cooccur.min_confidence": {"value": confidence}}
        held[(support, confidence)] = ModelBundle.open(write_bundle(directory / str(number), thresholds=values))
    return held


def closure(pairs: Pairs) -> Pairs:
    """Every pair of different fields the rules connect, by joining pairs until nothing is added."""
    held = set(pairs)
    while True:
        more = {(a, d) for a, b in held for c, d in held if b == c} - held
        if not more:
            return {(a, b) for a, b in held if a != b}
        held |= more


def reference(selected: Pairs) -> Pairs:
    """The canonical subset: one code-point cycle per set of equivalent fields, and the rules no third set stands between."""
    implied = closure(selected)
    fields = {name for pair in selected for name in pair}
    sets = {frozenset({a} | {b for b in fields if (a, b) in implied and (b, a) in implied}) for a in fields}
    wanted: Pairs = set()
    for held in sets:
        ordered = sorted(held)
        if len(ordered) > 1:
            wanted |= {(name, ordered[(at + 1) % len(ordered)]) for at, name in enumerate(ordered)}
        for other in sets - {held}:
            if (min(held), min(other)) in implied and not any(
                (min(held), min(third)) in implied and (min(third), min(other)) in implied for third in sets - {held, other}
            ):
                wanted.add((min(held), min(other)))
    return wanted


# Feature: json-schema-inference, Property 19: Emitted rules hold and are irredundant
@given(implication_objects(), st.booleans(), st.sampled_from(MIN_SUPPORTS), st.sampled_from(MIN_CONFIDENCES), st.integers(1, 12), st.data())
def test_emitted_rules_hold_and_are_irredundant(
    bundles: dict[tuple[int, float], ModelBundle], objects: list[dict[str, Any]], mdl: bool, support: int, confidence: float, copies: int, data: st.DataObject
) -> None:
    objects = objects * copies  # repeated objects let a rule pay for itself under MDL
    config = RunConfiguration.resolve({} if mdl else {"techniques.decide.mdl": False})
    ctx = make_context(config, bundles[(support, confidence)])
    view = root_view(build_store(objects, 3), FlagSet())
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, view, ctx)
    node, report = built.node, ctx.report.build()

    entries = node.kw.get("dependentRequired", {})
    emitted = {(a, b) for a, needed in entries.items() for b in needed}
    required = set(node.kw["required"])
    count = {name: sum(1 for value in objects if name in value) for value in objects for name in value}
    selected = {
        (entry["details"]["antecedent"], entry["details"]["consequent"])
        for entry in report["decisions"] if entry["kind"] == "cooccurrence_rule" and entry["selected"] == "rule"
    }  # fmt: skip

    # Every entry holds on every object, by the sets of keys and by the Validator.
    assert all(b in value for value in objects for a, b in emitted if a in value)
    compiled = ctx.validator.compile(node_to_document(node))
    assert all(ctx.validator.is_valid(compiled, value) for value in objects)

    # The thresholds: the Support count always, the Confidence while description length does not select.
    for a, b in sorted(emitted | selected):
        assert count[a] >= support
        if not mdl:
            assert (count[a] + 1) / (count[a] + 2) >= confidence
    candidates = {
        (a, b) for a in count for b in count
        if a != b and count[b] < len(objects) and all(b in value for value in objects if a in value)
    }  # fmt: skip
    dropped = {(entry["candidate"]["antecedent"], entry["candidate"]["consequent"]) for entry in report["rejected"]}
    assert dropped == {(a, b) for a, b in candidates if count[a] < support}
    if not mdl:
        assert selected == {(a, b) for a, b in candidates - dropped if (count[a] + 1) / (count[a] + 2) >= confidence}
    assert selected <= candidates - dropped

    # The emitted rules derive every selected one, and none follows from the others and `required`.
    assert selected <= closure(emitted)
    for pair in emitted:
        assert pair not in closure(emitted - {pair}) and pair[1] not in required
    assert emitted <= selected

    # They are the canonical subset, whatever order the rules came in.
    assert emitted == reference(selected)
    shuffled = data.draw(st.permutations(sorted(selected)), label="order")
    assert reduce_rules(shuffled, sorted(required)) == sorted(emitted)

    # One record per antecedent, over the objects of the Variant.
    records = {constraint.item: record for constraint, record in built.records.items() if constraint.keyword == "dependentRequired"}
    assert sorted(records) == sorted(entries)
    for name, record in records.items():
        assert record.technique == "rules.cooccurrence" and record.support.consistent == record.support.total == len(objects)
        assert record.details["support_count"] == count[name]
        assert [rule["consequent"] for rule in record.details["rules"]] == entries[name] == sorted(entries[name])


def analyzed(objects: list[dict[str, Any]], config: RunConfiguration, bundle: ModelBundle) -> tuple[Built, dict[str, Any]]:
    """The Variant's node after the Field_Group step and the rules, and the report."""
    ctx = make_context(config, bundle)
    built = Built(SchemaNode(kw={"type": ["object"]}))
    field_groups.add_dependencies(built, built.node, root_view(build_store(objects, 3), FlagSet()), ctx)
    return built, ctx.report.build()


# Feature: json-schema-inference, Property 19: Emitted rules hold and are irredundant
@given(group_objects(implications=True) | implication_objects().map(lambda objects: objects * 6), st.booleans(), st.data())
def test_rules_beside_field_groups_hold_and_are_irredundant(
    bundles: dict[tuple[int, float], ModelBundle], objects: list[dict[str, Any]], mdl: bool, data: st.DataObject
) -> None:
    config = RunConfiguration.resolve({"fpgrowth.min_support": 1, **({} if mdl else {"techniques.decide.mdl": False})})
    built, report = analyzed(objects, config, bundles[(1, 0.0)])
    node = built.node
    entries = node.kw.get("dependentRequired", {})
    emitted = {(a, b) for a, needed in entries.items() for b in needed}
    required = set(node.kw["required"])
    groups = [group for entry in report["decisions"] if entry["kind"] == "field_groups" and entry["selected"] != "none" for group in json.loads(entry["selected"])]
    cliques = {(a, b) for group in groups for a in group for b in group if a != b}
    grouped = {name for group in groups for name in group}
    selected = {
        (entry["details"]["antecedent"], entry["details"]["consequent"])
        for entry in report["decisions"] if entry["kind"] == "cooccurrence_rule" and entry["selected"] == "rule"
    }  # fmt: skip

    # Every entry holds on every object.
    assert all(b in value for value in objects for a, b in emitted if a in value)
    # The cliques are written whole, and what is left are the Co_Occurrence_Rules: none repeats a clique entry.
    assert cliques <= emitted
    rules = emitted - cliques
    records = {constraint.item: record for constraint, record in built.records.items() if constraint.keyword == "dependentRequired"}
    assert sorted(records) == sorted(entries)
    for name, record in records.items():
        own = sorted(b for a, b in rules if a == name)
        if name in grouped:
            # One entry and one record for the antecedent, which holds the group's record and the rules'.
            assert record.technique == "groups.fpgrowth_slim" and name in record.details["group"]
            assert [rule["consequent"] for rule in record.details.get("cooccurrence", {}).get("rules", [])] == own
        else:
            assert record.technique == "rules.cooccurrence" and [rule["consequent"] for rule in record.details["rules"]] == own

    # The rules, with `required` and the cliques, derive every selected rule, and none follows from the rest.
    assert selected <= closure(rules | cliques)
    for pair in rules:
        assert pair not in closure((rules - {pair}) | cliques) and pair[1] not in required
    # A set of mutually implying fields that no group touches gives one cycle through its fields in code-point order.
    implied = closure(selected | cliques)
    fields = {name for pair in selected | cliques for name in pair}
    for held in {frozenset({a} | {b for b in fields if (a, b) in implied and (b, a) in implied}) for a in fields}:
        if len(held) > 1 and not held & grouped:
            ordered = sorted(held)
            assert {(a, b) for a, b in rules if a in held and b in held} == {(name, ordered[(at + 1) % len(ordered)]) for at, name in enumerate(ordered)}
    # They are the canonical subset, whatever order the rules or the objects came in.
    shuffled = data.draw(st.permutations(sorted(selected)), label="order")
    assert reduce_rules(shuffled, sorted(required), given_entries(groups)) == sorted(rules)
    order = data.draw(st.permutations(range(len(objects))), label="objects")
    again, _ = analyzed([objects[at] for at in order], config, bundles[(1, 0.0)])
    assert node_to_document(again.node) == node_to_document(node)
