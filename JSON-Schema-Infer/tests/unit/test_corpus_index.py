"""The Corpus_Index: the field definitions of a schema, the two files, the lookup (tasks 50.1 and 50.2), and the
sibling counts with their scores (task 58.1)."""

from __future__ import annotations

import sqlite3
from pathlib import Path
from typing import Any

import pytest

from jsinfer.corpus.index import (
    PAGE_SIZE, SIBLING_TABLES, SUGGESTIBLE, USER_VERSION, CorpusIndex, FieldCounts, IndexedSchema, Suggestion, constraint_text, field_counts, index_bytes,
    indexed_schema, paths_bytes, ranked,
)  # fmt: skip
from jsinfer.io.load import load_schema

ORDERS = {
    "type": "object",
    "properties": {
        "email": {"type": "string", "format": "email"},
        "customer": {"type": "object", "properties": {"email": {"type": "string", "format": "email", "maxLength": 254}, "full_name": {"type": "string", "minLength": 1}}},
        "lines": {"type": "array", "items": {"anyOf": [{"type": "object", "properties": {"unitPrice": {"type": "number", "minimum": 0.0}}}, {"$ref": "#/$defs/note"}]}},
    },
    "$defs": {"note": {"type": "object", "properties": {"text": {"type": "string", "maxLength": 80.0}, "level": {"enum": ["b", "a", "b", 1.0]}}}},
}  # fmt: skip
USERS = {"type": "object", "properties": {"Email": {"type": "string"}, "customer": {"properties": {"EMAIL": {"type": "string", "format": "idn-email", "maxLength": 254}}}}}
STAFF = {"type": "object", "properties": {"email": {"type": "string", "format": "email", "pattern": "@"}, "unit_price": {"type": "integer", "minimum": 0, "maximum": 10}}}


def schema(schema_id: str, document: Any, source: str = "fixture") -> IndexedSchema:
    return indexed_schema(schema_id, source, load_schema(document), 8, 1000)


SCHEMAS = [schema("orders", ORDERS), schema("users", USERS), schema("staff", STAFF, "other")]


@pytest.fixture
def index(tmp_path: Path) -> CorpusIndex:
    (tmp_path / "index.sqlite").write_bytes(index_bytes(SCHEMAS))
    return CorpusIndex(tmp_path / "index.sqlite")


def found(suggestions: list[Suggestion]) -> list[tuple[str, Any, int, int]]:
    return [(one.keyword, one.value, one.declaring, one.definitions) for one in suggestions]


# --- what is indexed -----------------------------------------------------------------------------


def test_a_field_definition_is_an_entry_under_properties_at_any_depth() -> None:
    counts = field_counts(load_schema(ORDERS))
    email, customer, lines = ("email",), ("customer",), ("lines",)
    # The parent-key context is the nearest enclosing property: through `items` and `anyOf`, and none below `$defs`.
    assert counts.definitions == {
        (None, email): 1, (None, customer): 1, (None, lines): 1, (customer, email): 1, (customer, ("full", "name")): 1, (lines, ("unit", "price")): 1,
        (None, ("text",)): 1, (None, ("level",)): 1,
    }  # fmt: skip
    assert counts.constraints == {
        (None, email, ("format", '"email"')): 1, (customer, email, ("format", '"email"')): 1, (customer, email, ("maxLength", "254")): 1,
        (customer, ("full", "name"), ("minLength", "1")): 1, (lines, ("unit", "price"), ("minimum", "0")): 1,
        (None, ("text",), ("maxLength", "80")): 1, (None, ("level",), ("enum", '[1,"a","b"]')): 1,
    }  # fmt: skip


def test_the_siblings_of_a_definition_are_the_other_entries_of_its_properties() -> None:
    counts = field_counts(load_schema(ORDERS))
    email, customer, lines, full_name, text, level = ("email",), ("customer",), ("lines",), ("full", "name"), ("text",), ("level",)
    # By a name: the definitions that have a sibling of that name. `unitPrice` is alone in its `properties`.
    assert counts.siblings == {email: 3, customer: 2, lines: 2, full_name: 1, text: 1, level: 1}
    assert counts.sibling_constraints == {
        (customer, ("format", '"email"')): 1, (lines, ("format", '"email"')): 1, (full_name, ("format", '"email"')): 1, (full_name, ("maxLength", "254")): 1,
        (email, ("minLength", "1")): 1, (level, ("maxLength", "80")): 1, (text, ("enum", '[1,"a","b"]')): 1,
    }  # fmt: skip


def test_a_definition_counts_once_for_a_sibling_name_and_never_for_itself() -> None:
    user_id, x = ("user", "id"), ("x",)
    counts = field_counts(load_schema({"properties": {"user_id": {"format": "uuid"}, "userId": {"minLength": 1}, "x": {}}}))
    # Each of the two `user id` definitions has the other as a sibling of its own name; `x` has two siblings of one name.
    assert counts.siblings == {user_id: 3, x: 2}
    assert counts.sibling_constraints == {(user_id, ("format", '"uuid"')): 1, (x, ("format", '"uuid"')): 1, (user_id, ("minLength", "1")): 1, (x, ("minLength", "1")): 1}
    alone = field_counts(load_schema({"properties": {"a": {"format": "uuid"}}}))
    assert alone.siblings == {} and alone.sibling_constraints == {}
    # The entries of two `properties` are no siblings of each other.
    apart = field_counts(load_schema({"allOf": [{"properties": {"a": {"format": "uuid"}}}, {"properties": {"b": {"minLength": 1}}}]}))
    assert apart.siblings == {} and len(apart.definitions) == 2


def test_a_constraint_is_a_suggestible_keyword_with_its_canonical_value() -> None:
    assert SUGGESTIBLE == ("format", "pattern", "enum", "minimum", "maximum", "minLength", "maxLength")
    assert constraint_text("minimum", 2.0) == constraint_text("minimum", 2) == "2" and constraint_text("maximum", 0.5) == "0.5"
    assert constraint_text("enum", ["b", {"y": 1, "x": 1.0}, "a", "b"]) == constraint_text("enum", ["a", "b", {"x": 1, "y": 1}])
    # A value the keyword cannot have is no Constraint.
    assert constraint_text("format", 3) is None and constraint_text("maxLength", "3") is None and constraint_text("minimum", True) is None
    assert constraint_text("enum", []) is None and constraint_text("enum", "a") is None


# --- the files -----------------------------------------------------------------------------------


def test_the_bytes_of_both_files_depend_on_their_content_alone(tmp_path: Path) -> None:
    first, again = index_bytes(SCHEMAS), index_bytes(list(reversed(SCHEMAS)))
    assert first == again and first != index_bytes(SCHEMAS[:2])
    (tmp_path / "index.sqlite").write_bytes(first)
    connection = sqlite3.connect(tmp_path / "index.sqlite")
    pragma = {name: connection.execute(f"PRAGMA {name}").fetchone()[0] for name in ("page_size", "auto_vacuum", "user_version")}
    assert pragma == {"page_size": PAGE_SIZE, "auto_vacuum": 0, "user_version": USER_VERSION}
    assert [row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")] == [
        "constraints", "fields", "schemas", "sibling_constraints", "siblings",
    ]  # fmt: skip
    # Every row has the identifier of its schema, and no column holds a time.
    for table in ("fields", "constraints", "schemas", *SIBLING_TABLES):
        columns = [row[1] for row in connection.execute(f"PRAGMA table_info({table})")]
        assert "schema_id" in columns and not {"created", "time", "timestamp"} & set(columns)
    assert connection.execute("SELECT schema_id, source FROM schemas ORDER BY 1").fetchall() == [("orders", "fixture"), ("staff", "other"), ("users", "fixture")]
    assert connection.execute("SELECT sibling, schema_id, definitions FROM siblings WHERE sibling = '[\"email\"]' ORDER BY 2").fetchall() == [
        ('["email"]', "orders", 3), ('["email"]', "staff", 1), ('["email"]', "users", 1),
    ]  # fmt: skip
    assert connection.execute("SELECT * FROM sibling_constraints WHERE schema_id = 'staff' ORDER BY 1, 3, 4").fetchall() == [
        ('["email"]', "staff", "maximum", "10", 1), ('["email"]', "staff", "minimum", "0", 1),
        ('["unit","price"]', "staff", "format", '"email"', 1), ('["unit","price"]', "staff", "pattern", '"@"', 1),
    ]  # fmt: skip
    connection.close()
    with pytest.raises(ValueError, match="one identifier"):
        index_bytes([SCHEMAS[0], SCHEMAS[0]])


def test_the_path_sets_are_written_a_schema_a_line_in_order() -> None:
    lines = paths_bytes(reversed(SCHEMAS)).decode().splitlines()
    assert [line[: line.index(",")] for line in lines] == ['{"id":"orders"', '{"id":"staff"', '{"id":"users"']
    assert lines[1] == '{"id":"staff","paths":["$","$.email","$.unit_price"],"source":"other"}'
    assert '"$.customer.full_name"' in lines[0] and '"$.lines[*].unit_price"' in lines[0]
    assert paths_bytes(SCHEMAS) == paths_bytes(reversed(SCHEMAS)) and paths_bytes([]) == b""


# --- the lookup ----------------------------------------------------------------------------------


def test_the_frequency_is_over_the_definitions_of_the_context_when_there_is_one(index: CorpusIndex) -> None:
    # Five definitions of `email` in all: two under `customer`, three under no property.
    below = index.lookup(("email",), ("customer",))
    assert found(below) == [("maxLength", 254, 2, 2), ("format", "email", 1, 2), ("format", "idn-email", 1, 2)]
    assert [one.confidence for one in below] == [1.0, 0.5, 0.5]
    top = index.lookup(("email",), None)
    assert found(top) == [("format", "email", 2, 3), ("pattern", "@", 1, 3)]
    # No definition of the name has this context: every definition of the name counts.
    anywhere = index.lookup(("email",), ("billing",))
    assert found(anywhere) == [("format", "email", 3, 5), ("maxLength", 254, 2, 5), ("format", "idn-email", 1, 5), ("pattern", "@", 1, 5)]
    assert [one.confidence for one in anywhere] == [0.6, 0.4, 0.2, 0.2]
    assert index.lookup(("unit", "price"), ("lines",)) == index.lookup(["unit", "price"], ["lines"]) != []
    assert index.lookup(("nobody",), None) == [] and index.lookup((), None) == []


def test_a_tie_in_frequency_goes_by_the_keyword_and_then_by_the_value() -> None:
    def one(keyword: str, value: Any, declaring: int = 1) -> Suggestion:
        return Suggestion(keyword, value, declaring / 2, declaring, 2)

    given = [one("maximum", 5), one("pattern", "b"), one("format", "uri"), one("enum", ["a"]), one("pattern", "a"), one("minLength", 1), one("format", "email"), one("minimum", 0, 2)]
    assert [(held.keyword, held.value) for held in ranked(given)] == [
        ("minimum", 0), ("enum", ["a"]), ("format", "email"), ("format", "uri"), ("pattern", "a"), ("pattern", "b"), ("minLength", 1), ("maximum", 5),
    ]  # fmt: skip
    assert ranked(reversed(given)) == ranked(given)


def test_an_excluded_schema_takes_no_part(index: CorpusIndex) -> None:
    assert index.schema_ids() == ["orders", "staff", "users"] and index.schema_ids({"staff"}) == ["orders", "users"]
    without = index.lookup(("email",), None, {"staff"})
    assert found(without) == [("format", "email", 1, 2)]
    # Without `users` and `orders` no definition has the context, so the name alone is looked up.
    assert found(index.lookup(("email",), ("customer",), ["users", "orders"])) == [("format", "email", 1, 1), ("pattern", "@", 1, 1)]
    assert index.lookup(("email",), None, {"orders", "users", "staff"}) == []
    assert found(index.lookup(("unit", "price"), ("basket",))) == [("minimum", 0, 2, 2), ("maximum", 10, 1, 2)]
    assert found(index.lookup(("unit", "price"), ("basket",), {"staff"})) == [("minimum", 0, 1, 1)]


def test_the_index_is_read_only_and_survives_pickling(index: CorpusIndex) -> None:
    import pickle

    first = index.lookup(("email",), None)
    copy = pickle.loads(pickle.dumps(index))
    assert copy.lookup(("email",), None) == first
    with pytest.raises(sqlite3.OperationalError):
        copy._rows("DELETE FROM fields")
    copy.close()
    index.close()
    assert index.lookup(("email",), None) == first  # answered from what it found before


# --- the scores of siblings ----------------------------------------------------------------------

NAME, ID, ZIP = ("name",), ("id",), ("zip",)
EMAIL_FORMAT, ZIP_PATTERN = ("format", '"email"'), ("pattern", '"^[0-9]{5}$"')


def counted(schema_id: str, siblings: dict[Any, int], sibling_constraints: dict[Any, int]) -> IndexedSchema:
    return IndexedSchema(schema_id, "fixture", FieldCounts({}, {}, siblings, sibling_constraints))


# Beside `name`: 8 definitions, 4 with the Format, 2 with the `minLength`, 1 with the `maxLength`. Beside `id`: 2, 1 with the Format. Beside `zip`: 1, with the Pattern.
COUNTED = [
    counted("a", {NAME: 4, ID: 2}, {(NAME, EMAIL_FORMAT): 2, (ID, EMAIL_FORMAT): 1, (NAME, ("maxLength", "80")): 1}),
    counted("b", {NAME: 4, ZIP: 1}, {(NAME, EMAIL_FORMAT): 2, (NAME, ("minLength", "1")): 2, (ZIP, ZIP_PATTERN): 1}),
]


@pytest.fixture
def siblings(tmp_path: Path) -> CorpusIndex:
    (tmp_path / "siblings.sqlite").write_bytes(index_bytes(COUNTED))
    return CorpusIndex(tmp_path / "siblings.sqlite")


def scored(suggestions: list[Suggestion]) -> list[tuple[str, Any, float, int, int]]:
    return [(one.keyword, one.value, one.confidence, one.declaring, one.definitions) for one in suggestions]


def test_one_sibling_scores_a_constraint_by_its_share_of_the_definitions_beside_it(siblings: CorpusIndex) -> None:
    assert siblings.has_siblings() and siblings.beside(NAME) == (8, {EMAIL_FORMAT: 4, ("maxLength", "80"): 1, ("minLength", "1"): 2})
    assert scored(siblings.cf_scores([NAME])) == [("format", "email", 0.5, 4, 8), ("minLength", 1, 0.25, 2, 8), ("maxLength", 80, 0.125, 1, 8)]
    assert scored(siblings.cf_scores([ZIP])) == [("pattern", "^[0-9]{5}$", 1.0, 1, 1)]
    # A name given twice is one sibling name, and the order of the names changes nothing.
    assert siblings.cf_scores([NAME, ["name"], NAME]) == siblings.cf_scores([NAME])
    assert siblings.cf_scores([ZIP, NAME, ID]) == siblings.cf_scores([ID, NAME, ZIP])


def test_several_siblings_are_combined_with_a_noisy_or(siblings: CorpusIndex) -> None:
    # The Format: 1 - (1 - 4/8)(1 - 1/2). The lengths are declared beside `name` alone and keep its share.
    assert scored(siblings.cf_scores([NAME, ID])) == [("format", "email", 0.75, 5, 10), ("minLength", 1, 0.25, 2, 10), ("maxLength", 80, 0.125, 1, 10)]
    every = siblings.cf_scores([NAME, ID, ZIP])
    assert scored(every) == [("pattern", "^[0-9]{5}$", 1.0, 1, 11), ("format", "email", 0.75, 5, 11), ("minLength", 1, 0.25, 2, 11), ("maxLength", 80, 0.125, 1, 11)]
    assert all(0.0 <= one.confidence <= 1.0 for one in every) and every == ranked(reversed(every))
    # A name no definition has as a sibling takes no part.
    assert scored(siblings.cf_scores([NAME, ("nobody",)])) == scored(siblings.cf_scores([NAME]))


def test_no_matching_sibling_gives_no_suggestion(siblings: CorpusIndex) -> None:
    assert siblings.cf_scores([("nobody",)]) == [] and siblings.cf_scores([]) == [] and siblings.cf_scores([()]) == []
    assert siblings.beside(("nobody",)) == (0, {})


def test_the_counts_of_an_excluded_schema_are_left_out_of_the_scores(siblings: CorpusIndex) -> None:
    # Without `a`: 4 definitions beside `name`, none beside `id`; the two Constraints at 0.5 go by the keyword.
    assert scored(siblings.cf_scores([NAME, ID, ZIP], {"a"})) == [("pattern", "^[0-9]{5}$", 1.0, 1, 5), ("format", "email", 0.5, 2, 5), ("minLength", 1, 0.5, 2, 5)]
    assert scored(siblings.cf_scores([NAME, ID, ZIP], ["b"])) == [("format", "email", 0.75, 3, 6), ("maxLength", 80, 0.25, 1, 6)]
    assert siblings.cf_scores([NAME, ID, ZIP], {"a", "b"}) == [] and siblings.cf_scores([ZIP], {"b"}) == []
    # The exclusion is part of what an answer is kept under.
    assert scored(siblings.cf_scores([ZIP])) == [("pattern", "^[0-9]{5}$", 1.0, 1, 1)]


def test_the_scores_come_from_the_definitions_of_the_indexed_schemas(index: CorpusIndex) -> None:
    # Beside `customer`: `email` and `lines` of `orders`, `Email` of `users`; one of the three declares the Format.
    assert scored(index.cf_scores([("customer",)])) == [("format", "email", 1 / 3, 1, 3)]
    assert scored(index.cf_scores([("customer",)], {"orders"})) == []
    # Beside `email`: `customer` and `lines` and `full_name` of `orders`, `customer` of `users`, `unit_price` of `staff`.
    assert scored(index.cf_scores([("email",)])) == [("minLength", 1, 0.2, 1, 5), ("minimum", 0, 0.2, 1, 5), ("maximum", 10, 0.2, 1, 5)]


def test_an_index_written_before_the_sibling_tables_scores_nothing(tmp_path: Path) -> None:
    (tmp_path / "old.sqlite").write_bytes(index_bytes(COUNTED))
    connection = sqlite3.connect(tmp_path / "old.sqlite")
    for table in SIBLING_TABLES:
        connection.execute(f"DROP TABLE {table}")
    connection.commit()
    connection.close()
    old = CorpusIndex(tmp_path / "old.sqlite")
    assert not old.has_siblings() and old.cf_scores([NAME, ID, ZIP]) == [] and old.schema_ids() == ["a", "b"]
