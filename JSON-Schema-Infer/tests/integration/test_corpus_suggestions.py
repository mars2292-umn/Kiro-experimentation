"""The Corpus_Index of the Model_Bundle trained from the fixture corpus, and runs that take suggestions from it (tasks 50.1 and 50.4),
by the name of a field and by its siblings (task 58)."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from pathlib import Path
from typing import Any

import pytest

import jsinfer
from jsinfer.bench.splits import TRAIN, VAL, SchemaSplit
from jsinfer.config.run_config import RunConfiguration
from jsinfer.corpus.index import CorpusIndex
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import CORPUS_INDEX, CORPUS_PATHS, ModelBundle
from jsinfer.learn.features import feature_spec
from tests.conftest import TINY_TRAINING

SPLIT = SchemaSplit.load(TINY_TRAINING.parent / "corpus" / "split.json")
NAME_SUGGEST, CF_SUGGEST = "corpus.name_suggest", "corpus.cf_suggest"
EMAILS = [{"email": f"user{i}@host{i % 3}.example", "n": i} for i in range(12)]
# The Value_Inferrer's own Format detection is off, and so is the Semantic_Type_Classifier the tiny bundle holds, so that a
# Format on `email` can only be the suggested one.
OWN_FORMATS_OFF = {"techniques.values.format": False, "techniques.values.latent_type": False, "techniques.values.semantic_type": False}


@pytest.fixture(scope="module")
def index(tiny_bundle: Path) -> CorpusIndex:
    found = ModelBundle.open(tiny_bundle, feature_spec()).corpus_index()
    assert isinstance(found, CorpusIndex)
    return found


def rows(index: CorpusIndex, table: str, name: str) -> list[tuple[Any, ...]]:
    with sqlite3.connect(f"file:{index.path}?mode=ro", uri=True) as held:
        return held.execute(f"select * from {table} where name = ? order by parent, schema_id", (json.dumps([name]),)).fetchall()  # noqa: S608


def run(bundle: Path, **settings: Any) -> Any:
    return jsinfer.infer(EMAILS, RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **OWN_FORMATS_OFF, **settings}))


def test_the_index_and_the_path_sets_are_listed_with_their_digests(tiny_bundle: Path) -> None:
    listed = json.loads((tiny_bundle / "manifest.json").read_bytes())["artifacts"]
    assert (listed[CORPUS_INDEX]["path"], listed[CORPUS_PATHS]["path"]) == ("corpus/index.sqlite", "corpus/paths.jsonl")
    for name in (CORPUS_INDEX, CORPUS_PATHS):
        assert hashlib.sha256((tiny_bundle / listed[name]["path"]).read_bytes()).hexdigest() == listed[name]["sha256"]
    lines = [json.loads(line) for line in (tiny_bundle / "corpus" / "paths.jsonl").read_text().splitlines()]
    assert [line["id"] for line in lines] == sorted(SPLIT.ids(TRAIN)) and all(line["paths"] == sorted(line["paths"]) and line["paths"] for line in lines)
    assert "$.entries[*].email" in lines[0]["paths"]


def test_the_counts_of_two_field_names_match_a_hand_count(index: CorpusIndex) -> None:
    """`title`: at the top of `playlist` and of `recipe`, below `tracks` in `playlist`, below `books` in `library-catalog`;
    no definition declares a suggestible Constraint. `email`: below `entries` in `address-book`, with `format: email`."""
    assert rows(index, "fields", "title") == [
        ('["title"]', '["books"]', "library-catalog", 1), ('["title"]', '["tracks"]', "playlist", 1),
        ('["title"]', "null", "playlist", 1), ('["title"]', "null", "recipe", 1),
    ]  # fmt: skip
    assert rows(index, "constraints", "title") == [] and index.lookup(("title",)) == [] and index.lookup(("title",), ("tracks",)) == []
    assert rows(index, "fields", "email") == [('["email"]', '["entries"]', "address-book", 1)]
    assert rows(index, "constraints", "email") == [('["email"]', '["entries"]', "address-book", "format", '"email"', 1)]
    for parent in (("entries",), None, ("elsewhere",)):  # with its context, and without one that matches
        assert [(one.keyword, one.value, one.declaring, one.definitions, one.confidence) for one in index.lookup(("email",), parent)] == [("format", "email", 1, 1, 1.0)]
    assert index.lookup(("email",), exclude=("address-book",)) == []


def test_a_schema_outside_the_training_split_contributes_no_row(index: CorpusIndex) -> None:
    """`org-chart` has a `title` and `contact-card` an `email` with the Format: both are of the validation split."""
    assert index.schema_ids() == sorted(SPLIT.ids(TRAIN)) and {"org-chart", "contact-card"} <= set(SPLIT.ids(VAL))
    with sqlite3.connect(f"file:{index.path}?mode=ro", uri=True) as held:
        for table in ("schemas", "fields", "constraints", "siblings", "sibling_constraints"):
            found = {row[0] for row in held.execute(f"select distinct schema_id from {table}")}  # noqa: S608
            assert found <= set(SPLIT.ids(TRAIN)) and found, table


def test_the_sibling_counts_match_a_hand_count(index: CorpusIndex) -> None:
    """Beside a `fullName`: `email`, `phones` and `group` in the entries of `address-book`, and `born` in the `person` of
    `library-catalog`. `email` declares its Format, `group` its `enum`, `born` its two bounds; the Pattern of `phones` is
    on its elements."""
    group = ("enum", '["family","friends","work"]')
    assert index.has_siblings() and index.beside(("full", "name")) == (4, {("format", '"email"'): 1, group: 1, ("minimum", "1400"): 1, ("maximum", "2020"): 1})
    assert index.beside(("full", "name"), {"library-catalog"}) == (3, {("format", '"email"'): 1, group: 1})
    # Beside `group` its own `enum` is not counted, and `owner` has `entries` alone beside it.
    assert index.beside(("group",)) == (3, {("format", '"email"'): 1}) and index.beside(("entries",)) == (1, {})
    scores = {(one.keyword, one.confidence) for one in index.cf_scores([("full", "name"), ("phones",), ("group",)])}
    # The Format: 1 - (1 - 1/4)(1 - 1/3)(1 - 1/3). The `enum`: 1 - (1 - 1/4)(1 - 1/3).
    assert scores == {("format", 2 / 3), ("enum", 0.5), ("minimum", 0.25), ("maximum", 0.25)}


PEOPLE = [{"fullName": f"Person {i}", "phones": [f"555-{1000 + i}"], "group": ("family", "friends", "work")[i % 3], "contact": f"user{i}@host{i % 3}.example"} for i in range(12)]
"""No schema of the fixture corpus has a field named `contact`; its siblings are those of the `email` of `address-book`."""


def people(bundle: Path, **settings: Any) -> Any:
    return jsinfer.infer(PEOPLE, RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **OWN_FORMATS_OFF, **settings}))


def test_a_field_no_schema_names_gets_the_format_of_its_siblings(tiny_bundle: Path, index: CorpusIndex) -> None:
    assert index.lookup(("contact",)) == []
    on, off = people(tiny_bundle), people(tiny_bundle, **{"techniques.corpus.cf_suggest": False})
    assert on.document["properties"]["contact"]["format"] == "email" and "format" not in off.document["properties"]["contact"]
    (decision,) = [entry for entry in on.report["decisions"] if entry["kind"] == "string_constraint" and entry["path"] == "$.contact"]
    assert decision["selected"] == "format: email" and [(c.get("technique"), c["outcome"]) for c in decision["candidates"]] == [(CF_SUGGEST, "format: email")]
    (record,) = [record for record in on.schema.provenance.values() if record.technique == CF_SUGGEST]
    assert record.confidence == 2 / 3 and record.support.total == record.support.consistent == len(PEOPLE)
    # The other Constraints the siblings score are listed with the condition they fail at the field.
    listed = [entry for entry in on.report["rejected"] if entry["path"] == "$.contact" and entry["details"].get("technique") == CF_SUGGEST]
    assert {(next(iter(entry["candidate"])), entry["reason"], entry["details"]["confidence"]) for entry in listed} == {
        ("enum", "validator", 0.5), ("minimum", "type", 0.25), ("maximum", "type", 0.25),
    }  # fmt: skip
    for section in ("decisions", "rejected", "substitutions"):
        assert CF_SUGGEST not in json.dumps(off.report[section]), section
    validator = Validator()
    compiled = validator.compile(on.document)
    flagged = {item["document"] for item in on.report["outliers"]["items"]}
    assert len(flagged) < len(PEOPLE) and all(validator.is_valid(compiled, document) for at, document in enumerate(PEOPLE) if at not in flagged)
    # The same with more workers, and nothing of a schema the run leaves out: beside `fullName` there is then `born` alone.
    more = people(tiny_bundle, workers=2)
    assert (more.schema_bytes, more.report["rejected"], more.report["decisions"]) == (on.schema_bytes, on.report["rejected"], on.report["decisions"])
    assert "format" not in people(tiny_bundle, **{"corpus.exclude_ids": ["address-book"]}).document["properties"]["contact"]


def test_a_field_named_email_gets_the_format_from_the_index(tiny_bundle: Path) -> None:
    on, off = run(tiny_bundle), run(tiny_bundle, **{"techniques.corpus.name_suggest": False})
    assert on.document["properties"]["email"]["format"] == "email" and "format" not in off.document["properties"]["email"]
    (decision,) = [entry for entry in on.report["decisions"] if entry["kind"] == "string_constraint" and entry["path"] == "$.email"]
    assert decision["selected"] == "format: email" and (NAME_SUGGEST, "format: email") in {(c.get("technique"), c["outcome"]) for c in decision["candidates"]}
    # With the Technique off nothing of it is in the schema or in what the report says of the Paths.
    for section in ("decisions", "rejected", "substitutions"):
        assert NAME_SUGGEST not in json.dumps(off.report[section]), section
    validator = Validator()
    for result in (on, off):
        compiled = validator.compile(result.document)
        flagged = {item["document"] for item in result.report["outliers"]["items"]}  # the trained outlier cut-offs flag some
        assert len(flagged) < len(EMAILS) and all(validator.is_valid(compiled, document) for at, document in enumerate(EMAILS) if at not in flagged)
    # A schema of the index left out of the run suggests nothing.
    assert "format" not in run(tiny_bundle, **{"corpus.exclude_ids": ["address-book"]}).document["properties"]["email"]


def test_a_run_on_the_empty_bundle_completes_and_records_the_substitution(empty_bundle: Path, tiny_bundle: Path) -> None:
    result = run(empty_bundle)
    assert "format" not in result.document["properties"]["email"]
    entries = [(entry["name"], entry["kind"], entry["reason"]) for entry in result.report["substitutions"] if entry["technique"] == NAME_SUGGEST]
    # The Corpus_Index where the Technique reads nothing else, the Learned_Threshold where it reads one: that is looked at first.
    assert entries == [(CORPUS_INDEX, "string_constraint", "missing"), ("corpus.suggest_min_confidence", "suggestion", "missing")]
    # The same two for the suggestions by the siblings, which read the one index and the one threshold.
    assert entries == [(entry["name"], entry["kind"], entry["reason"]) for entry in result.report["substitutions"] if entry["technique"] == CF_SUGGEST]
    assert [entry for entry in result.report["substitutions"] if entry["technique"] == NAME_SUGGEST][0]["fallback"]
    assert not any(entry["kind"] == "suggestion" for entry in [*result.report["decisions"], *result.report["rejected"]])
    assert result.schema_bytes == run(empty_bundle, **{"techniques.corpus.name_suggest": False, "techniques.corpus.cf_suggest": False}).schema_bytes
