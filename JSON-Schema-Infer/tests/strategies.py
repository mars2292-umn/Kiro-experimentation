"""Hypothesis strategies shared by the tests. Each task adds the ones its tests need.

JSON values
    ``json_values()``: every JSON type, with the numbers and strings that
    conversions get wrong (integers beyond 64 bits, ``1.0``, ``1e3``, ``-0.0``,
    astral characters, line terminators) and nesting well past the depth the
    Ingestor accepts.

Schema documents of the Kernel_Fragment
    ``kernel_schema_documents()``: Guarded documents built from every keyword
    of the fragment, with ``$defs`` and references.
    ``unsupported_schema_documents()``: a document with exactly one construct
    the Kernel cannot hold, with the pointer and construct the adapter must
    name.
    ``unguarded_schema_documents()``: a document whose unguarded references
    form a cycle, with the entry and the reference the adapter must name.
"""

from __future__ import annotations

from typing import Any

from hypothesis import strategies as st

# ---------------------------------------------------------------------------
# JSON values
# ---------------------------------------------------------------------------

_SPECIAL_STRINGS = ["", "a", "é", "😀", "\U0010ffff", "a b", " ", "\r\n", "\x00", "～", "a/b", "t~0"]
_SPECIAL_NUMBERS = [0, 1, -1, 1.0, 1e3, -0.0, 0.1, 5e-324, 1.7976931348623157e308, 2**64, -(10**40), 10**100 + 1]

json_strings = st.sampled_from(_SPECIAL_STRINGS) | st.text(st.characters(exclude_categories=["Cs"]), max_size=6)
"""Strings of Unicode scalar values, with astral characters and line terminators."""

json_numbers = (
    st.sampled_from(_SPECIAL_NUMBERS)
    | st.integers(-(2**200), 2**200)
    | st.floats(allow_nan=False, allow_infinity=False)
)
"""Finite numbers: integers of any size and floats, including those with a zero fraction."""

_scalars = st.none() | st.booleans() | json_numbers | json_strings


def _nested(children: st.SearchStrategy[Any]) -> st.SearchStrategy[Any]:
    return st.lists(children, max_size=4) | st.dictionaries(json_strings, children, max_size=4)


def _wrap(value: Any, shapes: list[str]) -> Any:
    for shape in shapes:
        value = [value] if shape == "array" else {shape: value}
    return value


def json_values(max_leaves: int = 10, max_depth: int = 30) -> st.SearchStrategy[Any]:
    """Parsed JSON documents. One in a few is wrapped in up to ``max_depth`` further levels of nesting."""
    flat = st.recursive(_scalars, _nested, max_leaves=max_leaves)
    shapes = st.lists(st.sampled_from(["array", "k", "😀"]), max_size=max_depth)
    return flat | st.builds(_wrap, flat, shapes)


# ---------------------------------------------------------------------------
# Schema documents of the Kernel_Fragment
# ---------------------------------------------------------------------------

TYPE_NAMES = ["null", "boolean", "object", "array", "number", "string", "integer"]
_DEF_NAMES = ["a", "b", "n/m", "t~", "é"]
_KEYS = st.sampled_from(["a", "b", "c", "a/b", "😀", ""])
_SMALL = json_values(max_leaves=3, max_depth=2)
_BOUNDS = st.integers(-5, 5) | st.sampled_from([0.5, -1.5, 1e3, 2**70, 1.0])
# Keywords whose subschema applies to a part of the value: a reference under
# one of them is guarded.
_GUARDS_ONE = ["additionalProperties", "items", "contains"]
_SAME_ONE = ["propertyNames", "not", "if", "then", "else"]
_SAME_MANY = ["anyOf", "oneOf", "allOf"]
_VALUE_KEYWORDS: dict[str, st.SearchStrategy[Any]] = {
    "type": st.sampled_from(TYPE_NAMES) | st.lists(st.sampled_from(TYPE_NAMES), min_size=1, max_size=3, unique=True),
    "enum": st.lists(_SMALL, max_size=3),
    "const": _SMALL,
    "format": st.sampled_from(["date", "email", "uuid", "made-up"]),
    "pattern": st.sampled_from(["^a", "[0-9]+$", "", "(", "^(?:a|b)$(?!\n)"]),
    "minimum": _BOUNDS,
    "maximum": _BOUNDS,
    "exclusiveMinimum": _BOUNDS,
    "exclusiveMaximum": _BOUNDS,
    "minLength": st.integers(0, 4),
    "maxLength": st.integers(0, 4),
    "minItems": st.integers(0, 4),
    "maxItems": st.integers(0, 4),
    "minProperties": st.integers(0, 4),
    "maxProperties": st.integers(0, 4),
    "uniqueItems": st.booleans(),
    "required": st.lists(_KEYS, max_size=3, unique=True),
    "dependentRequired": st.dictionaries(_KEYS, st.lists(_KEYS, max_size=2, unique=True), max_size=2),
    "title": json_strings,
    "description": json_strings,
    "default": _SMALL,
    "examples": st.lists(_SMALL, max_size=2),
    "deprecated": st.booleans(),
    "readOnly": st.booleans(),
    "writeOnly": st.booleans(),
    "$comment": json_strings,
    "x-provenance": _SMALL,
    "x-": _SMALL,
}
_SCHEMA_KEYWORDS = ["properties", "patternProperties", "prefixItems", *_GUARDS_ONE, *_SAME_ONE, *_SAME_MANY, "$ref"]
_ALL_KEYWORDS = st.sampled_from([*_VALUE_KEYWORDS, *_SCHEMA_KEYWORDS])


def reference(name: str) -> str:
    """The `$ref` to the `$defs` entry `name`."""
    return "#/$defs/" + name.replace("~", "~0").replace("/", "~1")


@st.composite
def _schemas(draw: st.DrawFn, lower: list[str], names: list[str], guarded: bool, depth: int) -> Any:
    """A subschema. It may refer to any entry under a guard, and to the entries of `lower` elsewhere."""
    if depth == 0 or draw(st.integers(0, 5)) == 0:
        return draw(st.booleans() | st.builds(dict))
    doc: dict[str, Any] = {}
    here = lambda: _schemas(lower, names, guarded, depth - 1)  # noqa: E731
    under = lambda: _schemas(lower, names, True, depth - 1)  # noqa: E731
    for key in draw(st.lists(_ALL_KEYWORDS, max_size=4, unique=True)):
        if key in _VALUE_KEYWORDS:
            doc[key] = draw(_VALUE_KEYWORDS[key])
        elif key == "properties":
            doc[key] = draw(st.dictionaries(_KEYS, under(), max_size=3))
        elif key == "patternProperties":
            doc[key] = draw(st.dictionaries(st.sampled_from(["^a", "b$", "", "[c-e]"]), under(), max_size=2))
        elif key == "prefixItems":
            doc[key] = draw(st.lists(under(), min_size=1, max_size=3))
        elif key in _GUARDS_ONE:
            doc[key] = draw(under())
        elif key in _SAME_ONE:
            doc[key] = draw(here())
        elif key in _SAME_MANY:
            doc[key] = draw(st.lists(here(), min_size=1, max_size=3))
        elif names if guarded else lower:  # `$ref`
            doc[key] = reference(draw(st.sampled_from(names if guarded else lower)))
    return doc


@st.composite
def kernel_schema_documents(draw: st.DrawFn, depth: int = 3) -> Any:
    """A Guarded schema document of the Kernel_Fragment: a boolean, or a schema object with its `$defs`.

    The entries are ranked in the order drawn: outside a guard an entry refers
    only to entries drawn before it, and the root schema to any entry.
    """
    names = draw(st.lists(st.sampled_from(_DEF_NAMES), max_size=3, unique=True))
    root = draw(_schemas(names, names, False, depth))
    if not isinstance(root, dict):
        return root
    if names or draw(st.booleans()):
        root["$defs"] = {name: draw(_schemas(names[:i], names, False, depth)) for i, name in enumerate(names)}
    if draw(st.booleans()):
        root["$schema"] = "https://json-schema.org/draft/2020-12/schema"
    if draw(st.booleans()):
        root["$id"] = draw(st.sampled_from(["https://example.test/schema", "urn:x"]))
    return root


# A construct the Kernel cannot hold, as (keyword, value, construct the adapter names).
_OUTSIDE = [
    ("multipleOf", 2), ("dependentSchemas", {}), ("unevaluatedProperties", False), ("minContains", 1),
    ("$anchor", "a"), ("$dynamicRef", "#x"), ("contentEncoding", "base64"), ("additionalItems", True),
    ("definitions", {}), ("markdownDescription", "m"), ("unknown", 1), ("X-upper", 1),
]  # fmt: skip
_BAD_REFERENCES = [("$ref", value) for value in ("#", "#/properties/a", "https://example.test/s", "#/$defs/missing", "a", 3)]
_BELOW_ROOT = [("$defs", {}), ("$schema", "https://json-schema.org/draft/2020-12/schema"), ("$id", "urn:x")]
_WRONG_SHAPES = [
    ("type", 3), ("type", "float"), ("type", []), ("type", ["null", "null"]), ("properties", []),
    ("required", "a"), ("required", ["a", "a"]), ("prefixItems", []), ("anyOf", []), ("oneOf", {}), ("allOf", True),
    ("enum", 5), ("format", 1), ("pattern", ["a"]), ("minimum", "1"), ("maximum", True), ("minLength", -1),
    ("maxItems", 1.5), ("uniqueItems", 1), ("dependentRequired", {"a": "b"}), ("dependentRequired", {"a": ["b", "b"]}),
    ("const", float("nan")), ("title", float("inf")),
]  # fmt: skip
_STEPS = [("items",), ("not",), ("additionalProperties",), ("properties", "p/q"), ("anyOf", "0"), ("prefixItems", "0")]


def _inside(schema: Any, step: tuple[str, ...]) -> dict[str, Any]:
    if len(step) == 1:
        return {step[0]: schema}
    return {step[0]: [schema] if step[1] == "0" else {step[1]: schema}}


@st.composite
def unsupported_schema_documents(draw: st.DrawFn) -> tuple[Any, str, str]:
    """A document with one construct outside what the Kernel holds, its JSON Pointer, and the construct."""
    below_root = draw(st.booleans())
    key, value = draw(st.sampled_from(_BELOW_ROOT if below_root else _OUTSIDE + _BAD_REFERENCES + _WRONG_SHAPES))
    steps = draw(st.lists(st.sampled_from(_STEPS), min_size=1 if below_root else 0, max_size=3))
    base = draw(_schemas([], [], False, 2))
    doc: Any = {**(base if isinstance(base, dict) else {}), key: value}
    tokens = [key]
    for step in reversed(steps):
        doc = _inside(doc, step)
        tokens = [*step, *tokens]
    pointer = "".join("/" + token.replace("~", "~0").replace("/", "~1") for token in tokens)
    return doc, pointer, key


_UNGUARDED_WRAPS = [
    lambda ref: ref,
    lambda ref: {"allOf": [ref]},
    lambda ref: {"anyOf": [True, ref]},
    lambda ref: {"oneOf": [ref, False]},
    lambda ref: {"not": ref},
    lambda ref: {"if": ref, "then": True},
    lambda ref: {"else": {"then": ref}},
    lambda ref: {"propertyNames": ref},
]


@st.composite
def unguarded_schema_documents(draw: st.DrawFn) -> tuple[Any, str, str]:
    """A document whose unguarded references form one cycle, the first entry on it by name, and that entry's target."""
    names = draw(st.lists(st.sampled_from(_DEF_NAMES), min_size=1, unique=True))
    cycle = names[: draw(st.integers(1, len(names)))]
    defs: dict[str, Any] = {name: draw(_schemas([], [], False, 1)) for name in names[len(cycle) :]}
    for i, name in enumerate(cycle):
        entry = draw(st.sampled_from(_UNGUARDED_WRAPS))({"$ref": reference(cycle[(i + 1) % len(cycle)])})
        defs[name] = {**draw(st.sampled_from([{}, {"type": "object"}, {"title": "t"}])), **entry}
    first = min(cycle)
    doc = {**draw(st.sampled_from([{}, {"items": {"$ref": reference(first)}}])), "$defs": defs}
    return doc, first, cycle[(cycle.index(first) + 1) % len(cycle)]
