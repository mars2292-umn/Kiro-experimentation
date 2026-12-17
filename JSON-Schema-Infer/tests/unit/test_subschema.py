"""The Subschema_Checker: three answers per direction, the relation, the limits, and what is unsupported (task 65.5)."""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path
from typing import Any

import pytest

from jsinfer.core.schema_model import node_to_document
from jsinfer.io import subschema
from jsinfer.io.counterexample import Counterexample
from jsinfer.io.subschema import Answer, Direction, Relation, SubschemaChecker, Undecided, Unsupported
from jsinfer.io.validator import Validator
from jsinfer.pipeline.naive_merge import naive_merge
from tests.conftest import REPO_ROOT

QUESTIONS = json.loads((REPO_ROOT / "tests" / "fixtures" / "inclusion" / "questions.json").read_text(encoding="utf-8"))
VALIDATOR = Validator()
CHECKER = SubschemaChecker()
INTEGER, NUMBER, STRING, NULL = ({"type": name} for name in ("integer", "number", "string", "null"))


def confirmed(direction: Direction, left: Any, right: Any) -> bool:
    """Whether the answer ``no`` has a counterexample the Validator confirms, and any other answer has none."""
    if direction.answer is not Answer.NO:
        return direction.counterexample is None
    assert direction.counterexample is not None
    value = direction.counterexample.value
    return VALIDATOR.is_valid(VALIDATOR.compile(left), value) and not VALIDATOR.is_valid(VALIDATOR.compile(right), value)


@pytest.mark.parametrize(
    ("inferred", "truth", "name"),
    [
        (INTEGER, {"type": ["integer"]}, "equivalent"), (INTEGER, NUMBER, "subset"), (NUMBER, INTEGER, "superset"), (STRING, NULL, "incomparable"),
        (True, {}, "equivalent"), (False, {"not": {}}, "equivalent"), (False, NULL, "subset"),
        ({"type": "string", "format": "date"}, STRING, "subset"),
    ],
)  # fmt: skip
def test_the_relation_of_two_schemas(inferred: Any, truth: Any, name: str) -> None:
    found = CHECKER.relation(inferred, truth)
    assert isinstance(found, Relation) and found.name == name
    assert confirmed(found.inferred_in_truth, inferred, truth) and confirmed(found.truth_in_inferred, truth, inferred)


def test_an_undecided_direction_leaves_the_answer_of_the_other() -> None:
    pattern, name = {"type": "string", "pattern": "^ab"}, {"type": "string", "pattern": "^a"}
    found = CHECKER.relation(pattern, name)  # included, but Patterns are compared by equality
    assert isinstance(found, Undecided) and found.inferred_in_truth == Direction(Answer.UNDECIDED)
    assert found.truth_in_inferred.answer is Answer.NO and confirmed(found.truth_in_inferred, name, pattern)


@pytest.mark.parametrize("question", QUESTIONS, ids=lambda q: f"{q['truth_name']}, {q['documents']} documents")
def test_the_questions_of_the_benchmark_shape_are_settled(question: dict[str, Any]) -> None:
    """The truth schemas of 12 shapes against the schemas jsinfer inferred from 30 and 300 documents of each."""
    inferred, truth = question["inferred"], question["truth"]
    found = CHECKER.relation(inferred, truth)
    assert isinstance(found, Relation)
    assert (found.inferred_in_truth.answer, found.truth_in_inferred.answer) == (question["inferred_in_truth"], question["truth_in_inferred"])
    assert confirmed(found.inferred_in_truth, inferred, truth) and confirmed(found.truth_in_inferred, truth, inferred)


def test_the_fixture_holds_48_questions() -> None:
    assert len(QUESTIONS) == 24 and len({question["truth_name"] for question in QUESTIONS}) == 12  # noqa: PLR2004


MAP = {"type": "object", "additionalProperties": INTEGER}
# Pairs for which jsonsubschema answers "holds" although a value refutes it, by the kinds (a) to (k) of the design.
KNOWN_WRONG: dict[str, tuple[Any, Any]] = {
    "(a) two numeric branches": ({"type": "number"}, {"oneOf": [INTEGER, NUMBER]}),
    "(b) one boolean": ({"type": "boolean"}, {"enum": [True]}),
    "(d) array schemas joined": ({"type": "array"}, {"allOf": [{"type": "array", "items": INTEGER}, {"type": "array", "maxItems": 3}]}),
    "(d) object schemas joined": ({"type": "object"}, {"allOf": [{"type": "object", "required": ["a"]}, {"type": "object", "minProperties": 1}]}),
    "(e) object branches": ({"type": "object"}, {"oneOf": [{"type": "object", "required": ["a"]}, NULL]}),
    "(f) a Pattern and a length": ({"type": "string", "pattern": "^a"}, {"type": "string", "pattern": "^a", "maxLength": 1}),
    "(g) an alternation outside a group": ({"type": "string", "pattern": "^a|b$"}, {"type": "string", "pattern": "^(a|b)$"}),
    "(h) a longer tuple": ({"type": "array", "prefixItems": [INTEGER, STRING], "items": False}, {"type": "array", "prefixItems": [INTEGER], "items": INTEGER}),
    "(i) as many members as names": ({"type": "object", "properties": {"a": INTEGER}, "maxProperties": 1}, {"properties": {"a": INTEGER}, "additionalProperties": False}),
    "(j) a Map against a property": (MAP, {"properties": {"a": STRING}}),
    "(j) a Map against a closed Record": (MAP, {"type": "object", "additionalProperties": False}),
    "(k) a Pattern against a property": ({"type": "object", "patternProperties": {"^a": INTEGER}}, {"properties": {"a": STRING}}),
    "(k) two Patterns": ({"patternProperties": {"^ab": INTEGER}, "additionalProperties": STRING}, {"patternProperties": {"^a": STRING}}),
}  # fmt: skip


@pytest.mark.parametrize("kind", KNOWN_WRONG)
def test_what_jsonsubschema_answers_wrongly_is_refuted(kind: str) -> None:
    left, right = KNOWN_WRONG[kind]
    found = CHECKER.relation(left, right)
    assert isinstance(found, Relation | Undecided)
    assert found.inferred_in_truth.answer is Answer.NO and confirmed(found.inferred_in_truth, left, right)


def test_a_construct_outside_the_fragment_is_named_with_its_document_and_pointer() -> None:
    inside, outside = {"type": "object"}, {"properties": {"a/b": {"multipleOf": 2}}}
    cycle = {"$ref": "#/$defs/a", "$defs": {"a": {"$ref": "#/$defs/a"}}}
    asked: list[Any] = []
    checker = SubschemaChecker(lambda *given: asked.append(given) or True)  # type: ignore[func-returns-value]
    assert checker.relation(outside, inside) == Unsupported("fragment", "inferred", "multipleOf", "/properties/a~1b/multipleOf")
    assert checker.relation(inside, outside) == Unsupported("fragment", "truth", "multipleOf", "/properties/a~1b/multipleOf")
    assert checker.relation(inside, cycle) == Unsupported("fragment", "truth", "$ref to #/$defs/a on an unguarded cycle", "/$defs/a")
    assert checker.relation(3, inside) == Unsupported("fragment", "inferred", "schema", "")  # type: ignore[arg-type]
    assert not asked


def test_an_internal_error_is_reported_and_not_raised() -> None:
    def broken(*_: Any) -> Any:
        raise RuntimeError("it broke")

    for checker in (SubschemaChecker(includes=broken), SubschemaChecker(search=broken)):
        assert checker.relation(NUMBER, INTEGER) == Unsupported("error", detail="RuntimeError: it broke")
    found = CHECKER.relation({"type": "string", "pattern": "("}, INTEGER)  # no engine compiles it, so no value can be judged
    assert isinstance(found, Unsupported) and found.cause == "error" and found.detail.startswith("CompileError")


def test_the_limits_are_passed_on_and_default_to_the_resource_parameters() -> None:
    asked: list[Any] = []
    checker = SubschemaChecker(
        lambda a, b, limit: asked.append(limit) or False,  # type: ignore[func-returns-value]
        lambda a, b, oracle, samples: asked.append((a, b, samples)) or Counterexample(0),  # type: ignore[func-returns-value]
    )
    checker.relation(INTEGER, STRING)
    assert asked == [(subschema.DEPTH, 10_000), (INTEGER, STRING, 2_000), (subschema.DEPTH, 10_000), (STRING, INTEGER, 2_000)]
    asked.clear()
    checker.relation(INTEGER, STRING, comparisons=5, samples=7)
    assert asked[:2] == [(subschema.DEPTH, 5), (INTEGER, STRING, 7)]
    for refused in (0, -1, 1.5, True):
        with pytest.raises(ValueError, match="subschema.comparisons"):
            checker.relation(True, True, comparisons=refused)  # type: ignore[arg-type]
        with pytest.raises(ValueError, match="subschema.samples"):
            checker.relation(True, True, samples=refused)  # type: ignore[arg-type]


def test_reaching_a_limit_gives_undecided() -> None:
    left, right = INTEGER, NUMBER
    for _ in range(5):
        left, right = {"type": "object", "properties": {"a": left}, "required": ["a"]}, {"type": "object", "properties": {"a": right}}
    assert isinstance(CHECKER.relation(left, right), Relation)
    found = CHECKER.relation(left, right, comparisons=3)
    assert isinstance(found, Undecided) and found.inferred_in_truth.answer is Answer.UNDECIDED and found.truth_in_inferred.answer is Answer.NO
    assert isinstance(CHECKER.relation({"type": "string", "minLength": 40}, {"type": "string", "minLength": 41}, samples=1), Undecided)


def test_schemas_nested_past_the_depth_limit_give_no_recursion_error() -> None:
    for levels in (10, 45):  # two questions per level; jsonschema-rs compiles no more than about 60
        left, right = INTEGER, NUMBER
        for _ in range(levels):
            left, right = ({"anyOf": [{"type": "object", "properties": {"a": side}}, NULL]} for side in (left, right))
        found = CHECKER.relation(left, right, samples=10)
        assert not isinstance(found, Unsupported), levels
        assert levels > 10 or found.inferred_in_truth.answer is Answer.YES  # noqa: PLR2004 - well within the limit


def test_naive_merge_schemas_are_compared() -> None:
    documents = [{"a": 1, "b": [1, "x"], "c": {}}, {"a": 2.5, "b": []}, [None], "s"]
    merged = node_to_document(naive_merge(documents).root)
    narrower = {**merged, "required": [*merged["required"], "c"]}
    names = []
    for one, other in ((merged, node_to_document(naive_merge(documents[::-1]).root)), (narrower, merged), (merged, narrower)):
        found = CHECKER.relation(one, other)
        assert isinstance(found, Relation)
        names.append(found.name)
    assert names == ["equivalent", "subset", "superset"]


def test_the_checker_works_without_jsonsubschema() -> None:
    script = (
        "import sys; sys.modules['jsonsubschema'] = None\nfrom jsinfer.io.subschema import SubschemaChecker\n"
        "print(SubschemaChecker().relation({'type': 'integer'}, {'type': 'number'}).name)"
    )
    source = str(Path(subschema.__file__).resolve().parents[2])
    done = subprocess.run([sys.executable, "-c", script], env={"PYTHONPATH": source}, capture_output=True, text=True, check=True)
    assert done.stdout.strip() == "subset"
