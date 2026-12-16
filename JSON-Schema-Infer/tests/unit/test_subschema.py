"""The Subschema_Checker: the keyword scan, the draft-04 shim, and the checks in child processes (tasks 29.1 and 29.2)."""

from __future__ import annotations

import os
import stat
import sys
import time
from pathlib import Path
from typing import Any

import jsonschema_rs
import pytest
from hypothesis import HealthCheck, given, settings

from jsinfer.core.schema_model import node_to_document
from jsinfer.io import subschema
from jsinfer.io.subschema import (
    CheckFailure,
    Relation,
    SubprocessRunner,
    SubschemaChecker,
    Unsupported,
    to_draft_04,
    uncompared_uses,
    unsupported_uses,
)
from jsinfer.io.validator import Validator
from jsinfer.pipeline.naive_merge import naive_merge
from tests.strategies import comparable_schema_documents

DRAFT_04 = "http://json-schema.org/draft-04/schema#"
FALSE = {"not": {}}


# ---------------------------------------------------------------------------
# The scan
# ---------------------------------------------------------------------------

REFUSED: dict[str, tuple[Any, list[tuple[str, str]]]] = {
    "format": ({"properties": {"a/b": {"format": "date"}}}, [("/properties/a~1b", "format")]),
    "contains": ({"items": {"contains": True}}, [("/items", "contains")]),
    "propertyNames": ({"propertyNames": {"pattern": "a"}}, [("", "propertyNames")]),
    "if, then, else": ({"if": {}, "then": {}, "else": {}}, [("", "else"), ("", "if"), ("", "then")]),
    "dependentRequired": ({"dependentRequired": {"a": ["b"]}}, [("", "dependentRequired")]),
    "dependentSchemas": ({"dependentSchemas": {}}, [("", "dependentSchemas")]),
    "no draft-04 counterpart": ({"anyOf": [{}, {"unevaluatedProperties": False}]}, [("/anyOf/1", "unevaluatedProperties")]),
    "an unknown keyword": ({"anyOf": [{"nullable": True}]}, [("/anyOf/0", "nullable")]),
    "earlier drafts": (
        {"definitions": {}, "dependencies": {}, "additionalItems": True},
        [("", "additionalItems"), ("", "definitions"), ("", "dependencies")],
    ),
    "$schema and $id below the root": ({"not": {"$schema": "x", "$id": "y"}}, [("/not", "$id"), ("/not", "$schema")]),
    "another dialect": ({"$schema": DRAFT_04}, [("", "$schema")]),
    "a reference to itself": ({"items": {"$ref": "#"}}, [("/items", "$ref")]),
    "references in a circle": (
        {"$ref": "#/$defs/a", "$defs": {"a": {"items": {"$ref": "#/$defs/b"}}, "b": {"not": {"$ref": "#/$defs/a"}}}},
        [("/$defs/a/items", "$ref"), ("/$defs/b", "not"), ("/$defs/b/not", "$ref")],
    ),
    "a reference that is not local": ({"$ref": "https://example.test/s"}, [("", "$ref")]),
    "a reference to no schema": ({"$ref": "#/$defs", "$defs": {}}, [("", "$ref")]),
    "an enum with an object": ({"enum": [1, {}]}, [("", "enum")]),
    "a const array": ({"const": []}, [("", "const")]),
    "one boolean": ({"anyOf": [{"const": True}, {"enum": ["a", False]}, {"enum": [True, False]}]}, [("/anyOf/0", "const"), ("/anyOf/1", "enum")]),
    "not over an object keyword": ({"not": {"required": ["a"]}}, [("", "not")]),
    "not over an array keyword": ({"not": {"anyOf": [{"type": "null"}, {"allOf": [{"maxItems": 1}]}]}}, [("", "not")]),
    "not over a numeric type": ({"not": {"type": ["string", "integer"]}}, [("", "not")]),
    "not over a bound": ({"not": {"minimum": 1}}, [("", "not")]),
    "not over a number": ({"not": {"enum": ["a", 1]}}, [("", "not")]),
    "not over a reference": ({"not": {"$ref": "#/$defs/n"}, "$defs": {"n": {"type": "number"}}}, [("", "not")]),
    "two numeric branches": ({"oneOf": [{"type": "integer"}, {"type": "number"}]}, [("", "oneOf")]),
    "two branches without a type": ({"oneOf": [{"minLength": 1}, {"pattern": "a"}]}, [("", "oneOf")]),
    "multipleOf below a maximum": ({"multipleOf": 3, "maximum": 1}, [("", "multipleOf")]),
    "uniqueItems over anything": ({"uniqueItems": True}, [("", "uniqueItems")]),
    "uniqueItems over arrays": ({"uniqueItems": True, "items": {"type": ["array", "null"]}}, [("", "uniqueItems")]),
    "uniqueItems with an open position": ({"uniqueItems": True, "items": False, "prefixItems": [{}]}, [("", "uniqueItems")]),
    # What jsonsubschema forgets when it makes one schema of two.
    "two array schemas": ({"allOf": [{"type": "array", "maxItems": 1}, {"type": "array"}]}, [("", "allOf")]),
    "two object schemas": ({"type": "object", "anyOf": [{"required": ["a"]}, {"type": "null"}]}, [("", "anyOf")]),
    "keywords beside a reference": ({"$ref": "#/$defs/a", "maxItems": 2, "$defs": {"a": {"items": {"type": "null"}}}}, [("", "$ref")]),
    "two open bounds": ({"allOf": [{"exclusiveMinimum": 0}, {"type": "integer"}]}, [("", "allOf")]),
    "two Patterns": ({"allOf": [{"pattern": "^a"}, {"pattern": "b$"}]}, [("", "allOf")]),
    "a listed string and a length": ({"enum": ["a"], "allOf": [{"maxLength": 0}]}, [("", "allOf")]),
    "an object schema beside a not": ({"required": ["a"], "not": {"type": "null"}}, [("", "not")]),
    "object branches": ({"oneOf": [{"type": "object", "required": ["a"]}, {"type": "null"}]}, [("", "oneOf")]),
    "a Pattern and a length": ({"pattern": "^a", "maxLength": 1}, [("", "pattern")]),
    "an alternation outside a group": ({"pattern": "^a|b$"}, [("", "pattern")]),
    "an anchor inside": ({"pattern": "^(^a)$"}, [("", "pattern")]),
    "an end anchor inside": ({"pattern": "^(a$)"}, [("", "pattern")]),
    "an open tuple": ({"prefixItems": [{"type": "null"}], "items": {"type": "null"}}, [("", "prefixItems")]),
    "a limit at the number of names": ({"properties": {"a": {}}, "maxProperties": 1}, [("", "maxProperties")]),
}


@pytest.mark.parametrize("case", REFUSED)
def test_an_unsupported_use_is_reported_with_its_pointer_and_no_check_runs(case: str) -> None:
    document, expected = REFUSED[case]
    asked: list[Any] = []
    # One keyword may be refused for several reasons.
    checker = SubschemaChecker(lambda *given: asked.append(given) or True)  # type: ignore[func-returns-value]
    for pair, name in (((document, True), "inferred"), ((True, document), "truth")):
        found = checker.relation(*pair)
        assert isinstance(found, Unsupported) and found.cause == "keywords"
        assert list(dict.fromkeys((use.pointer, use.keyword) for use in found.uses)) == expected
        assert all(use.document == name and use.reason for use in found.uses)
        assert found.keywords == tuple(sorted({keyword for _, keyword in expected}))
    assert not asked


@pytest.mark.parametrize(
    "document",
    [
        True, False, {}, {"$schema": "https://json-schema.org/draft/2020-12/schema", "$id": "urn:x", "title": "t", "x-note": 1, "$comment": "c"},
        {"properties": {"format": {}, "if": True, "$id": {"type": "null"}}},  # names, not keywords
        {"items": {"$ref": "#/$defs/a"}, "$defs": {"a": {"$ref": "#/$defs/b%25~1"}, "b%/": {}}},
        {"not": {"type": ["string", "object"]}}, {"not": {"minLength": 2}}, {"not": {"enum": ["a", None]}}, {"not": False},
        {"oneOf": [{"type": "integer"}, {"type": "string"}, {"enum": [None]}, False, {"anyOf": [{"type": "null"}, {"type": "array"}]}]},
        {"multipleOf": 2, "minimum": 1}, {"uniqueItems": False},
        {"uniqueItems": True, "items": {"allOf": [{}, {"type": "string"}]}},
        {"uniqueItems": True, "items": False, "prefixItems": [{"enum": [1]}, {"$ref": "#/$defs/s"}], "$defs": {"s": {"type": "null"}}},
        {"allOf": [{"type": "array", "maxItems": 1}, True, {"title": "t"}]}, {"$ref": "#/$defs/o", "title": "t", "$defs": {"o": {"required": ["a"]}}},
        {"allOf": [{"type": ["object", "null"], "required": ["a"]}, {"type": ["string", "null"], "pattern": "a"}]},  # no type in common but null
        {"allOf": [{"minimum": 1}, {"maximum": 2}, {"minLength": 1}]}, {"pattern": r"^(a|b)[|^$]\|\$$"}, {"properties": {"a": {}}, "maxProperties": 2},
    ],
)  # fmt: skip
def test_a_supported_use_is_not_reported(document: Any) -> None:
    assert unsupported_uses(document) == []


INTEGER, STRING = {"type": "integer"}, {"type": "string"}
MAP = {"type": "object", "additionalProperties": INTEGER}
CLOSED = {"type": "object", "additionalProperties": False}
PATTERNS = {"type": "object", "patternProperties": {"^a": INTEGER}}


@pytest.mark.parametrize(
    ("inferred", "truth", "pointer", "keyword"),
    [
        (MAP, {"properties": {"a": STRING}}, "", "additionalProperties"),
        (MAP, CLOSED, "", "additionalProperties"),
        (MAP, {"additionalProperties": {"type": "integer", "enum": ["a"]}}, "", "additionalProperties"),
        (MAP, {"additionalProperties": {"enum": ["a"], "minLength": 3}}, "", "additionalProperties"),
        (MAP, {"additionalProperties": {"type": "array", "anyOf": [STRING, {"type": "null"}]}}, "", "additionalProperties"),
        (MAP, {"additionalProperties": {"type": "object", "not": {"type": "object"}}}, "", "additionalProperties"),
        (PATTERNS, {"properties": {"a": STRING}}, "", "patternProperties"),
        (PATTERNS, {"patternProperties": {"^ab": STRING}}, "", "patternProperties"),
        ({**PATTERNS, "properties": {"a": {}}}, PATTERNS, "", "patternProperties"),
        ({"properties": {"k": MAP}}, {"properties": {"k": CLOSED}}, "/properties/k", "additionalProperties"),
        ({"properties": {"k": MAP}}, {"additionalProperties": CLOSED}, "/properties/k", "additionalProperties"),
        ({"additionalProperties": MAP}, {"additionalProperties": CLOSED}, "/additionalProperties", "additionalProperties"),
        (
            {"patternProperties": {"^k": MAP}}, {"patternProperties": {"^k": CLOSED}},
            "/patternProperties/^k", "additionalProperties",
        ),
        ({"prefixItems": [INTEGER, MAP], "items": False}, {"items": CLOSED}, "/prefixItems/1", "additionalProperties"),
        ({"items": MAP}, {"items": CLOSED}, "/items", "additionalProperties"),
        ({"anyOf": [STRING, {"$ref": "#/$defs/m"}], "$defs": {"m": MAP}}, {"anyOf": [CLOSED, STRING]}, "/$defs/m", "additionalProperties"),
    ],
)  # fmt: skip
def test_uses_that_are_wrong_only_against_the_other_schema_are_reported(inferred: Any, truth: Any, pointer: str, keyword: str) -> None:
    for pair, name in (((inferred, truth), "inferred"), ((truth, inferred), "truth")):
        assert not unsupported_uses(pair[0]) and not unsupported_uses(pair[1])
        found = SubschemaChecker(lambda *_: pytest.fail("a check ran")).relation(*pair)
        assert isinstance(found, Unsupported) and found.cause == "keywords" and (name, pointer, keyword) in {
            (use.document, use.pointer, use.keyword) for use in found.uses
        }  # fmt: skip


def test_schemas_whose_parts_are_all_compared_are_not_reported() -> None:
    record = {"type": "object", "properties": {"a": MAP, "b": PATTERNS}, "additionalProperties": INTEGER}
    narrower = {**record, "properties": {"a": {**MAP, "minProperties": 1}, "b": PATTERNS}, "required": ["a"]}
    for one, other in (
        (record, record), (record, narrower), (MAP, {"additionalProperties": STRING}), (MAP, {"type": "object"}), (MAP, STRING),
        ({"properties": {"a": MAP, "b": CLOSED}}, {"properties": {"a": MAP, "b": CLOSED}}),  # other places of a value
        ({"prefixItems": [MAP, CLOSED], "items": False}, {"prefixItems": [MAP, CLOSED], "items": False}),
        ({"properties": {"a": INTEGER}, "additionalProperties": False}, {"properties": {"b": STRING}}),
    ):  # fmt: skip
        assert uncompared_uses(one, other) == uncompared_uses(other, one) == []
    checker = SubschemaChecker()
    assert checker.relation(record, record) is Relation.EQUIVALENT and checker.relation(narrower, record) is Relation.SUBSET


def test_both_documents_are_scanned_and_then_checked_by_the_meta_schema() -> None:
    checker = SubschemaChecker(lambda *_: True)
    found = checker.relation({"format": "date"}, {"if": {}})
    assert isinstance(found, Unsupported) and [(use.document, use.keyword) for use in found.uses] == [("inferred", "format"), ("truth", "if")]
    for document in ({"type": "float"}, {"properties": []}, {"required": ["a", "a"]}, {"items": [{}]}, 3):
        refused = checker.relation(True, document)  # type: ignore[arg-type]
        assert isinstance(refused, Unsupported) and refused.cause == "error" and refused.detail.startswith("truth: ") and not refused.uses


# ---------------------------------------------------------------------------
# The shim
# ---------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("document", "expected"),
    [
        (True, {}), (False, FALSE), ({"properties": {"a": True, "b": False}}, {"properties": {"a": {}, "b": FALSE}}),
        ({"title": "t", "x-provenance": {}, "default": 1, "type": "null", "$id": "urn:x"}, {"type": "null"}),
        ({"const": "a"}, {"enum": ["a"]}), ({"const": 1.0}, {"enum": [1]}), ({"enum": [1, 1.0, None]}, {"enum": [1, None]}), ({"enum": []}, {"allOf": [FALSE]}),
        ({"const": 1, "enum": [1, 2]}, {"enum": [1], "allOf": [{"enum": [1, 2]}]}),
        ({"enum": [True, False, 1, "a"]}, {"allOf": [{"anyOf": [{"enum": [1]}, {"enum": [True, False, "a"]}]}]}),
        ({"prefixItems": [{"const": 1}], "items": False}, {"items": [{"enum": [1]}], "additionalItems": FALSE}),
        ({"prefixItems": [True]}, {"items": [{}]}), ({"items": True}, {"items": {}}),
        ({"exclusiveMinimum": 1, "exclusiveMaximum": 2.5}, {"minimum": 1, "exclusiveMinimum": True, "maximum": 2.5, "exclusiveMaximum": True}),
        ({"minimum": 1, "exclusiveMinimum": 1}, {"minimum": 1, "exclusiveMinimum": True}), ({"minimum": 2, "exclusiveMinimum": 1}, {"minimum": 2}),
        ({"maximum": 1, "exclusiveMaximum": 2}, {"maximum": 1}), ({"maximum": 3, "exclusiveMaximum": 2}, {"maximum": 2, "exclusiveMaximum": True}),
        ({"minLength": 2.0, "multipleOf": 2.0}, {"minLength": 2, "multipleOf": 2}), ({"required": [], "uniqueItems": False}, {}),
        (
            {"$ref": "#/$defs/t~0/prefixItems/0", "allOf": [{}], "$defs": {"t~": {"prefixItems": [{"type": "null"}], "items": {"$ref": "#/$defs/u"}}, "u": {}}},
            {"allOf": [{}, {"$ref": "#/definitions/t~0/items/0"}],
             "definitions": {"t~": {"items": [{"type": "null"}], "additionalItems": {"$ref": "#/definitions/u"}}, "u": {}}},
        ),
        (
            {"items": {"$ref": "#/$defs/a/items", "minLength": 1}, "$defs": {"a": {"prefixItems": [{}], "items": {"type": "string"}}}},
            {"items": {"minLength": 1, "allOf": [{"$ref": "#/definitions/a/additionalItems"}]},
             "definitions": {"a": {"items": [{}], "additionalItems": {"type": "string"}}}},
        ),
    ],
)  # fmt: skip
def test_each_rewrite_of_the_shim(document: Any, expected: Any) -> None:
    # The scan refuses some of these; the shim does not depend on it.
    assert to_draft_04(document) == {"$schema": DRAFT_04, **expected}


VALUES: list[Any] = [
    None, True, False, 0, 1, 2, 3, -1, 0.5, 1.5, 2.5, "", "a", "b", "ab", "abc", [], [1], ["a"], [1, 1], [1, 2], [None, "a"], [1, "a", None], [[1]], [True],
    {}, {"a": 1}, {"a": "a"}, {"b": 1}, {"a": 1, "b": "x"}, {"c": None}, {"a": {"a": 1}}, {"a/b": 1}, {"": "a"}, {"ab": 1},
]  # fmt: skip


@settings(suppress_health_check=[HealthCheck.too_slow])
@given(document=comparable_schema_documents())
def test_the_shim_keeps_the_meaning_of_a_schema(document: Any) -> None:
    validator = Validator()
    compiled, rewritten = validator.compile(document), jsonschema_rs.Draft4Validator(to_draft_04(document))
    for value in VALUES:  # no float with a zero fraction: draft-04's `integer` refuses it
        assert rewritten.is_valid(value) == validator.is_valid(compiled, value), value


# ---------------------------------------------------------------------------
# The checks
# ---------------------------------------------------------------------------


def test_naive_merge_schemas_are_compared_by_the_real_checker() -> None:
    documents = [{"a": 1, "b": [1, "x"], "c": {}}, {"a": 2.5, "b": []}, [None], "s"]
    merged = node_to_document(naive_merge(documents).root)
    checker = SubschemaChecker()
    assert checker.relation(merged, node_to_document(naive_merge(documents[::-1]).root)) is Relation.EQUIVALENT
    narrower = {**merged, "required": [*merged["required"], "c"]}
    assert checker.relation(narrower, merged) is Relation.SUBSET and checker.relation(merged, narrower) is Relation.SUPERSET
    assert checker.relation({"type": "string"}, {"type": "null"}) is Relation.INCOMPARABLE


def test_each_check_runs_in_the_order_and_under_the_limit_given() -> None:
    asked: list[Any] = []

    def runner(lhs: Any, rhs: Any, timeout_s: float) -> bool | CheckFailure:
        asked.append((lhs.get("type"), rhs.get("type"), timeout_s))
        return CheckFailure("error", "it broke") if timeout_s == 2 else True  # noqa: PLR2004

    checker = SubschemaChecker(runner)
    checker.relation({"type": "null"}, {"type": "string"})
    assert asked == [("null", "string", 30.0), ("string", "null", 30.0)]
    asked.clear()
    assert checker.relation({"type": "null"}, {"type": "string"}, 2) == Unsupported("error", "it broke")
    assert asked == [("null", "string", 2)]  # the other check is skipped
    for refused in (0, -1, float("inf"), float("nan"), True):
        with pytest.raises(ValueError, match="timeout_s"):
            checker.relation(True, True, refused)


def stand_in(folder: Path, text: str) -> str:
    """A program that stands in for the interpreter."""
    program = folder / "python"
    program.write_text("#!/bin/sh\n" + text, encoding="utf-8")
    program.chmod(program.stat().st_mode | stat.S_IXUSR)
    return str(program)


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


@pytest.mark.skipif(os.name != "posix", reason="the stand-in is a shell script")
def test_a_slow_check_is_a_timeout_and_its_process_group_is_killed(tmp_path: Path) -> None:
    slow = stand_in(tmp_path, f"sleep 60 &\necho $! > '{tmp_path}/pid.part'\nmv '{tmp_path}/pid.part' '{tmp_path}/pid'\nwait\n")
    started = time.monotonic()
    found = SubschemaChecker(SubprocessRunner(slow)).relation(True, True, timeout_s=2)
    assert time.monotonic() - started < 30  # noqa: PLR2004 - what the child started is not waited for
    assert found == Unsupported("timeout", "the check took longer than 2 s")
    pid = int((tmp_path / "pid").read_text(encoding="utf-8"))
    deadline = time.monotonic() + 10
    while alive(pid) and time.monotonic() < deadline:
        time.sleep(0.05)
    assert not alive(pid)


@pytest.mark.skipif(os.name != "posix", reason="the stand-in is a shell script")
def test_a_check_that_cannot_run_or_gives_no_answer_is_reported(tmp_path: Path) -> None:
    for python in ("", str(tmp_path / "missing")):
        found = SubschemaChecker(SubprocessRunner(python)).relation(True, True)
        assert isinstance(found, Unsupported) and found.cause == "unavailable" and "cannot start" in found.detail
    found = SubschemaChecker(SubprocessRunner(stand_in(tmp_path, "exit 3\n"))).relation(True, True)
    assert found == Unsupported("error", "the check ended without an answer, with status 3")
    # An interpreter without the library: site-packages are left out.
    bare = stand_in(tmp_path, f"exec '{sys.executable}' -S -E \"$@\"\n")
    found = SubschemaChecker(SubprocessRunner(bare)).relation(True, True)
    assert isinstance(found, Unsupported) and found.cause == "unavailable" and "cannot be imported" in found.detail


def test_an_error_of_the_library_is_reported() -> None:
    # The scan refuses a `not` over an object schema, so the runner is asked directly.
    found = SubprocessRunner()({"not": {"type": "object", "required": ["a"]}}, {"type": "object"}, 30)
    assert isinstance(found, CheckFailure) and found.cause == "error" and "UnsupportedNegatedObject" in found.detail


def test_what_the_library_prints_and_a_none_answer_are_no_answer_to_the_question(monkeypatch: pytest.MonkeyPatch) -> None:
    source = subschema._CHILD.replace("from jsonsubschema import isSubschema", "isSubschema = lambda lhs, rhs: print('noise' * 50_000)")
    monkeypatch.setattr(subschema, "_CHILD", source)
    assert SubprocessRunner()({}, {}, 30) is False


def test_jsinfer_does_not_load_the_library() -> None:
    SubschemaChecker().relation(True, True)
    assert "jsonsubschema" not in sys.modules
