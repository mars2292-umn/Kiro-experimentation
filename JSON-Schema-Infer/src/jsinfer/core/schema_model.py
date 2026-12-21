"""The Schema_Model: a schema as a tree of nodes, its Constraints, its equality, and JSON Pointers into it.

A ``SchemaNode`` is a boolean schema or a schema object. A schema object maps
each keyword to its value; a keyword whose value is a subschema holds a
``SchemaNode``, a keyword whose value is a list of subschemas holds a list of
nodes, and ``properties``, ``patternProperties`` and ``$defs`` hold a dict of
nodes. Every node gets an id when it is created, and no id is used twice in a
process, so a ``ConstraintId`` names one Constraint of one node for as long
as the node lives, whatever happens to the tree around it.

``SchemaModel.__eq__`` is the equality of Requirement 2 criterion 7: the same
keywords with equal values at the same JSON Pointer locations, with
``required``, ``enum``, ``type`` and each ``dependentRequired`` list read as
sets, numbers compared by Number_Value, and ``$schema``, Provenance_Records,
``x-provenance``, the record of ignored keywords and the assumed dialect
left out. An empty ``$defs`` is the same as none.

``node_from_document`` and ``node_to_document`` map between this tree and a
parsed schema document by structure alone. They check nothing and translate
nothing: loading a schema file, with its drafts and its unsupported
constructs, is the Schema_Loader's work.
"""

from __future__ import annotations

import itertools
from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any, Final
from urllib.parse import quote, unquote

from jsinfer.core.jsonvalue import value_order

# Keywords by the shape of their value.
SUBSCHEMA_KEYWORDS: Final = ("additionalProperties", "propertyNames", "items", "contains", "not", "if", "then", "else")
SUBSCHEMA_LIST_KEYWORDS: Final = ("prefixItems", "anyOf", "oneOf", "allOf")
SUBSCHEMA_DICT_KEYWORDS: Final = ("properties", "patternProperties", "$defs")
# The bound keywords of Requirement 2 criterion 4.
BOUND_KEYWORDS: Final = (
    "minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "minLength", "maxLength",
    "minItems", "maxItems", "minProperties", "maxProperties",
)  # fmt: skip
# The annotation keywords of the draft that a model keeps (Requirement 2 criterion 10).
ANNOTATION_KEYWORDS: Final = ("title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly", "$comment")
# The `x-` annotations that are Constraints: each records something the Inferrer found.
CONSTRAINT_ANNOTATIONS: Final = ("x-array-pattern", "x-latent-type", "x-key", "x-references", "x-functional-dependency")
# Keywords whose list is read as a set by the equality of criterion 2.7.
SET_KEYWORDS: Final = ("required", "enum", "type")
# Left out of the equality of criterion 2.7.
UNCOMPARED_KEYWORDS: Final = ("$schema", "x-provenance")

# One Constraint per keyword, the keyword as a whole.
_WHOLE_KEYWORD_CONSTRAINTS: Final = (
    "type", "properties", "patternProperties", "additionalProperties", "propertyNames", "items", "prefixItems",
    "contains", "enum", "const", "format", "pattern", *BOUND_KEYWORDS, "uniqueItems", "allOf", "not", "$ref",
    *CONSTRAINT_ANNOTATIONS,
)  # fmt: skip

_ids = itertools.count(1)


def _next_id() -> int:
    return next(_ids)


@dataclass(eq=False)
class SchemaNode:
    """A boolean schema (``boolean`` set) or a schema object (``kw``)."""

    boolean: bool | None = None
    kw: dict[str, Any] = field(default_factory=dict)
    nid: int = field(default_factory=_next_id)  # assigned at creation, never reused

    def __post_init__(self) -> None:
        if self.boolean is not None and self.kw:
            raise ValueError("a boolean schema holds no keyword")

    def children(self) -> Iterator[tuple[tuple[str, ...], SchemaNode]]:
        """The subschemas one level down, each with the pointer tokens that lead to it, in keyword order."""
        for keyword, value in self.kw.items():
            if keyword in SUBSCHEMA_KEYWORDS and isinstance(value, SchemaNode):
                yield (keyword,), value
            elif keyword in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list):
                for index, node in enumerate(value):
                    yield (keyword, str(index)), node
            elif keyword in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict):
                for name, node in value.items():
                    yield (keyword, name), node


@dataclass(frozen=True)
class ConstraintId:
    """One Constraint: a node, a keyword, and the entry of the keyword when each entry is its own Constraint.

    Ordered by node id, then keyword, then entry (none, then indices, then names).
    """

    nid: int
    keyword: str
    item: str | int | None = None

    def __lt__(self, other: ConstraintId) -> bool:
        return self._order() < other._order()

    def __le__(self, other: ConstraintId) -> bool:
        return self._order() <= other._order()

    def __gt__(self, other: ConstraintId) -> bool:
        return self._order() > other._order()

    def __ge__(self, other: ConstraintId) -> bool:
        return self._order() >= other._order()

    def _order(self) -> tuple[int, str, int, int, str]:
        # None, then indices, then names: an item may be absent, an int or a str, which do not compare.
        if self.item is None:
            return (self.nid, self.keyword, 0, 0, "")
        if isinstance(self.item, int):
            return (self.nid, self.keyword, 1, self.item, "")
        return (self.nid, self.keyword, 2, 0, self.item)


def constraints_of(node: SchemaNode) -> list[ConstraintId]:
    """The Constraints of one node, in order. Subschemas have their own.

    ``type`` is one Constraint, each ``required`` entry is one, each ``anyOf``
    or ``oneOf`` element is one, each ``dependentRequired`` entry is one, and
    every other Constraint keyword is one as a whole. ``$defs``, ``$schema``,
    the annotation keywords of the draft, ``if``/``then``/``else`` and the
    entries of a container (``properties/<name>``) are not Constraints.
    """
    found: list[ConstraintId] = []
    for keyword, value in node.kw.items():
        if keyword in _WHOLE_KEYWORD_CONSTRAINTS:
            found.append(ConstraintId(node.nid, keyword))
        elif keyword == "required":
            found += [ConstraintId(node.nid, keyword, name) for name in value]
        elif keyword in ("anyOf", "oneOf"):
            found += [ConstraintId(node.nid, keyword, index) for index in range(len(value))]
        elif keyword == "dependentRequired":
            found += [ConstraintId(node.nid, keyword, name) for name in value]
    return sorted(set(found))


# ---------------------------------------------------------------------------
# JSON Pointers
# ---------------------------------------------------------------------------


def escape_token(token: str) -> str:
    """A reference token as it is written in a JSON Pointer (RFC 6901): ``~`` as ``~0``, ``/`` as ``~1``."""
    return token.replace("~", "~0").replace("/", "~1")


def unescape_token(token: str) -> str:
    """The inverse of ``escape_token``; ``ValueError`` for a ``~`` that starts no escape."""
    parts = token.split("~")
    for part in parts[1:]:
        if part[:1] not in ("0", "1"):
            raise ValueError(f"{token!r} is not a JSON Pointer token: ~ must be followed by 0 or 1")
    return parts[0] + "".join(("~" if part[0] == "0" else "/") + part[1:] for part in parts[1:])


_DEFS: Final = "#/$defs/"
_FRAGMENT_SAFE: Final = "~!$&'()*+,;=:@"  # what a URI fragment may hold besides letters, digits and `-._`; `/` is escaped before


def definition_ref(name: str) -> str:
    """The ``$ref`` to the entry ``name`` of the root ``$defs``.

    The name is one JSON Pointer token (``~`` as ``~0``, ``/`` as ``~1``), percent-encoded as a URI fragment
    needs. An empty name is a trailing empty token: ``#/$defs/``.
    """
    return _DEFS + quote(escape_token(name), safe=_FRAGMENT_SAFE)


def definition_name(reference: Any) -> str | None:
    """The name of the root ``$defs`` entry a ``$ref`` value names; ``None`` for any other value."""
    if not isinstance(reference, str) or not reference.startswith(_DEFS):
        return None
    try:
        token = unquote(reference[len(_DEFS) :], errors="strict")
        return None if "/" in token else unescape_token(token)
    except ValueError:
        return None


def join_pointer(pointer: str, *tokens: str | int) -> str:
    """``pointer`` extended by the tokens, each escaped."""
    return pointer + "".join("/" + escape_token(str(token)) for token in tokens)


def split_pointer(pointer: str) -> list[str]:
    """The tokens of a JSON Pointer, unescaped; ``""`` is the whole document."""
    if pointer == "":
        return []
    if not pointer.startswith("/"):
        raise ValueError(f"{pointer!r} is not a JSON Pointer: it must be empty or start with /")
    return [unescape_token(token) for token in pointer[1:].split("/")]


def resolve_pointer(root: SchemaNode | SchemaModel, pointer: str) -> Any:
    """What a JSON Pointer names in a model: a node, or a keyword's value, or a part of that value.

    Raises ``KeyError`` when the pointer names nothing.
    """
    here: Any = root.root if isinstance(root, SchemaModel) else root
    for token in split_pointer(pointer):
        if isinstance(here, SchemaNode):
            if here.boolean is not None or token not in here.kw:
                raise KeyError(pointer)
            here = here.kw[token]
        elif isinstance(here, dict):
            if token not in here:
                raise KeyError(pointer)
            here = here[token]
        elif isinstance(here, list):
            if not (token.isascii() and token.isdigit() and (token == "0" or token[0] != "0") and int(token) < len(here)):
                raise KeyError(pointer)
            here = here[int(token)]
        else:
            raise KeyError(pointer)
    return here


def walk(node: SchemaNode, pointer: str = "") -> Iterator[tuple[str, SchemaNode]]:
    """Every node of a tree with its JSON Pointer, a node before its subschemas."""
    yield pointer, node
    for tokens, child in node.children():
        yield from walk(child, join_pointer(pointer, *tokens))


# ---------------------------------------------------------------------------
# The model and its equality
# ---------------------------------------------------------------------------


def _value_form(value: Any) -> Any:
    """A JSON value in a hashable form that is equal exactly for values equal as JSON (numbers by Number_Value)."""
    if isinstance(value, list):
        return ("array", tuple(_value_form(item) for item in value))
    if isinstance(value, dict):
        return ("object", tuple(sorted((key, _value_form(member)) for key, member in value.items())))
    return value_order(value)


def _set_form(values: Any) -> Any:
    return frozenset(_value_form(value) for value in values) if isinstance(values, list) else _value_form(values)


def _keyword_form(keyword: str, value: Any) -> Any:
    if keyword in SUBSCHEMA_KEYWORDS and isinstance(value, SchemaNode):
        return node_form(value)
    if keyword in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list):
        return tuple(node_form(node) for node in value)
    if keyword in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict):
        return tuple(sorted((name, node_form(node)) for name, node in value.items()))
    if keyword == "type":
        return _set_form([value] if isinstance(value, str) else value)
    if keyword in SET_KEYWORDS:
        return _set_form(value)
    if keyword == "dependentRequired" and isinstance(value, dict):
        return tuple(sorted((name, _set_form(needed)) for name, needed in value.items()))
    return _value_form(value)


def node_form(node: SchemaNode) -> Any:
    """A node in a hashable form that is equal exactly for nodes equal under Requirement 2 criterion 7."""
    if node.boolean is not None:
        return node.boolean
    # An empty `$defs` holds no schema and says nothing: a document with one and a document without are one schema.
    kept = [(keyword, value) for keyword, value in node.kw.items() if keyword not in UNCOMPARED_KEYWORDS and not (keyword == "$defs" and value == {})]
    return tuple(sorted((keyword, _keyword_form(keyword, value)) for keyword, value in kept))


@dataclass(eq=False)
class SchemaModel:
    """A schema, with what loading it recorded and the Provenance_Record of each Constraint."""

    root: SchemaNode
    dialect_assumed: bool = False
    ignored: list[tuple[str, str]] = field(default_factory=list)  # (pointer, keyword)
    unsupported: list[tuple[str, str]] = field(default_factory=list)  # (pointer, keyword)
    provenance: dict[ConstraintId, Any] = field(default_factory=dict)  # ConstraintId -> ProvenanceRecord
    # What draft translation rewrote, as (keyword, pointer in the source, pointer in this model); not compared.
    translations: list[tuple[str, str, str]] = field(default_factory=list)
    # Keywords whose meaning in the declared draft has no exact draft 2020-12 form, as (pointer in the source,
    # keyword); not compared. Today: `type` naming `integer` in a draft-04 schema.
    approximated: list[tuple[str, str]] = field(default_factory=list)
    # What the walk analyzed each node from, by node id (`structure.nodes.Analyzed`): its view and the report entries its
    # analysis recorded. Not compared.
    sites: dict[int, Any] = field(default_factory=dict)
    # The Shared_Definitions the Inferrer made, by their name under the root `$defs` (`structure.nodes.Definition`). Not compared.
    definitions: dict[str, Any] = field(default_factory=dict)

    @property
    def fully_supported(self) -> bool:
        """No unsupported construct was recorded; any other model is partially supported."""
        return not self.unsupported

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, SchemaModel):
            return NotImplemented
        return node_form(self.root) == node_form(other.root) and sorted(self.unsupported) == sorted(other.unsupported)

    __hash__ = None  # type: ignore[assignment]

    def resolve(self, pointer: str) -> Any:
        return resolve_pointer(self, pointer)

    def nodes(self) -> Iterator[tuple[str, SchemaNode]]:
        return walk(self.root)

    def constraints(self) -> list[ConstraintId]:
        """Every Constraint of every node, in order."""
        return sorted(constraint for _, node in self.nodes() for constraint in constraints_of(node))


# ---------------------------------------------------------------------------
# Schema documents, by structure
# ---------------------------------------------------------------------------


def node_from_document(document: Any) -> SchemaNode:
    """The tree of a parsed schema document: ``true``, ``false``, or an object, read by structure alone.

    A value that is not of the shape its keyword calls for is kept as it is,
    so that whoever checks the document can report it.
    """
    if isinstance(document, bool):
        return SchemaNode(boolean=document)
    if not isinstance(document, dict):
        raise TypeError(f"a schema is a boolean or an object, not {type(document).__name__}")
    kw: dict[str, Any] = {}
    for keyword, value in document.items():
        if keyword in SUBSCHEMA_KEYWORDS and isinstance(value, bool | dict):
            kw[keyword] = node_from_document(value)
        elif keyword in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list) and all(isinstance(v, bool | dict) for v in value):
            kw[keyword] = [node_from_document(item) for item in value]
        elif keyword in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict) and all(isinstance(v, bool | dict) for v in value.values()):
            kw[keyword] = {name: node_from_document(item) for name, item in value.items()}
        else:
            kw[keyword] = value
    return SchemaNode(kw=kw)


def node_to_document(node: SchemaNode) -> Any:
    """The schema document of a tree: the inverse of ``node_from_document``, with keywords in the node's order."""
    if node.boolean is not None:
        return node.boolean
    document: dict[str, Any] = {}
    for keyword, value in node.kw.items():
        if isinstance(value, SchemaNode):
            document[keyword] = node_to_document(value)
        elif keyword in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list):
            document[keyword] = [node_to_document(item) if isinstance(item, SchemaNode) else item for item in value]
        elif keyword in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict):
            document[keyword] = {name: node_to_document(item) if isinstance(item, SchemaNode) else item for name, item in value.items()}
        else:
            document[keyword] = value
    return document
