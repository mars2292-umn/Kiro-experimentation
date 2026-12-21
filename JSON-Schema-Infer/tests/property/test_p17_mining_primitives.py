"""Property 17: Mining primitives equal brute-force references (Requirements 5.7, 6.3, 9.3, 11.1, 12.1 to 12.4).

Each leg compares one mining primitive, on small generated inputs, with an
exhaustive reference written here from the definition. This file holds one
test; the legs are added by the tasks that build the primitives:

* LSH candidate groups (task 22), Co_Occurrence_Rule candidates (23) and
  FP-growth itemsets (43);
* Exclusion_Rule candidates (45): the maximal sets of members no object
  holds two of, over fields alone and with Field_Groups among the members;
* Key_Constraint, Reference_Constraint and Functional_Dependency candidates
  (56).

The LSH leg
    MinHash estimates the Jaccard similarity of two key sets, and LSH
    retrieves a pair only when a band of their sketches agrees, so on
    arbitrary input neither equals the exact computation. The leg makes them
    equal by construction: ``MAX_PERM`` permutations, the largest count the
    test uses, with one permutation per band, so that every pair sharing a
    key is retrieved; key sets over three keys, whose Jaccard similarities
    are 0, 1/3, 1/2, 2/3 and 1; and thresholds halfway between two of those
    values, at least 1/12 from each, which is more than five standard
    errors of the estimate. The exact Jaccard similarity then stands in for
    the estimate: the retrieved pairs are the pairs that share a key (or are
    equal), and the initial groups are the connected components of the
    pairs whose exact similarity is at or above the threshold.
"""

from __future__ import annotations

import itertools
from fractions import Fraction
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.observations import build_store
from jsinfer.core.views import FlagSet, root_view
from jsinfer.deps.cooccurrence import mine
from jsinfer.deps.exclusions import maximal_cliques, members_of, never_together
from jsinfer.deps.presence import presence
from jsinfer.structure.field_groups import fpgrowth, mine_itemsets, transactions
from jsinfer.structure.variants import lsh_groups, lsh_pairs
from tests.strategies import exclusive_objects, implication_objects, key_set_collections

MAX_PERM = 1024
THRESHOLDS = [Fraction(1, 6), Fraction(5, 12), Fraction(7, 12), Fraction(5, 6)]


def jaccard(a: frozenset[str], b: frozenset[str]) -> Fraction:
    return Fraction(1) if a == b else Fraction(len(a & b), len(a | b))


def reference_groups(key_sets: list[frozenset[str]], threshold: Fraction) -> tuple[int, ...]:
    """The connected components of the pairs at or above the threshold, numbered by their smallest member."""
    group = list(range(len(key_sets)))
    changed = True
    while changed:  # relabel until no linked pair is in two groups
        changed = False
        for a in range(len(key_sets)):
            for b in range(a + 1, len(key_sets)):
                if jaccard(key_sets[a], key_sets[b]) >= threshold and group[a] != group[b]:
                    low, high = sorted((group[a], group[b]))
                    group = [low if held == high else held for held in group]
                    changed = True
    names: dict[int, int] = {}
    return tuple(names.setdefault(held, len(names)) for held in group)


def reference_rules(objects: list[dict[str, Any]]) -> list[tuple[str, str]]:
    """Every ordered pair of fields checked on every object: the consequent is optional and goes wherever the antecedent does."""
    fields = sorted({key for value in objects for key in value})
    return [
        (a, b) for a in fields for b in fields
        if a != b and not all(b in value for value in objects) and all(b in value for value in objects if a in value)
    ]  # fmt: skip


def reference_itemsets(objects: list[dict[str, Any]], min_support: int) -> list[tuple[tuple[str, ...], int]]:
    """Every non-empty set of optional fields with the objects that hold all of it, kept when they are enough.

    Descending support, then the larger set first, then code-point order of the sorted fields.
    """
    optional = sorted({key for value in objects for key in value if not all(key in other for other in objects)})
    found = []
    for size in range(1, len(optional) + 1):
        for chosen in itertools.combinations(optional, size):
            support = sum(1 for value in objects if all(key in value for key in chosen))
            if support >= min_support:
                found.append((chosen, support))
    return sorted(found, key=lambda held: (-held[1], -len(held[0]), held[0]))


def reference_exclusions(objects: list[dict[str, Any]], groups: list[tuple[str, ...]]) -> list[tuple[tuple[str, ...], ...]]:
    """Every set of two or more members no object holds two of, kept when no further member can join it.

    The members are the groups and each field in none of them; an object holds a member when it holds one of its fields.
    """
    grouped = {name for group in groups for name in group}
    members = sorted([*groups, *((name,) for name in {key for value in objects for key in value} if name not in grouped)])

    def apart(chosen: tuple[tuple[str, ...], ...]) -> bool:
        return all(sum(1 for member in chosen if any(name in value for name in member)) <= 1 for value in objects)

    sets = [chosen for size in range(2, len(members) + 1) for chosen in itertools.combinations(members, size) if apart(chosen)]
    return sorted(chosen for chosen in sets if not any(set(chosen) < set(other) for other in sets))


# Feature: json-schema-inference, Property 17: Mining primitives equal brute-force references
@given(
    key_set_collections(), st.sampled_from(THRESHOLDS), st.integers(0, 2**32 - 1), implication_objects(), st.integers(1, 4), st.integers(1, 70),
    exclusive_objects(), st.booleans(),
)  # fmt: skip
def test_mining_primitives_equal_brute_force_references(
    key_sets: list[frozenset[str]], threshold: Fraction, seed: int, objects: list[dict[str, Any]], min_support: int, most: int,
    alternatives: tuple[list[dict[str, Any]], list[tuple[str, ...]]], grouped: bool,
) -> None:  # fmt: skip
    # --- LSH candidate groups (5.7) ---
    pairs = lsh_pairs(key_sets, MAX_PERM, MAX_PERM, seed)
    exact = {(a, b): jaccard(key_sets[a], key_sets[b]) for a in range(len(key_sets)) for b in range(a + 1, len(key_sets))}
    assert [(a, b) for a, b, _ in pairs] == sorted(pair for pair, similarity in exact.items() if similarity > 0)
    assert all(abs(estimate - exact[(a, b)]) < Fraction(1, 12) for a, b, estimate in pairs)
    assert lsh_groups(key_sets, float(threshold), MAX_PERM, MAX_PERM, seed) == reference_groups(key_sets, threshold)

    # --- Co_Occurrence_Rule candidates, before the Support filter (9.3) ---
    assert mine(presence(root_view(build_store(objects, 3), FlagSet()))) == reference_rules(objects)

    # --- FP-growth itemsets over the non-base key sets (6.3) ---
    held = presence(root_view(build_store(objects, 3), FlagSet()))
    rows = transactions(held)
    assert sum(count for _, count in rows) == (len(objects) if held.optional else 0) and len({fields for fields, _ in rows}) == len(rows)
    itemsets = reference_itemsets(objects, min_support)
    assert fpgrowth(rows, min_support, 10_000) == itemsets
    assert not any(name in held.required for fields, _ in itemsets for name in fields)
    # A limit cuts the same list short, whatever the order of the rows, and the search says it was complete.
    assert mine_itemsets(rows[::-1], min_support, most) == (itemsets[:most], True)

    # --- Exclusion_Rule candidates (11.1) ---
    for held_objects, groups in ((alternatives[0], alternatives[1] if grouped else []), (objects, [])):
        # A group is a member only where its fields occur: one that no object holds a field of is none.
        groups = [group for group in groups if any(name in value for value in held_objects for name in group)]
        members = members_of(presence(root_view(build_store(held_objects, 3), FlagSet())), groups)
        cliques, complete = maximal_cliques(never_together(members))
        assert complete and [tuple(members.members[index] for index in clique) for clique in cliques] == reference_exclusions(held_objects, groups)

