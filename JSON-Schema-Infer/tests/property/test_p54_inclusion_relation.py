"""Property 54: Inclusion relation mapping (Requirements 31.7 and 31.8).

A stub stands in for jsonsubschema and gives a drawn outcome for each of the
two checks: yes, no, or one of the failures. The schemas are drawn from what
the Subschema_Checker supports; in part of the examples keywords from
outside its list are put at drawn places of either schema, and then every one
of them is listed and no check is made.
"""

from __future__ import annotations

import copy
from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.core.schema_model import node_from_document, resolve_pointer, walk
from jsinfer.io.subschema import CheckFailure, Relation, SubschemaChecker, Unsupported, to_draft_04, uncompared_uses
from tests.strategies import comparable_schema_documents

OUTSIDE: list[tuple[str, Any]] = [
    ("format", "date"), ("contains", {"type": "null"}), ("propertyNames", {"maxLength": 3}), ("if", {}), ("then", False), ("else", True),
    ("dependentRequired", {"a": ["b"]}), ("dependentSchemas", {}), ("minContains", 1), ("unevaluatedItems", False), ("contentEncoding", "base64"),
    ("$anchor", "a"), ("definitions", {}), ("dependencies", {}), ("additionalItems", True), ("nullable", True),
]  # fmt: skip
FAILURES = [CheckFailure(cause, f"why: {cause}") for cause in ("error", "timeout", "unavailable")]
OUTCOMES = st.booleans() | st.sampled_from(FAILURES)


def inject(document: Any, data: st.DataObject, name: str) -> tuple[Any, list[tuple[str, str, str]]]:
    """The document with keywords from outside the list at drawn schema objects, and where they are."""
    document = copy.deepcopy(document)
    objects = [pointer for pointer, node in walk(node_from_document(document)) if node.boolean is None]
    places = data.draw(st.lists(st.tuples(st.sampled_from(objects), st.sampled_from(OUTSIDE)), max_size=3, unique_by=lambda place: (place[0], place[1][0])))
    for pointer, (keyword, value) in places:
        resolve_pointer(document, pointer)[keyword] = copy.deepcopy(value)
    return document, [(name, pointer, keyword) for pointer, (keyword, _) in places]


# Feature: json-schema-inference, Property 54: Inclusion relation mapping
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(inferred=comparable_schema_documents(), truth=comparable_schema_documents(), first=OUTCOMES, second=OUTCOMES, injected=st.booleans(), data=st.data())
def test_the_relation_is_the_one_the_two_outcomes_say(
    inferred: Any, truth: Any, first: bool | CheckFailure, second: bool | CheckFailure, injected: bool, data: st.DataObject
) -> None:  # fmt: skip
    placed: list[tuple[str, str, str]] = []
    if injected:
        if inferred is not True and inferred is not False:
            inferred, placed = inject(inferred, data, "inferred")
        if truth is not True and truth is not False:
            truth, more = inject(truth, data, "truth")
            placed += more
    asked: list[Any] = []
    outcomes = iter((first, second))

    def runner(lhs: Any, rhs: Any, timeout_s: float) -> bool | CheckFailure:
        asked.append((lhs, rhs, timeout_s))
        return next(outcomes)

    before = copy.deepcopy((inferred, truth))
    found = SubschemaChecker(runner).relation(inferred, truth, timeout_s=7)
    assert (inferred, truth) == before
    if placed:
        assert isinstance(found, Unsupported) and found.cause == "keywords" and not asked
        assert set(placed) <= {(use.document, use.pointer, use.keyword) for use in found.uses}
        assert {keyword for _, _, keyword in placed} <= set(found.keywords)
        return
    apart = uncompared_uses(inferred, truth)  # supported each by itself, not against each other
    if apart:
        assert found == Unsupported("keywords", uses=tuple(apart)) and not asked
        return
    ours, theirs = to_draft_04(inferred), to_draft_04(truth)
    failed = next((outcome for outcome in (first, second) if isinstance(outcome, CheckFailure)), None)
    assert asked == [(ours, theirs, 7), (theirs, ours, 7)][: 1 if isinstance(first, CheckFailure) else 2]
    if failed is not None:
        assert found == Unsupported(failed.cause, failed.detail)
    else:
        named = "equivalent" if first and second else "subset" if first else "superset" if second else "incomparable"
        assert isinstance(found, Relation) and found == named
