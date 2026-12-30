"""The Schema_Loader: a schema document, of any supported draft, as a draft 2020-12 Schema_Model.

Loading has four steps.

1. Entry checks. The input must be JSON (``json``), its root an object or a
   boolean (``root``), and the document valid against the meta-schema of its
   draft (``meta``). A failure raises ``SchemaLoadError`` and no model is
   returned (Requirement 2.12).
2. Dialect. The root ``$schema`` names draft-04, draft-06, draft-07, draft
   2019-09 or draft 2020-12, in its ``http`` or ``https`` form, with or
   without a trailing ``#``. With no ``$schema``, or another URI, the schema
   is read as draft 2020-12 and the model says the dialect was assumed
   (2.11).
3. Draft translation. For the four older drafts the draft's own keywords
   are rewritten as their draft 2020-12 equivalents, and what the declared
   draft ignores is discarded and recorded: ``additionalItems`` without
   array-form ``items``, every keyword beside a ``$ref`` in draft-04 to
   draft-07, and every keyword or Format that a later draft introduced
   (``const`` in a draft-04 schema), which the declared draft does not know.
   Annotations are kept, since they assert nothing. What draft 2020-12
   would not take is discarded and recorded as well: an entry of ``$defs``
   that is no schema and an annotation of the wrong type, under a draft that
   does not know the keyword and so lets anything stand there, and a root
   ``$id`` with a fragment, which names no resource. For every dialect,
   ``definitions`` becomes ``$defs``: a reference into it resolves under any
   draft. Every local ``$ref`` is rewritten to follow (2.5). The Validator
   gives the result the same verdicts as it gives the original under its
   declared draft, with one exception that has no draft 2020-12 form and is
   recorded on the model as approximated: ``integer`` in draft-04 does not
   include a number written with a zero fraction (``1.0``).
4. Keyword parsing. Supported keywords become the model. A keyword no draft
   in play defines is left out and recorded as ignored. A construct that is
   defined but not supported is left out and recorded as unsupported, which
   makes the model partially supported; the rest is loaded (2.6, 2.10).

The walk knows keyword positions from name positions: a property called
``multipleOf`` under ``properties`` is a name, not a keyword.

"""

from __future__ import annotations

from typing import Any, Final
from urllib.parse import quote, unquote

from jsinfer.core.schema_model import (
    ANNOTATION_KEYWORDS,
    BOUND_KEYWORDS,
    SUBSCHEMA_DICT_KEYWORDS,
    SUBSCHEMA_KEYWORDS,
    SUBSCHEMA_LIST_KEYWORDS,
    SchemaModel,
    SchemaNode,
    join_pointer,
    resolve_pointer,
    walk,
)
from jsinfer.io.emit import VOCABULARY
from jsinfer.io.ingest import ParseFailure, parse_document
from jsinfer.io.validator import DEFAULT_DRAFT, Validator, declared_draft

CHECKS: Final = ("json", "root", "meta")
MAX_SCHEMA_DEPTH: Final = 255
"""The deepest nesting of a schema document: what jsonschema-rs compiles. The schema of nested objects takes two
levels for each level of the documents, so the limit of a document would refuse schemas the Inferrer emits."""
OLDER_DRAFTS: Final = ("draft-04", "draft-06", "draft-07", "2019-09")
# Keywords whose value is taken into the model as it is.
VALUE_KEYWORDS: Final = ("type", "required", "enum", "const", "format", "pattern", *BOUND_KEYWORDS, "uniqueItems", "dependentRequired")
# Keywords an older draft defines and draft 2020-12 does not.
_OLDER_KEYWORDS: Final = {
    "draft-04": ("id", "definitions", "dependencies", "additionalItems"),
    "draft-06": ("definitions", "dependencies", "additionalItems"),
    "draft-07": ("definitions", "dependencies", "additionalItems"),
    "2019-09": ("definitions", "dependencies", "additionalItems", "$recursiveRef", "$recursiveAnchor"),
    "2020-12": (),
}
# In draft-04 to draft-07 every keyword beside `$ref` is ignored. These stay: they assert nothing, and a
# reference may point into them.
_KEPT_BESIDE_REF: Final = ("$ref", "$schema", "id", "$id", "definitions", "$defs", "$comment")
_REF_ALONE: Final = ("draft-04", "draft-06", "draft-07")
# The keywords each draft introduced. A schema of an earlier draft that holds one is not constrained by it: the
# declared draft ignores a keyword it does not know.
_ADDED: Final = {
    "draft-06": ("const", "contains", "propertyNames", "examples", "$id"),
    "draft-07": ("if", "then", "else", "$comment", "readOnly", "writeOnly", "contentEncoding", "contentMediaType"),
    "2019-09": ("$defs", "dependentRequired", "dependentSchemas", "unevaluatedItems", "unevaluatedProperties", "minContains", "maxContains",
                "$anchor", "deprecated", "contentSchema", "$recursiveRef", "$recursiveAnchor"),
    "2020-12": ("prefixItems", "$dynamicRef", "$dynamicAnchor"),
}  # fmt: skip
# The Formats the Validator asserts from each draft on; under an earlier draft it accepts every string for them.
_FORMATS_ADDED: Final = {
    "draft-06": ("uri-reference", "uri-template", "json-pointer"),
    "draft-07": ("idn-hostname", "iri", "iri-reference", "relative-json-pointer"),
    "2019-09": ("duration", "uuid"),
    "2020-12": (),
}
# Kept although newer than the declared draft: annotations assert nothing, and a reference may point into `$defs`.
_KEPT_THOUGH_NEWER: Final = ("examples", "$comment", "readOnly", "writeOnly", "deprecated", "$defs")
# What draft 2020-12 requires of the annotations an older draft does not check, because it does not know them.
_ANNOTATION_TYPES: Final = {"examples": list, "$comment": str, "readOnly": bool, "writeOnly": bool, "deprecated": bool}
_DRAFT_ORDER: Final = ("draft-04", "draft-06", "draft-07", "2019-09", "2020-12")


def _later(table: dict[str, tuple[str, ...]], draft: str) -> frozenset[str]:
    """What the drafts after ``draft`` introduced, by ``table``."""
    return frozenset(name for later in _DRAFT_ORDER[_DRAFT_ORDER.index(draft) + 1 :] for name in table[later])
_URI_SAFE: Final = "/~!$&'()*+,;=:@"


class SchemaLoadError(ValueError):
    """A schema that cannot be loaded: which check failed, and for a syntax error where."""

    def __init__(self, check: str, message: str, line: int | None = None, col: int | None = None) -> None:
        where = f" (line {line}, column {col})" if line is not None else ""
        super().__init__(f"{check}: {message}{where}")
        self.check = check
        self.message = message
        self.line = line
        self.col = col

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.check, self.message, self.line, self.col)


def _is_local_pointer(reference: Any) -> bool:
    return isinstance(reference, str) and (reference == "#" or reference.startswith("#/"))


class _Translation:
    """Rewrites a document of its declared draft as a draft 2020-12 document."""

    def __init__(self, draft: str, validator: Validator) -> None:
        self.draft = draft
        self.validator = validator
        self.older = draft in OLDER_DRAFTS
        self.newer_keywords = _later(_ADDED, draft).difference(_KEPT_THOUGH_NEWER)
        self.newer_formats = _later(_FORMATS_ADDED, draft)
        self.approximated: list[tuple[str, str]] = []
        self.locations: dict[str, str] = {}  # pointer of a subschema in the source -> its pointer in the result
        self.sources: dict[str, str] = {}  # the reverse
        self.renamed: dict[str, dict[str, str]] = {}  # pointer in the result -> {keyword there: keyword in the source}
        self.ignored: list[tuple[str, str]] = []
        self.log: list[tuple[str, str, str]] = []
        self._references: list[dict[str, Any]] = []

    def run(self, document: Any) -> Any:
        result = self._node(document, "", "")
        for holder in self._references:
            target = unquote(holder["$ref"][1:])
            moved = self.locations.get(target)
            if moved is not None and moved != target:
                holder["$ref"] = "#" + quote(moved, safe=_URI_SAFE)
        return result

    def _rename(self, entries: dict[str, tuple[str, Any]], old: str, new: str, old_pointer: str, new_pointer: str, value: Any = None) -> None:
        """Move the entry of keyword ``old`` to keyword ``new``; when ``new`` is taken, the older spelling is ignored."""
        source, held = entries.pop(old)
        if new in entries:
            self.ignored.append((join_pointer(old_pointer, source), source))
            return
        entries[new] = (source, held if value is None else value)
        self.log.append((source, join_pointer(old_pointer, source), join_pointer(new_pointer, new)))

    def _ignore(self, entries: dict[str, tuple[str, Any]], keyword: str, old_pointer: str) -> None:
        source = entries.pop(keyword)[0]
        self.ignored.append((join_pointer(old_pointer, source), source))

    def _drop_unchecked_definitions(self, entries: dict[str, tuple[str, Any]], old_pointer: str) -> None:
        """Ignore what `$defs` holds besides schemas. The meta-schemas of these drafts do not know the keyword, so none checked it."""
        held = entries["$defs"][1]
        if not isinstance(held, dict):
            self._ignore(entries, "$defs", old_pointer)
            return
        wrong = [name for name, entry in held.items() if not isinstance(entry, dict | bool) or self.validator.meta_errors(entry, self.draft)]
        self.ignored += [(join_pointer(old_pointer, "$defs", name), "$defs") for name in wrong]
        entries["$defs"] = ("$defs", {name: entry for name, entry in held.items() if name not in wrong})

    def _node(self, old: Any, old_pointer: str, new_pointer: str) -> Any:
        if not isinstance(old, dict):
            return old
        self.locations[old_pointer], self.sources[new_pointer] = new_pointer, old_pointer
        entries: dict[str, tuple[str, Any]] = {key: (key, value) for key, value in old.items()}  # keyword -> (keyword in the source, value)

        if self.draft in _REF_ALONE and isinstance(old.get("$ref"), str):
            for key in [key for key in entries if key not in _KEPT_BESIDE_REF]:
                self.ignored.append((join_pointer(old_pointer, key), key))
                del entries[key]
        # What a later draft introduced: the declared draft does not know it and gives it no effect.
        newer = [key for key in entries if key in self.newer_keywords]
        if "format" in entries and entries["format"][1] in self.newer_formats:
            newer.append("format")
        for key in newer:
            self.ignored.append((join_pointer(old_pointer, key), key))
            del entries[key]
        if self.draft in _REF_ALONE and "$defs" in entries:
            self._drop_unchecked_definitions(entries, old_pointer)
        for key, wanted in _ANNOTATION_TYPES.items():
            if key in entries and not isinstance(entries[key][1], wanted):
                self._ignore(entries, key, old_pointer)
        if self.draft == "draft-04":
            held = entries.get("type", (None, None))[1]
            if held == "integer" or (isinstance(held, list) and "integer" in held):
                self.approximated.append((join_pointer(old_pointer, "type"), "type"))  # see the module docstring
            if "id" in entries:
                self._rename(entries, "id", "$id", old_pointer, new_pointer)
            for flag, bound in (("exclusiveMinimum", "minimum"), ("exclusiveMaximum", "maximum")):
                if flag in entries and isinstance(entries[flag][1], bool):
                    exclusive = entries.pop(flag)[1]
                    if exclusive and bound in entries:
                        self._rename(entries, bound, flag, old_pointer, new_pointer)  # the bound becomes the exclusive bound
                    elif exclusive:
                        self.ignored.append((join_pointer(old_pointer, flag), flag))
        if old_pointer == "" and self.older and "$id" in entries and str(entries["$id"][1]).partition("#")[2]:
            self._ignore(entries, "$id", old_pointer)
        if self.older and isinstance(entries.get("items", (None, None))[1], list):
            self._rename(entries, "items", "prefixItems", old_pointer, new_pointer)
            if "additionalItems" in entries:
                self._rename(entries, "additionalItems", "items", old_pointer, new_pointer)
        elif self.older and "additionalItems" in entries:
            self.ignored.append((join_pointer(old_pointer, "additionalItems"), "additionalItems"))
            del entries["additionalItems"]
        if self.older and isinstance(entries.get("dependencies", (None, None))[1], dict):
            given = entries.pop("dependencies")[1]
            lists = {name: needed for name, needed in given.items() if isinstance(needed, list)}
            schemas = {name: needed for name, needed in given.items() if not isinstance(needed, list)}
            if lists and "dependentRequired" not in entries:
                entries["dependentRequired"] = ("dependencies", lists)
                self.log += [
                    ("dependencies", join_pointer(old_pointer, "dependencies", name), join_pointer(new_pointer, "dependentRequired", name))
                    for name in sorted(lists)
                ]
            if schemas:
                entries["dependencies"] = ("dependencies", schemas)  # schema-valued entries: left for parsing to record
        # `definitions` is `$defs` under its older name. A reference into it resolves under every draft, so it is
        # taken over for every dialect; an entry whose name `$defs` already holds is ignored.
        if isinstance(entries.get("definitions", (None, None))[1], dict) and isinstance(entries.get("$defs", ("", {}))[1], dict):
            older, merged = entries.pop("definitions")[1], dict(entries.get("$defs", ("", {}))[1])
            origin: dict[str, str] = dict.fromkeys(merged, "$defs")
            for name in older:
                if name in merged:
                    self.ignored.append((join_pointer(old_pointer, "definitions", name), "definitions"))
                else:
                    merged[name], origin[name] = older[name], "definitions"
            entries["$defs"] = ("$defs", merged)
            self.log.append(("definitions", join_pointer(old_pointer, "definitions"), join_pointer(new_pointer, "$defs")))
        else:
            origin = {}

        result: dict[str, Any] = {}
        names = {new: source for new, (source, _) in entries.items() if new != source}
        if names:
            self.renamed[new_pointer] = names
        for new, (source, value) in entries.items():
            before, after = join_pointer(old_pointer, source), join_pointer(new_pointer, new)
            if new in SUBSCHEMA_KEYWORDS:
                result[new] = self._node(value, before, after)
            elif new in SUBSCHEMA_LIST_KEYWORDS and isinstance(value, list):
                result[new] = [self._node(member, join_pointer(before, i), join_pointer(after, i)) for i, member in enumerate(value)]
            elif new == "$defs" and isinstance(value, dict):
                result[new] = {
                    name: self._node(member, join_pointer(old_pointer, origin.get(name, source), name), join_pointer(after, name))
                    for name, member in value.items()
                }
            elif new in SUBSCHEMA_DICT_KEYWORDS and isinstance(value, dict):
                result[new] = {name: self._node(member, join_pointer(before, name), join_pointer(after, name)) for name, member in value.items()}
            else:
                result[new] = value
        if _is_local_pointer(result.get("$ref")):
            self._references.append(result)
        return result


class SchemaLoader:
    """Loads schema documents. It uses a Validator for the meta-schema check."""

    def __init__(self, validator: Validator | None = None) -> None:
        self.validator = validator or Validator()

    def load(self, source: bytes | str | dict[str, Any] | bool) -> SchemaModel:
        """The Schema_Model of a schema given as bytes, text, or a parsed document. Raises ``SchemaLoadError``."""
        document: Any = source
        if isinstance(source, bytes | str):
            try:
                document, _ = parse_document(source.encode("utf-8") if isinstance(source, str) else source, MAX_SCHEMA_DEPTH)
            except ParseFailure as failure:
                raise SchemaLoadError("json", failure.reason, failure.line, failure.column) from None
            except UnicodeEncodeError:
                raise SchemaLoadError("json", "a string with an unpaired surrogate", 1, 1) from None
        if not isinstance(document, dict | bool):
            raise SchemaLoadError("root", f"the root of a schema is an object or a boolean, not {type(document).__name__}")
        declared = declared_draft(document)
        draft = declared or DEFAULT_DRAFT
        problems = self.validator.meta_errors(document, draft)
        if problems:
            raise SchemaLoadError("meta", f"not a valid {draft} schema: {problems[0]}")

        translation = _Translation(draft, self.validator)
        document = translation.run(document)
        model = SchemaModel(
            SchemaNode(), dialect_assumed=declared is None, ignored=list(translation.ignored), translations=list(translation.log),
            approximated=sorted(translation.approximated),
        )  # fmt: skip
        if isinstance(document, dict) and declared is None and "$schema" in document:
            model.unsupported.append(("/$schema", "$schema"))  # a URI that names no supported draft
        model.root = self._parse(document, "", model, translation, draft, top=True)
        self._drop_unresolved_references(model, translation)
        model.ignored.sort()
        model.unsupported.sort()
        return model

    def _parse(self, document: Any, pointer: str, model: SchemaModel, translation: _Translation, draft: str, *, top: bool = False) -> SchemaNode:
        if isinstance(document, bool):
            return SchemaNode(boolean=document)
        source_pointer = translation.sources.get(pointer, pointer)
        renamed = translation.renamed.get(pointer, {})
        defined = VOCABULARY.union(_OLDER_KEYWORDS[draft])
        kw: dict[str, Any] = {}
        for key, value in document.items():
            source_key = renamed.get(key, key)
            here = join_pointer(source_pointer, source_key)
            below = join_pointer(pointer, key)
            if key == "$schema":
                if not top:
                    model.unsupported.append((here, source_key))
            elif key == "$id":
                if top:
                    kw[key] = value
                else:
                    model.unsupported.append((here, source_key))
            elif key == "$ref":
                if _is_local_pointer(value):
                    kw[key] = value  # whether it resolves is decided once the whole model is built
                else:
                    model.unsupported.append((here, source_key))
            elif key in VALUE_KEYWORDS or key in ANNOTATION_KEYWORDS or key.startswith("x-"):
                kw[key] = value
            elif key in SUBSCHEMA_KEYWORDS:
                kw[key] = self._parse(value, below, model, translation, draft)
            elif key in SUBSCHEMA_LIST_KEYWORDS:
                kw[key] = [self._parse(member, join_pointer(below, i), model, translation, draft) for i, member in enumerate(value)]
            elif key in SUBSCHEMA_DICT_KEYWORDS:
                kw[key] = {name: self._parse(member, join_pointer(below, name), model, translation, draft) for name, member in value.items()}
            elif key == "dependencies" and key in defined and isinstance(value, dict):
                model.unsupported += [(join_pointer(here, name), source_key) for name in sorted(value)]  # schema-valued entries
            elif key in defined:
                model.unsupported.append((here, source_key))
            else:
                model.ignored.append((here, source_key))
        return SchemaNode(kw=kw)

    def _drop_unresolved_references(self, model: SchemaModel, translation: _Translation) -> None:
        """A local `$ref` must name a schema of the model; one that does not is an unsupported construct."""
        for pointer, node in list(walk(model.root)):
            reference = node.kw.get("$ref") if node.boolean is None else None
            if reference is None:
                continue
            try:
                target = resolve_pointer(model.root, unquote(reference[1:], errors="strict"))
            except (KeyError, ValueError):
                target = None
            if not isinstance(target, SchemaNode):
                del node.kw["$ref"]
                source = translation.renamed.get(pointer, {}).get("$ref", "$ref")
                model.unsupported.append((join_pointer(translation.sources.get(pointer, pointer), source), source))


def load_schema(source: bytes | str | dict[str, Any] | bool) -> SchemaModel:
    """The Schema_Model of a schema document: its content as ``bytes`` or ``str``, or parsed. Raises ``SchemaLoadError``."""
    return SchemaLoader().load(source)


def translation_log(model: SchemaModel) -> list[tuple[str, str, str]]:
    """Each keyword draft translation rewrote, with its pointer in the source and its pointer in the model."""
    return sorted(model.translations, key=lambda entry: (entry[1], entry[2], entry[0]))
