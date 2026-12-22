"""The Schema_Emitter: a Schema_Model as one canonical draft 2020-12 document.

``layout`` turns a model into a JSON document and tells where each Constraint
ended up: a map from ``ConstraintId`` to the JSON Pointer of the keyword, or
of the element of a keyword, that expresses it. The explanation file and
inline provenance are written on top of that map.

The document has one form for each model, whatever order the model was built
in (Requirement 2.3):

- keywords come in one fixed rank order, ``KEYWORD_ORDER``, then any other
  keyword of the draft in code-point order, then ``$defs``, then the ``x-``
  keywords in code-point order, with ``x-provenance`` last;
- the keys of ``properties``, ``patternProperties``, ``$defs`` and
  ``dependentRequired`` are in code-point order, and so are the members of
  ``required`` and of each ``dependentRequired`` list;
- ``type`` lists its names in the order null, boolean, integer, number,
  string, array, object, and a single name is written as a string;
- ``enum`` is in ``value_order``;
- a member that occurs twice in one of those four lists is written once;
- a number with a zero fraction is written as an integer, everywhere;
- an empty ``$defs`` is not written: it is equal to none.

``$schema`` names draft 2020-12 in the root schema object and appears in no
subschema. A keyword the draft does not define must start with ``x-``; a
model that holds any other is refused (2.2).

``explanation`` writes the explanation file: every Provenance_Record under
the pointer of its Constraint. Inline provenance, when it is asked for, puts
the same records into the schema itself, under one ``x-provenance`` keyword
per schema object that holds a Constraint, keyed by the pointer relative to
that object (26.6). Both are refused for a model in which a Constraint has no
record or a record has no Constraint.

``branch_keyword`` decides between ``oneOf`` and ``anyOf`` for a list of
branches (5.5): it asks the Kernel's disjointness check for every pair, and
no other code decides between the two keywords. ``recheck_one_of`` asks
again for every ``oneOf`` of a model, after a pass that may have changed a
branch: a list the check no longer accepts goes under ``anyOf``, and the
branch form of an Exclusion_Rule into the ``not`` form (never ``anyOf``).

``emit_checked`` is the entry point for the schemas a run writes. It takes
the ``CleanPass`` token the soundness stage returned with the model and
refuses to write when the model is not, Provenance_Records and ``x-``
annotations aside, the one the last clean validation pass was made over
(3.9). It also refuses a model with a ``oneOf`` whose pairs the check does
not accept, so that no path of a run writes a ``oneOf`` unchecked.
``layout`` and ``emit`` make no such check: a loaded schema may hold a
``oneOf`` the check does not accept.
"""

from __future__ import annotations

import hashlib
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, replace
from typing import Any, Final

from jsinfer.core.determinism import canonical_dumps
from jsinfer.core.jsonvalue import canonical_value, value_order
from jsinfer.core.provenance import ProvenanceRecord, check_complete, to_json
from jsinfer.core.report import InferenceError, ReportBuilder
from jsinfer.core.schema_model import (
    ANNOTATION_KEYWORDS,
    SUBSCHEMA_DICT_KEYWORDS,
    SUBSCHEMA_KEYWORDS,
    SUBSCHEMA_LIST_KEYWORDS,
    ConstraintId,
    SchemaModel,
    SchemaNode,
    constraints_of,
    join_pointer,
    split_pointer,
    walk,
)

STAGE: Final = "Schema_Emitter"
SCHEMA_URI: Final = "https://json-schema.org/draft/2020-12/schema"
PROVENANCE_KEYWORD: Final = "x-provenance"
EXPLANATION_FORMAT: Final = 1
TYPE_ORDER: Final = ("null", "boolean", "integer", "number", "string", "array", "object")

KEYWORD_ORDER: Final = (
    "$schema", "$id", "$ref", *ANNOTATION_KEYWORDS,
    "type", "enum", "const", "format", "pattern", "minLength", "maxLength",
    "minimum", "exclusiveMinimum", "maximum", "exclusiveMaximum",
    "properties", "patternProperties", "additionalProperties", "propertyNames", "required", "dependentRequired",
    "minProperties", "maxProperties",
    "prefixItems", "items", "contains", "minItems", "maxItems", "uniqueItems",
    "anyOf", "oneOf", "allOf", "not", "if", "then", "else",
)  # fmt: skip
"""The rank order of the keywords the Inferrer writes. ``$defs`` and the ``x-`` keywords follow."""

# Every keyword the vocabularies of draft 2020-12 define.
VOCABULARY: Final = frozenset(
    {
        *KEYWORD_ORDER, "$defs", "$anchor", "$dynamicRef", "$dynamicAnchor", "$vocabulary", "$comment",
        "dependentSchemas", "unevaluatedItems", "unevaluatedProperties", "multipleOf", "minContains", "maxContains",
        "contentEncoding", "contentMediaType", "contentSchema",
    }
)  # fmt: skip
_RANK: Final = {keyword: rank for rank, keyword in enumerate(KEYWORD_ORDER)}


class EmitError(ValueError):
    """A Schema_Model that cannot be written as a schema: an internal error, naming the keyword and its pointer."""

    def __init__(self, pointer: str, keyword: str, problem: str) -> None:
        super().__init__(f"{join_pointer(pointer, keyword)}: {problem}")
        self.pointer = pointer
        self.keyword = keyword


def _order(keyword: str) -> tuple[int, int, str]:
    if keyword in _RANK:
        return (0, _RANK[keyword], "")
    if keyword == "$defs":
        return (2, 0, "")
    if keyword == PROVENANCE_KEYWORD:
        return (4, 0, "")
    return (3, 0, keyword) if keyword.startswith("x-") else (1, 0, keyword)


def _distinct_sorted(values: Any) -> list[Any]:
    """The members of a set-like list, each once, in ``value_order``; integral floats as integers."""
    by_key = {value_order(value): canonical_value(value) for value in values}
    return [by_key[key] for key in sorted(by_key)]


def _type(value: Any, pointer: str) -> Any:
    names = [value] if isinstance(value, str) else list(value)
    unknown = [name for name in names if name not in TYPE_ORDER]
    if unknown:
        raise EmitError(pointer, "type", f"{unknown[0]!r} is not a JSON type name")
    ordered = [name for name in TYPE_ORDER if name in names]
    return ordered[0] if len(ordered) == 1 else ordered


def explanation_bytes(records: Mapping[str, ProvenanceRecord]) -> bytes:
    """The bytes of ``explanation.json`` for records by JSON Pointer, the pointers in code-point order."""
    return canonical_dumps({"format": EXPLANATION_FORMAT, "records": {pointer: to_json(records[pointer]) for pointer in sorted(records)}})


def _embed(root: Any, model: SchemaModel, pointers: Mapping[ConstraintId, str]) -> None:
    """Add ``x-provenance`` to every schema object of the laid out document that holds a Constraint."""
    of_node: dict[int, dict[str, Any]] = {}
    for constraint, pointer in pointers.items():
        own = pointer.count("/") if constraint.item is None else pointer.count("/") - 1  # a token holds no bare `/`
        tokens = pointer.split("/")
        of_node.setdefault(constraint.nid, {})["/" + "/".join(tokens[own:])] = to_json(model.provenance[constraint])
    for pointer, node in model.nodes():
        if node.nid in of_node:
            written = root
            for token in split_pointer(pointer):
                written = written[int(token)] if isinstance(written, list) else written[token]
            held = of_node[node.nid]
            written.pop(PROVENANCE_KEYWORD, None)  # what a loaded schema brought along
            written[PROVENANCE_KEYWORD] = {name: held[name] for name in sorted(held)}


class SchemaEmitter:
    """Writes Schema_Models. It holds no state."""

    def layout(self, model: SchemaModel | SchemaNode, *, inline_provenance: bool = False) -> tuple[Any, dict[ConstraintId, str]]:
        """The schema document of a model, and the JSON Pointer in it of every Constraint.

        ``inline_provenance`` embeds the records of the model; the pointers are the same either way.
        """
        root = model.root if isinstance(model, SchemaModel) else model
        pointers: dict[ConstraintId, str] = {}
        document = self._node(root, "", pointers, top=True)
        if inline_provenance:
            held = model if isinstance(model, SchemaModel) else SchemaModel(model)
            check_complete(pointers, held.provenance)
            _embed(document, held, pointers)
        return document, pointers

    def explanation(self, model: SchemaModel, pointers: Mapping[ConstraintId, str]) -> bytes:
        """The bytes of ``explanation.json`` for a model and the pointers of its layout.

        Raises ``ProvenanceError`` when a Constraint has no record or a record no Constraint.
        """
        check_complete(pointers, model.provenance)
        return explanation_bytes({pointer: model.provenance[constraint] for constraint, pointer in pointers.items()})

    def dumps(self, document: Any) -> bytes:
        """The bytes of a schema document: UTF-8, two-space indentation, one trailing newline, non-ASCII written raw."""
        return canonical_dumps(document)

    def emit(self, model: SchemaModel | SchemaNode, *, inline_provenance: bool = False) -> bytes:
        """The bytes of ``schema.json`` for a model. Equal models with equal ``x-provenance`` give identical bytes."""
        return self.dumps(self.layout(model, inline_provenance=inline_provenance)[0])

    def _node(self, node: SchemaNode, pointer: str, pointers: dict[ConstraintId, str], *, top: bool = False) -> Any:
        if not isinstance(node, SchemaNode):
            raise EmitError(pointer.rsplit("/", 1)[0], pointer.rsplit("/", 1)[-1], f"holds {type(node).__name__} where a schema is expected")
        if node.boolean is not None:
            return node.boolean
        document: dict[str, Any] = {"$schema": SCHEMA_URI} if top else {}
        for keyword in sorted(node.kw, key=_order):
            if keyword == "$schema" or (keyword == "$defs" and node.kw[keyword] == {}):
                continue  # `$schema` is written for the root above and for no subschema; an empty `$defs` says nothing
            if not isinstance(keyword, str) or (keyword not in VOCABULARY and not keyword.startswith("x-")):
                raise EmitError(pointer, str(keyword), "draft 2020-12 does not define this keyword, and it does not start with x-")
            document[keyword] = self._keyword(keyword, node.kw[keyword], pointer, pointers)
        for constraint in constraints_of(node):
            pointers[constraint] = self._constraint_pointer(constraint, document, pointer)
        return document

    def _keyword(self, keyword: str, value: Any, pointer: str, pointers: dict[ConstraintId, str]) -> Any:
        here = join_pointer(pointer, keyword)
        if keyword in SUBSCHEMA_KEYWORDS:
            return self._node(value, here, pointers)
        if keyword in SUBSCHEMA_LIST_KEYWORDS:
            if not isinstance(value, list):
                raise EmitError(pointer, keyword, "is not a list of schemas")
            return [self._node(member, join_pointer(here, index), pointers) for index, member in enumerate(value)]
        if keyword in SUBSCHEMA_DICT_KEYWORDS:
            if not isinstance(value, dict):
                raise EmitError(pointer, keyword, "is not a mapping of schemas")
            return {name: self._node(value[name], join_pointer(here, name), pointers) for name in sorted(value)}
        if keyword == "type":
            return _type(value, pointer)
        if keyword in ("required", "enum"):
            if not isinstance(value, list):
                raise EmitError(pointer, keyword, "is not a list")
            return _distinct_sorted(value)
        if keyword == "dependentRequired":
            if not isinstance(value, dict):
                raise EmitError(pointer, keyword, "is not a mapping of lists")
            return {name: _distinct_sorted(value[name]) for name in sorted(value)}
        if keyword == PROVENANCE_KEYWORD:
            return value  # records, with their numbers as the explanation file writes them
        try:
            return canonical_value(value)
        except (TypeError, ValueError) as error:
            raise EmitError(pointer, keyword, f"is not JSON: {error}") from None

    def _constraint_pointer(self, constraint: ConstraintId, document: dict[str, Any], pointer: str) -> str:
        here = join_pointer(pointer, constraint.keyword)
        if constraint.item is None:
            return here
        if constraint.keyword == "required":
            return join_pointer(here, document["required"].index(constraint.item))
        return join_pointer(here, constraint.item)  # an `anyOf` or `oneOf` index, or a `dependentRequired` key


def branch_keyword(branches: Sequence[SchemaNode], defs: Mapping[str, SchemaNode] | None = None) -> str:
    """``"oneOf"`` when the Kernel's ``Disjoint`` accepts every pair of the branches, ``"anyOf"`` otherwise (5.5, 36.7).

    ``defs`` are the ``$defs`` entries the branches may refer to. The pairs are asked in canonical order, the
    first branch of a pair before the second and the pairs by their second branch, until one is refused. Branches
    the adapter cannot give to the Kernel (a keyword outside the Kernel_Fragment, an unguarded cycle) count as not
    disjoint.
    """
    from jsinfer.kernel import adapter  # noqa: PLC0415 - the adapter imports this module

    holder = SchemaNode(kw={"anyOf": list(branches), **({"$defs": dict(defs)} if defs else {})})
    try:
        root = adapter.to_root(SchemaEmitter().layout(holder)[0])
    except adapter.KernelUnsupported:
        return "anyOf"
    pairs = ((first, second) for second in range(len(branches)) for first in range(second))
    return "oneOf" if all(adapter.disjoint(root, f"/anyOf/{first}", f"/anyOf/{second}") for first, second in pairs) else "anyOf"


NO_LONGER_DISJOINT: Final = "the Kernel's disjointness check no longer accepts every pair of the branches"
CONVERTED: Final = "convert to anyOf"
REWRITTEN: Final = "rewrite as not"


@dataclass(frozen=True)
class Rechecked:
    """A ``oneOf`` that ``recheck_one_of`` took away."""

    kind: str  # `CONVERTED` or `REWRITTEN`
    pointer: str  # of the `oneOf`, in the layout before the change
    before: Any  # the `oneOf` as it was written
    after: Any  # the `anyOf`, or the `not`, as it is written now
    constraints: tuple[ConstraintId, ...]  # the Constraints that say it now


def unaccepted_one_ofs(model: SchemaModel) -> list[tuple[str, SchemaNode]]:
    """Every ``oneOf`` of the model, ``$defs`` entries included, whose pairs the Kernel's check does not accept, in tree order."""
    defs = model.root.kw.get("$defs") if model.root.boolean is None else None
    return [
        (pointer, node) for pointer, node in walk(model.root)
        if node.boolean is None and isinstance(node.kw.get("oneOf"), list) and branch_keyword(node.kw["oneOf"], defs) != "oneOf"
    ]  # fmt: skip


def _written(node: SchemaNode, keyword: str) -> Any:
    return SchemaEmitter().layout(SchemaNode(kw={keyword: node.kw[keyword]}))[0][keyword]


def recheck_one_of(model: SchemaModel) -> list[Rechecked]:
    """Ask the Kernel again about every ``oneOf`` of the model, and take away those it no longer accepts (5.5, 11.5).

    Called after a pass that may have changed something inside a branch.
    The Variant or Tagged_Union branches go under ``anyOf``, their records
    with them; beside an ``anyOf`` the node holds already, into a new
    ``allOf`` entry. The branch form of an Exclusion_Rule is rewritten into
    the ``not`` form of 11.6. Each record concerned names the change and its
    reason in its details. The model is changed in place; the changes come
    back in tree order.
    """
    from jsinfer.deps import exclusions  # noqa: PLC0415 - that module imports this one

    done = []
    for pointer, node in unaccepted_one_ofs(model):
        here, before = join_pointer(pointer, "oneOf"), _written(node, "oneOf")
        note = {"branch_form": {"from": "oneOf", "reason": NO_LONGER_DISJOINT}}
        if exclusions.is_branch_form(model.provenance, node):
            ids = exclusions.rewrite_as_not(node, model.provenance, NO_LONGER_DISJOINT)
            done.append(Rechecked(REWRITTEN, here, before, _written(node, "not"), ids))
            continue
        branches = node.kw.pop("oneOf")
        holder, extra = node, []
        if "anyOf" in node.kw:
            holder = SchemaNode()
            node.kw.setdefault("allOf", []).append(holder)
            extra = [ConstraintId(node.nid, "allOf")]
        holder.kw["anyOf"] = branches
        ids = []
        for index in range(len(branches)):
            record = model.provenance.pop(ConstraintId(node.nid, "oneOf", index), None)
            ids.append(ConstraintId(holder.nid, "anyOf", index))
            if record is not None:
                model.provenance[ids[-1]] = replace(record, details={**record.details, **note})
                if extra:
                    model.provenance.setdefault(extra[0], model.provenance[ids[-1]])
        done.append(Rechecked(CONVERTED, here, before, _written(holder, "anyOf"), (*ids, *extra)))
    return done


def emit_schema(model: SchemaModel, inline_provenance: bool = False) -> bytes:
    """The bytes of a model as a schema document, with its Provenance_Records embedded when asked for."""
    return SchemaEmitter().emit(model, inline_provenance=inline_provenance)


def _without_provenance(node: SchemaNode) -> SchemaNode:
    """The node without ``x-provenance``, at every depth. A property of that name stays."""
    if node.boolean is not None:
        return node
    kw: dict[str, Any] = {}
    for keyword, value in node.kw.items():
        if keyword == PROVENANCE_KEYWORD:
            continue
        if keyword in SUBSCHEMA_KEYWORDS and isinstance(value, SchemaNode):
            kw[keyword] = _without_provenance(value)
        elif keyword in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list):
            kw[keyword] = [_without_provenance(member) for member in value]
        elif keyword in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict):
            kw[keyword] = {name: _without_provenance(member) for name, member in value.items()}
        else:
            kw[keyword] = value
    return SchemaNode(kw=kw)


def subschema_bytes(node: SchemaNode) -> bytes:
    """The canonical bytes of a subschema: its layout, with no ``$schema`` and no ``x-provenance``.

    Two subschemas have the same bytes exactly when their Constraints are identical (8.1): the layout has one
    form for each schema, and Provenance_Records are no part of it.
    """
    document = SchemaEmitter().layout(_without_provenance(node))[0]
    if isinstance(document, dict):
        document.pop("$schema", None)
    return canonical_dumps(document)


# ---------------------------------------------------------------------------
# The last clean pass, and the check before a run's schema is written
# ---------------------------------------------------------------------------


def _bare(node: SchemaNode) -> SchemaNode:
    """The node without its ``x-`` keywords, at every depth. A property whose name starts with ``x-`` stays."""
    if node.boolean is not None:
        return node
    kw: dict[str, Any] = {}
    for keyword, value in node.kw.items():
        if keyword.startswith("x-"):
            continue
        if keyword in SUBSCHEMA_KEYWORDS:
            kw[keyword] = _bare(value)
        elif keyword in SUBSCHEMA_LIST_KEYWORDS:
            kw[keyword] = [_bare(member) for member in value]
        elif keyword in SUBSCHEMA_DICT_KEYWORDS:
            kw[keyword] = {name: _bare(member) for name, member in value.items()}
        else:
            kw[keyword] = value
    return SchemaNode(kw=kw)


def model_digest(model: SchemaModel) -> str:
    """The SHA-256 of the bytes of the model's layout, with every ``x-`` keyword left out (Provenance_Records are in none)."""
    return hashlib.sha256(SchemaEmitter().emit(_bare(model.root))).hexdigest()


@dataclass(frozen=True)
class CleanPass:
    """The token of a validation pass over every document that is not a Flagged_Document which found no failure."""

    digest: str  # the `model_digest` of the model the pass was made over


def emit_checked(model: SchemaModel, token: CleanPass | None, report: ReportBuilder, *, inline_provenance: bool = False) -> bytes:
    """The bytes of a schema a run writes, for a model unchanged since its last clean pass.

    Called once per emitted schema, with that schema's own token. Raises
    ``InferenceError`` at stage ``Schema_Emitter`` when there is no token,
    the model has changed, or it holds a ``oneOf`` the Kernel's disjointness
    check does not accept (5.5), and nothing is then written.
    """
    if token is None:
        failure = "the schema has no clean validation pass behind it"
    elif model_digest(model) != token.digest:
        failure = "a Constraint changed after the last validation pass that found no failure"
    elif unchecked := unaccepted_one_ofs(model):
        failure = f"the `oneOf` at {join_pointer(unchecked[0][0], 'oneOf')!r} has a pair of branches the Kernel's disjointness check does not accept"
    else:
        return SchemaEmitter().emit(model, inline_provenance=inline_provenance)
    report.status_failed(STAGE, failure)
    raise InferenceError(STAGE, report.build(), failure)
