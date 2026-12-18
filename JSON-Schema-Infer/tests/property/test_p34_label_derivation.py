"""Property 34: Label derivation is consistent (Requirements 22.4, 22.5, 31.9).

Schemas of the supported keyword grammar, recursive ones included, are read a
second time straight from the schema document. The reference expands the
document by plain recursion, with no memory of what it has seen, collects the
schema objects that speak of each Path, and applies the sentences of 22.4 one
by one. ``derive_labels`` must give the same Paths and the same label for
every kind at each of them, ``unknown`` where no sentence applies or two
disagree.

The second test is the clause on Judgment_Call accuracy: a schema against
itself scores 1 for every kind it has a known label of, and is undefined for
the others.
"""

from __future__ import annotations

from typing import Any
from urllib.parse import unquote

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, Path, key_step
from jsinfer.core.schema_model import SchemaModel, node_from_document, split_pointer
from jsinfer.bench.metrics import judgment_accuracy
from jsinfer.config.resources import SYNTH_MAX_DEPTH, SYNTH_MAX_NODES
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, derive_labels
from tests.strategies import supported_schema_documents


def target(document: Any, reference: str) -> Any:
    here = document
    for token in split_pointer(unquote(reference[1:])):
        here = here[int(token)] if isinstance(here, list) else here[token]
    return here


def allowed(schema: dict[str, Any]) -> list[str]:
    held = schema.get("type", ["null", "boolean", "object", "array", "number", "integer", "string"])
    return held if isinstance(held, list) else [held]


def beside(schema: Any) -> list[Any]:
    """The subschemas that speak of the same value, the target of `$ref` left out."""
    if not isinstance(schema, dict):
        return []
    return [
        *schema.get("anyOf", []), *schema.get("oneOf", []), *schema.get("allOf", []),
        *([schema[name] for name in ("then", "else") if name in schema] if "if" in schema else []),
    ]  # fmt: skip


def inside(schema: Any) -> list[tuple[Any, Any]]:
    if not isinstance(schema, dict):
        return []
    found: list[tuple[Any, Any]] = []
    if "object" in allowed(schema):
        found += [(key_step(name), child) for name, child in schema.get("properties", {}).items()]
        found += [(MAPVAL_STEP, child) for child in schema.get("patternProperties", {}).values()]
        found += [(MAPVAL_STEP, schema["additionalProperties"])] if isinstance(schema.get("additionalProperties"), dict) else []
    if "array" in allowed(schema):
        found += [(ELEM_STEP, child) for child in schema.get("prefixItems", [])]
        found += [(ELEM_STEP, schema["items"])] if "items" in schema else []
    return found


def leads_to(document: Any, start: Any, goal: Any) -> bool:
    seen: list[Any] = []
    waiting = [start]
    while waiting:
        here = waiting.pop()
        if here is goal:
            return True
        if isinstance(here, dict) and not any(here is held for held in seen):
            seen.append(here)
            waiting += beside(here) + [child for _, child in inside(here)] + ([target(document, here["$ref"])] if "$ref" in here else [])
    return False


def expand(document: Any, schema: Any, path: Path, left: int, found: dict[Path, list[Any]]) -> None:
    """Collect every schema that speaks of each Path, with at most ``left`` more recursive references."""
    found.setdefault(path, [])
    if not any(schema is held for held in found[path]):
        found[path].append(schema)
    if isinstance(schema, dict) and "$ref" in schema:
        after = target(document, schema["$ref"])
        cost = 1 if leads_to(document, after, schema) else 0
        if cost <= left:
            expand(document, after, path, left - cost, found)
    for child in beside(schema):
        expand(document, child, path, left, found)
    for step, child in inside(schema):
        expand(document, child, (*path, step), left, found)


def is_object(schema: Any) -> bool:
    return isinstance(schema, dict) and (
        "object" in allowed(schema) if "type" in schema else bool({"properties", "patternProperties", "additionalProperties"} & set(schema))
    )


def has_object(document: Any, schema: Any, seen: tuple[int, ...] = ()) -> bool:
    if id(schema) in seen or not isinstance(schema, dict):
        return False
    children = beside(schema) + ([target(document, schema["$ref"])] if "$ref" in schema else [])
    return is_object(schema) or any(has_object(document, child, (*seen, id(schema))) for child in children)


def reference(document: Any, schemas: list[Any]) -> dict[str, str]:
    held = [schema for schema in schemas if isinstance(schema, dict)]
    objects = [schema for schema in held if is_object(schema)]
    records = [schema for schema in objects if "properties" in schema]
    arrays = [schema for schema in held if "array" in allowed(schema)]

    def closed_enum(schema: dict[str, Any]) -> bool:
        """Whether it declares `enum` or `const` and lets no object and no array through."""
        if "enum" not in schema and "const" not in schema:
            return False
        values = schema.get("enum", [schema.get("const")])
        containers = {"object" if isinstance(value, dict) else "array" for value in values if isinstance(value, dict | list)}
        return not containers & set(allowed(schema)) and not set(allowed(schema)) <= {"object", "array"}

    def says(*claims: tuple[str, bool]) -> str:
        made = [label for label, holds in claims if holds]
        return made[0] if len(made) == 1 else UNKNOWN

    def schema_valued(schema: dict[str, Any]) -> bool:
        return isinstance(schema.get("additionalProperties"), dict)

    return {
        "record_or_map": says(
            ("record", bool(records)),
            ("map", any("properties" not in schema and ("patternProperties" in schema or schema_valued(schema)) for schema in objects)),
        ),
        "closed_or_open_record": says(
            ("closed", any(schema.get("additionalProperties") is False for schema in records)),
            ("open", any(schema.get("additionalProperties") is True or schema_valued(schema) for schema in records)),
        ),
        "tuple_or_list": says(
            ("tuple", any("prefixItems" in schema for schema in arrays)),
            ("list", any("items" in schema and "prefixItems" not in schema for schema in arrays)),
        ),
        "closed_or_open_enum": says(
            ("closed", any(closed_enum(schema) for schema in held)),
            ("open", any(
                "type" in schema and {"string", "integer", "number"} & set(allowed(schema)) and "enum" not in schema and "const" not in schema
                for schema in held
            )),
        ),
        "merge_or_split": says(
            ("merged", len(objects) == 1),
            ("split", any(sum(has_object(document, branch) for branch in schema.get(keyword, [])) >= 2 for schema in held for keyword in ("anyOf", "oneOf"))),  # noqa: PLR2004
        ),
    }  # fmt: skip


# Feature: json-schema-inference, Property 34: Label derivation is consistent
@given(supported_schema_documents(), st.integers(0, 2))
def test_each_path_has_the_labels_the_keywords_give_it(document: Any, max_depth: int) -> None:
    found: dict[Path, list[Any]] = {}
    expand(document, document, (), max_depth, found)
    expected = {(path, kind): label for path, schemas in found.items() for kind, label in reference(document, schemas).items()}
    assert derive_labels(SchemaModel(node_from_document(document)), max_depth) == expected


# Feature: json-schema-inference, Property 34: Label derivation is consistent
@given(supported_schema_documents(), st.integers(0, 2), st.sampled_from([1, 3, 60]))
def test_a_schema_against_itself_is_right_for_every_kind_it_labels(document: Any, max_depth: int, max_paths: int) -> None:
    model = SchemaModel(node_from_document(document))
    labels = derive_labels(model, max_depth, max_paths)
    found = judgment_accuracy(model, model, {SYNTH_MAX_DEPTH: max_depth, SYNTH_MAX_NODES: max_paths})
    assert list(found) == list(JUDGMENT_CLASSES)
    for kind in JUDGMENT_CLASSES:
        known = any(label != UNKNOWN for (_, of), label in labels.items() if of == kind)
        assert found[kind] == (1.0 if known else None)
