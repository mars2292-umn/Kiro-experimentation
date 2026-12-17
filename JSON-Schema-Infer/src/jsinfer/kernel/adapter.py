"""Conversion between Python values and the Kernel's values, and nothing else.

The only module that imports the compiled Kernel. It converts parsed documents, schema documents and
Schema_Models to Kernel values and back, wraps the oracles, and exposes each entry point of ``kernel/Api.dfy`` as
one call. It does not default or repair, and reorders nothing beyond sorting object members by key, the order
the Kernel's ``Json`` objects and keyed keywords use.
"""

from __future__ import annotations

import re
from typing import Any
from urllib.parse import quote, unquote

import _dafny

import jsinfer.kernel._generated.Api as _Api
import jsinfer.kernel._generated.Json as _Json
import jsinfer.kernel._generated.Schema as _Schema
import jsinfer.kernel._generated.Valid as _Valid
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader

_K = _Api.default__
VERSION = "".join(_K.Version.Elements)
_EMPTY, _SOME, _seq = _Schema.default__.EmptyKeywords, _Schema.Option_Some, _dafny.SeqWithoutIsStrInference
_ABSENT = (_Schema.Option_None(), _Schema.SchemaList_NoSchemas(), _Schema.PropertyList_NoProperties(), _Schema.PatternList_NoPatterns())
_ANNOTATIONS = ("title", "description", "default", "examples", "deprecated", "readOnly", "writeOnly", "$comment")
_ROOT_ONLY = ("$defs", "$schema", "$id")
# The compiled name of a keyword's field, where it is not the keyword itself.
_FIELD = {"type": "type__", "enum": "enum_", "const": "const__", "format": "format_", "$ref": "ref"}
_FIELD |= {"not": "not_", "if": "if__", "then": "then__", "else": "else__"}


class KernelUnsupported(Exception):
    """A schema document is outside the Kernel_Fragment or is not Guarded."""
    def __init__(self, pointer: str, construct: str) -> None:
        super().__init__(f"{construct} at {pointer or 'the root'}")
        self.pointer, self.construct = pointer, construct


class KernelRefused(Exception):
    """An entry point answered with a declared error value; ``error`` is its name."""
    error = property(lambda self: self.args[0])


def _text(text: Any) -> Any:
    try:
        _is(text, str).encode("utf-8")
    except UnicodeEncodeError:
        raise TypeError("a string with an unpaired surrogate is not a JSON string") from None
    return _seq(map(_dafny.CodePoint, text))


def _str(text: Any) -> str:
    return "".join(text.Elements)


def _real(value: Any) -> Any:
    if isinstance(_is(value, (int, float)), float) and not abs(value) < float("inf"):  # NaN or an infinity
        raise TypeError("NaN and the infinities are not JSON numbers")
    return _dafny.BigRational(*value.as_integer_ratio())


def _number(n: Any) -> int | float:
    return n.numerator if n.denominator == 1 else n.numerator / n.denominator


def _pointer(tokens: list[str]) -> str:
    return "".join("/" + token.replace("~", "~0").replace("/", "~1") for token in tokens)


def _tokens(pointer: str) -> Any:
    if pointer and not pointer.startswith("/"):
        raise ValueError(f"not a JSON Pointer: {pointer!r}")
    return _seq([_text(token.replace("~1", "/").replace("~0", "~")) for token in pointer.split("/")[1:]])


def to_json(value: Any) -> Any:
    """The Kernel value of a parsed document. Numbers are exact: ``1.0`` is ``1``."""
    if value is None or isinstance(value, bool):
        return _Json.Json_Null() if value is None else _Json.Json_Bool(value)
    if isinstance(value, (int, float)):
        return _Json.Json_Num(_real(value))
    if isinstance(value, str):
        return _Json.Json_Str(_text(value))
    if isinstance(value, list):
        return _Json.Json_Arr(_seq([to_json(item) for item in value]))
    if isinstance(value, dict):
        return _Json.Json_Obj(_seq([(_text(key), to_json(value[key])) for key in sorted(value)]))
    raise TypeError(f"not a JSON value: {type(value).__name__}")


def from_json(value: Any) -> Any:
    """The parsed document of a Kernel value. A number without a fraction is an ``int``."""
    if value.is_Null or value.is_Bool:
        return value.b if value.is_Bool else None
    if value.is_Num:
        return _number(value.n)
    if value.is_Str:
        return _str(value.s)
    if value.is_Arr:
        return [from_json(item) for item in value.items.Elements]
    return {_str(key): from_json(member) for key, member in value.members.Elements}


def _is(value: Any, kind: type) -> Any:
    if not isinstance(value, kind) or (kind is not bool and isinstance(value, bool)):
        raise TypeError(f"not a {kind}: {type(value).__name__}")
    return value


def _names(value: Any) -> Any:
    return _seq([_text(name) for name in _is(value, list)])


def _ref(value: Any, defs: set[str]) -> Any:
    token = unquote(_is(value, str)[8:], errors="strict")  # a `$ref` is a URI reference: its fragment is percent-encoded
    uri = re.fullmatch(r"#/\$defs/(?:[A-Za-z0-9._~!$&'()*+,;=:@/?-]|%[0-9A-Fa-f]{2})*", value)
    if uri is None or "/" in token or (name := token.replace("~1", "/").replace("~0", "~")) not in defs:
        raise TypeError("not a reference to a $defs entry of the document")
    return _text(name)


def _keyed(value: Any, here: list[str], defs: set[str]) -> Any:
    return _seq([(_text(k), _schema(value[k], [*here, k], defs)) for k in sorted(_is(value, dict))])


# For each keyword, its field from the document's value (given the value, its
# pointer and the `$defs` names; `TypeError` means the wrong shape) and the
# document's value from what the field holds. The compiler erases the
# one-constructor `Pattern` type, so a Pattern converts as its source text.
_single = (lambda v, h, d: _SOME(_schema(v, h, d)), lambda x: _document(x))
_list = (
    lambda v, h, d: _Schema.SchemaList_Schemas(_seq([_schema(s, [*h, str(i)], d) for i, s in enumerate(_is(v, list))])),
    lambda x: [_document(s) for s in x.Elements],
)
_real_ = (lambda v, h, d: _SOME(_real(v)), lambda x: _number(x))
_count = (lambda v, h, d: _SOME(_is(_number(_real(v)), int)), lambda x: x)
_string = (lambda v, h, d: _SOME(_text(v)), lambda x: _str(x))
_strs = lambda x: [_str(n) for n in x.Elements]  # noqa: E731
_one_or_all = lambda x: _strs(x)[0] if len(x) == 1 else _strs(x)  # noqa: E731
_entries = lambda x: {_str(k): _document(s) for k, s in x.Elements}  # noqa: E731
_needs = lambda x: {_str(k): _strs(needed) for k, needed in x.Elements}  # noqa: E731
_CONVERT: dict[str, tuple[Any, Any]] = {
    "type": (lambda v, h, d: _SOME(_names([v] if isinstance(v, str) else v)), _one_or_all),
    "properties": (lambda v, h, d: _Schema.PropertyList_Properties(_keyed(v, h, d)), _entries),
    "required": (lambda v, h, d: _SOME(_names(v)), _strs),
    "patternProperties": (lambda v, h, d: _Schema.PatternList_Patterns(_keyed(v, h, d)), _entries),
    "enum": (lambda v, h, d: _SOME(_seq([to_json(m) for m in _is(v, list)])), lambda x: [from_json(m) for m in x.Elements]),
    "const": (lambda v, h, d: _SOME(to_json(v)), lambda x: from_json(x)),
    "format": _string,
    "pattern": _string,
    **dict.fromkeys(("additionalProperties", "propertyNames", "items", "contains"), _single),
    **dict.fromkeys(("not", "if", "then", "else"), _single),
    **dict.fromkeys(("prefixItems", "anyOf", "oneOf", "allOf"), _list),
    **dict.fromkeys(("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"), _real_),
    **dict.fromkeys(("minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties"), _count),
    "uniqueItems": (lambda v, h, d: _SOME(_is(v, bool)), lambda x: x),
    "dependentRequired": (lambda v, h, d: _SOME(_seq([(_text(k), _names(v[k])) for k in sorted(_is(v, dict))])), _needs),
    "$ref": (lambda v, h, d: _SOME(_ref(v, d)), lambda x: "#/$defs" + quote(_pointer([_str(x)]), safe="/~!$&'()*+,;=:@")),
}


def _schema(doc: Any, at: list[str], defs: set[str], top: bool = False) -> Any:
    if isinstance(doc, bool):
        return _Schema.Schema_True() if doc else _Schema.Schema_False()
    if not isinstance(doc, dict) or not all(isinstance(key, str) for key in doc):
        raise KernelUnsupported(_pointer(at), "schema")
    fields, notes = {}, {}
    for key in sorted(doc):
        try:
            if key in _CONVERT:
                fields[_FIELD.get(key, key)] = _CONVERT[key][0](doc[key], [*at, key], defs)
            elif not (top and key in _ROOT_ONLY or key in _ANNOTATIONS or key.startswith("x-")):
                raise TypeError("outside the Kernel_Fragment, or below the root")
            elif key == "$defs":  # converted by `to_root`
                _names(list(_is(doc[key], dict)))
            else:
                notes[_text(key)] = to_json(doc[key])
        except (TypeError, ValueError):
            raise KernelUnsupported(_pointer([*at, key]), key) from None
    for key in sorted(doc):  # name the keyword a malformed schema object fails by
        field = _FIELD.get(key, key)
        if field in fields and not _K.WellFormedKeywords(_EMPTY._replace(**{field: fields[field]})):
            raise KernelUnsupported(_pointer([*at, key]), key)
    return _Schema.Schema_Node(_EMPTY._replace(annotations=_dafny.Map(notes), **fields))


def _cycle(root: Any, names: list[str]) -> KernelUnsupported:  # names a reference on an unguarded cycle
    direct = {name: {_str(f) for f in _K.UnguardedRefs(root, _text(name))} for name in names}
    reach, grown = {}, direct
    while grown != reach:
        reach = grown
        grown = {name: reach[name].union(*(reach[f] for f in sorted(reach[name]))) for name in names}
    entry = next(name for name in names if name in reach[name])
    ref = min(f for f in direct[entry] if f == entry or entry in reach[f])
    return KernelUnsupported(_pointer(["$defs", entry]), f"$ref to #/$defs/{ref} on an unguarded cycle")


def to_root(schema: Any) -> Any:
    """The Kernel's ``Root`` of a schema document, or of a Schema_Model through its emitted document: well-formed, Guarded."""
    schema = SchemaEmitter().layout(schema)[0] if hasattr(schema, "root") else schema
    defs = schema.get("$defs") if isinstance(schema, dict) and isinstance(schema.get("$defs"), dict) else {}
    main = _schema(schema, [], set(defs), top=True)
    entries = {_text(name): _schema(defs[name], ["$defs", name], set(defs)) for name in sorted(defs)}
    root = _Schema.Root_Root(main, _dafny.Map(entries))
    result = _K.Guard(root)
    if result.is_Err:
        raise _cycle(root, sorted(defs)) if result.error.is_NotGuarded else KernelUnsupported("", "schema")
    return root


def model_from_root(root: Any) -> Any:  # the Schema_Model of a ``Root``: its document, loaded
    return SchemaLoader().load(from_root(root))


def _document(schema: Any) -> dict | bool:
    if not schema.is_Node:
        return bool(schema.is_True)
    doc: dict[str, Any] = {}
    for key, (_, back) in _CONVERT.items():
        held = getattr(schema.keywords, _FIELD.get(key, key))
        if held not in _ABSENT:
            doc[key] = back(held.value)
    for name, value in sorted((_str(n), v) for n, v in schema.keywords.annotations.items):
        doc[name] = from_json(value)
    return doc


def from_root(root: Any) -> dict | bool:
    """The schema document of a ``Root``. A single ``type`` name is written as a string."""
    doc = _document(root.schema)
    if len(root.defs):
        _is(doc, dict)["$defs"] = {n: _document(e) for n, e in sorted((_str(n), e) for n, e in root.defs.items)}
    return doc


def oracles(source: Any) -> Any:
    """The Kernel's ``Oracles`` over ``source.satisfies_format`` and ``matches_pattern``, memoized; an exception is not kept."""
    memo: dict[tuple[str, str, str], bool] = {}

    def answer(name: str, first: Any, second: Any) -> bool:
        key = (name, _str(first), _str(second))
        if key not in memo:
            memo[key] = _is(getattr(source, name)(*key[1:]), bool)
        return memo[key]

    return _Valid.Oracles_Oracles(lambda f, s: answer("satisfies_format", f, s), lambda p, s: answer("matches_pattern", p, s))


def _ok(result: Any) -> Any:
    if result.is_Err:
        raise KernelRefused(type(result.error).__name__.removeprefix("Error_"))
    return result.value


def check_all(root: Any, values: list[Any], oracle: Any) -> list[tuple[str, ...] | None]:
    """For each value ``None`` for accept, else the pointers of a failing keyword and of the failing value."""
    verdicts = map(_ok, _ok(_K.CheckAll(root, _seq(values), oracle)).Elements)  # the schema is admitted once
    return [None if v.is_Accept else tuple(_pointer(list(map(_str, p.Elements))) for p in v) for v in verdicts]


def check(root: Any, value: Any, oracle: Any) -> tuple[str, ...] | None:
    return check_all(root, [value], oracle)[0]


def widens(old: Any, new: Any) -> bool:
    return _ok(_K.Widens(old, new))


def includes(a: Any, b: Any, limit: tuple[int, int]) -> bool:  # `limit`: a depth and a number of comparisons
    return _ok(_K.Includes(a, b, *limit))


def keyword_count(root: Any) -> int:
    return _ok(_K.KeywordCount(root))


def remove_at(root: Any, pointer: str) -> Any:
    return _ok(_K.RemoveAt(root, _tokens(pointer)))


def is_monotone(root: Any, pointer: str) -> bool:
    return _ok(_K.IsMonotone(root, _tokens(pointer)))


def strip(root: Any) -> Any:
    return _ok(_K.Strip(root))


def naive_of(value: Any) -> Any:  # the Naive_Merge schema of one value, as a ``Root`` without ``$defs``
    return _Schema.Root_Root(_ok(_K.NaiveOf(value)), _dafny.Map({}))


def join(a: Any, b: Any) -> Any:
    if len(a.defs) or len(b.defs):
        raise KernelRefused("NotNaive")
    return _Schema.Root_Root(_ok(_K.Join(a.schema, b.schema)), _dafny.Map({}))
