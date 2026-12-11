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

Run_Configurations
    ``setting_values()``: valid values for a random subset of the settings, by
    setting name. ``run_configs()``: the configurations they resolve to.
    ``invalid_settings()``: a setting and a value it does not accept.
"""

from __future__ import annotations

from typing import Any

from hypothesis import strategies as st

from jsinfer.config import registry, resources
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration, default_settings
from jsinfer.core.schema_model import SchemaModel, escape_token, node_from_document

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
        document["items"] = {"$ref": "#/properties/" + escape_token(name)}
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
    # `output.certify` stays false while a true value is refused as not implemented.
    "output.certify": st.just(False),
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
        name = draw(st.sampled_from(["seed", *sorted(resources.RESOURCES)]))
        return name, draw(st.integers(-(10**6), -1 if name == "seed" else 0)), kind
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
