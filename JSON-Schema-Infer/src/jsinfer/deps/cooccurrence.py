"""Co_Occurrence_Rules: "an object that holds field a also holds field b" (Requirement 9, criteria 3 to 6, 8 and 9).

Within one Variant:

1. ``mine`` finds the candidates: every ordered pair of fields whose
   consequent is optional and whose antecedent's objects all hold the
   consequent, tested as a subset of packed bitsets.
2. ``supported`` drops the candidates whose antecedent too few objects hold,
   before anything else looks at them, and reports each.
3. ``select`` resolves one ``cooccurrence_rule`` Decision_Point per
   remaining candidate: the Variant's subschema with the rule against the
   same subschema without it. Candidates are judged independently.
4. ``reduce_rules`` picks the rules to write: a subset that implies every
   selected rule, holds none the rest implies, and depends only on the set
   selected.

``cooccurrence`` runs the four, and ``emit_rules`` writes the result as
``dependentRequired``. The Technique needs both of its Learned_Thresholds to
be in effect, also while description length selects.
"""

from __future__ import annotations

import dataclasses
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.provenance import Cutoff, ProvenanceRecord, Support, laplace
from jsinfer.core.schema_model import ConstraintId, SchemaNode
from jsinfer.core.views import View
from jsinfer.decide.engine import MDL_TECHNIQUE, Candidate, Decision, DecisionPoint
from jsinfer.deps.presence import Presence, emit_required, presence
from jsinfer.mdl.scorer import Score
from jsinfer.structure.nodes import Built
from jsinfer.structure.record_map import record_candidate

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext

KIND: Final = "cooccurrence_rule"
TECHNIQUE: Final = "rules.cooccurrence"
MIN_SUPPORT: Final = "cooccur.min_support"
MIN_CONFIDENCE: Final = "cooccur.min_confidence"
RULE: Final = "rule"
NO_RULE: Final = "none"  # the constant of the kind's Fallback_Behavior

Pair = tuple[str, str]
"""An antecedent and its consequent."""


@dataclass(frozen=True, eq=False)
class Rule:
    """A selected Co_Occurrence_Rule and the decision that selected it."""

    antecedent: str
    consequent: str
    support: int  # how many objects hold the antecedent
    confidence: float
    decision: Decision
    judged_as: Pair | None = None  # the rule the decision was made on, when it is not this one (see `cooccurrence`)

    @property
    def pair(self) -> Pair:
        return self.antecedent, self.consequent


# --- mining and the Support filter (9.3, 9.6) ----------------------------------------------------


def mine(held: Presence) -> list[Pair]:
    """Every candidate, in code-point order of antecedent, then consequent.

    A required antecedent gives none: a field all of its objects hold is
    required too, and a required consequent needs no rule.
    """
    optional = [at for at, count in enumerate(held.counts) if count < held.n]
    if len(optional) < 2:  # noqa: PLR2004
        return []
    bits = held.bits[optional]
    missing = ~bits
    found = []
    for row, at in enumerate(optional):
        implied = ~(bits[row] & missing).any(axis=1)
        found += [(held.fields[at], held.fields[optional[other]]) for other in np.flatnonzero(implied).tolist() if other != row]
    return found


def supported(candidates: Sequence[Pair], held: Presence, variant: View, ctx: InferenceContext) -> list[Pair]:
    """The candidates whose Support count reaches ``cooccur.min_support``; each of the others is reported."""
    if not candidates:
        return []
    least = ctx.thresholds.read(MIN_SUPPORT)
    counts = dict(zip(held.fields, held.counts, strict=True))
    kept = []
    for antecedent, consequent in candidates:
        if counts[antecedent] >= least:
            kept.append((antecedent, consequent))
            continue
        what = {"variant": held.variant, "antecedent": antecedent, "consequent": consequent}
        details = {"support_count": counts[antecedent], "threshold": least}
        ctx.report.rejected(KIND, variant.path, what, f"support count below {MIN_SUPPORT}", details=details)
    return kept


# --- selection (9.4, 9.8) ------------------------------------------------------------------------


def given_entries(groups: Iterable[Sequence[str]]) -> dict[str, tuple[str, ...]]:
    """The ``dependentRequired`` entries of Field_Groups: every field of a group requires the others."""
    needed: dict[str, set[str]] = {}
    for group in groups:
        for name in group:
            needed.setdefault(name, set()).update(other for other in group if other != name)
    return {name: tuple(sorted(needed[name])) for name in sorted(needed)}


class RuleScores:
    """The description length of a Variant's subschema with one more rule.

    The subschema without the rule is scored once, in full. A rule every
    object satisfies changes the bits of the ``dependentRequired`` keyword and
    the presence terms of the Record and nothing else, so each candidate is
    scored by exchanging those two.
    """

    def __init__(self, objects: View, held: Presence, given: Mapping[str, Sequence[str]], ctx: InferenceContext) -> None:
        assert ctx.scorer is not None
        self._objects, self._held, self._given, self._scorer = objects, held, given, ctx.scorer
        self.without_node = self.node(given)
        self.without: Score = self._scorer.score(self.without_node, objects)
        self._base = self._exchanged(given)

    def node(self, rules: Mapping[str, Sequence[str]]) -> SchemaNode:
        """The Variant's Record candidate with the rules."""
        node = record_candidate(self._objects, list(self._held.fields))
        if rules:
            node.kw["dependentRequired"] = {name: list(rules[name]) for name in sorted(rules)}
        return node

    def _exchanged(self, rules: Mapping[str, Sequence[str]]) -> tuple[float, float]:
        bits = self._scorer.presence_bits(self._objects, self._held.required, rules, self._held.fields)
        return self._scorer.model_bits(self.node(rules)), bits

    def with_rule(self, antecedent: str, consequent: str) -> tuple[SchemaNode, Score]:
        return self.with_rules({**self._given, antecedent: tuple(sorted({*self._given.get(antecedent, ()), consequent}))})

    def with_rules(self, rules: Mapping[str, Sequence[str]]) -> tuple[SchemaNode, Score]:
        """The subschema with these ``dependentRequired`` entries in place of the given ones, and its score."""
        model, data = self._exchanged(rules)
        base = self.without
        score = dataclasses.replace(base, model_bits=base.model_bits + (model - self._base[0]), data_bits=base.data_bits + (data - self._base[1]))
        return self.node(rules), score


def select(candidates: Sequence[Pair], held: Presence, variant: View, given: Mapping[str, Sequence[str]], ctx: InferenceContext) -> list[Rule]:
    """The candidates to express, each judged on its own against the subschema without it."""
    if not candidates:
        return []
    engine = ctx.engine
    assert engine is not None
    objects = variant.of_type(JType.OBJECT)
    mdl = ctx.enabled(MDL_TECHNIQUE)
    scores = RuleScores(objects, held, given, ctx) if mdl else None
    least = None if mdl else float(ctx.thresholds.read(MIN_CONFIDENCE))
    counts = dict(zip(held.fields, held.counts, strict=True))
    selected = []
    for antecedent, consequent in candidates:
        count = counts[antecedent]
        details: dict[str, Any] = {"variant": held.variant, "antecedent": antecedent, "consequent": consequent, "support_count": count}
        if scores is not None:
            node, score = scores.with_rule(antecedent, consequent)
            offered = [Candidate(TECHNIQUE, (0,), node, RULE, score=score), Candidate(None, (1,), scores.without_node, NO_RULE, score=scores.without)]
            confidence = None
        else:
            # Every antecedent object holds the consequent, so the share that does is count of count.
            confidence = laplace(count, count)
            details.update(rule_confidence=confidence, threshold={"name": MIN_CONFIDENCE, "value": least})
            assert least is not None
            offered = [Candidate(None, (1,), None, NO_RULE)]
            if confidence >= least:
                offered.insert(0, Candidate(TECHNIQUE, (0,), None, RULE, cutoff=Cutoff(MIN_CONFIDENCE, value=least)))
        decision = engine.resolve(DecisionPoint(KIND, variant.path, details), offered, objects)
        if decision.outcome == RULE:
            held_confidence = confidence if confidence is not None else decision.confidence
            assert held_confidence is not None
            selected.append(Rule(antecedent, consequent, count, held_confidence, decision))
    return selected


# --- the rules to write (9.5) --------------------------------------------------------------------


def _reach(size: int, edges: Iterable[tuple[int, int]]) -> list[int]:
    """The transitive closure: for each node, a bit mask of the nodes one or more edges lead to."""
    reach = [0] * size
    for a, b in edges:
        reach[a] |= 1 << b
    for middle in range(size):
        through, mask = reach[middle], 1 << middle
        if through:
            for a in range(size):
                if reach[a] & mask:
                    reach[a] |= through
    return reach


def _members(mask: int) -> list[int]:
    found = []
    while mask:
        low = mask & -mask
        found.append(low.bit_length() - 1)
        mask ^= low
    return found


def derives(rules: Iterable[Pair], required: Iterable[str], pair: Pair) -> bool:
    """Whether the rules and the ``required`` fields imply that an object with the antecedent holds the consequent."""
    after: dict[str, list[str]] = {}
    for a, b in rules:
        after.setdefault(a, []).append(b)
    held = {pair[0], *required}
    waiting = sorted(held)
    while waiting:
        for b in after.get(waiting.pop(), ()):
            if b not in held:
                held.add(b)
                waiting.append(b)
    return pair[1] in held


def reduce_rules(selected: Iterable[Pair], required: Iterable[str] = (), given: Mapping[str, Sequence[str]] | None = None) -> list[Pair]:
    """The rules to write for the selected ones, in code-point order.

    ``required`` and the ``given`` entries of Field_Groups count as written
    already. Each maximal set of fields that all imply one another gives one
    cycle through its fields in code-point order. Between two such sets, or
    single fields, the transitive reduction remains, each edge from the
    smallest field of the one to the smallest field of the other. A rule that
    the given entries, ``required`` and the remaining rules imply is left
    out.
    """
    chosen = sorted({(a, b) for a, b in selected if a != b})
    if not chosen:
        return []
    given_pairs = sorted((a, b) for a, others in (given or {}).items() for b in others)
    names = sorted({name for pair in (*chosen, *given_pairs) for name in pair})
    number = {name: at for at, name in enumerate(names)}
    reach = _reach(len(names), [(number[a], number[b]) for a, b in (*chosen, *given_pairs)])

    smallest = []  # for each field, the smallest field of its component
    for at in range(len(names)):
        together = [other for other in _members(reach[at]) if reach[other] >> at & 1]
        smallest.append(min([at, *together]))
    components: dict[int, list[int]] = {}
    for at, first in enumerate(smallest):
        components.setdefault(first, []).append(at)
    firsts = sum(1 << first for first in components)

    remaining: set[tuple[int, int]] = set()
    after = {first: reach[first] & firsts & ~(1 << first) for first in components}
    for first, fields in components.items():
        if len(fields) > 1:
            remaining.update(zip(fields, [*fields[1:], fields[0]], strict=True))
        later = 0
        for target in _members(after[first]):
            later |= after[target]
        remaining.update((first, target) for target in _members(after[first] & ~later))

    rules = [(names[a], names[b]) for a, b in sorted(remaining)]  # the numbers are in code-point order of the names
    needed = set(required)
    if given_pairs or needed.intersection(name for rule in rules for name in rule):
        # Those the entries already there imply go first, then any that the others have come to imply through them.
        rules = [rule for rule in rules if not derives(given_pairs, needed, rule)]
        for rule in list(rules):
            rest = [other for other in rules if other != rule]
            if derives([*rest, *given_pairs], needed, rule):
                rules = rest
    return rules


def cooccurrence(variant: View, held: Presence, groups: Iterable[Sequence[str]], ctx: InferenceContext) -> list[Rule]:
    """The Co_Occurrence_Rules to write for a Variant, in code-point order; none while the Technique is not in effect.

    ``groups`` are the field sets of the selected Field_Groups, whose
    ``dependentRequired`` cliques are taken as given and not returned.
    """
    assert ctx.in_effect is not None
    if not ctx.in_effect(TECHNIQUE, KIND)[0]:
        return []
    given = given_entries(groups)
    selected = select(supported(mine(held), held, variant, ctx), held, variant, given, ctx)
    by_pair = {rule.pair: rule for rule in selected}
    rows = {name: held.bits[at].tobytes() for at, name in enumerate(held.fields)}
    emitted = []
    for antecedent, consequent in reduce_rules(by_pair, held.required, given):
        rule = by_pair.get((antecedent, consequent))
        if rule is None:
            # Fields that imply one another are held by the same objects and are judged alike, unless a given entry
            # makes one of them cheaper to extend. The rule written then says of those objects what a selected one says.
            source = next(other for other in selected if (rows[other.antecedent], rows[other.consequent]) == (rows[antecedent], rows[consequent]))
            rule = dataclasses.replace(source, antecedent=antecedent, consequent=consequent, judged_as=source.pair)
        emitted.append(rule)
    return emitted


def emit_rules(built: Built, node: SchemaNode, held: Presence, rules: Sequence[Rule]) -> None:
    """Write the rules into the Variant's ``node``: one ``dependentRequired`` entry, and one record, per antecedent.

    The record is that of the decision with the lowest Confidence among the
    entry's rules, so that the entry claims no more than its weakest rule,
    and its details list every rule. An entry a Field_Group put there keeps
    its record, with the rules added to its details.
    """
    by_antecedent: dict[str, list[Rule]] = {}
    for rule in sorted(rules, key=lambda rule: rule.pair):
        by_antecedent.setdefault(rule.antecedent, []).append(rule)
    if not by_antecedent:
        return
    entries = dict(node.kw.get("dependentRequired") or {})
    for antecedent, of_one in by_antecedent.items():
        details = {
            "variant": held.variant, "support_count": of_one[0].support,
            "rules": [
                {
                    "consequent": rule.consequent, "confidence": rule.confidence, "method": rule.decision.method,
                    **({"judged_as": list(rule.judged_as)} if rule.judged_as else {}),
                }
                for rule in of_one
            ],
        }  # fmt: skip
        before = built.records.get(ConstraintId(node.nid, "dependentRequired", antecedent))
        if before is None:
            weakest = min(of_one, key=lambda rule: (rule.confidence, rule.consequent))
            made = weakest.decision.template.record(Support(held.n, held.n), details=details)
            record: ProvenanceRecord = dataclasses.replace(made, confidence=weakest.confidence)
        else:
            record = dataclasses.replace(before, details={**before.details, "cooccurrence": details})
        entries[antecedent] = sorted({*entries.get(antecedent, ()), *(rule.consequent for rule in of_one)})
        built.record(node, "dependentRequired", record, item=antecedent)
    node.kw["dependentRequired"] = {name: entries[name] for name in sorted(entries)}


def add_dependencies(
    built: Built, node: SchemaNode, variant: View, ctx: InferenceContext, groups: Iterable[Sequence[str]] = (), index: int = 0
) -> Presence:
    """Give the Record node of one Variant its ``required`` list and its Co_Occurrence_Rules."""
    held = presence(variant, index)
    emit_required(built, node, held)
    emit_rules(built, node, held, cooccurrence(variant, held, groups, ctx))
    return held
