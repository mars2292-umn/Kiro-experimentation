"""Property 65: Inclusion answers hold for values (Requirements 31.7 and 36.11).

Pairs of Kernel_Fragment schemas are compared by the Subschema_Checker: a
schema and an edited copy, two unrelated schemas, two recursive ones. For
``yes``, no drawn value that the Validator accepts for the left schema is
rejected for the right one. For ``no``, the Validator confirms the
counterexample. That a ``yes`` holds is proven for the Kernel's documents
(K11); the test ties the conversion and the search to it.

About one example in sixteen also asks jsonsubschema. A pair it calls
included that stays undecided is printed, as a candidate for a rule the
Kernel lacks; one that a counterexample refutes is its own defect.
"""

from __future__ import annotations

import copy
import json
from itertools import islice
from typing import Any

from hypothesis import HealthCheck, event, given, reject, settings
from hypothesis import strategies as st

from jsinfer.core.determinism import rng
from jsinfer.core.schema_model import node_from_document, resolve_pointer, walk
from jsinfer.io.counterexample import proposals
from jsinfer.io.subschema import Answer, SubschemaChecker, Unsupported
from jsinfer.io.validator import CompileError, Validator
from tests.inclusion_crosscheck import LibraryChecker
from tests.inclusion_crosscheck import Unsupported as Refused
from tests.strategies import json_values, kernel_schema_documents

EDITS: list[tuple[str, Any]] = [
    ("type", "object"), ("type", ["string", "integer"]), ("type", ["null", "array"]), ("enum", [1, "a", None]), ("const", "a"), ("minimum", 1),
    ("maximum", 1.5), ("exclusiveMinimum", 0), ("minLength", 1), ("maxLength", 2), ("pattern", "^a"), ("format", "date"), ("minItems", 1),
    ("maxItems", 1), ("uniqueItems", True), ("items", {"type": "integer"}), ("prefixItems", [{"type": "string"}]), ("contains", {"const": 1}),
    ("required", ["a"]), ("properties", {"a": {"type": "integer"}}), ("additionalProperties", False), ("propertyNames", {"maxLength": 1}),
    ("minProperties", 1), ("maxProperties", 1), ("dependentRequired", {"a": ["b"]}), ("anyOf", [{"type": "object"}, {"minimum": 0}]),
    ("oneOf", [{"type": "string"}, {"type": "null"}]), ("allOf", [{"required": ["a"]}, {"minLength": 1}]), ("not", {"type": "null"}),
]  # fmt: skip
CHECKER, VALIDATOR = SubschemaChecker(), Validator()


@st.composite
def edited_pairs(draw: st.DrawFn) -> tuple[Any, Any]:
    """A schema and a copy in which one or two keywords are removed, added or replaced."""
    schema = draw(kernel_schema_documents())
    copied = copy.deepcopy(schema)
    for _ in range(draw(st.integers(1, 2))):
        objects = [pointer for pointer, node in walk(node_from_document(copied)) if node.boolean is None]
        if not objects:
            break
        place = resolve_pointer(copied, draw(st.sampled_from(objects)))
        removable = sorted(set(place) - {"$defs"})
        if removable and draw(st.booleans()):
            del place[draw(st.sampled_from(removable))]
        else:
            keyword, value = draw(st.sampled_from(EDITS))
            place[keyword] = copy.deepcopy(value)
    return schema, copied


@st.composite
def _recursive(draw: st.DrawFn) -> Any:
    """A list, a tree or a map of itself, under a drawn name."""
    name = draw(st.sampled_from(["t", "node"]))
    here = {"$ref": f"#/$defs/{name}"}
    leaf = draw(st.sampled_from([{"type": "integer"}, {"type": "number"}, {"type": "integer", "minimum": 0}, {"enum": [0, 1]}]))
    body = draw(st.sampled_from([
        {"type": "object", "properties": {"v": leaf, "next": here}}, {"type": "object", "properties": {"v": leaf, "kids": {"type": "array", "items": here}}},
        {"anyOf": [leaf, {"type": "array", "items": here}]}, {"anyOf": [leaf, {"type": "object", "additionalProperties": here}]},
    ]))  # fmt: skip
    needed = draw(st.sampled_from([{}, {"required": ["v"]}, {"minItems": 1}]))
    return {**here, "$defs": {name: {**body, **needed}}}


PAIRS = edited_pairs() | st.tuples(kernel_schema_documents(2), kernel_schema_documents(2)) | st.tuples(_recursive(), _recursive())


# Feature: json-schema-inference, Property 65: Inclusion answers hold for values
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(pair=PAIRS, drawn=st.lists(json_values(), max_size=10), library=st.integers(0, 15))
def test_every_answer_holds_for_values(pair: tuple[Any, Any], drawn: list[Any], library: int) -> None:
    try:
        compiled = [VALIDATOR.compile(schema) for schema in pair]
    except CompileError:  # a Pattern no engine reads: the checker reports an error
        reject()
    found = CHECKER.relation(*pair)
    assert not isinstance(found, Unsupported), found
    second = LibraryChecker().relation(*pair) if library == 0 else None
    for direction, (left, right), (accepts, judges), holds in (
        (found.inferred_in_truth, pair, compiled, ("equivalent", "subset")),
        (found.truth_in_inferred, pair[::-1], compiled[::-1], ("equivalent", "superset")),
    ):
        event(direction.answer.value)
        if direction.answer is Answer.YES:
            for value in [*drawn, *islice(proposals(left, right, VALIDATOR, rng(1, "p65")), 200)]:
                assert VALIDATOR.is_valid(judges, value) or not VALIDATOR.is_valid(accepts, value), value
        elif direction.answer is Answer.NO:
            assert direction.counterexample is not None
            value = direction.counterexample.value
            assert VALIDATOR.is_valid(accepts, value) and not VALIDATOR.is_valid(judges, value)
        if second is not None and not isinstance(second, Refused) and second in holds and direction.answer is not Answer.YES:
            event(f"jsonsubschema says included, the answer is {direction.answer.value}")
            if direction.answer is Answer.UNDECIDED:
                print("only jsonsubschema shows:", json.dumps(left), "in", json.dumps(right))
