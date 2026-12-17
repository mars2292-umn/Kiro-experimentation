"""The schema fixtures, loaded, emitted and loaded again (Requirements 2.8 and 2.9, task 15.7).

Every test here is parametrized over ``corpus_schema`` and names no schema: it runs over whatever the fixture
yields: the hand-written schemas, and those of the pinned corpus when its checkouts are configured.
"""

from __future__ import annotations

import json
from typing import Any

from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from tests.conftest import SCHEMA_FIXTURES, corpus_schemas

VALIDATOR = Validator()
LOADER = SchemaLoader(VALIDATOR)
EMITTER = SchemaEmitter()


def test_a_test_document_gets_the_verdict_its_fixture_states(corpus_schema: tuple[str, Any, list, list]) -> None:
    name, schema, positives, negatives = corpus_schema
    if not (SCHEMA_FIXTURES / f"{name}.json").is_file():
        return  # what a test file of SchemaStore shows is the claim of its authors, and not every one is right by the draft
    compiled = VALIDATOR.compile(schema)
    assert [VALIDATOR.is_valid(compiled, document) for document in positives] == [True] * len(positives)
    assert [VALIDATOR.is_valid(compiled, document) for document in negatives] == [False] * len(negatives)


def test_a_fully_supported_schema_survives_emit_and_load(corpus_schema: tuple[str, Any, list, list]) -> None:
    _, schema, _, _ = corpus_schema
    model = LOADER.load(schema)
    if not model.fully_supported:
        return
    emitted = EMITTER.emit(model)
    again = LOADER.load(emitted)
    assert again == model and again.fully_supported and not again.dialect_assumed and again.ignored == []
    assert EMITTER.emit(again) == emitted


def test_the_emitted_form_gives_every_test_document_the_original_verdict(corpus_schema: tuple[str, Any, list, list]) -> None:
    _, schema, positives, negatives = corpus_schema
    model = LOADER.load(schema)
    if not model.fully_supported:
        return
    original = VALIDATOR.compile(schema)  # under its declared draft
    emitted = VALIDATOR.compile(json.loads(EMITTER.emit(model)))
    assert emitted.draft == "2020-12"
    for document in [*positives, *negatives]:
        assert VALIDATOR.is_valid(emitted, document) is VALIDATOR.is_valid(original, document), document


def test_the_fixtures_cover_every_draft_keyword_and_translated_construct() -> None:
    """About the hand-written fixtures themselves, so it reads the directory, not the parameter."""
    from jsinfer.io.emit import KEYWORD_ORDER
    from jsinfer.io.validator import declared_draft

    entries = [entry for entry in corpus_schemas() if (SCHEMA_FIXTURES / f"{entry[0]}.json").is_file()]
    assert len(entries) >= 12
    drafts = [declared_draft(schema) for _, schema, _, _ in entries]
    for draft in ("draft-04", "draft-06", "draft-07", "2019-09", "2020-12"):
        assert drafts.count(draft) >= 2, draft
    used: set[str] = set()
    translated: set[str] = set()
    for _, schema, positives, negatives in entries:
        assert len(positives) >= 2 and len(negatives) >= 3
        model = LOADER.load(schema)
        assert model.fully_supported
        used |= {keyword for _, node in model.nodes() for keyword in node.kw}
        translated |= {keyword for keyword, _, _ in model.translations} | {keyword for _, keyword in model.ignored}
    assert used >= set(KEYWORD_ORDER) - {"$schema"} | {"$defs"}
    assert translated >= {"definitions", "items", "additionalItems", "dependencies", "id", "minimum", "maximum"}
