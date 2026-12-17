"""The Synthetic_Generator: labeled Document_Collections from the schemas of a corpus (Requirements 22.1 to 22.9).

Parameters (22.2)
-----------------
A ``GeneratorConfig`` gives a distribution for each of four things. For one
Document_Collection of one schema, ``sample_collection_params`` draws from
them:

- the number of documents;
- one presence rate for each optional field, named by the JSON Pointer of its
  subschema in the source schema, so a field of a shared definition has one
  rate wherever the definition is used; a Record that declares
  ``additionalProperties: true`` has one more, under the pointer of that
  keyword: how often an object of it has undeclared members;
- for each such Record, one to five names its undeclared members take;
- the shortest and the longest array: two draws from the length
  distribution, in order;
- the skew of the enum values: the value of rank r gets a weight of
  ``r ** -skew``, so 0 makes them equally frequent.

Every draw has a stream of its own, named by the seed, the schema, the number
of the collection and what is drawn. No draw depends on another, on another
collection, or on the worker that makes it.

Documents (22.3, 22.7)
----------------------
A document is written from the root of the schema down. At each value the
subschemas that speak of it are put together: references are followed,
``allOf`` adds every member, ``anyOf`` and ``oneOf`` one branch each, and
``if`` adds itself and ``then``, or ``else``. One type they all admit is
chosen, and a value of it is made:

- an object has its required fields, each optional one at its rate, and, where
  ``patternProperties`` or a schema-valued ``additionalProperties`` describes
  further members, as many of those as an array has elements; an object of a
  Record with ``additionalProperties: true`` has, at that rate, one to three
  undeclared members of any scalar value, since nothing else in the documents
  would tell the Record from a closed one. Their names are the few drawn for
  the collection, so that a name comes back in other documents: where each is
  seen in one document only, no Judgment_Call is left to learn from;
- an array has an element per ``prefixItems`` entry, and as many elements
  under ``items`` as the length drawn between the shortest and the longest;
- a scalar comes from ``learn.synth_values``.

What this does not settle (``not``, a ``oneOf`` whose other branches also
accept, an ``else`` whose ``if`` holds) is left to the check: the Validator
decides about every document, and only an accepted one is returned. Each
attempt at a document has its own random stream. In the second half of the
attempts, every other one leaves out what is optional, and gives a value
without a ``type`` any type, not only one its keywords are about.

An optional field, a further member or an element that finds no value is left
out; a required one ends the attempt.

Caps (22.8, 29.9)
-----------------
Below ``synth.max_depth`` recursive references, and once a document holds
``synth.max_nodes`` values, only what the schema requires is written, along
the branches that end soonest. A schema is excluded, with a reason, when it
does not compile or load, when a document has no accepted attempt among
``synth.doc_attempts``, and when its collections take more than
``synth.max_schema_nodes`` values, those of rejected attempts included.
"""

from __future__ import annotations

import json
import math
from collections.abc import Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, field, replace
from typing import Any, Final

import numpy as np

from jsinfer.bench.splits import CorpusManifest, SchemaSplit
from jsinfer.config.resources import SYNTH_COLLECTIONS, SYNTH_DOC_ATTEMPTS, SYNTH_MAX_DEPTH, SYNTH_MAX_NODES, SYNTH_MAX_SCHEMA_NODES, defaults
from jsinfer.config.run_config import ConfigError, Problem
from jsinfer.core.determinism import canonical_bytes, rng, sorted_canonical_bytes, sorted_items
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, Path, key_step
from jsinfer.core.schema_model import SchemaModel, SchemaNode, join_pointer, node_to_document
from jsinfer.core.workers import run_chunks
from jsinfer.corpus.normalize import normalize_name
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.labels import JudgmentKind, Label, SchemaGraph, derive_labels, semantic_label
from jsinfer.learn.synth_values import (
    NoValue, ScalarSource, Stream, ValueIndex, between, build_value_index, pick, sample_pattern, split_for_training, word,
)  # fmt: skip

PARAMS_PURPOSE: Final = "synth.params"
DOCUMENT_PURPOSE: Final = "synth.document"

# The parameters of each distribution.
DISTRIBUTIONS: Final[dict[str, tuple[str, ...]]] = {"constant": ("value",), "uniform": ("low", "high"), "beta": ("a", "b")}
_INT_LIMIT: Final = 2**63  # numpy draws 64-bit integers


def _is_number(value: Any) -> bool:
    return isinstance(value, int | float) and not isinstance(value, bool) and math.isfinite(value)


@dataclass(frozen=True)
class Distribution:
    """A named distribution with its parameters: ``constant``, ``uniform`` (both ends included) or ``beta`` on [0, 1]."""

    name: str
    params: Mapping[str, float]

    def problem(self, low: float, high: float | None, *, integral: bool) -> str | None:
        """Why this gives no values in the range ``low`` to ``high``, or None when it does."""
        if self.name not in DISTRIBUTIONS:
            return f"{self.name!r} is no distribution; it is one of {', '.join(DISTRIBUTIONS)}"
        wanted = DISTRIBUTIONS[self.name]
        if sorted(self.params) != sorted(wanted):
            return f"{self.name} takes the parameters {', '.join(wanted)}, not {', '.join(sorted(self.params)) or 'none'}"
        for name in wanted:
            if not _is_number(self.params[name]):
                return f"{name} is {self.params[name]!r}, not a number"
        if self.name == "beta":
            if integral:
                return "beta gives no integers"
            for name in wanted:
                if self.params[name] <= 0:
                    return f"{name} is {self.params[name]!r}, not a number above 0"
            return None  # every value range here holds [0, 1]
        if integral:
            for name in wanted:
                if not isinstance(self.params[name], int) or self.params[name] >= _INT_LIMIT:
                    return f"{name} is {self.params[name]!r}, not an integer below 2**63"
        first, last = self.params[wanted[0]], self.params[wanted[-1]]
        if first > last:
            return f"low is {first!r}, above high, {last!r}"
        if first < low or (high is not None and last > high):
            return f"its values reach outside the range: {f'at least {low}' if high is None else f'{low} to {high}'}"
        return None

    def draw(self, stream: np.random.Generator, *, integral: bool) -> int | float:
        if self.name == "constant":
            return self.params["value"]
        if self.name == "beta":
            return float(stream.beta(self.params["a"], self.params["b"]))
        low, high = self.params["low"], self.params["high"]
        return int(stream.integers(low, high, endpoint=True)) if integral else float(stream.uniform(low, high))


def _uniform(low: float, high: float) -> Any:
    return field(default=Distribution("uniform", {"low": low, "high": high}))


# The range of each field of the configuration, and whether its values are integers.
GENERATOR_RANGES: Final[dict[str, tuple[float, float | None, bool]]] = {
    "size": (1, None, True), "presence": (0, 1, False), "array_length": (0, None, True), "enum_skew": (0, None, False),
}  # fmt: skip


@dataclass(frozen=True)
class GeneratorConfig:
    """The distributions the parameters of a Document_Collection are drawn from.

    Raises ``ConfigError`` naming every field whose distribution is malformed or reaches outside its range.
    """

    size: Distribution = _uniform(1, 40)  # the documents of a collection, at least 1
    presence: Distribution = _uniform(0, 1)  # how often an optional field is there, 0 to 1
    array_length: Distribution = _uniform(0, 8)  # the elements of an array, at least 0
    enum_skew: Distribution = _uniform(0, 2)  # the exponent of the enum value frequencies, at least 0

    def __post_init__(self) -> None:
        problems = []
        for name, (low, high, integral) in GENERATOR_RANGES.items():
            problem = getattr(self, name).problem(low, high, integral=integral)
            if problem is not None:
                problems.append(Problem((), (), f"the generator's {name}: {problem}"))
        if problems:
            raise ConfigError(problems)

    def draw(self, name: str, stream: np.random.Generator) -> int | float:
        """One value of the field ``name``."""
        return getattr(self, name).draw(stream, integral=GENERATOR_RANGES[name][2])


@dataclass(frozen=True)
class SampledParams:
    """What was drawn for one Document_Collection."""

    size: int
    presence: Mapping[str, float]  # by the JSON Pointer of the optional field's subschema, or of `additionalProperties: true`
    array_length: tuple[int, int]  # the shortest and the longest
    enum_skew: float
    undeclared: Mapping[str, tuple[str, ...]] = field(default_factory=dict)  # names, by the pointer of `additionalProperties: true`

    def to_json(self) -> dict[str, Any]:
        """The JSON object the training manifest records."""
        return {
            "size": self.size, "presence": dict(sorted_items(self.presence)),
            "array_length": list(self.array_length), "enum_skew": self.enum_skew,
            "undeclared": {pointer: list(names) for pointer, names in sorted_items(self.undeclared)},
        }  # fmt: skip


def allows_undeclared(node: SchemaNode) -> bool:
    """Whether a schema object is a Record that says in so many words that it takes undeclared members."""
    extra = node.kw.get("additionalProperties")
    return "properties" in node.kw and extra is not None and extra.boolean is True


def optional_fields(schema: SchemaModel) -> list[str]:
    """The JSON Pointer of each field a schema object lists under ``properties`` and not under ``required``, in order."""
    found = []
    for pointer, node in schema.nodes():
        required = node.kw.get("required", ())
        for name, child in node.kw.get("properties", {}).items():
            if name not in required and child.boolean is not False:
                found.append(join_pointer(pointer, "properties", name))
    return sorted(found)


def sample_collection_params(schema: SchemaModel, schema_id: str, k: int, cfg: GeneratorConfig, seed: int) -> SampledParams:
    """The parameters of Document_Collection ``k`` of a schema."""

    def draw(name: str, *keys: str | int) -> int | float:
        return cfg.draw(name, rng(seed, PARAMS_PURPOSE, schema_id, k, name, *keys))

    def names(pointer: str) -> tuple[str, ...]:
        stream = rng(seed, PARAMS_PURPOSE, schema_id, k, "undeclared", pointer)
        return tuple(dict.fromkeys(word(stream) for _ in range(between(stream, 1, _UNDECLARED_NAMES))))

    lengths = sorted(int(draw("array_length", end)) for end in (0, 1))
    undeclared = [join_pointer(pointer, "additionalProperties") for pointer, node in schema.nodes() if allows_undeclared(node)]
    return SampledParams(
        size=int(draw("size")),
        presence={pointer: float(draw("presence", pointer)) for pointer in sorted([*optional_fields(schema), *undeclared])},
        array_length=(lengths[0], lengths[1]),
        enum_skew=float(draw("enum_skew")),
        undeclared={pointer: names(pointer) for pointer in sorted(undeclared)},
    )


# ---------------------------------------------------------------------------
# What is generated
# ---------------------------------------------------------------------------

UNCOMPILABLE: Final = "the Validator cannot compile the schema"
UNLOADABLE: Final = "the Schema_Loader refuses the schema"
NO_DOCUMENT: Final = "no attempt at a document was accepted"
TOO_MANY_VALUES: Final = "its collections take too many values"


@dataclass(frozen=True)
class Exclusion:
    """A schema nothing is generated from (Requirement 22.8)."""

    schema_id: str
    reason: str  # one of the four above
    detail: str


class SchemaExcluded(ValueError):
    """The Synthetic_Generator gives a schema up."""

    def __init__(self, exclusion: Exclusion) -> None:
        super().__init__(exclusion)
        self.exclusion = exclusion

    def __str__(self) -> str:
        return f"schema {self.exclusion.schema_id!r}: {self.exclusion.reason}: {self.exclusion.detail}"


@dataclass(frozen=True)
class BranchChoice:
    """The branch one generated object was written along: the ground truth of the grouping of its Path."""

    document: int
    instance: str  # the JSON Pointer of the object in the document
    path: Path
    keyword: str  # the JSON Pointer of the `anyOf` or `oneOf` in the schema; it has two or more object branches
    branch: int


@dataclass(frozen=True)
class ScalarField:
    """The scalar values generated for one field of the schema, in document order."""

    pointer: str  # of the field's subschema
    name: str
    parent: str | None  # the nearest field around it
    label: str  # its semantic type, or `none`
    values: tuple[Any, ...]


@dataclass(frozen=True)
class GeneratedCollection:
    """One Document_Collection with its ground truth."""

    schema_id: str
    k: int
    split: str | None  # of the source schema; None outside `generate_training_data`
    params: SampledParams
    documents: tuple[bytes, ...]  # in canonical JSON
    labels: Mapping[tuple[Path, JudgmentKind], Label]
    choices: tuple[BranchChoice, ...]
    fields: tuple[ScalarField, ...]
    schema: bytes = b"{}"  # the loaded source schema in canonical JSON, for what else it says of the documents

    def values(self) -> list[Any]:
        """The documents as JSON values."""
        return [json.loads(document) for document in self.documents]


@dataclass(frozen=True)
class TrainingData:
    """The collections of the schemas asked for, in order of schema identifier and number, and the schemas left out."""

    collections: tuple[GeneratedCollection, ...]
    exclusions: tuple[Exclusion, ...]
    written: Mapping[str, int] = field(default_factory=dict)  # by schema: the values generated, those of rejected attempts included


# ---------------------------------------------------------------------------
# Writing one document
# ---------------------------------------------------------------------------

_KINDS: Final = ("null", "boolean", "integer", "number", "string", "array", "object")
# The type a subschema without `type` is about, by its keywords.
_ABOUT: Final = {
    "object": ("properties", "patternProperties", "additionalProperties", "required", "minProperties", "propertyNames", "dependentRequired"),
    "array": ("items", "prefixItems", "contains", "minItems", "uniqueItems"),
    "string": ("pattern", "format", "minLength", "maxLength"),
    "number": ("minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"),
}  # fmt: skip
_NESTING: Final = 120  # deeper values are given up; it keeps the writer within Python's stack
_UNDECLARED: Final = 3  # the most members an object of a Record with `additionalProperties: true` gets beside the declared
_UNDECLARED_NAMES: Final = 5  # the most names those members have in one collection
_REDRAWS: Final = 20  # of an element that repeats one under `uniqueItems`, or of a member name that is taken
_FOREVER: Final = math.inf


class _TooManyValues(Exception):
    pass


def _kinds(facets: Sequence[SchemaNode], *, any_kind: bool = False) -> list[str] | None:
    """The types a value of all the facets may have. Without a ``type``, those its keywords are about, or all with
    ``any_kind``; None when nothing says."""
    admitted = set(_KINDS)
    typed = False
    for node in facets:
        held = node.kw.get("type")
        if held is not None:
            typed = True
            given = {held} if isinstance(held, str) else set(held)
            admitted &= given | {"integer"} if "number" in given else given
    if "number" in admitted:
        admitted.discard("integer")
    if not typed and not any_kind:
        admitted = {kind for kind, keywords in _ABOUT.items() if any(keyword in node.kw for node in facets for keyword in keywords)}
        if not admitted:
            return None
    return [kind for kind in _KINDS if kind in admitted]


class _Source:
    """One schema, ready to be written from, with the number of values written so far."""

    def __init__(self, schema_id: str, schema: SchemaModel, document: Any, index: ValueIndex, resources: Mapping[str, Any], validator: Validator) -> None:
        self.schema_id = schema_id
        self.schema = schema
        self.content = canonical_bytes(node_to_document(schema.root))
        self.max_depth, self.max_nodes = int(resources[SYNTH_MAX_DEPTH]), int(resources[SYNTH_MAX_NODES])
        self.attempts, self.max_total = int(resources[SYNTH_DOC_ATTEMPTS]), int(resources[SYNTH_MAX_SCHEMA_NODES])
        self.written = 0
        self.validator = validator
        try:
            self.compiled = validator.compile(document)
        except CompileError as error:
            raise SchemaExcluded(Exclusion(schema_id, UNCOMPILABLE, error.failure)) from None
        self.graph = SchemaGraph(schema)
        self.scalars = ScalarSource(self.graph, validator, index)
        nodes = list(schema.nodes())
        self.pointers = {node.nid: pointer for pointer, node in nodes}
        self._needs = self._nesting_needed([node for _, node in nodes])

    def members(self, node: SchemaNode, name: str) -> list[SchemaNode]:
        """The subschemas a schema object gives the member ``name``."""
        found = [node.kw["properties"][name]] if name in node.kw.get("properties", {}) else []
        found += [child for pattern, child in node.kw.get("patternProperties", {}).items() if self.validator.matches_pattern(pattern, name)]
        return found or ([node.kw["additionalProperties"]] if "additionalProperties" in node.kw else [])

    def needs(self, node: SchemaNode) -> float:
        """How deep the shallowest value of a subschema is nested; infinite when every value would never end."""
        return self._needs[node.nid]

    def structure_needs(self, facets: Sequence[SchemaNode], kind: str) -> float:
        """The same for an array or an object of all the facets, what they require taken alone."""
        if kind not in ("array", "object"):
            return 0
        below: list[SchemaNode] = []
        for node in facets:
            if kind == "object":
                below += [child for name in node.kw.get("required", ()) for child in self.members(node, name)]
            else:
                below += element_nodes(node, range(int(node.kw.get("minItems", 0))))
        return 1 + max((self._needs.get(child.nid, _FOREVER) for child in below), default=0)

    def _nesting_needed(self, nodes: list[SchemaNode]) -> dict[int, float]:
        """The least solution, from above: every pass settles the values one level or one reference further up."""
        needs = {node.nid: 0 if node.boolean else _FOREVER for node in nodes}
        self._needs = needs
        changed = True
        while changed:
            changed = False
            for node in reversed(nodes):
                if node.boolean is not None:
                    continue
                parts = [needs[child.nid] for child in node.kw.get("allOf", ())]
                parts += [min(needs[branch.nid] for branch in node.kw[keyword]) for keyword in ("anyOf", "oneOf") if keyword in node.kw]
                target = self.graph.target(node)
                if target is not None:
                    parts.append(needs[target.nid])
                kinds = _kinds([node])
                if kinds and "enum" not in node.kw and "const" not in node.kw:
                    parts.append(min(self.structure_needs([node], kind) for kind in kinds))
                found = max(parts, default=0)
                if found < needs[node.nid]:
                    needs[node.nid] = found
                    changed = True
        return needs

    def accepted(self, key: tuple[int, str, int], params: SampledParams, number: int) -> tuple[Any, _Writer]:
        """Document ``number``, with the writer of the accepted attempt. ``SchemaExcluded`` when there is none."""
        seed, schema_id, k = key
        for attempt in range(self.attempts):
            lean = attempt >= self.attempts // 2 and attempt % 2 == 1
            writer = _Writer(self, params, rng(seed, DOCUMENT_PURPOSE, schema_id, k, number, attempt), lean=lean)
            try:
                value = writer.write()
            except NoValue:
                continue
            except _TooManyValues:
                raise SchemaExcluded(Exclusion(self.schema_id, TOO_MANY_VALUES, f"more than {self.max_total}")) from None
            if self.validator.is_valid(self.compiled, value):
                return value, writer
        raise SchemaExcluded(Exclusion(self.schema_id, NO_DOCUMENT, f"document {number} of collection {k}, {self.attempts} attempts"))

    def collection(self, k: int, split: str | None, params: SampledParams, seed: int) -> GeneratedCollection:
        documents = []
        choices: list[BranchChoice] = []
        fields: dict[str, tuple[SchemaNode, str, str | None, list[Any]]] = {}
        for number in range(params.size):
            value, writer = self.accepted((seed, self.schema_id, k), params, number)
            documents.append(canonical_bytes(value))
            choices += [BranchChoice(number, *choice) for choice in writer.choices]
            for node, name, parent, scalar in writer.scalars:
                fields.setdefault(self.pointers[node.nid], (node, name, parent, []))[3].append(scalar)
        return GeneratedCollection(
            self.schema_id, k, split, params, tuple(documents),
            labels=derive_labels(self.schema, self.max_depth, max_paths=self.max_nodes), choices=tuple(choices),
            fields=tuple(
                ScalarField(pointer, name, parent, semantic_label(node, name, self.graph), tuple(values))
                for pointer, (node, name, parent, values) in sorted_items(fields)
            ),
            schema=self.content,
        )  # fmt: skip


def element_nodes(node: SchemaNode, places: Iterable[int]) -> list[SchemaNode]:
    """The subschemas an array subschema gives the elements at the places, each once."""
    prefix = node.kw.get("prefixItems", ())
    found = {}
    for place in places:
        child = prefix[place] if place < len(prefix) else node.kw.get("items")
        if child is not None:
            found[child.nid] = child
        if place >= len(prefix):
            break  # the rest have the same
    return list(found.values())


@dataclass(frozen=True)
class _Place:
    """Where a value is written."""

    path: Path = ROOT
    pointer: str = ""
    followed: int = 0  # the recursive references on the way here
    field: SchemaNode | None = None  # the field's subschema, when the value is that of a declared field
    name: str | None = None  # the name of the member the value is, when a field
    near: str | None = None  # the name of the nearest field around the value


class _Writer:
    """One attempt at a document."""

    def __init__(self, source: _Source, params: SampledParams, stream: Stream, *, lean: bool) -> None:
        self._source = source
        self._params = params
        self._stream = stream
        self._lean = lean
        self._count = 0
        self.choices: list[tuple[str, Path, str, int]] = []
        self.scalars: list[tuple[SchemaNode, str, str | None, Any]] = []

    def write(self) -> Any:
        return self._value([self._source.schema.root], _Place())

    def _is_full(self) -> bool:
        return self._count >= self._source.max_nodes

    def _value(self, nodes: list[SchemaNode], place: _Place) -> Any:
        if self._source.written >= self._source.max_total:
            raise _TooManyValues
        self._source.written += 1
        self._count += 1
        if len(place.path) > _NESTING:
            raise NoValue
        facets, followed, chosen = self._facets(nodes, place.followed)
        place = replace(place, followed=followed)
        bare = self._is_full() or followed >= self._source.max_depth
        kind = None if any("enum" in node.kw or "const" in node.kw for node in facets) else self._kind(facets, bare=bare)
        value: Any
        if kind == "object":
            value = self._object(facets, place, bare=bare)
        elif kind == "array":
            value = self._array(facets, place, bare=bare)
        else:
            value = self._source.scalars.value(nodes, facets, kind, place.name, self._params.enum_skew, self._stream)
        if isinstance(value, dict):
            self.choices += [(place.pointer, place.path, keyword, branch) for keyword, branch in chosen]
        elif place.field is not None and place.name is not None and not isinstance(value, list):
            self.scalars.append((place.field, place.name, place.near, value))
        return value

    def _optional(self, nodes: list[SchemaNode], place: _Place) -> tuple[Any] | None:
        """A value that may be left out: None when there is none, and then nothing is recorded of it."""
        choices, scalars = len(self.choices), len(self.scalars)
        try:
            return (self._value(nodes, place),)
        except NoValue:
            del self.choices[choices:], self.scalars[scalars:]
            return None

    def _facets(self, nodes: Sequence[SchemaNode], followed: int) -> tuple[list[SchemaNode], int, list[tuple[str, int]]]:
        """The schema objects a value is written by, the recursive references followed, and the object branches chosen."""
        source, stream = self._source, self._stream
        facets: dict[int, SchemaNode] = {}
        chosen: list[tuple[str, int]] = []
        waiting = list(reversed(nodes))
        while waiting:
            node = waiting.pop()
            if node.boolean is False:
                raise NoValue
            if node.boolean or node.nid in facets:
                continue
            facets[node.nid] = node
            more = list(node.kw.get("allOf", ()))
            target = source.graph.target(node)
            if target is not None:
                followed += source.graph.is_recursive(node)
                more.append(target)
            for keyword in ("anyOf", "oneOf"):
                if keyword in node.kw:
                    branches = node.kw[keyword]
                    index = self._branch(branches, bare=self._is_full() or followed >= source.max_depth)
                    more.append(branches[index])
                    if sum(map(source.graph.describes_object, branches)) >= 2:  # noqa: PLR2004 - a Split
                        chosen.append((join_pointer(source.pointers[node.nid], keyword), index))
            if "if" in node.kw:
                more += self._condition(node)
            waiting += reversed(more)
        return list(facets.values()), followed, chosen

    def _branch(self, branches: Sequence[SchemaNode], *, bare: bool) -> int:
        needs = [self._source.needs(branch) for branch in branches]
        least = min(needs)
        if least == _FOREVER:
            raise NoValue
        return pick(self._stream, [i for i, need in enumerate(needs) if (need == least if bare else need < _FOREVER)])

    def _condition(self, node: SchemaNode) -> list[SchemaNode]:
        """What to write by under `if`: the condition with `then`, or `else`, whichever can have a value."""
        condition = node.kw["if"]
        met = [condition, *([node.kw["then"]] if "then" in node.kw else [])]
        unmet = [node.kw["else"]] if "else" in node.kw else []
        ways = [met] if all(self._source.needs(child) < _FOREVER for child in met) else []
        if condition.boolean is not True and all(self._source.needs(child) < _FOREVER for child in unmet):
            ways.append(unmet)
        if not ways:
            raise NoValue
        return pick(self._stream, ways)

    def _kind(self, facets: Sequence[SchemaNode], *, bare: bool) -> str | None:
        kinds = _kinds(facets, any_kind=self._lean)
        if kinds is None:
            return None
        needs = {kind: self._source.structure_needs(facets, kind) for kind in kinds}
        least = min(needs.values(), default=_FOREVER)
        if least == _FOREVER:
            raise NoValue
        return pick(self._stream, [kind for kind in kinds if (needs[kind] == least if bare else needs[kind] < _FOREVER)])

    # --- objects -------------------------------------------------------------------------------

    def _object(self, facets: Sequence[SchemaNode], place: _Place, *, bare: bool) -> dict[str, Any]:
        stream = self._stream
        declared = {name: node for node in reversed(facets) for name in node.kw.get("properties", {})}
        low = max((int(node.kw["minProperties"]) for node in facets if "minProperties" in node.kw), default=0)
        high = min((int(node.kw["maxProperties"]) for node in facets if "maxProperties" in node.kw), default=None)
        required = self._with_dependents(facets, {name: None for node in facets for name in node.kw.get("required", ())})
        if high is not None and len(required) > high:
            raise NoValue
        names = list(dict.fromkeys(name for node in facets for name in node.kw.get("properties", {})))
        optional = [name for name in names if name not in required]
        rates = {name: self._rate(declared[name], name) for name in optional}
        wanted = [] if bare or self._lean else [name for name in optional if stream.random() < rates[name]]
        shuffled = [names_left[i] for names_left in (wanted, [name for name in optional if name not in wanted]) for i in stream.permutation(len(names_left))]
        chosen = required
        for position, name in enumerate(shuffled):
            if position >= len(wanted) and len(chosen) >= low:
                break
            grown = self._with_dependents(facets, {**chosen, name: None})
            if high is None or len(grown) <= high:
                chosen = grown

        held: dict[str, Any] = {}
        for name in [*(name for name in names if name in chosen), *(name for name in chosen if name not in declared)]:
            nodes = [child for node in facets for child in self._source.members(node, name)]
            fields = [node.kw["properties"][name] for node in facets if name in node.kw.get("properties", {})]
            inner = self._member(place, name, fields[0] if fields else None)
            if name in required:
                held[name] = self._value(nodes, inner)
            elif len(held) < low or not self._is_full():
                found = self._optional(nodes, inner)
                if found is not None:
                    held[name] = found[0]
        self._further_members(facets, place, held, frozenset(names), low, high, bare=bare)
        return held

    def _member(self, place: _Place, name: str, field: SchemaNode | None) -> _Place:
        pointer = join_pointer(place.pointer, name)
        near = place.name if place.name is not None else place.near
        if field is None:
            return _Place((*place.path, MAPVAL_STEP), pointer, place.followed, near=near)
        return _Place((*place.path, key_step(name)), pointer, place.followed, field, name, near)

    def _rate(self, node: SchemaNode, name: str) -> float:
        pointer = join_pointer(self._source.pointers[node.nid], "properties", name)
        return self._params.presence.get(pointer, 0.0)  # without a rate, its subschema is `false`

    def _with_dependents(self, facets: Sequence[SchemaNode], names: dict[str, None]) -> dict[str, None]:
        """The names with those ``dependentRequired`` adds, and those these add."""
        rules = [node.kw["dependentRequired"] for node in facets if "dependentRequired" in node.kw]
        waiting = list(names) if rules else []
        for name in waiting:  # grows while it is read
            for rule in rules:
                for needed in rule.get(name, ()):
                    if needed not in names:
                        names[needed] = None
                        waiting.append(needed)
        return names

    def _further_members(
        self, facets: Sequence[SchemaNode], place: _Place, held: dict[str, Any], declared: frozenset[str], low: int, high: int | None, *, bare: bool
    ) -> None:
        """Add the members of a Map, or of an open Record whose further members have a schema."""
        patterns = [pattern for node in facets for pattern, child in node.kw.get("patternProperties", {}).items() if child.boolean is not False]
        extra = [node.kw["additionalProperties"] for node in facets if "additionalProperties" in node.kw]
        if any(child.boolean is None for child in extra):
            patterns.append("")  # any name
        wanted, names = 0, ()
        if not bare and not self._lean:
            if patterns:
                wanted = between(self._stream, *self._params.array_length)
            else:
                records = [join_pointer(self._source.pointers[node.nid], "additionalProperties") for node in facets if allows_undeclared(node)]
                if records and self._stream.random() < self._params.presence[records[0]]:
                    names = self._params.undeclared[records[0]]
                    wanted = min(between(self._stream, 1, _UNDECLARED), len(names))
        missing = low - len(held)
        wanted = max(wanted, missing)
        if high is not None:
            wanted = min(wanted, high - len(held))
        for number in range(wanted):
            if number >= missing and self._is_full():
                break
            name = self._name(facets, pick(self._stream, patterns or [""]), held, declared, names)
            if name is None:
                break
            nodes = [child for node in facets for child in self._source.members(node, name)]
            found = self._optional(nodes, self._member(place, name, None))
            if found is not None:
                held[name] = found[0]

    def _name(self, facets: Sequence[SchemaNode], pattern: str, held: Mapping[str, Any], declared: frozenset[str], names: Sequence[str]) -> str | None:
        """A name for a further member that no member and no declared field has: one of ``names`` while some are left."""
        source, stream = self._source, self._stream
        rules = [node.kw["propertyNames"] for node in facets if "propertyNames" in node.kw]
        for _ in range(_REDRAWS):
            try:
                if pattern:
                    name = sample_pattern(pattern, stream)
                elif rules:
                    name = source.scalars.value(rules, self._facets(rules, 0)[0], "string", None, self._params.enum_skew, stream)
                else:
                    left = [name for name in names if name not in held and name not in declared]
                    name = pick(stream, left) if left else word(stream)
            except NoValue:
                continue
            if name is None:
                name = word(stream)
            if name not in held and name not in declared and (not pattern or source.validator.matches_pattern(pattern, name)) and source.scalars.accepts(rules, name):
                return name
        return None

    # --- arrays --------------------------------------------------------------------------------

    def _array(self, facets: Sequence[SchemaNode], place: _Place, *, bare: bool) -> list[Any]:
        stream = self._stream
        prefix = max((len(node.kw["prefixItems"]) for node in facets if "prefixItems" in node.kw), default=0)
        low = max((int(node.kw["minItems"]) for node in facets if "minItems" in node.kw), default=0)
        ends = [int(node.kw["maxItems"]) for node in facets if "maxItems" in node.kw]
        ends += [len(node.kw.get("prefixItems", ())) for node in facets if "items" in node.kw and node.kw["items"].boolean is False]
        contained = [node.kw["contains"] for node in facets if "contains" in node.kw]
        length = 0 if bare else prefix
        if not bare and not self._lean and (not prefix or any("items" in node.kw and node.kw["items"].boolean is None for node in facets)):
            length += between(stream, *self._params.array_length)
        low = max(low, 1 if contained else 0)
        length = min([max(length, low), *ends])
        if length < low:
            raise NoValue
        marks = [(int(stream.integers(length)), node) for node in contained]
        unique = any(node.kw.get("uniqueItems") is True for node in facets)
        near = place.name if place.name is not None else place.near

        held: list[Any] = []
        seen: set[bytes] = set()
        for i in range(length):
            if i >= low and self._is_full():
                break
            nodes = [child for node in facets for child in element_nodes(node, (i,))] + [node for at, node in marks if at == i]
            inner = _Place((*place.path, ELEM_STEP), join_pointer(place.pointer, i), place.followed, near=near)
            found = self._element(nodes, inner, seen if unique else None)
            if found is None:
                if i < low:
                    raise NoValue
                break
            held.append(found[0])
        return held

    def _element(self, nodes: list[SchemaNode], place: _Place, seen: set[bytes] | None) -> tuple[Any] | None:
        """An element, another than those seen when that is asked for; None when none is found."""
        if seen is None:
            return self._optional(nodes, place)
        for _ in range(_REDRAWS):
            choices, scalars = len(self.choices), len(self.scalars)
            found = self._optional(nodes, place)
            if found is None:
                return None
            form = sorted_canonical_bytes(found[0])
            if form not in seen:
                seen.add(form)
                return found
            del self.choices[choices:], self.scalars[scalars:]
        return None


# ---------------------------------------------------------------------------
# Collections
# ---------------------------------------------------------------------------


class SyntheticGenerator:
    """Generates documents of a schema.

    ``index`` is what ``build_value_index`` gives for source (b) of the scalar values; without it a field takes
    declared values from its own subschema only. ``resources`` gives the ``synth.*`` Resource_Parameters, the
    defaults where it is silent.
    """

    def __init__(self, index: ValueIndex | None = None, resources: Mapping[str, Any] | None = None) -> None:
        self._index = index or {}
        self._resources = {**defaults(), **(resources or {})}
        self._validator = Validator()

    def _source(self, schema: SchemaModel, schema_id: str) -> _Source:
        return _Source(schema_id, schema, node_to_document(schema.root), self._index, self._resources, self._validator)

    def collection(self, schema: SchemaModel, schema_id: str, k: int, cfg: GeneratorConfig, seed: int) -> GeneratedCollection:
        """Document_Collection ``k`` of a schema. Raises ``SchemaExcluded`` when the schema gives none."""
        return self._source(schema, schema_id).collection(k, None, sample_collection_params(schema, schema_id, k, cfg, seed), seed)

    def documents(self, schema: SchemaModel, n: int, seed_key: tuple[int, str, int]) -> Iterator[Any]:
        """``n`` documents of a schema, for callers that need no ground truth.

        ``seed_key`` is ``(seed, schema_id, k)``: these are the documents of that collection under the default
        configuration, as many as are asked for. Raises ``SchemaExcluded`` when a document cannot be found.
        """
        seed, schema_id, k = seed_key
        source = self._source(schema, schema_id)
        params = sample_collection_params(schema, schema_id, k, GeneratorConfig(), seed)
        for number in range(n):
            yield source.accepted(seed_key, params, number)[0]


@dataclass(frozen=True)
class _Task:
    """The work on one schema, as it is sent to a worker."""

    schema_id: str
    split: str
    content: bytes
    index: ValueIndex
    cfg: GeneratorConfig
    seed: int
    resources: Mapping[str, Any]


def _generate(task: _Task) -> tuple[list[GeneratedCollection] | Exclusion, int]:
    """Every collection of one schema, or why there is none, and how many values were generated."""
    validator = Validator()
    try:
        document = json.loads(task.content)
        schema = load_schema(task.content)
    except SchemaLoadError as error:
        # What the Validator refuses to compile has that as its reason, also when the Schema_Loader refuses it.
        return _uncompilable(task.schema_id, document, validator) or Exclusion(task.schema_id, UNLOADABLE, str(error)), 0
    except (ValueError, RecursionError) as error:
        return Exclusion(task.schema_id, UNCOMPILABLE, f"not valid JSON: {error}"), 0
    try:
        # Documents are checked against the schema as it was written, not against the model of it.
        source = _Source(task.schema_id, schema, document, task.index, task.resources, validator)
    except SchemaExcluded as excluded:
        return excluded.exclusion, 0
    try:
        return [
            source.collection(k, task.split, sample_collection_params(schema, task.schema_id, k, task.cfg, task.seed), task.seed)
            for k in range(int(task.resources[SYNTH_COLLECTIONS]))
        ], source.written
    except SchemaExcluded as excluded:
        return excluded.exclusion, source.written


def _uncompilable(schema_id: str, document: Any, validator: Validator) -> Exclusion | None:
    try:
        validator.compile(document)
    except CompileError as error:
        return Exclusion(schema_id, UNCOMPILABLE, error.failure)
    return None


def _loaded(content: bytes) -> SchemaModel | None:
    try:
        return load_schema(content)
    except SchemaLoadError:
        return None


def generate_training_data(
    split: SchemaSplit, manifest: CorpusManifest, schema_ids: Iterable[str], cfg: GeneratorConfig, seed: int, workers: int,
    resources: Mapping[str, Any] | None = None,
) -> TrainingData:  # fmt: skip
    """``synth.collections_per_schema`` collections of every schema named, each tagged with the split of its schema.

    The result does not depend on ``workers``. Raises ``SplitRefusal`` for a Held_Out_Schema and for a schema the
    Schema_Split does not list, before anything is generated.
    """
    ids = sorted(set(schema_ids))
    splits = {schema_id: split_for_training(split, schema_id) for schema_id in ids}
    contents = {schema_id: manifest.schema_bytes(schema_id) for schema_id in ids}
    loaded = {schema_id: _loaded(content) for schema_id, content in contents.items()}
    index = build_value_index({schema_id: schema for schema_id, schema in loaded.items() if schema is not None}, split)
    held = {**defaults(), **(resources or {})}
    tasks = [
        _Task(schema_id, splits[schema_id], contents[schema_id], _part_of(index, loaded[schema_id]), cfg, seed, held)
        for schema_id in ids
    ]  # fmt: skip
    results = run_chunks(_generate, tasks, workers, "synthetic generation")
    return TrainingData(
        collections=tuple(collection for result, _ in results if not isinstance(result, Exclusion) for collection in result),
        exclusions=tuple(result for result, _ in results if isinstance(result, Exclusion)),
        written={schema_id: written for schema_id, (_, written) in zip(ids, results, strict=True)},
    )


def _part_of(index: ValueIndex, schema: SchemaModel | None) -> ValueIndex:
    """The entries of the index for the field names of one schema: a worker is sent no more."""
    if schema is None:
        return {}
    used = {normalize_name(name) for _, node in schema.nodes() for name in node.kw.get("properties", {})}
    return {name: values for name, values in index.items() if name in used}
