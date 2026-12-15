"""The relaxation table: how a Constraint that rejects a document is widened or removed (Requirement 3.3, 3.5, 3.7).

``candidates`` gives, for the failures of one Constraint, every relaxed copy
of the covering schema the table offers, least widening first and removal
last. Each copy accepts the failing values at that Constraint. The soundness
stage chooses among them and passes the choice through the Kernel's Widening
check; nothing here decides whether an edit is a Widening.

Targets
    A failure is of one *target*: a node, a keyword, and the entry of the
    keyword when each entry is a Constraint of its own (a ``required`` name,
    a ``dependentRequired`` key). ``anyOf`` and ``oneOf`` are targets as a
    whole. A ``false`` subschema under ``additionalProperties``, ``items``,
    ``contains`` or ``not`` is the target of that keyword; elsewhere it is a
    target itself, with the keyword ``FALSE``, and its removal is ``true``,
    or, for a ``then`` or ``else``, the removal of the whole ``if``. Whatever fails inside a
    ``propertyNames`` is the target ``propertyNames`` of the object's schema.

Drafts
    An edit is made on a ``Draft``, a copy of the tree whose nodes keep their
    ids, so a ``ConstraintId`` names the same Constraint before and after.
    The Draft lists each change with the Constraints that carry it.

Guards
    Weakening a subschema under a ``not``, an ``if`` or a ``oneOf`` branch can
    narrow the whole schema. The Kernel's ``is_monotone`` says whether a
    target is at such a place, references to its ``$defs`` entry included.
    When it is, the edit first removes each ``not`` or ``if`` (with its
    ``then`` and ``else``) it is reached through and converts each remaining
    ``oneOf`` to ``anyOf``. Every such step is a change of its own.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable, Iterator, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final
from urllib.parse import quote, unquote

from jsinfer.core.determinism import canonical_dumps, sorted_canonical_bytes
from jsinfer.core.jsonvalue import jtype, type_names, value_order
from jsinfer.core.schema_model import (
    BOUND_KEYWORDS,
    SUBSCHEMA_DICT_KEYWORDS,
    SUBSCHEMA_KEYWORDS,
    SUBSCHEMA_LIST_KEYWORDS,
    ConstraintId,
    SchemaModel,
    SchemaNode,
    constraints_of,
    join_pointer,
    resolve_pointer,
    split_pointer,
    walk,
)
from jsinfer.decide.engine import Candidate
from jsinfer.decide.support import MINIMUM
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.validator import Compiled, CompileError, Validator
from jsinfer.kernel import adapter as kernel
from jsinfer.mdl.codes import exact
from jsinfer.pipeline.naive_merge import naive_merge
from jsinfer.values.bounds import KEYWORDS as BOUND_SIDES
from jsinfer.values.bounds import ladder

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

FALSE: Final = "false"
"""The keyword of a target that is itself a ``false`` subschema."""
PATTERN_TECHNIQUE: Final = "values.pattern"
PATTERN_KIND: Final = "string_constraint"
MOVED_NAME: Final = "relaxed"
NEGATIONS: Final = ("not", "if")
REMOVE: Final = "remove"
_DEFS: Final = "#/$defs/"
_URI_SAFE: Final = "/~!$&'()*+,;=:@"
# Where each exclusive bound finds its ladder: the keyword of the same quantity and side.
_INCLUSIVE: Final = {"exclusiveMinimum": "minimum", "exclusiveMaximum": "maximum"}

Inducer = Callable[[Sequence[str]], "str | None"]
"""Gives a Pattern for a list of strings, or ``None``. Its answer is checked against the strings before it is offered."""
Instances = Callable[[int], Sequence[Any]]
"""The values a node, named by its id, is evaluated on in the covered documents."""


class RelaxationError(RuntimeError):
    """The table was asked for something it has no row for: an internal error."""


@dataclass(frozen=True)
class FailureGroup:
    """The failures of one target, with the pointer of its node in the layout the failures were found in."""

    pointer: str
    keyword: str
    item: str | None
    nid: int
    failures: tuple[tuple[int, Any], ...]  # (document index, the value the node rejects there), in canonical order of the values

    @property
    def values(self) -> list[Any]:
        return [value for _, value in self.failures]

    @property
    def documents(self) -> tuple[int, ...]:
        return tuple(sorted({doc for doc, _ in self.failures}))

    @property
    def order(self) -> tuple[list[str], str, str]:
        """Target order: the pointer token by token, then the keyword, then the entry, in code-point order."""
        return (split_pointer(self.pointer), self.keyword, self.item or "")


def group_of(pointer: str, keyword: str, item: str | None, nid: int, failures: Iterable[tuple[int, Any]]) -> FailureGroup:
    """The group with its failures ordered by value and then document, so that the order of the documents does not show."""
    return FailureGroup(pointer, keyword, item, nid, tuple(sorted(failures, key=lambda failure: (sorted_canonical_bytes(failure[1]), failure[0]))))


# ---------------------------------------------------------------------------
# From the Validator's errors to targets
# ---------------------------------------------------------------------------


def _at(document: Any, tokens: Sequence[str]) -> Any:
    here = document
    for token in tokens:
        here = here[int(token)] if isinstance(here, list) else here[token]
    return here


def locate(schema: Any, pointer: str) -> tuple[str, str]:
    """The target a keyword location names: the pointer of its node, and its keyword."""
    tokens, here, at = split_pointer(pointer), "", 0
    node = schema
    while at < len(tokens):
        keyword = tokens[at]
        if keyword == "propertyNames":
            return here, keyword
        taken = 1 if keyword in SUBSCHEMA_KEYWORDS else 2 if keyword in (*SUBSCHEMA_LIST_KEYWORDS, *SUBSCHEMA_DICT_KEYWORDS) else 0
        if taken == 0 or at + taken > len(tokens):
            return here, keyword
        below = _at(node, tokens[at : at + taken])
        ends = at + taken == len(tokens)
        if ends and (keyword in ("contains", "not") or (keyword in ("additionalProperties", "items") and below is False)):
            return here, keyword
        node, here, at = below, join_pointer(here, *tokens[at : at + taken]), at + taken
    if node is not False:
        raise RelaxationError(f"the Validator names {pointer!r}, which is no keyword and no false subschema")
    return here, FALSE


def targets_of(validator: Validator, compiled: Compiled, value: Any) -> list[tuple[str, str, str | None, str, Any]]:
    """Every failing target of a value the schema rejects, once per place in the value.

    Each is ``(pointer, keyword, item, instance pointer, the value the node rejects)``. An extra element under
    ``items: false`` is reported as the array that holds it: the value the schema of the array rejects.
    """
    found: dict[tuple[str, str, str, str], tuple[str, str, str | None, str, Any]] = {}
    for error in validator.errors(compiled, value):
        pointer, keyword = locate(compiled.schema, error.keyword_location)
        place = split_pointer(error.instance_location)
        if keyword == "items":
            place = place[:-1]
        rejected = _at(value, place)
        items: list[str | None] = [None]
        if keyword in ("required", "dependentRequired"):
            held = _at(compiled.schema, [*split_pointer(pointer), keyword])
            if keyword == "required":
                items = [name for name in held if name not in rejected]
            else:
                items = [key for key in held if key in rejected and any(name not in rejected for name in held[key])]
        where = join_pointer("", *place)
        for item in items:
            found.setdefault((pointer, keyword, item or "", where), (pointer, keyword, item, where, rejected))
    if not found:
        raise RelaxationError("the Validator rejects a value and names no failing keyword")
    return list(found.values())


# ---------------------------------------------------------------------------
# Trees whose nodes keep their ids
# ---------------------------------------------------------------------------


def copy_tree(node: SchemaNode) -> SchemaNode:
    """A copy that shares no node and no list with the original and whose nodes have the ids of the original's."""
    if node.boolean is not None:
        return SchemaNode(boolean=node.boolean, nid=node.nid)
    kw: dict[str, Any] = {}
    for keyword, value in node.kw.items():
        if isinstance(value, SchemaNode):
            kw[keyword] = copy_tree(value)
        elif keyword in SUBSCHEMA_LIST_KEYWORDS:
            kw[keyword] = [copy_tree(member) for member in value]
        elif keyword in SUBSCHEMA_DICT_KEYWORDS:
            kw[keyword] = {name: copy_tree(member) for name, member in value.items()}
        elif keyword == "dependentRequired":
            kw[keyword] = {name: list(needed) for name, needed in value.items()}
        else:
            kw[keyword] = list(value) if isinstance(value, list) else value
    return SchemaNode(kw=kw, nid=node.nid)


def reference_target(node: SchemaNode) -> str | None:
    """The name of the ``$defs`` entry a node refers to, if it refers to one."""
    held = node.kw.get("$ref")
    if not isinstance(held, str) or not held.startswith(_DEFS):
        return None
    tokens = split_pointer(unquote(held[1:]))
    return tokens[1] if len(tokens) == 2 else None


def _climb(root: SchemaNode, nids: Iterable[int]) -> list[tuple[int, str]]:
    """Every ``not``, ``if`` and ``oneOf`` the nodes are reached through, as ``(owner, keyword)`` in tree order.

    A node of a ``$defs`` entry is reached from every reference to the entry.
    """
    above: dict[int, tuple[SchemaNode, tuple[str, ...]]] = {}
    referrers: dict[str, list[int]] = {}
    order: dict[int, int] = {}
    for _, node in walk(root):
        order[node.nid] = len(order)
        for tokens, child in node.children():
            above[child.nid] = (node, tokens)
        name = reference_target(node)
        if name is not None:
            referrers.setdefault(name, []).append(node.nid)
    pending, seen, found = [nid for nid in nids if nid in order], {}, {}
    while pending:
        nid = pending.pop()
        if nid in seen or nid not in above:
            continue
        seen[nid] = True
        owner, tokens = above[nid]
        if tokens[0] == "$defs":
            pending += referrers.get(tokens[1], [])
            continue
        if tokens[0] in (*NEGATIONS, "oneOf"):
            found[(owner.nid, tokens[0])] = True
        pending.append(owner.nid)
    return sorted(found, key=lambda guard: (order[guard[0]], guard[1]))


def shown(kw: dict[str, Any]) -> dict[str, Any]:
    """Keywords with their values as the Schema_Emitter writes them."""
    document, _ = SchemaEmitter().layout(SchemaNode(kw=kw))
    return {keyword: document[keyword] for keyword in document if keyword != "$schema"}


@dataclass(frozen=True)
class Change:
    """One Constraint changed or removed."""

    kind: str  # what was done, for example "add types string" or "remove"
    pointer: str  # the Constraint's pointer in the layout just before the change
    keyword: str
    before: Any
    after: Any  # None when removed
    after_ids: tuple[ConstraintId, ...]  # the Constraints that carry the change afterwards
    removed: bool = False


class Draft:
    """A tree being edited, with the changes made so far."""

    def __init__(self, root: SchemaNode) -> None:
        self.root = copy_tree(root)
        self.changes: list[Change] = []
        self.moved: dict[ConstraintId, ConstraintId] = {}  # a Constraint that lives on under another id
        self.reinduced = False  # whether a Pattern was re-induced

    # --- finding things -------------------------------------------------------------------------

    def find(self, nid: int) -> tuple[str, SchemaNode] | None:
        return next(((pointer, node) for pointer, node in walk(self.root) if node.nid == nid), None)

    def node(self, nid: int) -> SchemaNode:
        held = self.find(nid)
        if held is None:
            raise RelaxationError(f"node {nid} is not in the schema")
        return held[1]

    def holds(self, nid: int, keyword: str, item: str | None = None) -> bool:
        """Whether the target is still there."""
        held = self.find(nid)
        if held is None:
            return False
        node = held[1]
        if keyword == FALSE or node.boolean is not None:
            return keyword == FALSE and node.boolean is False
        return keyword in node.kw and (item is None or item in node.kw[keyword])

    def removed_with(self, nid: int, keyword: str, item: str | None = None) -> tuple[int, str, str | None]:
        """The target whose removal removes this one: itself, but for a ``false`` under ``then`` or ``else``, which goes with the ``if``."""
        if keyword == FALSE:
            for _, owner in walk(self.root):
                if "if" in owner.kw and any(branch in owner.kw and owner.kw[branch].nid == nid for branch in ("then", "else")):
                    return owner.nid, "if", None
        return nid, keyword, item

    def pointers(self, nid: int, keyword: str, item: str | None = None) -> list[str]:
        """The Kernel's pointers for the removal of a target: one, but for a ``dependentRequired`` key, which has one per dependent."""
        nid, keyword, item = self.removed_with(nid, keyword, item)
        held = self.find(nid)
        if held is None:
            raise RelaxationError(f"node {nid} is not in the schema")
        here, node = held
        if keyword == FALSE:
            return [here]
        if keyword == "required":
            return [join_pointer(here, keyword, sorted(set(node.kw[keyword])).index(item))]  # type: ignore[arg-type]
        if keyword == "dependentRequired":
            return [join_pointer(here, keyword, item, index) for index in range(len(set(node.kw[keyword][item])))]  # type: ignore[index,arg-type]
        return [join_pointer(here, keyword)]

    def label(self, nid: int, keyword: str, item: str | None = None) -> str:
        """The one pointer a record names the target by."""
        if keyword == FALSE:
            return self.find(nid)[0]  # type: ignore[index]
        if keyword == "dependentRequired" and item is not None:
            return join_pointer(self.find(nid)[0], keyword, item)  # type: ignore[index]
        return self.pointers(nid, keyword, item)[0]

    def constraint(self, nid: int, keyword: str, item: str | None = None) -> Any:
        """The target's value as JSON."""
        node = self.node(nid)
        if keyword == FALSE:
            return False
        if keyword == "required":
            return item
        if keyword == "dependentRequired":
            return sorted(set(node.kw[keyword][item]))
        if keyword == "if":
            return shown({name: node.kw[name] for name in ("if", "then", "else") if name in node.kw})
        return shown({keyword: node.kw[keyword]})[keyword]

    # --- editing --------------------------------------------------------------------------------

    def drop(self, nid: int, keyword: str, item: str | None = None) -> None:
        """Remove a target exactly as the Kernel's ``RemoveAt`` does."""
        nid, keyword, item = self.removed_with(nid, keyword, item)
        node = self.node(nid)
        if keyword == FALSE:
            node.boolean = True
        elif keyword == "required":
            node.kw[keyword] = [name for name in node.kw[keyword] if name != item]
        elif keyword == "dependentRequired":
            del node.kw[keyword][item]
        else:
            del node.kw[keyword]
            if keyword == "if":
                node.kw.pop("then", None)
                node.kw.pop("else", None)

    def convert(self, nid: int) -> tuple[int, list[ConstraintId]]:
        """Turn the ``oneOf`` of a node into an ``anyOf``; beside an ``anyOf``, into a new ``allOf`` entry that holds it.

        Returns the node that holds the new ``anyOf`` and the Constraints that now say it.
        """
        node = self.node(nid)
        branches = node.kw.pop("oneOf")
        holder, extra = node, []
        if "anyOf" in node.kw:
            holder = SchemaNode()
            node.kw.setdefault("allOf", []).append(holder)
            extra = [ConstraintId(nid, "allOf")]
        holder.kw["anyOf"] = branches
        ids = [ConstraintId(holder.nid, "anyOf", index) for index in range(len(branches))]
        for index, new in enumerate(ids):
            self.moved[ConstraintId(nid, "oneOf", index)] = new
        return holder.nid, [*ids, *extra]

    # --- guards ---------------------------------------------------------------------------------

    def guards(self, nid: int, keyword: str, item: str | None = None) -> tuple[list[int], list[tuple[int, str]]]:
        """What keeps the target from a Monotone_Position: the ``oneOf``s to convert, then the ``not``s and ``if``s to remove."""
        if not any(name in node.kw for _, node in walk(self.root) for name in (*NEGATIONS, "oneOf")):
            return [], []
        if kernel.is_monotone(kernel.to_root(SchemaModel(self.root)), self.pointers(nid, keyword, item)[0]):
            return [], []
        negations = [guard for guard in _climb(self.root, [nid]) if guard[1] in NEGATIONS]
        trial = Draft(self.root)
        for owner, name in negations:
            if trial.holds(owner, name):  # not when it went with an outer one
                trial.drop(owner, name)
        return [owner for owner, name in _climb(trial.root, [nid, *(owner for owner, _ in negations)]) if name == "oneOf"], negations

    def record(self, kind: str, nid: int, keyword: str, item: str | None, edit: Callable[[], tuple[Any, Sequence[ConstraintId]] | None]) -> None:
        """Make one edit and list it. The edit returns the value afterwards and the Constraints that say it, or ``None`` for a removal."""
        pointer, before = self.label(nid, keyword, item), self.constraint(nid, keyword, item)
        done = edit()
        after, ids = done if done is not None else (None, ())
        self.changes.append(Change(kind, pointer, keyword, before, after, tuple(ids), done is None))

    def record_conversion(self, owner: int) -> None:
        def edit() -> tuple[Any, Sequence[ConstraintId]]:
            holder, ids = self.convert(owner)
            return shown({"anyOf": self.node(holder).kw["anyOf"]}), ids

        self.record("convert to anyOf", owner, "oneOf", None, edit)

    def record_removal(self, nid: int, keyword: str, item: str | None = None) -> None:
        nid, keyword, item = self.removed_with(nid, keyword, item)
        self.record(REMOVE, nid, keyword, item, lambda: self.drop(nid, keyword, item))

    def unguard(self, nid: int, keyword: str, item: str | None = None) -> None:
        conversions, negations = self.guards(nid, keyword, item)
        for owner in conversions:
            self.record_conversion(owner)
        for owner, name in negations:
            if self.holds(owner, name):
                self.record_removal(owner, name)


def repair_references(old: SchemaNode, root: SchemaNode) -> None:
    """Keep every local ``$ref`` of an edited tree naming the node it named in ``old``.

    A node that has moved is referred to at its new pointer, and a node that was removed is put into the root
    ``$defs`` under the first free name of ``relaxed``, ``relaxed-2``, ... References to an entry of ``$defs``
    need nothing: no edit removes an entry.
    """
    targets: dict[int, int] = {}  # the node that refers -> the node it refers to
    for _, node in walk(old):
        held = node.kw.get("$ref")
        if isinstance(held, str) and held.startswith("#/") and reference_target(node) is None:
            try:
                target = resolve_pointer(old, unquote(held[1:]))
            except KeyError:
                continue
            if isinstance(target, SchemaNode):
                targets[node.nid] = target.nid
    while targets:
        present = {node.nid: (pointer, node) for pointer, node in walk(root)}
        missing = next((target for source, target in targets.items() if source in present and target not in present), None)
        if missing is None:
            for source, target in targets.items():
                if source in present:
                    present[source][1].kw["$ref"] = "#" + quote(present[target][0], safe=_URI_SAFE)
            return
        defs, name, count = root.kw.setdefault("$defs", {}), MOVED_NAME, 1
        while name in defs:
            count += 1
            name = f"{MOVED_NAME}-{count}"
        defs[name] = copy_tree(next(node for _, node in walk(old) if node.nid == missing))


# ---------------------------------------------------------------------------
# The table
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class _Option:
    """A row's entry: its place in the documented order, its name, and the edit. ``edit`` is ``None`` for the removal."""

    order_key: tuple[int, ...]
    kind: str
    edit: Callable[[Draft], tuple[Any, Sequence[ConstraintId]]] | None


# The places of the documented order, least widening first.
_WIDEN, _RELAX_BRANCH, _ADD_BRANCH, _LAST = range(4)


@dataclass
class _Table:
    """Reads the table for one covering schema."""

    ctx: InferenceContext
    instances: Instances
    inducer: Inducer | None

    # --- verdicts on a part of the schema ---------------------------------------------------------

    def compiled(self, root: SchemaNode, node: SchemaNode) -> tuple[SchemaNode, Compiled]:
        """A node as a schema of its own: with the ``$defs`` of the root, and the node's own id."""
        whole = node
        if node.boolean is None and "$defs" in root.kw:
            whole = SchemaNode(kw={**node.kw, "$defs": root.kw["$defs"]}, nid=node.nid)
        return whole, self.ctx.validator.compile(SchemaEmitter().layout(whole)[0])

    def accepts(self, root: SchemaNode, node: SchemaNode, value: Any) -> bool:
        return self.ctx.validator.is_valid(self.compiled(root, node)[1], value)

    def local_failures(self, draft: Draft, node: SchemaNode, values: Sequence[Any]) -> list[FailureGroup]:
        """The failures of the values under one subschema, in target order of the whole schema."""
        whole, compiled = self.compiled(draft.root, node)
        found: dict[tuple[int, str, str | None], list[tuple[int, Any]]] = {}
        for value in values:
            if self.ctx.validator.is_valid(compiled, value):
                continue
            for pointer, keyword, item, _, rejected in targets_of(self.ctx.validator, compiled, value):
                found.setdefault((resolve_pointer(whole, pointer).nid, keyword, item), []).append((0, rejected))
        places = {held.nid: pointer for pointer, held in walk(draft.root)}
        return sorted((group_of(places[nid], keyword, item, nid, failures) for (nid, keyword, item), failures in found.items()), key=lambda group: group.order)

    def remaining(self, on: Draft, group: FailureGroup) -> FailureGroup | None:
        """The part of a group that still fails after other edits.

        A keyword that holds subschemas can have been cured by an edit inside them, or inside a ``$defs`` entry
        they refer to. Any other Constraint changes only under its own target.
        """
        if not on.holds(group.nid, group.keyword, group.item):
            return None
        if group.keyword not in ("anyOf", "oneOf", "not", "contains"):
            return group
        alone = SchemaNode(kw={group.keyword: on.node(group.nid).kw[group.keyword]})
        left = tuple(failure for failure in group.failures if not self.accepts(on.root, alone, failure[1]))
        return replace(group, failures=left) if left else None

    # --- rows -------------------------------------------------------------------------------------

    def options(self, draft: Draft, group: FailureGroup) -> list[_Option]:
        """The row of the failing keyword, in the documented order; the removal is last."""
        node, keyword, values = draft.node(group.nid), group.keyword, group.values
        rows: list[_Option] = []
        if keyword == "type":
            rows = self._types(node, values)
        elif keyword in ("enum", "const"):
            rows = [_Option((_WIDEN,), "add values", lambda on: self._add_values(on, group))]
        elif keyword == "pattern":
            rows = self._pattern(group)
        elif keyword in BOUND_KEYWORDS:
            rows = self._bound(group)
        elif keyword == "additionalProperties":
            rows = [_Option((_WIDEN,), "add properties", lambda on: self._add_properties(on, group))]
        elif keyword == "items":
            rows = [_Option((_WIDEN,), "replace with the schema of the extra elements", lambda on: self._add_items(on, group))]
        elif keyword == FALSE:
            rows = [_Option((_WIDEN,), "replace with the schema of the values", lambda on: self._fill(on, group))]
        elif keyword == "anyOf":
            rows = self._branches(node.kw["anyOf"], lambda on: (group.nid, []), values, "")
        elif keyword == "oneOf":
            unmatched = [value for value in values if not any(self.accepts(draft.root, branch, value) for branch in node.kw["oneOf"])]
            if unmatched:
                rows = self._branches(node.kw["oneOf"], lambda on: on.convert(group.nid), unmatched, "convert to anyOf and ")
            else:
                rows = [_Option((_WIDEN,), "convert to anyOf", lambda on: self._convert(on, group))]
        elif keyword not in ("format", "required", "dependentRequired", "uniqueItems", "contains", "propertyNames", "not"):
            raise RelaxationError(f"the relaxation table has no row for the keyword {keyword!r} at {group.pointer!r}")
        return [*rows, _Option((_LAST,), REMOVE, None)]

    def _types(self, node: SchemaNode, values: Sequence[Any]) -> list[_Option]:
        held = node.kw["type"]
        names = [held] if isinstance(held, str) else list(held)
        # A non-integral number under `integer` adds `number` beside it: the Widening check compares the names as sets.
        added = [name for name in type_names([jtype(value) for value in values]) if name not in names]

        def edit(on: Draft) -> tuple[Any, Sequence[ConstraintId]]:
            on.node(node.nid).kw["type"] = [*names, *added]
            return on.constraint(node.nid, "type"), [ConstraintId(node.nid, "type")]

        return [_Option((_WIDEN,), f"add types {', '.join(added)}", edit)] if added else []

    @staticmethod
    def _add_values(on: Draft, group: FailureGroup) -> tuple[Any, Sequence[ConstraintId]]:
        node, here = on.node(group.nid), ConstraintId(group.nid, "enum")
        if group.keyword == "const":
            held = [node.kw.pop("const")]
            on.moved[ConstraintId(group.nid, "const")] = here
        else:
            held = list(node.kw["enum"])
        members = {value_order(value): value for value in [*group.values, *held]}
        node.kw["enum"] = [members[key] for key in sorted(members)]
        return on.constraint(group.nid, "enum"), [here]

    def _pattern(self, group: FailureGroup) -> list[_Option]:
        if self.inducer is None or not self.ctx.in_effect(PATTERN_TECHNIQUE, PATTERN_KIND)[0]:  # type: ignore[misc]
            return []
        strings = {value: True for value in [*self.instances(group.nid), *group.values] if isinstance(value, str)}
        union = sorted(strings)
        source = self.inducer(union)
        if source is None:
            return []
        try:
            if not all(self.ctx.validator.matches_pattern(source, text) for text in union):
                return []
        except CompileError:
            return []

        def edit(on: Draft) -> tuple[Any, Sequence[ConstraintId]]:
            on.node(group.nid).kw["pattern"] = source
            on.reinduced = True
            return source, [ConstraintId(group.nid, "pattern")]

        return [_Option((_WIDEN,), f"re-induce {source}", edit)]

    @staticmethod
    def _bound(group: FailureGroup) -> list[_Option]:
        keyword = group.keyword
        family, side = BOUND_SIDES[_INCLUSIVE.get(keyword, keyword)]
        quantities = group.values if family == "number" else [len(value) for value in group.values]
        extreme = (min if side == MINIMUM else max)(exact(quantity) for quantity in quantities)
        limits = [limit for limit, _ in ladder(quantities, side, counts=family != "number")]
        if keyword in _INCLUSIVE:
            limits = [limit for limit in limits if exact(limit) != extreme]
        if not limits:
            return []
        # The ladder is in increasing order and every limit on it covers the failing values: the nearest is the next looser.
        limit = limits[-1] if side == MINIMUM else limits[0]

        def edit(on: Draft) -> tuple[Any, Sequence[ConstraintId]]:
            on.node(group.nid).kw[keyword] = limit
            return on.constraint(group.nid, keyword), [ConstraintId(group.nid, keyword)]

        return [_Option((_WIDEN,), f"loosen to {canonical_dumps(limit).decode('utf-8').strip()}", edit)]

    def _add_properties(self, on: Draft, group: FailureGroup) -> tuple[Any, Sequence[ConstraintId]]:
        node = on.node(group.nid)
        patterns = list(node.kw.get("patternProperties", {}))
        held: dict[str, list[Any]] = {}
        for value in group.values:
            for key, member in value.items():
                if key not in node.kw.get("properties", {}) and not any(self.ctx.validator.matches_pattern(pattern, key) for pattern in patterns):
                    held.setdefault(key, []).append(member)
        added = {key: naive_merge(held[key]).root for key in sorted(held)}
        node.kw["properties"] = {**node.kw.get("properties", {}), **added}
        return shown({"properties": added, "additionalProperties": node.kw["additionalProperties"]}), [
            ConstraintId(group.nid, "additionalProperties"), ConstraintId(group.nid, "properties"),
        ]  # fmt: skip

    @staticmethod
    def _add_items(on: Draft, group: FailureGroup) -> tuple[Any, Sequence[ConstraintId]]:
        node = on.node(group.nid)
        first = len(node.kw.get("prefixItems", []))
        node.kw["items"] = naive_merge([element for value in group.values for element in value[first:]]).root
        return on.constraint(group.nid, "items"), [ConstraintId(group.nid, "items")]

    @staticmethod
    def _fill(on: Draft, group: FailureGroup) -> tuple[Any, Sequence[ConstraintId]]:
        node = on.node(group.nid)  # it stays the same node: what refers to it by id still does
        node.boolean, node.kw = None, naive_merge(group.values).root.kw
        return shown(node.kw), constraints_of(node)

    @staticmethod
    def _convert(on: Draft, group: FailureGroup) -> tuple[Any, Sequence[ConstraintId]]:
        holder, ids = on.convert(group.nid)
        return shown({"anyOf": on.node(holder).kw["anyOf"]}), ids

    def _branches(self, branches: list[SchemaNode], start: Callable[[Draft], tuple[int, list[ConstraintId]]], values: list[Any], prefix: str) -> list[_Option]:
        """The candidates of an ``anyOf`` no branch of which matches. ``start`` gives the node that holds it, after converting a ``oneOf``."""

        def after(on: Draft, holder: int, ids: Iterable[ConstraintId]) -> tuple[Any, Sequence[ConstraintId]]:
            held = on.find(holder)
            whole = {"anyOf": held[1].kw["anyOf"]} if held is not None and "anyOf" in held[1].kw else {}
            return shown(whole), sorted(set(ids))

        def relax(index: int) -> Callable[[Draft], tuple[Any, Sequence[ConstraintId]]]:
            def edit(on: Draft) -> tuple[Any, Sequence[ConstraintId]]:
                holder, ids = start(on)
                ids = [*ids, ConstraintId(holder, "anyOf", index), *self._relax_branch(on, branches[index].nid, values)]
                return after(on, holder, ids)

            return edit

        def add(on: Draft) -> tuple[Any, Sequence[ConstraintId]]:
            holder, ids = start(on)
            held = on.node(holder).kw["anyOf"]
            held.append(naive_merge(values).root)
            return after(on, holder, [*ids, ConstraintId(holder, "anyOf", len(held) - 1)])

        rows = [_Option((_RELAX_BRANCH, index), f"{prefix}relax branch {index}", relax(index)) for index in range(len(branches))]
        return [*rows, _Option((_ADD_BRANCH,), f"{prefix}add a branch", add)]

    def _relax_branch(self, on: Draft, nid: int, values: Sequence[Any]) -> list[ConstraintId]:
        """Widen one branch until it accepts the values: the first candidate of each local failure, its removal if it fails again."""
        touched: list[ConstraintId] = []
        seen: dict[tuple[int, str, str | None], bool] = {}
        at = nid
        while True:
            held = on.find(at)
            if held is None:  # it went with a guard
                return touched
            groups = self.local_failures(on, held[1], values)
            if not groups:
                return touched
            for found in groups:
                group = self.remaining(on, found)
                if group is None:
                    continue
                target = (group.nid, group.keyword, group.item)
                options = self.options(on, group)
                touched += self.apply(on, options[-1] if target in seen else options[0], group, listed=False)
                seen[target] = True

    def apply(self, on: Draft, option: _Option, group: FailureGroup, *, listed: bool = True) -> tuple[ConstraintId, ...]:
        """Make the edit of an option after the guard changes it needs. Returns the Constraints that carry it.

        ``listed=False`` is for an edit inside a branch, which is a part of the change of the ``anyOf``: its own
        guard changes are listed and it is not.
        """
        on.unguard(group.nid, group.keyword, group.item)
        if not on.holds(group.nid, group.keyword, group.item):
            return ()  # a guard that held the target is gone, and the target with it
        edit = option.edit
        if edit is None:
            (on.record_removal if listed else on.drop)(group.nid, group.keyword, group.item)
            return ()
        if not listed:
            return tuple(edit(on)[1])
        on.record(option.kind, group.nid, group.keyword, group.item, lambda: edit(on))
        return on.changes[-1].after_ids


@dataclass(frozen=True, eq=False)
class Relaxation:
    """One candidate: a relaxed copy of the covering schema."""

    order_key: tuple[int, ...]
    kind: str
    root: SchemaNode
    changes: tuple[Change, ...]  # guard changes first, the change of the target last
    moved: dict[ConstraintId, ConstraintId] = field(repr=False)
    node: SchemaNode  # what the target's node has become: what the candidate is scored as
    reinduced: bool  # it holds a re-induced Pattern, which the Widening check may refuse

    def candidate(self) -> Candidate:
        return Candidate(None, self.order_key, self.node, self.kind)


def still_failing(group: FailureGroup, model: SchemaModel, ctx: InferenceContext) -> FailureGroup | None:
    """The group as it stands against a model changed since it was found, or ``None`` when nothing of it is left."""
    return _Table(ctx, lambda nid: (), None).remaining(Draft(model.root), group)


def _each(table: _Table, model: SchemaModel, group: FailureGroup) -> Iterator[Relaxation]:
    for option in table.options(Draft(model.root), group):
        on = Draft(model.root)
        table.apply(on, option, group)
        repair_references(model.root, on.root)
        held = on.find(group.nid)
        node = held[1] if held is not None else SchemaNode(boolean=True)  # it went with a guard: nothing is left to reject a value
        yield Relaxation(option.order_key, option.kind, on.root, tuple(on.changes), dict(on.moved), node, on.reinduced)


def candidates(
    group: FailureGroup, model: SchemaModel, ctx: InferenceContext, *, instances: Instances = lambda nid: (), inducer: Inducer | None = None
) -> list[Relaxation]:
    """The relaxed copies of the covering schema for one failure group, in the documented order; the last removes the target.

    ``instances`` gives the values a node is evaluated on, from which a Pattern is re-induced together with the
    failing strings, and ``inducer`` induces it. Without an inducer, or with ``values.pattern`` not in effect, a
    ``pattern`` is only removed.
    """
    return list(_each(_Table(ctx, instances, inducer), model, group))
