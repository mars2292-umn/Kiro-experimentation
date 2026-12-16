"""The corpus manifest and the Schema_Split: which schemas there are, and which split each belongs to.

Both are JSON files.

    manifest   {"schemas": [{"id", "source", "path"}, ...]}
    split      {"id", "seed", "schemas": [{"id", "group", "split"}, ...]}

``path`` is relative to the manifest file. ``group`` is the near-duplicate
group, ``split`` is ``train``, ``val`` or ``heldout``. Schemas are listed, not
keyed by identifier, so that an identifier given twice is seen and refused.

Reading is strict: a field the models below do not declare, a missing one, or
one of the wrong type raises ``SplitFileError`` with the file and the problem.
A field with a default may be absent from a file, so fields can be added to
these models without making the files written before invalid.
"""

from __future__ import annotations

import dataclasses
import json
import os
import tempfile
from collections.abc import Iterable
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path, PurePosixPath
from typing import Any, Final, TypeVar

from jsinfer.core.determinism import canonical_dumps, code_point_sorted

TRAIN, VAL, HELDOUT = "train", "val", "heldout"
SPLITS: Final = (TRAIN, VAL, HELDOUT)
SOURCES: Final = ("schemastore", "jsonschemabench", "fixture")

# The field types of the models, by their annotation.
_TYPES: Final = {"str": str, "int": int}

T = TypeVar("T")


class SplitFileError(ValueError):
    """A corpus manifest or a Schema_Split file that cannot be used: the file and the problem."""

    def __init__(self, path: str | os.PathLike[str], problem: str) -> None:
        super().__init__(f"{os.fspath(path)}: {problem}")
        self.path = Path(path)
        self.problem = problem


def _read_object(path: Path) -> Any:
    try:
        return json.loads(path.read_bytes())
    except OSError as error:
        raise SplitFileError(path, f"cannot be read: {error.strerror or error}") from None
    except (ValueError, RecursionError) as error:
        raise SplitFileError(path, f"is not valid JSON: {error}") from None


def _build(cls: type[T], held: Any, path: Path, where: str, **given: Any) -> T:
    """An instance of a model from a JSON object; ``given`` holds the fields read by the caller."""
    if not isinstance(held, dict):
        raise SplitFileError(path, f"{where} is not an object")
    fields = {f.name: f for f in dataclasses.fields(cls) if f.init and f.name != "path_of_file"}  # type: ignore[arg-type]
    unknown = [name for name in held if name not in fields]
    if unknown:
        raise SplitFileError(path, f"{where} has an unknown field {unknown[0]!r}")
    values = dict(given)
    for name, declared in fields.items():
        if name in given:
            continue
        if name not in held:
            if declared.default is dataclasses.MISSING and declared.default_factory is dataclasses.MISSING:
                raise SplitFileError(path, f"{where} lacks the field {name!r}")
            continue
        wanted = _TYPES.get(str(declared.type))
        if wanted is not None and type(held[name]) is not wanted:
            raise SplitFileError(path, f"{where}: {name!r} is {held[name]!r}, not {'a string' if wanted is str else 'an integer'}")
        values[name] = held[name]
    return cls(**values)


def _build_entries(cls: type[T], held: Any, path: Path) -> tuple[T, ...]:
    """The models of the list under ``schemas``, in order of their identifiers."""
    listed = held.get("schemas") if isinstance(held, dict) else None
    if not isinstance(listed, list):
        raise SplitFileError(path, "has no list 'schemas'")
    entries = [_build(cls, entry, path, f"schemas[{i}]") for i, entry in enumerate(listed)]
    seen: set[str] = set()
    for entry in entries:
        identifier = entry.id  # type: ignore[attr-defined]
        if identifier in seen:
            raise SplitFileError(path, f"lists the schema {identifier!r} twice")
        seen.add(identifier)
    return tuple(sorted(entries, key=lambda entry: entry.id))  # type: ignore[attr-defined]


def _one_of(value: str, allowed: Iterable[str], entry: str, what: str, path: Path) -> None:
    if value not in allowed:
        raise SplitFileError(path, f"schema {entry!r}: {value!r} is no {what}; it is one of {', '.join(allowed)}")


def _document(model: Any) -> dict[str, Any]:
    """The JSON object of a model. A field that has its default is left out."""
    held: dict[str, Any] = {}
    for declared in dataclasses.fields(model):
        value = getattr(model, declared.name)
        if declared.name == "path_of_file" or (declared.default is not dataclasses.MISSING and value == declared.default):
            continue
        held[declared.name] = [_document(entry) for entry in value] if declared.name == "schemas" else value
    return held


def _write(path: str | os.PathLike[str], model: Any) -> None:
    """Write the canonical JSON of a model into a temporary directory beside ``path``, then rename it."""
    target = Path(path)
    with tempfile.TemporaryDirectory(prefix=".jsinfer-", dir=target.parent) as held:
        written = Path(held) / target.name
        written.write_bytes(canonical_dumps(_document(model)))
        os.replace(written, target)


@dataclass(frozen=True)
class ManifestEntry:
    """One schema of the corpus."""

    id: str
    source: str
    path: str  # of the schema file, relative to the manifest file, with `/`


@dataclass(frozen=True)
class CorpusManifest:
    """The schemas of a corpus, in order of their identifiers."""

    schemas: tuple[ManifestEntry, ...]
    path_of_file: Path = field(compare=False)  # the manifest file; not a field of the file

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> CorpusManifest:
        file = Path(path)
        held = _read_object(file)
        entries = _build_entries(ManifestEntry, held, file)
        for entry in entries:
            _one_of(entry.source, SOURCES, entry.id, "source", file)
            if PurePosixPath(entry.path).is_absolute():
                raise SplitFileError(file, f"schema {entry.id!r}: the path {entry.path!r} is not relative to the manifest")
        return _build(cls, held, file, "the manifest", schemas=entries, path_of_file=file)

    def write(self, path: str | os.PathLike[str]) -> None:
        _write(path, self)

    @cached_property
    def _by_id(self) -> dict[str, ManifestEntry]:
        return {entry.id: entry for entry in self.schemas}

    def ids(self) -> list[str]:
        """The identifiers, in code-point order."""
        return code_point_sorted(self._by_id)

    def schema_bytes(self, id: str) -> bytes:
        """The content of a schema's file. Raises ``SplitFileError`` for an unknown identifier or an unreadable file."""
        if id not in self._by_id:
            raise SplitFileError(self.path_of_file, f"lists no schema {id!r}")
        try:
            return (self.path_of_file.parent / self._by_id[id].path).read_bytes()
        except OSError as error:
            raise SplitFileError(self.path_of_file, f"schema {id!r}: {self._by_id[id].path} cannot be read: {error.strerror or error}") from None


@dataclass(frozen=True)
class SplitEntry:
    """The place of one schema in a Schema_Split."""

    id: str
    group: str
    split: str


@dataclass(frozen=True)
class SchemaSplit:
    """An assignment of the corpus schemas to the three splits, in order of their identifiers."""

    id: str
    seed: int
    schemas: tuple[SplitEntry, ...]

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> SchemaSplit:
        file = Path(path)
        held = _read_object(file)
        entries = _build_entries(SplitEntry, held, file)
        for entry in entries:
            _one_of(entry.split, SPLITS, entry.id, "split", file)
        return _build(cls, held, file, "the split", schemas=entries)

    def write(self, path: str | os.PathLike[str]) -> None:
        _write(path, self)

    @cached_property
    def _by_id(self) -> dict[str, SplitEntry]:
        return {entry.id: entry for entry in self.schemas}

    def split_of(self, id: str) -> str | None:
        """The split of a schema, or None for one the Schema_Split does not list."""
        entry = self._by_id.get(id)
        return None if entry is None else entry.split

    def ids(self, split: str) -> list[str]:
        """The identifiers of one split, in code-point order."""
        if split not in SPLITS:
            raise ValueError(f"{split!r} is no split; it is one of {', '.join(SPLITS)}")
        return code_point_sorted(entry.id for entry in self.schemas if entry.split == split)
