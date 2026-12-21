"""Property 39: Suggestions are ranked and accounted for (Requirements 24.3, 24.4, 24.6, 30.6).

A Corpus_Index is generated (``corpus_index_contents``) and written into a
Model_Bundle with an acceptance threshold; a Path is drawn that ends in a
field name, below a parent key or not, with scalar values at it. Four
times in five the name and the parent are ones the index has, and half the
collections hold values of one shape that some generated Constraint fits,
so that suggestions are accepted, compete, and fail each condition.

Ranking: the suggestions of the Path are recomputed here from the generated
counts. The schemas of ``corpus.exclude_ids`` take no part; the definitions
counted are those whose parent-key context is the Path's when one such
definition is left, and every definition of the name otherwise; the
Confidence of a Constraint is the share of those definitions that declare
it. What the Corpus_Advisor returns is exactly these, by descending
Confidence, then keyword rank, then the bytes of the value. With every
schema excluded nothing is suggested.

Accounting: after ``infer_scalar`` every suggestion is in the emitted
Constraints or is listed as rejected, once. A suggestion that failed one of
the five conditions is listed with the Path, the Constraint, the Technique,
its Confidence and the first condition it fails, recomputed here, and with
the number of rejected values exactly when that condition is the
Validator's. No entry names a Constraint that was not suggested.

The clauses on collaborative-filtering scores and on duplicate suggestions
keeping the higher Confidence wait for the task that builds that Technique.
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
from jsinfer.corpus.advisor import CONDITIONS, NAME_SUGGEST, NOT_SELECTED, in_kernel_fragment
from jsinfer.corpus.index import KEYWORD_RANK, IndexedSchema
from jsinfer.corpus.normalize import normalize_name
from jsinfer.decide.context import make_context
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.values.inferrer import ValueInferrer
from tests.conftest import write_corpus_bundle
from tests.strategies import CORPUS_FIELD_NAMES, CORPUS_PARENTS, corpus_index_contents, value_technique_states, values_for_suggestions

VALIDATOR = Validator()
STRING_ONLY = ("format", "pattern", "minLength", "maxLength")
NUMBER_ONLY = ("minimum", "maximum")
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
    bundle = ModelBundle.open(write_corpus_bundle(directory / f"bundle-{next(_count)}", schemas, cut))
    ctx = make_context(RunConfiguration.resolve({**state, "corpus.exclude_ids": list(excluded)}), bundle)
    held = [{name: value} if parent is None else {parent: {name: value}} for value in values] or [{}]
    view = root_view(build_store(held, 3), FlagSet())
    for key in (name,) if parent is None else (parent, name):
        view = view.child_key(key)
    assert len(view) == len(values)

    # Ranking: the conditional frequencies, in order.
    model = expected(schemas, excluded, name, parent)
    offers = ctx.advisor.suggest(view, ctx)
    assert {(offer.keyword, text(offer.value)): offer.suggestion.share for offer in offers} == model and len(offers) == len(model)
    assert all(offer.confidence == float(share) and 0 < offer.confidence <= 1 for offer, share in zip(offers, map(model.get, [(o.keyword, text(o.value)) for o in offers]), strict=True))
    keys = [(-offer.suggestion.share, KEYWORD_RANK.get(offer.keyword, len(KEYWORD_RANK)), text(offer.value).encode()) for offer in offers]
    assert keys == sorted(keys) and len(set(keys)) == len(keys)
    assert [offer.confidence for offer in offers] == sorted((offer.confidence for offer in offers), reverse=True)
    # No suggestion comes from an excluded schema: leaving them out of the index gives the same, and leaving all out gives none.
    assert model == expected([schema for schema in schemas if schema.id not in excluded], (), name, parent)
    everything = make_context(RunConfiguration.resolve({**state, "corpus.exclude_ids": [schema.id for schema in schemas]}), bundle)
    assert everything.advisor.suggest(view, everything) == []
    event(f"{min(len(offers), 3)}{'+' if len(offers) > 3 else ''} suggestions")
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
        if entry["details"].get("technique") != NAME_SUGGEST:
            assert entry["reason"] == NOT_SELECTED  # the Constraint of another producer a suggestion was chosen over
            continue
        assert (keyword, text(value)) in suggested and (keyword, text(value)) not in listed
        listed[keyword, text(value)] = entry
        assert entry["details"]["confidence"] == suggested[keyword, text(value)].confidence
    for constraint, offer in suggested.items():
        failed = first_failed(offer.keyword, offer.value, offer.confidence, values, cut)
        entry = listed.get(constraint)
        emitted = offer.keyword in document and text(document[offer.keyword]) == constraint[1]
        event(f"failed: {failed[0] if failed else 'none'}")
        if failed is not None:
            assert entry is not None and not (emitted and found.records[offer.keyword].technique == NAME_SUGGEST), (constraint, failed)
            assert entry["reason"] == entry["details"]["condition"] == failed[0] and failed[0] in CONDITIONS
            assert entry["details"].get("rejected_values") == (failed[1] if failed[0] == "validator" else None)
        else:
            assert emitted != (entry is not None), (constraint, document, entry)
            if entry is not None:
                assert entry["reason"] == NOT_SELECTED and "condition" not in entry["details"]
    # An emitted Constraint with the Technique's record is one of the accepted suggestions, with its Confidence.
    for keyword, record in found.records.items():
        if record.technique == NAME_SUGGEST:
            offer = suggested[keyword, text(document[keyword])]
            assert record.confidence == offer.confidence and record.support.total == record.support.consistent == len(values)
