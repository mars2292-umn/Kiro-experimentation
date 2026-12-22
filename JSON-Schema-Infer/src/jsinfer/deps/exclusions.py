"""Exclusion_Rules: fields and Field_Groups of which an object holds one at most (Requirement 11).

At an object Path, over all its non-flagged objects:

1. ``members_of`` lists the members: the Field_Groups selected in the
   Path's branches, and every field that is in none of them. A member is
   present in an object that holds one of its fields.
2. ``mine`` reports each maximal set of two or more members no two of which
   are present in one object: the maximal cliques of the never-co-occur
   graph, found by Bron-Kerbosch with pivoting over the members in
   canonical order.
3. ``expected_copresence`` and ``confidence`` give a candidate its
   Confidence: how many objects would hold two or more of its members if
   the members were present independently, and ``1 - exp(-E)`` of that.
4. ``enforced_by`` drops a candidate the branches of the Path enforce
   already: no branch accepts an observed object of one member with the
   fields of another added.
5. ``select`` resolves one ``exclusion_rule`` Decision_Point per remaining
   candidate: the rule is selected when it lowers the description length,
   or when its Confidence reaches ``exclusion.min_confidence``.
6. ``emit_exclusions`` writes the selected rules on the Path's schema
   object.

The two forms
    ``not_form`` writes rules as one ``not`` over the combined ``required``
    set of each pair of members: ``not: {"required": [...]}`` for one pair,
    ``not: {"anyOf": [{"required": ...}, ...]}`` for more. It says that no
    object holds two members, and not that an object holds one.
    ``exclusion_branches`` builds the other form, for a rule of which every
    object holds exactly one member: one ``oneOf`` branch per member, which
    requires the member's fields and declares the fields of the others
    ``false``. Each branch names ``"type": "object"`` as well: ``required``
    and ``properties`` hold of every value that is no object, so without it
    two branches accept the same number, and the Kernel's disjointness
    check asks one branch of a pair to admit objects only.
    ``branch_form_allowed`` says whether that form may be written: on a
    schema object that admits objects only and holds no branch list, when
    the Kernel accepts every pair of the branches
    (``io.emit.branch_keyword``). A rule is never written as an ``anyOf``
    branch list. ``rewrite_as_not`` turns a written branch form into the
    ``not`` form, for a later pass after which the Kernel no longer
    accepts the branches.

Other types at the Path
    ``required`` holds of every value that is no object, so ``not`` over it
    would reject such a value. Where the schema object the rule is written
    on admits other types as well, the ``not`` form names ``"type":
    "object"`` beside ``required`` or ``anyOf``, and so speaks of objects
    only.

How a rule is scored
    Without the rule each member costs ``CAT(present, absent)`` over the
    objects. With it one ``CAT`` over (no member, member 1, ..., member k)
    says which member an object holds, and the ``not`` form is charged in
    model bits on the Record schema of the Path's objects. Candidates are
    judged one by one, each against that schema without it.

The search limits
    Only the ``exclusion.max_members`` most frequent members take part
    (ties by name), and the search stops after ``exclusion.max_cliques``
    maximal sets. The decision entries say when a limit was reached.
"""

from __future__ import annotations

import dataclasses
import math
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import resources
from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import Cutoff, ProvenanceRecord, Support
from jsinfer.core.schema_model import ConstraintId, SchemaNode, node_to_document, walk
from jsinfer.core.stats import view_stats
from jsinfer.core.views import View
from jsinfer.decide.engine import Candidate, Decision, DecisionPoint
from jsinfer.deps.presence import Presence, presence
from jsinfer.io.emit import branch_keyword
from jsinfer.io.validator import CompileError
from jsinfer.mdl.scorer import Score, values_of
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import record_candidate

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "exclusion_rule"
TECHNIQUE: Final = "rules.exclusion"
MIN_CONFIDENCE: Final = "exclusion.min_confidence"
RULE: Final = "rule"
NO_RULE: Final = "none"  # the constant of the kind's Fallback_Behavior
ENFORCED: Final = "already enforced by the branches of the Path"
KERNEL_REFUSES: Final = "the Kernel's disjointness check does not accept every pair of the branches: the rule is written in the `not` form"
HOLDS_BRANCHES: Final = "the schema object holds {}: the rule is written in the `not` form"
OTHER_TYPES: Final = "the schema object admits other types: the rule is written in the `not` form"

Member = tuple[str, ...]
"""A member of a rule: the fields of a Field_Group in code-point order, or one field."""


# --- members and candidates (11.1) ---------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Members:
    """The members of a Path that take part, in canonical order, and the objects that hold each."""

    members: tuple[Member, ...]
    bits: np.ndarray  # one row per member: its objects, packed eight to a byte
    counts: tuple[int, ...]
    n: int  # the objects of the Path
    left_out: int = 0  # how many members `exclusion.max_members` left out


def members_of(held: Presence, groups: Iterable[Sequence[str]] = (), most: int | None = None) -> Members:
    """The members among the fields of ``held``: the ``groups``, and each field that is in none of them.

    With ``most``, only that many take part: those the most objects hold,
    the smaller member first among equally frequent ones.
    """
    at = {name: index for index, name in enumerate(held.fields)}
    sets = sorted({tuple(sorted(set(group))) for group in groups if group and all(name in at for name in group)})
    grouped = {name for group in sets for name in group}
    members: list[Member] = sorted([*sets, *((name,) for name in held.fields if name not in grouped)])
    width = held.bits.shape[1] if held.bits.ndim == 2 else 0  # noqa: PLR2004
    rows = [np.bitwise_or.reduce(held.bits[[at[name] for name in member]], axis=0) for member in members]
    bits = np.stack(rows) if rows else np.empty((0, width), dtype=np.uint8)
    counts = [int(np.unpackbits(row).sum()) for row in rows]
    kept = list(range(len(members)))
    if most is not None and len(members) > most:
        kept = sorted(sorted(kept, key=lambda index: (-counts[index], members[index]))[:most])
    return Members(tuple(members[index] for index in kept), bits[kept], tuple(counts[index] for index in kept), held.n, len(members) - len(kept))


def never_together(found: Members) -> list[int]:
    """The never-co-occur graph: for each member, a bit mask of the members no object holds together with it."""
    adjacent = []
    for index in range(len(found.members)):
        apart = ~(found.bits & found.bits[index]).any(axis=1)
        apart[index] = False
        adjacent.append(sum(1 << other for other in np.flatnonzero(apart).tolist()))
    return adjacent


def _bits(mask: int) -> list[int]:
    held = []
    while mask:
        low = mask & -mask
        held.append(low.bit_length() - 1)
        mask ^= low
    return held


def maximal_cliques(adjacent: Sequence[int], limit: int | None = None) -> tuple[list[tuple[int, ...]], bool]:
    """The maximal cliques of two or more vertices, in order, and whether the search ran to its end.

    Bron-Kerbosch with pivoting: the pivot is the first vertex, in order,
    with the most neighbours among those still to try. With ``limit`` the
    search stops when one more clique than that is found.
    """
    found: list[tuple[int, ...]] = []
    complete = True

    def expand(clique: tuple[int, ...], candidates: int, excluded: int) -> None:
        nonlocal complete
        if not candidates and not excluded:
            if len(clique) >= 2:  # noqa: PLR2004
                if limit is not None and len(found) >= limit:
                    complete = False
                else:
                    found.append(tuple(sorted(clique)))
            return
        pivot = max(_bits(candidates | excluded), key=lambda vertex: ((candidates & adjacent[vertex]).bit_count(), -vertex))
        for vertex in _bits(candidates & ~adjacent[pivot]):
            if not complete:
                return
            expand((*clique, vertex), candidates & adjacent[vertex], excluded & adjacent[vertex])
            candidates &= ~(1 << vertex)
            excluded |= 1 << vertex

    expand((), sum(1 << vertex for vertex, mask in enumerate(adjacent) if mask), 0)
    return sorted(found), complete


@dataclass(frozen=True, eq=False)
class Mined:
    """The candidates of a Path: each a tuple of member numbers of ``members``."""

    members: Members
    candidates: tuple[tuple[int, ...], ...]
    details: dict[str, Any]

    def named(self, candidate: Sequence[int]) -> tuple[Member, ...]:
        return tuple(self.members.members[index] for index in candidate)


def mine(held: Presence, groups: Iterable[Sequence[str]], ctx: InferenceContext) -> Mined:
    """The maximal Exclusion_Rule candidates of the objects ``held`` describes, within the two search limits."""
    most, limit = int(ctx.resources.read(resources.EXCLUSION_MAX_MEMBERS)), int(ctx.resources.read(resources.EXCLUSION_MAX_CLIQUES))
    members = members_of(held, groups, most)
    cliques, complete = maximal_cliques(never_together(members), limit)
    details: dict[str, Any] = {}
    if members.left_out:
        details["members_left_out"] = members.left_out
    if not complete:
        details["candidate_limit_reached"] = True
    return Mined(members, tuple(cliques), details)


# --- the Confidence (11.2) -----------------------------------------------------------------------


def expected_copresence(n: int, rates: Sequence[float]) -> float:
    """E: how many of ``n`` objects would hold two or more members if each were present independently at its rate.

    ``n * (1 - prod(1 - p_i) - sum_i p_i * prod_{j != i}(1 - p_j))``: all but
    the objects with no member and those with exactly one. The chance of two
    or more is summed up member by member, with no subtraction, so that it
    is exactly 0 where at most one rate is not.
    """
    none, one, more = 1.0, 0.0, 0.0  # the chances of no member, of exactly one, and of two or more, member by member
    for rate in rates:
        none, one, more = none * (1.0 - rate), one * (1.0 - rate) + none * rate, more + one * rate
    return n * more


def confidence(expected: float) -> float:
    """The Confidence of an Exclusion_Rule: ``1 - exp(-E)``, which is 0 at E = 0 and grows with E towards 1."""
    return -math.expm1(-expected)


# --- the enforcement test (11.3) -----------------------------------------------------------------


class Witnesses:
    """Objects that hold two members, built from observed ones, and what the branches of the Path say of them."""

    def __init__(self, objects: View, members: Members, branches: Sequence[SchemaNode], ctx: InferenceContext) -> None:
        self._objects, self._members, self._validator = objects, members, ctx.validator
        self._compiled: list[Any] | None = None
        self._branches = branches
        self._held: dict[int, Any] = {}
        self._verdicts: dict[tuple[int, int], bool | None] = {}

    def _observed(self, index: int) -> Any:
        """The first object that holds the member, or None."""
        if index not in self._held:
            stats, store = view_stats(self._objects), self._objects.store
            present = np.zeros(len(self._objects), dtype=bool)
            for name in self._members.members[index]:
                present |= stats.key_presence(store.key_id(name))
            rows = np.flatnonzero(present)
            value = None
            if len(rows):
                mask = np.zeros(len(self._objects), dtype=bool)
                mask[rows[0]] = True
                value = values_of(self._objects.subset(mask))[0]
            self._held[index] = value if isinstance(value, dict) else None
        return self._held[index]

    def _accepted(self, witness: Any) -> bool:
        if self._compiled is None:
            self._compiled = []
            for branch in self._branches:
                try:
                    self._compiled.append(self._validator.compile(node_to_document(branch), "2020-12"))
                except CompileError:
                    self._compiled.append(None)  # no verdict: the branch is taken to accept
        return any(compiled is None or self._validator.is_valid(compiled, witness) for compiled in self._compiled)

    def accepted(self, first: int, second: int) -> bool | None:
        """Whether a branch accepts a witness of the two members; None when no witness can be built."""
        pair = (min(first, second), max(first, second))
        if pair not in self._verdicts:
            built = []
            for one, other in (pair, pair[::-1]):
                base, donor = self._observed(one), self._observed(other)
                if base is not None and donor is not None:
                    built.append({**base, **{name: donor[name] for name in self._members.members[other] if name in donor}})
            self._verdicts[pair] = any(self._accepted(witness) for witness in built) if built else None
        return self._verdicts[pair]


def enforced_by(candidate: Sequence[int], witnesses: Witnesses) -> bool:
    """Whether the branches enforce the candidate: no branch accepts a witness of any pair of its members.

    A candidate one of whose pairs has no witness is retained.
    """
    verdicts = [witnesses.accepted(first, second) for at, first in enumerate(candidate) for second in candidate[at + 1 :]]
    return all(verdict is False for verdict in verdicts)


# --- the form (11.5, 11.6) -----------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class Rule:
    """A selected Exclusion_Rule."""

    members: tuple[Member, ...]
    counts: tuple[int, ...]  # how many objects hold each member
    n: int  # the objects of the Path
    expected: float  # E
    confidence: float
    decision: Decision
    record: ProvenanceRecord | None = None  # set when the rule is written

    @property
    def exactly_one(self) -> bool:
        """Whether every object holds one member (11.5), and not only one at most (11.6)."""
        return sum(self.counts) == self.n

    @property
    def pairs(self) -> list[Member]:
        """The combined ``required`` set of each pair of members, in order."""
        return sorted(tuple(sorted({*first, *second})) for at, first in enumerate(self.members) for second in self.members[at + 1 :])

    def recorded(self, form: str, reason: str | None = None) -> Rule:
        """The rule with its Provenance_Record: the Path's objects as its Support, and its own Confidence."""
        details: dict[str, Any] = {
            "members": [list(member) for member in self.members], "expected_copresence": self.expected, "form": form,
            "exactly_one": self.exactly_one,
        }  # fmt: skip
        if reason is not None:
            details["reason"] = reason
        made = self.decision.template.record(Support(self.n, self.n), details=details)
        return dataclasses.replace(self, record=dataclasses.replace(made, confidence=self.confidence))


def _pairs_node(pairs: Sequence[Member], typed: bool) -> SchemaNode:
    kw: dict[str, Any] = {"type": ["object"]} if typed else {}
    if len(pairs) == 1:
        kw["required"] = list(pairs[0])
    else:
        kw["anyOf"] = [SchemaNode(kw={"required": list(pair)}) for pair in pairs]
    return SchemaNode(kw=kw)


@dataclass(frozen=True, eq=False)
class NotForm:
    """The ``not`` Constraint of the rules of one schema object."""

    node: SchemaNode  # the subschema under `not`
    record: ProvenanceRecord  # of the `not` keyword
    records: dict[ConstraintId, ProvenanceRecord]  # of the Constraints inside it


def not_form(rules: Sequence[Rule], typed: bool = False) -> NotForm:
    """The ``not`` Constraint for the rules of one schema object, with the Provenance_Records.

    One pair of members gives ``{"required": [...]}`` under ``not``, more
    give ``{"anyOf": [...]}`` with one entry per pair. Each entry and the
    ``required`` entries in it carry the record of the first rule, in the
    order given, that has the pair. The ``not`` keyword carries the record
    of the first rule; with several rules its details list them all. With
    ``typed`` the subschema names the type ``object`` (see the module
    docstring), under the first rule's record.
    """
    if not rules or any(rule.record is None for rule in rules):
        raise ValueError("the `not` form is built from one or more rules with their records")
    owner: dict[Member, ProvenanceRecord] = {}
    for rule in rules:
        for pair in rule.pairs:
            owner.setdefault(pair, rule.record)  # type: ignore[arg-type]
    pairs = sorted(owner)
    node = _pairs_node(pairs, typed)
    first = rules[0].record
    assert first is not None
    records: dict[ConstraintId, ProvenanceRecord] = {}
    if typed:
        records[ConstraintId(node.nid, "type")] = first
    if len(pairs) == 1:
        records.update({ConstraintId(node.nid, "required", name): first for name in pairs[0]})
    else:
        for index, (pair, entry) in enumerate(zip(pairs, node.kw["anyOf"], strict=True)):
            records[ConstraintId(node.nid, "anyOf", index)] = owner[pair]
            records.update({ConstraintId(entry.nid, "required", name): owner[pair] for name in pair})
    if len(rules) > 1:
        listed = [{"members": [list(member) for member in rule.members], "expected_copresence": rule.expected, "confidence": rule.confidence} for rule in rules]
        first = dataclasses.replace(first, details={**first.details, "rules": listed})
    return NotForm(node, first, records)


@dataclass(frozen=True, eq=False)
class Branches:
    """The ``oneOf`` branches of a rule, one per member."""

    nodes: list[SchemaNode]
    records: dict[ConstraintId, ProvenanceRecord]  # of the Constraints inside the branches


def exclusion_branches(rule: Rule) -> Branches:
    """The branch list of a rule: each branch requires its member's fields and declares every field of every other member ``false``."""
    if rule.record is None:
        raise ValueError("the branches are built from a rule with its record")
    nodes, records = [], {}
    for member in rule.members:
        others = sorted({name for other in rule.members if other != member for name in other} - set(member))
        node = SchemaNode(kw={"type": ["object"], "properties": {name: SchemaNode(boolean=False) for name in others}, "required": list(member)})
        nodes.append(node)
        records[ConstraintId(node.nid, "type")] = records[ConstraintId(node.nid, "properties")] = rule.record
        records.update({ConstraintId(node.nid, "required", name): rule.record for name in member})
    return Branches(nodes, records)


def _kernel_accepts(branches: Sequence[SchemaNode]) -> bool:
    """Whether the Kernel's disjointness check accepts every pair of the branches (5.5, 36.7)."""
    return branch_keyword(branches) == "oneOf"


def object_only(node: SchemaNode) -> bool:
    """Whether the schema object admits objects only, by its ``type``."""
    return node.kw.get("type") in ("object", ["object"])


def branch_form_allowed(branches: Sequence[SchemaNode], node: SchemaNode) -> bool:
    """Whether the branches may be written under ``oneOf`` on ``node``.

    Not when the schema object holds a branch list already, or admits other
    types than objects; otherwise when the Kernel's disjointness check
    accepts every pair of the branches.
    """
    if "anyOf" in node.kw or "oneOf" in node.kw or not object_only(node):
        return False
    return _kernel_accepts(branches)


# --- selection (11.4) ----------------------------------------------------------------------------


class ExclusionScores:
    """The description length of the Record schema of a Path's objects with one Exclusion_Rule."""

    def __init__(self, objects: View, held: Presence, ctx: InferenceContext) -> None:
        assert ctx.scorer is not None
        self._objects, self._scorer = objects, ctx.scorer
        self.without_node = record_candidate(objects, list(held.fields))
        self.without: Score = self._scorer.score(self.without_node, objects)
        self._model = self._scorer.model_bits(self.without_node)

    def with_rule(self, members: Sequence[Member]) -> tuple[SchemaNode, Score]:
        pairs = sorted(tuple(sorted({*first, *second})) for at, first in enumerate(members) for second in members[at + 1 :])
        node = SchemaNode(kw={**self.without_node.kw, "not": _pairs_node(pairs, False)})
        joint, alone = self._scorer.exclusion_bits(self._objects, members)
        base = self.without
        model = base.model_bits + (self._scorer.model_bits(node) - self._model)
        return node, dataclasses.replace(base, model_bits=model, data_bits=base.data_bits + (joint - alone))


def select(mined: Mined, objects: View, held: Presence, branches: Sequence[SchemaNode], ctx: InferenceContext) -> list[Rule]:
    """The candidates to express: those the branches do not enforce and that description length or the Confidence selects."""
    if not mined.candidates:
        return []
    engine = ctx.engine
    assert engine is not None
    least = float(ctx.thresholds.read(MIN_CONFIDENCE))
    members = mined.members
    witnesses = Witnesses(objects, members, branches, ctx)
    scores: ExclusionScores | None = None
    selected = []
    for candidate in mined.candidates:
        named = mined.named(candidate)
        counts = tuple(members.counts[index] for index in candidate)
        expected = expected_copresence(members.n, [count / members.n for count in counts])
        held_confidence = confidence(expected)
        what = {"members": [list(member) for member in named]}
        measured = {"expected_copresence": expected, "rule_confidence": held_confidence}
        if enforced_by(candidate, witnesses):
            ctx.report.rejected(KIND, objects.path, what, ENFORCED, details={**measured, "enforcing_branches": list(range(len(branches)))})
            continue
        scores = scores if scores is not None else ExclusionScores(objects, held, ctx)
        node, score = scores.with_rule(named)
        details = {
            **what, **measured, "objects": members.n, "threshold": {"name": MIN_CONFIDENCE, "value": least},
            "description_lengths": {RULE: score.total, NO_RULE: scores.without.total}, **mined.details,
        }  # fmt: skip
        cutoff = Cutoff(MIN_CONFIDENCE, value=least) if held_confidence >= least else None
        offered = [Candidate(TECHNIQUE, (0,), node, RULE, score=score, cutoff=cutoff), Candidate(None, (1,), scores.without_node, NO_RULE, score=scores.without)]
        decision = engine.resolve(DecisionPoint(KIND, objects.path, details), offered, objects)
        if decision.outcome == RULE:
            selected.append(Rule(named, counts, members.n, expected, held_confidence, decision))
    return selected


def exclusions(view: View, groups: Iterable[Sequence[str]], branches: Sequence[SchemaNode], ctx: InferenceContext) -> list[Rule]:
    """The Exclusion_Rules of an object Path, in canonical order of their members; none while the Technique is not in effect.

    ``view`` holds the objects of the Path, ``groups`` are the field sets of
    the Field_Groups selected in its branches, and ``branches`` the schemas
    of those branches, their children inferred. With the Technique not in
    effect (disabled, or ``exclusion.min_confidence`` missing or invalid in
    the Model_Bundle) nothing is reported, and where there is a pair of
    members no object holds together the entry records the
    Fallback_Behavior.
    """
    engine = ctx.engine
    assert engine is not None and ctx.in_effect is not None
    objects = view.of_type(JType.OBJECT)
    if len(objects) == 0:
        return []
    held = presence(objects)
    if not ctx.in_effect(TECHNIQUE, KIND)[0]:
        if any(never_together(members_of(held, groups, int(ctx.resources.read(resources.EXCLUSION_MAX_MEMBERS))))):
            engine.resolve(DecisionPoint(KIND, objects.path), [], objects)
        return []
    return select(mine(held, groups, ctx), objects, held, branches, ctx)


# --- emission (11.5, 11.6) -----------------------------------------------------------------------


def emit_exclusions(built: Built, node: SchemaNode, rules: Sequence[Rule], holds: str | None = None, mixed: bool = False) -> None:
    """Write the rules on ``node``, the schema object of their Path.

    A rule of which every object holds exactly one member is written as
    ``oneOf`` where ``branch_form_allowed`` permits; every other rule, and
    such a rule where it does not, goes into the one ``not`` of the node,
    with the reason in its details. ``holds`` names the branches the node
    holds already ("Variant branches", "Tagged_Union branches"), and
    ``mixed`` says that the Path holds values that are no objects, which a
    node without ``type`` then admits.
    """
    typed = mixed if "type" not in node.kw else not object_only(node)
    in_not: list[Rule] = []
    for rule in rules:
        if not rule.exactly_one:
            in_not.append(rule.recorded("not"))
            continue
        held = holds if holds is not None else "the branches of another Exclusion_Rule" if "oneOf" in node.kw else None
        branches = exclusion_branches(rule.recorded("oneOf"))
        if branch_form_allowed(branches.nodes, node):
            made = rule.recorded("oneOf").record
            assert made is not None
            node.kw["oneOf"] = branches.nodes
            built.records.update(branches.records)
            for index, (member, count) in enumerate(zip(rule.members, rule.counts, strict=True)):
                built.record(node, "oneOf", dataclasses.replace(made, support=Support(count, rule.n), details={**made.details, "branch": list(member)}), item=index)
            continue
        reason = HOLDS_BRANCHES.format(held) if held is not None else OTHER_TYPES if typed else KERNEL_REFUSES
        in_not.append(rule.recorded("not", reason))
    if in_not:
        form = not_form(in_not, typed)
        node.kw["not"] = form.node
        built.record(node, "not", form.record)
        built.records.update(form.records)


def is_branch_form(records: Mapping[ConstraintId, ProvenanceRecord], node: SchemaNode) -> bool:
    """Whether the ``oneOf`` of a schema object is the branch form of an Exclusion_Rule, by the record of its first branch."""
    record = records.get(ConstraintId(node.nid, "oneOf", 0))
    return record is not None and record.details.get("form") == "oneOf" and "members" in record.details


def rewrite_as_not(node: SchemaNode, records: dict[ConstraintId, ProvenanceRecord], reason: str) -> tuple[ConstraintId, ...]:
    """Turn the branch form of the rule on ``node`` into the ``not`` form (11.6), and its records with it.

    The members are those of the rule's record, whatever the branches hold
    by now. A ``not`` the node holds already, of its other rules, takes the
    pairs of this one. Returns the Constraints that say the rule afterwards.
    """
    made = records[ConstraintId(node.nid, "oneOf", 0)]
    members = [tuple(member) for member in made.details["members"]]
    gone = {inner.nid for branch in node.kw.pop("oneOf") for _, inner in walk(branch)}
    for constraint in [c for c in records if c.nid in gone or (c.nid == node.nid and c.keyword == "oneOf")]:
        del records[constraint]
    details = {name: value for name, value in made.details.items() if name != "branch"}
    record = dataclasses.replace(made, support=Support(made.support.total, made.support.total), details={**details, "form": "not", "reason": reason})
    owner: dict[Member, ProvenanceRecord] = {}
    typed, first = not object_only(node), record
    old = node.kw.get("not")
    if old is not None:
        entries = old.kw["anyOf"] if isinstance(old.kw.get("anyOf"), list) else [old]
        for entry in entries:
            pair = tuple(sorted(entry.kw["required"]))
            owner[pair] = records[ConstraintId(entry.nid, "required", pair[0])]
        typed = typed or "type" in old.kw
        kept = records[ConstraintId(node.nid, "not")]
        listed = [*kept.details.get("rules", ()), {"members": [list(member) for member in members], "reason": reason}]
        first = dataclasses.replace(kept, details={**kept.details, "rules": listed})
        stale = {old.nid, *(entry.nid for entry in entries)}
        for constraint in [c for c in records if c.nid in stale]:
            del records[constraint]
    for pair in sorted(tuple(sorted({*a, *b})) for at, a in enumerate(members) for b in members[at + 1 :]):
        owner.setdefault(pair, record)
    pairs = sorted(owner)
    inner = _pairs_node(pairs, typed)
    if typed:
        records[ConstraintId(inner.nid, "type")] = first
    if len(pairs) == 1:
        records.update({ConstraintId(inner.nid, "required", name): owner[pairs[0]] for name in pairs[0]})
    else:
        for index, (pair, entry) in enumerate(zip(pairs, inner.kw["anyOf"], strict=True)):
            records[ConstraintId(inner.nid, "anyOf", index)] = owner[pair]
            records.update({ConstraintId(entry.nid, "required", name): owner[pair] for name in pair})
    node.kw["not"] = inner
    records[ConstraintId(node.nid, "not")] = first
    return (ConstraintId(node.nid, "not"),)
