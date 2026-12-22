"""The metrics of the benchmarks (Requirements 31, 32.8, 33.7, 33.9, 35.7, 35.12).

Every metric here is a function of what it is given: verdicts, schemas and
documents. Three kinds of answer are kept apart:

- a number;
- ``None``, undefined: the denominator of the metric is zero (31.14). It is
  never written as 0 or 1, and it is left out of every mean;
- ``Unavailable``, with a reason: the metric could not be computed at all,
  as the negative rejection rate of a Real_Dataset without
  Negative_Documents (33.9) or the description length of a schema that
  cannot be loaded (35.12).

A verdict is the Validator's answer for one document, ``True`` for accepted.
``verdicts`` is the one place that asks: the Validator asserts ``format``
for every draft, so a value that violates a declared Format is rejected
(31.6).

Judgment_Call accuracy and the Constraints read a schema with the Path
stepping of label derivation (``learn/labels.py``): ``$ref`` is followed, and
the subschemas that speak of the same value reach the same Path. The walk is
bounded by ``synth.max_depth`` recursive references and ``synth.max_nodes``
Paths, the bounds the ground-truth labels of the Synthetic_Generator are
derived under.
"""

from __future__ import annotations

import math
import os
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Final

from jsinfer.config.resources import CHUNK_SIZE, SYNTH_MAX_DEPTH, SYNTH_MAX_NODES, defaults
from jsinfer.config.run_config import ConfigError, InputOptions
from jsinfer.core.determinism import sorted_canonical_bytes
from jsinfer.core.jsonvalue import canonical_value
from jsinfer.core.observations import build_store
from jsinfer.core.paths import Path
from jsinfer.core.schema_model import (
    ANNOTATION_KEYWORDS, BOUND_KEYWORDS, SUBSCHEMA_DICT_KEYWORDS, SUBSCHEMA_KEYWORDS, SUBSCHEMA_LIST_KEYWORDS, SchemaModel, SchemaNode, join_pointer, walk,
)  # fmt: skip
from jsinfer.core.views import FlagSet, root_view
from jsinfer.io.ingest import Ingestor, NoDocumentsError
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, JudgmentKind, SchemaGraph, derive_labels
from jsinfer.learn.mutations import OPERATOR_NAMES, Negative
from jsinfer.learn.trainer import align
from jsinfer.mdl.scorer import MDLScorer


@dataclass(frozen=True)
class Unavailable:
    """A metric that could not be computed, with the reason. It is no number and enters no mean."""

    reason: str


Value = float | None | Unavailable
"""A metric: a number, undefined (``None``), or unavailable with its reason."""


def _ratio(count: int, of: int) -> float | None:
    return count / of if of else None


# ---------------------------------------------------------------------------
# 37.1 Verdicts, recall, negative rejection, the harmonic mean
# ---------------------------------------------------------------------------


def verdicts(schema: Any, documents: Iterable[Any], validator: Validator | None = None) -> list[bool]:
    """Whether the schema accepts each document, ``format`` asserted whatever draft the schema declares (31.6).

    Raises ``CompileError`` for a schema the Validator cannot use: the caller records that as a failure (31.13).
    """
    validator = validator or Validator()
    compiled = validator.compile(schema)
    return [validator.is_valid(compiled, document) for document in documents]


def recall(accepted: Sequence[bool]) -> float | None:
    """The accepted Positive_Documents over all of them (31.3); undefined when there is none."""
    return _ratio(sum(map(bool, accepted)), len(accepted))


def negative_rejection(accepted: Sequence[bool]) -> float | None:
    """The rejected Negative_Documents over all retained ones (31.4); undefined when there is none."""
    return _ratio(sum(not verdict for verdict in accepted), len(accepted))


def harmonic(r: float | None, n: float | None) -> float | None:
    """``2·r·n / (r + n)``, 0 when both are 0, and undefined when either is (31.5, 31.14)."""
    if r is None or n is None:
        return None
    return 2 * r * n / (r + n) if r + n else 0.0


@dataclass(frozen=True)
class OperatorRejection:
    """What one Mutation_Operator gave, and how much of it a schema rejects (32.8)."""

    operator: str
    produced: int
    rejected: int

    @property
    def rate(self) -> float | None:
        """The fraction rejected; ``None``, not applicable, when the operator produced no Negative_Document."""
        return _ratio(self.rejected, self.produced)


def per_operator(negatives: Sequence[Negative], accepted: Sequence[bool]) -> dict[str, OperatorRejection]:
    """For each Mutation_Operator, in registry order, the Negative_Documents it produced and the fraction rejected.

    ``accepted[i]`` is the verdict of the evaluated schema for ``negatives[i]``.
    """
    if len(negatives) != len(accepted):
        raise ValueError(f"{len(negatives)} Negative_Documents and {len(accepted)} verdicts")
    unknown = sorted({negative.operator for negative in negatives} - set(OPERATOR_NAMES))
    if unknown:
        raise ValueError(f"not a Mutation_Operator: {', '.join(unknown)}")
    produced = dict.fromkeys(OPERATOR_NAMES, 0)
    rejected = dict.fromkeys(OPERATOR_NAMES, 0)
    for negative, verdict in zip(negatives, accepted, strict=True):
        produced[negative.operator] += 1
        rejected[negative.operator] += not verdict
    return {name: OperatorRejection(name, produced[name], rejected[name]) for name in OPERATOR_NAMES}


NO_NEGATIVES: Final = "the Real_Dataset has no Negative_Documents"


@dataclass(frozen=True)
class RealMetrics:
    """The three metrics of one system on one Real_Dataset (33.7, 33.9)."""

    recall: float | None
    negative_rejection: Value
    harmonic: Value


def real_metrics(held_out: Sequence[bool], negatives_by_fold: Sequence[Sequence[bool]]) -> RealMetrics:
    """The metrics of a Real_Dataset from the verdicts of its folds.

    ``held_out[i]`` is the verdict for positive document ``i`` of the schema inferred for the fold that holds the
    document out. ``negatives_by_fold[f]`` holds the verdicts of fold ``f``'s schema for the dataset's
    Negative_Documents, the same documents for every fold. The negative rejection rate is the mean over the folds
    of the fraction each rejects. Without Negative_Documents it and the harmonic mean are unavailable, and recall
    is still given.
    """
    r = recall(held_out)
    sizes = sorted({len(fold) for fold in negatives_by_fold})
    if len(sizes) > 1:
        raise ValueError(f"the folds were given different numbers of Negative_Documents: {sizes}")
    if not sizes or sizes == [0]:
        return RealMetrics(r, Unavailable(NO_NEGATIVES), Unavailable(NO_NEGATIVES))
    n = mean_defined([negative_rejection(fold) for fold in negatives_by_fold]).mean
    return RealMetrics(r, n, harmonic(r, n))


@dataclass(frozen=True)
class Aggregate:
    """A mean over the values that are numbers, with what was left out of it (31.14, 35.12)."""

    mean: float | None
    """Undefined when no value contributed."""
    count: int
    """The values that contributed."""
    undefined: int
    missing: int
    """The values that were unavailable."""


def mean_defined(values: Iterable[Value]) -> Aggregate:
    """The mean of the values that are numbers, how many contributed, and how many were undefined or unavailable."""
    numbers: list[float] = []
    undefined = missing = 0
    for value in values:
        if value is None:
            undefined += 1
        elif isinstance(value, Unavailable):
            missing += 1
        elif isinstance(value, bool) or not isinstance(value, int | float) or not math.isfinite(value):
            raise ValueError(f"{value!r} is not a metric value")
        else:
            numbers.append(value)
    mean = math.fsum(numbers) / len(numbers) if numbers else None
    # A mean of equal values is that value, and one of values in [0, 1] stays there, whatever the rounding.
    if mean is not None:
        mean = min(max(mean, min(numbers)), max(numbers))
    return Aggregate(mean, len(numbers), undefined, missing)


# ---------------------------------------------------------------------------
# 37.2 Judgment_Call accuracy
# ---------------------------------------------------------------------------


def _bounds(resources: Mapping[str, Any] | None) -> tuple[int, int]:
    settings = {**defaults(), **(resources or {})}
    return int(settings[SYNTH_MAX_DEPTH]), int(settings[SYNTH_MAX_NODES])


def judgment_accuracy(inferred: SchemaModel, truth: SchemaModel, resources: Mapping[str, Any] | None = None) -> dict[JudgmentKind, float | None]:
    """For each Judgment_Call kind, the fraction of the ground truth's labeled Paths the inferred schema agrees at (31.9).

    Both schemas are read by ``derive_labels``. A Path the inferred schema does not have counts as incorrect, and
    so does one where its label is unknown. A kind the ground truth has no known label of is undefined.
    """
    depth, paths = _bounds(resources)
    expected = derive_labels(truth, depth, paths)
    found = derive_labels(inferred, depth, paths)
    result: dict[JudgmentKind, float | None] = {}
    for kind in JUDGMENT_CLASSES:
        known = [(path, label) for (path, of), label in expected.items() if of == kind and label != UNKNOWN]
        result[kind] = _ratio(sum(found.get((path, kind)) == label for path, label in known), len(known))
    return result


# ---------------------------------------------------------------------------
# 37.3 Constraint precision and recall
# ---------------------------------------------------------------------------

CONSTRAINT_KINDS: Final = ("required", "format", "closed_enum", "tagged_union", "co_occurrence", "exclusion", "bound")
"""Required fields, Formats, Closed_Enums, Tagged_Unions, Co_Occurrence_Rules, Exclusion_Rules and bounds (31.10)."""

Constraint = tuple[str, Path, Any]
"""A kind, the Path it is at, and what two Constraints of the kind must agree on to match."""


def _key(value: Any) -> bytes:
    """Equal for two values exactly when they are equal as JSON, as ``enum`` compares them."""
    return sorted_canonical_bytes(canonical_value(value))


def _names(value: Any) -> list[str]:
    return [name for name in value if isinstance(name, str)] if isinstance(value, list | tuple) else []


def _value_set(node: SchemaNode) -> frozenset[bytes] | None:
    """The values ``const`` or ``enum`` leaves, ``const`` as a set of one. ``None`` when the node has neither."""
    if node.boolean is not None:
        return None
    sets = [frozenset([_key(node.kw["const"])])] if "const" in node.kw else []
    if isinstance(node.kw.get("enum"), list | tuple):
        sets.append(frozenset(map(_key, node.kw["enum"])))
    return frozenset.intersection(*sets) if sets else None


def _tagged_union(branches: Sequence[SchemaNode], graph: SchemaGraph) -> tuple[str, frozenset[bytes]] | None:
    """The Discriminator and its values: the object branches all require one property and fix it to disjoint sets."""
    told: list[tuple[set[str], dict[str, frozenset[bytes]]]] = []
    for branch in branches:
        if not graph.describes_object(branch):
            continue
        required: set[str] = set()
        fixed: dict[str, frozenset[bytes]] = {}
        for node in graph.about(branch):
            required.update(_names(node.kw.get("required")))
            for name, child in (node.kw.get("properties") or {}).items():
                values = [found for found in map(_value_set, graph.about(child)) if found is not None]
                if values:
                    fixed[name] = frozenset.intersection(*values, *([fixed[name]] if name in fixed else []))
        told.append((required, fixed))
    if len(told) < 2:
        return None
    for name in sorted(set.intersection(*(required & set(fixed) for required, fixed in told))):
        sets = [fixed[name] for _, fixed in told]
        if sum(map(len, sets)) == len(frozenset.union(*sets)):  # pairwise disjoint
            return name, frozenset.union(*sets)
    return None


def _exclusion(branches: Sequence[SchemaNode]) -> frozenset[frozenset[str]] | None:
    """The members of a ``oneOf`` Exclusion_Rule: each branch requires the fields of another member, and no more
    than declare fields ``false`` and name the type ``object``."""
    members: list[frozenset[str]] = []
    for branch in branches:
        if branch.boolean is not None or any(keyword not in ("required", "properties", "type") for keyword in branch.kw):
            return None
        if branch.kw.get("type", "object") not in ("object", ["object"]):
            return None
        if any(child.boolean is not False for child in (branch.kw.get("properties") or {}).values()):
            return None
        members.append(frozenset(_names(branch.kw.get("required"))))
    return frozenset(members) if len(members) >= 2 and all(members) and len(set(members)) == len(members) else None


def _at(node: SchemaNode, graph: SchemaGraph) -> list[tuple[str, Any]]:
    """The Constraints one schema object states, each as its kind and what is compared."""
    kw = node.kw
    found: list[tuple[str, Any]] = [("required", name) for name in _names(kw.get("required"))]
    if isinstance(kw.get("format"), str):
        found.append(("format", kw["format"]))
    values = _value_set(node)
    if values is not None:
        found.append(("closed_enum", values))
    for keyword in ("anyOf", "oneOf"):
        union = _tagged_union(kw.get(keyword, ()), graph)
        if union is not None:
            found.append(("tagged_union", union))
    for name, implied in (kw.get("dependentRequired") or {}).items():
        found.append(("co_occurrence", (name, frozenset(_names(implied)))))
    banned = kw.get("not")
    if isinstance(banned, SchemaNode) and list(banned.kw) == ["required"] and len(_names(banned.kw["required"])) >= 2:
        found.append(("exclusion", frozenset(frozenset([name]) for name in _names(banned.kw["required"]))))
    members = _exclusion(kw.get("oneOf", ()))
    if members is not None:
        found.append(("exclusion", members))
    found += [("bound", keyword) for keyword in BOUND_KEYWORDS if keyword in kw]
    return found


def constraints(schema: SchemaModel, resources: Mapping[str, Any] | None = None) -> frozenset[Constraint]:
    """The Constraints of a schema, each once, at the Paths of label derivation with ``$ref`` expanded."""
    depth, paths = _bounds(resources)
    graph = SchemaGraph(schema)
    return frozenset((kind, path, what) for path, nodes in graph.walk(depth, paths).items() for node in nodes for kind, what in _at(node, graph))


@dataclass(frozen=True)
class PrecisionRecall:
    """Constraint precision and recall of one kind (31.10); either is undefined when its denominator is zero."""

    inferred: int
    truth: int
    matched_inferred: int
    matched_truth: int

    @property
    def precision(self) -> float | None:
        return _ratio(self.matched_inferred, self.inferred)

    @property
    def recall(self) -> float | None:
        return _ratio(self.matched_truth, self.truth)


def constraint_scores(inferred: SchemaModel, truth: SchemaModel, resources: Mapping[str, Any] | None = None) -> dict[str, PrecisionRecall]:
    """Precision and recall of each Constraint kind, the inferred Paths aligned to the ground truth's with ``align``.

    An inferred Constraint at a Path that stands for no Path of the ground truth matches nothing.
    """
    depth, paths = _bounds(resources)
    expected = constraints(truth, resources)
    truth_paths = frozenset(SchemaGraph(truth).walk(depth, paths))
    found = [(kind, align(truth_paths, path), what) for kind, path, what in constraints(inferred, resources)]
    held = {(kind, path, what) for kind, path, what in found if path is not None}
    result: dict[str, PrecisionRecall] = {}
    for kind in CONSTRAINT_KINDS:
        ours = [constraint for constraint in found if constraint[0] == kind]
        theirs = [constraint for constraint in expected if constraint[0] == kind]
        result[kind] = PrecisionRecall(len(ours), len(theirs), sum(constraint in expected for constraint in ours), sum(constraint in held for constraint in theirs))
    return result


# ---------------------------------------------------------------------------
# 53.5 The Constraints of an inferred schema with their Confidence
# ---------------------------------------------------------------------------


def _where(node: SchemaNode, graph: SchemaGraph, kind: str, what: Any) -> list[tuple[str | int, ...]]:
    """Where a schema object writes one of the Constraints ``_at`` finds in it: the pointer tokens of each keyword or entry."""
    kw = node.kw
    if kind == "required":
        return [("required", kw["required"].index(what))]
    if kind == "closed_enum":
        return [(keyword,) for keyword in ("const", "enum") if keyword in kw]
    if kind == "tagged_union":
        return [(keyword, index) for keyword in ("anyOf", "oneOf") if _tagged_union(kw.get(keyword, ()), graph) == what for index in range(len(kw[keyword]))]
    if kind == "co_occurrence":
        return [("dependentRequired", what[0])]
    if kind == "exclusion":
        if _exclusion(kw.get("oneOf", ())) == what:
            return [("oneOf", index) for index in range(len(kw["oneOf"]))]
        return [("not",)]
    return [("format",)] if kind == "format" else [(what,)]


@dataclass(frozen=True)
class Judged:
    """The Constraints of an inferred schema that have a Confidence, each with whether the ground truth has it (35.6)."""

    constraints: tuple[tuple[str, float, bool], ...]
    """The kind, the Confidence, and whether the Constraint is correct; in the order of kind, Confidence, correctness."""
    without_record: int
    """The Constraints no part of which has a Provenance_Record; they are in no bin."""


def judged_constraints(inferred: SchemaModel, truth: SchemaModel, confidences: Mapping[str, float], resources: Mapping[str, Any] | None = None) -> Judged:
    """Every Constraint of the seven kinds the inferred schema states, with its Confidence and its correctness.

    ``confidences`` gives the Confidence of a Constraint by its JSON Pointer in the inferred schema, as the run's
    explanation file does. A Constraint written as several entries, as the branches of a Tagged_Union, has the
    lowest Confidence of them. It is correct when the ground truth has the same Constraint at the aligned Path:
    the Constraints, their matching and the alignment are those of ``constraint_scores``.
    """
    depth, paths = _bounds(resources)
    expected = constraints(truth, resources)
    truth_paths = frozenset(SchemaGraph(truth).walk(depth, paths))
    graph = SchemaGraph(inferred)
    pointers = {node.nid: pointer for pointer, node in walk(inferred.root)}
    found: dict[Constraint, float | None] = {}
    for path, nodes in graph.walk(depth, paths).items():
        for node in nodes:
            for kind, what in _at(node, graph):
                held = [
                    confidences[at] for tokens in _where(node, graph, kind, what)
                    if node.nid in pointers and (at := join_pointer(pointers[node.nid], *tokens)) in confidences
                ]  # fmt: skip
                known = [one for one in (found.get((kind, path, what)), *held) if one is not None]
                found[kind, path, what] = min(known) if known else None
    judged = []
    for (kind, path, what), confidence in found.items():
        if confidence is not None:
            aligned = align(truth_paths, path)
            judged.append((kind, float(confidence), aligned is not None and (kind, aligned, what) in expected))
    return Judged(tuple(sorted(judged)), sum(confidence is None for confidence in found.values()))


# ---------------------------------------------------------------------------
# 53.3 The Constraints a schema states and those another schema loosens
# ---------------------------------------------------------------------------

_LOWER_BOUNDS: Final = ("minimum", "exclusiveMinimum", "minLength", "minItems", "minProperties")
# Keywords that hold subschemas, whose Constraints are at their own Paths, and those that constrain nothing.
_NO_ENTRY: Final = (
    *SUBSCHEMA_KEYWORDS, *SUBSCHEMA_LIST_KEYWORDS, *SUBSCHEMA_DICT_KEYWORDS, *ANNOTATION_KEYWORDS, "$schema", "$ref", "$id", "$anchor", "$defs",
    "x-provenance",
)  # fmt: skip

Entry = tuple[Path, str, str]
"""A Constraint as two schemas are compared by it: the logical Path, the keyword, and for ``required`` the field."""


def _types(value: Any) -> frozenset[str]:
    return frozenset([value] if isinstance(value, str) else _names(value))


def entries(schema: SchemaModel, resources: Mapping[str, Any] | None = None) -> dict[Entry, Any]:
    """What a schema states at each logical Path, by keyword; several schema objects that speak of one value are taken together.

    The JSON types and the values of ``enum`` and ``const`` are the union over those objects, a bound is the
    loosest of them, each ``required`` field is an entry of its own, ``additionalProperties`` is an entry where
    it is ``false``, and every other keyword that holds no subschema is an entry with its value.
    """
    depth, paths = _bounds(resources)
    found: dict[Entry, Any] = {}
    for path, nodes in SchemaGraph(schema).walk(depth, paths).items():
        for node in nodes:
            if node.boolean is not None:
                continue
            for keyword, value in node.kw.items():
                if keyword == "additionalProperties":
                    if isinstance(value, SchemaNode) and value.boolean is False:
                        found[path, keyword, ""] = False
                elif keyword == "required":
                    found |= {(path, keyword, name): True for name in _names(value)}
                elif keyword == "type":
                    found[path, keyword, ""] = found.get((path, keyword, ""), frozenset()) | _types(value)
                elif keyword in ("enum", "const"):
                    values = frozenset(map(_key, value)) if keyword == "enum" and isinstance(value, list | tuple) else frozenset([_key(value)])
                    found[path, "enum", ""] = found.get((path, "enum", ""), frozenset()) | values
                elif keyword in BOUND_KEYWORDS and isinstance(value, int | float) and not isinstance(value, bool):
                    loosest = min if keyword in _LOWER_BOUNDS else max
                    found[path, keyword, ""] = loosest(value, found.get((path, keyword, ""), value))
                elif keyword not in _NO_ENTRY:
                    found.setdefault((path, keyword, ""), None)
    return found


def loosened(clean: SchemaModel, contaminated: SchemaModel, resources: Mapping[str, Any] | None = None) -> tuple[int, int]:
    """How many Constraints of the first schema the second loosens, and how many the first has (35.4).

    A Constraint is loosened when the second schema has no entry of its keyword at the same Path, or has it with
    a widened bound, a further JSON type, or a further ``enum`` member.
    """
    before, after = entries(clean, resources), entries(contaminated, resources)
    count = 0
    for (path, keyword, item), value in before.items():
        if (path, keyword, item) not in after:
            count += 1
            continue
        now = after[path, keyword, item]
        if keyword in ("type", "enum"):
            count += not now <= value
        elif keyword in BOUND_KEYWORDS and isinstance(value, int | float) and isinstance(now, int | float):
            count += now < value if keyword in _LOWER_BOUNDS else now > value
    return count, len(before)


# ---------------------------------------------------------------------------
# 37.4 Schema size and description length
# ---------------------------------------------------------------------------

# Where a schema document holds subschemas, in any draft.
_ONE: Final = (*SUBSCHEMA_KEYWORDS, "additionalItems", "unevaluatedItems", "unevaluatedProperties", "contentSchema")
_MANY: Final = (*SUBSCHEMA_LIST_KEYWORDS, "items")
_NAMED: Final = (*SUBSCHEMA_DICT_KEYWORDS, "definitions", "dependentSchemas", "dependencies")


def schema_size(document: Any) -> int:
    """The keyword occurrences of a schema document, those below ``$defs`` included (35.7).

    Every member of a schema object is one occurrence, whatever its name. The names of properties, of Patterns
    and of definitions are no keywords, and neither is anything inside a value such as ``enum`` or ``default``.
    """
    size = 0
    waiting = [document]
    while waiting:
        schema = waiting.pop()
        if not isinstance(schema, dict):
            continue
        size += len(schema)
        for keyword, value in schema.items():
            if keyword in _ONE and isinstance(value, dict):
                waiting.append(value)
            elif keyword in _MANY and isinstance(value, list):
                waiting += value
            elif keyword in _NAMED and isinstance(value, dict):
                waiting += value.values()
    return size


@dataclass(frozen=True)
class DescriptionLength:
    """The bits of a schema with a Document_Collection (35.7)."""

    bits: float
    model_bits: float
    data_bits: float
    partial: bool
    """The Schema_Loader left a part of the schema out, and the bits are those of the part it loaded."""
    unsupported: tuple[tuple[str, str], ...] = ()
    """What was left out: the JSON Pointer and the keyword."""


def description_length(
    document: Any, docs_jsonl: bytes | str | os.PathLike[str], resources: Mapping[str, Any] | None = None, scorer: MDLScorer | None = None
) -> DescriptionLength | Unavailable:
    """The bits the MDL_Scorer computes for a schema document with a system's training Document_Collection.

    ``docs_jsonl`` is the collection as the bytes of a newline-delimited file, or the path of one. The schema is
    loaded with the Schema_Loader, and the documents are ingested and flattened as an inference run does. What
    cannot be scored is unavailable with the reason; nothing is raised for it.
    """
    chunk = int({**defaults(), **(resources or {})}[CHUNK_SIZE])
    try:
        model = load_schema(document)
    except (SchemaLoadError, RecursionError) as error:
        return Unavailable(f"the schema cannot be loaded: {error}")
    try:
        data = docs_jsonl if isinstance(docs_jsonl, bytes) else open(docs_jsonl, "rb").read()  # noqa: SIM115 - read at once
        store = Ingestor(InputOptions(), chunk_size=chunk).ingest_bytes(data).store
    except (OSError, NoDocumentsError, ConfigError) as error:
        return Unavailable(f"the Document_Collection cannot be read: {error}")
    try:
        view = root_view(build_store([store[index] for index in range(len(store))], chunk), FlagSet())
        score = (scorer or MDLScorer()).score(model.root, view)
    except (CompileError, KeyError, ValueError, TypeError, OverflowError, RecursionError) as error:
        return Unavailable(f"the MDL_Scorer cannot score the schema: {type(error).__name__}: {error}")
    if not math.isfinite(score.total):
        return Unavailable("the description length is not finite")
    return DescriptionLength(score.total, score.model_bits, score.data_bits, not model.fully_supported, tuple(model.unsupported))
