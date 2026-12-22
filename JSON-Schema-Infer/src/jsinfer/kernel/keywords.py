"""The adapter's keyword table: each keyword of the Kernel_Fragment to its field of the Kernel's ``Keywords``, and back.

A part of ``jsinfer.kernel.adapter``, in a module of its own to keep the adapter under its 300 lines. Nothing else
uses it. It imports no compiled Kernel code: the adapter passes itself in, and the table is built from the adapter's
own conversions.
"""

from __future__ import annotations

from typing import Any
from urllib.parse import quote


def table(a: Any) -> dict[str, tuple[Any, Any]]:
    """For each keyword, its field from the document's value and the document's value from what the field holds.

    ``a`` is the adapter module. The first function is given the value, its pointer and the ``$defs`` names, and
    raises ``TypeError`` for a value of the wrong shape. The compiler erases the one-constructor ``Pattern`` type,
    so a Pattern converts as its source text.
    """
    schema, some, seq, is_ = a._Schema, a._SOME, a._seq, a._is
    single = (lambda v, h, d: some(a._schema(v, h, d)), lambda x: a._document(x))
    many = (
        lambda v, h, d: schema.SchemaList_Schemas(seq([a._schema(s, [*h, str(i)], d) for i, s in enumerate(is_(v, list))])),
        lambda x: [a._document(s) for s in x.Elements],
    )
    real = (lambda v, h, d: some(a._real(v)), lambda x: a._number(x))
    count = (lambda v, h, d: some(is_(a._number(a._real(v)), int)), lambda x: x)
    string = (lambda v, h, d: some(a._text(v)), lambda x: a._str(x))
    strs = lambda x: [a._str(n) for n in x.Elements]  # noqa: E731
    one_or_all = lambda x: strs(x)[0] if len(x) == 1 else strs(x)  # noqa: E731
    entries = lambda x: {a._str(k): a._document(s) for k, s in x.Elements}  # noqa: E731
    needs = lambda x: {a._str(k): strs(needed) for k, needed in x.Elements}  # noqa: E731
    return {
        "type": (lambda v, h, d: some(a._names([v] if isinstance(v, str) else v)), one_or_all),
        "properties": (lambda v, h, d: schema.PropertyList_Properties(a._keyed(v, h, d)), entries),
        "required": (lambda v, h, d: some(a._names(v)), strs),
        "patternProperties": (lambda v, h, d: schema.PatternList_Patterns(a._keyed(v, h, d)), entries),
        "enum": (lambda v, h, d: some(seq([a.to_json(m) for m in is_(v, list)])), lambda x: [a.from_json(m) for m in x.Elements]),
        "const": (lambda v, h, d: some(a.to_json(v)), lambda x: a.from_json(x)),
        "format": string,
        "pattern": string,
        **dict.fromkeys(("additionalProperties", "propertyNames", "items", "contains"), single),
        **dict.fromkeys(("not", "if", "then", "else"), single),
        **dict.fromkeys(("prefixItems", "anyOf", "oneOf", "allOf"), many),
        **dict.fromkeys(("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"), real),
        **dict.fromkeys(("minLength", "maxLength", "minItems", "maxItems", "minProperties", "maxProperties"), count),
        "uniqueItems": (lambda v, h, d: some(is_(v, bool)), lambda x: x),
        "dependentRequired": (lambda v, h, d: some(seq([(a._text(k), a._names(v[k])) for k in sorted(is_(v, dict))])), needs),
        "$ref": (lambda v, h, d: some(a._ref(v, d)), lambda x: "#/$defs" + quote(a._pointer([a._str(x)]), safe="/~!$&'()*+,;=:@")),
    }
