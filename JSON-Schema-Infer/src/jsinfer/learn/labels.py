"""Ground-truth labels: what a schema itself says about each Judgment_Call (Requirements 22.4, 22.5).

``derive_labels`` walks a schema with the Path stepping of the Inferrer:
``properties`` adds a key step, ``patternProperties`` and a schema-valued
``additionalProperties`` add ``{*}``, ``items`` and ``prefixItems`` add
``[*]``. ``$ref``, ``anyOf``, ``oneOf``, ``allOf``, ``then`` and ``else``
add no step: their subschemas say something about the same value, so they
reach the same Path. ``not``, ``if``, ``contains`` and ``propertyNames``
describe no value a document holds at a Path of its own and are not entered.

At each Path every schema object reached there is read by the rules of 22.4:

======================  =======================================================
record_or_map           record: ``properties``; map: ``patternProperties`` or
                        ``additionalProperties`` with a schema object, without
                        ``properties``
closed_or_open_record   closed: a Record with ``additionalProperties: false``;
                        open: a Record where it is ``true`` or a schema object
tuple_or_list           tuple: ``prefixItems``; list: ``items`` without it
closed_or_open_enum     closed: a scalar subschema with ``enum`` or ``const``;
                        open: ``type`` names string, integer or number, and
                        there is neither
merge_or_split          split: ``anyOf`` or ``oneOf`` with two or more object
                        branches; merged: exactly one object subschema at the
                        Path
======================  =======================================================

An object subschema is a schema object that describes an object: ``type``
names ``object``, or there is no ``type`` and it holds ``properties``,
``patternProperties`` or ``additionalProperties``. A branch that holds only
``required`` adds a condition to an object described elsewhere and is none.
Keywords about a type that ``type`` rules out are not read.

Every Path reached has an entry for each kind. It is ``unknown`` when no rule
applies there, and when subschemas at the Path give different labels.

A ``$ref`` is recursive when its target leads back to it. The walk follows at
most ``max_depth`` recursive references on the way to a Path.

Semantic types (21.6)
---------------------
``semantic_label`` gives the ground truth of the Semantic_Type_Classifier for
a field: the Format it declares, one of the ten; else the type
``SEMANTIC_NAMES`` gives its normalized name; else ``none``. A field whose
``type`` admits no string is ``none``: every semantic type is one of strings.

=============  ==============================================================
date-time      createdAt, updatedAt, modifiedAt, deletedAt, publishedAt,
               startedAt, finishedAt, expiresAt, timestamp, dateTime,
               lastModified, lastUpdated
date           date, birthDate, dateOfBirth, birthday, dob, startDate,
               endDate, dueDate, releaseDate
time           timeOfDay, openingTime, closingTime
duration       duration, ttl, timeToLive
email          email, eMail, emailAddress, mail, contactEmail
hostname       hostname, host, hostName, domain, domainName, fqdn
ipv4           ip, ipAddress, ipAddr, ipv4, ipv4Address
ipv6           ipv6, ipv6Address
uri            url, uri, href, link, website, homepage, homePage, webSite,
               imageUrl, baseUrl
uuid           uuid, guid
country-code   countryCode, country, isoCountry
currency       currency, currencyCode
phone          phone, phoneNumber, telephone, tel, mobile, mobileNumber,
               mobilePhone, fax, faxNumber
language-tag   locale, lang, language, languageCode, languageTag
hex-color      color, colour, hexColor, backgroundColor, foregroundColor,
               textColor
semver         version, semver, semanticVersion, versionNumber
=============  ==============================================================

Each name stands for every spelling with the same normalized form. ``phone``
is an E.164 number.
"""

from __future__ import annotations

from collections import deque
from collections.abc import Iterable, Iterator
from typing import TYPE_CHECKING, Any, Final, TypeAlias
from urllib.parse import unquote

import numpy as np
from scipy.sparse import coo_array
from scipy.sparse.csgraph import connected_components

from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, Path, Step, key_step
from jsinfer.core.schema_model import SchemaModel, SchemaNode, resolve_pointer
from jsinfer.corpus.normalize import normalize_name
from jsinfer.values.formats import FORMATS

if TYPE_CHECKING:
    from jsinfer.learn.synth import GeneratedCollection

JudgmentKind: TypeAlias = str
Label: TypeAlias = str

JUDGMENT_CLASSES: Final[dict[JudgmentKind, tuple[Label, Label]]] = {
    "record_or_map": ("record", "map"),
    "closed_or_open_record": ("closed", "open"),
    "tuple_or_list": ("tuple", "list"),
    "closed_or_open_enum": ("closed", "open"),
    "merge_or_split": ("merged", "split"),
}
"""The two classes of each Judgment_Call kind, class 0 first. The one place that fixes the order: the featurizers,
the Decision_Models, ``feature_spec.json`` and the DecisionEngine read it from here."""

UNKNOWN: Final[Label] = "unknown"

_OBJECT_KEYWORDS: Final = ("properties", "patternProperties", "additionalProperties")
_BRANCHES: Final = ("anyOf", "oneOf")
_OPEN_SCALARS: Final = ("string", "integer", "number")


def _types(node: SchemaNode) -> list[str] | None:
    held = node.kw.get("type")
    return [held] if isinstance(held, str) else held


def _admits(node: SchemaNode, name: str) -> bool:
    types = _types(node)
    return types is None or name in types


def is_object_subschema(node: SchemaNode) -> bool:
    """Whether a schema object describes an object itself, not through a subschema."""
    types = _types(node)
    return "object" in types if types is not None else any(keyword in node.kw for keyword in _OBJECT_KEYWORDS)


class SchemaGraph:
    """The subschemas of a model that describe the values of a document, with the step each adds to the Path."""

    def __init__(self, model: SchemaModel) -> None:
        self.root = model.root
        self._targets: dict[int, SchemaNode] = {}
        self._recursive = self._cyclic_references()

    def target(self, node: SchemaNode) -> SchemaNode | None:
        """The schema a node's ``$ref`` names, or None without one. Raises ``KeyError`` when it names none."""
        if "$ref" not in node.kw:
            return None
        if node.nid not in self._targets:
            found = resolve_pointer(self.root, unquote(node.kw["$ref"][1:], errors="strict"))
            if not isinstance(found, SchemaNode):
                raise KeyError(node.kw["$ref"])
            self._targets[node.nid] = found
        return self._targets[node.nid]

    def is_recursive(self, node: SchemaNode) -> bool:
        """Whether the node holds a ``$ref`` whose target leads back to the node."""
        return node.nid in self._recursive

    def same_value(self, node: SchemaNode) -> Iterator[SchemaNode]:
        """The subschemas that speak of the same value, the target of ``$ref`` left out."""
        for keyword in (*_BRANCHES, "allOf"):
            yield from node.kw.get(keyword, ())
        if "if" in node.kw:  # without it both are ignored
            for keyword in ("then", "else"):
                if keyword in node.kw:
                    yield node.kw[keyword]

    def below(self, node: SchemaNode) -> Iterator[tuple[Step, SchemaNode]]:
        """The subschemas of the members and elements, each with its step."""
        if _admits(node, "object"):
            for name, child in node.kw.get("properties", {}).items():
                yield key_step(name), child
            for child in node.kw.get("patternProperties", {}).values():
                yield MAPVAL_STEP, child
            if _is_schema_object(node.kw.get("additionalProperties")):
                yield MAPVAL_STEP, node.kw["additionalProperties"]
        if _admits(node, "array"):
            for child in node.kw.get("prefixItems", ()):
                yield ELEM_STEP, child
            if "items" in node.kw:
                yield ELEM_STEP, node.kw["items"]

    def _cyclic_references(self) -> set[int]:
        """The ids of the nodes whose ``$ref`` lies on a cycle: node and target are in one strongly connected component."""
        index = {self.root.nid: 0}
        nodes = [self.root]
        edges: list[tuple[int, int]] = []
        for node in nodes:  # grows while it is read
            target = self.target(node)
            for child in (*self.same_value(node), *(child for _, child in self.below(node)), *(() if target is None else (target,))):
                if child.nid not in index:
                    index[child.nid] = len(nodes)
                    nodes.append(child)
                edges.append((index[node.nid], index[child.nid]))
        if not edges:
            return set()
        source, sink = np.array(edges).T
        graph = coo_array((np.ones(len(edges), dtype=np.int8), (source, sink)), shape=(len(nodes), len(nodes))).tocsr()
        component = connected_components(graph, directed=True, connection="strong")[1]
        return {
            node.nid for i, node in enumerate(nodes)
            if (target := self.target(node)) is not None and component[i] == component[index[target.nid]]
        }  # fmt: skip

    def about(self, node: SchemaNode) -> Iterator[SchemaNode]:
        """The node and every subschema that speaks of the same value, references followed, each once."""
        seen = {node.nid}
        waiting = [node]
        while waiting:
            here = waiting.pop()
            yield here
            target = self.target(here)
            for child in (*self.same_value(here), *(() if target is None else (target,))):
                if child.nid not in seen:
                    seen.add(child.nid)
                    waiting.append(child)

    def binding(self, nodes: Iterable[SchemaNode]) -> list[SchemaNode]:
        """Those of the ``nodes`` of one Path that speak of every object there, whichever branches it was written along.

        The others stand below ``then`` or ``else``, or below an ``anyOf`` or ``oneOf`` of which two or more
        branches admit an object.
        """
        held = list(nodes)
        conditional: set[int] = set()
        for node in held:
            branches = [node.kw[keyword] for keyword in ("then", "else") if "if" in node.kw and keyword in node.kw]
            for keyword in _BRANCHES:
                admitting = [branch for branch in node.kw.get(keyword, ()) if self._admits_object(branch)]
                branches += admitting if len(admitting) > 1 else []
            conditional.update(child.nid for branch in branches for child in self.about(branch))
        return [node for node in held if node.nid not in conditional]

    def _admits_object(self, branch: SchemaNode) -> bool:
        """Whether no ``type`` on the way along ``$ref`` rules an object out."""
        seen: set[int] = set()
        here: SchemaNode | None = branch
        while here is not None and here.nid not in seen:
            if here.boolean is False or not _admits(here, "object"):
                return False
            seen.add(here.nid)
            here = self.target(here)
        return True

    def describes_object(self, node: SchemaNode) -> bool:
        """Whether a branch describes an object, itself or through the subschemas that speak of the same value."""
        return any(map(is_object_subschema, self.about(node)))

    def walk(self, max_depth: int, max_paths: int | None = None) -> dict[Path, list[SchemaNode]]:
        """Every Path of the expanded schema with the schema nodes that speak of its value, shorter Paths first.

        With ``max_paths``, no new Path is opened once there are that many: a schema whose fields refer back to it
        many times over has exponentially many Paths.
        """
        found: dict[Path, dict[int, SchemaNode]] = {ROOT: {}}
        fewest: dict[tuple[Path, int], int] = {}  # the fewest recursive references followed to a node at a Path
        waiting: deque[tuple[Path, SchemaNode, int]] = deque([(ROOT, self.root, 0)])
        while waiting:
            path, node, followed = waiting.popleft()
            if fewest.get((path, node.nid), followed + 1) <= followed:
                continue
            fewest[path, node.nid] = followed
            found[path][node.nid] = node
            # The same value first, so that the Paths open in order of length.
            for child in self.same_value(node):
                waiting.appendleft((path, child, followed))
            target = self.target(node)
            if target is not None:
                deeper = followed + self.is_recursive(node)
                if deeper <= max_depth:
                    waiting.appendleft((path, target, deeper))
            for step, child in self.below(node):
                below = (*path, step)
                if below not in found:
                    if max_paths is not None and len(found) >= max_paths:
                        continue
                    found[below] = {}
                waiting.append((below, child, followed))
        return {path: list(nodes.values()) for path, nodes in found.items()}


def _is_schema_object(value: Any) -> bool:
    return isinstance(value, SchemaNode) and value.boolean is None


def _is_scalar(value: Any) -> bool:
    return not isinstance(value, dict | list)


def _scalar_label(node: SchemaNode) -> Label | None:
    types = _types(node)
    values = node.kw["enum"] if "enum" in node.kw else [node.kw["const"]] if "const" in node.kw else None
    if values is not None:
        # A listed object or array counts only when `type` lets one through.
        scalar = all(_is_scalar(v) or not _admits(node, "object" if isinstance(v, dict) else "array") for v in values)
        return "closed" if scalar and (types is None or any(name not in ("object", "array") for name in types)) else None
    return "open" if types is not None and any(name in _OPEN_SCALARS for name in types) else None


def _labels_at(nodes: list[SchemaNode], graph: SchemaGraph) -> dict[JudgmentKind, Label]:
    given: dict[JudgmentKind, list[Label]] = {kind: [] for kind in JUDGMENT_CLASSES}
    objects = 0
    for node in nodes:
        kw = node.kw
        if is_object_subschema(node):
            objects += 1
            extra = kw.get("additionalProperties")
            if "properties" in kw:
                given["record_or_map"].append("record")
                if extra is not None:
                    given["closed_or_open_record"].append("closed" if extra.boolean is False else "open")
            elif "patternProperties" in kw or _is_schema_object(extra):
                given["record_or_map"].append("map")
        if _admits(node, "array"):
            if "prefixItems" in kw:
                given["tuple_or_list"].append("tuple")
            elif "items" in kw:
                given["tuple_or_list"].append("list")
        scalar = _scalar_label(node)
        if scalar is not None:
            given["closed_or_open_enum"].append(scalar)
        if any(sum(map(graph.describes_object, kw.get(keyword, ()))) >= 2 for keyword in _BRANCHES):
            given["merge_or_split"].append("split")
    if objects == 1:
        given["merge_or_split"].append("merged")
    return {kind: labels[0] if labels and labels.count(labels[0]) == len(labels) else UNKNOWN for kind, labels in given.items()}


def derive_labels(schema: SchemaModel, max_depth: int, max_paths: int | None = None) -> dict[tuple[Path, JudgmentKind], Label]:
    """The label of each Judgment_Call kind at each Path of the schema, in order of Path length; see the module's text.

    ``max_paths`` bounds the number of Paths; the ones left out have no entry. Raises ``KeyError`` for a ``$ref``
    that names no subschema, which a model of the Schema_Loader never holds.
    """
    graph = SchemaGraph(schema)
    found = graph.walk(max_depth, max_paths)
    return {(path, kind): label for path, nodes in found.items() for kind, label in _labels_at(nodes, graph).items()}


# ---------------------------------------------------------------------------
# Semantic types
# ---------------------------------------------------------------------------

NO_SEMANTIC_TYPE: Final[Label] = "none"
PATTERN_TYPES: Final = ("country-code", "currency", "phone", "language-tag", "hex-color", "semver")
SEMANTIC_TYPES: Final = (*FORMATS, *PATTERN_TYPES)
"""What the Semantic_Type_Classifier tells apart, besides ``none``: the ten Formats and the types with a Pattern."""

SEMANTIC_NAMES: Final[dict[tuple[str, ...], Label]] = {
    ("created", "at"): "date-time", ("updated", "at"): "date-time", ("modified", "at"): "date-time", ("deleted", "at"): "date-time",
    ("published", "at"): "date-time", ("started", "at"): "date-time", ("finished", "at"): "date-time", ("expires", "at"): "date-time",
    ("timestamp",): "date-time", ("date", "time"): "date-time", ("last", "modified"): "date-time", ("last", "updated"): "date-time",
    ("date",): "date", ("birth", "date"): "date", ("date", "of", "birth"): "date", ("birthday",): "date", ("dob",): "date",
    ("start", "date"): "date", ("end", "date"): "date", ("due", "date"): "date", ("release", "date"): "date",
    ("time", "of", "day"): "time", ("opening", "time"): "time", ("closing", "time"): "time",
    ("duration",): "duration", ("ttl",): "duration", ("time", "to", "live"): "duration",
    ("email",): "email", ("e", "mail"): "email", ("email", "address"): "email", ("mail",): "email", ("contact", "email"): "email",
    ("hostname",): "hostname", ("host",): "hostname", ("host", "name"): "hostname", ("domain",): "hostname", ("domain", "name"): "hostname",
    ("fqdn",): "hostname",
    ("ip",): "ipv4", ("ip", "address"): "ipv4", ("ip", "addr"): "ipv4", ("ipv4",): "ipv4", ("ipv4", "address"): "ipv4",
    ("ipv6",): "ipv6", ("ipv6", "address"): "ipv6",
    ("url",): "uri", ("uri",): "uri", ("href",): "uri", ("link",): "uri", ("website",): "uri", ("web", "site"): "uri", ("homepage",): "uri",
    ("home", "page"): "uri", ("image", "url"): "uri", ("base", "url"): "uri",
    ("uuid",): "uuid", ("guid",): "uuid",
    ("country", "code"): "country-code", ("country",): "country-code", ("iso", "country"): "country-code",
    ("currency",): "currency", ("currency", "code"): "currency",
    ("phone",): "phone", ("phone", "number"): "phone", ("telephone",): "phone", ("tel",): "phone", ("mobile",): "phone",
    ("mobile", "number"): "phone", ("mobile", "phone"): "phone", ("fax",): "phone", ("fax", "number"): "phone",
    ("locale",): "language-tag", ("lang",): "language-tag", ("language",): "language-tag", ("language", "code"): "language-tag",
    ("language", "tag"): "language-tag",
    ("color",): "hex-color", ("colour",): "hex-color", ("hex", "color"): "hex-color", ("background", "color"): "hex-color",
    ("foreground", "color"): "hex-color", ("text", "color"): "hex-color",
    ("version",): "semver", ("semver",): "semver", ("semantic", "version"): "semver", ("version", "number"): "semver",
}  # fmt: skip
"""The semantic type of a normalized field name; the module's text lists the names as they are written."""


def semantic_label(field_subschema: SchemaNode, name: str, graph: SchemaGraph | None = None) -> Label:
    """The semantic type of a field by its subschema and its name, ``none`` when neither gives one.

    With the ``graph`` of the schema, what the subschema says through ``$ref`` and its branches counts too.
    """
    nodes = [field_subschema] if graph is None else list(graph.about(field_subschema))
    typed = [node for node in nodes if "type" in node.kw]
    if not _admits(field_subschema, "string") or (typed and not any(_admits(node, "string") for node in typed)):
        return NO_SEMANTIC_TYPE
    declared = [node.kw["format"] for node in nodes if node.kw.get("format") in FORMATS]
    return declared[0] if declared else SEMANTIC_NAMES.get(normalize_name(name), NO_SEMANTIC_TYPE)


def semantic_examples(collections: Iterable[GeneratedCollection]) -> Iterator[tuple[tuple[Any, ...], str, str | None, Label, str | None]]:
    """``(values, name, parent name, label, split)`` for each field of each collection that was given scalar values.

    The split is that of the source schema. Only the rows of the training split may be used to fit a model.
    """
    for collection in collections:
        for field in collection.fields:
            yield field.values, field.name, field.parent, field.label, collection.split
