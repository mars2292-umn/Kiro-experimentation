"""The synthetic round-trip benchmark (Requirements 30.6, 31, 34.2).

For a Held_Out_Schema, ``prepare`` generates with the Synthetic_Generator, from the benchmark's seed:

- one training Document_Collection per configured training size. The collection of size ``n`` is collection ``n``
  of the schema, with the size fixed to ``n``, so it is the same whichever other sizes are configured;
- the held-out Positive_Documents, from streams no training collection uses: collections ``0, -1, -2, ...`` of the
  schema, ``HELDOUT_BLOCK`` documents of each, so that they are not all drawn with one collection's presence rates
  and array lengths. A document equal as a JSON value (numbers by Number_Value) to a document of any training
  collection is discarded and the next one is drawn, until the configured count is kept or ``bench.synth_attempts``
  documents were drawn;
- the Negative_Documents, once, with the Mutation_Operators.

The same Positive_Documents and Negative_Documents are used at every training size and for every system. A schema
the generator cannot give all of that for is excluded at every size, with the reason (31.12).

``run_synthetic`` runs every system on every training collection through ``run_combination`` and evaluates each
returned schema with ``evaluate``: recall, the negative rejection rate and their harmonic mean; the rejection rate
per Mutation_Operator; Judgment_Call accuracy per kind; Constraint precision and recall per kind; the schema size;
the description length with the training collection; and, stored beside the metrics, the inclusion relation the
Subschema_Checker gives for the inferred schema and the ground truth, with its counterexamples. The ground truth of
every comparison is the Held_Out_Schema as the Schema_Loader re-emits it in draft 2020-12.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Final

from jsinfer.bench import metrics
from jsinfer.bench.baselines.base import BaselineAdapter, Schema, UnavailableSystem, probe
from jsinfer.bench.metrics import CONSTRAINT_KINDS, Unavailable, Value
from jsinfer.bench.runner import Combination, Evaluation, Excluded, Result, ResultSet, configuration_of, evaluation_digest, run_combination, unavailable_result
from jsinfer.bench.splits import HELDOUT, SchemaSplit
from jsinfer.config.resources import BENCH_SYNTH_ATTEMPTS, RUN_TIMEOUT_S, defaults
from jsinfer.core.determinism import digest, sorted_canonical_bytes
from jsinfer.core.jsonvalue import canonical_value
from jsinfer.core.schema_model import SchemaModel, node_to_document
from jsinfer.io.explain import ExplainError, load_explanation
from jsinfer.io.ingest import parse_document
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.subschema import Direction, Relation, SubschemaChecker, Undecided
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.mutations import OPERATOR_NAMES, Negatives, negatives
from jsinfer.learn.synth import Distribution, GeneratorConfig, SchemaExcluded, SyntheticGenerator

if TYPE_CHECKING:
    from jsinfer.bench.leakage import Benchmark

HELDOUT_BLOCK: Final = 50
"""The held-out Positive_Documents drawn with one collection's parameters."""

NOT_GENERATED: Final = "excluded from synthetic generation"
NOT_LOADED: Final = "the schema cannot be loaded"
PARTIAL: Final = "the schema is partially supported"
NO_TRAINING: Final = "a training collection cannot be generated"
NO_HELDOUT: Final = "the held-out Positive_Documents cannot be generated"
NO_NEGATIVES: Final = "the Negative_Documents cannot be generated"

RECALL, NEGATIVE_REJECTION, HARMONIC = "recall", "negative_rejection", "harmonic"
SCHEMA_SIZE, DESCRIPTION_LENGTH = "schema_size", "description_length"
INCLUSION: Final = "inclusion"
CALIBRATION: Final = "calibration"
"""In the details of a result of a system that gives Confidences: its Constraints with their Confidence and correctness."""
OPERATORS: Final = "operators"
"""In the details of a result: for each Mutation_Operator the Negative_Documents it produced and how many the schema rejects."""
UNDECIDED, UNSUPPORTED = "undecided", "unsupported"
METRICS: Final = (
    RECALL, NEGATIVE_REJECTION, HARMONIC,
    *(f"rejection.{name}" for name in OPERATOR_NAMES),
    *(f"judgment.{kind}" for kind in JUDGMENT_CLASSES),
    *(f"constraint_{side}.{kind}" for kind in CONSTRAINT_KINDS for side in ("precision", "recall")),
    SCHEMA_SIZE, DESCRIPTION_LENGTH,
)  # fmt: skip
"""Every metric of a synthetic result, beside the two of the run's cost."""

DATA_DIRECTORY: Final = "data"


def group_of(size: int) -> str:
    """The Dataset_Group of the synthetic results at one training size."""
    return f"synthetic-{size}"


def value_key(value: Any) -> bytes:
    """Equal for two documents exactly when they are equal as JSON values, numbers by Number_Value."""
    return sorted_canonical_bytes(canonical_value(value))


@dataclass(frozen=True)
class SyntheticData:
    """What one Held_Out_Schema is evaluated with."""

    schema_id: str
    truth: Any
    """The schema re-emitted in draft 2020-12: what the documents were generated from and are judged by."""
    model: SchemaModel
    training: Mapping[int, tuple[bytes, ...]]
    """By training size, the documents of the collection in canonical JSON."""
    positives: tuple[Any, ...]
    negatives: Negatives
    discarded: int
    """The held-out documents drawn and discarded because a training collection holds them."""


def prepare(
    schema: Any, schema_id: str, seed: int, sizes: Sequence[int], count: int, resources: Mapping[str, Any] | None = None,
    generator: SyntheticGenerator | None = None, validator: Validator | None = None,
) -> SyntheticData | Excluded:  # fmt: skip
    """The evaluation data of a Held_Out_Schema, or why it has none.

    ``schema`` is the schema document, parsed or as its bytes. ``resources`` gives ``bench.synth_attempts`` and the
    ``synth.*`` and ``mutation.*`` Resource_Parameters, the defaults where it is silent.
    """
    settings = {**defaults(), **(resources or {})}
    generator = generator or SyntheticGenerator(resources=settings)
    validator = validator or Validator()
    try:
        model = load_schema(schema)
    except (SchemaLoadError, RecursionError) as error:
        return Excluded(schema_id, NOT_LOADED, str(error))
    if not model.fully_supported:
        return Excluded(schema_id, PARTIAL, ", ".join(f"{keyword} at {pointer or '/'}" for pointer, keyword in sorted(model.unsupported)))
    truth = node_to_document(model.root)
    training: dict[int, tuple[bytes, ...]] = {}
    taken: set[bytes] = set()
    try:
        for size in sizes:
            fixed = GeneratorConfig(size=Distribution("constant", {"value": size}))
            training[size] = generator.collection(model, schema_id, size, fixed, seed).documents
            taken.update(value_key(parse_document(document)[0]) for document in training[size])
    except SchemaExcluded as given_up:
        return Excluded(schema_id, NO_TRAINING, f"{given_up.exclusion.reason}: {given_up.exclusion.detail}")
    positives: list[Any] = []
    drawn, budget = 0, int(settings[BENCH_SYNTH_ATTEMPTS])
    try:
        block = 0
        while len(positives) < count and drawn < budget:
            for document in generator.documents(model, min(HELDOUT_BLOCK, budget - drawn), (seed, schema_id, -block)):
                drawn += 1
                if value_key(document) not in taken:
                    positives.append(document)
                    if len(positives) == count:
                        break
            block += 1
    except SchemaExcluded as given_up:
        return Excluded(schema_id, NO_HELDOUT, f"{given_up.exclusion.reason}: {given_up.exclusion.detail}")
    if len(positives) < count:
        detail = f"{len(positives)} of {count} documents that no training collection holds, in {drawn} generated ({BENCH_SYNTH_ATTEMPTS})"
        return Excluded(schema_id, NO_HELDOUT, detail)
    try:
        rejected = negatives(truth, schema_id, seed, settings, generator, validator)
    except (CompileError, RecursionError) as error:
        return Excluded(schema_id, NO_NEGATIVES, str(error))
    return SyntheticData(schema_id, truth, model, training, tuple(positives), rejected, drawn - len(positives))


def _direction(direction: Direction) -> dict[str, Any]:
    held: dict[str, Any] = {"answer": str(direction.answer)}
    if direction.counterexample is not None:
        held["counterexample"] = {"value": direction.counterexample.value}
    return held


def inclusion(checker: SubschemaChecker, inferred: Any, truth: Any) -> dict[str, Any]:
    """The relation of the inferred schema and the ground truth, as it is stored with a result (31.7, 31.8)."""
    found = checker.relation(inferred, truth)
    if isinstance(found, Relation | Undecided):
        name = str(found.name) if isinstance(found, Relation) else UNDECIDED
        return {"relation": name, "inferred_in_truth": _direction(found.inferred_in_truth), "truth_in_inferred": _direction(found.truth_in_inferred)}
    return {"relation": UNSUPPORTED, "cause": found.cause, "document": found.document, "construct": found.construct, "pointer": found.pointer, "detail": found.detail}


def evaluate(
    data: SyntheticData, returned: Schema, docs_jsonl: Path, resources: Mapping[str, Any] | None = None, validator: Validator | None = None,
    checker: SubschemaChecker | None = None,
) -> Evaluation:  # fmt: skip
    """Every metric of one inferred schema; ``docs_jsonl`` is the training collection it was inferred from."""
    validator = validator or Validator()
    schema = returned.schema
    kept = data.negatives.negatives
    accepted = metrics.verdicts(schema, [negative.document for negative in kept], validator)
    r = metrics.recall(metrics.verdicts(schema, data.positives, validator))
    n = metrics.negative_rejection(accepted)
    found: dict[str, Value] = {RECALL: r, NEGATIVE_REJECTION: n, HARMONIC: metrics.harmonic(r, n)}
    by_operator = metrics.per_operator(kept, accepted)
    found |= {f"rejection.{name}": one.rate for name, one in by_operator.items()}
    calibration: dict[str, Any] | None = None
    try:
        inferred = load_schema(schema)
    except (SchemaLoadError, RecursionError) as error:
        why = Unavailable(f"the schema cannot be loaded: {error}")
        found |= dict.fromkeys((name for name in METRICS if name.startswith(("judgment.", "constraint_"))), why)
    else:
        found |= {f"judgment.{kind}": value for kind, value in metrics.judgment_accuracy(inferred, data.model, resources).items()}
        for kind, score in metrics.constraint_scores(inferred, data.model, resources).items():
            found |= {f"constraint_precision.{kind}": score.precision, f"constraint_recall.{kind}": score.recall}
        calibration = judged(inferred, data.model, returned.explanation, resources)
    found[SCHEMA_SIZE] = float(metrics.schema_size(schema))
    length = metrics.description_length(schema, docs_jsonl, resources)
    found[DESCRIPTION_LENGTH] = length if isinstance(length, Unavailable) else length.bits
    counts = {name: {"produced": one.produced, "rejected": one.rejected} for name, one in by_operator.items()}
    details: dict[str, Any] = {INCLUSION: inclusion(checker or SubschemaChecker(validator=validator), schema, data.truth), OPERATORS: counts}
    if calibration is not None:
        details[CALIBRATION] = calibration
    return Evaluation(found, details)


def judged(inferred: SchemaModel, truth: SchemaModel, explanation: Any, resources: Mapping[str, Any] | None = None) -> dict[str, Any] | None:
    """What is stored for the calibration study of a run that wrote an explanation file: each Constraint of the seven
    kinds as its kind, its Confidence and whether the ground truth has it (35.6). ``None`` without a file that reads."""
    if explanation is None:
        return None
    try:
        records = load_explanation(explanation).records
    except ExplainError:
        return None
    found = metrics.judged_constraints(inferred, truth, {pointer: record.confidence for pointer, record in records.items()}, resources)
    return {"constraints": [list(one) for one in found.constraints], "without_record": found.without_record}


def group_members(split: SchemaSplit, schema_id: str) -> tuple[str, ...]:
    """The schemas of a schema's near-duplicate group, itself included: what the Corpus_Advisor must not use (30.6)."""
    groups = {entry.id: entry.group for entry in split.schemas}
    if schema_id not in groups:
        return (schema_id,)
    return tuple(entry.id for entry in split.schemas if entry.group == groups[schema_id])


def write_documents(path: Path, documents: Sequence[bytes]) -> Path:
    """Write a Document_Collection as the one newline-delimited file every system reads (34.2)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(b"".join(document + b"\n" for document in documents))
    return path


def data_directory(out: Path, dataset: str) -> Path:
    return out / DATA_DIRECTORY / digest([dataset])[:16]


Prepare = Callable[[str], SyntheticData | Excluded]


def evaluated_with(data: SyntheticData, settings: Mapping[str, Any]) -> str:
    """What ``evaluate`` reads of a Held_Out_Schema beside the returned schema and the training file, as a part of the resume key."""
    negatives = [[negative.operator, negative.document] for negative in data.negatives.negatives]
    return evaluation_digest(data.truth, list(data.positives), negatives, dict(settings))


def run_synthetic(benchmark: Benchmark, adapters: Sequence[BaselineAdapter], prepared: Prepare | None = None) -> ResultSet:
    """The synthetic benchmark of the inputs a ``Benchmark`` holds, which passed the leakage check.

    ``prepared`` gives the evaluation data of a Held_Out_Schema by its identifier; by default it is ``prepare`` with
    the settings of the configuration.
    """
    config = benchmark.config
    settings = config.resources
    validator, checker = Validator(), SubschemaChecker()
    generator = SyntheticGenerator(resources=settings)
    missing = {system.name: system for system in probe(adapters)}
    excluded = {entry.id: entry.reason for entry in benchmark.split.synthetic_exclusions}
    timeout = float({**defaults(), **settings}[RUN_TIMEOUT_S])

    def default(schema_id: str) -> SyntheticData | Excluded:
        content = benchmark.corpus.schema_bytes(schema_id)
        return prepare(content, schema_id, config.seed, config.training_sizes, config.heldout_documents, settings, generator, validator)

    results: list[Result] = []
    left_out: list[Excluded] = []
    recorded: dict[str, dict[str, Any]] = {}
    for schema_id in benchmark.split.ids(HELDOUT):
        if schema_id in excluded:
            left_out.append(Excluded(schema_id, NOT_GENERATED, excluded[schema_id]))
            continue
        data = (prepared or default)(schema_id)
        if isinstance(data, Excluded):
            left_out.append(data)
            continue
        members = group_members(benchmark.split, schema_id)
        recorded[schema_id] = {
            "heldout_documents": len(data.positives), "negative_documents": len(data.negatives.negatives), "discarded": data.discarded,
            "unproductive_operators": [one.operator for one in data.negatives.unproductive], "near_duplicate_group": list(members),
            "negatives_by_operator": {name: sum(one.operator == name for one in data.negatives.negatives) for name in OPERATOR_NAMES},
        }  # fmt: skip
        evaluated = evaluated_with(data, settings)
        for size in config.training_sizes:
            combination = Combination(schema_id, group_of(size), config.seed, training_size=size)
            docs = write_documents(data_directory(config.out, schema_id) / f"train-{size}.jsonl", data.training[size])

            def judged(returned: Schema, data: SyntheticData = data, docs: Path = docs) -> Evaluation:
                return evaluate(data, returned, docs, settings, validator, checker)

            for adapter in adapters:
                if adapter.name in missing:
                    absent = UnavailableSystem(adapter.name, adapter.label, missing[adapter.name].reason)
                    results.append(unavailable_result(absent, combination, METRICS, configuration_of(adapter)))
                else:
                    results.append(run_combination(adapter, docs, combination, config.out, timeout, judged, METRICS, members, evaluated))
    return ResultSet(tuple(results), tuple(missing.values()), tuple(left_out), recorded)
