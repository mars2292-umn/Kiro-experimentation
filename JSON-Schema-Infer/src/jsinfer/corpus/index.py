"""The Corpus_Index (Requirements 24.1, 24.3, 30.6): how the schemas of the Schema_Corpus constrain their fields.

What is indexed
    A *field definition* is one entry under ``properties``, at any depth of a schema. Its name is normalized with
    ``normalize_name``; its parent-key context is the normalized name of the nearest enclosing property, or none
    for a property no property encloses. A ``$ref`` is not followed: a definition is counted where it is written.
    A *Constraint* of a definition is one of the suggestible keywords in the property's own schema object, with its
    canonical value (an ``enum`` as the list of its distinct values in canonical order).

    ``field_counts`` gives, for one schema, the number of definitions of each (parent, name) and how many of them
    declare each Constraint. The counts of a name alone are the sums over its parents.

Siblings (Requirement 24.4)
    The *siblings* of a field definition are the other entries of the ``properties`` it is written in. For each
    normalized name, ``field_counts`` also gives the number of definitions that have a sibling of that name, and how
    many of those declare each Constraint. A definition counts once for a name, however many of its siblings have
    it, and never for itself: its own name counts only where another entry of the same ``properties`` normalizes to
    it. The entries of two ``properties`` are not siblings, also where both describe one object (under ``allOf``).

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

    ``cf_scores(siblings, exclude)`` scores the Constraints the definitions beside some sibling names declare. For a
    sibling name ``s`` with definitions left after exclusion, ``P(c | s)`` is the share of the definitions that have
    a sibling ``s`` which declare ``c``. The score of ``c`` is the noisy-OR over the distinct names given,
    ``1 - prod(1 - P(c | s))``, computed in exact fractions and then rounded, which lies in [0, 1]; a name no
    definition has as a sibling takes no part. The suggestions come ranked as above, by the score. ``has_siblings`` tells whether
    the file holds the sibling tables: one written before them does not, and scores nothing.

The nearest known schema (Requirements 25.1, 25.2, 25.7)
    ``PathSetIndex`` holds the normalized Path sets of some schemas, as ``paths.jsonl`` has them: one MinHash
    signature per schema, of ``perm`` permutations under a seed, in an LSH index of ``bands`` bands. ``nearest``
    retrieves the schemas that share a band's bucket with the query set, computes the exact Jaccard similarity of
    each (shared Paths over the Paths of the union), drops those at 0, and ranks the rest by descending similarity,
    then by ascending identifier. A query set equal to an indexed set has that set's signature, so it shares every
    bucket with it and finds it at 1.0. ``CorpusIndex.nearest`` builds the index of the schemas that are not
    excluded, once per (permutations, bands, seed, exclusion).
"""

from __future__ import annotations

import json
import sqlite3
import tempfile
from collections import Counter
from collections.abc import Collection, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field
from fractions import Fraction
from pathlib import Path as FilePath
from typing import TYPE_CHECKING, Any, Final
from urllib.parse import quote

from datasketch import MinHash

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

USER_VERSION: Final = 2  # 2: the sibling tables
PAGE_SIZE: Final = 4096
_TABLES: Final = (
    "CREATE TABLE schemas (schema_id TEXT NOT NULL, source TEXT NOT NULL, PRIMARY KEY (schema_id)) WITHOUT ROWID",
    "CREATE TABLE fields (name TEXT NOT NULL, parent TEXT NOT NULL, schema_id TEXT NOT NULL, definitions INTEGER NOT NULL, "
    "PRIMARY KEY (name, parent, schema_id)) WITHOUT ROWID",
    "CREATE TABLE constraints (name TEXT NOT NULL, parent TEXT NOT NULL, schema_id TEXT NOT NULL, keyword TEXT NOT NULL, value TEXT NOT NULL, "
    "definitions INTEGER NOT NULL, PRIMARY KEY (name, parent, schema_id, keyword, value)) WITHOUT ROWID",
    "CREATE TABLE siblings (sibling TEXT NOT NULL, schema_id TEXT NOT NULL, definitions INTEGER NOT NULL, PRIMARY KEY (sibling, schema_id)) WITHOUT ROWID",
    "CREATE TABLE sibling_constraints (sibling TEXT NOT NULL, schema_id TEXT NOT NULL, keyword TEXT NOT NULL, value TEXT NOT NULL, "
    "definitions INTEGER NOT NULL, PRIMARY KEY (sibling, schema_id, keyword, value)) WITHOUT ROWID",
)
SIBLING_TABLES: Final = ("siblings", "sibling_constraints")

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
    siblings: Mapping[Name, int] = field(default_factory=dict)  # by a name: the definitions that have a sibling of that name
    sibling_constraints: Mapping[tuple[Name, Constraint], int] = field(default_factory=dict)  # how many of those declare each Constraint


def _objects(node: SchemaNode, parent: Name | None) -> Iterator[tuple[Name | None, list[tuple[Name, SchemaNode]]]]:
    """The entries of every ``properties`` at or below a node, with their context. Each node is visited once."""
    waiting: list[tuple[SchemaNode, Name | None]] = [(node, parent)]
    while waiting:
        here, context = waiting.pop()
        fields = []
        for tokens, child in here.children():
            if tokens[0] == "properties":
                name = normalize_name(tokens[1])
                fields.append((name, child))
                waiting.append((child, name))
            else:
                waiting.append((child, context))
        if fields:
            yield context, fields


def declared_constraints(node: SchemaNode) -> list[Constraint]:
    """The suggestible Constraints a schema object declares itself."""
    found = []
    for keyword in SUGGESTIBLE:
        text = constraint_text(keyword, node.kw[keyword]) if keyword in node.kw else None
        if text is not None:
            found.append((keyword, text))
    return found


def field_counts(model: SchemaModel) -> FieldCounts:
    """The definitions of a schema, the Constraints they declare, and the same by the names of their siblings."""
    definitions: Counter[tuple[Name | None, Name]] = Counter()
    constraints: Counter[tuple[Name | None, Name, Constraint]] = Counter()
    siblings: Counter[Name] = Counter()
    sibling_constraints: Counter[tuple[Name, Constraint]] = Counter()
    for parent, fields in _objects(model.root, None):
        names = Counter(name for name, _ in fields)
        for name, node in fields:
            declared = declared_constraints(node)
            definitions[parent, name] += 1
            for constraint in declared:
                constraints[parent, name, constraint] += 1
            for other, entries in names.items():
                if other != name or entries > 1:  # another entry of the `properties` has the name
                    siblings[other] += 1
                    for constraint in declared:
                        sibling_constraints[other, constraint] += 1
    return FieldCounts(dict(definitions), dict(constraints), dict(siblings), dict(sibling_constraints))


@dataclass(frozen=True)
class IndexedSchema:
    """One schema of the Schema_Corpus as the Corpus_Index holds it."""

    id: str
    source: str
    counts: FieldCounts
    paths: tuple[str, ...] = ()  # its normalized Path set, rendered and in order


def indexed_schema(schema_id: str, source: str, model: SchemaModel, ref_depth: int, max_paths: int) -> IndexedSchema:
    """What the Corpus_Index holds of a loaded schema; the Path set is ``normalized_path_set`` under the two limits."""
    rendered = sorted(render(path) for path in normalized_path_set(model, ref_depth, max_paths))
    return IndexedSchema(schema_id, source, field_counts(model), tuple(rendered))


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
    siblings = sorted((_text(name), schema.id, count) for schema in held for name, count in schema.counts.siblings.items())
    sibling_constraints = sorted(
        (_text(name), schema.id, keyword, value, count) for schema in held for (name, (keyword, value)), count in schema.counts.sibling_constraints.items()
    )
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
            connection.executemany("INSERT INTO siblings VALUES (?, ?, ?)", siblings)
            connection.executemany("INSERT INTO sibling_constraints VALUES (?, ?, ?, ?, ?)", sibling_constraints)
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
    confidence: float  # of a name: the share of the matching field definitions that declare the Constraint; of siblings: the score
    declaring: int  # those that declare it; of siblings, summed over the sibling names
    definitions: int  # the matching field definitions; of siblings, those beside each sibling name, summed

    @property
    def share(self) -> Fraction:
        """The declaring definitions over the matching ones: the Confidence of a suggestion by name, exactly."""
        return Fraction(self.declaring, self.definitions)

    @property
    def constraint(self) -> dict[str, Any]:
        return {self.keyword: self.value}


def rank_key(suggestion: Suggestion) -> tuple[Any, ...]:
    """Descending Confidence, then the rank of the keyword, then the canonical bytes of the value."""
    return (-suggestion.confidence, KEYWORD_RANK.get(suggestion.keyword, len(KEYWORD_RANK)), canonical_bytes(canonical_value(suggestion.value)))


def ranked(suggestions: Iterable[Suggestion]) -> list[Suggestion]:
    return sorted(suggestions, key=rank_key)


@dataclass(frozen=True)
class Neighbor:
    """An indexed schema near a queried Path set."""

    id: str  # the identifier of the schema in the Schema_Corpus
    source: str
    similarity: float  # the exact Jaccard similarity of the two Path sets, in (0, 1]
    paths: frozenset[str]  # its normalized Path set


def read_path_sets(path: str | FilePath) -> dict[str, tuple[str, frozenset[str]]]:
    """The source and the normalized Path set of each schema of a ``paths.jsonl`` file, by identifier."""
    held = {}
    with open(path, encoding="utf-8") as lines:
        for line in lines:
            entry = json.loads(line)
            held[entry["id"]] = (entry["source"], frozenset(entry["paths"]))
    return held


def jaccard(one: Collection[str], other: Collection[str]) -> float:
    """Shared members over the members of the union; 0 for two empty sets."""
    shared = len(set(one) & set(other))
    union = len(one) + len(other) - shared
    return shared / union if union else 0.0


class PathSetIndex:
    """MinHash signatures of Path sets in an LSH index."""

    def __init__(self, sets: Mapping[str, tuple[str, Collection[str]]], perm: int, bands: int, seed: int) -> None:
        if perm < 1 or bands < 1 or perm % bands:
            raise ValueError(f"{bands} bands do not divide {perm} permutations")
        self.perm, self.bands, self.seed = perm, bands, seed
        self.sets = {schema_id: (source, frozenset(paths)) for schema_id, (source, paths) in sorted(sets.items())}
        self._buckets: list[dict[bytes, list[str]]] = [{} for _ in range(bands)]
        for schema_id, (_, paths) in self.sets.items():
            for band, key in enumerate(self._keys(paths)):
                self._buckets[band].setdefault(key, []).append(schema_id)

    def __len__(self) -> int:
        return len(self.sets)

    def signature(self, paths: Collection[str]) -> Any:
        """The MinHash values of a Path set: the same for equal sets, whatever their order."""
        sketch = MinHash(num_perm=self.perm, seed=self.seed)
        if paths:
            sketch.update_batch([path.encode("utf-8") for path in sorted(paths)])
        return sketch.hashvalues

    def _keys(self, paths: Collection[str]) -> list[bytes]:
        values, rows = self.signature(paths), self.perm // self.bands
        return [values[band * rows : (band + 1) * rows].tobytes() for band in range(self.bands)]

    def candidates(self, paths: Collection[str]) -> list[str]:
        """The identifiers LSH retrieves for a Path set: of the schemas that share the bucket of a band with it."""
        found: set[str] = set()
        for band, key in enumerate(self._keys(paths)):
            found.update(self._buckets[band].get(key, ()))
        return sorted(found)

    def nearest(self, paths: Collection[str], k_next: int) -> list[Neighbor]:
        """The Nearest_Known_Schema of a Path set and at most ``k_next`` after it; none when no candidate shares a Path."""
        if k_next < 0:
            raise ValueError("the number of next-nearest schemas is not negative")
        query = frozenset(paths)
        if not query:
            return []
        near = [Neighbor(schema_id, self.sets[schema_id][0], jaccard(query, self.sets[schema_id][1]), self.sets[schema_id][1]) for schema_id in self.candidates(query)]
        ranked_ = sorted((one for one in near if one.similarity > 0), key=lambda one: (-one.similarity, one.id))
        return ranked_[: 1 + k_next]


class CorpusIndex:
    """An opened Corpus_Index. The database is opened read-only, on first use, in the process that uses it.

    ``paths`` is the file of the normalized Path sets beside it, when the Model_Bundle has one.
    """

    def __init__(self, path: str | FilePath, paths: str | FilePath | None = None) -> None:
        self.path = FilePath(path)
        self.paths = None if paths is None else FilePath(paths)
        self._connection: sqlite3.Connection | None = None
        self._found: dict[tuple[Name, Name | None, frozenset[str]], list[Suggestion]] = {}
        self._beside: dict[tuple[Name, frozenset[str]], tuple[int, dict[Constraint, int]]] = {}
        self._has_siblings: bool | None = None
        self._sets: dict[str, tuple[str, frozenset[str]]] | None = None
        self._nearest: dict[tuple[int, int, int, frozenset[str]], PathSetIndex] = {}

    def __getstate__(self) -> dict[str, Any]:
        return {"path": self.path, "paths": self.paths}

    def __setstate__(self, state: dict[str, Any]) -> None:
        self.__init__(state["path"], state.get("paths"))  # type: ignore[misc]

    def path_sets(self, exclude: Collection[str] = ()) -> dict[str, tuple[str, frozenset[str]]]:
        """The source and the normalized Path set of each indexed schema that is not excluded; none without the file."""
        if self._sets is None:
            self._sets = {} if self.paths is None else read_path_sets(self.paths)
        return {schema_id: held for schema_id, held in self._sets.items() if schema_id not in exclude}

    def path_index(self, perm: int, bands: int, seed: int, exclude: Collection[str] = ()) -> PathSetIndex:
        """The LSH index of the Path sets of the schemas that are not excluded, built once."""
        key = (perm, bands, seed, frozenset(exclude))
        if key not in self._nearest:
            self._nearest[key] = PathSetIndex(self.path_sets(key[3]), perm, bands, seed)
        return self._nearest[key]

    def nearest(self, paths: Collection[str], k_next: int, exclude: Collection[str] = (), *, perm: int, bands: int, seed: int) -> list[Neighbor]:
        """The Nearest_Known_Schema of a normalized Path set among the schemas that are not excluded, and at most ``k_next`` after it."""
        return self.path_index(perm, bands, seed, exclude).nearest(paths, k_next)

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

    # --- siblings --------------------------------------------------------------------------------

    def has_siblings(self) -> bool:
        """Whether the file holds the sibling tables; one written before they were added does not.

        A run asks this at its start, before it has workers: the database is not left open for it.
        """
        if self._has_siblings is None:
            opened = self._connection is None
            tables = [name for (name,) in self._rows("SELECT name FROM sqlite_master WHERE type = 'table'")]
            self._has_siblings = all(table in tables for table in SIBLING_TABLES)
            if opened:
                self.close()
        return self._has_siblings

    def beside(self, sibling: Sequence[str], exclude: Collection[str] = ()) -> tuple[int, dict[Constraint, int]]:
        """The definitions that have a sibling of a normalized name, and how many of them declare each Constraint,
        over the schemas that are not excluded."""
        key = (tuple(sibling), frozenset(exclude))
        if key not in self._beside:
            name = _text(key[0])
            total = sum(count for schema_id, count in self._rows("SELECT schema_id, definitions FROM siblings WHERE sibling = ?", name) if schema_id not in key[1])
            declaring: Counter[Constraint] = Counter()
            if total:
                for schema_id, keyword, value, count in self._rows("SELECT schema_id, keyword, value, definitions FROM sibling_constraints WHERE sibling = ?", name):
                    if schema_id not in key[1]:
                        declaring[keyword, value] += count
            self._beside[key] = (total, dict(declaring))
        return self._beside[key]

    def cf_scores(self, siblings: Iterable[Sequence[str]], exclude: Collection[str] = ()) -> list[Suggestion]:
        """The Constraints the definitions beside the normalized sibling names declare, each scored by the noisy-OR
        of its shares, ranked; none where no schema that is not excluded has a definition beside one of the names."""
        if not self.has_siblings():
            return []
        exclude = frozenset(exclude)
        missed: dict[Constraint, Fraction] = {}  # the product of 1 - P(c | s), exactly: one sibling gives its share, to the last bit
        declaring: Counter[Constraint] = Counter()
        definitions = 0
        for sibling in sorted({tuple(name) for name in siblings}):
            total, counts = self.beside(sibling, exclude)
            definitions += total
            for constraint, count in counts.items():
                missed[constraint] = missed.get(constraint, Fraction(1)) * Fraction(total - count, total)
                declaring[constraint] += count
        return ranked(Suggestion(keyword, json.loads(value), float(1 - miss), declaring[keyword, value], definitions) for (keyword, value), miss in missed.items())
