"""Key_Constraints, Reference_Constraints and Functional_Dependencies (Requirement 12).

The pass runs once per covering schema, after structure inference and the
Shared_Definition pass and before the soundness check.

1. ``index_paths`` walks the Schema_Model together with the Observations and
   gives every logical Path its view, the schema nodes that are its
   subschema (what the keyword above holds for it), and for every node the
   Paths it is evaluated at.
2. ``key_candidates``, ``reference_candidates`` and ``fd_candidates`` find
   the candidates on the interned value ids of the ObservationStore, which
   are JSON Schema instance equality: ``1`` equals ``1.0``, values of
   different JSON types are distinct, ``null`` is a value, and an absent
   field contributes none.
3. Each candidate has a Confidence, one minus the probability that its
   pattern arises by chance, which depends on its Observation count n and
   its distinct count d only (``key_confidence``, ``reference_confidence``,
   ``fd_confidence``). A candidate whose Confidence reaches the
   Learned_Threshold of its kind is selected at a Decision_Point of the
   kind; the entry of every other one records its Confidence and the
   threshold. Keys are decided first: a reference leads to a selected key.
4. ``keys_refs_fds`` writes the selected candidates: ``x-key`` on the
   subschema of the key Path, ``uniqueItems`` on a List of scalars whose
   element Path holds a key, ``x-references`` on the subschema of the
   referencing Path, and ``x-functional-dependency`` on the subschema of
   the enclosing object.

A Path is mined only when it has a subschema of its own: every node that is
its subschema is evaluated at no other Path. A Path inside a
Shared_Definition used at two sites, or inside a recursive one, shares its
subschema with other Paths, and an annotation there would speak of them
too. A Path whose subschema is a ``$ref`` to such a definition has the
schema object that holds the ``$ref`` for its own, and the annotation is
written beside the ``$ref``.

With ``rules.keys`` not in effect there is no key, and so no ``x-key``, no
``uniqueItems`` and no ``x-references``. With ``rules.fd_ind`` not in effect
at a kind there is no candidate of that kind. Nothing is mined then.
"""

from __future__ import annotations

import dataclasses
import math
from collections.abc import Callable, Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final
from urllib.parse import unquote

import numpy as np

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM, ELEM_STEP, KEY, MAPVAL_STEP, Path, key_step, render
from jsinfer.core.provenance import Cutoff, ProvenanceRecord, SampleInfo, Support
from jsinfer.core.sampling import sample_indices
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, split_pointer
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KEYS: Final = "rules.keys"
FD_IND: Final = "rules.fd_ind"
KEY_KIND: Final = "key"
REFERENCE_KIND: Final = "reference"
FD_KIND: Final = "fd"
KEYS_MIN_CONFIDENCE: Final = "keys.min_confidence"
IND_MIN_CONFIDENCE: Final = "ind.min_confidence"
FD_MIN_CONFIDENCE: Final = "fd.min_confidence"
SAMPLE_FD: Final = "sample.fd"

COLLECTION: Final = "collection"
ARRAY: Final = "array"
REFERENCE: Final = "reference"
DEPENDENCY: Final = "dependency"
NONE: Final = "none"  # the constant of the three kinds' Fallback_Behavior

X_KEY: Final = "x-key"
X_REFERENCES: Final = "x-references"
X_FD: Final = "x-functional-dependency"
UNIQUE: Final = "uniqueItems"

REFUTED: Final = "found on the sample and refuted on all Observations"

_CONTAINERS: Final = (int(JType.ARRAY), int(JType.OBJECT))


# ---------------------------------------------------------------------------
# The Paths of a Schema_Model
# ---------------------------------------------------------------------------


@dataclass(eq=False)
class PathIndex:
    """The logical Paths a Schema_Model has values at."""

    views: dict[Path, View] = field(default_factory=dict)  # the non-flagged values at each Path
    sites: dict[Path, list[SchemaNode]] = field(default_factory=dict)  # the subschemas of the Path: what the keyword above it holds
    nodes: dict[Path, list[SchemaNode]] = field(default_factory=dict)  # every node evaluated at the Path, the branches and definitions too
    reached: dict[int, set[Path]] = field(default_factory=dict)  # by node id: the Paths the node is evaluated at

    def own(self, path: Path) -> bool:
        """Whether the Path has a subschema of its own: schema objects that stand at no other Path."""
        sites = self.sites.get(path, ())
        return bool(sites) and all(node.boolean is None and self.reached[node.nid] == {path} for node in sites)

    def scalar(self, path: Path) -> bool:
        return is_scalar(self.views[path])

    def scalars(self, own: bool = True) -> dict[Path, View]:
        """The scalar Paths with their views, in Path order; with ``own``, those with a subschema of their own."""
        return {path: self.views[path] for path in sorted(self.views) if self.scalar(path) and (not own or self.own(path))}


def is_scalar(view: View) -> bool:
    """Whether a Path holds a value and no array or object."""
    return len(view) > 0 and not np.isin(view.array("jtype"), _CONTAINERS).any()


def _definition(node: SchemaNode) -> str | None:
    """The name of the root ``$defs`` entry a node refers to, if it refers to one."""
    held = node.kw.get("$ref")
    if not isinstance(held, str) or not held.startswith("#/$defs/"):
        return None
    tokens = split_pointer(unquote(held[1:]))
    return tokens[1] if len(tokens) == 2 else None  # noqa: PLR2004


def index_paths(model: SchemaModel, root: View) -> PathIndex:
    """Walk the model with the Observations: a ``$ref`` continues in its ``$defs`` entry, a branch sees what its holder sees.

    A Path is left when no value reaches it, so a recursive definition is followed as deep as the documents go.
    A node is walked once at a Path for the same rows: the branches of a recursive definition that all hold the
    recursive field reach it with the same rows, and walking it for each of them again took time exponential in
    the depth and added nothing.
    """
    index = PathIndex()
    walked: set[tuple[int, Path, bool, str]] = set()
    held = model.root.kw.get("$defs") if model.root.boolean is None else None
    definitions: Mapping[str, SchemaNode] = held if isinstance(held, dict) else {}

    def visit(node: SchemaNode, view: View, path: Path, site: bool) -> None:
        if len(view) == 0:
            return
        here = (node.nid, path, site, view.digest())
        if here in walked:
            return
        walked.add(here)
        if site:
            before = index.views.get(path)
            index.views[path] = view if before is None else before.union(view)
            if all(node is not other for other in index.sites.setdefault(path, [])):
                index.sites[path].append(node)
        if all(node is not other for other in index.nodes.setdefault(path, [])):
            index.nodes[path].append(node)
        index.reached.setdefault(node.nid, set()).add(path)
        if node.boolean is not None:
            return
        kw = node.kw
        name = _definition(node)
        if name is not None and name in definitions:
            visit(definitions[name], view, path, False)
        for keyword in ("allOf", "anyOf", "oneOf"):
            for branch in kw.get(keyword, ()):
                visit(branch, view, path, False)
        properties = kw.get("properties") or {}
        others = [below for below in (*(kw.get("patternProperties") or {}).values(), kw.get("additionalProperties")) if below is not None and below.boolean is not False]
        if properties or others:
            objects = view.of_type(JType.OBJECT)
            known = {key: objects.store._key_ids[key] for key in properties if key in objects.store._key_ids}  # noqa: SLF001
            for key in sorted(known):
                visit(properties[key], objects.child_key(key), (*path, key_step(key)), True)
            if others and len(objects):
                members = objects.child_map()
                if known:
                    members = members.subset(~np.isin(members.array("key"), list(known.values())))
                for below in others:
                    visit(below, members, (*path, MAPVAL_STEP), True)
        prefix = kw.get("prefixItems") or []
        items = kw.get("items")
        if prefix or items is not None:
            arrays = view.of_type(JType.ARRAY)
            for position, below in enumerate(prefix):
                visit(below, arrays.elements(position), (*path, ELEM_STEP), True)
            if items is not None and items.boolean is not False:
                elements = arrays.elements()
                if prefix:
                    elements = elements.subset(elements.array("pos") >= len(prefix))
                visit(items, elements, (*path, ELEM_STEP), True)

    visit(model.root, root, (), True)
    return index


def view_at(root: View, path: Path) -> View | None:
    """The values at a Path of a collection, read off the Path alone; ``None`` when a key of it is in no document."""
    view = root
    for step in path:
        if step.kind == KEY:
            if step.key not in view.store._key_ids:  # noqa: SLF001
                return None
            view = view.of_type(JType.OBJECT).child_key(step.key)
        elif step.kind == ELEM:
            view = view.of_type(JType.ARRAY).elements()
        else:
            view = view.of_type(JType.OBJECT).child_map()
    return view


# ---------------------------------------------------------------------------
# Rows and their ancestors
# ---------------------------------------------------------------------------


def _ancestors(view: View, levels: int) -> np.ndarray:
    """For each row, a number of the value ``levels`` steps above it: equal for two rows exactly when they have the same one."""
    found = []
    offsets: dict[Path, int] = {}
    for part in view.parts:
        rows, column = part.rows, part.column
        for _ in range(levels):
            rows, column = view.store.column(column).parent[rows].astype(np.int64), column[:-1]
        if column not in offsets:
            offsets[column] = sum(len(view.store.column(other)) for other in offsets)
        found.append(rows.astype(np.int64) + offsets[column])
    return np.concatenate(found) if found else np.empty(0, dtype=np.int64)


def _array_levels(path: Path) -> int | None:
    """How many steps above a value of the Path its nearest enclosing array is; ``None`` outside every array."""
    for at in range(len(path) - 1, -1, -1):
        if path[at].kind == ELEM:
            return len(path) - at
    return None


def _pairs(first: np.ndarray, second: np.ndarray) -> int:
    """The number of distinct pairs of two aligned arrays of non-negative numbers."""
    if len(first) == 0:
        return 0
    return len(np.unique(np.stack([first.astype(np.int64), second.astype(np.int64)]), axis=1).T)


def distinct_within_arrays(view: View, path: Path) -> bool:
    """Whether no nearest enclosing array holds a value of the Path twice."""
    levels = _array_levels(path)
    if levels is None:
        raise ValueError(f"{render(path)} is inside no array")
    return _pairs(_ancestors(view, levels), view.array("value")) == len(view)


# ---------------------------------------------------------------------------
# Candidates (12.1 to 12.4)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class KeyCandidate:
    """A Path whose values are distinct across the collection, or within every nearest enclosing array."""

    path: Path
    scope: str  # COLLECTION or ARRAY
    n: int  # the non-flagged values at the Path
    distinct: int

    @property
    def confidence(self) -> float:
        return key_confidence(self.n)


@dataclass(frozen=True)
class ReferenceCandidate:
    """A Path whose values are all among those of a Path that holds a selected Key_Constraint."""

    path: Path
    target: Path
    n: int  # the non-flagged values at the referencing Path
    distinct: int

    @property
    def confidence(self) -> float:
        return reference_confidence(self.distinct)


@dataclass(frozen=True)
class FdCandidate:
    """Two Paths of one object of which the first determines the second."""

    object: Path  # the enclosing object: the longest common prefix of the two
    determinant: Path
    dependent: Path
    n: int  # the non-flagged objects that hold both
    distinct: int  # the distinct values of the determinant among them
    sample: SampleInfo | None = None  # when it was found on a sample of the objects, and then checked on all

    @property
    def confidence(self) -> float:
        return fd_confidence(self.n, self.distinct)


def key_candidates(views: Mapping[Path, View]) -> list[KeyCandidate]:
    """The Key_Constraint candidates of the scalar Paths among ``views``, in Path order (12.1, 12.2)."""
    found = []
    for path in sorted(views):
        view = views[path]
        if not is_scalar(view):
            continue
        n, distinct = len(view), len(np.unique(view.array("value")))
        if n >= 2 and distinct == n:  # noqa: PLR2004
            found.append(KeyCandidate(path, COLLECTION, n, distinct))
            continue
        levels = _array_levels(path)
        if levels is None or distinct == n:
            continue
        arrays = _ancestors(view, levels)
        if np.unique(arrays, return_counts=True)[1].max() >= 2 and _pairs(arrays, view.array("value")) == n:  # noqa: PLR2004
            found.append(KeyCandidate(path, ARRAY, n, distinct))
    return found


def reference_candidates(views: Mapping[Path, View], keys: Iterable[Path]) -> list[ReferenceCandidate]:
    """The Reference_Constraint candidates from the scalar Paths among ``views`` to the selected key Paths, in Path order (12.3)."""
    values = {path: np.unique(views[path].array("value")) for path in sorted(views) if is_scalar(views[path])}
    targets = sorted({path for path in keys if path in values})
    found = []
    for path, held in values.items():
        for target in targets:
            if target != path and np.isin(held, values[target], assume_unique=True).all():
                found.append(ReferenceCandidate(path, target, len(views[path]), len(held)))
    return found


class _Table:
    """The objects of a Path, and for a scalar Path below it through keys alone the value each object holds there."""

    def __init__(self, objects: View) -> None:
        self.n = len(objects)
        self._path = objects.path
        self._ids = _ancestors(objects, 0)
        self._order = np.argsort(self._ids, kind="stable")
        self._sorted = self._ids[self._order]

    def column(self, view: View, path: Path) -> np.ndarray:
        """Per object the value id at ``path``, -1 where the object holds none."""
        held = np.full(self.n, -1, dtype=np.int64)
        if self.n == 0 or len(view) == 0:
            return held
        above = _ancestors(view, len(path) - len(self._path))
        at = np.minimum(np.searchsorted(self._sorted, above), self.n - 1)
        inside = self._sorted[at] == above
        held[self._order[at[inside]]] = view.array("value")[inside]
        return held


def _determines(first: np.ndarray, second: np.ndarray) -> tuple[bool, int, int]:
    """Whether each value of ``first`` goes with one value of ``second`` where both are there; the objects and the distinct values of ``first``."""
    both = (first >= 0) & (second >= 0)
    a, b = first[both], second[both]
    distinct = len(np.unique(a))
    return _pairs(a, b) == distinct, len(a), distinct


def fd_fields(scalars: Iterable[Path]) -> dict[Path, list[Path]]:
    """By object Path: the scalar Paths below it through object-key steps only, in Path order."""
    fields: dict[Path, list[Path]] = {}
    for path in sorted(scalars):
        at = len(path)
        while at > 0 and path[at - 1].kind == KEY:
            at -= 1
            fields.setdefault(path[:at], []).append(path)
    return fields


def fd_candidates(
    views: Mapping[Path, View], scalars: Iterable[Path], objects: Collection[Path] | None = None,
    sample_size: int | None = None, rng: Callable[[Path], np.random.Generator] | None = None,
) -> tuple[list[FdCandidate], list[FdCandidate]]:  # fmt: skip
    """The Functional_Dependency candidates, in Path order, and those a sample gave that all the objects refute (12.4, 29.8).

    ``views`` holds the view of every Path, ``scalars`` names the scalar ones, and ``objects`` the object Paths
    that may enclose a pair (default: any). A pair belongs to its nearest enclosing object, the longest common
    prefix of the two Paths. With more objects at that Path than ``sample_size``, the pairs are searched on a
    sample drawn from ``rng(path)`` and each one found is checked on all the objects.
    """
    found: list[FdCandidate] = []
    refuted: list[FdCandidate] = []
    for place, fields in sorted(fd_fields(scalars).items()):
        if len(fields) < 2 or (objects is not None and place not in objects) or place not in views:  # noqa: PLR2004
            continue
        table = _Table(views[place].of_type(JType.OBJECT))
        columns = {path: table.column(views[path], path) for path in fields}
        chosen, info = None, None
        if sample_size is not None and table.n > sample_size:
            assert rng is not None
            chosen, info = sample_indices(table.n, sample_size, rng(place))
        for a in fields:
            for b in fields:
                if a == b or a[len(place)] == b[len(place)]:
                    continue  # the same Path, or two Paths of an object further down
                first, second = columns[a], columns[b]
                if chosen is not None:
                    holds, n, distinct = _determines(first[chosen], second[chosen])
                    if not holds or distinct == n:
                        continue
                holds, n, distinct = _determines(first, second)
                candidate = FdCandidate(place, a, b, n, distinct, info)
                if holds and distinct < n:
                    found.append(candidate)
                elif chosen is not None:
                    refuted.append(candidate)
    return found, refuted


# ---------------------------------------------------------------------------
# Confidence (12.5)
# ---------------------------------------------------------------------------


def key_confidence(n: int) -> float:
    """One minus the probability ``n!/nⁿ`` that n values drawn from n are all distinct."""
    if n < 1:
        return 0.0
    return min(1.0, max(0.0, 1.0 - math.exp(math.lgamma(n + 1) - n * math.log(n))))


def reference_confidence(distinct: int) -> float:
    """One minus ``2^-d``, for the d distinct values at the referencing Path."""
    return 1.0 - 2.0 ** -max(0, distinct)


def fd_confidence(n: int, distinct: int) -> float:
    """One minus ``2^-(n-d)``: every object past the first of its determinant value could have broken the dependency."""
    return 1.0 - 2.0 ** -max(0, n - distinct)


# ---------------------------------------------------------------------------
# What holds on other documents (the validation objective of the three Learned_Thresholds)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Mined:
    """The candidates of a collection, every key candidate taken as selected."""

    keys: tuple[KeyCandidate, ...]
    references: tuple[ReferenceCandidate, ...]
    dependencies: tuple[FdCandidate, ...]


def mine_documents(documents: Sequence[Any], chunk_size: int = 2_000) -> Mined:
    """The candidates of documents read Path by Path through their Naive_Merge schema, without a sample."""
    from jsinfer.pipeline.naive_merge import naive_merge  # noqa: PLC0415

    root = root_view(build_store(documents, chunk_size), FlagSet())
    index = index_paths(naive_merge(documents, chunk_size), root)
    scalars = index.scalars(own=False)
    keys = key_candidates(scalars)
    return Mined(tuple(keys), tuple(reference_candidates(scalars, [key.path for key in keys])), tuple(fd_candidates(index.views, scalars)[0]))


def holds(candidate: KeyCandidate | ReferenceCandidate | FdCandidate, root: View, whole: View | None = None) -> bool | None:
    """Whether the pattern of a candidate is not broken by the documents of ``root``, or ``None`` when they cannot test it.

    The documents cannot test a key or a reference of which they hold no value, nor a Functional_Dependency
    when no object of theirs holds the determinant and the dependent together. Such a candidate is not broken,
    and it is not confirmed either: counted as holding, the untested ones outnumbered the others among the
    references (five in six on real schemas) and the fitted cut-off accepted every candidate.

    The values of a reference are looked for among the values of its target in ``whole``, a view of the same
    store that holds ``root``'s documents and more (the collection ``root`` is a part of), and in ``root`` when
    none is given: the referenced document may be any document of the collection.
    """
    if isinstance(candidate, FdCandidate):
        place, a, b = view_at(root, candidate.object), view_at(root, candidate.determinant), view_at(root, candidate.dependent)
        if place is None or a is None or b is None:
            return None
        table = _Table(place.of_type(JType.OBJECT))
        first, second = table.column(a, candidate.determinant), table.column(b, candidate.dependent)
        if not ((first >= 0) & (second >= 0)).any():
            return None
        return _determines(first, second)[0]
    view = view_at(root, candidate.path)
    if view is None or len(view) == 0:
        return None
    if isinstance(candidate, ReferenceCandidate):
        target = view_at(root if whole is None else whole, candidate.target)
        return target is not None and bool(np.isin(view.array("value"), target.array("value")).all())
    if candidate.scope == COLLECTION:
        return len(np.unique(view.array("value"))) == len(view)
    return distinct_within_arrays(view, candidate.path)


# ---------------------------------------------------------------------------
# Selection (12.6) and emission (12.7, 12.8)
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Annotation:
    """One keyword the pass wrote, on every node that is the subschema of its Path."""

    keyword: str
    path: Path
    value: Any
    nodes: tuple[int, ...]  # node ids


def _resolve(
    kind: str, technique: str, threshold: str, path: Path, outcome: str, confidence: float, details: dict[str, Any], view: View, ctx: InferenceContext
) -> Decision | None:
    """Resolve one candidate's Decision_Point; the decision when its Confidence reaches the Learned_Threshold, else ``None``."""
    assert ctx.engine is not None
    least = float(ctx.thresholds.read(threshold))
    details = {**details, "confidence": confidence, "threshold": {"name": threshold, "value": least}}
    offered = [Candidate(technique, (0,), None, outcome, cutoff=Cutoff(threshold, value=least))] if confidence >= least else []
    decision = ctx.engine.resolve(DecisionPoint(kind, path, details), offered, view)
    return decision if decision.selected is not None else None


def _record(decision: Decision, n: int, confidence: float, details: Mapping[str, Any], sample: SampleInfo | None = None) -> ProvenanceRecord:
    return dataclasses.replace(decision.template.record(Support(n, n), sample=sample, details=details), confidence=confidence)


def _lists(index: PathIndex, elements: Path) -> list[SchemaNode] | None:
    """The List nodes whose element Path is ``elements``, when every array of the Path above is of one of them."""
    above = elements[:-1]
    holders = [node for node in index.nodes.get(above, ()) if node.boolean is None and ("items" in node.kw or "prefixItems" in node.kw)]
    sites = index.sites.get(elements, ())
    for node in holders:
        items = node.kw.get("items")
        if "prefixItems" in node.kw or UNIQUE in node.kw or items is None or all(items is not site for site in sites) or index.reached[node.nid] != {above}:
            return None
    return holders or None


def keys_refs_fds(model: SchemaModel, root: View, ctx: InferenceContext) -> list[Annotation]:
    """Mine, select and write the keys, references and dependencies of one covering schema; what was written, in order."""
    assert ctx.in_effect is not None
    keys_on = ctx.in_effect(KEYS, KEY_KIND)[0]
    references_on = keys_on and ctx.in_effect(FD_IND, REFERENCE_KIND)[0]
    dependencies_on = ctx.in_effect(FD_IND, FD_KIND)[0]
    if not keys_on and not dependencies_on:
        return []
    index = index_paths(model, root)
    scalars = index.scalars()
    written: list[Annotation] = []

    def write(keyword: str, path: Path, value: Any, nodes: Sequence[SchemaNode], record: ProvenanceRecord) -> None:
        for node in nodes:
            node.kw[keyword] = value
            model.provenance[ConstraintId(node.nid, keyword)] = record
        written.append(Annotation(keyword, path, value, tuple(node.nid for node in nodes)))

    # Keys first: a reference leads to a selected key.
    selected: dict[Path, KeyCandidate] = {}
    if keys_on:
        for key in key_candidates(scalars):
            facts = {"scope": key.scope, "path": render(key.path), "observations": key.n, "distinct": key.distinct}
            decision = _resolve(KEY_KIND, KEYS, KEYS_MIN_CONFIDENCE, key.path, key.scope, key.confidence, facts, scalars[key.path], ctx)
            if decision is None:
                continue
            selected[key.path] = key
            write(X_KEY, key.path, key.scope, index.sites[key.path], _record(decision, key.n, key.confidence, facts))
            lists = _lists(index, key.path) if key.path and key.path[-1] == ELEM_STEP else None
            if lists:
                arrays = len(index.views[key.path[:-1]].of_type(JType.ARRAY))
                write(UNIQUE, key.path[:-1], True, lists, _record(decision, arrays, key.confidence, {"key": key.scope, "elements": render(key.path)}))

    if references_on and selected:
        by_path: dict[Path, list[tuple[ReferenceCandidate, Decision]]] = {}
        for reference in reference_candidates(scalars, selected):
            facts = {"path": render(reference.path), "references": render(reference.target), "observations": reference.n, "distinct": reference.distinct}
            decision = _resolve(
                REFERENCE_KIND, FD_IND, IND_MIN_CONFIDENCE, reference.path, render(reference.target), reference.confidence, facts, scalars[reference.path], ctx
            )
            if decision is not None:
                by_path.setdefault(reference.path, []).append((reference, decision))
        for path in sorted(by_path):
            # One Path is named: the key with the fewest values that holds them all, then the first in Path order.
            reference, decision = min(by_path[path], key=lambda held: (selected[held[0].target].distinct, held[0].target))
            others = [render(other.target) for other, _ in by_path[path] if other is not reference]
            facts = {"path": render(path), "references": render(reference.target), "observations": reference.n, "distinct": reference.distinct}
            if others:
                facts["also"] = others
            write(X_REFERENCES, path, render(reference.target), index.sites[path], _record(decision, reference.n, reference.confidence, facts))

    if dependencies_on:
        places = {path for path in index.views if index.own(path)}
        limit = int(ctx.resources.read(SAMPLE_FD))
        found, refuted = fd_candidates(index.views, index.scalars(own=False), places, limit, lambda path: ctx.rng(FD_IND, render(path)))
        for candidate in refuted:
            assert candidate.sample is not None
            what = {"object": render(candidate.object), "determinant": render(candidate.determinant), "dependent": render(candidate.dependent)}
            ctx.report.rejected(FD_KIND, candidate.object, what, REFUTED, details={"sampled": candidate.sample.sampled, "total": candidate.sample.total})
        by_object: dict[Path, list[tuple[FdCandidate, Decision]]] = {}
        for candidate in found:
            facts = {
                "object": render(candidate.object), "determinant": render(candidate.determinant), "dependent": render(candidate.dependent),
                "observations": candidate.n, "distinct": candidate.distinct,
            }  # fmt: skip
            if candidate.sample is not None:
                facts["sample"] = {"sampled": candidate.sample.sampled, "total": candidate.sample.total}
            outcome = f"{render(candidate.determinant)} -> {render(candidate.dependent)}"
            decision = _resolve(FD_KIND, FD_IND, FD_MIN_CONFIDENCE, candidate.object, outcome, candidate.confidence, facts, index.views[candidate.object], ctx)
            if decision is not None:
                by_object.setdefault(candidate.object, []).append((candidate, decision))
        for place in sorted(by_object):
            held = sorted(by_object[place], key=lambda pair: (pair[0].determinant, pair[0].dependent))
            value = [{"determinant": render(candidate.determinant), "dependent": render(candidate.dependent)} for candidate, _ in held]
            weakest, decision = min(held, key=lambda pair: (pair[0].confidence, pair[0].determinant, pair[0].dependent))
            listed = [
                {
                    "determinant": render(candidate.determinant), "dependent": render(candidate.dependent), "confidence": candidate.confidence,
                    "observations": candidate.n, "distinct": candidate.distinct,
                }
                for candidate, _ in held
            ]  # fmt: skip
            objects = len(index.views[place].of_type(JType.OBJECT))
            record = _record(decision, objects, weakest.confidence, {"object": render(place), "dependencies": listed}, weakest.sample)
            write(X_FD, place, value, index.sites[place], record)
    return written
