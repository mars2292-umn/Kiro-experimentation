"""Property 20: Tagged unions are exact (Requirements 10.1, 10.2, 10.4, 10.5, 10.7, 10.8).

Collections of objects with a planted Discriminator, rare Discriminator
values, an open value set and decoy properties go through the whole run,
with Model_Bundles that hold hand-set values of ``tagged.branch_support``
and with ``structure.shared_defs`` and ``structure.recursion`` off, so that
each branch is read at its own place in the schema document. Where the run
selected a Discriminator, the branches are checked against the documents:
which values each branch names, which fields it requires, whether there is a
fallback branch, and that every document matches exactly one branch.

``oneOf`` (10.7): the branches stand under ``oneOf`` exactly when the
Kernel's ``Disjoint`` accepts every pair of them, asked here through the
adapter by the pointers of the emitted document. That is so for dedicated
branches alone and with a fallback branch that names its values with
``enum``; with the open fallback branch of 10.8, which excludes the
dedicated values with ``not``, the list is under ``anyOf``. Every object
matches exactly one branch in both layouts.

Whether the Discriminator's values are a Closed_Enum is the Value_Inferrer's
judgment; it is read from the records of the branches.

The clause on the splits is checked on ``fit_tree`` itself: a tree that
retains a split is shorter than the single leaf, and a tree of one split has
the length computed here from the classes on its two sides.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest
from hypothesis import HealthCheck, event, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.decide.context import make_context
from jsinfer.deps.tagged_unions import BRANCH_SUPPORT, KIND, TECHNIQUE, fit_tree
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.mdl.codes import CAT, UNI
from tests.conftest import write_bundle
from tests.pipeline_runs import KEEP_ALL, PATH_BY_PATH, VALID_THRESHOLDS, run
from tests.strategies import MDL_OFF, tagged_objects

SUPPORTS = (0.05, 0.2, 0.4)


@pytest.fixture(scope="module")
def bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[float, str]:
    directory = Path(tmp_path_factory.mktemp("p20"))
    return {
        support: str(write_bundle(directory / str(number), thresholds={name: {"value": value} for name, value in {**VALID_THRESHOLDS, BRANCH_SUPPORT: support}.items()}))
        for number, support in enumerate(SUPPORTS)
    }  # fmt: skip


def keyed(value: Any) -> tuple[str, Any]:
    """A value with the name of its type, so that ``1`` and ``true`` differ."""
    return type(value).__name__, value


# Feature: json-schema-inference, Property 20: Tagged unions are exact
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(planted=tagged_objects(), support=st.sampled_from(SUPPORTS), mdl=st.booleans())
def test_tagged_unions_are_exact(bundles: dict[float, str], planted: tuple[list[dict[str, Any]], str], support: float, mdl: bool) -> None:
    objects, _ = planted
    values = {**PATH_BY_PATH, **KEEP_ALL, "model_bundle": bundles[support], "workers": 1, **({} if mdl else MDL_OFF)}
    result = run(objects, values).result
    entries = [entry for entry in result.report["decisions"] if entry["kind"] == KIND and entry["path"] == "$"]
    assert len(entries) <= 1
    selected = [entry for entry in entries if entry["selected"] != "none"]
    records = json.loads(result.explanation_bytes)["records"]
    named = {pointer for pointer, record in records.items() if record.get("details", {}).get("discriminator") is not None}
    event("a Discriminator is selected" if selected else "none is selected")
    if not selected:
        assert not named  # no branch is constrained by a Discriminator
        return
    (entry,) = selected
    name = entry["selected"]
    assert entry["method"] == "mdl" and entry["details"]["threshold"] == {"name": BRANCH_SUPPORT, "value": support}

    # The Discriminator is in every object, as a string, an integer or a boolean.
    assert all(name in value and isinstance(value[name], str | int) for value in objects)

    (keyword,) = [keyword for keyword in ("anyOf", "oneOf") if keyword in result.document]
    branches = result.document[keyword]
    details = [records[f"/{keyword}/{at}"]["details"] for at in range(len(branches))]
    assert all(held["discriminator"] == name and records[f"/{keyword}/{at}"]["technique"] == TECHNIQUE for at, held in enumerate(details))
    fallbacks = [at for at, held in enumerate(details) if held["branch"] == "fallback"]
    dedicated = [at for at in range(len(branches)) if at not in fallbacks]
    assert dedicated and fallbacks in ([], [len(branches) - 1])

    # Dedicated branches: disjoint value sets under `const` or `enum`, each at or above the threshold,
    # requiring the fields every object of the group holds, the Base_Fields among them.
    base = set.intersection(*(set(value) for value in objects))
    taken: set[tuple[str, Any]] = set()
    for at in dedicated:
        constraint = branches[at]["properties"][name]
        named_values = [constraint["const"]] if "const" in constraint else constraint["enum"]
        assert ("const" in constraint) != ("enum" in constraint) and "not" not in constraint
        assert sorted(map(keyed, named_values)) == sorted(map(keyed, details[at]["branch"]))
        group = {keyed(value) for value in named_values}
        assert len(group) == len(named_values) and not group & taken
        taken |= group
        held = [value for value in objects if keyed(value[name]) in group]
        assert len(held) / len(objects) >= support
        assert set(branches[at]["required"]) == set.intersection(*(set(value) for value in held)) >= base | {name}

    # The fallback branch: there if and only if a value group is below the threshold (10.5) or the values are not a Closed_Enum (10.8).
    closed = details[0]["closed_enum"]
    assert all(held["closed_enum"] == closed for held in details)
    left = {keyed(value[name]) for value in objects} - taken
    assert bool(fallbacks) == (bool(left) or not closed)
    event(f"fallback: {bool(fallbacks)}, values below the threshold: {bool(left)}, Closed_Enum: {closed}")
    if fallbacks:
        fallback = branches[-1]
        constraint = fallback["properties"][name]
        assert set(fallback["required"]) == base and "additionalProperties" not in fallback
        if closed:
            assert {keyed(value) for value in constraint["enum"]} == left and "not" not in constraint
        else:
            assert {keyed(value) for value in constraint["not"]["enum"]} == taken and "enum" not in constraint and "const" not in constraint

    # `oneOf` exactly when the Kernel accepts every pair of the branches: not with the open fallback branch (10.7, 10.8).
    root = adapter.to_root(result.document)
    accepted = all(adapter.disjoint(root, f"/{keyword}/{first}", f"/{keyword}/{second}") for second in range(len(branches)) for first in range(second))
    assert (keyword == "oneOf") == accepted == (not fallbacks or closed)
    event(f"the branches are under {keyword}")

    # Every object validates against exactly one branch, in both layouts.
    validator = Validator()
    compiled = [validator.compile({"$schema": result.document["$schema"], **branch}) for branch in branches]
    for value in objects:
        assert sum(validator.is_valid(branch, value) for branch in compiled) == 1, value


@st.composite
def tree_inputs(draw: st.DrawFn) -> tuple[dict[str, np.ndarray], np.ndarray]:
    """Features and a target for a tree: the target follows one feature, with a drawn share of objects set at random."""
    n = draw(st.integers(1, 60))
    features = {f"f{at}": np.array(draw(st.lists(st.integers(0, 3), min_size=n, max_size=n))) for at in range(draw(st.integers(1, 3)))}
    noise = draw(st.lists(st.integers(0, 4), min_size=n, max_size=n))
    random = draw(st.lists(st.integers(0, 2), min_size=n, max_size=n))
    followed = features["f0"] % draw(st.integers(1, 3))
    return features, np.array([random[at] if noise[at] == 0 else int(followed[at]) for at in range(n)])


# Feature: json-schema-inference, Property 20: Tagged unions are exact
@given(tree_inputs(), st.integers(1, 4), st.integers(1, 4))
def test_every_retained_split_lowers_the_description_length(inputs: tuple[dict[str, np.ndarray], np.ndarray], depth: int, most: int) -> None:
    features, target = inputs
    ctx = make_context(RunConfiguration.resolve({"trees.max_depth": depth, "trees.max_values": most}))
    tree = fit_tree(features, target, ctx)
    counts = np.unique(target, return_counts=True)[1].tolist()
    leaf = 1 + CAT(counts)
    classes = np.unique(target).tolist()
    assert tree.depth <= depth and len(tree.splits) <= 2**depth - 1
    assert (tree.bits == leaf) if not tree.splits else (tree.bits < leaf)
    event(f"splits: {min(len(tree.splits), 3)}")
    for split in tree.splits:
        column = features[split.feature]
        observed, seen = np.unique(column, return_counts=True)
        testable = sorted(observed.tolist(), key=lambda value: (-int(seen[observed.tolist().index(value)]), value))[:most]
        assert split.code in testable
    if len(tree.splits) == 1:
        (split,) = tree.splits
        inside = features[split.feature] == split.code
        sides = [[int((target[rows] == label).sum()) for label in classes] for rows in (inside, ~inside)]
        observed = len(np.unique(features[split.feature]))
        assert tree.bits == pytest.approx(1 + UNI(len(features)) + UNI(min(observed, most)) + sum(1 + CAT(side) for side in sides))
