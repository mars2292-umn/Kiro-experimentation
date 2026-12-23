"""Property 15: Array_Pattern soundness and precision (Requirements 7.5, 7.6).

Collections of arrays are generated from a planted pattern: a fixed prefix
followed by one repeated kind, a choice between kinds, or a repeated group.
The arrays are the documents themselves, and nothing is flagged, so every
array counts.

The selected Array_Pattern is asked of the Structure_Analyzer and compared
with the kind sequence of every array, computed here from the JSON values.
The candidate schema is the one the walk offered at the ``array_pattern``
Decision_Point, which a recording Decision_Engine keeps: it is there exactly
when the pattern can be written with ``prefixItems``, ``items`` and
``contains`` and is not already the List schema of the Path. It is checked
with the Validator against every observed array and against generated arrays
whose kind sequence the pattern does not match. Each element of a rejection
case is an observed value of one of the pattern's kinds, and the case is at
least as long as the prefix, so that it is the order of the kinds that is
refused and not a value or a kind the Path never held.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import render
from jsinfer.core.schema_model import SchemaModel
from jsinfer.core.views import root_view
from jsinfer.decide.context import make_context
from jsinfer.decide.engine import DecisionEngine
from jsinfer.io.emit import SchemaEmitter
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.arrays import ANNOTATION, GRAMMAR, LIST, PATTERN_KIND, PLAIN, REPEAT, TUPLE, TUPLE_FORM, inexpressible, matches
from tests.conftest import write_bundle
from tests.pipeline_runs import KEEP_ALL, PATH_BY_PATH

# One way to draw a value of each kind. `number` is left out: an integer and a number are not told apart by a subschema.
VALUES: dict[str, st.SearchStrategy[Any]] = {
    "null": st.none(),
    "boolean": st.booleans(),
    "integer": st.integers(0, 9),
    "string": st.sampled_from(["a", "b", "c", "d"]),
    "array": st.lists(st.integers(0, 3), max_size=2),
    "object": st.fixed_dictionaries({"k": st.integers(0, 9)}),
}
KINDS = sorted(VALUES)


def kind_of(value: Any) -> str:
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    return {int: "integer", str: "string", list: "array", dict: "object"}[type(value)]


@st.composite
def planted(draw: st.DrawFn) -> tuple[str, list[list[Any]]]:
    """A planted form and 12 to 30 arrays whose kind sequences it gives."""
    form = draw(st.sampled_from(["repeat", "choice", "group"]))
    counts = st.integers(0, 5)
    sequences: st.SearchStrategy[list[str]]
    if form == "repeat":
        prefix = draw(st.lists(st.sampled_from(KINDS), max_size=3))
        body = draw(st.sampled_from(KINDS))
        least = draw(st.integers(0, 1))
        sequences = st.integers(least, 6).map(lambda count: [*prefix, *([body] * count)])
    elif form == "choice":
        among = draw(st.lists(st.sampled_from(KINDS), min_size=2, max_size=3, unique=True))
        sequences = st.lists(st.sampled_from(among), max_size=6)
    else:
        group = draw(st.lists(st.sampled_from(KINDS), min_size=2, max_size=3))
        sequences = counts.map(lambda count: group * min(count, 3))
    held = draw(st.lists(sequences, min_size=12, max_size=30))
    return form, [[draw(VALUES[kind]) for kind in kinds] for kinds in held]


class Recording(DecisionEngine):
    """An engine that keeps what it was offered at the Array_Pattern Decision_Point of each Path."""

    def __init__(self, ctx: Any) -> None:
        super().__init__(ctx)
        self.offered: dict[str, list[Any]] = {}

    def resolve(self, dp: Any, candidates: Any, *rest: Any) -> Any:
        if dp.kind == PATTERN_KIND:
            self.offered[render(dp.path)] = list(candidates)
        return super().resolve(dp, candidates, *rest)


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p15")) / "bundle"))


# Feature: json-schema-inference, Property 15: Array_Pattern soundness and precision
@given(planted(), st.data())
def test_the_array_pattern_is_sound_and_its_schema_precise(bundle: ModelBundle, case: tuple[str, list[list[Any]]], data: st.DataObject) -> None:
    _, arrays = case
    ctx = make_context(RunConfiguration.resolve({"workers": 1, **PATH_BY_PATH, **KEEP_ALL}), bundle)
    engine = Recording(ctx)
    ctx.engine = engine
    view = root_view(build_store(arrays, 3), ctx.flags)
    analyzer = StructureAnalyzer()
    sequences = [tuple(kind_of(value) for value in array) for array in arrays]

    pattern = analyzer.array_pattern(view, ctx)
    if not any(sequences):
        assert pattern is None
        return
    # Soundness: the selected pattern matches every array (none is flagged).
    assert pattern is not None and all(matches(pattern, kinds) for kinds in sequences)

    model = analyzer.infer(view, ctx)
    assert ctx.flags.n_items() == 0
    (entry,) = [one for one in ctx.report.build()["decisions"] if one["kind"] == PATTERN_KIND and one["path"] == "$"]
    assert entry["details"]["pattern"] == pattern.text and "refuted" not in entry["details"] and "not_built" not in entry["details"]
    offered = engine.offered["$"]
    grammar = [one for one in offered if one.outcome == GRAMMAR]
    document, _ = SchemaEmitter().layout(model)
    validator = ctx.validator
    emitted = validator.compile(document)
    assert all(validator.is_valid(emitted, array) for array in arrays)

    (judged,) = [one for one in ctx.report.build()["decisions"] if one["kind"] == "tuple_or_list" and one["path"] == "$"]
    # The pattern is what the schema of the Path already says: one kind at a List, or the one sequence of a Tuple.
    same = (pattern.form == REPEAT and not pattern.prefix and not pattern.at_least_once and judged["selected"] == LIST) or (
        pattern.form == TUPLE_FORM and judged["selected"] == TUPLE
    )
    event(f"pattern form: {pattern.form}; candidate: {bool(grammar)}; selected: {entry['selected']}")
    if inexpressible(pattern) is not None or same:
        # No candidate: the schema of the Path stays, with the pattern beside it unless it is that schema.
        assert grammar == [] and [one.outcome for one in offered] == [PLAIN] and entry["selected"] == PLAIN
        assert (model.root.kw.get(ANNOTATION) == pattern.annotation()) if not same else (ANNOTATION not in model.root.kw)
        return

    # Precision: the constructed schema accepts every observed array and rejects a sequence the pattern does not match.
    (candidate,) = grammar
    assert "items" in candidate.node.kw and ("contains" in candidate.node.kw) == pattern.at_least_once
    assert len(candidate.node.kw.get("prefixItems", [])) == len(pattern.prefix)
    constructed = validator.compile(SchemaEmitter().layout(SchemaModel(candidate.node))[0])
    assert all(validator.is_valid(constructed, array) for array in arrays)
    observed: dict[str, list[Any]] = {}
    for array in arrays:
        for value in array:
            observed.setdefault(kind_of(value), []).append(value)
    assert sorted(observed) == sorted(pattern.kinds)
    wrong = data.draw(st.lists(st.lists(st.sampled_from(sorted(observed)), min_size=len(pattern.prefix), max_size=len(pattern.prefix) + 5), max_size=8))
    for kinds in wrong:
        if not matches(pattern, tuple(kinds)):
            assert not validator.is_valid(constructed, [data.draw(st.sampled_from(observed[kind])) for kind in kinds]), kinds
    # The decision took one of the two, and the emitted schema is the one it took.
    assert entry["selected"] in (GRAMMAR, PLAIN) and ANNOTATION not in model.root.kw
    assert ("contains" in model.root.kw) == (entry["selected"] == GRAMMAR and pattern.at_least_once)
