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
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Final

from jsinfer.bench.corpus_loader import SCHEMASTORE
from jsinfer.bench.splits import CorpusManifest
from jsinfer.core import paths
from jsinfer.core.determinism import code_point_sorted
from jsinfer.io.ingest import ParseFailure, parse_document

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
