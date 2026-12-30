"""Fitting the Learned_Thresholds on validation-split collections (Requirements 20.3, 20.4, 20.8).

The fit
    ``fit_threshold`` evaluates the objective a ``ThresholdSpec`` names at every value of its grid and at both ends
    of its admissible range, and takes the value with the highest objective, the smallest of them on a tie. An
    objective is a pure function of the validation examples, the value, and the values of the Technique's other
    Learned_Thresholds (the *companions*). ``fit_thresholds`` fits the Learned_Thresholds of each Technique in
    ascending order of name: a companion fitted before has its fitted value, one fitted later the lower end of its
    admissible range.

The objectives
    ``OBJECTIVES`` holds each objective under the name a ``ThresholdSpec`` gives, with the builder of its
    ``ValidationExamples``. A Technique's task registers its objective with ``register_objective``; the fitting
    code stays as it is.

    *Variant grouping.* An example is a Path of a collection with objects written along the branches of an
    ``anyOf`` or ``oneOf`` that has two or more object branches. The Technique groups those objects under the
    value, and the score is the adjusted Rand index of its groups against the branches. The objective is the mean.

    *Co-occurrence.* An example is a Path of a collection at which the schema has exactly one object subschema, a
    Record (the Inferrer mines no Map), and the documents hold an object. Its objects are mined as one Variant. A declared ``dependentRequired`` entry is
    found when the emitted entries and the emitted ``required`` list imply it; an emitted entry is correct when the
    declared entries and the declared ``required`` list imply it. The objective is the F1 of the two shares over all
    examples together. Where no schema declares an entry that could be found, there is no example: every value
    would score 0.

    *Tagged_Unions.* An example is a Path of a collection at which the schema has an ``anyOf`` or ``oneOf`` whose
    object branches each fix one common property to values of their own (``const`` or ``enum``), and the documents
    hold an object. The trees are trained on the objects once. For a value, the candidate that would be selected
    gives its dedicated value groups, and the F1 compares them, over all examples together, with the value sets of
    the declared branches as the objects show them. No Variant tree is trained here: the Variants depend on other
    Learned_Thresholds.

    *Exclusion_Rules.* An example is a Path of a collection at which the schema has exactly one object subschema, a
    Record, and the documents hold an object: fields of different branches are apart because of the branches, which
    the Inferrer's enforcement test sees and the fitting does not. What the schema declares there is read as sets of fields no object may hold together: the
    ``required`` list under a ``not`` (alone, or in each entry of an ``anyOf`` under it), and for a ``oneOf`` whose
    branches each require fields of their own and declare those of the others ``false``, the fields of each pair of
    branches. The candidates are mined from the objects once, with every field a member of its own. For a value,
    the candidates whose Confidence reaches it give their pairs of members, and the F1 compares the two sides as
    sets of field sets, over all examples together. Description length takes no part: the threshold is what selects
    a rule that description length does not. Where no schema declares such a set there is no example.

    *Keys, references and Functional_Dependencies.* No source schema declares one, so the documents say what is
    true. The documents of a collection are cut into two halves by a seeded permutation. The candidates of the
    three kinds are mined on the first half, read Path by Path through its Naive_Merge schema, every key candidate
    taken as selected and no sample drawn. An example is one candidate, with its Confidence and whether its pattern
    still holds on the second half. For a value, the candidates whose Confidence reaches it are selected, and the
    F1 compares them with those that hold, over all examples of the kind together.

    *Semantic types.* An example is a field of a collection that was given a string. The calibrated
    Semantic_Type_Classifier predicts its semantic type as a run would. For a value, the fields predicted with at
    least that probability emit the Format or Pattern of the predicted type, unless it rejects a string of the
    field, and the F1 compares what is emitted, over all examples together, with the Format or Pattern of the type
    each field is labeled with. The Trainer hands in the examples, made with the classifier it trained
    (``semantic_validation``). Where no field of the validation split is given what it declares at any value,
    nothing is fitted and the reason is recorded.

What does not depend on the value (the flattened objects, their signatures, the description lengths, the mined and
judged rules) is kept in ``ValidationExamples.cache``.
"""

from __future__ import annotations

import json
import math
from functools import partial
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import asdict, dataclass, field, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np
from sklearn.metrics import adjusted_rand_score

from jsinfer.bench.splits import VAL
from jsinfer.config import registry, thresholds
from jsinfer.config.resources import CHUNK_SIZE, EXCLUSION_MAX_CLIQUES, EXCLUSION_MAX_MEMBERS, IFOREST_N_ESTIMATORS, SYNTH_MAX_DEPTH, SYNTH_MAX_NODES, WORKERS
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.config.thresholds import (
    DEPENDENT_REQUIRED_F1, EXCLUSION_RULE_F1, LABELING_VOTES, LOF_NEIGHBORS_GRID, OUTLIER_FLAG_F1, SEMANTIC_F1, SPLIT_HALF_F1, SUGGESTION_F1, TAGGED_UNION_F1,
    VARIANT_ARI, ThresholdSpec,
)  # fmt: skip
from jsinfer.corpus.advisor import KIND as SUGGESTION_KIND
from jsinfer.corpus.advisor import MIN_CONFIDENCE as SUGGEST_MIN_CONFIDENCE
from jsinfer.corpus.advisor import CorpusAdvisor, failed_condition, field_of
from jsinfer.corpus.index import SUGGESTIBLE, constraint_text
from jsinfer.io.validator import Validator
from jsinfer.core.observations import build_store
from jsinfer.core.determinism import rng
from jsinfer.core.paths import ROOT, Path
from jsinfer.core.provenance import laplace
from jsinfer.core.sampling import sample_indices
from jsinfer.core.schema_model import split_pointer
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.core.workers import single_threaded
from jsinfer.decide.context import InferenceContext, make_context
from jsinfer.decide.engine import MDL_TECHNIQUE
from jsinfer.deps.cooccurrence import MIN_CONFIDENCE, MIN_SUPPORT, Pair, cooccurrence, derives, mine, reduce_rules, select, supported
from jsinfer.deps import exclusions, keys
from jsinfer.deps.presence import Presence, presence
from jsinfer.deps.tagged_unions import BRANCH_SUPPORT, DiscriminatorCandidate, mine_candidates
from jsinfer.io.load import load_schema
from jsinfer.io.validator import CompileError
from jsinfer.learn.bundle import TECHNIQUE_OFF, ModelBundle, Omission
from jsinfer.learn.labeling_functions import ABSTAIN, function_of, functions_of, reader
from jsinfer.learn.labels import JUDGMENT_CLASSES, JudgmentKind, SchemaGraph
from jsinfer.learn.mutations import negatives
from jsinfer.learn.semantic_model import field_strings
from jsinfer.learn.trainer import KindExamples, build_examples, observed_values, oracle_configuration, schema_paths
from jsinfer.robust.outliers import (
    IFOREST_SCORE, ISOLATION_FOREST, LOF, LOF_NEIGHBORS, LOF_SCORE, SAMPLE_LOF, canonical_order, document_features, isolation_forest_scores, lof_scores,
)  # fmt: skip
from jsinfer.values.semantic import MAPPING, MIN_PROBABILITY, SemanticTypeClassifier
from jsinfer.structure.variants import (
    DBSCAN_EPS, DBSCAN_MIN_SAMPLES, HDBSCAN_MIN_CLUSTER_SIZE, KEYSET_JACCARD, TECHNIQUES, GroupingLengths, Signatures, jaccard_distances, object_signatures,
)  # fmt: skip

if TYPE_CHECKING:
    from jsinfer.learn.synth import GeneratedCollection

NO_EXAMPLE: Final = "the validation split has no example for the Decision_Point kind"
COMPANION_OMITTED: Final = "another Learned_Threshold of its Technique is omitted"
NOTHING_RIGHT: Final = "the objective is 0 at every candidate value: no example of the validation split was decided right"


@dataclass(frozen=True, eq=False)
class ValidationExample:
    """A place in a collection and what is true there. An objective that judges whole documents uses the root Path."""

    collection: GeneratedCollection
    path: Path
    truth: Any  # whatever the objective compares with

    @property
    def split(self) -> str | None:
        """The split of the source schema."""
        return self.collection.split


@dataclass(frozen=True, eq=False)
class ValidationExamples(Sequence[ValidationExample]):
    """What one objective is evaluated on."""

    examples: tuple[ValidationExample, ...]
    config: RunConfiguration  # of the training runs: the seed, the Resource_Parameters and the enabled Techniques
    training_data: str  # the identifier of the Training_Data
    statistics: Mapping[str, Sequence[float]] = field(default_factory=dict)  # by Learned_Threshold: what it is compared with
    cache: dict[Any, Any] = field(default_factory=dict)  # for the objective: what does not depend on the value tried
    parts: Mapping[str, ValidationExamples] = field(default_factory=dict)  # by Learned_Threshold: the examples it is fitted on, where they differ
    unfit: Omission | None = None  # why nothing can be fitted on these examples, though there are some

    def __len__(self) -> int:
        return len(self.examples)

    def __getitem__(self, index: Any) -> Any:
        return self.examples[index]

    def __iter__(self) -> Iterator[ValidationExample]:
        return iter(self.examples)


Objective = Callable[[ValidationExamples, ThresholdSpec, float, Mapping[str, float]], float]
"""``objective(val, spec, value, companions)``; higher is better."""
Builder = Callable[[Sequence["GeneratedCollection"], RunConfiguration, str], ValidationExamples]
"""``build(collections, config, training_data)``. It makes examples of validation-split collections only."""

OBJECTIVES: dict[str, tuple[Objective, Builder]] = {}
"""Every registered objective by name."""


def register_objective(name: str, objective: Objective, builder: Builder) -> None:
    if name in OBJECTIVES:
        raise ValueError(f"the objective {name!r} is registered twice")
    OBJECTIVES[name] = (objective, builder)


def _registered(spec: ThresholdSpec) -> tuple[Objective, Builder]:
    if spec.objective not in OBJECTIVES:
        raise ValueError(f"Learned_Threshold {spec.name!r}: no objective is registered as {spec.objective!r}")
    return OBJECTIVES[spec.objective]


@dataclass(frozen=True)
class ThresholdRecord:
    """A fitted Learned_Threshold, as the Model_Bundle holds it (20.4)."""

    name: str
    technique: str
    decision_point: str
    objective: str
    admissible: tuple[float, float]
    value: int | float
    objective_value: float  # at the fitted value
    n_examples: int  # of the validation split
    training_data: str

    def to_json(self) -> dict[str, Any]:
        """The record in ``thresholds.json``, where it stands under its name."""
        held = asdict(self)
        del held["name"]
        return {**held, "admissible": list(self.admissible)}


def candidate_values(spec: ThresholdSpec, val: ValidationExamples) -> list[int | float]:
    """The values tried, ascending: the grid and both ends of the admissible range."""
    low, high = spec.admissible
    given = [low, high, *(spec.grid(val) if spec.grid is not None else ())]
    rounded = [round(value) if spec.integer else float(value) for value in given]
    return sorted({value for value in rounded if low <= value <= high})


def fit_threshold(spec: ThresholdSpec, val: ValidationExamples, companions: Mapping[str, float] | None = None) -> ThresholdRecord | Omission:
    """The value with the highest objective, the smallest on a tie, or why there is none.

    An F1 objective that is 0 at every candidate value says nothing about the values: nothing was decided
    right at any of them. The tie rule would then store the smallest value, the one that accepts the most, as
    if it had been learned. The Learned_Threshold is omitted instead, so its Technique falls back (20.6).

    Raises ``ValueError`` for an example of a schema outside the validation split, and for an objective that is
    not registered.
    """
    objective, _ = _registered(spec)
    val = val.parts.get(spec.name, val)
    for example in val:
        if example.split != VAL:
            raise ValueError(f"Learned_Threshold {spec.name!r} is fitted on the validation split, not on schema {example.collection.schema_id} of {example.split!r}")
    if not len(val):
        return Omission(spec.name, NO_EXAMPLE)
    if val.unfit is not None:
        return replace(val.unfit, artifact=spec.name)
    held = dict(companions or {})
    with single_threaded():
        scored = [(objective(val, spec, value, held), value) for value in candidate_values(spec, val)]
    best, fitted = max(scored, key=lambda pair: (pair[0], -pair[1]))
    if spec.objective.startswith("F1 ") and best <= 0:
        return Omission(spec.name, NOTHING_RIGHT)
    return ThresholdRecord(spec.name, spec.technique, spec.decision_point, spec.objective, spec.admissible, fitted, float(best), len(val), val.training_data)


def fit_thresholds(
    collections: Iterable[GeneratedCollection], config: RunConfiguration, training_data: str, names: Iterable[str] | None = None,
    *, built: Mapping[str, ValidationExamples] | None = None, gated: bool = True,
) -> dict[str, ThresholdRecord | Omission]:  # fmt: skip
    """Fit the registered Learned_Thresholds, or only those ``names``, in order of name; one entry for each.

    The Learned_Thresholds fitted together are those of one Technique, or of one Labeling_Function. ``built`` gives
    the validation examples of an objective that the caller has already, by the name of the objective. With
    ``gated`` off, what a disabled Technique reads is fitted too; with it on, a Learned_Threshold is left out when
    every Technique that reads it is disabled. Raises ``ValueError``, before anything is fitted,
    when an objective is not registered.
    """
    held = list(collections)
    specs = [thresholds.spec(name) for name in sorted(set(thresholds.THRESHOLDS if names is None else names))]
    for spec in specs:
        _registered(spec)
    built = dict(built or {})
    fitted: dict[str, ThresholdRecord | Omission] = {}
    for spec in specs:
        together = [other for other in specs if other.group == spec.group and other.name != spec.name]
        if gated and not any(config.techniques[reader] for reader in spec.readers):
            fitted[spec.name] = Omission(spec.name, TECHNIQUE_OFF)
            continue
        omitted = [fitted[other.name] for other in together if isinstance(fitted.get(other.name), Omission)]
        if omitted:
            # The cut-offs of one Labeling_Function are fitted on the same examples: what left one out leaves the other out.
            fitted[spec.name] = replace(omitted[0], artifact=spec.name) if spec.trainer_only else Omission(spec.name, COMPANION_OMITTED)
            continue
        if spec.objective not in built:
            built[spec.objective] = _registered(spec)[1](held, config, training_data)
        done = {other.name: fitted[other.name] for other in together if other.name in fitted}
        companions = {other.name: done[other.name].value if other.name in done else other.admissible[0] for other in together}  # type: ignore[union-attr]
        fitted[spec.name] = fit_threshold(spec, built[spec.objective], companions)
    return fitted


# ---------------------------------------------------------------------------
# Running a Technique under the values tried
# ---------------------------------------------------------------------------


class _WithThresholds:
    """The Model_Bundle of a configuration with the Learned_Thresholds replaced by the values tried."""

    def __init__(self, bundle: ModelBundle, values: Mapping[str, float]) -> None:
        self._bundle, self._values = bundle, dict(values)

    def threshold(self, name: str) -> Any:
        return self._values[name] if name in self._values else self._bundle.threshold(name)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._bundle, name)


def _trial(val: ValidationExamples, values: Mapping[str, float], techniques: Mapping[str, bool]) -> InferenceContext:
    """A context in which the Learned_Thresholds have ``values`` and the ``techniques`` are on or off as given."""
    config = val.config.with_flags({TECHNIQUES_PREFIX + name: state for name, state in techniques.items()})
    return make_context(config, _WithThresholds(ModelBundle.open(config.model_bundle), values))  # type: ignore[arg-type]


def _view_of(objects: Sequence[Any], path: Path, config: RunConfiguration) -> View:
    """The view of values taken out of their documents, at the Path they come from."""
    return replace(root_view(build_store(objects, int(config.resources[CHUNK_SIZE])), FlagSet()), path=path)


# ---------------------------------------------------------------------------
# Variant grouping
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _Branches:
    """The objects of an example, as their signatures, and the branch of each."""

    signatures: Signatures
    lengths: GroupingLengths
    of_object: tuple[int, ...]


def _at(value: Any, pointer: str) -> Any:
    for token in split_pointer(pointer):
        value = value[int(token)] if isinstance(value, list) else value[token]
    return value


def _grouping_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per collection and Path with objects whose branch is recorded."""
    examples = []
    statistics: dict[str, list[float]] = {name: [] for name in (KEYSET_JACCARD, DBSCAN_EPS, DBSCAN_MIN_SAMPLES, HDBSCAN_MIN_CLUSTER_SIZE)}
    scorer = make_context(config).scorer
    assert scorer is not None
    for collection in collections:
        if collection.split != VAL or not collection.choices:
            continue
        # An object below two nested choices has a branch of each: they make one class together.
        chosen: dict[Path, dict[tuple[int, str], list[tuple[str, int]]]] = {}
        for choice in collection.choices:
            chosen.setdefault(choice.path, {}).setdefault((choice.document, choice.instance), []).append((choice.keyword, choice.branch))
        documents = collection.values()
        for path in sorted(chosen):
            places = sorted(chosen[path])
            classes = [tuple(sorted(chosen[path][place])) for place in places]
            numbers = {held: number for number, held in enumerate(sorted(set(classes)))}
            signatures = object_signatures(_view_of([_at(documents[document], instance) for document, instance in places], path, config))
            truth = _Branches(signatures, GroupingLengths(signatures, scorer), tuple(numbers[held] for held in classes))
            examples.append(ValidationExample(collection, path, truth))
            _observe(truth, statistics)
    return ValidationExamples(tuple(examples), config, training_data, statistics)


def _observe(truth: _Branches, statistics: Mapping[str, list[float]]) -> None:
    """Add what the four Learned_Thresholds are compared with in one example."""
    signatures, n = truth.signatures, len(truth.signatures)
    keys, distances = [signatures.keys(index) for index in range(n)], jaccard_distances(signatures)
    for a in range(n):
        for b in range(a + 1, n):
            # Of two distinct signatures one at least holds a key.
            statistics[KEYSET_JACCARD].append(len(keys[a] & keys[b]) / len(keys[a] | keys[b]))
            statistics[DBSCAN_EPS].append(float(distances[a, b]))
    statistics[DBSCAN_MIN_SAMPLES].extend(signatures.counts)
    for branch in range(max(truth.of_object) + 1):
        members = [int(index) for index, held in zip(signatures.of_object, truth.of_object, strict=True) if held == branch]
        statistics[DBSCAN_MIN_SAMPLES].append(len(members))
        statistics[HDBSCAN_MIN_CLUSTER_SIZE].append(len(set(members)))


def grouping_ari(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The mean adjusted Rand index of the Technique's groups against the branches the objects were written along."""
    ctx = _trial(val, {**companions, spec.name: value}, {spec.technique: True})
    scores = []
    for example in val:
        truth = example.truth
        labels = TECHNIQUES[spec.technique](truth.signatures, truth.lengths, ctx, example.path).labels
        scores.append(float(adjusted_rand_score(truth.of_object, [labels[index] for index in truth.signatures.of_object])))
    return math.fsum(scores) / len(scores)


register_objective(VARIANT_ARI, grouping_ari, _grouping_examples)


# ---------------------------------------------------------------------------
# Co-occurrence
# ---------------------------------------------------------------------------


@dataclass(frozen=True, eq=False)
class _Declared:
    """The objects of an example as one Variant, and what the schema says of which fields they hold."""

    objects: View
    held: Presence
    rules: tuple[Pair, ...]
    required: tuple[str, ...]


def _cooccurrence_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per collection and Path with one Record subschema and an object, if any schema declares a rule at such a Path."""
    examples = []
    statistics: dict[str, list[float]] = {MIN_SUPPORT: [], MIN_CONFIDENCE: []}
    for collection in collections:
        if collection.split != VAL:
            continue
        labels = collection.labels
        records = [path for path in schema_paths(labels) if (labels[path, "record_or_map"], labels[path, "merge_or_split"]) == ("record", "merged")]
        graph = SchemaGraph(load_schema(collection.schema))
        nodes = graph.walk(int(config.resources[SYNTH_MAX_DEPTH]), int(config.resources[SYNTH_MAX_NODES]))
        values = observed_values(schema_paths(labels), collection.values())
        for path in sorted(records):
            objects = [value for value in values.get(path, ()) if isinstance(value, dict)]
            if not objects:
                continue
            binding = graph.binding(nodes[path])
            rules = {(name, other) for node in binding for name, others in node.kw.get("dependentRequired", {}).items() for other in others if other != name}
            view = _view_of(objects, path, config)
            truth = _Declared(view, presence(view), tuple(sorted(rules)), tuple(sorted({name for node in binding for name in node.kw.get("required", ())})))
            examples.append(ValidationExample(collection, path, truth))
            counts = [truth.held.count(antecedent) for antecedent, _ in mine(truth.held)]
            statistics[MIN_SUPPORT].extend(counts)
            statistics[MIN_CONFIDENCE].extend(laplace(count, count) for count in counts)
    declared = any(not derives((), example.truth.required, rule) for example in examples for rule in example.truth.rules)
    return ValidationExamples(tuple(examples) if declared else (), config, training_data, statistics)


def _emitted(val: ValidationExamples, number: int, spec: ThresholdSpec, ctx: InferenceContext) -> list[Pair]:
    """The rules the Technique writes for one example."""
    truth = val[number].truth
    if spec.name != MIN_SUPPORT:
        return [rule.pair for rule in cooccurrence(truth.objects, truth.held, (), ctx)]
    # Description length judges each candidate by itself, so one judgment of all of them serves every value.
    if number not in val.cache:
        mined = mine(truth.held)
        val.cache[number] = mined, {rule.pair for rule in select(mined, truth.held, truth.objects, {}, ctx)}
    mined, selected = val.cache[number]
    return reduce_rules([pair for pair in supported(mined, truth.held, truth.objects, ctx) if pair in selected], truth.held.required)


def dependent_required_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of the emitted ``dependentRequired`` entries against the declared ones, each side up to implication.

    ``cooccur.min_confidence`` selects rules only while description length does not, and is fitted with that
    Technique off; ``cooccur.min_support`` is fitted under the default selection.
    """
    techniques = {spec.technique: True, MDL_TECHNIQUE: True}
    if spec.name == MIN_CONFIDENCE:  # with the Techniques that require description length, which may not stay on without it (28.8)
        techniques = {spec.technique: True, **dict.fromkeys((MDL_TECHNIQUE, *registry.requiring(MDL_TECHNIQUE)), False)}
    ctx = _trial(val, {**companions, spec.name: value}, techniques)
    declared = found = emitted = correct = 0
    for number, example in enumerate(val):
        truth = example.truth
        written = _emitted(val, number, spec, ctx)
        declared, emitted = declared + len(truth.rules), emitted + len(written)
        found += sum(derives(written, truth.held.required, rule) for rule in truth.rules)
        correct += sum(derives(truth.rules, truth.required, rule) for rule in written)
    if not found or not correct:
        return 0.0
    recall, precision = found / declared, correct / emitted
    return 2 * precision * recall / (precision + recall)


register_objective(DEPENDENT_REQUIRED_F1, dependent_required_f1, _cooccurrence_examples)


# ---------------------------------------------------------------------------
# Tagged_Unions
# ---------------------------------------------------------------------------

ValueSet = frozenset[tuple[str, Any]]
"""Discriminator values, each with the name of its type, so that ``1`` and ``true`` differ."""


@dataclass(frozen=True, eq=False)
class _Union:
    """The objects of an example, and the Discriminator the schema declares for them with the values of each branch."""

    objects: View
    name: str
    branches: tuple[ValueSet, ...]  # of the declared values, those some object holds; a branch none of whose values occurs is left out


def _keyed(values: Iterable[Any]) -> ValueSet:
    return frozenset((type(value).__name__, value) for value in values)


def _fixed_values(graph: SchemaGraph, branch: Any, name: str) -> ValueSet | None:
    """The values a branch fixes the property to, by ``const`` or ``enum`` of strings, integers and booleans."""
    for node in graph.about(branch):
        held = node.kw.get("properties", {}).get(name) if node.boolean is None else None
        for below in graph.about(held) if held is not None else ():
            values = [below.kw["const"]] if "const" in below.kw else below.kw.get("enum")
            if values and all(isinstance(value, str | int) for value in values):
                return _keyed(values)
    return None


def declared_discriminator(graph: SchemaGraph, nodes: Sequence[Any]) -> tuple[str, tuple[ValueSet, ...]] | None:
    """The Discriminator branches the schema declares at a Path: the first property, in code-point order, that
    each of two or more object branches of one ``anyOf`` or ``oneOf`` fixes to values no other branch names."""
    for node in nodes:
        for keyword in ("anyOf", "oneOf"):
            branches = [branch for branch in node.kw.get(keyword, ()) if graph.describes_object(branch)] if node.boolean is None else []
            if len(branches) < 2:  # noqa: PLR2004
                continue
            names = sorted({name for branch in branches for about in graph.about(branch) if about.boolean is None for name in about.kw.get("properties", {})})
            for name in names:
                fixed = [_fixed_values(graph, branch, name) for branch in branches]
                if all(held is not None for held in fixed) and sum(len(held) for held in fixed if held) == len(frozenset().union(*(held or () for held in fixed))):
                    return name, tuple(held for held in fixed if held is not None)
    return None


def _tagged_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per collection and Path where the schema declares Discriminator branches and the documents hold an object."""
    examples = []
    for collection in collections:
        if collection.split != VAL:
            continue
        graph = SchemaGraph(load_schema(collection.schema))
        nodes = graph.walk(int(config.resources[SYNTH_MAX_DEPTH]), int(config.resources[SYNTH_MAX_NODES]))
        values = observed_values(schema_paths(collection.labels), collection.values())
        for path in sorted(nodes):
            objects = [value for value in values.get(path, ()) if isinstance(value, dict)]
            declared = declared_discriminator(graph, nodes[path]) if objects else None
            if declared is None:
                continue
            name, branches = declared
            seen = _keyed(value[name] for value in objects if name in value and isinstance(value[name], str | int))
            examples.append(ValidationExample(collection, path, _Union(_view_of(objects, path, config), name, tuple(held & seen for held in branches if held & seen))))
    val = ValidationExamples(tuple(examples), config, training_data, {BRANCH_SUPPORT: []})
    # The grid: the Support ratios of the value groups the trees give. They do not depend on the value tried.
    for number in range(len(val)):
        val.statistics[BRANCH_SUPPORT].extend(group.ratio for candidate in _tagged_candidates(val, number) for group in candidate.groups)  # type: ignore[attr-defined]
    return val


def _tagged_candidates(val: ValidationExamples, number: int) -> tuple[DiscriminatorCandidate, ...]:
    """The Discriminator candidates of one example, mined once."""
    key = (BRANCH_SUPPORT, number)
    if key not in val.cache:
        spec = thresholds.spec(BRANCH_SUPPORT)
        ctx = _trial(val, {BRANCH_SUPPORT: spec.admissible[1]}, {spec.technique: True})
        with single_threaded():
            val.cache[key] = mine_candidates(val[number].truth.objects, (), ctx).candidates
    return val.cache[key]


def tagged_union_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of the dedicated value groups against the declared Discriminator branches, over all examples together.

    For each example the candidate with the lowest description length among those with a value group at or above
    ``value`` is taken, the smallest name on a tie, as the Decision_Point selects it; its groups at or above
    ``value`` are what would be emitted as dedicated branches. A group is correct when it is the Discriminator the
    schema declares and holds exactly the observed values of one declared branch.
    """
    declared = emitted = correct = 0
    for number, example in enumerate(val):
        truth = example.truth
        declared += len(truth.branches)
        eligible = [candidate for candidate in _tagged_candidates(val, number) if candidate.eligible(value)]
        if not eligible:
            continue
        selected = min(eligible, key=lambda candidate: (candidate.score.total, candidate.name))
        groups = [_keyed(group.values) for group in selected.groups if group.ratio >= value]
        emitted += len(groups)
        correct += sum(1 for group in groups if selected.name == truth.name and group in truth.branches)
    if not correct:
        return 0.0
    recall, precision = correct / declared, correct / emitted
    return 2 * precision * recall / (precision + recall)


register_objective(TAGGED_UNION_F1, tagged_union_f1, _tagged_examples)


# ---------------------------------------------------------------------------
# Exclusion_Rules
# ---------------------------------------------------------------------------

FieldSet = frozenset[str]
"""Fields no object may hold together."""


@dataclass(frozen=True, eq=False)
class _Exclusive:
    """What the schema forbids at the Path of an example, and the candidates of its objects with their Confidences."""

    declared: frozenset[FieldSet]
    candidates: tuple[tuple[float, frozenset[FieldSet]], ...]  # the Confidence, and the fields of each pair of members


def _names(value: Any) -> FieldSet | None:
    return frozenset(value) if isinstance(value, list) and len(value) >= 2 and all(isinstance(name, str) for name in value) else None  # noqa: PLR2004


def declared_exclusions(nodes: Iterable[Any]) -> frozenset[FieldSet]:
    """The sets of fields the ``nodes`` of one Path forbid together, by the two forms an Exclusion_Rule is written in."""
    found: set[FieldSet] = set()
    for node in nodes:
        if node.boolean is not None:
            continue
        inner = node.kw.get("not")
        if inner is not None and inner.boolean is None:
            entries = inner.kw["anyOf"] if isinstance(inner.kw.get("anyOf"), list) else [inner]
            found.update(names for names in (_names(entry.kw.get("required")) for entry in entries if entry.boolean is None) if names)
        branches = node.kw.get("oneOf")
        if isinstance(branches, list) and len(branches) >= 2 and all(branch.boolean is None for branch in branches):  # noqa: PLR2004
            needed = [frozenset(name for name in branch.kw.get("required", ()) if isinstance(name, str)) for branch in branches]
            banned = [
                {name for name, held in branch.kw.get("properties", {}).items() if held.boolean is False} if isinstance(branch.kw.get("properties"), dict) else set()
                for branch in branches
            ]  # fmt: skip
            others = [frozenset().union(*(needed[other] for other in range(len(branches)) if other != index)) for index in range(len(branches))]
            if all(needed) and all(others[index] - needed[index] <= banned[index] for index in range(len(branches))):
                found.update(needed[a] | needed[b] for a in range(len(branches)) for b in range(a + 1, len(branches)) if needed[a] != needed[b])
    return frozenset(found)


def _exclusion_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per collection and Path with one Record subschema and an object, if any schema forbids fields together at such a Path."""
    examples = []
    statistics: dict[str, list[float]] = {exclusions.MIN_CONFIDENCE: []}
    most, limit = int(config.resources[EXCLUSION_MAX_MEMBERS]), int(config.resources[EXCLUSION_MAX_CLIQUES])
    for collection in collections:
        if collection.split != VAL:
            continue
        labels = collection.labels
        graph = SchemaGraph(load_schema(collection.schema))
        nodes = graph.walk(int(config.resources[SYNTH_MAX_DEPTH]), int(config.resources[SYNTH_MAX_NODES]))
        values = observed_values(schema_paths(labels), collection.values())
        records = [path for path in schema_paths(labels) if (labels[path, "record_or_map"], labels[path, "merge_or_split"]) == ("record", "merged")]
        for path in sorted(records):
            objects = [value for value in values.get(path, ()) if isinstance(value, dict)]
            if not objects:
                continue
            members = exclusions.members_of(presence(_view_of(objects, path, config)), (), most)
            candidates = []
            for clique in exclusions.maximal_cliques(exclusions.never_together(members), limit)[0]:
                expected = exclusions.expected_copresence(members.n, [members.counts[index] / members.n for index in clique])
                pairs = frozenset(frozenset({*members.members[a], *members.members[b]}) for at, a in enumerate(clique) for b in clique[at + 1 :])
                candidates.append((exclusions.confidence(expected), pairs))
            examples.append(ValidationExample(collection, path, _Exclusive(declared_exclusions(graph.binding(nodes[path])), tuple(candidates))))
            statistics[exclusions.MIN_CONFIDENCE].extend(held for held, _ in candidates)
    declared = any(example.truth.declared for example in examples)
    return ValidationExamples(tuple(examples) if declared else (), config, training_data, statistics)


def exclusion_rule_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of the field sets the rules selected by Confidence forbid against those the schema forbids, over all examples together."""
    declared = emitted = correct = 0
    for example in val:
        truth = example.truth
        forbidden = frozenset().union(*(pairs for held, pairs in truth.candidates if held >= value))
        declared, emitted, correct = declared + len(truth.declared), emitted + len(forbidden), correct + len(forbidden & truth.declared)
    if not correct:
        return 0.0
    recall, precision = correct / declared, correct / emitted
    return 2 * precision * recall / (precision + recall)


register_objective(EXCLUSION_RULE_F1, exclusion_rule_f1, _exclusion_examples)


# ---------------------------------------------------------------------------
# Keys, references and Functional_Dependencies
# ---------------------------------------------------------------------------

SPLIT_HALF: Final = "split_half"  # the purpose of the stream that cuts a collection in two


@dataclass(frozen=True)
class _Held:
    """A candidate found on the first half of a collection that the second half can test: its Confidence, and whether it holds there."""

    confidence: float
    holds: bool


def _split_half_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per candidate found on the first half of a validation collection that the second half can test, by Learned_Threshold.

    A candidate of which the second half holds no value is no example (``keys.holds``): it is neither right nor
    wrong, and the number of examples of a fitted Learned_Threshold is the number of candidates tested. The
    values of a reference in the second half are looked for among the values of its key in the whole collection.
    """
    found: dict[str, list[ValidationExample]] = {keys.KEYS_MIN_CONFIDENCE: [], keys.IND_MIN_CONFIDENCE: [], keys.FD_MIN_CONFIDENCE: []}
    chunk = int(config.resources[CHUNK_SIZE])
    for collection in collections:
        if collection.split != VAL:
            continue
        documents = collection.values()
        if len(documents) < 4:  # noqa: PLR2004
            continue  # a half of one document shows no pattern
        order = rng(config.seed, SPLIT_HALF, collection.schema_id, collection.k).permutation(len(documents))
        first = [documents[index] for index in sorted(order[: len(documents) // 2].tolist())]
        mined = keys.mine_documents(first, chunk)
        whole = root_view(build_store(documents, chunk), FlagSet())  # one row per document, in their order
        in_second = np.zeros(len(documents), dtype=bool)
        in_second[order[len(documents) // 2 :]] = True
        other = whole.subset(in_second)
        for name, candidates in ((keys.KEYS_MIN_CONFIDENCE, mined.keys), (keys.IND_MIN_CONFIDENCE, mined.references), (keys.FD_MIN_CONFIDENCE, mined.dependencies)):
            for candidate in candidates:
                path = candidate.object if isinstance(candidate, keys.FdCandidate) else candidate.path
                held = keys.holds(candidate, other, whole)
                if held is not None:
                    found[name].append(ValidationExample(collection, path, _Held(candidate.confidence, held)))
    parts = {
        name: ValidationExamples(tuple(examples), config, training_data, {name: [example.truth.confidence for example in examples]})
        for name, examples in found.items()
    }
    return ValidationExamples((), config, training_data, parts=parts)


def split_half_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of the candidates whose Confidence reaches the value against those that hold on the other half."""
    selected = [example.truth for example in val if example.truth.confidence >= value]
    correct = sum(1 for held in selected if held.holds)
    true = sum(1 for example in val if example.truth.holds)
    if not correct:
        return 0.0
    precision, recall = correct / len(selected), correct / true
    return 2 * precision * recall / (precision + recall)


register_objective(SPLIT_HALF_F1, split_half_f1, _split_half_examples)


# ---------------------------------------------------------------------------
# Corpus suggestions
# ---------------------------------------------------------------------------
# An example is a Path of a collection that ends in a field of the schema (an entry under ``properties``) and at
# which the documents hold a value. The Corpus_Index gives the suggestions of the suggesting Techniques the
# configuration enables, as a run has them: those of the field's name, and those of its siblings, the other
# members of the objects that hold the field, a Constraint both suggest once. Each either meets
# the conditions of acceptance that do not depend on the Learned_Threshold (a value, its type, the Validator, the
# keyword) or does not, which is found once. For a value of the threshold, the accepted suggestions are those of
# at least that Confidence, and the F1 compares them, over all examples together, with the suggestible Constraints
# the schema declares for every value at the Path. Where no schema declares such a Constraint there is no example.


@dataclass(frozen=True, eq=False)
class _Suggested:
    """What the schema declares at a field and what the Corpus_Index suggests there."""

    declared: frozenset[tuple[str, str]]  # the Constraints, each a keyword and the canonical text of its value
    candidates: tuple[tuple[float, tuple[str, str]], ...]  # the Confidence and the Constraint of each suggestion that the values accept


def suggestion_validation(index: Any, collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """What ``corpus.suggest_min_confidence`` is fitted on: the suggestions ``index``, a ``CorpusIndex`` of the
    training split, has for the fields of the validation-split collections, from the suggesting Techniques the
    configuration enables."""
    advisor, validator = CorpusAdvisor(index), Validator()
    order = registry.decision_point(SUGGESTION_KIND).serving
    techniques = [technique for technique in order if config.techniques[technique]]
    examples = []
    confidences: list[float] = []
    for collection in collections:
        if collection.split != VAL:
            continue
        graph = SchemaGraph(load_schema(collection.schema))
        nodes = graph.walk(int(config.resources[SYNTH_MAX_DEPTH]), int(config.resources[SYNTH_MAX_NODES]))
        values = observed_values(schema_paths(collection.labels), collection.values())
        for path in sorted(path for path in values if path in nodes and field_of(path) is not None):
            declared = set()
            for node in graph.binding(nodes[path]):
                declared |= {(keyword, text) for keyword in SUGGESTIBLE if keyword in node.kw and (text := constraint_text(keyword, node.kw[keyword])) is not None}
            siblings = {name for held in values.get(path[:-1], ()) if isinstance(held, dict) and path[-1].key in held for name in held if name != path[-1].key}
            offers = advisor.offers(path, sorted(siblings), techniques, order)
            if not offers and not declared:
                continue
            view = _view_of(values[path], path, config)
            kept = [offer for offer in offers if failed_condition(offer.suggestion, view, validator, None) is None]
            candidates = tuple((offer.confidence, (offer.keyword, constraint_text(offer.keyword, offer.value) or "")) for offer in kept)
            examples.append(ValidationExample(collection, path, _Suggested(frozenset(declared), candidates)))
            confidences.extend(confidence for confidence, _ in candidates)
    declared_any = any(example.truth.declared for example in examples)
    return ValidationExamples(tuple(examples) if declared_any else (), config, training_data, {SUGGEST_MIN_CONFIDENCE: confidences})


def _suggestion_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """Without a Corpus_Index there is nothing to suggest from, and no example: the Trainer hands in the examples
    of ``suggestion_validation`` over the index it built."""
    return ValidationExamples((), config, training_data, {SUGGEST_MIN_CONFIDENCE: []})


def suggestion_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of the suggestions accepted at the value against the Constraints the schemas declare, over all examples together."""
    declared = accepted = correct = 0
    for example in val:
        truth = example.truth
        taken = {constraint for confidence, constraint in truth.candidates if confidence >= value}
        declared, accepted, correct = declared + len(truth.declared), accepted + len(taken), correct + len(taken & truth.declared)
    if not correct:
        return 0.0
    recall, precision = correct / declared, correct / accepted
    return 2 * precision * recall / (precision + recall)


register_objective(SUGGESTION_F1, suggestion_f1, _suggestion_examples)


# ---------------------------------------------------------------------------
# The Semantic_Type_Classifier
# ---------------------------------------------------------------------------
# An example is a field of a collection that was given a string. The classifier predicts its semantic type from
# those strings and the field's names, as a run does at the field's Path. What would be emitted there, were the
# classifier alone to decide, is the Format or Pattern of the predicted type when no string of the field is
# rejected by it; what is declared is the Format or Pattern of the type the field is labeled with, its declared
# Format where it has one. For a value of the threshold, the fields of at least that probability emit, and the F1
# compares what they emit, over all examples together, with what is declared. Where no field declares anything
# there is no example, and where no field emits what it declares at any value nothing can be fitted.

NEVER_RIGHT: Final = "the classifier gives no validation-split field the Format or Pattern it declares"


@dataclass(frozen=True, eq=False)
class _Predicted:
    """What a field declares and what the classifier would have it emit."""

    pointer: str  # of the field's subschema
    declared: tuple[str, str] | None  # the keyword and value of the labeled type; None for `none`
    emitted: tuple[str, str] | None  # those of the predicted type; None when it maps to nothing or rejects a string
    probability: float


def _rejects_one(validator: Validator, constraint: tuple[str, str], strings: Iterable[str]) -> bool:
    """Whether the Format or Pattern rejects one of the strings: the Value_Inferrer withholds it then (13.6)."""
    keyword, value = constraint
    check = validator.satisfies_format if keyword == "format" else validator.matches_pattern
    try:
        return any(not check(value, text) for text in strings)
    except CompileError:
        return True


def semantic_validation(model: Any, collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """What ``semantic.min_probability`` is fitted on: what ``model``, the calibrated ``SemanticModel``, predicts
    for the fields of the validation-split collections."""
    validator = Validator()
    classifier = SemanticTypeClassifier(model, MAPPING, validator, partial(rng, config.seed))
    examples = []
    for collection in collections:
        if collection.split != VAL:
            continue
        for scalar in collection.fields:
            strings = field_strings(scalar.values)
            if not strings:
                continue
            predicted, probability = classifier.predict_strings(strings, scalar.name, scalar.parent, collection.schema_id, collection.k, scalar.pointer)
            emitted = classifier.constraint(predicted)
            if emitted is not None and _rejects_one(validator, emitted, strings):
                emitted = None
            examples.append(ValidationExample(collection, ROOT, _Predicted(scalar.pointer, classifier.constraint(scalar.label), emitted, probability)))
    truths = [example.truth for example in examples]
    unfit = None if any(truth.emitted is not None and truth.emitted == truth.declared for truth in truths) else Omission("", NEVER_RIGHT)
    declared_any = any(truth.declared is not None for truth in truths)
    statistics = {MIN_PROBABILITY: [truth.probability for truth in truths]}
    return ValidationExamples(tuple(examples) if declared_any else (), config, training_data, statistics, unfit=unfit)


def _semantic_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """Without a classifier there is nothing to predict with, and no example: the Trainer hands in the examples
    of ``semantic_validation`` over the classifier it trained."""
    return ValidationExamples((), config, training_data, {MIN_PROBABILITY: []})


def semantic_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of what the fields of at least the probability ``value`` emit against what the fields declare, over all examples together."""
    declared = emitted = correct = 0
    for example in val:
        truth = example.truth
        taken = truth.emitted if truth.probability >= value else None
        declared, emitted = declared + (truth.declared is not None), emitted + (taken is not None)
        correct += taken is not None and taken == truth.declared
    if not correct:
        return 0.0
    recall, precision = correct / declared, correct / emitted
    return 2 * precision * recall / (precision + recall)


register_objective(SEMANTIC_F1, semantic_f1, _semantic_examples)


# ---------------------------------------------------------------------------
# Document outliers
# ---------------------------------------------------------------------------

CORRUPT_ONE_IN: Final = 10
"""A validation collection gets one corrupt document for every ten of its own, and at least one."""
OUTLIER_EXAMPLES: Final = "train.outlier_examples"  # the purpose of the stream that picks and places the corrupt documents


@dataclass(frozen=True, eq=False)
class _Corrupted:
    """A collection with corrupt documents among its own: the features of all, and which are the corrupt ones."""

    rows: np.ndarray  # the features of the documents, in canonical order
    order: np.ndarray  # the document of each row
    corrupt: np.ndarray  # by document: whether it was injected
    state: int  # the random state of the Isolation Forest
    fitted_on: np.ndarray  # the rows Local Outlier Factor is fitted on


def _outlier_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """One example per validation collection for which the Mutation_Operators give a Negative_Document: the collection
    with such documents injected at seeded places, the injected indices being the truth (29.8)."""
    ctx = make_context(config)
    examples = []
    for collection in collections:
        if collection.split != VAL or len(collection.documents) < 2:  # noqa: PLR2004
            continue
        try:
            pool = [negative.document for negative in negatives(json.loads(collection.schema), collection.schema_id, config.seed, config.resources).negatives]
        except CompileError:
            continue
        if not pool:
            continue
        documents = collection.values()
        rng = ctx.rng(OUTLIER_EXAMPLES, collection.schema_id, collection.k)
        count = min(len(pool), max(1, len(documents) // CORRUPT_ONE_IN))
        chosen = sorted(rng.choice(len(pool), size=count, replace=False).tolist())
        total = len(documents) + count
        spots = set(rng.choice(total, size=count, replace=False).tolist())
        own, injected = iter(documents), iter(pool[index] for index in chosen)
        mixed = [next(injected) if index in spots else next(own) for index in range(total)]
        features = document_features(build_store(mixed, int(config.resources[CHUNK_SIZE])), ctx)
        order = canonical_order(features)
        corrupt = np.zeros(total, dtype=bool)
        corrupt[sorted(spots)] = True
        state = int(ctx.rng(ISOLATION_FOREST).integers(0, 2**31 - 1))
        fitted_on, _ = sample_indices(total, int(config.resources[SAMPLE_LOF]), ctx.rng(LOF))
        examples.append(ValidationExample(collection, (), _Corrupted(features[order], order, corrupt, state, np.asarray(fitted_on, dtype=np.int64))))
    val = ValidationExamples(tuple(examples), config, training_data, {}, {})
    low, high = thresholds.spec(LOF_NEIGHBORS).admissible
    pooled = {
        IFOREST_SCORE: [float(score) for number in range(len(val)) for score in _outlier_scores(val, number, ISOLATION_FOREST, 0)],
        # The grid of `lof.score` serves every neighbourhood size tried: it holds the scores under each of them.
        LOF_SCORE: [
            float(score) for number in range(len(val)) for size in sorted({int(low), int(high), *LOF_NEIGHBORS_GRID})
            for score in _outlier_scores(val, number, LOF, size)
        ],
    }  # fmt: skip
    return replace(val, statistics=pooled)


def _outlier_scores(val: ValidationExamples, number: int, technique: str, neighbors: int) -> np.ndarray:
    """The anomaly score of each document of an example under a Technique, by document; found once and kept."""
    key = (number, technique, neighbors)
    if key not in val.cache:
        truth: _Corrupted = val[number].truth
        if technique == ISOLATION_FOREST:
            found = isolation_forest_scores(truth.rows, int(val.config.resources[IFOREST_N_ESTIMATORS]), truth.state)
        else:
            found = lof_scores(truth.rows, neighbors, truth.fitted_on)
        scores = np.empty(len(found), dtype=np.float64)
        scores[truth.order] = found
        val.cache[key] = scores
    return val.cache[key]  # type: ignore[no-any-return]


def _flag_f1(val: ValidationExamples, technique: str, neighbors: int, cut: float) -> float:
    injected = flagged = correct = 0
    for number, example in enumerate(val):
        above = _outlier_scores(val, number, technique, neighbors) > cut
        injected, flagged, correct = injected + int(example.truth.corrupt.sum()), flagged + int(above.sum()), correct + int((above & example.truth.corrupt).sum())
    if not correct:
        return 0.0
    recall, precision = correct / injected, correct / flagged
    return 2 * precision * recall / (precision + recall)


def outlier_flag_f1(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The F1 of flagging the injected documents, over all examples together: a document is flagged when its score
    strictly exceeds the cut-off (17.1).

    ``lof.n_neighbors`` is fitted before ``lof.score``: each neighbourhood size is judged at the cut-off that serves
    it best, and the cut-off is then fitted under the size chosen.
    """
    if spec.name == IFOREST_SCORE:
        return _flag_f1(val, ISOLATION_FOREST, 0, value)
    if spec.name == LOF_NEIGHBORS:
        return max(_flag_f1(val, LOF, int(value), cut) for cut in candidate_values(thresholds.spec(LOF_SCORE), val))
    return _flag_f1(val, LOF, int(companions[LOF_NEIGHBORS]), value)


register_objective(OUTLIER_FLAG_F1, outlier_flag_f1, _outlier_examples)


# ---------------------------------------------------------------------------
# The cut-offs of the Labeling_Functions
# ---------------------------------------------------------------------------

ONE_CLASS: Final = "the validation split has no example of one of the two classes of the Judgment_Call kind"


def labeling_validation(
    kinds: Mapping[JudgmentKind, KindExamples], collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str
) -> ValidationExamples:  # fmt: skip
    """What the Learned_Thresholds of the Labeling_Functions are fitted on: for each, the validation-split examples
    of the kind of its function, with the statistic it is compared with. The examples are those the Trainer
    featurized; ``collections`` are theirs."""
    by_number = {(collection.schema_id, collection.k): collection for collection in collections}
    parts: dict[str, ValidationExamples] = {}
    for kind in JUDGMENT_CLASSES:
        held = kinds[kind].part(VAL)
        targets = held.targets
        examples = tuple(
            ValidationExample(by_number[at], ROOT, (row, int(target)))
            for at, row, target in zip(zip(held.schema_ids, held.collections, strict=True), held.features, targets, strict=True)
        )
        unfit = None if len(set(targets.tolist())) != 1 else Omission("", ONE_CLASS, held.class_counts())
        for function in functions_of(kind):
            statistics = {name: [function.statistics[name](reader(kind, row)) for row in held.features] for name in function.thresholds}
            part = ValidationExamples(examples, config, training_data, statistics, {"features": held.features, "targets": targets.tolist()}, unfit=unfit)
            parts.update(dict.fromkeys(function.thresholds, part))
    return ValidationExamples((), config, training_data, parts=parts)


def _labeling_examples(collections: Sequence[GeneratedCollection], config: RunConfiguration, training_data: str) -> ValidationExamples:
    """As ``labeling_validation``, from the collections: their validation-split ones are featurized here."""
    val = [collection for collection in collections if collection.split == VAL]
    settings = {name: value for name, value in config.resources.items() if name != WORKERS}
    return labeling_validation(build_examples(val, 1, oracle_configuration(config.seed, settings)).kinds, val, config, training_data)


def labeling_votes(val: ValidationExamples, spec: ThresholdSpec, value: float, companions: Mapping[str, float]) -> float:
    """The votes of the function of ``spec`` that are the label of their example, less those that are another class."""
    function, cuts = function_of(spec.name), {**companions, spec.name: value}
    votes = [function.vote(row, cuts) for row in val.cache["features"]]
    return float(sum(1 if vote == target else -1 for vote, target in zip(votes, val.cache["targets"], strict=True) if vote != ABSTAIN))


register_objective(LABELING_VOTES, labeling_votes, _labeling_examples)
