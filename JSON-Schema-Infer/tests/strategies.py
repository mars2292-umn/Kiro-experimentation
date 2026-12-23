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

Collections and Schema_Models
    ``document_collections()``: small lists of documents, of one shape family
    so that inference has something to find.
    ``shared_collections()``: documents with one substructure at several
    Paths, near-duplicates of it, and recursive trees, with documents whose
    trees are deeper than every observed one.
    ``schema_models()``: Schema_Models in the supported keyword grammar, with
    every form of local ``$ref`` (``#``, a pointer into the document, a
    ``$defs`` entry), recursive ones included.
    ``kernel_models_with_values()``: a Guarded Kernel_Fragment document as a
    Schema_Model, with its document and a value that is likely accepted,
    likely rejected, or one step away from a likely accepted one.

Input trees
    ``input_trees()``: a tree of files to ingest, as a mapping from relative
    path to bytes, a symbolic link to a file, or a symbolic link to a
    directory; ``write_tree`` creates it on disk.

Schemas for the Schema_Loader
    ``older_draft_schemas()``: a schema of draft-04, draft-06, draft-07 or
    draft 2019-09 that uses what draft translation rewrites or discards.
    ``schemas_with_injections()``: a supported schema with unsupported
    constructs, unknown keywords and annotations injected at keyword
    positions, and what the loader must record for them.
    ``reordered()``: the same schema document written in another order.

Candidates for the MDL_Scorer
    ``scorer_cases()``: a Document_Collection with a schema document to score
    it under: one fitted to some of the documents and then changed, or an
    arbitrary one.

Patterns
    ``pattern_asts()``: safe regex ASTs of the Pattern_Fragment, within its
    limits and without a bounded repetition around a group that can match
    the empty string.
    ``pattern_cases()``: an AST with a string that is in its language, one
    edit away from it, or adversarial text.

Run_Configurations
    ``setting_values()``: valid values for a random subset of the settings, by
    setting name. ``run_configs()``: the configurations they resolve to.
    ``invalid_settings()``: a setting and a value it does not accept.
"""

from __future__ import annotations

from collections.abc import Iterator, Sequence
from typing import Any, Final

from hypothesis import assume
from hypothesis import strategies as st

from jsinfer.config import registry, resources
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration, default_settings
from jsinfer.core.schema_model import SchemaModel, escape_token, node_from_document, node_to_document
from jsinfer.io.subschema import Relation, RelationName, SubschemaChecker
from jsinfer.kernel import adapter
from jsinfer.pipeline.naive_merge import naive_merge
from jsinfer.values.patterns import NAMED_CLASSES, SYNTAX_CHARACTERS, Alt, Ast, CharClass, Concat, Lit, Repeat, holds_nothing, repeat
from tests.inclusion_crosscheck import LibraryChecker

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
    from urllib.parse import quote

    # A JSON Pointer in a URI fragment: `~` and `/` escaped as pointer tokens, then what a URI cannot hold percent-encoded.
    return "#/$defs/" + quote(name.replace("~", "~0").replace("/", "~1"), safe="~!$&'()*+,;=:@")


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


# ---------------------------------------------------------------------------
# Schema documents jsonsubschema can compare
# ---------------------------------------------------------------------------

_SCALAR_TYPES = ["null", "boolean", "string", "integer", "number"]
_COUNTS = st.integers(0, 3)
_LIMITS = st.sampled_from([-1, 0, 1, 2, 2.0, 1.5])


def _some(draw: st.DrawFn, keywords: dict[str, st.SearchStrategy[Any]]) -> dict[str, Any]:
    return {keyword: draw(keywords[keyword]) for keyword in draw(st.lists(st.sampled_from(sorted(keywords)), max_size=2, unique=True))}


@st.composite
def _scalar_schemas(draw: st.DrawFn, types: Sequence[str] = _SCALAR_TYPES) -> dict[str, Any]:
    name = draw(st.sampled_from(types))
    if name in ("integer", "number"):
        bounds = {"minimum": _LIMITS, "exclusiveMinimum": _LIMITS, "maximum": _LIMITS, "exclusiveMaximum": _LIMITS}
        return {"type": name, **(_some(draw, bounds) if draw(st.booleans()) else _some(draw, {"multipleOf": st.sampled_from([1, 2.0, 0.5])}))}
    if name == "string":
        lengths = {"minLength": _COUNTS, "maxLength": _COUNTS}
        patterns = {"pattern": st.sampled_from(["^a", "b$", "^ab?$", "^(?:a|b)$", "[|^]"])}
        return {"type": name, **_some(draw, lengths if draw(st.booleans()) else patterns)}
    return {"type": name}


_LISTED = st.lists(st.sampled_from([None, 0, 1, 1.0, 2, 1.5, "a", "b", ""]), min_size=1, max_size=3, unique_by=lambda value: (type(value) is str, value))


@st.composite
def _comparable(draw: st.DrawFn, names: list[str], depth: int) -> Any:
    """A schema in which the scan of ``tests.inclusion_crosscheck`` finds nothing to refuse. It may refer to the entries ``names``."""
    below = lambda: _comparable(names, depth - 1)  # noqa: E731
    shapes = ["scalar", "boolean", "enum", "types", *(["ref"] if names else [])]
    shape = draw(st.sampled_from(shapes if depth == 0 else [*shapes, "object", "object", "array", "array", "tuple", "unique", "any", "all", "one", "not"]))
    if shape == "boolean":
        return draw(st.booleans())
    if shape == "enum":
        listed = draw(_LISTED)
        return draw(st.sampled_from([{"enum": listed}, {"const": listed[0]}, {"enum": [*listed, True, False]}]))
    if shape == "types":
        listed = draw(st.lists(st.sampled_from(TYPE_NAMES), min_size=1, max_size=3, unique=True))
        return {"type": listed, **_some(draw, {"minLength": _COUNTS, "minimum": _LIMITS})}
    if shape == "ref":
        return {"$ref": reference(draw(st.sampled_from(names))), **draw(st.sampled_from([{}, {"title": "t"}]))}
    if shape == "object":
        held = _some(draw, {
            "properties": st.dictionaries(_KEYS, below(), max_size=2), "patternProperties": st.dictionaries(st.sampled_from(["^a", "b$"]), below(), max_size=1),
            "additionalProperties": below(), "required": st.lists(_KEYS, max_size=2, unique=True), "minProperties": _COUNTS, "maxProperties": _COUNTS,
        })  # fmt: skip
        if "maxProperties" in held and len(held) > 1:
            held.pop("properties", None)
            held.pop("patternProperties", None)
        return {"type": "object", **held}
    if shape == "array":
        return {"type": "array", **_some(draw, {"items": below(), "minItems": _COUNTS, "maxItems": _COUNTS, "uniqueItems": st.just(False)})}
    if shape == "tuple":
        return {"type": "array", "prefixItems": draw(st.lists(below(), min_size=1, max_size=2)), "items": False, **_some(draw, {"minItems": _COUNTS})}
    if shape == "unique":
        return {"type": "array", "uniqueItems": True, "items": draw(_scalar_schemas()), **_some(draw, {"minItems": _COUNTS, "maxItems": _COUNTS})}
    if shape == "any":
        return {"anyOf": draw(st.lists(below(), min_size=1, max_size=3))}
    if shape == "all":  # schemas that say nothing beside one that may, or schemas of which nothing gets lost
        plain = st.builds(dict, type=st.lists(st.sampled_from(TYPE_NAMES), min_size=1, max_size=4, unique=True), maximum=st.sampled_from([1, 2]))
        return {"allOf": draw(st.permutations([draw(below()), True, {"title": "t"}]) | st.lists(plain, min_size=2, max_size=3))}
    if shape == "one":  # the branches accept different types, so at most one accepts numbers
        kinds = draw(st.lists(st.sampled_from(["null", "boolean", "string", "number"]), min_size=1, max_size=3, unique=True))
        return {"oneOf": [{"type": "number", "maximum": 1} if kind == "number" else draw(_scalar_schemas([kind])) for kind in kinds]}
    if shape == "not":
        return {"not": draw(_scalar_schemas(["null", "boolean", "string"]) | st.sampled_from([{"type": "object"}, {"type": "array"}, {}]))}
    return draw(_scalar_schemas())


@st.composite
def comparable_schema_documents(draw: st.DrawFn, depth: int = 2) -> Any:
    """A draft 2020-12 schema document that holds only what jsonsubschema supports, references and annotations included."""
    names = draw(st.lists(st.sampled_from(_DEF_NAMES), max_size=2, unique=True))
    root = draw(_comparable(names, depth))
    if not isinstance(root, dict):
        return root
    if names:
        root["$defs"] = {name: draw(_comparable(names[:i], 1)) for i, name in enumerate(names)}
    return {**root, **draw(st.sampled_from([{}, {"$schema": "https://json-schema.org/draft/2020-12/schema"}, {"title": "t", "x-note": 1, "$id": "urn:x"}]))}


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


def cross_check_equal(a: Any, b: Any, *, library: bool = True) -> None:
    """Assert that two schema documents accept the same values, by ways that share no code with the Inferrer.

    The Kernel's Widening check takes the change in both directions, and the Subschema_Checker reports them
    equivalent. With ``library``, so does jsonsubschema, which shares no code with the Kernel either; that takes a
    second, for its child processes.
    """
    ours, theirs = adapter.to_root(a), adapter.to_root(b)
    assert adapter.widens(ours, theirs) and adapter.widens(theirs, ours)
    found = SubschemaChecker().relation(a, b)
    assert isinstance(found, Relation) and found.name is RelationName.EQUIVALENT
    if library:
        assert LibraryChecker().relation(a, b, timeout_s=120) == "equivalent"


# ---------------------------------------------------------------------------
# Collections of documents
# ---------------------------------------------------------------------------


def _record(draw: st.DrawFn, keys: list[str], shapes: list[st.SearchStrategy[Any]]) -> dict[str, Any]:
    return {key: draw(shape) for key, shape in zip(keys, shapes, strict=True) if draw(st.integers(0, 4)) > 0}


@st.composite
def document_collections(draw: st.DrawFn, min_size: int = 1, max_size: int = 8, max_leaves: int = 6) -> list[Any]:
    """A small Document_Collection: between ``min_size`` and ``max_size`` documents.

    About half the collections are records over a few shared keys, each key
    with one family of values and present in most documents; the rest are
    arbitrary JSON values. An object never has two members with one key,
    because a document is a parsed value.
    """
    size = st.integers(min_size, max_size)
    if draw(st.booleans()):
        return draw(st.lists(json_values(max_leaves=max_leaves, max_depth=3), min_size=min_size, max_size=max_size))
    keys = draw(st.lists(_KEYS, min_size=1, max_size=4, unique=True))
    families = [st.integers(-5, 5), st.sampled_from(["a", "b", "c"]), json_numbers, json_strings, st.none() | st.booleans(),
                st.lists(st.integers(0, 3), max_size=3), st.dictionaries(_KEYS, st.integers(0, 3), max_size=2)]  # fmt: skip
    shapes = [draw(st.sampled_from(families)) for _ in keys]
    return [_record(draw, keys, shapes) for _ in range(draw(size))]


# ---------------------------------------------------------------------------
# Schema_Models
# ---------------------------------------------------------------------------


def _first_properties_key(document: dict[str, Any]) -> str | None:
    properties = document.get("properties")
    return sorted(properties)[0] if isinstance(properties, dict) and properties else None


@st.composite
def supported_schema_documents(draw: st.DrawFn, depth: int = 3) -> Any:
    """A schema document in the supported keyword grammar of the Schema_Loader.

    It is a document of ``kernel_schema_documents`` (every keyword, boolean
    schemas at every subschema position, annotations and ``x-`` keywords,
    references to ``$defs`` entries), to which the other local references are
    added: ``#``, the whole document, and ``#/properties/<name>``, a pointer
    into it. Each resolves within the document and may make it recursive.
    """
    document = draw(kernel_schema_documents(depth))
    if not isinstance(document, dict):
        return document
    if draw(st.booleans()):
        document.setdefault("properties", {})["self"] = {"$ref": "#"}
    name = _first_properties_key(document)
    if name is not None and "items" not in document and draw(st.booleans()):
        from urllib.parse import quote

        document["items"] = {"$ref": "#/properties/" + quote(escape_token(name), safe="~!$&'()*+,;=:@")}
    return document


def schema_models(depth: int = 3) -> st.SearchStrategy[SchemaModel]:
    """Fully supported Schema_Models in the supported keyword grammar."""
    return supported_schema_documents(depth).map(lambda document: SchemaModel(node_from_document(document)))


def _resolve(schema: Any, defs: dict[str, Any]) -> Any:
    """The schema a `$ref` to a `$defs` entry stands for, followed at most a few times."""
    for _ in range(4):
        if not (isinstance(schema, dict) and isinstance(schema.get("$ref"), str)):
            break
        from urllib.parse import unquote

        name = unquote(schema["$ref"].removeprefix("#/$defs/")).replace("~1", "/").replace("~0", "~")
        schema = defs.get(name, True)
    return schema


def _a_number(schema: dict[str, Any], integer: bool) -> int | float:
    low = schema.get("minimum", schema.get("exclusiveMinimum"))
    high = schema.get("maximum", schema.get("exclusiveMaximum"))
    value = low if low is not None else (high if high is not None else 0)
    if "exclusiveMinimum" in schema and value == schema["exclusiveMinimum"]:
        value += 1
    if "exclusiveMaximum" in schema and value == schema["exclusiveMaximum"]:
        value -= 1
    return int(value) if integer else value


@st.composite
def _likely_accepted(draw: st.DrawFn, schema: Any, defs: dict[str, Any], depth: int = 3) -> Any:
    """A value built to satisfy the keywords of ``schema`` that say what a value is; it need not be accepted."""
    schema = _resolve(schema, defs)
    if not isinstance(schema, dict) or depth == 0:
        return draw(st.none() | st.integers(0, 3) | st.sampled_from(["a", "ok"]))
    if "const" in schema:
        return schema["const"]
    if schema.get("enum"):
        return draw(st.sampled_from(schema["enum"]))
    for keyword in ("allOf", "anyOf", "oneOf"):
        if keyword in schema:
            return draw(_likely_accepted({**{k: v for k, v in schema.items() if k != keyword}, **_as_object(schema[keyword][0])}, defs, depth - 1))
    names = schema.get("type")
    names = [names] if isinstance(names, str) else names
    if not names:
        names = [name for name, keys in _TYPE_HINTS.items() if any(key in schema for key in keys)] or ["null"]
    kind = draw(st.sampled_from(names))
    if kind == "object":
        properties = schema.get("properties", {})
        wanted = list(dict.fromkeys([*schema.get("required", []), *sorted(properties)[: draw(st.integers(0, 2))]]))
        fill = schema.get("additionalProperties", True)
        return {key: draw(_likely_accepted(properties.get(key, fill), defs, depth - 1)) for key in wanted}
    if kind == "array":
        prefix = [draw(_likely_accepted(item, defs, depth - 1)) for item in schema.get("prefixItems", [])]
        more = max(schema.get("minItems", 0) - len(prefix), draw(st.integers(0, 1)))
        return prefix + [draw(_likely_accepted(schema.get("items", True), defs, depth - 1)) for _ in range(more)]
    if kind == "string":
        return "a" * max(schema.get("minLength", 1), 0)
    if kind in ("integer", "number"):
        return _a_number(schema, kind == "integer")
    return draw(st.booleans()) if kind == "boolean" else None


_TYPE_HINTS = {
    "object": ("properties", "required", "additionalProperties", "patternProperties", "minProperties", "dependentRequired"),
    "array": ("items", "prefixItems", "contains", "minItems", "uniqueItems"),
    "string": ("minLength", "maxLength", "pattern", "format"),
    "number": ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"),
}


def _as_object(schema: Any) -> dict[str, Any]:
    return schema if isinstance(schema, dict) else {}


@st.composite
def _one_step_away(draw: st.DrawFn, value: Any) -> Any:
    """``value`` changed in one place: a member removed or added, an element appended, or a scalar replaced."""
    replacement = draw(st.none() | st.booleans() | st.integers(-3, 3) | st.sampled_from(["", "zz", 0.5]))
    if isinstance(value, dict) and value and draw(st.booleans()):
        key = draw(st.sampled_from(sorted(value)))
        if draw(st.booleans()):
            return {k: v for k, v in value.items() if k != key}
        return {**value, key: draw(_one_step_away(value[key]))}
    if isinstance(value, dict):
        return {**value, "unexpected": replacement}
    if isinstance(value, list) and value and draw(st.booleans()):
        index = draw(st.integers(0, len(value) - 1))
        return [*value[:index], draw(_one_step_away(value[index])), *value[index + 1 :]]
    if isinstance(value, list):
        return [*value, replacement]
    return replacement


VALUE_KINDS = ("accepted", "rejected", "mutated")


@st.composite
def kernel_models_with_values(draw: st.DrawFn, depth: int = 3) -> tuple[SchemaModel, Any, Any, str]:
    """A Guarded Kernel_Fragment schema as a Schema_Model, its document, a value to check, and how the value was made.

    Every ``$ref`` of the document targets ``#/$defs/<name>`` and no schema is
    ``{"$ref": "#"}``. The value is ``accepted`` (built to fit the schema),
    ``rejected`` (any JSON value), or ``mutated`` (one step away from a value
    built to fit); the names say what is likely, not what the schema decides.
    """
    document = draw(kernel_schema_documents(depth))
    defs = document.get("$defs", {}) if isinstance(document, dict) else {}
    kind = draw(st.sampled_from(VALUE_KINDS))
    if kind == "rejected":
        value = draw(json_values(max_leaves=4, max_depth=3))
    else:
        value = draw(_likely_accepted(document, defs))
        if kind == "mutated":
            value = draw(_one_step_away(value))
    return SchemaModel(node_from_document(document)), document, value, kind


# ---------------------------------------------------------------------------
# Run_Configurations
# ---------------------------------------------------------------------------

_ORDERING_KEYS = ["", "$.created", "$.meta.ts", '$["a b"]', "$.events[*].at"]
_BUNDLES = ["bundles/default", "bundles/other", "b-123", "/abs/path/bundle", 'odd "name" é']
_PLAIN_VALUES: dict[str, st.SearchStrategy[Any]] = {
    "seed": st.integers(0, 2**63 - 1),
    "model_bundle": st.sampled_from(_BUNDLES),
    "input.unwrap_arrays": st.booleans(),
    "input.ordering_key": st.sampled_from(_ORDERING_KEYS),
    "output.inline_provenance": st.booleans(),
    "output.certify": st.booleans(),
    "corpus.exclude_ids": st.lists(st.sampled_from(["s1", "s2", "x/y", "é"]), max_size=3, unique=True),
}


def _resource_values(name: str) -> st.SearchStrategy[Any]:
    spec = resources.RESOURCES[name]
    low = 1 if spec.range[0] is None else spec.range[0]
    high = low + 10**6 if spec.range[1] is None else spec.range[1]
    return st.integers(int(low), int(high)) if spec.type is int else st.floats(low, high, allow_nan=False)


@st.composite
def setting_values(draw: st.DrawFn) -> dict[str, Any]:
    """Valid values for a random subset of the settings, by setting name.

    A Technique is switched on only when it is implemented and every
    prerequisite of it is on, so the values resolve without a problem in any
    combination with the defaults of the settings left out.
    """
    values: dict[str, Any] = {}
    for name in sorted(_PLAIN_VALUES):
        if draw(st.booleans()):
            values[name] = draw(_PLAIN_VALUES[name])
    for name in sorted(resources.RESOURCES):
        if draw(st.booleans()):
            values[name] = draw(_resource_values(name))
    # The LSH bands divide the MinHash permutations (a cross-setting check): draw the bands among the divisors.
    perm = values.get(resources.MINHASH_PERM, resources.RESOURCES[resources.MINHASH_PERM].default)
    bands = values.get(resources.LSH_BANDS, resources.RESOURCES[resources.LSH_BANDS].default)
    if perm % bands:
        values[resources.LSH_BANDS] = draw(st.sampled_from([d for d in range(1, min(perm, 4096) + 1) if perm % d == 0]))
    state = {spec.id: spec.default_enabled for spec in registry.TECHNIQUES.values()}
    for technique in registry.technique_ids():  # registration order: a prerequisite is drawn before what needs it
        spec = registry.TECHNIQUES[technique]
        allowed = spec.implemented and all(state[needed] for needed in spec.prerequisites)
        needed_by_enabled = any(technique in other.prerequisites and state[other.id] for other in registry.TECHNIQUES.values())
        if draw(st.booleans()):
            state[technique] = draw(st.booleans()) if allowed and not needed_by_enabled else (state[technique] and needed_by_enabled)
            values[TECHNIQUES_PREFIX + technique] = state[technique]
    # A prerequisite switched off after its dependent was left on by default would be refused: switch the dependent off too.
    for technique in registry.technique_ids():
        if state[technique] and not all(state[needed] for needed in registry.TECHNIQUES[technique].prerequisites):
            state[technique] = False
            values[TECHNIQUES_PREFIX + technique] = False
    return values


def run_configs() -> st.SearchStrategy[RunConfiguration]:
    """Valid Run_Configurations: random toggles, in-range Resource_Parameters, seeds, options and bundle identifiers."""
    return setting_values().map(lambda values: RunConfiguration.resolve(values))


def as_config_file(values: dict[str, Any]) -> dict[str, Any]:
    """Settings by name as the parsed configuration file that gives them.

    A name that is no setting is put where a file would hold it, so that an
    unknown setting can be injected through the file as well as through a flag.
    """
    file: dict[str, dict[str, Any]] = {}
    for name, value in values.items():
        if name in ("seed", "model_bundle", "workers"):
            file.setdefault("run", {})[name] = value
        elif name.startswith(TECHNIQUES_PREFIX):
            file.setdefault("techniques", {})[name[len(TECHNIQUES_PREFIX) :]] = value
        elif name.split(".")[0] in ("input", "output", "corpus"):
            table, key = name.split(".", 1)
            file.setdefault(table, {})[key] = value
        elif "." in name:  # a Resource_Parameter, or an unknown name that looks like one
            file.setdefault("resources", {})[name] = value
        else:  # an unknown name with no section: the `[run]` table holds the settings without one
            file.setdefault("run", {})[name] = value
    return file


_WRONG_TYPES = [None, "text", 1.5, [1], {"a": 1}]


@st.composite
def invalid_settings(draw: st.DrawFn) -> tuple[str, Any, str]:
    """A fault to inject into a configuration: a setting name, a value, and which kind of fault it is.

    ``unknown``: a setting that does not exist. ``type``: a known setting
    with a value of the wrong type. ``range``: a value of the right type
    outside the accepted range (a worker count or a sample size below 1
    among them). ``technique``: a Technique id that is not registered.
    """
    kind = draw(st.sampled_from(["unknown", "type", "range", "technique"]))
    if kind == "unknown":
        return draw(st.sampled_from(["sped", "sample.nope", "input.depth", "output.format", "minhash.perm2", "worker"])), 1, kind
    if kind == "technique":
        return TECHNIQUES_PREFIX + draw(st.sampled_from(["nope.x", "values.typo", "decide", "structure.records"])), draw(st.booleans()), kind
    if kind == "range":
        # The integer parameters with a least value and no greatest one: the message then names the least value.
        least = {name: int(spec.range[0]) for name, spec in resources.RESOURCES.items() if spec.type is int and spec.range[0] is not None and spec.range[1] is None}
        name = draw(st.sampled_from(["seed", *sorted(least)]))
        return name, draw(st.integers(-(10**6), -1 if name == "seed" else least[name] - 1)), kind
    name = draw(st.sampled_from(sorted(default_settings())))
    # None and a dict are of no setting's type; text is the type of two settings and a list that of one.
    wrong = [None, {"a": 1}, 1.5] if name in ("model_bundle", "input.ordering_key", "corpus.exclude_ids") else _WRONG_TYPES
    return name, draw(st.sampled_from(wrong)), kind


# ---------------------------------------------------------------------------
# Input trees for the Ingestor
# ---------------------------------------------------------------------------

BOM = b"\xef\xbb\xbf"
# Texts that are not accepted JSON, each on one line, so that they can also be a line of a newline-delimited file.
INVALID_DOCUMENTS = [
    b"NaN", b"[Infinity]", b"-Infinity", b'{"a": NaN}', b"/* c */ 1", b"[1,]", b'{"a": 1,}', b"'a'", b"{'a': 1}", b"1 2", b"{} {}",
    b"\xff", b'"\xc3"', b"{", b"[1", b"tru", b"01", b'{"a" 1}', b"\xef\xbb\xbf\xef\xbb\xbf1", b"x", b"\r", b"\x0c",
]  # fmt: skip
_DIRECTORIES = ["", "", "sub", "sub/deep", "Sub", ".hidden", "a b", "é"]
_STEMS = ["a", "b", "data", "Z", ".dot", "é", "a b", "x.y"]
_EXTENSIONS = [".json", ".JSON", ".Json", ".jsonl", ".JSONL", ".JsonL", ".ndjson", ".NDJSON", ".txt", ".json5", ".jsonl.bak", "", ".yaml"]
SymlinkToFile = tuple[str, str]  # ("file", relative path of the target)


def _document_text(value: Any, ensure_ascii: bool, indent: int | None) -> bytes:
    import json

    return json.dumps(value, ensure_ascii=ensure_ascii, indent=indent).encode("utf-8")


@st.composite
def _json_file(draw: st.DrawFn) -> bytes:
    """The content of a `.json` file: one document on one or several lines, sometimes invalid, sometimes an array."""
    if draw(st.integers(0, 5)) == 0:
        return draw(st.sampled_from([*INVALID_DOCUMENTS, b"", b"  \n", b"// c\n1", b"[1,\n 2,\n]", b"1\n2\n"]))
    value = draw(st.lists(json_values(max_leaves=4, max_depth=3), max_size=4) | json_values(max_leaves=6, max_depth=4))
    text = _document_text(value, draw(st.booleans()), draw(st.sampled_from([None, None, 1, 2])))
    return (BOM if draw(st.integers(0, 4)) == 0 else b"") + text + draw(st.sampled_from([b"", b"\n", b"\r\n", b"  "]))


@st.composite
def _lines_file(draw: st.DrawFn) -> bytes:
    """The content of a `.jsonl` or `.ndjson` file: documents, blank lines and invalid lines, ended by LF or CRLF."""
    lines: list[bytes] = []
    for _ in range(draw(st.integers(0, 6))):
        kind = draw(st.integers(0, 9))
        if kind <= 5:
            line = _document_text(draw(json_values(max_leaves=4, max_depth=3)), draw(st.booleans()), None)
            lines.append((BOM if draw(st.integers(0, 6)) == 0 else b"") + line)
        elif kind <= 7:
            lines.append(draw(st.sampled_from([b"", b" ", b"\t", b" \t  ", b""])))
        else:
            lines.append(draw(st.sampled_from(INVALID_DOCUMENTS)))
    out = b"".join(line + draw(st.sampled_from([b"\n", b"\r\n"])) for line in lines)
    # The last line may lack its terminator.
    return out[: -len(b"\n")] if out.endswith(b"\n") and not out.endswith(b"\r\n") and draw(st.booleans()) else out


@st.composite
def input_trees(draw: st.DrawFn) -> dict[str, Any]:
    """A tree to ingest: relative POSIX path -> bytes of a file, ("file", target) for a symbolic link to a file of
    the tree, or ("dir", target) for a symbolic link to a directory of the tree."""
    tree: dict[str, Any] = {}
    for _ in range(draw(st.integers(0, 7))):
        directory = draw(st.sampled_from(_DIRECTORIES))
        name = draw(st.sampled_from(_STEMS)) + draw(st.sampled_from(_EXTENSIONS))
        path = f"{directory}/{name}" if directory else name
        lower = name.lower()
        content = draw(_json_file()) if lower.endswith(".json") else draw(_lines_file()) if lower.endswith((".jsonl", ".ndjson")) else b"1\n"
        tree[path] = content
    kept = dict(tree)
    files = sorted(kept)
    if files and draw(st.booleans()):
        target = draw(st.sampled_from(files))
        kept[draw(st.sampled_from(["link.json", "sub/link.jsonl", "LINK.NDJSON"]))] = ("file", target)
    directories = sorted({path.rsplit("/", 1)[0] for path in files if "/" in path})
    if directories and draw(st.booleans()):
        kept[draw(st.sampled_from(["linked_dir", "sub2/linked"]))] = ("dir", draw(st.sampled_from(directories)))
    return kept


def write_tree(root: Any, tree: dict[str, Any]) -> None:
    """Create ``tree`` under the directory ``root``: the files first, then the symbolic links.

    An entry the file system cannot hold beside the others is left out: a
    file where a directory of the same name is needed, or the reverse. What
    is compared is always what is on disk.
    """
    import contextlib
    from pathlib import Path

    root = Path(root)
    root.mkdir(parents=True, exist_ok=True)
    for path in sorted(tree):
        if isinstance(tree[path], bytes):
            with contextlib.suppress(OSError):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_bytes(tree[path])
    for path in sorted(tree):
        if isinstance(tree[path], tuple):
            kind, target = tree[path]
            with contextlib.suppress(OSError):
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).symlink_to(root / target, target_is_directory=kind == "dir")


# ---------------------------------------------------------------------------
# Schemas for the Schema_Loader
# ---------------------------------------------------------------------------

OLDER_DRAFT_URIS = {
    "draft-04": "http://json-schema.org/draft-04/schema#",
    "draft-06": "http://json-schema.org/draft-06/schema#",
    "draft-07": "http://json-schema.org/draft-07/schema#",
    "2019-09": "https://json-schema.org/draft/2019-09/schema",
}
_OLD_NAMES = st.sampled_from(["a", "b", "c"])
_OLD_FORMATS = ["email", "ipv4", "ipv6", "date-time", "hostname", "uri"]  # defined by every draft


@st.composite
def _older_schema(draw: st.DrawFn, draft: str, definitions: list[str], depth: int) -> Any:
    """A schema object of an older draft, written with that draft's own keywords only."""
    schema: dict[str, Any] = {}
    sub = lambda: _older_schema(draft, definitions, depth - 1) if depth > 0 else st.just({})  # noqa: E731
    reference = definitions and depth > 0 and draw(st.integers(0, 4)) == 0
    for key in draw(st.lists(st.sampled_from(_OLDER_KEYS), max_size=4, unique=True)):
        if key == "type":
            schema[key] = draw(st.sampled_from(TYPE_NAMES) | st.lists(st.sampled_from(TYPE_NAMES), min_size=1, max_size=3, unique=True))
        elif key == "enum":
            schema[key] = draw(st.lists(st.none() | st.booleans() | st.integers(-2, 2) | st.sampled_from(["a", "b"]), min_size=1, max_size=3, unique_by=repr))
        elif key in ("minimum", "maximum"):
            schema[key] = draw(st.integers(-3, 3) | st.sampled_from([0.5, -1.5]))
            flag = "exclusiveMinimum" if key == "minimum" else "exclusiveMaximum"
            if draft == "draft-04" and draw(st.booleans()):
                schema[flag] = draw(st.booleans())  # the draft-04 boolean flag beside its bound
            elif draft != "draft-04" and draw(st.integers(0, 3)) == 0:
                schema[flag] = draw(st.integers(-3, 3))
        elif key in ("minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties"):
            schema[key] = draw(st.integers(0, 3))
        elif key == "pattern":
            schema[key] = draw(st.sampled_from(["^a", "b$", "[0-9]"]))
        elif key == "format":
            schema[key] = draw(st.sampled_from(_OLD_FORMATS))
        elif key == "uniqueItems":
            schema[key] = draw(st.booleans())
        elif key == "required":
            schema[key] = draw(st.lists(_OLD_NAMES, min_size=1, max_size=2, unique=True))  # draft-04 forbids an empty list
        elif key == "properties":
            schema[key] = draw(st.dictionaries(_OLD_NAMES, sub(), max_size=2))
        elif key in ("additionalProperties", "not"):
            schema[key] = draw(sub())
        elif key == "items":  # a schema, or the array form with or without `additionalItems`
            if draw(st.booleans()):
                schema[key] = draw(st.lists(sub(), min_size=1, max_size=2))
                if draw(st.booleans()):
                    schema["additionalItems"] = draw(sub() | st.booleans())
            else:
                schema[key] = draw(sub())
                if draw(st.integers(0, 2)) == 0:
                    schema["additionalItems"] = draw(st.booleans())  # ignored: `items` is not in array form
        elif key == "additionalItems":
            if "items" not in schema:
                schema[key] = draw(st.booleans())  # ignored: there is no array-form `items`
        elif key in ("allOf", "anyOf", "oneOf"):
            schema[key] = draw(st.lists(sub(), min_size=1, max_size=2))
        elif key == "dependencies":
            schema[key] = draw(st.dictionaries(_OLD_NAMES, st.lists(_OLD_NAMES, min_size=1, max_size=2, unique=True), min_size=1, max_size=2))
        elif key == "const" and draft != "draft-04":
            schema[key] = draw(st.none() | st.integers(0, 2) | st.sampled_from(["a"]))
        elif key in ("contains", "propertyNames") and draft != "draft-04":
            schema[key] = draw(sub())
        elif key == "if" and draft in ("draft-07", "2019-09"):
            schema.update({"if": draw(sub()), "then": draw(sub()), "else": draw(sub())})
    # Now and then a keyword or a Format that a later draft introduced: the declared draft ignores it.
    if draw(st.integers(0, 3)) == 0:
        keyword, value = draw(st.sampled_from(_NEWER_THAN[draft]))
        if keyword not in schema:
            schema[keyword] = value
    if reference:
        # In draft-04 to draft-07 everything beside `$ref` is ignored; in 2019-09 it applies.
        schema["$ref"] = "#/definitions/" + draw(st.sampled_from(definitions))
    return schema


_SINCE_2020 = [("prefixItems", [False]), ("prefixItems", [{"type": "null"}])]
_SINCE_2019 = [("dependentRequired", {"a": ["b"]}), ("format", "uuid"), ("format", "duration"), ("$defs", {"unused": False}), ("deprecated", True), *_SINCE_2020]
_SINCE_07 = [("if", {"type": "string"}), ("then", False), ("else", False), ("format", "iri"), ("$comment", "c"), ("readOnly", True), *_SINCE_2019]
_SINCE_06 = [("const", 1), ("contains", {"type": "string"}), ("propertyNames", {"maxLength": 0}), ("format", "json-pointer"), ("examples", [1]), *_SINCE_07]
_NEWER_THAN = {"draft-04": _SINCE_06, "draft-06": _SINCE_07, "draft-07": _SINCE_2019, "2019-09": _SINCE_2020}
_OLDER_KEYS = [
    "type", "enum", "minimum", "maximum", "minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties", "pattern", "format",
    "uniqueItems", "required", "properties", "additionalProperties", "not", "items", "items", "additionalItems", "allOf", "anyOf", "oneOf",
    "dependencies", "dependencies", "const", "contains", "propertyNames", "if",
]  # fmt: skip


@st.composite
def older_draft_schemas(draw: st.DrawFn) -> tuple[str, dict[str, Any]]:
    """A draft name and a schema that declares it, in the grammar draft translation handles.

    It uses, among the keywords the draft defines and the loader supports,
    every construct translation rewrites (`definitions`, array-form `items`,
    `additionalItems`, array-valued `dependencies`, draft-04 `id` and boolean
    exclusive bounds) or discards (`additionalItems` without array-form
    `items`, keywords beside `$ref`, and keywords and Formats that a later
    draft introduced).
    """
    draft = draw(st.sampled_from(sorted(OLDER_DRAFT_URIS)))
    names = draw(st.lists(st.sampled_from(["x", "y", "p/q"]), max_size=2, unique=True))
    definitions = [name.replace("~", "~0").replace("/", "~1") for name in names]
    schema = draw(_older_schema(draft, definitions, 2))
    schema["$schema"] = OLDER_DRAFT_URIS[draft]
    if names:
        # A definition refers only to definitions drawn before it, so no reference cycle is unguarded.
        schema["definitions"] = {name: draw(_older_schema(draft, definitions[:i], 1)) for i, name in enumerate(names)}
    if draft == "draft-04" and draw(st.booleans()):
        schema["id"] = "https://example.test/older"
    return draft, schema


def reordered(value: Any, draw: Any, keyword: str | None = None) -> Any:
    """The same schema document written in another order: the keys of every object shuffled, and the members of
    `required`, `enum`, a `type` list and each `dependentRequired` list shuffled with one of them repeated.

    ``draw`` is ``data.draw`` of a Hypothesis ``data()`` object. ``keyword`` is the keyword whose value this is.
    """
    if isinstance(value, dict):
        named = keyword in ("properties", "patternProperties", "$defs")
        keys = draw(st.permutations(sorted(value)))
        if keyword == "dependentRequired":
            return {key: _reordered_set(value[key], draw) for key in keys}
        if keyword in ("const", "default", "enum", "examples") or (keyword or "").startswith("x-"):
            return {key: value[key] for key in keys}  # a JSON value, not a schema: only its key order may change
        return {key: reordered(value[key], draw, None if named else key) for key in keys}
    if isinstance(value, list) and keyword in ("required", "enum", "type"):
        return _reordered_set(value, draw)
    if isinstance(value, list) and keyword in ("anyOf", "oneOf", "allOf", "prefixItems"):
        return [reordered(member, draw, None) for member in value]
    return value


def _reordered_set(members: list[Any], draw: Any) -> list[Any]:
    repeated = [*members, *members[:1]] if draw(st.booleans()) else list(members)
    return draw(st.permutations(repeated)) if repeated else []


# Constructs the loader supports nowhere, as (keyword, value); each is valid under the 2020-12 meta-schema.
UNSUPPORTED_CONSTRUCTS = [
    ("multipleOf", 2), ("dependentSchemas", {"a": {"required": ["b"]}}), ("unevaluatedProperties", False), ("unevaluatedItems", True),
    ("minContains", 2), ("maxContains", 3), ("contentEncoding", "base64"), ("contentMediaType", "text/plain"), ("contentSchema", {}),
    ("$dynamicRef", "#node"), ("$dynamicAnchor", "node"), ("$anchor", "here"),
]  # fmt: skip
UNKNOWN_KEYWORDS = [("markdownDescription", "m"), ("foo", 1), ("dependencies", {"k": ["j"]}), ("additionalItems", False), ("X-upper", 1), ("id", "x")]
RETAINED_KEYWORDS = [("title", "t"), ("description", "d"), ("default", {"k": 1}), ("examples", [1]), ("deprecated", True), ("readOnly", True),
                     ("writeOnly", False), ("$comment", "c"), ("x-note", {"a": [1]}), ("x-", None)]  # fmt: skip
_BAD_REFERENCES_FOR_LOADER = ["https://example.test/other.json", "other.json#/$defs/a", "#anchor", "#/$defs/no-such-entry", "#/type/0"]
SCHEMA_URIS = [None, "https://json-schema.org/draft/2020-12/schema", "http://json-schema.org/draft/2020-12/schema#", "https://example.test/dialect", "urn:x"]


def schema_object_pointers(document: Any) -> list[tuple[str, dict[str, Any]]]:
    """Every schema object of a draft 2020-12 document with its JSON Pointer: the keyword positions, not the names."""
    found: list[tuple[str, dict[str, Any]]] = []
    stack: list[tuple[str, Any]] = [("", document)]
    while stack:
        pointer, node = stack.pop()
        if not isinstance(node, dict):
            continue
        found.append((pointer, node))
        for keyword, value in node.items():
            here = f"{pointer}/{escape_token(keyword)}"
            if keyword in _GUARDS_ONE + _SAME_ONE:
                stack.append((here, value))
            elif keyword in [*_SAME_MANY, "prefixItems"] and isinstance(value, list):
                stack.extend((f"{here}/{index}", member) for index, member in enumerate(value))
            elif keyword in ("properties", "patternProperties", "$defs") and isinstance(value, dict):
                stack.extend((f"{here}/{escape_token(name)}", member) for name, member in value.items())
    return sorted(found, key=lambda entry: entry[0])


@st.composite
def schemas_with_injections(draw: st.DrawFn) -> tuple[Any, Any, list[tuple[str, str]], list[tuple[str, str]], bool]:
    """A schema with faults injected, the schema the loader must still load, and what it must record.

    Returns ``(injected, expected, unsupported, ignored, assumed)``: the
    document to load; the document of what must be loaded (the base schema
    plus the retained annotations); the sorted ``(pointer, keyword)`` records
    of unsupported constructs and of ignored keywords; and whether the
    dialect must be recorded as assumed.
    """
    import copy

    base = draw(kernel_schema_documents(2))
    if not isinstance(base, dict):
        base = {"not": base}
    base.pop("$schema", None)
    injected, expected = copy.deepcopy(base), copy.deepcopy(base)
    unsupported: list[tuple[str, str]] = []
    ignored: list[tuple[str, str]] = []
    positions = [pointer for pointer, _ in schema_object_pointers(base)]

    def at(document: Any, pointer: str) -> dict[str, Any]:
        node = document
        for token in pointer.split("/")[1:]:
            token = token.replace("~1", "/").replace("~0", "~")
            node = node[int(token)] if isinstance(node, list) else node[token]
        return node

    for _ in range(draw(st.integers(0, 5))):
        pointer = draw(st.sampled_from(positions))
        kind = draw(st.sampled_from(["unsupported", "unknown", "retained", "reference", "identifier"]))
        target = at(injected, pointer)
        if kind == "reference":
            keyword, value = "$ref", draw(st.sampled_from(_BAD_REFERENCES_FOR_LOADER))
        elif kind == "identifier":
            keyword, value = "$id", "sub/schema"
        else:
            keyword, value = draw(st.sampled_from({"unsupported": UNSUPPORTED_CONSTRUCTS, "unknown": UNKNOWN_KEYWORDS, "retained": RETAINED_KEYWORDS}[kind]))
        if keyword in target or (kind == "identifier" and pointer == ""):
            continue  # the position already holds this keyword, or `$id` at the root, which is retained
        target[keyword] = value
        record = (f"{pointer}/{escape_token(keyword)}", keyword)
        if kind == "retained":
            at(expected, pointer)[keyword] = value
        elif kind == "unknown":
            ignored.append(record)
        else:
            unsupported.append(record)
    uri = draw(st.sampled_from(SCHEMA_URIS))
    assumed = uri is None or "2020-12" not in uri
    if uri is not None:
        injected["$schema"] = uri
        if assumed:
            unsupported.append(("/$schema", "$schema"))
    return injected, expected, sorted(unsupported), sorted(ignored), assumed


# --- Candidates for the MDL_Scorer (task 19) ------------------------------------------------------


def _schema_objects(schema: Any) -> list[dict[str, Any]]:
    """Every schema object of a Naive_Merge document, the document first."""
    if not isinstance(schema, dict):
        return []
    found = [schema]
    for child in schema.get("properties", {}).values():
        found.extend(_schema_objects(child))
    found.extend(_schema_objects(schema.get("items")))
    return found


@st.composite
def _fitted_schema(draw: st.DrawFn, documents: list[Any]) -> Any:
    """The Naive_Merge schema of some of the documents, with a few of its nodes changed into other candidates."""
    chosen = [document for document in documents if draw(st.booleans())] or documents[:1]
    schema = node_to_document(naive_merge(chosen).root)
    schema.pop("$schema", None)
    for _ in range(draw(st.integers(0, 4))):
        target = draw(st.sampled_from(_schema_objects(schema)))
        change = draw(st.sampled_from(["close", "map", "tuple", "implied", "bounds", "enum", "branches", "optional", "names", "rule", "format"]))
        properties = sorted(target.get("properties", {}))
        if change == "close":
            target["additionalProperties"] = False
            if properties and draw(st.booleans()):
                del target["properties"][properties[0]]
        elif change == "map" and "properties" in target:
            del target["properties"]
            target.pop("required", None)
            target["additionalProperties"] = draw(st.sampled_from([{}, True, {"type": ["integer", "string"]}]))
            target.update(draw(st.sampled_from([{}, {"maxProperties": 2}, {"minProperties": 1, "maxProperties": 6}])))
        elif change == "tuple" and "items" in target:
            target["prefixItems"] = [target["items"], {}][: draw(st.integers(1, 2))]
            target["items"] = draw(st.sampled_from([False, {}, {"type": "integer"}]))
        elif change == "implied":
            for name in properties:
                target["properties"][name] = {}
            if "items" in target:
                target["items"] = {}
        elif change == "bounds":
            target.update(draw(st.fixed_dictionaries({}, optional={
                "minimum": st.sampled_from([0, -5, 0.5, 2**64]), "maximum": st.sampled_from([3, 255, 1e22, 2.5]), "exclusiveMinimum": st.sampled_from([0, -1]),
                "minLength": st.integers(0, 2), "maxLength": st.integers(1, 5), "minItems": st.integers(0, 2), "maxItems": st.integers(1, 3),
                "uniqueItems": st.booleans(), "contains": st.sampled_from([{"type": "integer"}, {"minimum": 1}]),
            })))  # fmt: skip
        elif change == "enum":
            target[draw(st.sampled_from(["enum", "const"]))] = draw(st.sampled_from([["a", "b", 1, None], [0, 1.0, 2, True], [[], {}, "c"]]))
            if "const" in target:
                target["const"] = target["const"][0]
        elif change == "branches":
            copy = {key: value for key, value in target.items()}
            target.clear()
            target["anyOf"] = [copy, draw(st.sampled_from([{"type": "string"}, {"type": ["integer", "null"]}, {}, False]))]
        elif change == "optional" and target.get("required"):
            target["required"] = target["required"][1:]
        elif change == "names":
            target["propertyNames"] = draw(st.sampled_from([{"maxLength": 1}, {"pattern": "^(?:[a-z]+)$(?!\\n)"}, {"enum": ["a", "b"]}, {"not": {"const": "a"}}]))
        elif change == "rule" and len(properties) >= 2:
            first, second = properties[0], properties[1]
            target["dependentRequired"] = draw(st.sampled_from([{first: [second]}, {first: [second], second: [first]}]))
        elif change == "format":
            target.update(draw(st.sampled_from([{"format": "date"}, {"format": "uuid"}, {"pattern": "^(?:[a-c]{0,3}|[0-9]+)$(?!\\n)"}, {"pattern": "^a"}])))
    return schema


@st.composite
def scorer_cases(draw: st.DrawFn) -> tuple[list[Any], Any]:
    """A Document_Collection and a schema document for the MDL_Scorer.

    Three times in four the schema is the Naive_Merge schema of some of the
    documents with a few nodes changed into the candidates the scorer
    compares (a closed Record, a Map, a Tuple, implied children, bounds, an
    enum, branches, rules), so that it accepts some rows and rejects others
    at every level. Otherwise it is an arbitrary document of the Kernel's
    fragment, which rejects most of them.
    """
    documents = draw(document_collections(max_size=8))
    if draw(st.integers(0, 3)) == 0:
        return documents, draw(kernel_schema_documents())
    return documents, draw(_fitted_schema(documents))


# --- Patterns (task 18) --------------------------------------------------------------------------

LINE_TERMINATORS = ("\n", "\r", "\r\n", "\u2028", "\u2029", "\x85", "\x0b", "\x0c")
"""What some engine, in some mode, takes for the end of a line."""

_PATTERN_LITERALS = st.sampled_from(
    [*SYNTAX_CHARACTERS, "-", "a", "b", "Z", "0", "9", " ", "_", "é", "ß", "\u0130", "\u212a", "€", "😀", "\U0010ffff", "\x00", "\t", *"\n\r\u2028\u2029"]
) | st.characters(exclude_categories=["Cs"])
"""Literal characters: every syntax character, case-folding traps, astral characters and line terminators first."""

_ASCII = st.characters(max_codepoint=0x7F)
_CLASS_MEMBERS = _ASCII | st.tuples(_ASCII, _ASCII).map(lambda pair: (min(pair), max(pair)))
_PATTERN_CLASSES = st.sampled_from(NAMED_CLASSES) | st.lists(_CLASS_MEMBERS, min_size=1, max_size=4).map(lambda members: CharClass(*members))
_BOUNDS = st.sampled_from([(0, 1), (0, None), (1, None)]) | st.tuples(st.integers(0, 4), st.integers(0, 4)).map(lambda pair: (min(pair), max(pair)))
_LARGE_BOUNDS = st.sampled_from([(1000, 1000), (0, 1000), (999, 1000), (17, 300)])
"""Counts up to the fragment's largest, for a class outside every repeated group."""


def nullable(ast: Ast) -> bool:
    """Whether the empty string is in the language of ``ast``."""
    if isinstance(ast, Lit | CharClass):
        return False
    if isinstance(ast, Concat):
        return all(nullable(part) for part in ast.parts)
    if isinstance(ast, Alt):
        return any(nullable(option) for option in ast.options)
    return ast.min == 0 or nullable(ast.inner)


@st.composite
def _repetitions(draw: st.DrawFn, children: st.SearchStrategy[Ast]) -> Ast:
    inner = draw(children)
    if isinstance(inner, CharClass):
        return Repeat(inner, *draw(_BOUNDS))
    if holds_nothing(inner):
        return inner  # the empty group takes no repetition in the fragment
    low, high = draw(_BOUNDS)
    if high is not None and nullable(inner):
        # The stated limit: no bounded repetition around a group that can match the empty string.
        low, high = draw(st.sampled_from([(0, None), (1, None)]))
    return repeat(inner, low, high)


def pattern_asts() -> st.SearchStrategy[Ast]:
    """Safe regex ASTs: every node type, groups nested a few deep, counts inside the fragment's limits.

    Under a repeated group every count is at most 4, and a large count sits
    on a class at the top of the AST, at most twice, so that member strings
    stay short enough for the backtracking engines (``backtracking_steps``).
    """
    leaves = _PATTERN_LITERALS.map(Lit) | _PATTERN_CLASSES
    small = st.recursive(
        leaves,
        lambda children: st.lists(children, max_size=4).map(lambda parts: Concat(tuple(parts)))
        | st.lists(children, min_size=1, max_size=3).map(lambda options: Alt(tuple(options)))
        | _repetitions(children),
        max_leaves=8,
    )
    large = st.builds(lambda members, bounds: Repeat(members, *bounds), _PATTERN_CLASSES, _LARGE_BOUNDS)
    with_large = st.tuples(small, large, small, st.none() | large).map(lambda parts: Concat(tuple(part for part in parts if part is not None)))
    return small | with_large | st.tuples(with_large, small).map(Alt)


def _class_characters(node: CharClass) -> st.SearchStrategy[str]:
    return st.one_of([st.integers(ord(low), ord(high)).map(chr) for low, high in node.ranges])


@st.composite
def member_strings(draw: st.DrawFn, ast: Ast) -> str:
    """A string in the language of ``ast``."""
    if isinstance(ast, Lit):
        return ast.char
    if isinstance(ast, CharClass):
        return draw(_class_characters(ast))
    if isinstance(ast, Concat):
        return "".join(draw(member_strings(part)) for part in ast.parts)
    if isinstance(ast, Alt):
        return draw(member_strings(draw(st.sampled_from(ast.options))))
    high = ast.min + 3 if ast.max is None else ast.max
    count = draw(st.sampled_from([ast.min, high]) | st.integers(ast.min, high))
    return "".join(draw(member_strings(ast.inner)) for _ in range(count))


_ADVERSARIAL_TEXT = st.text(
    st.sampled_from([*"".join(LINE_TERMINATORS), "a", "A", "0", "é", "😀", "\U0010ffff", "\x00", " ", *SYNTAX_CHARACTERS]) | st.characters(exclude_categories=["Cs"]),
    max_size=6,
)


BACKTRACKING_BUDGET = 50_000
"""The steps of a plain backtracking search a generated Pattern may take on its string."""


def backtracking_steps(ast: Ast, s: str, budget: int = BACKTRACKING_BUDGET) -> int | None:
    """The steps a backtracking search without memory takes to try every way ``ast`` matches a prefix of ``s``.

    That is the work of a backtracking regex engine when the match fails at
    the very end. ``None`` when it is more than ``budget``.
    """
    steps = 0

    def ends(node: Ast, start: int) -> Iterator[int]:
        nonlocal steps
        steps += 1
        if steps > budget:
            raise OverflowError
        if isinstance(node, Lit):
            if s.startswith(node.char, start):
                yield start + 1
        elif isinstance(node, CharClass):
            if start < len(s) and node.contains(s[start]):
                yield start + 1
        elif isinstance(node, Concat):
            yield from sequence(node.parts, 0, start)
        elif isinstance(node, Alt):
            for option in node.options:
                yield from ends(option, start)
        elif isinstance(node.inner, CharClass):
            limit = len(s) - start if node.max is None else min(node.max, len(s) - start)
            run = 0
            while run < limit and node.inner.contains(s[start + run]):
                run += 1
            steps += run
            yield from range(start + run, start + node.min - 1, -1)
        else:
            yield from rounds(node, 0, start)

    def sequence(parts: tuple[Ast, ...], index: int, start: int) -> Iterator[int]:
        if index == len(parts):
            yield start
            return
        for middle in ends(parts[index], start):
            yield from sequence(parts, index + 1, middle)

    def rounds(node: Repeat, done: int, start: int) -> Iterator[int]:
        if node.max is None or done < node.max:
            for middle in ends(node.inner, start):
                if middle > start or done < node.min:  # a round that takes nothing is made only to reach the minimum
                    yield from rounds(node, done + 1, middle)
        if done >= node.min:
            yield start

    try:
        for _ in ends(ast, 0):
            pass
    except (OverflowError, RecursionError):
        return None
    return steps


@st.composite
def pattern_cases(draw: st.DrawFn) -> tuple[Ast, str]:
    """An AST and a string: a member of its language, a member with one edit, or adversarial text.

    A case is kept only when a backtracking search finishes within
    ``BACKTRACKING_BUDGET`` steps, so that the backtracking engines answer.
    """
    ast, string = draw(_pattern_cases())
    assume(backtracking_steps(ast, string) is not None)
    return ast, string


@st.composite
def _pattern_cases(draw: st.DrawFn) -> tuple[Ast, str]:
    ast = draw(pattern_asts())
    kind = draw(st.sampled_from(["member", "terminated", "prefixed", "edited", "doubled", "text"]))
    if kind == "text":
        return ast, draw(_ADVERSARIAL_TEXT)
    member = draw(member_strings(ast))
    if kind == "terminated":
        return ast, member + draw(st.sampled_from(LINE_TERMINATORS))
    if kind == "prefixed":
        return ast, draw(st.sampled_from(LINE_TERMINATORS)) + member
    if kind == "doubled":
        return ast, member + draw(st.sampled_from(["", *LINE_TERMINATORS])) + member
    if kind == "edited" and member:
        at = draw(st.integers(0, len(member) - 1))
        replacement = draw(st.sampled_from(["", *LINE_TERMINATORS, "a", "0", "😀"]) | st.characters(exclude_categories=["Cs"]))
        return ast, member[:at] + replacement + member[at + 1 :]
    return ast, member


# --- Decision_Points for the DecisionEngine (Property 30) ---------------------------------------------------------

EXCEPTION_ENCODING = "robust.mdl_exceptions"
DECISION_PATTERNS = (None, "^(?:[0-9]+)$(?!\\n)", "^(?:[0-9]+|[a-z]+)$(?!\\n)", "^(?:a|b|c)$(?!\\n)")
"""What a `string_constraint` candidate may hold: no Pattern, or one of one, two or three alternatives."""


@st.composite
def decision_cases(draw: st.DrawFn) -> dict[str, Any]:
    """A Decision_Point for the engine, described in plain values.

    ``kind``; ``off``, the Techniques switched off; ``models``, the
    calibrated probabilities of the stub Decision_Models the bundle holds
    (``synthetic`` and ``weak``, each present or not); ``extreme``, what a
    bound's tie rule reads; and ``candidates``, each a dict with
    ``technique`` (or ``None``), ``outcome``, ``order``, the stub ``bits``
    (model, data, exception), the rows it ``rejects``, whether it is
    ``withheld``, and a ``pattern`` for a string candidate.

    Bits and order keys come from small ranges, so that equal description
    lengths, equal model bits and equal order keys are all common. At a
    Judgment_Call kind the widening candidates are the kind's two classes.
    """
    from jsinfer.learn.labels import JUDGMENT_CLASSES

    # Half of the cases are Judgment_Calls, the five kinds with a Decision_Model step.
    kind = draw(st.sampled_from(registry.decision_point_kinds()) | st.sampled_from(sorted(JUDGMENT_CLASSES)))
    serving = registry.decision_point(kind).serving
    gates = [gate for _, gate in registry.decision_point(kind).gates]
    switches = sorted({*serving, *gates, "decide.mdl", "decide.weak_supervision", EXCEPTION_ENCODING})
    off = draw(st.lists(st.sampled_from(switches), unique=True, max_size=len(switches)))
    if "decide.mdl" in off:
        off.append("structure.hybrid_record_map")  # it requires `decide.mdl`
    probability = st.sampled_from([(0.2, 0.8), (0.5, 0.5), (0.8, 0.2), (0.5, 0.5)])
    models = {trained: draw(st.none() | probability) for trained in ("synthetic", "weak")}

    def bits(bearing: bool) -> tuple[int, int, int]:
        return (draw(st.integers(0, 3)), draw(st.integers(0, 3)), draw(st.integers(0, 2)) if bearing else 0)

    def candidate(technique: str | None, outcome: Any, bearing: bool) -> dict[str, Any]:
        return {
            "technique": technique, "outcome": outcome, "order": (draw(st.integers(0, 1)), draw(st.integers(0, 1))), "bits": bits(bearing),
            "rejects": tuple(sorted(draw(st.sets(st.integers(0, 3), min_size=1, max_size=2)))) if bearing else (),
            "withheld": not bearing and draw(st.integers(0, 9)) == 0,
            "pattern": draw(st.sampled_from(DECISION_PATTERNS)) if kind == "string_constraint" else None,
        }  # fmt: skip

    producers = [technique for technique in serving if not technique.startswith("decide.dm_")]
    candidates: list[dict[str, Any]] = []
    if kind in JUDGMENT_CLASSES:
        candidates += [candidate(None, name, False) for name in JUDGMENT_CLASSES[kind]]
    else:
        fallback = {"array_pattern": "plain_array", "bound": "omit", "value_exception": "widen"}.get(kind)
        if fallback is not None and draw(st.booleans()):
            candidates.append(candidate(None, fallback, False))
        for index in range(draw(st.integers(0, 4))):
            outcome: Any = index * 2 if kind == "bound" else f"c{index}"
            candidates.append(candidate(draw(st.sampled_from([*producers, None])), outcome, False))
    for index in range(draw(st.integers(0, 2))):
        candidates.append(candidate(draw(st.sampled_from([EXCEPTION_ENCODING, *producers, None])), f"e{index}", True))
    return {"kind": kind, "off": off, "models": models, "extreme": draw(st.integers(0, 9)), "candidates": draw(st.permutations(candidates))}


# --- scalar Paths for the Value_Inferrer (Properties 22, 23, 25 and 26) --------------------------------------------

_SCALAR_FAMILIES: dict[str, st.SearchStrategy[Any]] = {
    "small integers": st.integers(-3, 12),
    "integers": st.integers(-(2**70), 2**70) | st.sampled_from([127, 128, 255, 256, -128, -129, 2**63, 2**64 - 1, 137, -137, 0]),
    "integral floats": st.sampled_from([1.0, 2.0, 1e3, -0.0, 12.0, 1e22]),
    "decimals": st.sampled_from([0.1, 0.5, 0.25, 0.1 + 0.2, -1.5, 2.75, 137.5, 1e-7, 5e-324, 1.7976931348623157e308]) | st.floats(-1e6, 1e6, allow_nan=False),
    "booleans": st.booleans(),
    "null": st.none(),
    "integer strings": st.integers(-50, 5000).map(str) | st.sampled_from(["0", "-0", "007", "+1", "1e3"]),
    "decimal strings": st.sampled_from(["0.5", "-12.250", "3.0", "1.", ".5", "10.75", "1.2.3"]),
    "boolean strings": st.sampled_from(["true", "false", "True"]),
    "dates": st.dates().map(str) | st.sampled_from(["2024-02-30", "2024-2-3"]),
    "date-times": st.sampled_from(["2024-02-29T23:59:59Z", "1999-12-31T00:00:00.5+01:00", "2024-02-29 23:59:59", "2024-02-29T23:59:59"]),
    "times": st.sampled_from(["23:59:59Z", "00:00:00.25-08:00", "24:00:00Z", "12:30"]),
    "hosts": st.sampled_from(["example.org", "www.example.org", "a.b", "alpha", "beta-2", "x", "-bad-", "a..b"]),
    "formatted": st.sampled_from(
        ["ada@example.org", "192.168.0.1", "2001:db8::1", "::1", "https://example.org/a?b=c", "urn:isbn:0451450523",
         "123e4567-e89b-12d3-a456-426614174000", "P3DT4H", "PT0S", "256.1.1.1"]
    ),  # fmt: skip
    "text": json_strings,
    # Planted string shapes, for pattern induction: one profile, a few profiles, and literals outside ASCII.
    "codes": st.builds("{}{}-{:03d}".format, st.sampled_from("ABCXYZ"), st.sampled_from("ABCXYZ"), st.integers(0, 999)),
    "identifiers": st.builds("{}{}".format, st.sampled_from(["u", "usr_", "ID"]), st.integers(0, 99999)),
    "mixed profiles": st.sampled_from(["A1", "b-2", "C_3x", "dd", "E.5", "10x", "x10", "a-b-c", "Q", "7"]) | st.builds("{}:{}".format, st.integers(0, 23), st.integers(10, 59)),
    "non-ASCII literals": st.builds("{}{}{}".format, st.sampled_from(["ñ", "é-", "日本", "\u2028", "😀", "№ "]), st.integers(0, 500), st.sampled_from(["", "x", "é"])),
}


@st.composite
def scalar_documents(draw: st.DrawFn, families: Sequence[str] | None = None) -> list[list[Any]]:
    """Documents that are arrays of scalars: the elements are the Observations of one scalar Path.

    The values come from a small pool drawn from one to three families
    (numbers of each kind, booleans, null, strings that encode a Latent_Type
    or satisfy a Format, near misses of both, and arbitrary text), so that
    one Path often holds a single kind of value, values repeat within and
    across documents, and ``1`` meets ``1.0``. One collection in a few has a
    single document, and one in a few holds every value once.
    """
    names = draw(st.lists(st.sampled_from(sorted(families or _SCALAR_FAMILIES)), min_size=1, max_size=3, unique=True))
    pool = draw(st.lists(st.one_of([_SCALAR_FAMILIES[name] for name in names]), min_size=1, max_size=6))
    if draw(st.integers(0, 4)) == 0:
        pool += [1, 1.0, 2.0, 2]
    if draw(st.integers(0, 5)) == 0:  # every value once
        return [[value] for value in pool] if draw(st.booleans()) else [list(pool)]
    n_documents = draw(st.integers(1, 6))
    return [draw(st.lists(st.sampled_from(pool), max_size=5)) for _ in range(n_documents)]


VALUE_TECHNIQUES = ("values.latent_type", "values.format", "values.pattern", "values.enum_estimation", "values.bounds")


MDL_OFF: Final = {f"techniques.{name}": False for name in ("decide.mdl", *registry.requiring("decide.mdl"))}
"""The settings that switch description-length selection off, with the Techniques that may not stay on without it (28.8)."""


@st.composite
def value_technique_states(draw: st.DrawFn) -> dict[str, bool]:
    """A state of the five value Techniques, as settings."""
    return {f"techniques.{technique}": draw(st.booleans()) for technique in VALUE_TECHNIQUES}


_KEY_FAMILIES: dict[str, st.SearchStrategy[str]] = {
    "identifiers": st.builds("k{:04d}".format, st.integers(0, 9999)),
    "codes": _SCALAR_FAMILIES["codes"],
    "uuids": st.uuids().map(str),
    "dates": st.dates().map(str),
    "words": st.sampled_from(["alpha", "beta", "gamma", "delta", "x", "www"]),
    "hosts": st.sampled_from(["example.org", "www.example.org", "a.b", "alpha"]),
    "mixed": _SCALAR_FAMILIES["mixed profiles"],
    "non-ASCII": _SCALAR_FAMILIES["non-ASCII literals"],
    "text": json_strings,
}


@st.composite
def keyed_documents(draw: st.DrawFn) -> list[list[dict[str, int]]]:
    """Documents that are arrays of objects whose keys come from one or two families of strings: the keys of a Map Path.

    The keys are patterned (identifiers, codes), satisfy a Format, or have no
    common shape. One collection in a few has a single document, and one in
    a few repeats every object in a second document.
    """
    names = draw(st.lists(st.sampled_from(sorted(_KEY_FAMILIES)), min_size=1, max_size=2, unique=True))
    one = st.dictionaries(st.one_of([_KEY_FAMILIES[name] for name in names]), st.integers(0, 3), max_size=4)
    documents = [draw(st.lists(one, min_size=1, max_size=4)) for _ in range(draw(st.sampled_from([1, 2, 3, 5, 8])))]
    if draw(st.integers(0, 3)) == 0:
        documents.append([value for document in documents for value in document])
    return documents


@st.composite
def bound_cases(draw: st.DrawFn) -> tuple[str, list[Any], list[int]]:
    """A family of quantities (``number``, ``length``, ``items``, ``properties``), the quantities, and the document of each."""
    family = draw(st.sampled_from(["number", "length", "items", "properties"]))
    if family == "number":
        kinds = draw(st.lists(st.sampled_from(["small integers", "integers", "integral floats", "decimals"]), min_size=1, max_size=2, unique=True))
        values = st.one_of([_SCALAR_FAMILIES[kind] for kind in kinds])
    else:
        values = st.integers(0, 12) | st.sampled_from([0, 127, 128, 255, 256, 1000])
    pool = draw(st.lists(values, min_size=1, max_size=5))
    quantities = draw(st.lists(st.sampled_from(pool), min_size=1, max_size=12))
    n_documents = draw(st.integers(1, 5))
    return family, quantities, [draw(st.integers(0, n_documents - 1)) for _ in quantities]


# --- structure: objects, Variants and arrays (task 22) -------------------------------------------

_TYPED: dict[str, st.SearchStrategy[Any]] = {
    "integer": st.integers(-5, 50),
    "number": st.sampled_from([0.5, 1.25, -3.5, 2.0]),
    "string": st.sampled_from(["a", "b", "text", "2020-01-01", ""]),
    "boolean": st.booleans(),
    "null": st.none(),
    "array": st.lists(st.integers(0, 3), max_size=2),
    "object": st.fixed_dictionaries({}, optional={"k": st.integers(0, 3)}),
}
_FIELD_NAMES = ["id", "name", "kind", "tags", "meta", "a/b", "é", "", "x", "y"]
_MAP_KEYS = [f"k{number}" for number in range(24)] + ["2020-01-01", "ü", "a b"]


@st.composite
def _family(draw: st.DrawFn, names: list[str]) -> tuple[dict[str, str], list[str]]:
    """A planted Variant: its fields with the type of each, and which of them every object holds."""
    fields = draw(st.lists(st.sampled_from(names), min_size=1, max_size=4, unique=True))
    types = {field: draw(st.sampled_from(sorted(_TYPED))) for field in fields}
    base = [field for field in fields if draw(st.integers(0, 2)) > 0] or fields[:1]
    return types, base


@st.composite
def _family_object(draw: st.DrawFn, family: tuple[dict[str, str], list[str]]) -> dict[str, Any]:
    types, base = family
    return {field: draw(_TYPED[kind]) for field, kind in types.items() if field in base or draw(st.booleans())}


@st.composite
def variant_collections(draw: st.DrawFn, max_families: int = 3, max_objects: int = 8) -> tuple[list[dict[str, Any]], list[int]]:
    """Objects with planted Variants, each a document: the objects, and the planted family of each.

    A family has one to four fields, each of one JSON type, some of them
    optional. Families may share field names, with the same or another
    type, so signatures differ by keys, by types, or by both, and one
    collection in a few has a single signature.
    """
    families = draw(st.lists(_family(_FIELD_NAMES[: draw(st.integers(3, len(_FIELD_NAMES)))]), min_size=1, max_size=max_families))
    objects, planted = [], []
    for index, family in enumerate(families):
        for _ in range(draw(st.integers(1, max_objects))):
            objects.append(draw(_family_object(family)))
            planted.append(index)
    order = draw(st.permutations(range(len(objects))))
    return [objects[at] for at in order], [planted[at] for at in order]


@st.composite
def object_collections(draw: st.DrawFn) -> tuple[str, list[list[Any]]]:
    """Documents that are arrays of values, the objects among them planted as a Record or as a Map.

    Returns the planted kind (``record``, ``map``, ``hybrid``, or ``empty``,
    whose objects hold no key) and the documents; the elements are the
    Observations of one Path. A few elements are not objects, and one
    collection in a few has a single document. A ``hybrid`` collection
    holds more objects: each has two or three fixed fields beside one to
    four keys that are data (identifiers out of a few hundred), whose
    values are of one shape.
    """
    kind = draw(st.sampled_from(["record", "record", "map", "map", "empty", "hybrid", "hybrid"]))
    if kind == "hybrid":
        fixed = draw(st.lists(st.sampled_from(["id", "name", "ok", "kind"]), min_size=2, max_size=3, unique=True))
        made = {"id": st.integers(0, 99), "name": st.sampled_from(["ann", "bo", "cy"]), "ok": st.booleans(), "kind": st.just("k")}
        entry = draw(st.sampled_from([st.integers(0, 9), st.fixed_dictionaries({"score": st.integers(0, 9)})]))
        prefix = draw(st.sampled_from(["u", "item-", ""]))
        data_keys = st.integers(0, 299).map(lambda number: f"{prefix}{number:04d}")
        one: st.SearchStrategy[Any] = st.builds(
            lambda fields, entries: {**fields, **entries}, st.fixed_dictionaries({name: made[name] for name in fixed}), st.dictionaries(data_keys, entry, min_size=1, max_size=4)
        )  # fmt: skip
    elif kind == "record":
        family = draw(_family(_FIELD_NAMES))
        one = _family_object(family)
    elif kind == "map":
        values = _TYPED[draw(st.sampled_from(sorted(_TYPED)))]
        one = st.dictionaries(st.sampled_from(_MAP_KEYS[: draw(st.integers(2, len(_MAP_KEYS)))]), values, max_size=4)
    else:
        one = st.just({})
    other = st.sampled_from([1, "text", None, [1, 2], [], True])
    element = st.one_of(one, one, one, one, other) if draw(st.booleans()) else one
    n_documents = draw(st.sampled_from([1, 2, 2, 3, 4, 6]))
    documents = [draw(st.lists(element, max_size=5, min_size=4 if kind == "hybrid" else 0)) for _ in range(n_documents)]
    if not any(isinstance(value, dict) for document in documents for value in document):
        documents[0] = [draw(one), *documents[0]]
    if draw(st.integers(0, 3)) == 0:  # the same objects again in another document: every key is then in two documents
        documents.append([value for document in documents for value in document if isinstance(value, dict)])
    return kind, documents


@st.composite
def array_collections(draw: st.DrawFn) -> tuple[str, list[list[Any]]]:
    """Documents that are arrays of arrays, planted as Tuples, as Lists, or all empty.

    Returns the planted kind (``tuple``, ``list`` or ``empty``) and the
    documents; the inner arrays are the Observations of one Path. A Tuple
    has one type per position and a few shorter arrays; a List has one
    element type and any length. A few elements of a document are not
    arrays.
    """
    kind = draw(st.sampled_from(["tuple", "tuple", "list", "list", "empty"]))
    if kind == "tuple":
        positions = draw(st.lists(st.sampled_from(sorted(_TYPED)), min_size=1, max_size=4))
        whole = st.tuples(*(_TYPED[name] for name in positions)).map(list)
        one: st.SearchStrategy[Any] = whole if draw(st.booleans()) else st.one_of(whole, whole, whole, whole.flatmap(lambda held: st.integers(0, len(held)).map(lambda n: held[:n])))
    elif kind == "list":
        one = st.lists(_TYPED[draw(st.sampled_from(sorted(_TYPED)))], max_size=5)
    else:
        one = st.just([])
    other = st.sampled_from([1, "text", None, {"a": 1}, {}, True])
    element = st.one_of(one, one, one, one, other) if draw(st.booleans()) else one
    n_documents = draw(st.sampled_from([1, 2, 3, 3, 4, 6]))
    documents = [draw(st.lists(element, min_size=1 if kind != "empty" else 0, max_size=4)) for _ in range(n_documents)]
    if not any(isinstance(value, list) for document in documents for value in document):
        documents[0] = [draw(one), *documents[0]]
    if draw(st.integers(0, 2)) == 0:  # the same arrays again in another document: every position is then reached by two documents
        documents.append([value for document in documents for value in document if isinstance(value, list)])
    return kind, documents


@st.composite
def key_set_collections(draw: st.DrawFn, pool: Sequence[str] = ("a", "é", "k/1")) -> list[frozenset[str]]:
    """Key sets over a small pool, repeats and the empty set included: the key sets of the signatures of one Path."""
    subsets = st.frozensets(st.sampled_from(list(pool)))
    return draw(st.lists(subsets, min_size=2, max_size=7))


@st.composite
def implication_objects(draw: st.DrawFn, max_objects: int = 14) -> list[dict[str, Any]]:
    """The objects of one Variant with planted implications between their fields.

    Two to six fields. Each object holds the required fields and a drawn
    subset of the others, closed under the planted implications, which may
    chain and may form cycles. Values may be ``null``: a field that holds
    ``null`` is present.
    """
    names = draw(st.lists(st.sampled_from(_FIELD_NAMES), min_size=2, max_size=6, unique=True))
    required = [name for name in names if draw(st.integers(0, 4)) == 0]
    pairs = st.tuples(st.sampled_from(names), st.sampled_from(names))
    implied = draw(st.lists(pairs, max_size=6))
    objects = []
    for _ in range(draw(st.integers(1, max_objects))):
        held = {*required, *(name for name in names if draw(st.booleans()))}
        while any(a in held and b not in held for a, b in implied):
            held |= {b for a, b in implied if a in held}
        objects.append({name: draw(st.sampled_from([None, 0, 1, "t"])) for name in names if name in held})
    return objects


@st.composite
def group_objects(draw: st.DrawFn, max_objects: int = 12, implications: bool = False) -> list[dict[str, Any]]:
    """The objects of one Variant with planted add-on groups of fields.

    Four to eight fields: some held by every object, one to three groups of
    two or three of the others, and the rest single optional fields. Two
    groups may share a field (overlapping groups). An object holds each
    group or not; of a group planted as partial, one object in a few holds
    only a part. Values may be ``null``. The objects are repeated a drawn
    number of times, so that a group can pay for its entries in bits.

    With ``implications``, up to four implications between optional fields
    are planted as well and every object is closed under them. They may
    chain, form cycles, and lead into or out of a group.
    """
    names = draw(st.lists(st.sampled_from(_FIELD_NAMES), min_size=4, max_size=8, unique=True))
    base = names[: draw(st.integers(0, 2))]
    others = names[len(base) :]
    groups = draw(st.lists(st.lists(st.sampled_from(others), min_size=2, max_size=3, unique=True), min_size=1, max_size=3))
    partial = [draw(st.integers(0, 3)) == 0 for _ in groups]
    implied = draw(st.lists(st.tuples(st.sampled_from(others), st.sampled_from(others)), max_size=4)) if implications else []
    objects = []
    for _ in range(draw(st.integers(1, max_objects))):
        held = {*base, *(name for name in others if not any(name in group for group in groups) and draw(st.booleans()))}
        for group, breaks in zip(groups, partial, strict=True):
            if draw(st.booleans()):
                held |= set(draw(st.lists(st.sampled_from(group), min_size=1, unique=True))) if breaks and draw(st.integers(0, 2)) == 0 else set(group)
        while any(a in held and b not in held for a, b in implied):
            held |= {b for a, b in implied if a in held}
        objects.append({name: draw(st.sampled_from([None, 0, 1, "t"])) for name in names if name in held})
    return objects * draw(st.integers(1, 6))


_DISCRIMINATOR_VALUES: list[list[Any]] = [["circle", "square", "line", "dot"], [1, 2, 3, 4], [True, False], ["a", 1, "b", 2]]


@st.composite
def tagged_objects(draw: st.DrawFn, max_per_value: int = 10) -> tuple[list[dict[str, Any]], str]:
    """The objects of a Path with a planted Discriminator, and the Discriminator's name.

    The property ``type`` holds one of two to four values (strings, integers
    or booleans). Each value has fields of its own, which an object with the
    value always holds; two values may share a field. Up to two fields are
    held by every object. Up to two decoy properties hold values that do not
    depend on ``type``, and a decoy may be absent from some objects. The
    objects are repeated a drawn number of times.

    Then, by draws: up to two rare values of ``type``, in one or two objects
    each, and an open value set, six further values seen once each. Those
    objects hold the fields of every object and decoys only.
    """
    name = "type"
    values = draw(st.sampled_from(_DISCRIMINATOR_VALUES))
    values = values[: draw(st.integers(2, len(values)))]
    names = draw(st.lists(st.sampled_from(_FIELD_NAMES), min_size=3, max_size=8, unique=True))
    base = names[: draw(st.integers(0, 2))]
    decoys = draw(st.lists(st.sampled_from(["decoy", "flag"]), max_size=2, unique=True))
    own = [draw(st.lists(st.sampled_from(names[len(base) :]), min_size=1, max_size=2, unique=True)) for _ in values]

    def filled(value: Any, fields: list[str]) -> dict[str, Any]:
        held: dict[str, Any] = {name: value, **{field: draw(st.integers(0, 3)) for field in [*base, *fields]}}
        for decoy in decoys:
            if decoy == "flag" or draw(st.booleans()):
                held[decoy] = draw(st.sampled_from([True, False, "u", "v"]))
        return held

    objects = [filled(value, fields) for value, fields in zip(values, own, strict=True) for _ in range(draw(st.integers(2, max_per_value)))]
    objects = objects * draw(st.integers(1, 3))
    rare = ["rare", "odd"] if isinstance(values[0], str) else [90, 91]
    for value in rare[: draw(st.integers(0, 2))]:
        objects += [filled(value, []) for _ in range(draw(st.integers(1, 2)))]
    if draw(st.booleans()):
        objects += [filled(f"open{number}" if isinstance(values[0], str) else 100 + number, []) for number in range(6)]
    return draw(st.permutations(objects)), name


@st.composite
def exclusive_objects(draw: st.DrawFn, max_objects: int = 14) -> tuple[list[dict[str, Any]], list[tuple[str, ...]]]:
    """The objects of a Path with planted alternatives, and Field_Groups to mine them with.

    Three to eight fields. One or two sets of alternatives are planted: each
    alternative is one field, or two fields held together, and an object
    holds one alternative of a set, or none where the set is drawn as
    optional. The other fields are present by draws; one of them may be held
    by every object. Now and then an object breaks a set by holding two of
    its alternatives. The objects are repeated a drawn number of times.

    The groups are the alternatives of two fields, so that a miner given
    them has Field_Groups among its members.
    """
    names = draw(st.lists(st.sampled_from(_FIELD_NAMES), min_size=3, max_size=8, unique=True))
    free = names[: draw(st.integers(0, 2))]
    rest = names[len(free) :]
    sets: list[list[tuple[str, ...]]] = []
    while len(rest) >= 2 and len(sets) < 2:  # noqa: PLR2004
        alternatives: list[tuple[str, ...]] = []
        for _ in range(draw(st.integers(2, 3))):
            size = min(len(rest), draw(st.sampled_from([1, 1, 2])))
            if size:
                alternatives.append(tuple(sorted(rest[:size])))
                rest = rest[size:]
        if len(alternatives) >= 2:  # noqa: PLR2004
            sets.append(alternatives)
    optional = [draw(st.booleans()) for _ in sets]
    always = free[:1] if draw(st.booleans()) else []
    objects = []
    for _ in range(draw(st.integers(1, max_objects))):
        held = {*always, *(name for name in (*free, *rest) if draw(st.booleans()))}
        for alternatives, may_lack in zip(sets, optional, strict=True):
            if not may_lack or draw(st.booleans()):
                held |= set(draw(st.sampled_from(alternatives)))
            if draw(st.integers(0, 24)) == 0:
                held |= set(draw(st.sampled_from(alternatives)))
        objects.append({name: draw(st.sampled_from([None, 0, 1, "t"])) for name in names if name in held})
    groups = [alternative for alternatives in sets for alternative in alternatives if len(alternative) > 1]
    return objects * draw(st.integers(1, 6)), groups


# ---------------------------------------------------------------------------
# Repeated substructures and recursive trees (task 46)
# ---------------------------------------------------------------------------

_ENTITY_FIELDS: dict[str, list[Any]] = {
    "street": ["1 Main St", "22 Oak Ave", "7 Hill Rd", "350 Fifth Ave"], "zip": ["10001", "94110", "60601"], "lat": [0.5, 12.25, -33.75, 51.5],
    "floor": [0, 1, 2, 17], "po_box": [True, False], "kind": ["home", "work"],
}  # fmt: skip
_ENTITY_KEYS = ["billing", "shipping", "origin", "a/b", "é"]
_TREE_VALUES = [0, 1, 2, 3, "t", "u"]


def _tree(draw: st.DrawFn, form: str, depth: int, values: list[Any], width: int) -> Any:
    """A tree of exactly ``depth`` levels below its root: a chain through ``next``, or nodes with a list of ``kids``."""
    node: dict[str, Any] = {"v": draw(st.sampled_from(values))}
    if form == "chain":
        node["next"] = _tree(draw, form, depth - 1, values, width) if depth else None
    else:
        count = draw(st.integers(1, width)) if depth else 0
        node["kids"] = [_tree(draw, form, depth - 1 if at == 0 else draw(st.integers(0, depth - 1)), values, width) for at in range(count)]
    return node


@st.composite
def shared_collections(draw: st.DrawFn, max_documents: int = 10, max_depth: int = 3) -> tuple[list[dict[str, Any]], list[dict[str, Any]], int]:
    """Documents with one substructure at several Paths and, in most draws, a recursive tree; then deeper documents.

    An entity of two to four fields stands under two or three keys of every
    document, and in some draws in a list as well. In some draws the entity
    at one key holds one field more in part of the documents, so that the
    subschemas of the keys share property names and are not equivalent. The
    tree is a chain through ``next`` that ends in ``null``, or nodes with a
    list of ``kids`` that is empty at a leaf; its depth is drawn for each
    document, at most ``max_depth``.

    The second list holds observed documents whose trees are replaced by
    trees deeper than every observed one, by one to three levels, with node
    values and widths that were observed. It is empty when no tree was drawn
    or no tree has a level below its root. The third value is the greatest
    depth of an observed tree, -1 without one.
    """
    names = draw(st.lists(st.sampled_from(sorted(_ENTITY_FIELDS)), min_size=2, max_size=4, unique=True))
    keys = draw(st.lists(st.sampled_from(_ENTITY_KEYS), min_size=2, max_size=3, unique=True))
    near = draw(st.booleans())
    listed = draw(st.booleans())
    form = draw(st.sampled_from(["chain", "kids", "kids", None]))
    values = draw(st.lists(st.sampled_from(_TREE_VALUES), min_size=1, max_size=3, unique=True))
    width = draw(st.integers(1, 2))

    def entity(extra: bool) -> dict[str, Any]:
        held = {name: draw(st.sampled_from(_ENTITY_FIELDS[name])) for name in names}
        return {**held, "note": draw(st.sampled_from(["n", "m"]))} if extra else held

    def document(depth: int) -> dict[str, Any]:
        made: dict[str, Any] = {key: entity(near and at == 0 and draw(st.booleans())) for at, key in enumerate(keys)}
        if listed:
            made["stops"] = [entity(False) for _ in range(draw(st.integers(0, 3)))]
        if form is not None:
            made["tree"] = _tree(draw, form, depth, values, width)
        return made

    depths = draw(st.lists(st.integers(0, max_depth), min_size=3, max_size=max_documents))
    documents = [document(depth) for depth in depths]
    if form is None or max(depths) == 0:
        return documents, [], -1 if form is None else 0
    nodes = [made["tree"] for made in documents]
    for node in nodes:  # the list grows as it is read: every node of every tree
        nodes += node.get("kids", []) if form == "kids" else [node["next"]] if node["next"] is not None else []
    seen = sorted({node["v"] for node in nodes}, key=repr)
    widest = max((len(node["kids"]) for node in nodes), default=1) if form == "kids" else 1
    deeper = [
        {**draw(st.sampled_from(documents)), "tree": _tree(draw, form, max(depths) + more, seen, widest)}
        for more in draw(st.lists(st.integers(1, 3), min_size=1, max_size=3))
    ]  # fmt: skip
    return documents, deeper, max(depths)


@st.composite
def vote_matrices(draw: st.DrawFn, max_rows: int = 12, max_functions: int = 5, n_classes: int = 2, functions: int | None = None) -> list[list[int]]:
    """The votes of Labeling_Functions: a row per example, a column per function, a class index or -1 for an abstention.

    Any shape from no row at all, rows in which every function abstains, functions that never vote, and functions
    that agree with a hidden class more or less often. ``functions`` fixes the number of columns.
    """
    columns = functions if functions is not None else draw(st.integers(1, max_functions))
    hidden = draw(st.lists(st.integers(0, n_classes - 1), max_size=max_rows))
    silent = draw(st.sets(st.integers(0, columns - 1)))
    rows = []
    for truth in hidden:
        if draw(st.integers(0, 5)) == 0:
            rows.append([-1] * columns)
            continue
        vote = st.sampled_from([truth, truth, truth, -1, *range(n_classes)])
        rows.append([-1 if column in silent else draw(vote) for column in range(columns)])
    return rows


# --- Corpus_Index contents (Properties 23 and 39) -----------------------------------------------

CORPUS_FIELD_NAMES: Final = ("email", "EMAIL", "emailAddress", "email_address", "id", "name", "n", "state", "code")
"""Field names as written; some are spellings of one normalized name."""
CORPUS_PARENTS: Final = (None, "user", "items", "Order")
CORPUS_SIBLINGS: Final = ("created_at", "createdAt", "kind", "total", "owner-id", "ownerId", "email")
"""Keys of the fields beside a field, as written; some are spellings of one normalized name, and one is a field name too."""
CORPUS_CONSTRAINTS: Final[tuple[tuple[str, Any], ...]] = (
    ("format", "email"), ("format", "uuid"), ("format", "date"), ("format", "hostname"), ("format", "ipv4"),
    ("pattern", "^[a-z]"), ("pattern", "^(?:[A-Z]{2}-[0-9]{3})$(?!\\n)"), ("pattern", "@"), ("pattern", "("),
    ("enum", ["on", "off"]), ("enum", [1, 2, 3, "x", None]), ("enum", [True, False]),
    ("minimum", 0), ("minimum", 5), ("maximum", 10), ("maximum", 1000.5),
    ("minLength", 1), ("minLength", 4), ("maxLength", 3), ("maxLength", 40),
    ("multipleOf", 1),
)  # fmt: skip
"""Constraints a generated index declares: ones the usual values satisfy and ones they violate, a Pattern that does
not compile, and a keyword outside the Kernel_Fragment."""


_SUGGESTED_SHAPES: Final = (
    st.builds("{}@{}.example".format, st.sampled_from(["ada", "bo", "cy"]), st.sampled_from(["a", "host", "mail"])),
    st.uuids().map(str), st.integers(0, 10), st.integers(5, 1000), st.sampled_from(["on", "off"]), st.sampled_from([1, 2, 3, "x", None]),
    st.builds("{}{}-{:03d}".format, st.sampled_from("ABC"), st.sampled_from("XYZ"), st.integers(0, 999)), st.sampled_from(["a", "be", "sea", "dee", "echo"]),
)  # fmt: skip
SUGGESTION_FAMILIES: Final = ("small integers", "decimals", "booleans", "null", "hosts", "formatted", "codes", "text")


def values_for_suggestions() -> st.SearchStrategy[list[Any]]:
    """The values of one field: of one shape that some of ``CORPUS_CONSTRAINTS`` fit and others do not, such a
    collection with a stray value, or the mixed scalars of ``scalar_documents``. Now and then there is none."""
    shaped = [st.lists(shape, min_size=1, max_size=12) for shape in _SUGGESTED_SHAPES]
    stray = st.tuples(st.one_of(*shaped), st.one_of(*_SUGGESTED_SHAPES)).map(lambda both: [*both[0], both[1]])
    mixed = scalar_documents(SUGGESTION_FAMILIES).map(lambda documents: [value for document in documents for value in document])
    return st.one_of(*shaped, stray, mixed)


@st.composite
def corpus_index_contents(draw: st.DrawFn) -> tuple[list[Any], tuple[str, ...]]:
    """What a Corpus_Index holds and the identifiers a run excludes: ``(schemas, excluded)``.

    One to four schemas (``IndexedSchema``), each with the counts of up to five (parent-key context, name) pairs
    from a small pool, so that one name is often defined in several schemas and contexts, and for each pair up to
    four Constraints with how many of its definitions declare them. Each schema also has the sibling counts of up
    to three of the names of ``CORPUS_SIBLINGS``: the definitions beside the name, and for up to three Constraints
    of the same pool how many of those declare them, so that a Constraint is often suggested by a name and by a
    sibling. The excluded identifiers are some of the schemas' and now and then one no schema has.
    """
    from jsinfer.core.determinism import canonical_bytes
    from jsinfer.core.jsonvalue import canonical_value
    from jsinfer.corpus.index import FieldCounts, IndexedSchema
    from jsinfer.corpus.normalize import normalize_name

    names = draw(st.lists(st.sampled_from(CORPUS_FIELD_NAMES), min_size=1, max_size=4, unique=True))
    schemas = []
    declared: list[tuple[str, Any]] = []  # the Constraints some definition declares, which the siblings' are mostly drawn from
    for at in range(draw(st.integers(1, 4))):
        definitions: dict[Any, int] = {}
        constraints: dict[Any, int] = {}
        for parent, name in draw(st.lists(st.tuples(st.sampled_from(CORPUS_PARENTS), st.sampled_from(names)), min_size=1, max_size=5, unique=True)):
            key = (None if parent is None else normalize_name(parent), normalize_name(name))
            if key in definitions:  # another spelling of a pair this schema has
                continue
            definitions[key] = draw(st.integers(1, 4))
            for keyword, value in draw(st.lists(st.sampled_from(CORPUS_CONSTRAINTS), min_size=draw(st.integers(0, 3)) and 1, max_size=4, unique_by=repr)):
                constraints[(*key, (keyword, canonical_bytes(canonical_value(value)).decode("utf-8")))] = draw(st.integers(1, definitions[key]))
                declared.append((keyword, value))
        siblings: dict[Any, int] = {}
        sibling_constraints: dict[Any, int] = {}
        for sibling in sorted({normalize_name(key) for key in draw(st.lists(st.sampled_from(CORPUS_SIBLINGS), min_size=draw(st.integers(0, 3)) and 1, max_size=3, unique=True))}):
            siblings[sibling] = draw(st.integers(1, 4))
            pool = st.sampled_from(declared) | st.sampled_from(CORPUS_CONSTRAINTS) if declared else st.sampled_from(CORPUS_CONSTRAINTS)
            for keyword, value in draw(st.lists(pool, min_size=draw(st.integers(0, 3)) and 1, max_size=3, unique_by=repr)):
                sibling_constraints[sibling, (keyword, canonical_bytes(canonical_value(value)).decode("utf-8"))] = draw(st.integers(1, siblings[sibling]))
        schemas.append(IndexedSchema(f"schema-{at}", "generated", FieldCounts(definitions, constraints, siblings, sibling_constraints)))
    identifiers = [schema.id for schema in schemas]
    excluded = draw(st.lists(st.sampled_from([*identifiers, "no-such-schema"]), max_size=draw(st.sampled_from([0, 1, 1, len(identifiers)])), unique=True))
    return schemas, tuple(sorted(excluded))


# --- corpora of Path sets (Property 40) ---------------------------------------------------------

_PATH_KEYS: Final = ("id", "name", "email", "items", "owner", "tags", "price", "zone")


def schema_of_key_paths(key_paths: Any) -> dict[str, Any]:
    """A schema of nested Records with a field for every key Path (a tuple of keys) and each of its prefixes."""
    root: dict[str, Any] = {"type": "object", "properties": {}}
    for keys in sorted(key_paths):
        node = root
        for key in keys:
            node = node.setdefault("properties", {}).setdefault(key, {"type": "object"})
    return root


def path_set_of_key_paths(key_paths: Any) -> frozenset[str]:
    """The normalized Path set of ``schema_of_key_paths(key_paths)``, written out: the root and every prefix."""
    return frozenset({"$"} | {"$." + ".".join(keys[:length]) for keys in key_paths for length in range(1, len(keys) + 1)})


@st.composite
def path_set_corpora(draw: st.DrawFn) -> tuple[dict[str, frozenset[tuple[str, ...]]], tuple[str, ...], list[frozenset[tuple[str, ...]]]]:
    """A corpus of schemas as sets of key Paths, the identifiers a run excludes, and the sets to query: ``(corpus, excluded, queries)``.

    The schemas take most of their key Paths from one shared pool, so that they overlap by planted amounts, and
    some are equal to another or share nothing but the root with the rest. The queries are every indexed set, a
    few sets drawn the same way, and one with keys no schema has.
    """
    key_path = st.lists(st.sampled_from(_PATH_KEYS), min_size=1, max_size=2).map(tuple)
    pool = draw(st.lists(key_path, min_size=1, max_size=8, unique=True))
    one = st.one_of(
        st.lists(st.sampled_from(pool), min_size=1, max_size=6, unique=True),
        st.tuples(st.lists(st.sampled_from(pool), max_size=5, unique=True), st.lists(key_path, min_size=1, max_size=2)).map(lambda held: held[0] + held[1]),
        st.lists(st.sampled_from(["apart", "alone", "far"]), min_size=1, max_size=2, unique=True).map(lambda keys: [(key,) for key in keys]),
    ).map(frozenset)
    sets = draw(st.lists(one, min_size=1, max_size=6))
    # Identifiers out of the order the sets were drawn in, so that a tie is not ranked by position.
    names = draw(st.permutations([f"schema-{at}" for at in range(len(sets))]))
    corpus = dict(zip(names, sets, strict=True))
    excluded = draw(st.lists(st.sampled_from([*names, "no-such-schema"]), max_size=draw(st.sampled_from([0, 1, 1, len(names)])), unique=True))
    queries = [*sets, *draw(st.lists(one, max_size=2)), frozenset({("nowhere",), ("nowhere", "else")})]
    return corpus, tuple(sorted(excluded)), queries
