"""Property 13: Field_Groups are well-formed and hold (Requirements 6.5, 6.6, 6.7, 6.8).

The objects of one Variant hold planted add-on groups: whole ones, groups of
which an object may hold a part, and groups that share a field. Some objects
are flagged. The Variant goes through the Field_Group step and the rules
after it, with FP-growth selection alone, Boolean matrix factorization alone,
or both, with the MDL selection Technique and the Co_Occurrence_Rules on or
off and a drawn minimum support. The selected groups are read from the
``field_groups`` decision entries, and everything they are checked against is
computed here from the objects that are not flagged.
"""

from __future__ import annotations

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
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.field_groups import BMF, KIND, MAX_SIZE, PARTIAL, TECHNIQUE, add_dependencies
from jsinfer.structure.nodes import Built
from tests.conftest import write_bundle
from tests.strategies import group_objects


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    values = {"cooccur.min_support": {"value": 1}, "cooccur.min_confidence": {"value": 0.5}}
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p13")) / "bundle", thresholds=values))


def run(objects: list[dict[str, Any]], flagged: list[int], config: RunConfiguration, bundle: ModelBundle) -> tuple[Built, dict[str, Any], Any]:
    flags = FlagSet()
    for document in flagged:
        flags.flag_document(document)
    ctx = make_context(config, bundle)
    built = Built(SchemaNode(kw={"type": ["object"]}))
    add_dependencies(built, built.node, root_view(build_store(objects, 3), flags), ctx)
    return built, ctx.report.build(), ctx


ENABLED = st.sampled_from([(TECHNIQUE,), (BMF,), (TECHNIQUE, BMF)])
"""The Field_Group Techniques of a run: each alone, and the two together."""


# Feature: json-schema-inference, Property 13: Field_Groups are well-formed and hold
@given(group_objects(), ENABLED, st.booleans(), st.booleans(), st.integers(1, 3), st.data())
def test_field_groups_are_well_formed_and_hold(
    bundle: ModelBundle, objects: list[dict[str, Any]], enabled: tuple[str, ...], mdl: bool, rules: bool, min_support: int, data: st.DataObject
) -> None:
    flagged = sorted(data.draw(st.sets(st.integers(0, len(objects) - 1), max_size=min(2, len(objects) - 1)), label="flagged"))
    states = (("decide.mdl", mdl), ("structure.hybrid_record_map", mdl), ("rules.cooccurrence", rules), (TECHNIQUE, TECHNIQUE in enabled), (BMF, BMF in enabled))
    off = [name for name, on in states if not on]
    config = RunConfiguration.resolve({**{f"techniques.{name}": False for name in off}, "fpgrowth.min_support": min_support})
    built, report, ctx = run(objects, flagged, config, bundle)
    node = built.node
    held = [value for at, value in enumerate(objects) if at not in flagged]
    base = set.intersection(*(set(value) for value in held))
    entries = node.kw.get("dependentRequired", {})

    decided = [entry for entry in report["decisions"] if entry["kind"] == KIND]
    assert len(decided) <= 1 and all(entry["path"] == "$" for entry in decided)
    groups = [group for entry in decided if entry["selected"] != "none" for group in json.loads(entry["selected"])]
    # The Technique whose set was selected: one of those enabled, and the set is the one the entry says it retained.
    by = None
    for entry in decided:
        offering = [candidate["technique"] for candidate in entry["candidates"] if "technique" in candidate]
        assert offering == [name for name in (TECHNIQUE, BMF) if name in offering] and set(offering) <= set(enabled)
        assert sorted(name for name in (TECHNIQUE, BMF) if name in entry["details"]) == sorted(enabled)
        outcomes = [entry["details"][name]["outcome"] for name in enabled if "outcome" in entry["details"][name]]
        assert sorted(set(outcomes)) == sorted(candidate["outcome"] for candidate in entry["candidates"] if "technique" in candidate)
        if entry["selected"] != "none":
            by = next(candidate["technique"] for candidate in entry["candidates"] if candidate["outcome"] == entry["selected"])
            assert entry["details"][by]["outcome"] == entry["selected"]

    # 6.8: two or more fields, no Base_Field, no field in two groups.
    members = [name for group in groups for name in group]
    assert all(len(group) >= 2 and group == sorted(set(group)) for group in groups)  # noqa: PLR2004
    assert not base.intersection(members) and len(members) == len(set(members))
    # 6.7: all or none in every object that is not flagged. A group of FP-growth is frequent enough and small enough
    # to have been mined; a factor is held by some object.
    for group in groups:
        assert all(len(set(group) & set(value)) in (0, len(group)) for value in held)
        holding = sum(1 for value in held if set(group) <= set(value))
        assert holding >= (min_support if by == TECHNIQUE else 1) and (by == BMF or len(group) <= MAX_SIZE)
    # 6.6: a complete clique, each member listing every other member in code-point order.
    for group in groups:
        for name in group:
            others = [other for other in group if other != name]
            assert set(others) <= set(entries[name]) and entries[name] == sorted(entries[name])
            record = built.records[next(constraint for constraint in built.records if (constraint.keyword, constraint.item) == ("dependentRequired", name))]
            assert record.technique == by and record.details["group"] == group
            assert record.support.consistent == record.support.total == len(held)
            if not rules:
                assert entries[name] == others
    if not rules:
        assert sorted(entries) == sorted(members)
    # 6.5: every Base_Field is required.
    assert node.kw["required"] == sorted(base)
    # Every entry holds, by the key sets and by the Validator.
    assert all(b in value for value in held for a, needed in entries.items() if a in value for b in needed)
    compiled = ctx.validator.compile(node_to_document(node))
    assert all(ctx.validator.is_valid(compiled, value) for value in held)

    # 6.7: an excluded candidate is reported with its fields, the Technique, and the objects that break it.
    for entry in report["rejected"]:
        if entry["kind"] != KIND:
            continue
        fields = entry["candidate"]["fields"]
        broken = sum(1 for value in held if 0 < len(set(fields) & set(value)) < len(fields))
        assert entry["reason"] == PARTIAL and entry["candidate"]["technique"] in enabled and entry["path"] == "$"
        assert entry["details"] == {"violating_objects": broken} and broken > 0
        assert fields not in groups

    # The order of the objects changes nothing.
    order = data.draw(st.permutations(range(len(objects))), label="order")
    again, shuffled, _ = run([objects[at] for at in order], sorted(order.index(at) for at in flagged), config, bundle)
    assert node_to_document(again.node) == node_to_document(node)
    assert [entry for entry in shuffled["decisions"] if entry["kind"] == KIND] == decided


# Feature: json-schema-inference, Property 13: Field_Groups are well-formed and hold
@given(group_objects(), ENABLED, st.integers(1, 3))
def test_a_whole_group_that_pays_is_found(bundle: ModelBundle, objects: list[dict[str, Any]], enabled: tuple[str, ...], min_support: int) -> None:
    """With a Technique on and description length selecting, fields that are selected are those the brute force allows."""
    others = {f"techniques.{name}": False for name in (TECHNIQUE, BMF) if name not in enabled}
    config = RunConfiguration.resolve({"techniques.rules.cooccurrence": False, "fpgrowth.min_support": min_support, **others})
    built, report, _ = run(objects, [], config, bundle)
    entries = built.node.kw.get("dependentRequired", {})
    count = {name: sum(1 for value in objects if name in value) for value in objects for name in value}
    for name, needed in entries.items():
        # A member of a group is held by exactly the objects that hold the others, and by some object but not all.
        assert (min_support if enabled == (TECHNIQUE,) else 1) <= count[name] < len(objects)
        assert all({other in value for other in needed} == {name in value} for value in objects)
    # The fields that exactly the same objects hold: a factor is all of them, and both sets are among the candidates.
    for entry in report["decisions"]:
        if entry["kind"] == KIND and BMF in enabled and "outcome" in entry["details"][BMF]:
            for group in json.loads(entry["details"][BMF]["outcome"]):
                holders = {name: frozenset(at for at, value in enumerate(objects) if name in value) for name in count}
                assert group == sorted(name for name in count if holders[name] == holders[group[0]])
    # With both Techniques off nothing is written, and the entry says why.
    off = RunConfiguration.resolve({"techniques.rules.cooccurrence": False, f"techniques.{TECHNIQUE}": False, f"techniques.{BMF}": False})
    built, report, _ = run(objects, [], off, bundle)
    assert "dependentRequired" not in built.node.kw
    optional = sum(1 for name in count if count[name] < len(objects))
    decided = [entry for entry in report["decisions"] if entry["kind"] == KIND]
    assert len(decided) == (1 if optional >= 2 else 0)  # noqa: PLR2004
    for entry in decided:
        assert (entry["method"], entry["selected"]) == ("fallback", "none")
        assert entry["details"]["fallback"] == {"technique": TECHNIQUE, "reason": "disabled"}
