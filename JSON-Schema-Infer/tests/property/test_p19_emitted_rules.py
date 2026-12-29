"""Property 19: Emitted rules hold and are irredundant (Requirements 9.5, 9.6, 11.5, 11.6, 12.6, 12.7, 12.8).

This file holds the Co_Occurrence_Rule and the Exclusion_Rule clauses, and
the ``x-key``, ``x-references``, ``x-functional-dependency`` and
``uniqueItems`` clauses (task 56).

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

The Exclusion_Rules (task 45) are read from whole runs over objects with
planted alternatives, under hand-set values of ``exclusion.min_confidence``.
Every rule the run selected is found in the root schema. A rule of which
every object holds fields of exactly one member is a ``oneOf`` there
(11.5), when the root holds no other branches: one branch per member, which
requires the member's fields, declares every field of every other member
``false`` and names the type ``object``; the Kernel's ``Disjoint`` accepts
each pair of the branches, and every object matches exactly one. Where the
root holds Variant or Tagged_Union branches, or the branches of another
rule, such a rule is in the ``not`` form with that reason in its record,
and no rule is an ``anyOf`` branch list. Every other rule is found in the
``not`` of the root schema, as the combined ``required`` set of each pair
of its members. No document holds the fields of such a pair, a document to
which they are added is rejected, and the record of each entry says which
of the two tests selected its rule: the description length, with the two
lengths, or the Confidence, which is computed again here from the
documents.

The keys, references and dependencies (task 56) are read from whole runs
over documents of a fixed shape, under hand-set values of the three
Learned_Thresholds, with nothing flagged. The emitted schema is walked from
its root, a ``$ref`` continuing in its ``$defs`` entry, and each annotation
is read with the Path of the schema object that carries it: ``x-key`` as a
scope, ``x-references`` as the text of a Path that carries an ``x-key``,
``x-functional-dependency`` as a list of determinant and dependent Paths
below the annotated object through keys alone. What each says is checked on
the documents with an equality written here, its Confidence is computed
again from the counts and is at or above the threshold of its kind, and
``uniqueItems`` stands only on a List whose elements are all scalars and
whose element subschema carries an ``x-key``.
"""

from __future__ import annotations

import copy
import itertools
import json
import math
from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, event, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM, KEY, parse
from jsinfer.core.schema_model import SchemaNode, node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.deps.cooccurrence import add_dependencies, given_entries, reduce_rules
from jsinfer.deps.keys import fd_confidence, key_confidence, reference_confidence
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure import field_groups
from jsinfer.structure.nodes import Built
from tests.conftest import write_bundle
from tests.pipeline_runs import KEEP_ALL, PATH_BY_PATH, VALID_THRESHOLDS, run
from tests.strategies import MDL_OFF, exclusive_objects, group_objects, implication_objects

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
    config = RunConfiguration.resolve({**PATH_BY_PATH, **({} if mdl else MDL_OFF)})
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
    config = RunConfiguration.resolve({**PATH_BY_PATH, "fpgrowth.min_support": 1, **({} if mdl else MDL_OFF)})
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
            assert record.technique in ("groups.fpgrowth_slim", "groups.bmf") and name in record.details["group"]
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


EXCLUSION_CONFIDENCES = (0.0, 0.5, 0.99, 1.0)


@pytest.fixture(scope="module")
def exclusion_bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[float, str]:
    directory = Path(tmp_path_factory.mktemp("p19x"))
    return {
        least: str(write_bundle(directory / str(number), thresholds={name: {"value": value} for name, value in {**VALID_THRESHOLDS, "exclusion.min_confidence": least}.items()}))
        for number, least in enumerate(EXCLUSION_CONFIDENCES)
    }  # fmt: skip


# Feature: json-schema-inference, Property 19: Emitted rules hold and are irredundant
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(exclusive_objects(), st.sampled_from(EXCLUSION_CONFIDENCES), st.booleans(), st.booleans())
def test_emitted_exclusion_rules_hold_and_were_selected(
    exclusion_bundles: dict[float, str], planted: tuple[list[dict[str, Any]], list[tuple[str, ...]]], least: float, mdl: bool, groups: bool
) -> None:
    objects, _ = planted
    off = {**PATH_BY_PATH, **KEEP_ALL, **({} if mdl else MDL_OFF)}
    values = {"model_bundle": exclusion_bundles[least], "workers": 1, **off, **({} if groups else {"techniques.groups.fpgrowth_slim": False, "techniques.groups.bmf": False})}
    result = run(objects, values).result
    document = result.document
    records = json.loads(result.explanation_bytes)["records"]
    selected = [entry for entry in result.report["decisions"] if entry["kind"] == "exclusion_rule" and entry["selected"] == "rule"]

    under = document.get("not", {})
    assert set(under) <= {"required", "anyOf"}  # objects only at the root: no type is named
    pairs = [under["required"]] if "required" in under else [entry["required"] for entry in under.get("anyOf", [])]
    pointers = ["/not"] if "required" in under else [f"/not/anyOf/{index}" for index in range(len(pairs))]
    assert pairs == sorted(pairs) and len({tuple(pair) for pair in pairs}) == len(pairs)

    # 11.5: the rule in the branch form, if there is one. The root's `oneOf` may also hold Variant or Tagged_Union branches.
    in_branches = records["/oneOf/0"]["details"]["members"] if records.get("/oneOf/0", {}).get("details", {}).get("form") == "oneOf" else None
    other_branches = "anyOf" in document or ("oneOf" in document and in_branches is None)
    exactly_one = [
        entry["details"]["members"] for entry in selected
        if all(sum(1 for member in entry["details"]["members"] if any(name in value for name in member)) == 1 for value in objects)
    ]  # fmt: skip
    assert (in_branches is not None) == (bool(exactly_one) and not other_branches)
    # No rule is an `anyOf` branch list: a record of the branch form stands under `oneOf`.
    assert all(pointer.startswith("/oneOf/") for pointer, record in records.items() if record.get("details", {}).get("form") == "oneOf")
    event(f"a rule of exactly one member: {'under oneOf' if in_branches is not None else 'in the not form' if exactly_one else 'none'}")
    validator = Validator()
    if in_branches is not None:
        assert in_branches in exactly_one and document["type"] == "object"
        fields = {name for member in in_branches for name in member}
        assert document["oneOf"] == [
            {"type": "object", "properties": dict.fromkeys(sorted(fields - set(member)), False), "required": sorted(member)} for member in in_branches
        ]  # fmt: skip
        root = adapter.to_root(document)
        assert all(adapter.disjoint(root, f"/oneOf/{first}", f"/oneOf/{second}") for second in range(len(in_branches)) for first in range(second))
        each = [validator.compile({"$schema": document["$schema"], **branch}) for branch in document["oneOf"]]
        assert all(sum(validator.is_valid(branch, value) for branch in each) == 1 for value in objects)
        for index, member in enumerate(in_branches):
            record = records[f"/oneOf/{index}"]
            assert record["technique"] == "rules.exclusion" and record["details"]["branch"] == member and "reason" not in record["details"]
            assert record["support"]["consistent"] == sum(1 for value in objects if any(name in value for name in member))

    # The entries of `not` are the pairs of members of the other selected rules, and nothing else.
    wanted = set()
    for entry in selected:
        members = entry["details"]["members"]
        assert len(members) >= 2 and members == sorted(members)  # noqa: PLR2004
        # Each member is held by an object, and no object holds fields of two.
        assert all(any(name in value for value in objects for name in member) for member in members)
        assert all(sum(1 for member in members if any(name in value for name in member)) <= 1 for value in objects)
        if members != in_branches:
            wanted |= {tuple(sorted({*a, *b})) for at, a in enumerate(members) for b in members[at + 1 :]}
        # The Confidence, from the documents: how many would hold two or more members by chance.
        rates = [sum(1 for value in objects if any(name in value for name in member)) / len(objects) for member in members]
        none = math.prod(1 - rate for rate in rates)
        one = sum(rate * math.prod(1 - other for at, other in enumerate(rates) if at != index) for index, rate in enumerate(rates))
        expected = len(objects) * (1 - none - one)
        assert entry["details"]["expected_copresence"] == pytest.approx(expected, abs=1e-9)
        assert entry["details"]["rule_confidence"] == pytest.approx(1 - math.exp(-expected), abs=1e-12)
        # Selected by the description length, or by the Confidence where the length did not select it.
        lengths = entry["details"]["description_lengths"]
        if entry["method"] == "mdl":
            assert lengths["rule"] < lengths["none"] and entry["cutoff"] == {"source": "MDL comparison", "scores": lengths}
        else:
            assert entry["method"] == "priority" and lengths["rule"] >= lengths["none"]
            assert entry["cutoff"] == {"source": "exclusion.min_confidence", "value": least} and entry["details"]["rule_confidence"] >= least
    assert {tuple(pair) for pair in pairs} == wanted and ("not" in document) == bool(wanted)
    event(f"rules selected by: {sorted({entry['method'] for entry in selected}) or 'none selected'}")
    event(f"a member is a Field_Group: {any(len(member) > 1 for entry in selected for member in entry['details']['members'])}")

    compiled = validator.compile(document)
    assert all(validator.is_valid(compiled, value) for value in objects)
    for pair, pointer in zip(pairs, pointers, strict=True):
        # The rule holds on every document, and a document that is given the fields of both members is rejected.
        assert not any(all(name in value for name in pair) for value in objects)
        assert not validator.is_valid(compiled, {**objects[0], **dict.fromkeys(pair, 0)})
        record = records[pointer]
        assert record["technique"] == "rules.exclusion" and record["details"]["form"] == "not"
        if record["details"]["exactly_one"]:
            # 11.5, 11.6: such a rule is in the `not` form only beside other branches, and its record says so.
            assert record["details"]["members"] in exactly_one and record["details"]["reason"].startswith("the schema object holds ")
            assert other_branches or in_branches is not None
        assert all(records[f"{pointer}/required/{index}"] == record for index in range(len(pair))) or pointer == "/not"
        assert set(pair) == {name for a in record["details"]["members"] for name in a} & set(pair)
        assert record["confidence"] == pytest.approx(1 - math.exp(-record["details"]["expected_copresence"]), abs=1e-12)
        assert record["resolution"]["method"] == "mdl" or (record["cutoff"]["source"] == "exclusion.min_confidence" and record["confidence"] >= least)
    # Every candidate that was judged and not selected is in the report with its members and its Confidence.
    for entry in result.report["decisions"]:
        if entry["kind"] == "exclusion_rule" and entry["selected"] == "none":
            assert entry["details"]["members"] and entry["details"]["rule_confidence"] < least


# --- keys, references and Functional_Dependencies (12.6, 12.7, 12.8) ---------------------------------

KEY_CUTS = (0.0, 0.5, 0.9)
_POOL = st.sampled_from([0, 1, 1.0, 2, 3, 4, None, "1", "x", "y", True])


_TAG = st.sampled_from(["p", "q", "r", "s", "t", 1, 1.0])
_TAGS = st.lists(_TAG, max_size=6, unique_by=lambda value: str(float(value)) if isinstance(value, int | float) else value) | st.lists(_TAG, max_size=3)


def _some(names: str) -> st.SearchStrategy[dict[str, Any]]:
    return st.fixed_dictionaries({}, optional={name: _POOL for name in names})


linked_documents = st.lists(
    st.fixed_dictionaries(
        {"id": st.integers(0, 40)},
        optional={"a": _POOL, "b": _POOL, "o": _some("cd"), "rows": st.lists(_some("ef"), max_size=3), "tags": _TAGS},
    ),
    min_size=2, max_size=14,
)  # fmt: skip


@pytest.fixture(scope="module")
def key_bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[float, str]:
    directory = Path(tmp_path_factory.mktemp("p19k"))
    names = ("keys.min_confidence", "ind.min_confidence", "fd.min_confidence")
    return {
        least: str(write_bundle(directory / str(number), thresholds={name: {"value": value} for name, value in {**VALID_THRESHOLDS, **dict.fromkeys(names, least)}.items()}))
        for number, least in enumerate(KEY_CUTS)
    }  # fmt: skip


def _same(value: Any) -> Any:
    """What two scalars share exactly when they are equal as JSON Schema instances."""
    return (type(value).__name__, value) if value is None or isinstance(value, bool | str) else ("number", Fraction(value))


def _at(documents: list[Any], path: str) -> list[tuple[Any, Any]]:
    """The values at a Path, each with a mark of its nearest enclosing array (None outside every array)."""
    held: list[tuple[Any, Any]] = [(document, None) for document in documents]
    for step in parse(path):
        below: list[tuple[Any, Any]] = []
        for at, (value, array) in enumerate(held):
            if step.kind == KEY and isinstance(value, dict) and step.key in value:
                below.append((value[step.key], array))
            elif step.kind == ELEM and isinstance(value, list):
                below += [(element, (len(below), at, id(value))) for element in value]
        if step.kind == ELEM:
            below = [(element, mark[2]) for element, mark in below]
        held = below
    return held


def _annotated(document: Any) -> list[tuple[str, str, dict[str, Any]]]:
    """Every schema object of the document with the Path it stands at and its pointer, a ``$ref`` followed into ``$defs``."""
    found: list[tuple[str, str, dict[str, Any]]] = []

    def walk(schema: Any, path: str, pointer: str, depth: int) -> None:
        if not isinstance(schema, dict) or depth > 12:  # noqa: PLR2004
            return
        found.append((path, pointer, schema))
        if "$ref" in schema:
            name = schema["$ref"].rsplit("/", 1)[-1]
            walk(document["$defs"][name], path, f"/$defs/{name}", depth + 1)
        for keyword in ("anyOf", "oneOf", "allOf"):
            for index, branch in enumerate(schema.get(keyword, ())):
                walk(branch, path, f"{pointer}/{keyword}/{index}", depth + 1)
        for name, below in schema.get("properties", {}).items():
            walk(below, f"{path}.{name}", f"{pointer}/properties/{name}", depth + 1)
        for index, below in enumerate(schema.get("prefixItems", ())):
            walk(below, f"{path}[*]", f"{pointer}/prefixItems/{index}", depth + 1)
        if "items" in schema:
            walk(schema["items"], f"{path}[*]", f"{pointer}/items", depth + 1)

    walk(document, "$", "", 0)
    return found


# Feature: json-schema-inference, Property 19: Emitted rules hold and are irredundant
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(linked_documents, st.sampled_from(KEY_CUTS), st.integers(1, 3), st.booleans())
def test_emitted_keys_references_and_dependencies_hold(key_bundles: dict[float, str], drawn: list[dict[str, Any]], least: float, copies: int, shared: bool) -> None:
    # Repeating the documents takes every collection-scope key away and leaves the dependencies with repeats.
    documents = [copy.deepcopy(document) for _ in range(copies) for document in drawn]  # each array an object of its own
    off = {**KEEP_ALL, **({} if shared else PATH_BY_PATH)}
    result = run(documents, {"model_bundle": key_bundles[least], "workers": 1, **off}).result
    document, records = result.document, json.loads(result.explanation_bytes)["records"]
    assert result.report["outliers"]["items"] == [] and result.report["status"] == {"state": "ok"}
    places = _annotated(document)
    keyed = {path for path, _, schema in places if "x-key" in schema}
    seen = {"x-key": 0, "x-references": 0, "x-functional-dependency": 0, "uniqueItems": 0}

    for path, pointer, schema in places:
        if "x-key" in schema:
            seen["x-key"] += 1
            held = _at(documents, path)
            values = [_same(value) for value, _ in held]
            assert all(not isinstance(value, dict | list) for value, _ in held)
            if schema["x-key"] == "collection":
                assert len(values) >= 2 and len(set(values)) == len(values)  # noqa: PLR2004
            else:
                assert schema["x-key"] == "array" and len({(array, value) for (_, array), value in zip(held, values, strict=True)}) == len(values)
                assert len(set(values)) < len(values)
            record = records[f"{pointer}/x-key"]
            assert record["technique"] == "rules.keys" and record["cutoff"] == {"source": "keys.min_confidence", "value": least}
            assert record["confidence"] == key_confidence(len(values)) >= least
        if "x-references" in schema:
            seen["x-references"] += 1
            target = schema["x-references"]
            assert target in keyed and target != path
            own, other = {_same(value) for value, _ in _at(documents, path)}, {_same(value) for value, _ in _at(documents, target)}
            assert own and own <= other
            record = records[f"{pointer}/x-references"]
            assert record["technique"] == "rules.fd_ind" and record["cutoff"] == {"source": "ind.min_confidence", "value": least}
            assert record["confidence"] == reference_confidence(len(own)) >= least
        if "x-functional-dependency" in schema:
            seen["x-functional-dependency"] += 1
            entries = schema["x-functional-dependency"]
            assert entries == sorted(entries, key=lambda entry: (parse(entry["determinant"]), parse(entry["dependent"]))) and len(entries) == len({json.dumps(entry, sort_keys=True) for entry in entries})
            record = records[f"{pointer}/x-functional-dependency"]
            assert record["technique"] == "rules.fd_ind" and record["cutoff"] == {"source": "fd.min_confidence", "value": least}
            weakest = 1.0
            for entry in entries:
                assert set(entry) == {"determinant", "dependent"} and entry["determinant"] != entry["dependent"]
                below = [parse(entry[side])[len(parse(path)) :] for side in ("determinant", "dependent")]
                assert all(entry[side].startswith(path) and steps and all(step.kind == KEY for step in steps) for side, steps in zip(("determinant", "dependent"), below, strict=True))
                pairs = []
                for value, _ in _at(documents, path):
                    sides = []
                    for steps in below:
                        inner: Any = value
                        for step in steps:
                            inner = inner[step.key] if isinstance(inner, dict) and step.key in inner else _at  # `_at` stands for "absent"
                        sides.append(inner)
                    if isinstance(value, dict) and _at not in sides:
                        pairs.append((_same(sides[0]), _same(sides[1])))
                first = [a for a, _ in pairs]
                assert len(set(pairs)) == len(set(first)) < len(first)  # each determinant value with one dependent value, and one of them twice
                weakest = min(weakest, fd_confidence(len(first), len(set(first))))
            assert record["confidence"] == weakest >= least
        if "uniqueItems" in schema:
            seen["uniqueItems"] += 1
            assert schema["uniqueItems"] is True and "prefixItems" not in schema and isinstance(schema.get("items"), dict)
            elements = _at(documents, f"{path}[*]")
            assert f"{path}[*]" in keyed and "x-key" in schema["items"] and all(not isinstance(value, dict | list) for value, _ in elements)
            assert len({(array, _same(value)) for value, array in elements}) == len(elements)
            assert records[f"{pointer}/uniqueItems"]["technique"] == "rules.keys"
    for keyword, count in seen.items():
        event(f"{keyword}: {'some' if count else 'none'}")
    # A candidate that was not selected is in the report with its Confidence below the threshold, and is not written.
    for entry in result.report["decisions"]:
        if entry["kind"] in ("key", "reference", "fd"):
            assert entry["details"]["threshold"]["value"] == least
            assert (entry["selected"] == "none") == (entry["details"]["confidence"] < least)
