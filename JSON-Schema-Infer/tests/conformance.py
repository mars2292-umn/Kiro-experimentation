"""The Validator/Kernel conformance check (Requirement 39.6 (a)).

``assert_verdicts_agree`` runs one schema against values twice: through the
Kernel's proven ``Check``, with the Validator as its Format_Oracle and
pattern oracle, and through the Validator itself with ``format`` asserted. The
two must give the same verdict for every value. A difference is a defect in
the Kernel, the Validator or the adapter, and is never resolved in favor of
either: the test that found it fails and prints both verdicts.

On a ``Reject`` the keyword the Kernel names must be one the Validator
reports. The two name the same keyword in the same place, with two
exceptions that are written into the comparison:

- For a failing ``propertyNames`` the Kernel names the ``propertyNames``
  keyword and the Validator the keyword inside its subschema that the name
  fails, so there a Validator location under the Kernel's counts.
- jsonschema-rs 0.61.2 leaves empty reference tokens out of every path it
  reports: a keyword under a property named ``""`` is reported one level up
  (``/properties/type`` for ``/properties//type``). The locations are
  therefore compared with empty tokens removed from both. This is a defect of
  the library's error paths, not of its verdicts.

A schema jsonschema-rs cannot compile has no verdict (Requirement 29.10), so
there is nothing to compare: it is counted and skipped like a schema the
adapter refuses, unless the Inferrer emitted it.

A schema the adapter refuses is counted and skipped when it was generated or
comes from a corpus. A schema the Inferrer emitted is never skipped
(``emitted=True``): a refusal fails the test, as the pipeline treats it as an
internal error.

Every property test that makes the Inferrer emit a schema calls this helper
on that schema and the documents it was inferred from.
"""

from __future__ import annotations

import json
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any

from jsinfer.io.validator import CompileError, Validator
from jsinfer.kernel import adapter


@dataclass
class ConformanceCount:
    """What a run of conformance checks covered."""

    schemas: int = 0
    skipped: int = 0  # schemas the adapter refused
    uncompilable: int = 0  # schemas jsonschema-rs could not compile: no verdict to compare
    values: int = 0
    accepted: int = 0
    rejected: int = 0
    skipped_constructs: dict[str, int] = field(default_factory=dict)

    def report(self) -> str:
        constructs = ", ".join(f"{name} x{count}" for name, count in sorted(self.skipped_constructs.items()))
        return (
            f"{self.schemas} schemas checked on {self.values} values ({self.accepted} accepted, {self.rejected} rejected); "
            f"{self.skipped} schemas outside what the Kernel holds were skipped" + (f" ({constructs})" if constructs else "")
            + f"; {self.uncompilable} schemas the Validator could not compile were skipped"
        )


COUNT = ConformanceCount()
"""The checks made in this process so far."""


def _shown(value: Any) -> str:
    return json.dumps(value, ensure_ascii=True, sort_keys=True, default=repr)


def _without_empty_tokens(pointer: str) -> str:
    return "".join("/" + token for token in pointer.split("/")[1:] if token)


def _names_a_reported_keyword(keyword: str, reported: list[str]) -> bool:
    wanted, found = _without_empty_tokens(keyword), [_without_empty_tokens(location) for location in reported]
    if wanted in found:
        return True
    return keyword.rsplit("/", 1)[-1] == "propertyNames" and any(location.startswith(wanted + "/") for location in found)


def assert_verdicts_agree(schema: Any, values: Iterable[Any], validator: Validator, *, emitted: bool = False, count: ConformanceCount = COUNT) -> bool:
    """Check that the Kernel's ``Check`` and the Validator agree on every value. Returns False when the schema was
    skipped because the adapter refuses it or the Validator cannot compile it; raises ``AssertionError`` on a difference."""
    try:
        root = adapter.to_root(schema)
    except adapter.KernelUnsupported as refusal:
        if emitted:
            raise AssertionError(f"an emitted schema is outside what the Kernel holds: {refusal}\nschema: {_shown(schema)}") from None
        count.skipped += 1
        count.skipped_constructs[refusal.construct] = count.skipped_constructs.get(refusal.construct, 0) + 1
        return False
    try:
        compiled = validator.compile(schema)
    except CompileError as failure:
        if emitted:
            raise AssertionError(f"an emitted schema cannot be compiled: {failure}\nschema: {_shown(schema)}") from None
        count.uncompilable += 1
        return False
    oracle = adapter.oracles(validator)
    count.schemas += 1
    for value in values:
        verdict = adapter.check(root, adapter.to_json(value), oracle)
        accepted = validator.is_valid(compiled, value)
        count.values += 1
        count.accepted += accepted
        count.rejected += not accepted
        if (verdict is None) != accepted:
            raise AssertionError(
                "the Kernel and the Validator disagree\n"
                f"schema:    {_shown(schema)}\nvalue:     {_shown(value)}\n"
                f"Kernel:    {'accept' if verdict is None else f'reject at keyword {verdict[0]!r}, value {verdict[1]!r}'}\n"
                f"Validator: {'accept' if accepted else 'reject'}"
            )
        if verdict is not None:
            reported = [error.keyword_location for error in validator.errors(compiled, value)]
            if not _names_a_reported_keyword(verdict[0], reported):
                raise AssertionError(
                    "the Kernel rejects at a keyword the Validator does not report\n"
                    f"schema:    {_shown(schema)}\nvalue:     {_shown(value)}\n"
                    f"Kernel:    {verdict[0]!r}\nValidator: {reported}"
                )
    return True


_TYPE_ORDER = ("null", "boolean", "integer", "number", "string", "array", "object")


def _canonical_document(document: Any) -> Any:
    """A schema document with its four set-like lists sorted and without repeats, and nothing else changed."""
    from jsinfer.core.jsonvalue import value_order

    if not isinstance(document, dict):
        return document
    out: dict[str, Any] = {}
    for keyword, value in document.items():
        if keyword in ("additionalProperties", "propertyNames", "items", "contains", "not", "if", "then", "else"):
            out[keyword] = _canonical_document(value)
        elif keyword in ("prefixItems", "anyOf", "oneOf", "allOf"):
            out[keyword] = [_canonical_document(member) for member in value]
        elif keyword in ("properties", "patternProperties", "$defs"):
            out[keyword] = {name: _canonical_document(member) for name, member in value.items()}
        elif keyword == "type" and isinstance(value, list):
            out[keyword] = [name for name in _TYPE_ORDER if name in value]
        elif keyword == "required":
            out[keyword] = sorted(set(value))
        elif keyword == "enum":
            by_key = {value_order(member): member for member in value}
            out[keyword] = [by_key[key] for key in sorted(by_key)]
        elif keyword == "dependentRequired":
            out[keyword] = {name: sorted(set(needed)) for name, needed in value.items()}
        else:
            out[keyword] = value
    return out


def canonical_root(model: Any) -> Any:
    """The Kernel ``Root`` of the canonical form of a Schema_Model: the target of conformance check (c).

    Until the Kernel holds ``Canon``, this stand-in sorts and deduplicates the
    four set-like lists (``required``, ``enum``, ``type``, each
    ``dependentRequired`` list) of the model's document and changes nothing
    else. The draft is named in the root object, as in every emitted schema.
    """
    from jsinfer.core.schema_model import node_to_document

    document = _canonical_document(node_to_document(model.root))
    if isinstance(document, dict):
        document = {**document, "$schema": "https://json-schema.org/draft/2020-12/schema"}
    return adapter.to_root(document)
