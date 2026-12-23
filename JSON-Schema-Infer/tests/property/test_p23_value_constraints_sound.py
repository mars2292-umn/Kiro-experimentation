"""Property 23: Value Constraints are sound (Requirements 13.6, 13.8, 14.1, 14.3, 14.7, 15.3, 16.6, 24.5).

The Observations of a scalar Path are generated as documents that are
arrays of scalars, the five value Techniques are switched on and off at
random, and ``infer_scalar`` runs. Every emitted ``format``, ``pattern``,
``enum`` or ``const`` and bound, each as a schema of its own and all of them
together, must accept every value of the Path under the Validator with
formats asserted. At most one of ``format`` and ``pattern`` is emitted, and
a disabled Technique emits nothing. The collections hold planted string
shapes (codes, identifiers, mixed profiles, literals outside ASCII): an
induced Pattern lies in the Pattern_Fragment, and none stands on a Path with
a selected Format or a Closed_Enum.

The second test does the same for the keys of a Map Path: the Format or
Pattern ``key_constraint`` gives for ``propertyNames`` accepts every key.

The third test gives the objects of such a Path fixed fields beside their
keys and runs the walk. Where the hybrid partition puts the Map entries
under ``patternProperties``, the Pattern matches every Map entry key of the
Path and no field under the Validator, and every Map entry value validates
against the entry's value schema.

The fourth test is the clause on corpus suggestions (24.5). The values are
those of a field whose name a generated Corpus_Index knows, with
``corpus.name_suggest`` on and the acceptance threshold at 0, so that the
Confidence keeps nothing out. The index suggests Constraints the values
satisfy and ones they violate. Every Constraint emitted with the record of
the Technique, alone and with the others of the Path, accepts every value
under the Validator with formats asserted; a suggestion a value violates is
not emitted; and at most one of ``format`` and ``pattern``, and of ``enum``
and ``const``, stands, whoever gave it.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import itertools

import pytest
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.values.inferrer import ValueInferrer
from jsinfer.values.patterns import in_fragment
from tests.conftest import write_bundle, write_corpus_bundle
from tests.strategies import CORPUS_SIBLINGS, corpus_index_contents, keyed_documents, scalar_documents, schema_object_pointers, value_technique_states, values_for_suggestions

VALIDATOR = Validator()
BOUNDS = ("minimum", "maximum", "minLength", "maxLength")
PRODUCED_BY = {
    "x-latent-type": "values.latent_type", "enum": "values.enum_estimation", "const": "values.enum_estimation",
    **dict.fromkeys(BOUNDS, "values.bounds"),
}  # fmt: skip


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p23")) / "bundle"))


# Feature: json-schema-inference, Property 23: Value Constraints are sound
@given(scalar_documents(), value_technique_states())
def test_value_constraints_are_sound(bundle: ModelBundle, documents: list[list[Any]], state: dict[str, bool]) -> None:
    values = [value for document in documents for value in document]
    ctx = make_context(RunConfiguration.resolve(state), bundle)
    view = root_view(build_store(documents, 3), FlagSet()).elements()
    found = ValueInferrer().infer_scalar(view, ctx)
    document = node_to_document(found.node)
    assert set(found.records) == set(document)  # every Constraint has its record

    whole = VALIDATOR.compile(document)
    for value in values:
        assert VALIDATOR.is_valid(whole, value), (document, value)
    for keyword, held in document.items():
        alone = VALIDATOR.compile({keyword: held})
        for value in values:
            assert VALIDATOR.is_valid(alone, value), (keyword, held, value)

    assert not ("format" in document and "pattern" in document)
    assert not ("enum" in document and "const" in document)
    for keyword, technique in PRODUCED_BY.items():
        if not state[f"techniques.{technique}"]:
            assert keyword not in document
    if not state["techniques.values.latent_type"] and not state["techniques.values.format"]:
        assert "format" not in document
    if "pattern" in document:
        producer = found.records["pattern"].technique
        assert producer in ("values.latent_type", "values.pattern") and state[f"techniques.{producer}"]
        if producer == "values.pattern":
            # An induced Pattern: in the fragment, and never beside a Format or on a Closed_Enum.
            assert in_fragment(document["pattern"]) and found.records["pattern"].details["pattern_fragment"] is True
            assert "format" not in document and not found.closed_enum
            strings = {value for value in values if isinstance(value, str)}
            assert strings and all(VALIDATOR.matches_pattern(document["pattern"], text) for text in strings)
    if found.closed_enum:
        assert ("enum" in document or "const" in document) and not any(keyword in document for keyword in BOUNDS)
    if "format" in document:
        assert "minLength" not in document and "maxLength" not in document


# Feature: json-schema-inference, Property 23: Value Constraints are sound
@given(keyed_documents(), value_technique_states())
def test_a_key_constraint_accepts_every_key(bundle: ModelBundle, documents: list[list[dict[str, int]]], state: dict[str, bool]) -> None:
    keys = sorted({key for document in documents for value in document for key in value})
    ctx = make_context(RunConfiguration.resolve(state), bundle)
    view = root_view(build_store(documents, 3), FlagSet()).elements()
    found = ValueInferrer().key_constraint(view, ctx)
    if found is None:
        return
    constraint, record = found
    assert keys and constraint.keyword in ("format", "pattern")
    assert record.technique == constraint.technique == {"format": "values.format", "pattern": "values.pattern"}[constraint.keyword]
    assert state[f"techniques.{record.technique}"]
    names = VALIDATOR.compile({constraint.keyword: constraint.value})
    for key in keys:
        assert VALIDATOR.is_valid(names, key), (constraint, key)
    # As the Map emits it: every object is valid under `propertyNames`.
    whole = VALIDATOR.compile({"propertyNames": {constraint.keyword: constraint.value}})
    assert all(VALIDATOR.is_valid(whole, value) for document in documents for value in document)
    if constraint.keyword == "pattern":
        assert in_fragment(constraint.value) and record.details["pattern_fragment"] is True
        assert record.support.total == sum(len(value) for document in documents for value in document)


# Feature: json-schema-inference, Property 23: Value Constraints are sound
@given(keyed_documents(), value_technique_states(), st.integers(1, 3), st.booleans())
def test_a_pattern_properties_pattern_matches_every_map_entry_key(
    bundle: ModelBundle, documents: list[list[dict[str, int]]], state: dict[str, bool], n_fields: int, induce: bool
) -> None:  # fmt: skip
    # Pattern induction is on in three draws of four: without it no Path takes the `patternProperties` form.
    state = {**state, "techniques.values.pattern": state["techniques.values.pattern"] or induce}
    # The objects of the Map Path, each with fixed fields beside its keys, so that the keys of the Path may be partitioned.
    # The objects are not repeated: where every key recurs the Record is the cheaper encoding and nothing is partitioned.
    fixed = {"id": 7, "name": "n", "ok": True}
    held = [[{**dict(list(fixed.items())[:n_fields]), **value} for value in document] for document in documents]
    objects = [value for document in held for value in document]
    ctx = make_context(RunConfiguration.resolve(state), bundle)
    model = StructureAnalyzer().infer(root_view(build_store(held, 3), FlagSet()), ctx)
    document = SchemaEmitter().layout(model)[0]
    found = [(pointer, node) for pointer, node in schema_object_pointers(document) if "patternProperties" in node]
    event(f"{len(found)} partitioned by a Pattern")
    for pointer, node in found:
        assert pointer == "/items" and state["techniques.values.pattern"]
        fields = sorted(node["properties"])
        ((pattern, below),) = node["patternProperties"].items()
        assert in_fragment(pattern)
        names, values = VALIDATOR.compile({"pattern": pattern}), VALIDATOR.compile(below)
        entries = [(key, member) for value in objects for key, member in value.items() if key not in fields]
        assert entries and not any(VALIDATOR.is_valid(names, key) for key in fields)
        for key, member in entries:
            assert VALIDATOR.is_valid(names, key) and VALIDATOR.is_valid(values, member), (pattern, key, member)
        whole = VALIDATOR.compile(node)
        assert all(VALIDATOR.is_valid(whole, value) for value in objects)


_bundles = itertools.count()


@pytest.fixture(scope="module")
def directory(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return Path(tmp_path_factory.mktemp("p23-suggestions"))


# Feature: json-schema-inference, Property 23: Value Constraints are sound
@given(corpus_index_contents(), st.data(), values_for_suggestions(), value_technique_states())
def test_an_accepted_suggestion_accepts_every_value(
    directory: Path, contents: tuple[list[Any], tuple[str, ...]], data: st.DataObject, values: list[Any], state: dict[str, bool]
) -> None:  # fmt: skip
    schemas, excluded = contents
    # A field the index defines, under one of its contexts or under none.
    parent, name = data.draw(st.sampled_from(sorted({(held, named) for schema in schemas for held, named in schema.counts.definitions}, key=repr)))
    keys = ("_".join(name),) if parent is None or data.draw(st.booleans()) else ("_".join(parent), "_".join(name))
    # Beside it, in every object that holds it, some fields the index may have sibling counts for.
    siblings = data.draw(st.lists(st.sampled_from([key for key in CORPUS_SIBLINGS if key != keys[-1]]), max_size=3, unique=True))
    held = [{keys[-1]: value, **dict.fromkeys(siblings, 0)} for value in values]
    for key in reversed(keys[:-1]):
        held = [{key: value} for value in held]
    if not values:
        return
    bundle = ModelBundle.open(write_corpus_bundle(directory / f"bundle-{next(_bundles)}", schemas, 0.0))
    on = {"techniques.corpus.name_suggest": True, "techniques.corpus.cf_suggest": True}
    ctx = make_context(RunConfiguration.resolve({**state, **on, "corpus.exclude_ids": list(excluded)}), bundle)
    view = root_view(build_store(held, 3), FlagSet())
    for key in keys:
        view = view.child_key(key)
    offers = ctx.advisor.suggest(view, ctx)  # by the name and by the siblings, each Constraint once
    found = ValueInferrer().infer_scalar(view, ctx)
    document = node_to_document(found.node)
    assert set(found.records) == set(document)

    whole = VALIDATOR.compile(document)
    assert all(VALIDATOR.is_valid(whole, value) for value in values), (document, values)
    suggested = [keyword for keyword, record in found.records.items() if record.technique in ("corpus.name_suggest", "corpus.cf_suggest")]
    event(f"{len(offers) and 'some'} suggested, {len(suggested)} emitted")
    event(f"{sum(1 for keyword in suggested if found.records[keyword].technique == 'corpus.cf_suggest') and 'some'} emitted from the siblings")
    for keyword in suggested:
        assert any((offer.keyword, offer.value) == (keyword, document[keyword]) for offer in offers)  # no other Constraint has the record
        alone = VALIDATOR.compile({keyword: document[keyword]})
        for value in values:
            assert VALIDATOR.is_valid(alone, value), (keyword, document[keyword], value)
        if keyword == "format":
            assert all(VALIDATOR.satisfies_format(document[keyword], value) for value in values if isinstance(value, str))
        assert found.records[keyword].support.total == found.records[keyword].support.consistent == len(values)
    # A suggestion some value violates is not emitted, and none is emitted for a type its keyword does not apply to.
    for offer in offers:
        emitted = offer.keyword in suggested and document[offer.keyword] == offer.value
        try:
            alone = VALIDATOR.compile(offer.suggestion.constraint)
            violated = not all(VALIDATOR.is_valid(alone, value) for value in values)
        except Exception:  # noqa: BLE001 - a Constraint that does not compile accepts nothing
            violated = True
        if violated:
            event("a suggestion the data violates")
            assert not emitted, (offer, values)
        if offer.keyword in ("format", "pattern", "minLength", "maxLength") and not all(isinstance(value, str) for value in values):
            assert not emitted
        if offer.keyword in ("minimum", "maximum") and not all(isinstance(value, int | float) and not isinstance(value, bool) for value in values):
            assert not emitted
    assert not ("format" in document and "pattern" in document)
    assert not ("enum" in document and "const" in document)
    assert "multipleOf" not in document  # outside the Kernel_Fragment

