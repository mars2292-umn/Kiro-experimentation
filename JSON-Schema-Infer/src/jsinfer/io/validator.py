"""The Validator: the one producer of accept and reject verdicts in the package (Requirement 29.3).

Every verdict the pipeline, the Synthetic_Generator and the
Evaluation_Harness act on comes from ``Validator.is_valid``, which asks
jsonschema-rs with ``format`` asserted and its default regex engine. No other
validator library is imported anywhere under ``src/jsinfer/`` (a lint checks
it), and the Kernel's own checker never replaces this one: where both run, a
different verdict is reported as a defect.

A schema jsonschema-rs cannot compile (an unsupported ``pattern``, a
reference that does not resolve, a schema its meta-schema refuses) raises
``CompileError``. Nothing is then accepted or rejected (29.10).

``errors`` names each failing keyword by its absolute location in the schema
document, the JSON Pointer a reader can look up, not by the path the
evaluation took to reach it: a keyword reached through a ``$ref`` is named
under the ``$defs`` entry that holds it.

``satisfies_format`` and ``matches_pattern`` answer for one Format or one
Pattern and one string. Through the adapter they are the Kernel's
Format_Oracle and pattern oracle.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Final
from urllib.parse import unquote

import jsonschema_rs

from jsinfer.core.determinism import digest

DRAFTS: Final = ("draft-04", "draft-06", "draft-07", "2019-09", "2020-12")
DEFAULT_DRAFT: Final = "2020-12"
_CLASSES: Final = {
    "draft-04": jsonschema_rs.Draft4Validator,
    "draft-06": jsonschema_rs.Draft6Validator,
    "draft-07": jsonschema_rs.Draft7Validator,
    "2019-09": jsonschema_rs.Draft201909Validator,
    "2020-12": jsonschema_rs.Draft202012Validator,
}
META_SCHEMAS: Final = {
    "draft-04": "http://json-schema.org/draft-04/schema#",
    "draft-06": "http://json-schema.org/draft-06/schema#",
    "draft-07": "http://json-schema.org/draft-07/schema#",
    "2019-09": "https://json-schema.org/draft/2019-09/schema",
    "2020-12": "https://json-schema.org/draft/2020-12/schema",
}


def _bare(uri: str) -> str:
    """A meta-schema URI without its scheme and without a trailing ``#``: the `http` and `https` forms name one draft."""
    return uri.removeprefix("https://").removeprefix("http://").rstrip("#")


_BY_URI: Final = {_bare(uri): draft for draft, uri in META_SCHEMAS.items()}


class CompileError(ValueError):
    """jsonschema-rs could not compile a schema. No document is accepted or rejected against it."""

    def __init__(self, schema_digest: str, failure: str, schema: Any = None) -> None:
        super().__init__(f"the schema with digest {schema_digest} cannot be compiled: {failure}")
        self.schema_digest = schema_digest
        self.failure = failure
        self.schema = schema

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.schema_digest, self.failure, self.schema)


def declared_draft(schema: Any) -> str | None:
    """The draft a schema declares with ``$schema``, or None when it declares none or one that is not supported."""
    uri = schema.get("$schema") if isinstance(schema, dict) else None
    return _BY_URI.get(_bare(uri)) if isinstance(uri, str) and uri.startswith(("http://", "https://")) else None


def _draft(draft: str | None, schema: Any) -> str:
    chosen = draft or declared_draft(schema) or DEFAULT_DRAFT
    if chosen not in DRAFTS:
        raise ValueError(f"{chosen!r} is not a supported draft; the drafts are {', '.join(DRAFTS)}")
    return chosen


@dataclass(eq=False)
class Compiled:
    """A compiled schema. The compiled form is not sent to a worker: it is built again there on first use."""

    schema: Any
    draft: str
    digest: str
    _validator: Any = field(default=None, repr=False)

    def __getstate__(self) -> dict[str, Any]:
        return {"schema": self.schema, "draft": self.draft, "digest": self.digest, "_validator": None}

    @property
    def validator(self) -> Any:
        if self._validator is None:
            self._validator = _build(self.schema, self.draft, self.digest)
        return self._validator


def _build(schema: Any, draft: str, schema_digest: str) -> Any:
    try:
        return _CLASSES[draft](schema, validate_formats=True)
    except (jsonschema_rs.ValidationError, jsonschema_rs.ReferencingError, ValueError, TypeError) as error:
        failure = getattr(error, "message", None) or str(error)
        raise CompileError(schema_digest, failure, schema) from None


@dataclass(frozen=True, order=True)
class ErrorInfo:
    """One failure: the failing keyword's location in the schema document, the failing value's location in the instance."""

    keyword_location: str  # a JSON Pointer into the schema document
    instance_location: str  # a JSON Pointer into the instance
    message: str = field(default="", compare=False)


def _pointer(tokens: Any) -> str:
    return "".join("/" + str(token).replace("~", "~0").replace("/", "~1") for token in tokens)


def _tokens(pointer: str) -> list[str]:
    return [token.replace("~1", "/").replace("~0", "~") for token in pointer.split("/")[1:]]


def _at(document: Any, tokens: list[str]) -> Any:
    here = document
    for token in tokens:
        here = here[int(token)] if isinstance(here, list) else here[token]
    return here


def keyword_location(schema: Any, evaluation_path: Any) -> str:
    """The absolute location of the keyword an evaluation path ends at.

    An evaluation path names the keywords evaluation passed through, ``$ref``
    included. Each ``$ref`` on it is followed to the place in the schema
    document its value names (``#`` or ``#/<pointer>``), and the rest of the
    path continues from there.
    """
    location: list[str] = []
    for token in (str(token) for token in evaluation_path):
        location.append(token)
        if token in ("$ref", "$dynamicRef", "$recursiveRef"):
            try:
                target = _at(schema, location)
            except (KeyError, IndexError, ValueError, TypeError):
                continue  # not a reference keyword here: a property or a definition that happens to be named so
            if isinstance(target, str) and target.startswith("#") and (target == "#" or target.startswith("#/")):
                location = _tokens(unquote(target[1:]))  # a fragment is percent-encoded; the pointer is under that
    return _pointer(location)


# The keywords of a schema path that are followed by a name or an index; any other is followed by a keyword.
_NAMED_BELOW: Final = ("properties", "patternProperties", "$defs", "definitions", "dependentSchemas", "allOf", "anyOf", "oneOf", "prefixItems")
# The keywords whose subschemas may reject a value without the schema rejecting it: only the keyword itself is a failure.
_TRIALS: Final = ("anyOf", "oneOf", "not", "contains", "if")


def _holds_empty_name(value: Any) -> bool:
    if isinstance(value, dict):
        return "" in value or any(_holds_empty_name(member) for member in value.values())
    return isinstance(value, list) and any(_holds_empty_name(element) for element in value)


def _is_failure(path: list[str], errors: dict[str, Any]) -> bool:
    """Whether an invalid unit of the evaluation output is a failure of the schema, and not of a subschema on trial."""
    at = 0
    while at < len(path):
        if path[at] in _TRIALS:
            # The units of `anyOf` and `oneOf` themselves may come without a message.
            own = at == len(path) - 1
            return own and (path[at] in ("anyOf", "oneOf") or (path[at] in ("not", "contains") and path[at] in errors))
        at += 2 if path[at] in _NAMED_BELOW else 1
    return bool(errors)


def _evaluated_errors(compiled: Compiled, instance: Any) -> list[tuple[list[str], str, str]]:
    """``(evaluation path, instance location, message)`` of every failure, from the evaluation output."""
    found = []
    for unit in compiled.validator.evaluate(instance).list()["details"]:
        path, errors = _tokens(unit["evaluationPath"]), unit.get("errors", {})
        if not unit["valid"] and _is_failure(path, errors):
            said = [text for name in sorted(errors) for text in ([errors[name]] if isinstance(errors[name], str) else errors[name])]
            found.append((path, unit["instanceLocation"], "; ".join(said)))
    return found


class Validator:
    """Compiles schemas with jsonschema-rs and answers for instances. One per process is enough; it caches."""

    def __init__(self) -> None:
        self._compiled: dict[tuple[str, str], Compiled] = {}
        self._verdicts: dict[tuple[str, str, str], bool] = {}

    def compile(self, schema: Any, draft: str | None = None) -> Compiled:
        """A compiled schema, with ``format`` asserted. The draft is the one passed in, else the one the schema
        declares, else 2020-12. Raises ``CompileError`` when jsonschema-rs cannot compile the schema."""
        chosen = _draft(draft, schema)
        try:
            key = (digest(schema), chosen)
        except (TypeError, ValueError) as error:
            raise CompileError("(none)", f"the schema is not JSON: {error}", schema) from None
        held = self._compiled.get(key)
        if held is None:
            held = Compiled(schema, chosen, key[0])
            held.validator  # noqa: B018 - compile now, so that an uncompilable schema is refused here
            self._compiled[key] = held
        return held

    def is_valid(self, compiled: Compiled, instance: Any) -> bool:
        """Whether the schema accepts the instance: the only source of accept and reject results in the package."""
        return bool(compiled.validator.is_valid(instance))

    def errors(self, compiled: Compiled, instance: Any) -> list[ErrorInfo]:
        """Every failure jsonschema-rs reports, in canonical order: keyword location, then instance location."""
        if _holds_empty_name(instance) or _holds_empty_name(compiled.schema):
            named = {ErrorInfo(keyword_location(compiled.schema, path), place, message) for path, place, message in _evaluated_errors(compiled, instance)}
            return sorted(named, key=lambda info: (info.keyword_location, info.instance_location, info.message))
        found = {
            ErrorInfo(keyword_location(compiled.schema, error.evaluation_path), _pointer(error.instance_path), error.message)
            for error in compiled.validator.iter_errors(instance)
        }
        return sorted(found, key=lambda info: (info.keyword_location, info.instance_location, info.message))

    def meta_errors(self, schema: Any, draft: str = DEFAULT_DRAFT) -> list[str]:
        """Why a schema is not a schema of ``draft``, by that draft's meta-schema; empty when it is one."""
        if draft not in DRAFTS:
            raise ValueError(f"{draft!r} is not a supported draft; the drafts are {', '.join(DRAFTS)}")
        if isinstance(schema, bool):
            return ["a boolean is not a schema in draft-04"] if draft == "draft-04" else []
        if not isinstance(schema, dict):
            return [f"a schema is an object or a boolean, not {type(schema).__name__}"]
        try:
            jsonschema_rs.meta.validate({**schema, "$schema": META_SCHEMAS[draft]})
        except jsonschema_rs.ValidationError as error:
            return [f"{_pointer(error.instance_path) or '(the schema)'}: {error.message}"]
        except (jsonschema_rs.ReferencingError, ValueError, TypeError) as error:
            return [str(error)]
        return []

    def _answer(self, keyword: str, name: str, text: str) -> bool:
        key = (keyword, name, text)
        held = self._verdicts.get(key)
        if held is None:
            held = self._verdicts[key] = self.is_valid(self.compile({keyword: name}, DEFAULT_DRAFT), text)
        return held

    def satisfies_format(self, fmt: str, text: str) -> bool:
        """Whether the string satisfies the Format, as ``{"format": fmt}`` decides it. A Format jsonschema-rs does
        not know accepts every string."""
        return self._answer("format", fmt, text)

    def matches_pattern(self, pattern: str, text: str) -> bool:
        """Whether the Pattern matches somewhere in the string, as ``{"pattern": pattern}`` decides it.
        ``CompileError`` for a Pattern jsonschema-rs cannot compile: such a Pattern has no verdict."""
        return self._answer("pattern", pattern, text)
