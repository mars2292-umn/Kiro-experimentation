"""What every benchmark starts from, checked for leakage first (Requirements 30.7, 30.8, 30.11).

``check_leakage`` compares the training manifest of a Model_Bundle with the Schema_Split and the Real_Datasets. The
manifest names schemas under ``schemas``, ``excluded_schemas`` and ``collections``, and Document_Collections under
``unlabeled_collections``. A collection under ``ws_excluded`` was kept out of the training and is no overlap.

``open_benchmark`` reads the files a benchmark configuration names and returns them as a ``Benchmark``. Every
benchmark takes one, and none can be built without passing the check, so no system runs and no result is written
before it.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from jsinfer.bench.real import RealDatasets, load_real_datasets
from jsinfer.bench.runner import BenchConfig
from jsinfer.bench.splits import HELDOUT, CorpusManifest, SchemaSplit, SplitFileError, content_digest
from jsinfer.core.determinism import code_point_sorted
from jsinfer.learn.bundle import ModelBundle, TrainingManifest


class LeakageError(RuntimeError):
    """The Model_Bundle may have been trained on what the benchmark measures, or nothing says what it was trained on."""

    def __init__(
        self, schemas: dict[str, str] | None = None, collections: tuple[str, ...] = (), unresolved: tuple[str, ...] = (), missing: str | None = None
    ) -> None:  # fmt: skip
        self.schemas = schemas or {}  # trained on although held out -> the near-duplicate group
        self.collections = collections  # trained on although the one of a Real_Dataset
        self.unresolved = unresolved  # schemas the corpus does not have
        self.missing = missing  # why there is no training manifest
        lines = [f"the Model_Bundle has no training manifest: {missing}"] if missing else []
        lines += [f"schema {id!r} of the training manifest is in the held-out near-duplicate group {group!r}" for id, group in self.schemas.items()]
        lines += [f"Document_Collection {id!r} of the training manifest is the one of a Real_Dataset" for id in collections]
        lines += [f"schema {id!r} of the training manifest is not in the corpus" for id in unresolved]
        super().__init__("\n".join(lines))

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.schemas, self.collections, self.unresolved, self.missing)


def _training_manifest(bundle: ModelBundle) -> TrainingManifest:
    try:
        return TrainingManifest.from_json(bundle.manifest)
    except (ValueError, TypeError, KeyError, AttributeError) as error:
        raise LeakageError(missing=f"{bundle.directory / 'manifest.json'}: {error}") from None


def check_leakage(split: SchemaSplit, bundle: ModelBundle, real_datasets: RealDatasets) -> None:
    """Raise one ``LeakageError`` with every overlap of the training manifest, if it has any or there is none."""
    manifest = _training_manifest(bundle)
    try:
        trained = {id for ids in manifest.schemas.values() for id in ids}
        trained |= {entry["id"] for entry in manifest.excluded_schemas} | {entry["schema_id"] for entry in manifest.collections}
        schemas = code_point_sorted(trained)
    except (TypeError, KeyError) as error:
        raise LeakageError(missing=f"{bundle.directory / 'manifest.json'}: it does not list its schemas by identifier: {error!r}") from None
    groups = {entry.id: entry.group for entry in split.schemas}
    held_out = {entry.group for entry in split.schemas if entry.split == HELDOUT}
    real = {dataset.id for dataset in real_datasets.datasets}
    overlapping = {id: groups[id] for id in schemas if groups.get(id) in held_out}
    collections = tuple(id for id in manifest.unlabeled_collections if id in real)
    unresolved = tuple(id for id in schemas if id not in groups)
    if overlapping or collections or unresolved:
        raise LeakageError(overlapping, collections, unresolved)


@dataclass(frozen=True)
class Benchmark:
    """The inputs of a benchmark. One that exists has passed the leakage check."""

    config: BenchConfig
    corpus: CorpusManifest
    split: SchemaSplit
    bundle: ModelBundle
    real_datasets: RealDatasets

    def __post_init__(self) -> None:
        check_leakage(self.split, self.bundle, self.real_datasets)


def open_benchmark(config: BenchConfig) -> Benchmark:
    """Read what a benchmark configuration names.

    Raises ``LeakageError``, and ``SplitFileError`` for a Schema_Split that was made from another corpus or other
    Real_Datasets: its held-out split would not hold what the benchmark measures.
    """
    corpus, split = CorpusManifest.load(config.corpus_manifest), SchemaSplit.load(config.schema_split)
    if corpus.ids() != [entry.id for entry in split.schemas]:
        raise SplitFileError(config.schema_split, f"does not assign the schemas of {config.corpus_manifest}; make the Schema_Split again")
    real = load_real_datasets(config.real_datasets, corpus)
    free = [id for id in real.corpus_ids() if split.split_of(id) != HELDOUT]
    if free:
        raise SplitFileError(config.schema_split, f"does not hold out the known schema {free[0]!r} of a Real_Dataset; make the Schema_Split again")
    # A known schema that is no corpus file holds out the corpus schemas similar to it only when the split is made
    # (30.3). One the split was not made with, a Real_Dataset added since or a schema file changed since, may have
    # a copy in the training split, and the Model_Bundle may be trained on it.
    for path in real.outside():
        try:
            content = path.read_bytes()
        except OSError as error:
            raise SplitFileError(path, f"cannot be read: {error.strerror or error}") from None
        if content_digest(content) not in split.outside:
            raise SplitFileError(config.schema_split, f"was not made with the known schema {path} of a Real_Dataset as it is now; make the Schema_Split again")
    beside = config.base / config.model_bundle  # a path is relative to the file; a bundle of the package has a name
    return Benchmark(config, corpus, split, ModelBundle.open(beside if beside.is_dir() else config.model_bundle), real)
