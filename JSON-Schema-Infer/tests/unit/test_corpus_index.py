"""The Corpus_Index: the field definitions of a schema, the two files, and the lookup (tasks 50.1 and 50.2)."""

from __future__ import annotations

import sqlite3
from pathlib import Path
from typing import Any

import pytest

from jsinfer.corpus.index import (
    PAGE_SIZE, SUGGESTIBLE, USER_VERSION, CorpusIndex, IndexedSchema, Suggestion, constraint_text, field_counts, index_bytes, indexed_schema, paths_bytes,
    ranked,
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
    assert [row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")] == ["constraints", "fields", "schemas"]
    # Every row has the identifier of its schema, and no column holds a time.
    for table in ("fields", "constraints", "schemas"):
        columns = [row[1] for row in connection.execute(f"PRAGMA table_info({table})")]
        assert "schema_id" in columns and not {"created", "time", "timestamp"} & set(columns)
    assert connection.execute("SELECT schema_id, source FROM schemas ORDER BY 1").fetchall() == [("orders", "fixture"), ("staff", "other"), ("users", "fixture")]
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
