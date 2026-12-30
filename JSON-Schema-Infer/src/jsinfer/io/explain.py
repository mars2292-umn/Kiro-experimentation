"""Reading explanation files, and ``explain``: one Provenance_Record as plain text (Requirement 26, criteria 8, 9 and 12).

``load_explanation`` reads the document the Schema_Emitter writes back into
Provenance_Records. Writing them again gives the same bytes: numbers keep
the form they were written in.

``explain`` takes a schema, its explanation file and the JSON Pointer of a
Constraint. Its checks run in the order of ``CHECKS``, and the first that
fails raises an ``ExplainError`` naming the input and the cause:

    read     a file cannot be read
    parse    an input is not JSON, or not a schema or an explanation file
    syntax   the pointer is no JSON Pointer
    resolve  the pointer names no Constraint of the schema
    entry    the explanation file has no record for it

Inputs
    An ``os.PathLike`` is a file, and messages name its path. ``bytes`` and
    ``str`` are the content of a document and never a path. A parsed value,
    and for the explanation an ``ExplanationFile``, is taken as it is.

Pointers are resolved in the schema document as it is given, so an index
counts in the order the document has. Nothing is printed here: the caller
owns the output streams.
"""

from __future__ import annotations

import json
import os
from collections.abc import Iterator, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Final, NoReturn

from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.provenance import ProvenanceRecord, from_json, to_json
from jsinfer.core.schema_model import (
    SUBSCHEMA_DICT_KEYWORDS,
    SUBSCHEMA_KEYWORDS,
    SUBSCHEMA_LIST_KEYWORDS,
    ConstraintId,
    SchemaNode,
    constraints_of,
    join_pointer,
    node_from_document,
    split_pointer,
    walk,
)
from jsinfer.io.emit import EXPLANATION_FORMAT, PROVENANCE_KEYWORD, explanation_bytes
from jsinfer.io.ingest import ParseFailure, parse_document
from jsinfer.io.load import MAX_SCHEMA_DEPTH, SchemaLoader, SchemaLoadError

CHECKS: Final = ("read", "parse", "syntax", "resolve", "entry")
SCHEMA: Final = "the schema"
EXPLANATION: Final = "the explanation file"
POINTER: Final = "the JSON Pointer"
_ENTRIES: Final = ("required", "dependentRequired", "anyOf", "oneOf")  # each entry is a Constraint, the keyword is none


class ExplainError(ValueError):
    """Why no Provenance_Record can be shown: the check that failed, the input it failed on, and the cause."""

    def __init__(self, check: str, subject: str, cause: str) -> None:
        if check not in CHECKS:
            raise ValueError(f"a check is one of {', '.join(CHECKS)}, not {check!r}")
        super().__init__(f"{subject}: {cause}")
        self.check = check
        self.subject = subject
        self.cause = cause

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.check, self.subject, self.cause)


@dataclass(frozen=True)
class ExplanationFile:
    """The Provenance_Records of a run by the JSON Pointer of their Constraint in the emitted schema."""

    records: Mapping[str, ProvenanceRecord]

    def to_bytes(self) -> bytes:
        """The bytes of ``explanation.json``."""
        return explanation_bytes(self.records)


# ---------------------------------------------------------------------------
# Reading the inputs
# ---------------------------------------------------------------------------


def _read(source: Any, what: str) -> tuple[Any, str]:
    """The content of an input, and the name messages give it."""
    if not isinstance(source, os.PathLike):
        return source, what
    subject = f"{what} {os.fspath(source)}"
    try:
        return Path(source).read_bytes(), subject
    except OSError as error:
        raise ExplainError("read", subject, error.strerror or str(error)) from None


def _refuse_constant(name: str) -> NoReturn:
    raise ValueError(f"{name} is not JSON")


def _explanation(content: Any, subject: str) -> ExplanationFile:
    if isinstance(content, ExplanationFile):
        return content
    try:
        if isinstance(content, bytes | str):
            # Not `parse_document`: a record may quote a subschema nested deeper than any document.
            content = json.loads(content if isinstance(content, str) else content.decode("utf-8"), parse_constant=_refuse_constant)
        if not isinstance(content, dict) or sorted(content) != ["format", "records"] or not isinstance(content["records"], dict):
            raise ValueError('it is not an object with the members "format" and "records"')
        if content["format"] != EXPLANATION_FORMAT or isinstance(content["format"], bool):
            raise ValueError(f"its format is {content['format']!r}, and this version reads format {EXPLANATION_FORMAT}")
    except (ValueError, RecursionError) as error:
        raise ExplainError("parse", subject, str(error)) from None
    records = {}
    for pointer, record in content["records"].items():
        try:
            split_pointer(pointer)
            records[pointer] = from_json(record)
        except (ValueError, TypeError) as error:
            raise ExplainError("parse", subject, f"the record of {pointer!r}: {error}") from None
    return ExplanationFile(records)


def load_explanation(source: Any) -> ExplanationFile:
    """The records of an explanation file: a path, the content as ``bytes`` or ``str``, or the parsed document.

    Raises ``ExplainError`` (``read`` or ``parse``).
    """
    return _explanation(*_read(source, EXPLANATION))


def _schema(content: Any, subject: str) -> SchemaNode:
    """The tree of the schema document as it is written, once the Schema_Loader takes it for a schema."""
    try:
        if isinstance(content, bytes | str):
            content = parse_document(content.encode("utf-8") if isinstance(content, str) else content, MAX_SCHEMA_DEPTH)[0]
        SchemaLoader().load(content)
        return node_from_document(content)
    except (SchemaLoadError, ParseFailure, UnicodeEncodeError, TypeError) as error:
        raise ExplainError("parse", subject, str(error)) from None


# ---------------------------------------------------------------------------
# Resolving the pointer
# ---------------------------------------------------------------------------


def _pointers_of(node: SchemaNode, pointer: str) -> list[tuple[ConstraintId, str]]:
    """The Constraints of one schema object, each with the pointer of the keyword or entry that expresses it."""
    found = []
    for constraint in constraints_of(node):
        item: Any = constraint.item
        if constraint.keyword == "required":
            item = node.kw["required"].index(item)
        found.append((constraint, join_pointer(pointer, constraint.keyword, *(() if item is None else (item,)))))
    return found


def constraint_pointers(root: SchemaNode) -> dict[str, ConstraintId]:
    """Every Constraint of a schema document by its JSON Pointer."""
    return {at: constraint for pointer, node in walk(root) if node.boolean is None for constraint, at in _pointers_of(node, pointer)}


def _listed(pointers: list[str]) -> str:
    return ", ".join(repr(pointer) for pointer in sorted(pointers)) if pointers else "none"


def _inside(value: Any, tokens: list[str]) -> bool:
    """Whether the tokens name a place inside a keyword's value."""
    for token in tokens:
        if isinstance(value, dict) and token in value:
            value = value[token]
        elif isinstance(value, list) and token in map(str, range(len(value))):
            value = value[int(token)]
        else:
            return False
    return True


def _why_not(root: SchemaNode, tokens: list[str]) -> str:
    """Why a pointer that is no Constraint's is none."""
    node, here = root, ""
    rest = list(tokens)
    while rest:
        where = "the root" if here == "" else repr(here)
        if node.boolean is not None:
            return f"it names nothing: {where} is the boolean schema {str(node.boolean).lower()}"
        keyword, rest = rest[0], rest[1:]
        at = join_pointer(here, keyword)
        if keyword not in node.kw:
            return f"it names nothing: {where} has no {keyword!r}"
        if keyword == PROVENANCE_KEYWORD:
            return "it names inline provenance, which is no Constraint"
        value = node.kw[keyword]
        if keyword in SUBSCHEMA_KEYWORDS:
            node, here = value, at
            continue
        if rest and keyword in (*SUBSCHEMA_LIST_KEYWORDS, *SUBSCHEMA_DICT_KEYWORDS):
            name, rest = rest[0], rest[1:]
            if not _inside(value, [name]):
                return f"it names nothing: {at!r} has no entry {name!r}"
            node, here = value[int(name)] if isinstance(value, list) else value[name], join_pointer(at, name)
            continue
        if not rest and keyword in _ENTRIES:
            entries = [pointer for constraint, pointer in _pointers_of(node, here) if constraint.keyword == keyword]
            return f"it names the whole {keyword!r}, whose entries are the Constraints: {_listed(entries)}"
        if not rest:
            return f"it names {keyword!r}, which is no Constraint"
        if not _inside(value, rest):
            return f"it names nothing: {at!r} holds no such place"
        return f"it names a place inside the value of {at!r}, which is no Constraint of its own"
    what = "the root schema" if here == "" else "a schema"
    return f"it names {what} and not a Constraint; the Constraints there are: {_listed([pointer for _, pointer in _pointers_of(node, here)])}"


# ---------------------------------------------------------------------------
# The text
# ---------------------------------------------------------------------------


def _text(value: Any) -> str:
    """A value on one line: printable text as it is, and anything else as the explanation file writes it."""
    if isinstance(value, str) and value.isprintable() and value != "":
        return value
    return canonical_bytes(value).decode("utf-8")


def _lines(name: str, value: Any) -> Iterator[tuple[str, str]]:
    """The fields of a record's JSON form in its order, nested ones under dotted names."""
    if isinstance(value, dict) and value and name not in ("before", "after") and not name.startswith("details."):
        for member, held in value.items():
            full = f"{name}.{member}" if name else member
            if member in ("before", "after"):
                yield full, canonical_bytes(held).decode("utf-8")
            else:
                yield from _lines(full, held)
    elif isinstance(value, list) and value and name.rsplit(".", 1)[-1] in ("candidates", "changes"):
        for index, held in enumerate(value):
            yield from _lines(f"{name}[{index}]", held)
    else:
        yield name, _text(value)


def render_record(record: ProvenanceRecord) -> str:
    """Every field the record holds, one ``name: value`` per line, in the order of the explanation file."""
    written = to_json(record)
    fields = {"producer": written.pop("technique"), **written}
    return "".join(f"{name}: {value}\n" for name, value in _lines("", fields))


def explain(schema: Any, explanation: Any, pointer: str) -> str:
    """The Provenance_Record of the Constraint at ``pointer`` as plain text. Raises ``ExplainError``."""
    (schema_content, schema_name), (explanation_content, explanation_name) = _read(schema, SCHEMA), _read(explanation, EXPLANATION)
    root = _schema(schema_content, schema_name)
    records = _explanation(explanation_content, explanation_name).records
    subject = f"{POINTER} {pointer!r}"
    try:
        tokens = split_pointer(pointer)
    except ValueError as error:
        raise ExplainError("syntax", subject, str(error)) from None
    if pointer not in constraint_pointers(root):
        raise ExplainError("resolve", subject, _why_not(root, tokens))
    if pointer not in records:
        raise ExplainError("entry", explanation_name, f"it has no record for {pointer!r}")
    return render_record(records[pointer])
