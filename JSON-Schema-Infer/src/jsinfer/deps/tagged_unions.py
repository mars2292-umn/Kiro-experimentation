"""Tagged_Unions: a property whose value tells which fields an object holds (Requirement 10).

At an object Path:

1. ``fit_tree`` builds a decision tree of binary splits ``P == v`` over
   categorical features. A feature is one sibling property whose values are
   all scalars; an object without the property is in a category of its own.
2. ``mine_candidates`` trains one tree for each field that some but not all
   objects hold (the target is whether an object holds it) and, where the
   objects were split into Variants, one tree whose target is the Variant.
   A property a retained split tests has *value groups*: each tested value
   alone, and all its other values together. Such a property is a
   Discriminator candidate when every object holds it and all its values
   are strings, integers or booleans. Each candidate gets the description
   length of the objects partitioned by its value groups.
3. ``discriminator`` resolves the ``discriminator`` Decision_Point among
   the candidates with a value group whose Support ratio reaches
   ``tagged.branch_support``: the lowest description length, then the
   smallest name.
4. ``tagged_nodes`` lays the branches out under ``anyOf``: one dedicated
   branch per value group at or above the threshold, and one fallback
   branch for the rest. ``finish`` constrains the Discriminator in each
   branch once the children are inferred.

How a tree is grown
    A leaf costs one bit and ``CAT`` of the target classes of its objects;
    a split costs one bit, the choice of the feature and the choice of the
    value. Growth takes, at each leaf, the split that lowers the bits of the
    classes most, while one lowers them at all. Pruning then goes bottom-up
    and collapses a split unless the tree with it is shorter than the tree
    without it, the cost of the split counted. So every retained split
    lowers the total description length compared with the same tree without
    it. Splits are scanned over the properties every object holds and then
    over the others, each in code-point order of the property, then in
    canonical order of the value, and the first of equal splits is taken.

What the search reads
    The search runs before the children of the Path are inferred, so it
    reads sibling values that a value-level flag raised below may later
    leave out. A member that is flagged already is read as absent, and a
    property with such a member is no candidate. This is the one place
    where the walk reads values ahead of their own Paths. A value of the
    selected Discriminator that is flagged below keeps its object in its
    branch, where the Discriminator stays required (the object holds the
    key); ``finish`` names only the values a non-flagged member holds.

The fallback branch
    It requires the Base_Fields of the Path only, is never closed, and gets
    no Field_Groups or rules: it is the branch that takes what the
    dedicated branches do not. Whether the Discriminator's values are a
    Closed_Enum is asked of the Value_Inferrer over all objects of the Path,
    in a context that records nothing and sets no value aside, since the
    decisions that are kept are those of the branches' own children. So a
    value that is flagged below, in its branch, is among the values judged.
"""

from __future__ import annotations

import math
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from scipy.special import gammaln

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import render
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.sampling import SampleInfo, sample_indices
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode
from jsinfer.core.views import View, member_positions
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.deps.exclusions import Rule, exclusions
from jsinfer.deps.keys import Annotation, keys_refs_fds
from jsinfer.deps.presence import Presence, presence
from jsinfer.mdl.scorer import Score
from jsinfer.pipeline.naive_merge import naive_node
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import RecordMapOutcome, record_node
from jsinfer.values.inferrer import ValueInferrer, unrecorded

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "discriminator"
TECHNIQUE: Final = "rules.decision_trees"
BRANCH_SUPPORT: Final = "tagged.branch_support"
ABSENT: Final = 0
"""The category of an object without the property. A value has the category of its interned id plus one."""
FALLBACK_BRANCH: Final = "fallback"
_DISCRIMINATOR_TYPES: Final = (int(JType.BOOLEAN), int(JType.INTEGER), int(JType.STRING))
_LOG_2: Final = math.log(2.0)


# --- the tree (10.2) -----------------------------------------------------------------------------


@dataclass(frozen=True)
class Split:
    """A retained split: the objects whose ``feature`` is in category ``code`` against the others."""

    feature: str
    code: int


@dataclass(frozen=True)
class Tree:
    """A fitted tree."""

    splits: tuple[Split, ...]  # the retained splits, the root first
    bits: float  # its description length
    depth: int = 0


@dataclass(frozen=True, eq=False)
class _Node:
    counts: tuple[int, ...]  # the target classes of its objects
    split: Split | None = None
    testable: int = 0  # how many values of the split's feature may be tested
    inside: _Node | None = None
    outside: _Node | None = None


def _cat(counts: np.ndarray) -> np.ndarray:
    """``CAT`` of each row of counts, for comparing splits; the scorer's own code prices the tree."""
    k, n = counts.shape[-1], counts.sum(axis=-1)
    terms = gammaln(n + k / 2) - gammaln(k / 2) - (gammaln(counts + 0.5) - gammaln(0.5)).sum(axis=-1)
    return np.where(n > 0, np.maximum(terms / _LOG_2, 0.0), 0.0)


def _parts(node: _Node) -> tuple[list[int], list[tuple[int, ...]]]:
    """The testable-value counts of the splits of a subtree, and the class counts of its leaves."""
    if node.split is None:
        return [], [node.counts]
    assert node.inside is not None and node.outside is not None
    inner, leaves = _parts(node.inside)
    more, others = _parts(node.outside)
    return [node.testable, *inner, *more], [*leaves, *others]


def _splits(node: _Node) -> list[Split]:
    if node.split is None:
        return []
    assert node.inside is not None and node.outside is not None
    return [node.split, *_splits(node.inside), *_splits(node.outside)]


def _depth(node: _Node) -> int:
    if node.split is None:
        return 0
    assert node.inside is not None and node.outside is not None
    return 1 + max(_depth(node.inside), _depth(node.outside))


def fit_tree(features: Mapping[str, np.ndarray], target: np.ndarray, ctx: InferenceContext) -> Tree:
    """The tree that predicts ``target`` from the ``features`` (see the module docstring).

    ``features`` gives, by property name, the category of each object, and
    ``target`` the class of each. Only the ``trees.max_values`` most
    frequent categories of a feature may be tested (the smaller category
    first among equally frequent ones), and no leaf lies deeper than
    ``trees.max_depth`` splits.
    """
    scorer = ctx.scorer
    assert scorer is not None
    deepest, most = int(ctx.resources.read(resources.TREES_MAX_DEPTH)), int(ctx.resources.read(resources.TREES_MAX_VALUES))
    labels = np.unique(np.asarray(target), return_inverse=True)[1].astype(np.int64)
    classes = int(labels.max()) + 1 if len(labels) else 0
    # A property every object holds comes before one some object lacks: of two splits that separate the classes
    # equally well, the one on the value of a property all objects have is taken, not the one on the absence of
    # a field. The absence of one optional field of a shape separates the shapes exactly as their tag does, and
    # with the names alone deciding, a tag called `kind` or `type` lost to a field called `code`.
    names = sorted(features, key=lambda name: (bool((np.asarray(features[name]) == ABSENT).any()), name))
    packed: dict[str, tuple[np.ndarray, list[int]]] = {}
    for name in names:
        values, inverse, counts = np.unique(np.asarray(features[name]), return_inverse=True, return_counts=True)
        kept = sorted(sorted(range(len(values)), key=lambda at: (-int(counts[at]), int(values[at])))[:most])
        small = np.full(len(values), len(kept), dtype=np.int64)
        small[kept] = np.arange(len(kept))
        packed[name] = small[inverse], [int(values[at]) for at in kept]

    def grow(rows: np.ndarray, depth: int) -> _Node:
        here = labels[rows]
        counts = np.bincount(here, minlength=classes)
        leaf = _Node(tuple(counts.tolist()))
        if depth >= deepest or int((counts > 0).sum()) < 2:  # noqa: PLR2004
            return leaf
        base, best = float(_cat(counts[None, :])[0]), None
        for name in names:
            small, testable = packed[name]
            if not testable:
                continue
            table = np.bincount(small[rows] * classes + here, minlength=(len(testable) + 1) * classes).reshape(-1, classes)[: len(testable)]
            inside = table.sum(axis=1)
            gains = np.where((inside > 0) & (inside < len(rows)), base - _cat(table) - _cat(counts[None, :] - table), -np.inf)
            at = int(np.argmax(gains))
            if gains[at] > 0 and (best is None or gains[at] > best[0]):
                best = (float(gains[at]), name, at)
        if best is None:
            return leaf
        _, name, at = best
        small, testable = packed[name]
        chosen = small[rows] == at
        return _Node(leaf.counts, Split(name, testable[at]), len(testable), grow(rows[chosen], depth + 1), grow(rows[~chosen], depth + 1))

    def bits(node: _Node) -> float:
        return scorer.tree_bits(*_parts(node), len(names))

    def prune(node: _Node) -> _Node:
        if node.split is None:
            return node
        assert node.inside is not None and node.outside is not None
        kept = _Node(node.counts, node.split, node.testable, prune(node.inside), prune(node.outside))
        leaf = _Node(node.counts)
        return kept if bits(kept) < bits(leaf) else leaf

    root = _Node(tuple(np.bincount(labels, minlength=classes).tolist())) if classes < 2 or not names else prune(grow(np.arange(len(labels)), 0))  # noqa: PLR2004
    return Tree(tuple(_splits(root)), bits(root), _depth(root))


# --- the candidates (10.1, 10.2) -----------------------------------------------------------------


@dataclass(frozen=True)
class ValueGroup:
    """A maximal set of the observed values of a property that no retained split separates."""

    codes: tuple[int, ...]  # the categories of its values, ascending: the canonical order of the values
    values: tuple[Any, ...]
    count: int  # the objects of the Path that carry one of them
    ratio: float  # that count over the objects of the Path
    tested: bool  # a split tests its one value; else it holds every value no split tests


@dataclass(frozen=True, eq=False)
class DiscriminatorCandidate:
    """A property that could be the Discriminator of a Path."""

    name: str
    groups: tuple[ValueGroup, ...]  # in the order of their smallest value
    of_object: np.ndarray  # for each object of the Path, the index of its value group
    node: SchemaNode  # the objects partitioned by the value groups, as it is scored
    score: Score

    def eligible(self, threshold: float) -> bool:
        return any(group.ratio >= threshold for group in self.groups)

    def to_json(self, threshold: float | None = None) -> dict[str, Any]:
        """The candidate as the report holds it. The values no split tests are counted, not listed."""
        groups = [
            {**({"value": group.values[0]} if group.tested else {"other_values": len(group.values)}), "objects": group.count, "support_ratio": group.ratio}
            for group in self.groups
        ]  # fmt: skip
        held = {"property": self.name, "description_length": self.score.total, "value_groups": groups}
        return held if threshold is None else {**held, "eligible": self.eligible(threshold)}


@dataclass(frozen=True, eq=False)
class Mined:
    """What the trees of one Path gave."""

    candidates: tuple[DiscriminatorCandidate, ...]  # in code-point order of the property
    trees: int
    splits: tuple[Split, ...]  # every retained split, each once
    sample: SampleInfo | None = None

    @property
    def details(self) -> dict[str, Any]:
        held: dict[str, Any] = {"trees": self.trees, "retained_splits": len(self.splits)}
        if self.sample is not None:
            held["sampled_objects"], held["objects"] = self.sample.sampled, self.sample.total
        return held


def membership(objects: View, variants: Sequence[View]) -> np.ndarray:
    """For each object of ``objects``, the index of the Variant view that holds it (-1 for none)."""
    found, at = np.full(len(objects), -1, dtype=np.int64), 0
    for part in objects.parts:
        for index, variant in enumerate(variants):
            for other in variant.parts:
                if other.column == part.column:
                    found[at : at + len(part.rows)][np.isin(part.rows, other.rows)] = index
        at += len(part.rows)
    return found


def categories(objects: View, held: Presence) -> tuple[dict[str, np.ndarray], dict[str, np.ndarray]]:
    """By property: the category of each object, and the JSON types of the property's values.

    Only a property whose values are all scalars has categories.
    """
    codes, kinds = {}, {}
    for name in held.fields:
        child = objects.child_key(name)
        types = child.array("jtype")
        kinds[name] = np.unique(types)
        if len(types) and int(types.max()) >= int(JType.ARRAY):
            continue
        column = np.full(held.n, ABSENT, dtype=np.int64)
        column[member_positions(objects, child)] = child.array("value").astype(np.int64) + 1
        codes[name] = column
    return codes, kinds


def has_targets(held: Presence, variants: Sequence[View]) -> bool:
    """Whether a tree could be trained at the Path: some field is optional, or there are two or more Variants."""
    return bool(held.optional) or len(variants) > 1


def mine_candidates(objects: View, variants: Sequence[View], ctx: InferenceContext) -> Mined:
    """Train the trees of an object Path and derive the Discriminator candidates (10.1, 10.2).

    ``objects`` holds the non-flagged objects of the Path and ``variants``
    the views of its Variants. With more objects than ``sample.trees`` the
    trees are trained on a seeded sample of exactly that many; the value
    groups, the conditions of a candidate and the description lengths are
    taken over all objects.
    """
    scorer = ctx.scorer
    assert scorer is not None
    held = presence(objects)
    codes, kinds = categories(objects, held)
    size = int(ctx.resources.read(ctx.registry.get(TECHNIQUE).sample_param))
    rows, sample = sample_indices(held.n, size, ctx.rng(TECHNIQUE, render(objects.path)))
    sampled = {name: column[rows] for name, column in codes.items()}
    targets: list[tuple[str | None, np.ndarray]] = []
    for at, name in enumerate(held.fields):
        if held.counts[at] < held.n:
            targets.append((name, np.unpackbits(held.bits[at], count=held.n)[rows]))
    if len(variants) > 1:
        targets.append((None, membership(objects, variants)[rows]))
    tested: dict[str, set[int]] = {}
    for name, target in targets:
        # The field a tree predicts is not one of its features: its own absence would predict it.
        tree = fit_tree({other: column for other, column in sampled.items() if other != name}, target, ctx)
        for split in tree.splits:
            tested.setdefault(split.feature, set()).add(split.code)
    splits = tuple(Split(name, code) for name in sorted(tested) for code in sorted(tested[name]))
    candidates = []
    for name in sorted(tested):
        column = codes[name]
        # Every object holds it with a value that is read: a member flagged already is read as absent.
        if bool((column == ABSENT).any()) or not set(kinds[name].tolist()) <= set(_DISCRIMINATOR_TYPES):
            continue
        observed = np.unique(column).tolist()
        alone = [code for code in observed if code in tested[name]]
        others = [code for code in observed if code not in tested[name]]
        sets = sorted([(code,) for code in alone] + ([tuple(others)] if others else []))
        index = np.zeros(int(column.max()) + 1, dtype=np.int64)
        for number, members in enumerate(sets):
            index[list(members)] = number
        of_object = index[column]
        counts = np.bincount(of_object, minlength=len(sets)).tolist()
        groups = tuple(
            ValueGroup(members, tuple(objects.store.values[code - 1] for code in members), count, count / held.n, len(members) == 1 and members[0] in tested[name])
            for members, count in zip(sets, counts, strict=True)
        )  # fmt: skip
        if len(groups) < 2:  # noqa: PLR2004
            continue
        node = SchemaNode(kw={"anyOf": [naive_node(objects.subset(of_object == number)) for number in range(len(groups))]})
        candidates.append(DiscriminatorCandidate(name, groups, of_object, node, scorer.score(node, objects, assignments={node.nid: of_object})))
    return Mined(tuple(candidates), len(targets), splits, sample)


# --- selection (10.3, 10.6) ----------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class TaggedUnion:
    """The selected Discriminator of a Path and the branches it gives."""

    name: str
    candidate: DiscriminatorCandidate
    threshold: float
    decision: Decision
    closed_enum: bool  # whether the Value_Inferrer judges the Discriminator's values a Closed_Enum
    sample: SampleInfo | None = None
    nodes: list[SchemaNode] = field(default_factory=list)  # the branch nodes, once laid out: the dedicated ones, then the fallback
    views: list[View] = field(default_factory=list)

    @property
    def dedicated(self) -> list[ValueGroup]:
        """The value groups that get a branch of their own, in the order of their smallest value."""
        return [group for group in self.candidate.groups if group.ratio >= self.threshold]

    @property
    def below(self) -> list[ValueGroup]:
        return [group for group in self.candidate.groups if group.ratio < self.threshold]

    @property
    def has_fallback(self) -> bool:
        """10.5 or 10.8: a value group is below the threshold, or the Discriminator's values are not a Closed_Enum."""
        return bool(self.below) or not self.closed_enum

    def rows(self, groups: Sequence[ValueGroup]) -> np.ndarray:
        """Which objects of the Path carry a value of one of the groups."""
        numbers = [self.candidate.groups.index(group) for group in groups]
        return np.isin(self.candidate.of_object, numbers)


def discriminator(view: View, variants: Sequence[View], ctx: InferenceContext) -> TaggedUnion | None:
    """Resolve the ``discriminator`` Decision_Point of an object Path; ``None`` when no Discriminator is selected.

    With the Technique not in effect (disabled, or ``tagged.branch_support``
    missing or invalid in the Model_Bundle) nothing is trained, and where a
    tree could have been trained the entry records the Fallback_Behavior.
    With it in effect an entry is written where there is a candidate: every
    candidate is listed in it with its description length, and those with a
    value group at or above the threshold compete.
    """
    engine = ctx.engine
    assert engine is not None and ctx.in_effect is not None
    objects = view.of_type(JType.OBJECT)
    if len(objects) == 0:
        return None
    if not ctx.in_effect(TECHNIQUE, KIND)[0]:
        if has_targets(presence(objects), variants):
            engine.resolve(DecisionPoint(KIND, view.path), [], objects)
        return None
    mined = mine_candidates(objects, variants, ctx)
    if not mined.candidates:
        return None
    threshold = float(ctx.thresholds.read(BRANCH_SUPPORT))
    details = {
        **mined.details, "threshold": {"name": BRANCH_SUPPORT, "value": threshold},
        "candidates": [candidate.to_json(threshold) for candidate in mined.candidates],
    }  # fmt: skip
    offered = [Candidate(TECHNIQUE, (candidate.name,), candidate.node, candidate.name, score=candidate.score) for candidate in mined.candidates if candidate.eligible(threshold)]
    decision = engine.resolve(DecisionPoint(KIND, view.path, details), offered, objects)
    if decision.selected is None:
        return None
    selected = next(candidate for candidate in mined.candidates if candidate.name == decision.selected.outcome)
    closed = ValueInferrer().infer_scalar(objects.child_key(selected.name), unrecorded(ctx)).closed_enum
    return TaggedUnion(selected.name, selected, threshold, decision, closed, mined.sample)


class DependencyMiner:
    """The Dependency_Miner's Discriminator step, under the name the design gives it."""

    def discriminator(self, view: View, variants: Sequence[View], ctx: InferenceContext) -> TaggedUnion | None:
        return discriminator(view, variants, ctx)

    def exclusions(self, view: View, groups: Iterable[Sequence[str]], branches: Sequence[SchemaNode], ctx: InferenceContext) -> list[Rule]:
        """The Exclusion_Rules of an object Path (11): the last of its rule miners, over all its objects."""
        return exclusions(view, groups, branches, ctx)

    def keys_refs_fds(self, model: SchemaModel, root: View, ctx: InferenceContext) -> list[Annotation]:
        """The keys, references and Functional_Dependencies of one covering schema (12), written into it; ``root`` is its root view."""
        return keys_refs_fds(model, root, ctx)


# --- the branches (10.4, 10.5, 10.7, 10.8) -------------------------------------------------------


def _branch_details(union: TaggedUnion, group: ValueGroup | None) -> dict[str, Any]:
    if group is not None:
        return {"discriminator": union.name, "branch": list(group.values)}
    return {"discriminator": union.name, "branch": FALLBACK_BRANCH, "values": [value for below in union.below for value in below.values]}


def _record(union: TaggedUnion, n: int, total: int, group: ValueGroup | None) -> ProvenanceRecord:
    others = [candidate for candidate in union.decision.details["candidates"] if candidate["property"] != union.name]
    details = {
        **_branch_details(union, group), "threshold": union.decision.details["threshold"], "closed_enum": union.closed_enum, "not_selected": others,
    }  # fmt: skip
    return union.decision.template.record(Support(n, total), sample=union.sample, details=details)


def tagged_nodes(view: View, record: RecordMapOutcome, union: TaggedUnion, total: int | None = None) -> Built:
    """The node of a Record Path with a Discriminator: its value groups, as branches under ``anyOf``.

    One dedicated branch per value group at or above the threshold, each
    declaring the fields its own objects hold, closed when the Record is.
    Then, where 10.5 or 10.8 asks for it, the fallback branch over the
    objects of the other groups, which may be none. The children are left
    to the slots; ``finish`` completes the branches after them. ``total`` is
    what the Support of a branch is counted among (default: the objects).
    """
    objects = view.of_type(JType.OBJECT)
    total = len(objects) if total is None else total
    node = SchemaNode(kw={"anyOf": []})
    built = Built(node)

    def add(branch: Built, held: View, group: ValueGroup | None) -> None:
        built.record(node, "anyOf", _record(union, len(held), total, group), item=len(node.kw["anyOf"]))
        node.kw["anyOf"].append(branch.node)
        built.absorb(branch)
        union.nodes.append(branch.node)
        union.views.append(held)

    for group in union.dedicated:
        held = objects.subset(union.rows([group]))
        add(record_node(held, record, details=_branch_details(union, group)), held, group)
    if union.has_fallback:
        held = objects.subset(union.rows(union.below))
        # Never closed: it is the branch for what the dedicated branches do not take.
        open_record = replace(record, closed=False, closure=None)
        add(record_node(held, open_record, details=_branch_details(union, None)), held, None)
    return built


def _constrain(built: Built, child: SchemaNode, keyword: str, value: Any, record: ProvenanceRecord) -> SchemaNode:
    """Put the Discriminator's Constraint on its property in one branch, in place of an ``enum`` or ``const`` found there."""
    for stale in ("const", "enum", "not"):
        if stale in child.kw:
            del child.kw[stale]
            built.records.pop(ConstraintId(child.nid, stale), None)
    child.kw[keyword] = value
    built.record(child, keyword, record)
    return child


def _kept_values(union: TaggedUnion, held: View, groups: Sequence[ValueGroup]) -> list[Any]:
    """The values of the groups that a Discriminator of the branch still holds, in the groups' order.

    The children of the branch are inferred by now, and that may have made a value of the Discriminator a
    Flagged_Item. A value only Flagged_Items hold is not named: it was set aside, and naming it would
    describe the documents the schema is not inferred from. With no value left (every one flagged, or a
    branch without objects) the values are those of the groups as they were mined.
    """
    ids = set(np.unique(held.refreshed().child_key(union.name).array("value")).tolist())
    mined = [(code, value) for group in groups for code, value in zip(group.codes, group.values, strict=True)]
    kept = [value for code, value in mined if code - 1 in ids]
    return kept or [value for _, value in mined]


def finish(built: Built, union: TaggedUnion, base: Sequence[str], total: int) -> None:
    """Complete the branches once their children are inferred.

    Each dedicated branch constrains the Discriminator with ``const`` (one
    value) or ``enum``. The fallback branch requires the Base_Fields of the
    Path, ``base``, and constrains the Discriminator with ``enum`` to the
    values of the groups below the threshold, or, when the values are not a
    Closed_Enum, with ``not`` and the ``enum`` of the dedicated values; the
    inner ``enum`` shares the record. The Discriminator is required in
    every branch and the value sets do not overlap, so an object matches
    one branch at most.
    """
    dedicated = union.dedicated
    for node, held, group in zip(union.nodes, union.views, dedicated, strict=False):
        record = _record(union, len(held), total, group)
        child = node.kw["properties"][union.name]
        values = _kept_values(union, held, [group])
        if len(values) == 1:
            _constrain(built, child, "const", values[0], record)
        else:
            _constrain(built, child, "enum", values, record)
        assert union.name in node.kw["required"]
    if not union.has_fallback:
        return
    node, held = union.nodes[-1], union.views[-1]
    record = _record(union, len(held), total, None)
    properties = node.kw["properties"]
    if union.name not in properties:  # no object is in the branch
        properties[union.name] = SchemaNode()
    child = properties[union.name]
    if union.closed_enum:
        _constrain(built, child, "enum", _kept_values(union, held, union.below), record)
    else:
        inner = SchemaNode(kw={"enum": [value for group in dedicated for value in group.values]})
        _constrain(built, child, "not", inner, record)
        built.record(inner, "enum", record)
    node.kw["required"] = sorted(base)
    for name in node.kw["required"]:
        built.record(node, "required", ProvenanceRecord.baseline("required", Support(len(held), len(held))), item=name)
