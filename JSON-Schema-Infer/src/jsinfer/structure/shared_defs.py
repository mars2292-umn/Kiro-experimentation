"""Shared_Definitions and recursion (Requirement 8): one subschema under ``$defs`` for what occurs at several Paths.

Three things put a subschema under the root ``$defs`` and a ``$ref`` where it stood.

**Recursion** (8.4, 8.8; ``find_recursion``, called by the walk). At an object
Path P, a *step* is one property, or one property's array elements, whose
objects share a property name with the objects of P. The *levels* of a step
are the objects of P, the objects one step below them, and so on down the
data. Merge-or-Split judges whether the levels are one subschema. When they
are, the walk infers the definition body once from the union of the levels,
with a reference at P and at the step inside the body, so the schema holds
one copy whatever the observed depth.

**Cross-Path merges** (8.3; ``merge_sites``). Object subschemas at Paths of
which neither is a prefix of the other, which share a property name and are
not structurally equivalent, are taken pair by pair in descending overlap of
their property names. Merge-or-Split judges each pair, and a merge infers
one definition from the union of the two views. A definition made by an
earlier merge is a site of later ones, so three near-duplicates end as one
definition, and the definition nothing refers to any more is pruned.

**Equivalence extraction** (8.1, 8.2, 8.6; ``extract``). Structurally
equivalent subschemas at two or more Paths become one definition when the
model is strictly shorter in bits with it.

``SharedDefinitionPass`` runs the last two on the model of a segment, names
the definitions, infers each extracted one once more from the union of its
sites' views (``reinfer``), so that its Constraints, records and report
entries speak of every referencing Path, and then records the
``shared_definition`` decisions with the final names and the pointers of
the ``$ref``s. What a replaced subschema's analysis recorded in the report
is forgotten with it, by the range of entries its node holds.

The union of sites or levels is judged in one way (``judge_union``). Its
objects are grouped by Object_Signature, each signature going to the site or
level that holds most of its objects; that grouping is recorded as a
``variant_grouping`` decision made by priority, with the one grouping, under
the Technique that asked. When every signature goes to one site the sites
cannot be told apart by signature, and the objects are grouped by the site
they stand at instead. Merge-or-Split then compares the groups kept apart
with all of them merged, through the DecisionEngine as at one Path, and its
Fallback_Behavior is to keep them apart.

Definitions carry provisional names (``def-1``, ``def-2``, ...) until
``name_definitions`` gives each the name of 8.5. Every ``$ref`` written here
names an entry of the root ``$defs``, never ``#``; a recursive definition
whose top level is the root leaves the root a ``$ref`` beside ``$defs``. A
definition refers to itself only at its step, below ``properties`` or
``items``, so every schema stays Guarded (8.9).

Limits
    A recursion is found through steps of one property; a cycle through two
    or more properties is not. Cross-Path merges leave out Paths of which one
    is a prefix of the other (those are the walk's) and the bodies of
    recursive definitions. Judging every overlapping pair costs time
    quadratic in the object Paths of a model; only the merges are bounded
    (``shared_defs.max_merges``).
"""

from __future__ import annotations

import hashlib
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from fractions import Fraction
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import ELEM_STEP, KEY, Path, Step, key_step, render
from jsinfer.core.provenance import CandidateScore, ProvenanceRecord, Resolution, Support, to_json
from jsinfer.core.report import ReportBuilder
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, constraints_of, definition_name, definition_ref, walk
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, DecisionPoint, RecordTemplate
from jsinfer.io.emit import subschema_bytes
from jsinfer.learn.features import featurize
from jsinfer.mdl.scorer import Score
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.structure.nodes import Analyzed, Built, Definition, Reference
from jsinfer.structure.variants import KIND as GROUPING_KIND
from jsinfer.structure.variants import MERGE_KIND, MERGED, SPLIT, canonical_labels, object_signatures

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "shared_definition"
SHARED_DEFS: Final = "structure.shared_defs"
RECURSION: Final = "structure.recursion"
INLINE: Final = "inline"
EXTRACTED: Final = "extracted"
DEFAULT_NAME: Final = "def"
"""The name of a Shared_Definition none of whose Paths has an object-key step (8.5)."""
PROVISIONAL: Final = "def-"
MIN_KEYWORDS: Final = 2
"""A subschema of fewer keywords is no candidate for extraction: a ``$ref`` is a keyword itself."""
NOT_SHORTER: Final = "the model is not shorter in bits with the subschema extracted"
ONE_REFERENCE: Final = "one reference to the definition is left after a subschema that held the others was extracted"

_NO_CONSTRAINT: Final = ("$defs", "$schema", "x-provenance")

RelativeStep = tuple[Step, ...]
"""A step of a recursion: one property (a Key step), or one property's array elements (a Key step and ``[*]``)."""


# ---------------------------------------------------------------------------
# 46.1 Canonical hashes and the index of sites
# ---------------------------------------------------------------------------


def canonical_hash(node: SchemaNode) -> str:
    """A digest of the subschema's canonical bytes; Provenance_Records and ``x-provenance`` are no part of them.

    Two subschemas have equal hashes exactly when their Constraints are identical: when they are structurally
    equivalent (8.1).
    """
    return hashlib.sha256(subschema_bytes(node)).hexdigest()


@dataclass(frozen=True, eq=False)
class Site:
    """One place a subschema occurs at: its Path, its node, and the non-flagged Observations it was inferred from."""

    path: Path
    pointer: str  # the JSON Pointer of the node in the model as it was indexed
    node: SchemaNode
    view: View
    count: int


def _keywords(node: SchemaNode) -> list[str]:
    return [keyword for keyword in node.kw if keyword not in _NO_CONSTRAINT]


def site_index(model: SchemaModel, views: Mapping[int, Analyzed] | None = None, most: int | None = None) -> dict[str, tuple[Site, ...]]:
    """Every subschema of two or more keywords the walk analyzed, by canonical hash, with the sites it occurs at.

    ``views`` is what each node was analyzed from, by node id (default: the model's own record). The sites of a
    hash are in Path order, at most ``most`` of them, and the hashes in canonical order: by descending number of
    sites, then by hash. Nothing depends on the order the documents came in.
    """
    views = model.sites if views is None else views
    found: dict[str, list[Site]] = {}
    for pointer, node in walk(model.root):
        held = views.get(node.nid)
        if held is None or node.boolean is not None or len(_keywords(node)) < MIN_KEYWORDS:
            continue
        found.setdefault(canonical_hash(node), []).append(Site(held.view.path, pointer, node, held.view, len(held.view)))
    kept = {digest: tuple(sorted(sites, key=lambda site: (site.path, site.pointer))[:most]) for digest, sites in found.items()}
    return {digest: kept[digest] for digest in sorted(kept, key=lambda digest: (-len(kept[digest]), digest))}


# ---------------------------------------------------------------------------
# 46.2 Names
# ---------------------------------------------------------------------------


def _key_name(definition: Definition) -> str:
    """The object key with the most Observations of the subschema; the smallest of several; the default with none."""
    counts: dict[str, int] = {}
    for path, count in definition.sites:
        keys = [step.key for step in path if step.kind == KEY]
        if keys:
            counts[keys[-1]] = counts.get(keys[-1], 0) + count
    return min(counts, key=lambda key: (-counts[key], key)) if counts else DEFAULT_NAME


def definition_names(defs: Sequence[Definition]) -> list[str]:
    """The name of each Shared_Definition (8.5), in the order given.

    A definition is named after the object key with the most non-flagged Observations of its subschema, where
    the key of an Observation is the last object-key step of its Path; of several such keys the smallest in
    code-point order; ``def`` when no Path of the subschema has an object-key step. Of the definitions that
    would share a name, the one with the most Observations keeps it and the others take the suffixes 2, 3, ... in
    descending Observation count, those of equal count in the order of their serialized subschemas. A suffixed
    name that is another definition's name is passed over.
    """
    wanted = [_key_name(definition) for definition in defs]
    weight = [sum(count for _, count in definition.sites) for definition in defs]
    serialized = [subschema_bytes(definition.body) for definition in defs]
    taken = dict.fromkeys(wanted)
    names: list[str] = list(wanted)
    for name in sorted(taken):
        sharing = sorted((at for at in range(len(defs)) if wanted[at] == name), key=lambda at: (-weight[at], serialized[at], at))
        suffix = 2
        for at in sharing[1:]:
            while f"{name}{suffix}" in taken:
                suffix += 1
            names[at] = f"{name}{suffix}"
            taken[names[at]] = None
    return names


# ---------------------------------------------------------------------------
# The definitions of a model
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _Position:
    """Where a node stands: under a keyword of its parent, and at which entry of it."""

    parent: SchemaNode
    keyword: str
    item: str | int | None

    def put(self, node: SchemaNode) -> None:
        if self.item is None:
            self.parent.kw[self.keyword] = node
        else:
            self.parent.kw[self.keyword][self.item] = node


def _positions(root: SchemaNode) -> dict[int, _Position]:
    """The position of every node below the root, by node id."""
    found: dict[int, _Position] = {}
    waiting = [root]
    while waiting:
        node = waiting.pop()
        for tokens, child in node.children():
            item: str | int | None = None
            if len(tokens) > 1:
                item = int(tokens[1]) if isinstance(node.kw[tokens[0]], list) else tokens[1]
            found[child.nid] = _Position(node, tokens[0], item)
            waiting.append(child)
    return found


def _definitions(root: SchemaNode) -> dict[str, SchemaNode]:
    held = root.kw.get("$defs") if root.boolean is None else None
    return held if isinstance(held, dict) else {}


def _discard(model: SchemaModel, node: SchemaNode, report: ReportBuilder | None = None) -> list[int]:
    """Forget what the model records about a subschema that left it; returns the ids of its nodes.

    With ``report``, the entries the analysis of each of its nodes recorded are forgotten too: exactly those, by
    the range each node holds, so that the report describes the schema as it is emitted.
    """
    gone = []
    for _, below in walk(node):
        gone.append(below.nid)
        held = model.sites.pop(below.nid, None)
        if report is not None and held is not None and held.entries is not None:
            report.forget_between(*held.entries)
        for constraint in constraints_of(below):
            model.provenance.pop(constraint, None)
    return gone


def _refer(model: SchemaModel, name: str, definition: Definition, reference: Reference) -> None:
    """Make the node of a reference the ``$ref`` to the definition, with the definition's decision as its record."""
    reference.node.kw["$ref"] = definition_ref(name)
    record = definition.template.record(Support(reference.count, reference.count), details={"origin": definition.origin})
    model.provenance[ConstraintId(reference.node.nid, "$ref")] = record


def install(model: SchemaModel, definitions: Sequence[Definition]) -> list[str]:
    """Put definitions under the root ``$defs`` and make their references ``$ref`` nodes; returns their provisional names."""
    if not definitions:
        return []
    if model.root.boolean is not None:
        raise ValueError("a boolean schema holds no definitions")
    defs = model.root.kw.setdefault("$defs", {})
    names = []
    for definition in definitions:
        number = len(defs) + 1
        while f"{PROVISIONAL}{number}" in defs:
            number += 1
        name = f"{PROVISIONAL}{number}"
        defs[name] = definition.body
        model.definitions[name] = definition
        for reference in definition.references:
            _refer(model, name, definition, reference)
        names.append(name)
    return names


def _referring(node: SchemaNode, *, defs: bool = True) -> list[tuple[str, SchemaNode]]:
    """Every ``$ref`` to a ``$defs`` entry at or below a node, as (name, node); ``defs=False`` leaves the node's own ``$defs`` out."""
    found = []
    waiting = [node]
    first = True
    while waiting:
        here = waiting.pop()
        name = definition_name(here.kw.get("$ref")) if here.boolean is None else None
        if name is not None:
            found.append((name, here))
        waiting += [child for tokens, child in here.children() if defs or not first or tokens[0] != "$defs"]
        first = False
    return found


def prune(model: SchemaModel, report: ReportBuilder | None = None) -> list[str]:
    """Remove the definitions nothing refers to any more, with what the model (and ``report``) records about them; returns their names."""
    defs = _definitions(model.root)
    reached: dict[str, None] = {}
    waiting = [name for name, _ in _referring(model.root, defs=False)]
    while waiting:
        name = waiting.pop()
        if name in reached or name not in defs:
            continue
        reached[name] = None
        waiting += [inner for inner, _ in _referring(defs[name])]
    removed = [name for name in sorted(defs) if name not in reached and name in model.definitions]
    for name in removed:
        _discard(model, defs.pop(name), report)
        del model.definitions[name]
    if not defs:
        model.root.kw.pop("$defs", None)
    return removed


def name_definitions(model: SchemaModel, report: ReportBuilder | None = None) -> dict[str, str]:
    """Give every Shared_Definition of the model its name (8.5) and rewrite the ``$ref``s; returns old name to new."""
    prune(model, report)
    defs = _definitions(model.root)
    old = sorted(model.definitions)
    if not old:
        return {}
    renamed = dict(zip(old, definition_names([model.definitions[name] for name in old]), strict=True))
    for name, node in _referring(model.root):
        if name in renamed:
            node.kw["$ref"] = definition_ref(renamed[name])
    others = {name: body for name, body in defs.items() if name not in renamed}
    clash = [name for name in renamed.values() if name in others]
    if clash:
        raise ValueError(f"$defs already holds {', '.join(sorted(clash))}")
    model.root.kw["$defs"] = {**others, **{renamed[name]: defs[name] for name in old}}
    model.definitions = {renamed[name]: model.definitions[name] for name in old}
    return renamed


# ---------------------------------------------------------------------------
# Judging a union of sites or levels (8.3)
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Judged:
    """What Merge-or-Split said about a union of sites or levels."""

    merged: bool
    template: RecordTemplate  # the record of every Constraint the outcome produces, short of the Support
    union: View  # the objects of every part


def _part_of(union: View, parts: Sequence[View]) -> np.ndarray:
    """For each row of the union, which of the views it was united from holds it (the first of several)."""
    held: dict[Path, list[tuple[np.ndarray, int]]] = {}
    for index, part in enumerate(parts):
        for rows in part.parts:
            held.setdefault(rows.column, []).append((rows.rows, index))
    found = []
    for rows in union.parts:
        of = np.full(len(rows.rows), -1, dtype=np.int64)
        for members, index in reversed(held.get(rows.column, [])):
            of[np.isin(rows.rows, members)] = index
        found.append(of)
    return np.concatenate(found) if found else np.empty(0, dtype=np.int64)


def judge_union(parts: Sequence[View], origin: str, path: Path, site_paths: Sequence[Path], ctx: InferenceContext) -> Judged:
    """Resolve Merge-or-Split for the objects of several sites or recursion levels (see the module text).

    ``parts`` are the object views, which share no row. Two entries are recorded at ``path``: the grouping, a
    ``variant_grouping`` decision made by priority with the one grouping under ``origin``, and the Merge-or-Split
    decision, both with ``origin`` and the Paths of the sites.
    """
    engine, scorer = ctx.engine, ctx.scorer
    assert engine is not None and scorer is not None
    union = parts[0]
    for part in parts[1:]:
        union = union.union(part)
    signatures = object_signatures(union)
    objects = signatures.objects
    part_of = _part_of(objects, parts)
    held = np.zeros((len(signatures), len(parts)), dtype=np.int64)
    np.add.at(held, (signatures.of_object, part_of), 1)
    labels = canonical_labels(held.argmax(axis=1).tolist())  # the first of several parts that hold as many: the shallowest
    groups, grouped_by = np.asarray(labels, dtype=np.int64)[signatures.of_object], "signature"
    if len(dict.fromkeys(labels)) < 2:  # noqa: PLR2004
        # No signature tells the parts apart: the candidate Variants are the parts themselves.
        groups, grouped_by = np.unique(part_of, return_inverse=True)[1].astype(np.int64), "site"
    count = int(groups.max()) + 1
    shared = {"origin": origin, "site_paths": [render(site) for site in site_paths], "signatures": len(signatures), "objects": len(objects)}

    resolution = Resolution("priority", origin, (CandidateScore(origin, origin),))
    written = to_json(ProvenanceRecord(origin, Support(0, 0), 0.5, None, resolution, None))
    ctx.report.decision(
        GROUPING_KIND, path, "priority", origin, written["resolution"]["candidates"], details={**shared, "variants": count, "grouped_by": grouped_by}
    )

    split_node = SchemaNode(kw={"anyOf": [naive_node(objects.subset(groups == group)) for group in range(count)]})
    merged_node = naive_node(objects)
    candidates = [
        Candidate(None, (0,), split_node, SPLIT, score=scorer.score(split_node, objects, assignments={split_node.nid: groups}), groups=groups),
        Candidate(None, (1,), merged_node, MERGED, score=scorer.score(merged_node, objects)),
    ]
    details = {**shared, "candidate_variants": count, "grouping": origin}
    decision = engine.resolve(DecisionPoint(MERGE_KIND, path, details), candidates, objects, lambda: featurize(MERGE_KIND, objects, candidates, ctx))
    return Judged(decision.outcome == MERGED, decision.template, objects)


# ---------------------------------------------------------------------------
# 46.5 Recursion
# ---------------------------------------------------------------------------


@dataclass(eq=False)
class Recursion:
    """A recursion the walk is inferring: the levels of its steps were judged to be one subschema."""

    path: Path  # the object Path the recursion starts at
    steps: tuple[RelativeStep, ...]  # the steps that lead from an object of the subschema to the next
    union: View  # the objects of every level
    sites: tuple[tuple[Path, int], ...]  # the Path with its objects, then each step below it with the objects reached through it
    template: RecordTemplate
    references: list[Reference] = field(default_factory=list)  # filled by the walk

    def targets(self) -> dict[Path, Recursion]:
        """The Paths, while the body is inferred, at which the objects are the subschema again."""
        return {(*self.path, *step): self for step in self.steps}


def _names(objects: View) -> list[str]:
    """The property names of the objects, in code-point order."""
    keys = np.unique(objects.child_map().array("key")).tolist()
    return sorted(objects.store.keys[int(key)] for key in keys)


def step_objects(objects: View, step: RelativeStep) -> View:
    """The objects one step below the objects of a view."""
    below = objects.child_key(step[0].key)
    if len(step) > 1:
        below = below.of_type(JType.ARRAY).elements()
    return below.of_type(JType.OBJECT)


def recursion_steps(objects: View) -> list[RelativeStep]:
    """The candidate steps at an object Path: each property, or property's elements, whose objects share a name with the Path's."""
    keys = _names(objects)
    found: list[RelativeStep] = []
    for key in keys:
        for step in ((key_step(key),), (key_step(key), ELEM_STEP)):
            below = step_objects(objects, step)
            if len(below) and any(shared in keys for shared in _names(below)):
                found.append(step)
    return found


def levels(objects: View, steps: Sequence[RelativeStep]) -> list[View]:
    """The objects of a Path, the objects one of the steps below them, and so on while there are any."""
    found = [objects]
    while True:
        below = [held for held in (step_objects(found[-1], step) for step in steps) if len(held)]
        if not below:
            return found
        united = below[0]
        for held in below[1:]:
            united = united.union(held)
        found.append(united)


def find_recursion(objects: View, ctx: InferenceContext) -> Recursion | None:
    """The recursion that starts at the objects of a Path, if Merge-or-Split merges the levels of a step (8.4).

    The candidate steps are judged one after the other, each with the steps merged before it, so a tree through
    two properties ends as one subschema. ``None`` while ``structure.recursion`` is not in effect (8.8), when
    there is no candidate, and when every candidate is kept apart.
    """
    if not ctx.in_effect(RECURSION, KIND)[0]:  # type: ignore[misc]
        return None
    merged: list[RelativeStep] = []
    judged: Judged | None = None
    for step in recursion_steps(objects):
        tried = [*merged, step]
        outcome = judge_union(levels(objects, tried), RECURSION, objects.path, [objects.path, *((*objects.path, *one) for one in tried)], ctx)
        if outcome.merged:
            merged, judged = tried, outcome
    if judged is None:
        return None
    through = dict.fromkeys(merged, 0)
    for level in levels(objects, merged):
        for step in merged:
            through[step] += len(step_objects(level, step))
    sites = ((objects.path, len(objects)), *(((*objects.path, *step), through[step]) for step in merged))
    return Recursion(objects.path, tuple(merged), judged.union, sites, judged.template)


# ---------------------------------------------------------------------------
# 46.4 Cross-Path merges
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _ObjectSite:
    """An object subschema that may merge with another: a node at a Path, or the body of a definition merged before."""

    node: SchemaNode
    pointer: str
    view: View  # its objects
    sites: tuple[tuple[Path, int], ...]  # the Paths it describes: one, or those of the definition
    names: frozenset[str]
    name: str | None  # the name of the definition whose body it is

    @property
    def first(self) -> Path:
        return min(path for path, _ in self.sites)


def _is_object_schema(node: SchemaNode) -> bool:
    kind = node.kw.get("type")
    return (kind == "object" or kind == ["object"]) and isinstance(node.kw.get("properties"), dict) and bool(node.kw["properties"])


def _object_sites(model: SchemaModel, positions: Mapping[int, _Position]) -> list[_ObjectSite]:
    found = []
    for pointer, node in walk(model.root):
        held, position = model.sites.get(node.nid), positions.get(node.nid)
        if held is None or position is None or node.boolean is not None or not _is_object_schema(node):
            continue
        objects = held.view.of_type(JType.OBJECT)
        if len(objects) == 0:
            continue
        sites: tuple[tuple[Path, int], ...] = ((objects.path, len(objects)),)
        name = None
        if position.parent is model.root and position.keyword == "$defs":
            definition = model.definitions.get(str(position.item))
            if definition is None or definition.origin != SHARED_DEFS:
                continue  # the body of a recursive definition is merged with nothing
            sites, name = definition.sites, str(position.item)
        found.append(_ObjectSite(node, pointer, objects, sites, frozenset(node.kw["properties"]), name))
    return found


def _related(first: Path, second: Path) -> bool:
    """Whether the Paths are equal or one is a prefix of the other."""
    shorter = min(len(first), len(second))
    return first[:shorter] == second[:shorter]


def _pairs(sites: Sequence[_ObjectSite], split: Mapping[tuple[int, int], None]) -> list[tuple[_ObjectSite, _ObjectSite]]:
    """The pairs of sites that may merge, in descending overlap of their property names, then in Path order."""
    digests = [canonical_hash(site.node) for site in sites]
    order = sorted(range(len(sites)), key=lambda at: (sites[at].first, sites[at].pointer))
    ranked = []
    for place, one in enumerate(order):
        for other in order[place + 1 :]:
            a, b = sites[one], sites[other]
            shared = len(a.names & b.names)
            if not shared or digests[one] == digests[other] or (a.node.nid, b.node.nid) in split:
                continue
            if any(_related(first, second) for first, _ in a.sites for second, _ in b.sites):
                continue
            ranked.append(((-Fraction(shared, len(a.names | b.names)), a.first, b.first, a.pointer, b.pointer), a, b))
    ranked.sort(key=lambda entry: entry[0])
    return [(a, b) for _, a, b in ranked]


_TAG_KEYWORDS: Final = ("const", "enum", "not")


def _discriminator(model: SchemaModel, body: SchemaNode) -> tuple[str, str, ProvenanceRecord] | None:
    """The Discriminator a definition's body constrains as the branch of a Tagged_Union (10.4): its name, the
    keyword and the record; ``None`` for a body that is no such branch."""
    properties = body.kw.get("properties") if body.boolean is None else None
    for key in sorted(properties) if isinstance(properties, dict) else ():
        for keyword in _TAG_KEYWORDS:
            record = model.provenance.get(ConstraintId(properties[key].nid, keyword))
            if isinstance(record, ProvenanceRecord) and record.details.get("discriminator") == key:
                return key, keyword, record
    return None


def _constrain_again(body: SchemaNode, fresh: Built, union: View, tag: tuple[str, str, ProvenanceRecord]) -> dict[ConstraintId, ProvenanceRecord] | None:
    """Put the Discriminator's Constraint of a Tagged_Union branch on the same subschema inferred afresh.

    The fresh walk does not know that the subschema is a branch, so what tells it from the other branches would
    depend on the ordinary enum decision. A dedicated branch names the values its objects hold, now those of
    every site; the open fallback branch keeps its ``not``. Returns the records of the Constraint, or ``None``
    when the fresh subschema has no place for it (it is no Record with the property).
    """
    key, keyword, record = tag
    properties = fresh.node.kw.get("properties") if fresh.node.boolean is None else None
    child = properties.get(key) if isinstance(properties, dict) else None
    if child is None or child.boolean is not None or _is_reference(child) or key not in (fresh.node.kw.get("required") or ()):
        return None
    for stale in _TAG_KEYWORDS:
        if stale in child.kw:
            del child.kw[stale]
            fresh.records.pop(ConstraintId(child.nid, stale), None)
    old = body.kw["properties"][key]
    if keyword == "not":
        inner = old.kw["not"]
        child.kw["not"] = inner
        return {ConstraintId(child.nid, "not"): record, ConstraintId(inner.nid, "enum"): record}
    ids = np.unique(union.of_type(JType.OBJECT).child_key(key).array("value"))
    values = [union.store.values[value_id] for value_id in ids.tolist() if value_id >= 0]
    if not values:
        return None
    keyword = "const" if len(values) == 1 else "enum"
    child.kw[keyword] = values[0] if len(values) == 1 else values
    return {ConstraintId(child.nid, keyword): record}


def _merge(model: SchemaModel, pair: tuple[_ObjectSite, _ObjectSite], judged: Judged, positions: Mapping[int, _Position], ctx: InferenceContext) -> None:
    """Replace two sites by references to one definition, inferred by the walk from the union of their views.

    A site that is the branch of a Tagged_Union keeps what tells it from the other branches: the definition
    gets the Discriminator's Constraint again, over the values of both sites, where it has a place for it.
    """
    from jsinfer.structure.analyzer import StructureAnalyzer  # noqa: PLC0415 - the analyzer imports this module

    built = StructureAnalyzer().walk(judged.union, ctx)
    tags = [(site.node, tag) for site in pair if (tag := _discriminator(model, site.node)) is not None]
    tagged = (_constrain_again(tags[0][0], built, judged.union, tags[0][1]) or {}) if tags else {}
    definition = Definition(built.node, [], tuple(site for held in pair for site in held.sites), SHARED_DEFS, judged.template)
    model.provenance.update(built.records)
    model.sites.update(built.analyzed)
    for site in pair:
        if site.name is None:
            reference = Reference(SchemaNode(), site.first, len(site.view))
            positions[site.node.nid].put(reference.node)
            definition.references.append(reference)
            _discard(model, site.node, ctx.report)
    model.provenance.update(tagged)
    name = install(model, [*built.definitions, definition])[-1]
    for site in pair:
        if site.name is not None:
            # Every reference to a definition merged before now names the new one, and the old one is pruned.
            earlier = {id(reference.node): reference for reference in model.definitions[site.name].references}
            for target, node in _referring(model.root):
                if target == site.name and id(node) in earlier:
                    definition.references.append(earlier[id(node)])
                    _refer(model, name, definition, earlier[id(node)])
    prune(model, ctx.report)


def merge_sites(model: SchemaModel, ctx: InferenceContext) -> int:
    """Merge object subschemas across Paths where Merge-or-Split says so (8.3); returns how many merges were made.

    Nothing is done while ``structure.shared_defs`` is not in effect (8.7). At most ``shared_defs.max_merges``
    merges are made in one model; there is no cut-off on the overlap.
    """
    if not ctx.in_effect(SHARED_DEFS, KIND)[0]:  # type: ignore[misc]
        return 0
    limit = int(ctx.resources.read(resources.SHARED_DEFS_MAX_MERGES))
    split: dict[tuple[int, int], None] = {}
    made = 0
    while made < limit:
        positions = _positions(model.root)
        for a, b in _pairs(_object_sites(model, positions), split):
            judged = judge_union([a.view, b.view], SHARED_DEFS, a.first, [path for site in (a, b) for path, _ in site.sites], ctx)
            if judged.merged:
                _merge(model, (a, b), judged, positions, ctx)
                made += 1
                break
            split[(a.node.nid, b.node.nid)] = None
        else:
            break
    return made


# ---------------------------------------------------------------------------
# 46.3 Equivalence extraction
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _Compared:
    """One candidate of extraction with both description lengths."""

    digest: str
    sites: tuple[Site, ...]
    keywords: tuple[str, ...]
    inline: Score
    extracted: Score

    def details(self) -> dict[str, Any]:
        return {"hash": self.digest, "keywords": list(self.keywords), "site_paths": [render(site.path) for site in self.sites]}

    def candidate(self) -> dict[str, Any]:
        return {"hash": self.digest, "keywords": list(self.keywords)}


@dataclass(eq=False)
class Extraction:
    """What equivalence extraction did to a model, before the report says so (``record_extraction``)."""

    view: View  # the documents of the model
    kept: dict[str, _Compared] = field(default_factory=dict)  # the definitions made, by provisional name
    views: dict[str, list[View]] = field(default_factory=dict)  # the view of every site of each definition made
    rejected: list[_Compared] = field(default_factory=list)  # left inline: the model is not shorter
    inlined: list[_Compared] = field(default_factory=list)  # put back inline: one reference was left

    @property
    def made(self) -> int:
        return len(self.kept)


def _resolve(compared: _Compared, view: View, ctx: InferenceContext, extra: Mapping[str, Any] | None = None) -> RecordTemplate:
    candidates = [
        Candidate(None, (0,), None, INLINE, score=compared.inline),
        Candidate(SHARED_DEFS, (1,), None, EXTRACTED, score=compared.extracted),
    ]
    details = {**compared.details(), **(extra or {})}
    decision = ctx.engine.resolve(DecisionPoint(KIND, compared.sites[0].path, details), candidates, view)  # type: ignore[union-attr]
    assert (decision.outcome == EXTRACTED) == (compared.extracted.total < compared.inline.total)
    return decision.template


def _replaceable(sites: Sequence[Site], positions: Mapping[int, _Position], gone: Mapping[int, None], root: SchemaNode) -> list[Site]:
    """The sites still in the model, with at most one that is the body of a definition already."""
    kept, body = [], False
    for site in sites:
        position = positions.get(site.node.nid)
        if position is None or site.node.nid in gone:
            continue
        defined = position.parent is root and position.keyword == "$defs"
        if not (defined and body):
            kept.append(site)
        body = body or defined
    return kept


def _extract(model: SchemaModel, sites: Sequence[Site], positions: Mapping[int, _Position]) -> tuple[str, list[Reference], Callable[[], None]]:
    """Put the subschema of the sites under ``$defs`` once and a reference at every other site.

    Returns the name of the definition, the references made, and what takes it all back. The body is the node of
    a site that is a definition's body already, or else of the first site.
    """
    root = model.root
    defined = [site for site in sites if positions[site.node.nid].parent is root and positions[site.node.nid].keyword == "$defs"]
    had_defs = "$defs" in root.kw
    defs = root.kw.setdefault("$defs", {})
    if defined:
        body, name = defined[0], str(positions[defined[0].node.nid].item)
    else:
        body, number = sites[0], len(defs) + 1
        while f"{PROVISIONAL}{number}" in defs:
            number += 1
        name = f"{PROVISIONAL}{number}"
        defs[name] = body.node
    replaced = [site for site in sites if site is not body or not defined]
    references = [Reference(SchemaNode(kw={"$ref": definition_ref(name)}), site.path, site.count) for site in replaced]
    for site, reference in zip(replaced, references, strict=True):
        positions[site.node.nid].put(reference.node)

    def undo() -> None:
        for site in replaced:
            positions[site.node.nid].put(site.node)
        if not defined:
            del defs[name]
        if not had_defs:
            del root.kw["$defs"]

    return name, references, undo


def _inline_single(model: SchemaModel, extraction: Extraction) -> None:
    """Put back inline each definition made by the extraction that one ``$ref`` names.

    The sites of an extracted subschema may lie in copies of a larger one that is extracted afterwards, which
    leaves one copy and one reference. The model is strictly shorter with that subschema inline again.
    """
    while True:
        naming: dict[str, list[SchemaNode]] = {}
        for name, node in _referring(model.root):
            naming.setdefault(name, []).append(node)
        single = [name for name in sorted(extraction.kept) if len(naming.get(name, ())) == 1]
        if not single:
            return
        name, (node,) = single[0], naming[single[0]]
        defs = _definitions(model.root)
        _positions(model.root)[node.nid].put(defs.pop(name))
        model.provenance.pop(ConstraintId(node.nid, "$ref"), None)
        del model.definitions[name]
        if not defs:
            model.root.kw.pop("$defs", None)
        extraction.inlined.append(extraction.kept.pop(name))
        del extraction.views[name]


def extract(model: SchemaModel, view: View, ctx: InferenceContext) -> Extraction:
    """Extract structurally equivalent subschemas where that shortens the model (8.1, 8.2, 8.6).

    ``view`` holds the documents the model describes. A candidate is a subschema of two or more keywords at two
    or more distinct Paths. Its two description lengths are those of the whole model, with the definitions
    extracted so far, on the documents: the data bits are the same in both, a ``$ref`` costs ``UNI(D)`` and
    ``$defs`` costs ``LN0(D)`` and the definitions. The extracted form is taken only when it is strictly
    shorter. Each round indexes the model again, so that a subschema which holds an extracted one is a
    candidate in turn; a round that extracts nothing is the last, and so is round ``shared_defs.max_rounds``.
    A definition that one reference names in the end is inline again (``_inline_single``).

    The report entries of the replaced sites are forgotten here; the decisions are recorded by
    ``record_extraction``, once the definitions have their names. Nothing is done while
    ``structure.shared_defs`` is not in effect (8.7).
    """
    extraction = Extraction(view)
    if not ctx.in_effect(SHARED_DEFS, KIND)[0]:  # type: ignore[misc]
        return extraction
    scorer = ctx.scorer
    assert scorer is not None
    most, rounds = int(ctx.resources.read(resources.SHARED_DEFS_MAX_SITES)), int(ctx.resources.read(resources.SHARED_DEFS_MAX_ROUNDS))
    data: tuple[float, float, int] | None = None
    for _ in range(rounds):
        positions = _positions(model.root)
        gone: dict[int, None] = {}
        extraction.rejected, extracted = [], False
        for digest, indexed in site_index(model, most=most).items():
            sites = _replaceable(indexed, positions, gone, model.root)
            if len(dict.fromkeys(site.path for site in sites)) < 2:  # noqa: PLR2004
                continue
            if data is None:
                data = scorer.data_bits(model.root, view, root=model.root)
            inline = Score(scorer.model_bits(model.root), data[0], data[1], data[2], len(view))
            keywords = tuple(sorted(_keywords(sites[0].node)))
            name, references, undo = _extract(model, sites, positions)
            compared = _Compared(digest, tuple(sites), keywords, inline, Score(scorer.model_bits(model.root), data[0], data[1], data[2], len(view)))
            if not compared.extracted.total < compared.inline.total:
                undo()
                extraction.rejected.append(compared)
                continue
            definition = model.definitions.get(name)
            if definition is None:
                # Its record template is the decision's, which `record_extraction` resolves.
                definition = model.definitions[name] = Definition(sites[0].node, [], ((sites[0].path, sites[0].count),), SHARED_DEFS, None)  # type: ignore[arg-type]
                extraction.kept[name] = compared
                extraction.views[name] = [sites[0].view]
            for reference in references:
                definition.references.append(reference)
                if name not in extraction.kept:
                    _refer(model, name, definition, reference)  # a definition a merge or a recursion made: its decision stands
            body = _definitions(model.root)[name]
            for site in sites:
                if site.node is not body:
                    gone.update(dict.fromkeys(_discard(model, site.node, ctx.report)))
                    if (site.path, site.count) not in definition.sites:
                        definition.sites = (*definition.sites, (site.path, site.count))
                    if name in extraction.views:
                        extraction.views[name].append(site.view)
            extracted = True
        if not extracted:
            break
    _inline_single(model, extraction)
    return extraction


_BRANCHES: Final = ("anyOf", "oneOf", "allOf")
"""The keywords whose subschemas have no position of their own: the branches of two inferences need not be in one order."""


def _is_reference(node: SchemaNode) -> bool:
    return node.boolean is None and definition_name(node.kw.get("$ref")) is not None


def _kept_references(body: SchemaNode, fresh: SchemaNode) -> list[tuple[_Position, SchemaNode, SchemaNode]] | None:
    """Where the references of a definition's body stand in the same subschema inferred afresh.

    Each is given as the position in the fresh tree, the body's ``$ref`` node, and the fresh subschema that
    stands there. ``None`` when a reference of the body has no place in the fresh tree: it stands under a
    subschema the fresh tree lacks, or in a branch of an ``anyOf``.
    """
    found: list[tuple[_Position, SchemaNode, SchemaNode]] = []
    waiting = [(body, fresh)]
    while waiting:
        old, new = waiting.pop()
        if _is_reference(old):
            return None  # the body is itself a reference: there is nothing to infer in its place
        below = dict(new.children()) if new.boolean is None else {}
        for tokens, child in old.children():
            if tokens[0] == "$defs":
                continue
            if tokens not in below or tokens[0] in _BRANCHES:
                if any(_is_reference(inner) for _, inner in walk(child)):
                    return None
            elif _is_reference(child):
                item: str | int | None = None
                if len(tokens) > 1:
                    item = int(tokens[1]) if isinstance(new.kw[tokens[0]], list) else tokens[1]
                found.append((_Position(new, tokens[0], item), child, below[tokens]))
            else:
                waiting.append((child, below[tokens]))
    return found


def reinfer(model: SchemaModel, name: str, views: Sequence[View], ctx: InferenceContext) -> bool:
    """Infer an extracted definition once more, from the union of its sites' views; returns whether its body was replaced.

    The subschema inferred from the union becomes the body, so its Constraints, their Provenance_Records and
    the report entries at its Path, which is the Path of its first site, all speak of the Observations of every
    referencing Path. The references the body held to other definitions are put back where they stood, and
    what the fresh analysis recorded for the subschemas in their places is forgotten. What the first site
    recorded alone is forgotten with the old body.

    The body is left as the first site inferred it, with its records and entries, in three cases: the union is
    found to be a recursion, which no site alone was; a reference of the body has no place in the fresh
    subschema; or the body is the branch of a Tagged_Union and the fresh subschema has no place for the
    Discriminator's Constraint. Where it has, the Constraint is put on it again (``_constrain_again``).
    """
    from jsinfer.structure.analyzer import StructureAnalyzer  # noqa: PLC0415 - the analyzer imports this module

    defs = _definitions(model.root)
    body = defs[name]
    union = views[0]
    for view in views[1:]:
        union = union.union(view)
    report = ctx.report
    first = report.mark()
    built = StructureAnalyzer().walk(union, ctx)
    kept = None if built.definitions else _kept_references(body, built.node)
    tag = _discriminator(model, body)
    tagged = _constrain_again(body, built, union, tag) if kept is not None and tag is not None else {}
    if kept is None or tagged is None:
        report.forget_between(first, report.mark())
        return False
    # The old body leaves the model, short of its references.
    moved = {reference.nid: None for _, reference, _ in kept}
    earlier = model.sites.get(body.nid)
    if earlier is not None and earlier.entries is not None:
        report.forget_between(*earlier.entries)  # what the first site recorded alone
    for _, old in walk(body):
        if old.nid not in moved:
            model.sites.pop(old.nid, None)
            for constraint in constraints_of(old):
                model.provenance.pop(constraint, None)
    # The fresh one takes its place, with the references where they stood.
    for position, reference, replaced in kept:
        for _, gone in walk(replaced):
            held = built.analyzed.get(gone.nid)
            if held is not None and held.entries is not None:
                report.forget_between(*held.entries)
        position.put(reference)
    live = {node.nid: None for _, node in walk(built.node)}
    model.provenance.update({constraint: record for constraint, record in built.records.items() if constraint.nid in live and constraint.nid not in moved})
    model.provenance.update(tagged)
    model.sites.update({nid: held for nid, held in built.analyzed.items() if nid in live})
    defs[name] = model.definitions[name].body = built.node
    return True


def record_extraction(model: SchemaModel, extraction: Extraction, ctx: InferenceContext, renamed: Mapping[str, str] | None = None) -> None:
    """Resolve the ``shared_definition`` Decision_Point of every candidate the extraction compared, and record it.

    An extracted candidate's entry names its definition and lists its sites as the JSON Pointers of the
    ``$ref``s in the model as it is now, and as rendered Paths; each ``$ref`` gets the decision as its record,
    with the instances of its own site as Support. A candidate left inline, or put back inline, gets its entry
    and a ``rejected`` entry with its Paths and both lengths (8.6). ``renamed`` maps the provisional names of the
    definitions to the names they have now.
    """
    pointers: dict[int, str] = {node.nid: pointer for pointer, node in walk(model.root)}
    naming: dict[str, list[SchemaNode]] = {}
    for name, node in _referring(model.root):
        naming.setdefault(name, []).append(node)
    for provisional in sorted(extraction.kept):
        compared = extraction.kept[provisional]
        name = (renamed or {}).get(provisional, provisional)
        definition = model.definitions[name]
        live = {node.nid: None for node in naming.get(name, ())}
        definition.references = [reference for reference in definition.references if reference.node.nid in live]
        sites = sorted(pointers[reference.node.nid] for reference in definition.references)
        definition.template = _resolve(compared, extraction.view, ctx, {"definition": name, "sites": sites})
        for reference in definition.references:
            _refer(model, name, definition, reference)
    for compared, reason in (*((held, NOT_SHORTER) for held in extraction.rejected), *((held, ONE_REFERENCE) for held in extraction.inlined)):
        lengths = {"inline_bits": compared.inline.total, "extracted_bits": compared.extracted.total}
        if reason == NOT_SHORTER:
            _resolve(compared, extraction.view, ctx)
        ctx.report.rejected(KIND, compared.sites[0].path, compared.candidate(), reason, details={**compared.details(), **lengths})


def extract_equivalent(model: SchemaModel, view: View, ctx: InferenceContext) -> int:
    """``extract`` and ``record_extraction`` in one step, under the provisional names; returns how many definitions were made."""
    extraction = extract(model, view, ctx)
    record_extraction(model, extraction, ctx)
    return extraction.made


# ---------------------------------------------------------------------------
# 46.6 The pass
# ---------------------------------------------------------------------------


class SharedDefinitionPass:
    """The Shared_Definition pass of a run: after the walk of a segment, before the soundness check. It holds no state."""

    def run(self, model: SchemaModel, views: Mapping[int, Analyzed], ctx: InferenceContext) -> SchemaModel:
        """Cross-Path merges, then equivalence extraction, then the names (8.1 to 8.7).

        ``views`` is what the walk analyzed each node from. The recursive definitions the walk made are in the
        model already, under provisional names. Each extracted definition is inferred once more from the union
        of its sites' views, and the decisions of the extraction are recorded last, when the ``$ref``s have their
        final pointers. While neither Technique is in effect the model comes back as it was.
        """
        if views is not model.sites:
            model.sites = dict(views)
        merge_sites(model, ctx)
        whole = model.sites.get(model.root.nid)
        extraction = extract(model, whole.view, ctx) if whole is not None else None
        renamed = name_definitions(model, ctx.report)
        if extraction is not None:
            for provisional in sorted(extraction.kept):
                reinfer(model, renamed[provisional], extraction.views[provisional], ctx)
            record_extraction(model, extraction, ctx, renamed)
        return model
