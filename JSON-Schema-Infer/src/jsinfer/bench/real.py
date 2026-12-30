"""The Real_Datasets: documents somebody wrote, with the schema they were written for (Requirements 33.1, 33.2, 33.8).

The manifest file lists definitions::

    {"datasets": [{"id": "orders", "documents": "orders/docs.jsonl", "schema": "orders/schema.json",
                   "negatives": ["orders/bad.jsonl"], "ordering_key": "$.created"}, ...]}

``documents`` and ``negatives`` are one path or a list of paths, of files or directories as the Ingestor takes them.
``schema`` is the path of the known schema; a schema of the corpus is named by ``corpus_schema`` instead, with its
identifier. ``negatives`` and ``ordering_key`` (a Path, or "" for the order of the documents) may be left out. Paths
are relative to the manifest file.

Each SchemaStore schema with a positive test file is a Real_Dataset as well, ``<schema identifier>#tests``. Its
documents are the positive test files, and its Negative_Documents the negative ones.

A definition that cannot be used is excluded with the reason, and the others stay. The identifier of a Real_Dataset is
also the one of its Document_Collection, which the leakage check looks for in a training manifest.

``clean`` reads a Real_Dataset for evaluation (Requirements 33.3 to 33.5, 33.8, 33.9). A document that is not JSON,
a positive document the known schema rejects, and a Negative_Document it accepts are left out, each recorded with
the dataset, the identifier of the document (its file, and its line in a newline-delimited file) and the reason.
The Validator asserts ``format``. A dataset whose known schema the Validator cannot use, or of which fewer than two
positive documents remain, is excluded. When no Negative_Document remains, the Mutation_Operators are applied to
the known schema, and what they give is kept when the known schema as it was written rejects it too. The n
documents are assigned to min(k, n) folds by ``assign_folds``, once, for every system.

``run_real`` runs every system on the documents outside each fold through ``run_combination`` (33.3, 33.7, 33.9,
33.10, 34.2, 35.12). A Real_Dataset gives one result per system: recall over the n documents, each judged by the
schema of the fold that holds it out; the negative rejection rate as the mean over the folds; their harmonic mean;
and the means over the folds of the runtime, the peak memory, the schema size and the description length. When a
fold of a system gives no schema, every metric of the dataset is missing for that system, with the failure kind
of the first such fold. The runs of the folds are kept beside the results.

The Corpus_Advisor is kept from the near-duplicate group of a known schema of the corpus. For a known schema
outside the corpus the Schema_Split does not say which schemas were held out for it, so every held-out schema is
excluded: those are among them (30.3), and no held-out schema is used for a Real_Dataset.
"""

from __future__ import annotations

import math
import os
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import TYPE_CHECKING, Any, Final

from jsinfer.bench import metrics
from jsinfer.bench.baselines.base import TIMEOUT, BaselineAdapter, Schema, UnavailableSystem, probe
from jsinfer.bench.corpus_loader import SCHEMASTORE
from jsinfer.bench.metrics import Unavailable, Value
from jsinfer.bench.runner import (
    COST_METRICS, ERROR, NOT_COMPUTABLE, SCHEMA, Combination, Evaluation, Excluded, MetricValue, Missing, Result, ResultSet, configuration_of,
    evaluation_digest, metric_names, run_combination, unavailable_result,
)  # fmt: skip
from jsinfer.bench.splits import HELDOUT, CorpusManifest, SchemaSplit
from jsinfer.bench.synthetic import DESCRIPTION_LENGTH, HARMONIC, NEGATIVE_REJECTION, RECALL, SCHEMA_SIZE, data_directory, group_members, write_documents
from jsinfer.config.resources import RUN_TIMEOUT_S, defaults
from jsinfer.config.run_config import ConfigError, InputOptions
from jsinfer.core import paths
from jsinfer.core.determinism import canonical_bytes, code_point_sorted, rng
from jsinfer.core.report import NoDocumentsError
from jsinfer.core.schema_model import node_to_document
from jsinfer.io.ingest import Ingestor, ParseError, ParseFailure, parse_document
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.mutations import negatives as mutation_negatives
from jsinfer.learn.synth import SyntheticGenerator

if TYPE_CHECKING:
    from jsinfer.bench.leakage import Benchmark

_KEYS: Final = ("id", "documents", "schema", "corpus_schema", "negatives", "ordering_key")


class RealManifestError(ValueError):
    """A manifest file of which no definition can be read."""


@dataclass(frozen=True)
class RealDataset:
    """One Real_Dataset."""

    id: str  # also of its Document_Collection
    documents: tuple[Path, ...]
    schema: Path
    corpus_id: str | None = None  # of the known schema, when it is in the corpus
    negatives: tuple[Path, ...] = ()
    ordering_key: str | None = None


@dataclass(frozen=True)
class ExcludedDataset:
    """A definition that is not used."""

    id: str
    reason: str


@dataclass(frozen=True)
class RealDatasets:
    """The Real_Datasets, those of the manifest first, and what was excluded."""

    datasets: tuple[RealDataset, ...]
    excluded: tuple[ExcludedDataset, ...]

    def corpus_ids(self) -> list[str]:
        """The corpus schemas that are the known schema of a Real_Dataset, in code-point order."""
        return code_point_sorted({dataset.corpus_id for dataset in self.datasets if dataset.corpus_id is not None})

    def outside(self) -> list[Path]:
        """The files of the known schemas that are not in the corpus, in order."""
        return sorted({dataset.schema for dataset in self.datasets if dataset.corpus_id is None})


class _Unusable(Exception):
    """Why a definition cannot be used."""


def _readable(path: Path) -> Path:
    try:
        if path.is_dir():
            os.listdir(path)
        else:
            with path.open("rb"):
                pass
    except OSError as error:
        raise _Unusable(f"{path} cannot be read: {error.strerror or error}") from None
    return path


def _paths(held: Any, key: str, base: Path) -> tuple[Path, ...]:
    listed = [held] if isinstance(held, str) else held
    if not isinstance(listed, list) or not all(isinstance(one, str) and one for one in listed):
        raise _Unusable(f"{key!r} is {held!r}, not a path or a list of paths")
    return tuple(_readable(base / one) for one in listed)


def _ordering_key(held: Any) -> str:
    try:
        if held != "":
            paths.parse(held)
    except ValueError as error:
        raise _Unusable(f"the ordering key is no Path: {error}") from None
    return held


def _definition(held: dict[str, Any], base: Path, corpus: CorpusManifest, by_file: dict[Path, str]) -> RealDataset:
    unknown = [key for key in held if key not in _KEYS]
    if unknown:
        raise _Unusable(f"has an unknown field {unknown[0]!r}")
    documents = _paths(held.get("documents", []), "documents", base)
    if not documents:
        raise _Unusable("has no Document_Collection")
    named, file = held.get("corpus_schema"), held.get("schema")
    if (named is None) is (file is None):
        raise _Unusable("has no known schema" if named is None else "has both 'schema' and 'corpus_schema'")
    if named is not None:
        entry = corpus.entry(named) if isinstance(named, str) else None
        if entry is None:
            raise _Unusable(f"the corpus has no schema {named!r}")
        schema = _readable(corpus.file(entry.path))
    else:
        if not isinstance(file, str) or not file:
            raise _Unusable(f"'schema' is {file!r}, not a path")
        schema = _readable(base / file)
        if schema.is_dir():
            raise _Unusable(f"{schema} cannot be read: it is a directory")
        named = by_file.get(schema.resolve())
    order = _ordering_key(held["ordering_key"]) if "ordering_key" in held else None
    return RealDataset(held["id"], documents, schema, named, _paths(held.get("negatives", []), "negatives", base), order)


def _listed(manifest: Path) -> list[Any]:
    try:
        held = parse_document(manifest.read_bytes())[0]
    except OSError as error:
        raise RealManifestError(f"{manifest}: cannot be read: {error.strerror or error}") from None
    except ParseFailure as failure:
        raise RealManifestError(f"{manifest}: is not valid JSON: {failure}") from None
    if not isinstance(held, dict) or not isinstance(held.get("datasets"), list):
        raise RealManifestError(f"{manifest}: has no list 'datasets'")
    return held["datasets"]


def load_real_datasets(manifest: str | os.PathLike[str] | None, corpus: CorpusManifest) -> RealDatasets:
    """The Real_Datasets of a manifest file, if one is given, and those of the SchemaStore test files.

    Raises ``RealManifestError`` for a file that cannot be read or holds no list of definitions.
    """
    file = None if manifest is None else Path(manifest)
    by_file = {corpus.file(entry.path).resolve(): entry.id for entry in corpus.schemas}
    datasets: list[RealDataset] = []
    excluded: list[ExcludedDataset] = []
    seen: set[str] = set()
    for number, held in enumerate([] if file is None else _listed(file)):
        identifier = held.get("id") if isinstance(held, dict) else None
        if not isinstance(identifier, str) or not identifier:
            excluded.append(ExcludedDataset(f"datasets[{number}]", "has no identifier"))
            continue
        if identifier in seen:
            excluded.append(ExcludedDataset(identifier, "repeats the identifier of an earlier definition"))
            continue
        seen.add(identifier)
        try:
            datasets.append(_definition(held, file.parent, corpus, by_file))  # type: ignore[union-attr]
        except _Unusable as problem:
            excluded.append(ExcludedDataset(identifier, str(problem)))
    for entry in corpus.schemas:
        if entry.source != SCHEMASTORE or not entry.positives:
            continue
        identifier = f"{entry.id}#tests"
        if identifier in seen:
            excluded.append(ExcludedDataset(identifier, "repeats the identifier of an earlier definition"))
            continue
        positives, negatives = (tuple(corpus.file(path) for path in listed) for listed in (entry.positives, entry.negatives))
        try:
            for path in (corpus.file(entry.path), *positives, *negatives):
                _readable(path)
        except _Unusable as problem:
            excluded.append(ExcludedDataset(identifier, str(problem)))
            continue
        datasets.append(RealDataset(identifier, positives, corpus.file(entry.path), entry.id, negatives))
    return RealDatasets(tuple(datasets), tuple(excluded))


# ---------------------------------------------------------------------------
# Cleaning and folds
# ---------------------------------------------------------------------------

PARSE_FAILURE: Final = "parse failure"
POSITIVE_REJECTED: Final = "positive rejected"
NEGATIVE_ACCEPTED: Final = "negative accepted"
DOCUMENT_REASONS: Final = (PARSE_FAILURE, POSITIVE_REJECTED, NEGATIVE_ACCEPTED)
"""Why a document is left out of a Real_Dataset (33.5)."""

SCHEMA_UNUSABLE: Final = "the Validator cannot use the known schema"
TOO_FEW: Final = "fewer than 2 positive documents remain"
UNREADABLE: Final = "the documents cannot be read"

SUPPLIED, GENERATED, NO_NEGATIVES = "supplied", "generated", "none"
FOLDS_PURPOSE: Final = "real.folds"
REAL_GROUP: Final = "real"
SIZE_GROUPS: Final = ((2, "2"), (5, "3 to 5"), (10, "6 to 10"), (30, "11 to 30"))
LARGEST_GROUP: Final = "more than 30"
REAL_METRICS: Final = (RECALL, NEGATIVE_REJECTION, HARMONIC, SCHEMA_SIZE, DESCRIPTION_LENGTH)
HELD_OUT_VERDICTS, NEGATIVE_VERDICTS = "held_out_accepted", "negatives_accepted"


def size_group(n: int) -> str:
    """The size group of a Real_Dataset with ``n`` positive documents (33.10)."""
    return next((name for most, name in SIZE_GROUPS if n <= most), LARGEST_GROUP)


def assign_folds(n: int, k: int, seed: int, dataset_id: str) -> tuple[tuple[int, ...], ...]:
    """The folds of ``n`` documents: min(k, n) parts of a seeded permutation whose sizes differ by at most one.

    Each fold holds the positions of its documents in ascending order. The assignment depends on the seed, the
    dataset and ``n`` and ``k`` only, so it is the same for every system (33.3).
    """
    if n < 1 or k < 1:
        raise ValueError(f"{n} documents in {k} folds")
    count = min(k, n)
    order = [int(position) for position in rng(seed, FOLDS_PURPOSE, dataset_id).permutation(n)]
    small, larger = divmod(n, count)
    folds, start = [], 0
    for fold in range(count):
        size = small + (fold < larger)
        folds.append(tuple(sorted(order[start : start + size])))
        start += size
    return tuple(folds)


@dataclass(frozen=True)
class CleanDataset:
    """A Real_Dataset as it is evaluated."""

    id: str
    schema: Any
    """The known schema, as it was written."""
    corpus_id: str | None
    positives: tuple[Any, ...]
    """The n documents that remain, in the order they were read."""
    ids: tuple[str, ...]
    """The identifier of each."""
    negatives: tuple[Any, ...]
    negatives_source: str
    """``supplied``, ``generated``, or ``none``."""
    no_negatives: str
    """Why there are no Negative_Documents, when there are none."""
    folds: tuple[tuple[int, ...], ...]


@dataclass(frozen=True)
class Cleaning:
    """What cleaning a Real_Dataset gives: the dataset or why it is excluded, and the documents left out."""

    dataset: CleanDataset | None
    excluded: Excluded | None
    removed: tuple[Excluded, ...]


def _document_id(source: str, line: int | None, beside: Path) -> str:
    """The file of a document, relative to the directory of the known schema so that it names the same on every machine."""
    file = os.path.relpath(source, beside).replace(os.sep, "/") if os.path.isabs(source) else source
    return file if line is None else f"{file}:{line}"


def _read(files: Sequence[Path], beside: Path) -> tuple[list[tuple[str, Any]], list[tuple[str, str]]]:
    """The documents of some files with their identifiers, and what could not be parsed with the reason."""
    if not files:
        return [], []
    try:
        read = Ingestor(InputOptions()).ingest(list(files))
    except NoDocumentsError as error:
        errors: list[ParseError] = list(getattr(error, "errors", []))
        return [], [(_document_id(one.path, one.line, beside), one.description) for one in errors]
    found = [(_document_id(origin.source, origin.line, beside), read.store[index]) for index, origin in enumerate(read.origins)]
    return found, [(_document_id(one.path, one.line, beside), one.description) for one in read.errors]


def _generated(schema: Any, dataset_id: str, seed: int, settings: Mapping[str, Any], generator: SyntheticGenerator | None, validator: Validator) -> tuple[list[Any], str]:
    """Negative_Documents made from the known schema (33.4), or why there are none (33.9)."""
    try:
        truth = node_to_document(load_schema(schema).root)
        made = mutation_negatives(truth, dataset_id, seed, settings, generator, validator)
    except (SchemaLoadError, CompileError, RecursionError) as error:
        return [], f"no Negative_Document can be generated from the known schema: {error}"
    candidates = [negative.document for negative in made.negatives]
    # Only what the known schema as it was written rejects is a Negative_Document of the dataset.
    kept = [document for document, accepted in zip(candidates, metrics.verdicts(schema, candidates, validator), strict=True) if not accepted]
    return kept, "" if kept else "the Mutation_Operators give no Negative_Document for the known schema"


def clean(
    dataset: RealDataset, seed: int, k: int, resources: Mapping[str, Any] | None = None, validator: Validator | None = None,
    generator: SyntheticGenerator | None = None,
) -> Cleaning:  # fmt: skip
    """Read a Real_Dataset, leave out what criterion 5 names, and assign the folds; see the module's text."""
    validator = validator or Validator()
    settings = {**defaults(), **(resources or {})}

    def out(reason: str, detail: str, removed: Sequence[Excluded] = ()) -> Cleaning:
        return Cleaning(None, Excluded(dataset.id, reason, detail), tuple(removed))

    try:
        schema = parse_document(dataset.schema.read_bytes())[0]
        validator.compile(schema)
    except OSError as error:
        return out(SCHEMA_UNUSABLE, f"{dataset.schema}: cannot be read: {error.strerror or error}")
    except ParseFailure as failure:
        return out(SCHEMA_UNUSABLE, f"{dataset.schema}: is not valid JSON: {failure}")
    except CompileError as error:
        return out(SCHEMA_UNUSABLE, str(error.failure))
    try:
        beside = dataset.schema.parent
        (positives, bad_positives), (supplied, bad_negatives) = _read(dataset.documents, beside), _read(dataset.negatives, beside)
    except ConfigError as error:
        return out(UNREADABLE, str(error))
    removed = [Excluded(dataset.id, PARSE_FAILURE, description, identifier) for identifier, description in (*bad_positives, *bad_negatives)]
    kept: list[tuple[str, Any]] = []
    for (identifier, document), accepted in zip(positives, metrics.verdicts(schema, [document for _, document in positives], validator), strict=True):
        if accepted:
            kept.append((identifier, document))
        else:
            removed.append(Excluded(dataset.id, POSITIVE_REJECTED, "", identifier))
    rejected: list[Any] = []
    for (identifier, document), accepted in zip(supplied, metrics.verdicts(schema, [document for _, document in supplied], validator), strict=True):
        if accepted:
            removed.append(Excluded(dataset.id, NEGATIVE_ACCEPTED, "", identifier))
        else:
            rejected.append(document)
    if len(kept) < 2:  # noqa: PLR2004
        return out(TOO_FEW, f"{len(kept)} remain", removed)
    source, why = SUPPLIED, ""
    if not rejected:
        rejected, why = _generated(schema, dataset.id, seed, settings, generator, validator)
        source = GENERATED if rejected else NO_NEGATIVES
    cleaned = CleanDataset(
        dataset.id, schema, dataset.corpus_id, tuple(document for _, document in kept), tuple(identifier for identifier, _ in kept),
        tuple(rejected), source, why, assign_folds(len(kept), k, seed, dataset.id),
    )  # fmt: skip
    return Cleaning(cleaned, None, tuple(removed))


# ---------------------------------------------------------------------------
# The benchmark
# ---------------------------------------------------------------------------


def evaluate_fold(
    dataset: CleanDataset, fold: int, returned: Schema, docs_jsonl: Path, resources: Mapping[str, Any] | None = None, validator: Validator | None = None
) -> Evaluation:
    """The metrics of the schema of one fold, and its verdicts for the fold's documents and the Negative_Documents."""
    schema = returned.schema
    held_out = metrics.verdicts(schema, [dataset.positives[position] for position in dataset.folds[fold]], validator)
    rejected = metrics.verdicts(schema, dataset.negatives, validator)
    r = metrics.recall(held_out)
    n: Value = metrics.negative_rejection(rejected) if dataset.negatives else Unavailable(metrics.NO_NEGATIVES)
    length = metrics.description_length(schema, docs_jsonl, resources)
    found: dict[str, Value] = {
        RECALL: r, NEGATIVE_REJECTION: n, HARMONIC: n if isinstance(n, Unavailable) else metrics.harmonic(r, n),
        SCHEMA_SIZE: float(metrics.schema_size(schema)), DESCRIPTION_LENGTH: length if isinstance(length, Unavailable) else length.bits,
    }  # fmt: skip
    return Evaluation(found, {HELD_OUT_VERDICTS: held_out, NEGATIVE_VERDICTS: rejected})


def _mean(runs: Sequence[Result], name: str) -> MetricValue:
    """The mean of a metric over the folds; missing when a fold has no value, so that no mean is over fewer folds."""
    values = [run.metrics[name] for run in runs]
    for value in values:
        if isinstance(value, Missing):
            return value
        if value is None:
            return None
    return math.fsum(values) / len(values)  # type: ignore[arg-type]


def dataset_result(dataset: CleanDataset, runs: Sequence[Result], seed: int) -> Result:
    """The one result of a system on a Real_Dataset, from its runs on the folds in order (33.7, 33.9, 35.12)."""
    first = runs[0]
    combination = Combination(dataset.id, REAL_GROUP, seed)
    names = metric_names(REAL_METRICS)
    details: dict[str, Any] = {"folds": [run.key for run in runs], "fold_outcomes": [run.outcome for run in runs]}
    failed = next((run for run in runs if run.outcome != SCHEMA), None)
    if failed is not None:
        reason = Missing(TIMEOUT, TIMEOUT) if failed.outcome == TIMEOUT else Missing(ERROR, failed.outcome)
        detail = f"fold {failed.combination.fold}: {failed.detail}"
        return Result(first.system, first.label, combination, first.configuration, failed.outcome, dict.fromkeys(names, reason), detail, first.info, details=details)
    accepted = [False] * len(dataset.positives)
    for run, fold in zip(runs, dataset.folds, strict=True):
        for position, verdict in zip(fold, run.details[HELD_OUT_VERDICTS], strict=True):
            accepted[position] = verdict
    three = metrics.real_metrics(accepted, [run.details[NEGATIVE_VERDICTS] for run in runs])
    found: dict[str, MetricValue] = {}
    for name, value in ((RECALL, three.recall), (NEGATIVE_REJECTION, three.negative_rejection), (HARMONIC, three.harmonic)):
        found[name] = Missing(NOT_COMPUTABLE, value.reason) if isinstance(value, Unavailable) else value
    found |= {name: _mean(runs, name) for name in (SCHEMA_SIZE, DESCRIPTION_LENGTH, *COST_METRICS)}
    cost: dict[str, float | None] = {}
    for name in COST_METRICS:
        mean = found[name]
        cost[name] = mean if isinstance(mean, float) else None
    return Result(
        first.system, first.label, combination, first.configuration, SCHEMA, {name: found[name] for name in names}, info=first.info,
        seconds=cost[COST_METRICS[0]], peak_rss_mb=cost[COST_METRICS[1]], details=details,
    )  # fmt: skip


def exclude_ids(dataset: CleanDataset, split: SchemaSplit) -> tuple[str, ...]:
    """The corpus schemas the Corpus_Advisor must not use for a Real_Dataset (30.6); see the module's text."""
    return group_members(split, dataset.corpus_id) if dataset.corpus_id is not None else tuple(split.ids(HELDOUT))


def run_real(benchmark: Benchmark, adapters: Sequence[BaselineAdapter]) -> ResultSet:
    """The real-data benchmark of the inputs a ``Benchmark`` holds, which passed the leakage check."""
    config = benchmark.config
    settings = config.resources
    validator = Validator()
    generator = SyntheticGenerator(resources=settings)
    missing = {system.name: system for system in probe(adapters)}
    timeout = float({**defaults(), **settings}[RUN_TIMEOUT_S])
    results: list[Result] = []
    runs: list[Result] = []
    left_out = [Excluded(one.id, one.reason) for one in benchmark.real_datasets.excluded]
    recorded: dict[str, dict[str, Any]] = {}
    for given in benchmark.real_datasets.datasets:
        cleaning = clean(given, config.seed, config.folds, settings, validator, generator)
        left_out += cleaning.removed
        if cleaning.dataset is None:
            left_out.append(cleaning.excluded)  # type: ignore[arg-type]
            continue
        dataset = cleaning.dataset
        recorded[dataset.id] = {
            "n": len(dataset.positives), "folds": len(dataset.folds), "excluded_documents": len(cleaning.removed), "negatives": dataset.negatives_source,
            "negative_documents": len(dataset.negatives), "no_negatives": dataset.no_negatives, "size_group": size_group(len(dataset.positives)),
        }  # fmt: skip
        members = exclude_ids(dataset, benchmark.split)
        judged_by = evaluation_digest(dataset.schema, list(dataset.negatives), dict(settings))
        files = []
        for fold, held_out in enumerate(dataset.folds):
            outside = [canonical_bytes(document) for position, document in enumerate(dataset.positives) if position not in held_out]
            files.append(write_documents(data_directory(config.out, dataset.id) / f"fold-{fold}.jsonl", outside))
        for adapter in adapters:
            if adapter.name in missing:
                absent = UnavailableSystem(adapter.name, adapter.label, missing[adapter.name].reason)
                results.append(unavailable_result(absent, Combination(dataset.id, REAL_GROUP, config.seed), REAL_METRICS, configuration_of(adapter)))
                continue
            of_folds = []
            for fold, docs in enumerate(files):

                def judged(returned: Schema, dataset: CleanDataset = dataset, fold: int = fold, docs: Path = docs) -> Evaluation:
                    return evaluate_fold(dataset, fold, returned, docs, settings, validator)

                combination = Combination(dataset.id, REAL_GROUP, config.seed, fold=fold)
                evaluated = evaluation_digest(judged_by, [dataset.positives[position] for position in dataset.folds[fold]])
                of_folds.append(run_combination(adapter, docs, combination, config.out, timeout, judged, REAL_METRICS, members, evaluated))
            runs += of_folds
            results.append(dataset_result(dataset, of_folds, config.seed))
    return ResultSet(tuple(results), tuple(missing.values()), tuple(left_out), recorded, tuple(runs))
