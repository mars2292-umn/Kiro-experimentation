"""Property 54: Inclusion relation mapping (Requirements 31.7 and 31.8).

Stubs stand in for the two steps, the Kernel's inclusion check and the
counterexample search, and give a drawn answer for each direction: shown,
refuted by a value, neither, or an exception. In part of the examples
constructs from outside the Kernel_Fragment are put at drawn places of either
schema, and then one of them is named and no step runs.
"""

from __future__ import annotations

import copy
from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.core.schema_model import join_pointer, node_from_document, resolve_pointer, walk
from jsinfer.io.counterexample import Counterexample
from jsinfer.io.subschema import DEPTH, Answer, Direction, Relation, SubschemaChecker, Undecided, Unsupported
from jsinfer.kernel import adapter
from tests.strategies import comparable_schema_documents, json_values, kernel_schema_documents

OUTSIDE: list[tuple[str, Any]] = [
    ("multipleOf", 2), ("dependentSchemas", {}), ("minContains", 1), ("unevaluatedItems", False), ("contentEncoding", "base64"),
    ("$anchor", "a"), ("definitions", {}), ("dependencies", {}), ("additionalItems", True), ("nullable", True),
]  # fmt: skip
RAISES = "raises"
OUTCOMES = st.just(Answer.YES) | st.builds(Counterexample, json_values()) | st.just(None) | st.just(RAISES)
NAMES = {(True, True): "equivalent", (True, False): "subset", (False, True): "superset", (False, False): "incomparable"}


def inject(document: Any, data: st.DataObject) -> tuple[Any, set[tuple[str, str]]]:
    """The document with constructs from outside the fragment at drawn schema objects, and where they are."""
    document = copy.deepcopy(document)
    objects = [pointer for pointer, node in walk(node_from_document(document)) if node.boolean is None]
    places = data.draw(st.lists(st.tuples(st.sampled_from(objects), st.sampled_from(OUTSIDE)), max_size=3)) if objects else []
    for pointer, (keyword, value) in places:
        resolve_pointer(document, pointer)[keyword] = copy.deepcopy(value)
    return document, {(keyword, join_pointer(pointer, keyword)) for pointer, (keyword, _) in places}


def direction(outcome: Any) -> Direction:
    if outcome is Answer.YES or outcome is None:
        return Direction(outcome or Answer.UNDECIDED)
    return Direction(Answer.NO, outcome)


# Feature: json-schema-inference, Property 54: Inclusion relation mapping
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(
    inferred=kernel_schema_documents(2) | comparable_schema_documents(), truth=kernel_schema_documents(2), first=OUTCOMES, second=OUTCOMES,
    injected=st.booleans(), data=st.data(),
)  # fmt: skip
def test_the_relation_is_the_one_the_two_answers_say(inferred: Any, truth: Any, first: Any, second: Any, injected: bool, data: st.DataObject) -> None:
    placed: dict[str, set[tuple[str, str]]] = {"inferred": set(), "truth": set()}
    if injected:
        inferred, placed["inferred"] = inject(inferred, data)
        truth, placed["truth"] = inject(truth, data)
    asked: list[Any] = []
    outcomes = {"first": first, "second": second}

    def includes(left: Any, right: Any, limit: tuple[int, int]) -> bool:
        asked.append((left, right, limit))
        outcome = outcomes["first" if len(asked) == 1 else "second"]
        if outcome == RAISES:
            raise RuntimeError("why")
        return outcome is Answer.YES

    def search(left: Any, right: Any, oracle: Any, samples: int) -> Counterexample | None:
        assert samples == 11 and (left, right) == ((inferred, truth) if len(asked) == 1 else (truth, inferred))  # noqa: PLR2004
        return outcomes["first" if len(asked) == 1 else "second"]

    before = copy.deepcopy((inferred, truth))
    found = SubschemaChecker(includes, search).relation(inferred, truth, comparisons=7, samples=11)
    assert (inferred, truth) == before
    for name in ("inferred", "truth"):
        # `multipleOf` in a schema drawn for jsonsubschema is outside the fragment as well.
        outside = isinstance(found, Unsupported) and found.cause == "fragment" and found.document == name
        if placed[name] or outside:
            assert outside and not asked
            assert (found.construct, found.pointer) in placed[name] or found.construct == "multipleOf"
            return
    ours, theirs = adapter.to_root(inferred), adapter.to_root(truth)
    assert asked == [(ours, theirs, (DEPTH, 7)), (theirs, ours, (DEPTH, 7))][: 1 if first == RAISES else 2]
    if RAISES in (first, second):
        assert found == Unsupported("error", detail="RuntimeError: why")
    elif first is None or second is None:
        assert found == Undecided(direction(first), direction(second))
    else:
        assert isinstance(found, Relation) and found.name == NAMES[first is Answer.YES, second is Answer.YES]
        assert (found.inferred_in_truth, found.truth_in_inferred) == (direction(first), direction(second))
