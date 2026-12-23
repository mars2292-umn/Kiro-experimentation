"""Property 39: Suggestions are ranked and accounted for (Requirements 24.3, 24.4, 24.6, 30.6).

A Corpus_Index is generated (``corpus_index_contents``), with sibling counts,
and written into a Model_Bundle with an acceptance threshold; a Path is drawn
that ends in a field name, below a parent key or not, with scalar values at
it, and up to four sibling keys beside the field in every object that holds
it, mostly keys the index has sibling counts for. Four times in five the name and the parent are ones the index has, and
half the collections hold values of one shape that some generated Constraint
fits, so that suggestions are accepted, compete, and fail each condition.
Each of the two suggesting Techniques is on or off.

Ranking: the suggestions of the Path are recomputed here from the generated
counts. The schemas of ``corpus.exclude_ids`` take no part. By name, the
definitions counted are those whose parent-key context is the Path's when one
such definition is left, and every definition of the name otherwise; the
Confidence of a Constraint is the share of those definitions that declare
it. By siblings, the score of a Constraint is the noisy-OR, over the distinct
normalized sibling names with a definition beside them, of the share of
those definitions that declare it; every score lies in [0, 1]. A Constraint
both suggest is there once, with the higher Confidence, and at equal
Confidence as the name-based Technique's. What the Corpus_Advisor returns is
exactly these, by descending Confidence, then keyword rank, then the bytes
of the value. With every schema excluded nothing is suggested, and no score
uses a count of an excluded schema: the index without those schemas gives
the same.

Accounting: after ``infer_scalar`` every suggestion is in the emitted
Constraints or is listed as rejected, once. A suggestion that failed one of
the five conditions is listed with the Path, the Constraint, the Technique,
its Confidence and the first condition it fails, recomputed here, and with
the number of rejected values exactly when that condition is the
Validator's. No entry names a Constraint that was not suggested.
"""

from __future__ import annotations

import itertools
from fractions import Fraction
from pathlib import Path
from typing import Any

import pytest
from hypothesis import event, given
from hypothesis import strategies as st

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import canonical_value
from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import node_to_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.corpus.advisor import CF_SUGGEST, CONDITIONS, NAME_SUGGEST, NOT_SELECTED, in_kernel_fragment
from jsinfer.corpus.index import KEYWORD_RANK, IndexedSchema
from jsinfer.corpus.normalize import normalize_name
from jsinfer.decide.context import make_context
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.inferrer import ValueInferrer
from tests.conftest import write_corpus_bundle
from tests.strategies import CORPUS_FIELD_NAMES, CORPUS_PARENTS, CORPUS_SIBLINGS, corpus_index_contents, value_technique_states, values_for_suggestions

VALIDATOR = Validator()
STRING_ONLY = ("format", "pattern", "minLength", "maxLength")
NUMBER_ONLY = ("minimum", "maximum")
SUGGESTING = (NAME_SUGGEST, CF_SUGGEST)  # in the order of the `suggestion` Decision_Point
_count = itertools.count()


@pytest.fixture(scope="module")
def directory(tmp_path_factory: pytest.TempPathFactory) -> Path:
    return Path(tmp_path_factory.mktemp("p39"))


def text(value: Any) -> str:
    return canonical_bytes(canonical_value(value)).decode("utf-8")


def expected(schemas: list[IndexedSchema], excluded: tuple[str, ...], name: str, parent: str | None) -> dict[tuple[str, str], Fraction]:
    """The Constraints suggested for a field and their conditional frequencies, from the generated counts."""
    field, context = normalize_name(name), None if parent is None else normalize_name(parent)
    kept = [schema.counts for schema in schemas if schema.id not in excluded]
    here = sum(count for counts in kept for (held, named), count in counts.definitions.items() if (held, named) == (context, field))
    counted = lambda held: here == 0 or held == context  # noqa: E731
    total = sum(count for counts in kept for (held, named), count in counts.definitions.items() if named == field and counted(held))
    declaring: dict[tuple[str, str], int] = {}
    for counts in kept:
        for (held, named, constraint), count in counts.constraints.items():
            if named == field and counted(held):
                declaring[constraint] = declaring.get(constraint, 0) + count
    return {constraint: Fraction(count, total) for constraint, count in declaring.items()}


def expected_beside(schemas: list[IndexedSchema], excluded: tuple[str, ...], keys: list[str]) -> dict[tuple[str, str], Fraction]:
    """The Constraints suggested for a field with siblings of those keys and their scores, from the generated counts."""
    kept = [schema.counts for schema in schemas if schema.id not in excluded]
    missed: dict[tuple[str, str], Fraction] = {}
    for sibling in {normalize_name(key) for key in keys}:
        total = sum(counts.siblings.get(sibling, 0) for counts in kept)
        declaring: dict[tuple[str, str], int] = {}
        for counts in kept:
            for (named, constraint), count in counts.sibling_constraints.items():
                if named == sibling:
                    declaring[constraint] = declaring.get(constraint, 0) + count
        for constraint, count in declaring.items():
            missed[constraint] = missed.get(constraint, Fraction(1)) * (1 - Fraction(count, total))
    return {constraint: 1 - miss for constraint, miss in missed.items()}


def kept_once(by_name: dict[tuple[str, str], Fraction], by_siblings: dict[tuple[str, str], Fraction]) -> dict[tuple[str, str], tuple[str, float]]:
    """Each suggested Constraint once: the Technique whose suggestion is kept, and its Confidence."""
    model = {}
    for constraint in by_name.keys() | by_siblings.keys():
        share, score = by_name.get(constraint), by_siblings.get(constraint)
        named = score is None or (share is not None and float(share) >= float(score))
        model[constraint] = (NAME_SUGGEST, float(share)) if named else (CF_SUGGEST, float(score))  # type: ignore[arg-type]
    return model


def first_failed(keyword: str, value: Any, confidence: float, values: list[Any], cut: float) -> tuple[str, int] | None:
    """The first of the five conditions a suggestion fails for the values, with the values the Validator rejects."""
    if confidence < cut:
        return "confidence", 0
    if not values:
        return "values", 0
    if keyword in STRING_ONLY and not all(isinstance(one, str) for one in values):
        return "type", 0
    if keyword in NUMBER_ONLY and not all(isinstance(one, int | float) and not isinstance(one, bool) for one in values):
        return "type", 0
    try:
        compiled = VALIDATOR.compile({keyword: value})
        rejected = sum(1 for one in values if not VALIDATOR.is_valid(compiled, one))
    except CompileError:
        rejected = len(values)
    if rejected:
        return "validator", rejected
    return None if in_kernel_fragment(keyword) else ("keyword", 0)


# Feature: json-schema-inference, Property 39: Suggestions are ranked and accounted for
@given(corpus_index_contents(), st.data(), values_for_suggestions(), st.sampled_from([0.0, 0.25, 0.5, 0.75, 1.0]), value_technique_states())
def test_suggestions_are_ranked_and_accounted_for(
    directory: Path, contents: tuple[list[IndexedSchema], tuple[str, ...]], data: st.DataObject, values: list[Any], cut: float, state: dict[str, bool]
) -> None:  # fmt: skip
    schemas, excluded = contents
    defined = sorted({(None if held is None else "_".join(held), "_".join(named)) for schema in schemas for held, named in schema.counts.definitions}, key=repr)
    if defined and data.draw(st.integers(0, 4)):
        parent, name = data.draw(st.sampled_from(defined))
        parent = data.draw(st.sampled_from([parent, parent, None, "elsewhere"]))  # its context, none, or one no definition has
    else:
        parent, name = data.draw(st.sampled_from(CORPUS_PARENTS)), data.draw(st.sampled_from(CORPUS_FIELD_NAMES))
    # Three times in four beside a field the index has sibling counts for; now and then beside none.
    beside = ["_".join(sibling) for schema in schemas for sibling in schema.counts.siblings]
    keys = [key for key in dict.fromkeys([*beside, *CORPUS_SIBLINGS, "unheard_of"]) if key != name]
    first = [key for key in beside if key != name][:1] if data.draw(st.integers(0, 3)) else []
    siblings = list(dict.fromkeys([*first, *data.draw(st.lists(st.sampled_from(keys), max_size=3, unique=True))]))
    by_name_on, by_siblings_on = data.draw(st.sampled_from([(True, True), (True, True), (True, False), (False, True), (False, False)]))
    state = {**state, f"techniques.{NAME_SUGGEST}": by_name_on, f"techniques.{CF_SUGGEST}": by_siblings_on}
    bundle = ModelBundle.open(write_corpus_bundle(directory / f"bundle-{next(_count)}", schemas, cut))
    ctx = make_context(RunConfiguration.resolve({**state, "corpus.exclude_ids": list(excluded)}), bundle)
    members = [{name: value, **dict.fromkeys(siblings, 0)} for value in values]
    held = (members if parent is None else [{parent: member} for member in members]) or [{}]
    view = root_view(build_store(held, 3), FlagSet())
    for key in (name,) if parent is None else (parent, name):
        view = view.child_key(key)
    assert len(view) == len(values)

    # Ranking: the conditional frequencies and the scores, each Constraint once, in order.
    def modelled(schemas: list[IndexedSchema], excluded: tuple[str, ...]) -> tuple[dict[Any, Fraction], dict[Any, Fraction]]:
        # Without a value no object holds the field, and it has no sibling.
        return expected(schemas, excluded, name, parent) if by_name_on else {}, expected_beside(schemas, excluded, siblings) if by_siblings_on and values else {}

    by_name, by_siblings = modelled(schemas, excluded)
    model = kept_once(by_name, by_siblings)
    offers = ctx.advisor.suggest(view, ctx)
    assert {(offer.keyword, text(offer.value)): (offer.technique, offer.confidence) for offer in offers} == model and len(offers) == len(model)
    assert all(0 < offer.confidence <= 1 for offer in offers) and all(0 < score <= 1 for score in by_siblings.values())
    assert all(offer.suggestion.share == by_name[offer.keyword, text(offer.value)] for offer in offers if offer.technique == NAME_SUGGEST)
    for constraint in by_name.keys() & by_siblings.keys():
        # Suggested by both: once, with the higher Confidence, and at equal Confidence as the Technique first in the order of the kind.
        share, score = float(by_name[constraint]), float(by_siblings[constraint])
        assert model[constraint] == (max(SUGGESTING, key=lambda technique: (share, score)[SUGGESTING.index(technique)]), max(share, score))
        event(f"suggested by both, {'a tie' if share == score else 'the name higher' if share > score else 'the siblings higher'}")
    keys = [(-offer.confidence, KEYWORD_RANK.get(offer.keyword, len(KEYWORD_RANK)), text(offer.value).encode()) for offer in offers]
    assert keys == sorted(keys) and len(set(keys)) == len(keys)
    # No suggestion comes from an excluded schema: leaving them out of the index gives the same, and leaving all out gives none.
    assert (by_name, by_siblings) == modelled([schema for schema in schemas if schema.id not in excluded], ())
    everything = make_context(RunConfiguration.resolve({**state, "corpus.exclude_ids": [schema.id for schema in schemas]}), bundle)
    assert everything.advisor.suggest(view, everything) == []
    event(f"{min(len(offers), 3)}{'+' if len(offers) > 3 else ''} suggestions")
    event(f"{sum(1 for offer in offers if offer.technique == CF_SUGGEST) and 'some'} from the siblings")
    if not values:
        assert ctx.advisor.accepted(view, ctx) == []
        entries = ctx.report.build()["rejected"]
        listed_empty = sorted((keyword, text(value), entry["reason"]) for entry in entries for keyword, value in entry["candidate"].items())
        assert listed_empty == sorted((offer.keyword, text(offer.value), "confidence" if offer.confidence < cut else "values") for offer in offers)
        return

    # Accounting: emitted, or listed as rejected with the condition.
    found = ValueInferrer().infer_scalar(view, ctx)
    document = node_to_document(found.node)
    entries = [entry for entry in ctx.report.build()["rejected"] if entry["kind"] == "suggestion"]
    suggested = {(offer.keyword, text(offer.value)): offer for offer in offers}
    listed: dict[tuple[str, str], dict[str, Any]] = {}
    for entry in entries:
        assert entry["path"] == ("$." if parent is None else f"$.{parent}.") + name
        ((keyword, value),) = entry["candidate"].items()
        if entry["details"].get("technique") not in SUGGESTING:
            assert entry["reason"] == NOT_SELECTED  # the Constraint of another producer a suggestion was chosen over
            continue
        assert (keyword, text(value)) in suggested and (keyword, text(value)) not in listed
        listed[keyword, text(value)] = entry
        offer = suggested[keyword, text(value)]
        assert (entry["details"]["technique"], entry["details"]["confidence"]) == (offer.technique, offer.confidence)
    for constraint, offer in suggested.items():
        failed = first_failed(offer.keyword, offer.value, offer.confidence, values, cut)
        entry = listed.get(constraint)
        emitted = offer.keyword in document and text(document[offer.keyword]) == constraint[1]
        event(f"failed: {failed[0] if failed else 'none'}")
        if failed is not None:
            assert entry is not None and not (emitted and found.records[offer.keyword].technique in SUGGESTING), (constraint, failed)
            assert entry["reason"] == entry["details"]["condition"] == failed[0] and failed[0] in CONDITIONS
            assert entry["details"].get("rejected_values") == (failed[1] if failed[0] == "validator" else None)
        else:
            assert emitted != (entry is not None), (constraint, document, entry)
            if entry is not None:
                assert entry["reason"] == NOT_SELECTED and "condition" not in entry["details"]
    # An emitted Constraint with the record of a suggesting Technique is one of its accepted suggestions, with its Confidence.
    for keyword, record in found.records.items():
        if record.technique in SUGGESTING:
            offer = suggested[keyword, text(document[keyword])]
            assert (record.technique, record.confidence) == (offer.technique, offer.confidence) and record.support.total == record.support.consistent == len(values)
