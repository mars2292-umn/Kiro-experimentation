"""The Corpus_Index (Requirements 24.1, 24.3, 30.6): how the schemas of the Schema_Corpus constrain their fields.

What is indexed
    A *field definition* is one entry under ``properties``, at any depth of a schema. Its name is normalized with
    ``normalize_name``; its parent-key context is the normalized name of the nearest enclosing property, or none
    for a property no property encloses. A ``$ref`` is not followed: a definition is counted where it is written.
    A *Constraint* of a definition is one of the suggestible keywords in the property's own schema object, with its
    canonical value (an ``enum`` as the list of its distinct values in canonical order).

    ``field_counts`` gives, for one schema, the number of definitions of each (parent, name) and how many of them
    declare each Constraint. The counts of a name alone are the sums over its parents.

The files
    ``index_bytes`` writes the counts of some schemas as a SQLite database, each row keyed by the identifier of its
    schema, so that a reader can leave schemas out. ``paths_bytes`` writes the normalized Path set of each schema,
    a line each. The bytes of both are a function of their content alone, under one version of SQLite: a fixed page
    size, no auto-vacuum, no journal, a fixed ``user_version``, no time anywhere, every row inserted in order in
    one transaction, and ``VACUUM`` at the end.

Reading
    ``CorpusIndex`` opens the database read-only. ``lookup(name, parent, exclude)`` sums the rows of the schemas
    that are not excluded: those whose parent-key context is ``parent`` when there is one, else all of the name.
    The Confidence of a Constraint is the share of those definitions that declare it. The suggestions come ranked:
    by descending Confidence, then by the rank of the keyword in the canonical keyword order, then by the canonical
    bytes of the value.
"""

from __future__ import annotations

import json
import sqlite3
import tempfile
from collections import Counter
from collections.abc import Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path as FilePath
from typing import TYPE_CHECKING, Any, Final
from urllib.parse import quote

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import canonical_key, canonical_value, value_order
from jsinfer.core.paths import render
from jsinfer.corpus.normalize import normalize_name, normalized_path_set

if TYPE_CHECKING:
    from jsinfer.core.schema_model import SchemaModel, SchemaNode

SUGGESTIBLE: Final = ("format", "pattern", "enum", "minimum", "maximum", "minLength", "maxLength")
"""The keywords a suggestion can assign."""

# The canonical keyword order of the Schema_Emitter, for the keywords above.
KEYWORD_RANK: Final = {keyword: rank for rank, keyword in enumerate(("enum", "format", "pattern", "minLength", "maxLength", "minimum", "maximum"))}

USER_VERSION: Final = 1
PAGE_SIZE: Final = 4096
_TABLES: Final = (
    "CREATE TABLE schemas (schema_id TEXT NOT NULL, source TEXT NOT NULL, PRIMARY KEY (schema_id)) WITHOUT ROWID",
    "CREATE TABLE fields (name TEXT NOT NULL, parent TEXT NOT NULL, schema_id TEXT NOT NULL, definitions INTEGER NOT NULL, "
    "PRIMARY KEY (name, parent, schema_id)) WITHOUT ROWID",
    "CREATE TABLE constraints (name TEXT NOT NULL, parent TEXT NOT NULL, schema_id TEXT NOT NULL, keyword TEXT NOT NULL, value TEXT NOT NULL, "
    "definitions INTEGER NOT NULL, PRIMARY KEY (name, parent, schema_id, keyword, value)) WITHOUT ROWID",
)

Name = tuple[str, ...]
"""A normalized field name: its tokens."""
Constraint = tuple[str, str]
"""A keyword and the canonical JSON text of its value."""


def _text(name: Name | None) -> str:
    """A normalized name as a column value; ``null`` for no parent-key context."""
    return json.dumps(None if name is None else list(name), ensure_ascii=False, separators=(",", ":"))


def constraint_text(keyword: str, value: Any) -> str | None:
    """The canonical JSON text of a Constraint's value, or None for a value the keyword cannot have."""
    try:
        if keyword == "enum":
            if not isinstance(value, list) or not value:
                return None
            distinct = {canonical_key(item): item for item in value}
            value = sorted(distinct.values(), key=value_order)
        elif keyword in ("format", "pattern"):
            if not isinstance(value, str):
                return None
        elif isinstance(value, bool) or not isinstance(value, int | float):
            return None
        return canonical_bytes(canonical_value(value)).decode("utf-8")
    except (TypeError, ValueError):
        return None


@dataclass(frozen=True)
class FieldCounts:
    """The field definitions of one schema."""

    definitions: Mapping[tuple[Name | None, Name], int]  # by parent-key context and name
    constraints: Mapping[tuple[Name | None, Name, Constraint], int]  # how many of them declare each Constraint


def _definitions(node: SchemaNode, parent: Name | None) -> Iterator[tuple[Name | None, Name, SchemaNode]]:
    """Every entry under ``properties`` at or below a node, with its context. Each node is visited once."""
    waiting: list[tuple[SchemaNode, Name | None]] = [(node, parent)]
    while waiting:
        here, context = waiting.pop()
        for tokens, child in here.children():
            if tokens[0] == "properties":
                name = normalize_name(tokens[1])
                yield context, name, child
                waiting.append((child, name))
            else:
                waiting.append((child, context))


def field_counts(model: SchemaModel) -> FieldCounts:
    """The definitions of a schema and the Constraints they declare."""
    definitions: Counter[tuple[Name | None, Name]] = Counter()
    constraints: Counter[tuple[Name | None, Name, Constraint]] = Counter()
    for parent, name, node in _definitions(model.root, None):
        definitions[parent, name] += 1
        for keyword in SUGGESTIBLE:
            text = constraint_text(keyword, node.kw[keyword]) if keyword in node.kw else None
            if text is not None:
                constraints[parent, name, (keyword, text)] += 1
    return FieldCounts(dict(definitions), dict(constraints))


@dataclass(frozen=True)
class IndexedSchema:
    """One schema of the Schema_Corpus as the Corpus_Index holds it."""

    id: str
    source: str
    counts: FieldCounts
    paths: tuple[str, ...] = ()  # its normalized Path set, rendered and in order


def indexed_schema(schema_id: str, source: str, model: SchemaModel, ref_depth: int, max_paths: int) -> IndexedSchema:
    """What the Corpus_Index holds of a loaded schema; the Path set is ``normalized_path_set`` under the two limits."""
    paths = sorted(render(path) for path in normalized_path_set(model, ref_depth, max_paths))
    return IndexedSchema(schema_id, source, field_counts(model), tuple(paths))


def index_bytes(schemas: Iterable[IndexedSchema]) -> bytes:
    """The SQLite file of the counts of the schemas; the same bytes for the same content."""
    held = sorted(schemas, key=lambda schema: schema.id)
    if len({schema.id for schema in held}) != len(held):
        raise ValueError("two schemas of the Corpus_Index have one identifier")
    fields = sorted((_text(name), _text(parent), schema.id, count) for schema in held for (parent, name), count in schema.counts.definitions.items())
    constraints = sorted(
        (_text(name), _text(parent), schema.id, keyword, value, count)
        for schema in held for (parent, name, (keyword, value)), count in schema.counts.constraints.items()
    )  # fmt: skip
    with tempfile.TemporaryDirectory(prefix="jsinfer-index-") as directory:
        file = FilePath(directory) / "index.sqlite"
        connection = sqlite3.connect(file, isolation_level=None)
        try:
            connection.execute(f"PRAGMA page_size = {PAGE_SIZE}")
            connection.execute("PRAGMA auto_vacuum = NONE")
            connection.execute("PRAGMA journal_mode = OFF")
            connection.execute(f"PRAGMA user_version = {USER_VERSION}")
            connection.execute("BEGIN")
            for statement in _TABLES:
                connection.execute(statement)
            connection.executemany("INSERT INTO schemas VALUES (?, ?)", [(schema.id, schema.source) for schema in held])
            connection.executemany("INSERT INTO fields VALUES (?, ?, ?, ?)", fields)
            connection.executemany("INSERT INTO constraints VALUES (?, ?, ?, ?, ?, ?)", constraints)
            connection.execute("COMMIT")
            connection.execute("VACUUM")
        finally:
            connection.close()
        return file.read_bytes()


def paths_bytes(schemas: Iterable[IndexedSchema]) -> bytes:
    """``corpus/paths.jsonl``: the identifier, the source and the normalized Path set of each schema, in order of identifier."""
    lines = [
        json.dumps({"id": schema.id, "paths": sorted(schema.paths), "source": schema.source}, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
        for schema in sorted(schemas, key=lambda schema: schema.id)
    ]
    return "".join(line + "\n" for line in lines).encode("utf-8")


# ---------------------------------------------------------------------------
# Reading
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Suggestion:
    """A Constraint the Corpus_Index associates with a field name, and how often."""

    keyword: str
    value: Any  # the canonical value
    confidence: float  # the share of the matching field definitions that declare the Constraint
    declaring: int  # those that declare it
    definitions: int  # the matching field definitions

    @property
    def share(self) -> Fraction:
        return Fraction(self.declaring, self.definitions)

    @property
    def constraint(self) -> dict[str, Any]:
        return {self.keyword: self.value}


def rank_key(suggestion: Suggestion) -> tuple[Any, ...]:
    """Descending Confidence, then the rank of the keyword, then the canonical bytes of the value."""
    return (-suggestion.share, KEYWORD_RANK.get(suggestion.keyword, len(KEYWORD_RANK)), canonical_bytes(canonical_value(suggestion.value)))


def ranked(suggestions: Iterable[Suggestion]) -> list[Suggestion]:
    return sorted(suggestions, key=rank_key)


class CorpusIndex:
    """An opened Corpus_Index. The database is opened read-only, on first use, in the process that uses it."""

    def __init__(self, path: str | FilePath) -> None:
        self.path = FilePath(path)
        self._connection: sqlite3.Connection | None = None
        self._found: dict[tuple[Name, Name | None, frozenset[str]], list[Suggestion]] = {}

    def __getstate__(self) -> dict[str, Any]:
        return {"path": self.path}

    def __setstate__(self, state: dict[str, Any]) -> None:
        self.__init__(state["path"])  # type: ignore[misc]

    def _rows(self, statement: str, *given: Any) -> list[tuple[Any, ...]]:
        if self._connection is None:
            self._connection = sqlite3.connect(f"file:{quote(str(self.path.resolve()))}?mode=ro&immutable=1", uri=True, check_same_thread=False)
        return self._connection.execute(statement, given).fetchall()

    def close(self) -> None:
        if self._connection is not None:
            self._connection.close()
            self._connection = None

    def schema_ids(self, exclude: Collection[str] = ()) -> list[str]:
        """The identifiers of the indexed schemas, in order, without the excluded ones."""
        return [schema_id for (schema_id,) in self._rows("SELECT schema_id FROM schemas ORDER BY schema_id") if schema_id not in exclude]

    def lookup(self, name: Sequence[str], parent: Sequence[str] | None = None, exclude: Collection[str] = ()) -> list[Suggestion]:
        """The Constraints of the field definitions of a normalized name, ranked; none for a name no schema defines.

        ``exclude`` are identifiers of schemas whose rows take no part.
        """
        name, parent, exclude = tuple(name), None if parent is None else tuple(parent), frozenset(exclude)
        key = (name, parent, exclude)
        if key not in self._found:
            fields = [row for row in self._rows("SELECT parent, schema_id, definitions FROM fields WHERE name = ?", _text(name)) if row[1] not in exclude]
            context = _text(parent)
            # The definitions in the context of the Path when there is one, else every definition of the name.
            within = context if any(held == context for held, _, _ in fields) else None
            total = sum(count for held, _, count in fields if within is None or held == within)
            declaring: Counter[Constraint] = Counter()
            for held, schema_id, keyword, value, count in self._rows("SELECT parent, schema_id, keyword, value, definitions FROM constraints WHERE name = ?", _text(name)):
                if schema_id not in exclude and (within is None or held == within):
                    declaring[keyword, value] += count
            self._found[key] = ranked(Suggestion(keyword, json.loads(value), count / total, count, total) for (keyword, value), count in declaring.items())
        return list(self._found[key])
