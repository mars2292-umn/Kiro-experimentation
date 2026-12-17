"""The corpus loader: the Schema_Corpus from local copies of SchemaStore and JSONSchemaBench (Requirements 30.1, 30.9).

``load_corpus`` reads the sources and writes the corpus manifest (``bench/splits.py``). It downloads nothing. Each
source has to be at the revision the benchmark configuration pins: a file ``REVISION`` at its root names the revision
of an export, and a git checkout is asked for its commit and must have no local change to a file that is read.

SchemaStore, a checkout of its repository::

    src/schemas/json/<name>.json        the schema ``schemastore:<name>``
    src/test/<name>/*                   documents it accepts
    src/negative_test/<name>/*          documents it rejects
    src/api/json/catalog.json           the entries, some with a list of versions

Two schemas are versions of one catalog entry when the entry links to both, as its ``url`` or under ``versions``.

JSONSchemaBench, an export of the dataset: ``<subset>.jsonl`` with one object per line, its schema as text in
``json_schema`` and its name in ``unique_id``. A schema is ``jsonschemabench:<subset>/<name>``; a name a subset
repeats gets ``~2``, ``~3`` and so on, in the order of the lines. The manifest refers to a schema by the path of its
file, so each is written to ``jsonschemabench/<subset>/<name>.json`` beside the manifest. A file that is there already
with the same content is left as it is, and none is removed.

Omissions. A file that cannot be read or is no JSON is left out with the reason, and an omitted schema takes its test
files with it. Many test files of SchemaStore are YAML or TOML; they are no JSON documents and are left out as well.
"""

from __future__ import annotations

import os
import subprocess
from collections.abc import Iterable, Iterator
from pathlib import Path, PurePosixPath
from typing import Any, Final
from urllib.parse import quote, urlsplit

from jsinfer.bench.runner import Checkout
from jsinfer.bench.splits import CorpusManifest, ManifestEntry, Omitted
from jsinfer.core.determinism import code_point_sorted
from jsinfer.io.ingest import ParseFailure, parse_document
from jsinfer.io.load import MAX_SCHEMA_DEPTH

SCHEMASTORE, JSONSCHEMABENCH = "schemastore", "jsonschemabench"
REVISION_FILE: Final = "REVISION"
_SCHEMAS: Final = "src/schemas/json"
_TESTS: Final = (("positives", "test"), ("negatives", "negative_test"))
_CATALOG: Final = "src/api/json/catalog.json"
_HOSTS: Final = ("json.schemastore.org", "www.schemastore.org", "schemastore.org")


class CorpusError(ValueError):
    """A source of the corpus that cannot be used at all: not there, at another revision, or without its catalog."""


def revision_of(root: Path, read: Iterable[str] = ()) -> str:
    """The revision of a local copy. ``read`` are the paths below ``root`` that must be as they were committed."""
    if not root.is_dir():
        raise CorpusError(f"{root}: there is no such directory")
    if (root / REVISION_FILE).is_file():
        return (root / REVISION_FILE).read_text(encoding="utf-8").strip()
    if not (root / ".git").exists():  # without this check git would answer for a repository that contains the directory
        raise CorpusError(f"{root}: is neither a git checkout nor an export with a {REVISION_FILE} file")

    def git(*arguments: str) -> str:
        try:
            done = subprocess.run(["git", "-C", os.fspath(root), *arguments], capture_output=True, text=True, stdin=subprocess.DEVNULL, check=True)
        except (OSError, subprocess.CalledProcessError) as error:
            raise CorpusError(f"{root}: git cannot read the checkout: {getattr(error, 'stderr', None) or error}") from None
        return done.stdout

    changed = git("status", "--porcelain", "--untracked-files=all", "--", *read).splitlines() if read else []
    if changed:
        raise CorpusError(f"{root}: {len(changed)} files differ from the commit, the first being {changed[0][3:]}")
    return git("rev-parse", "HEAD").strip()


def _pinned(source: str, checkout: Checkout, read: Iterable[str] = ()) -> str:
    found = revision_of(checkout.path, read)
    if found != checkout.revision:
        raise CorpusError(f"{source} at {checkout.path} is at the revision {found}, not at {checkout.revision}")
    return found


def _read_json(path: Path) -> tuple[Any, str | None]:
    """The content of a JSON file, or why it has none."""
    try:
        return parse_document(path.read_bytes(), MAX_SCHEMA_DEPTH)[0], None
    except OSError as error:
        return None, f"cannot be read: {error.strerror or error}"
    except ParseFailure as failure:
        return None, f"is not valid JSON: {failure}"


def _files(directory: Path) -> list[str]:
    """Every file below a directory as a relative path with ``/``, in code-point order."""
    found = []
    for at, _, names in os.walk(directory):
        found += [(Path(at) / name).relative_to(directory).as_posix() for name in names]
    return code_point_sorted(found)


def _catalog_versions(root: Path) -> dict[str, list[str]]:
    """For each schema of the checkout the catalog entries it is a version of, by the name of its file."""
    catalog, problem = _read_json(root / _CATALOG)
    if problem is None and not (isinstance(catalog, dict) and isinstance(catalog.get("schemas"), list)):
        problem = "has no list 'schemas'"
    if problem is not None:
        raise CorpusError(f"{root / _CATALOG}: {problem}")
    versions: dict[str, list[str]] = {}
    for entry in catalog["schemas"]:
        if not isinstance(entry, dict) or not isinstance(entry.get("versions"), dict):
            continue
        links = [urlsplit(link) for link in (entry.get("url"), *entry["versions"].values()) if isinstance(link, str)]
        for name in code_point_sorted({PurePosixPath(link.path).name.removesuffix(".json") for link in links if link.hostname in _HOSTS}):
            versions.setdefault(name, []).append(str(entry.get("name")))
    return versions


class _Loader:
    """Collects the entries of a manifest and what is left out."""

    def __init__(self, manifest: Path) -> None:
        self.base = manifest.parent
        self.entries: list[ManifestEntry] = []
        self.omitted: list[Omitted] = []

    def _relative(self, path: Path) -> str:
        return Path(os.path.relpath(path.resolve(), self.base.resolve())).as_posix()

    def schemastore(self, checkout: Checkout) -> None:
        root, snapshot = checkout.path, _pinned(SCHEMASTORE, checkout, ("src/schemas/json", "src/test", "src/negative_test", _CATALOG))
        catalog = _catalog_versions(root)
        tests: dict[str, dict[str, list[str]]] = {}  # schema name -> kind -> paths below `src`
        for kind, directory in _TESTS:
            for name in _files(root / "src" / directory):
                tests.setdefault(name.partition("/")[0], {}).setdefault(kind, []).append(f"{directory}/{name}")
        names = [name.removesuffix(".json") for name in _files(root / _SCHEMAS) if name.endswith(".json")]
        for name in code_point_sorted({*names, *tests}):
            identifier, linked = f"{SCHEMASTORE}:{name}", tests.get(name, {})
            path = root / _SCHEMAS / f"{name}.json"
            problem = _read_json(path)[1] if name in names else "is not there"
            if problem is not None:
                if name in names:
                    self.omitted.append(Omitted(identifier, problem))
                self.omitted += [Omitted(f"{SCHEMASTORE}:{test}", f"its schema {problem}") for kind, _ in _TESTS for test in linked.get(kind, [])]
                continue
            kept = {kind: tuple(self._tests(root / "src", linked.get(kind, []))) for kind, _ in _TESTS}
            self.entries.append(ManifestEntry(identifier, SCHEMASTORE, self._relative(path), snapshot, catalog=tuple(catalog.get(name, ())), **kept))

    def _tests(self, root: Path, files: list[str]) -> Iterator[str]:
        for name in files:
            suffix = PurePosixPath(name).suffix
            problem = _read_json(root / name)[1] if suffix.casefold() == ".json" else f"is a {suffix or 'nameless'} file, not a JSON document"
            if problem is None:
                yield self._relative(root / name)
            else:
                self.omitted.append(Omitted(f"{SCHEMASTORE}:{name}", problem))

    def jsonschemabench(self, checkout: Checkout) -> None:
        snapshot = _pinned(JSONSCHEMABENCH, checkout, (".",))
        for file in _files(checkout.path):
            if "/" not in file and file.endswith(".jsonl"):
                self._subset(file.removesuffix(".jsonl"), checkout.path / file, snapshot)

    def _subset(self, subset: str, path: Path, snapshot: str) -> None:
        try:
            lines = path.read_bytes().split(b"\n")
        except OSError as error:
            self.omitted.append(Omitted(f"{JSONSCHEMABENCH}:{subset}", f"cannot be read: {error.strerror or error}"))
            return
        # Two names that differ by case alone would share a file on some systems, so they count as one name.
        taken: set[str] = set()
        for number, line in enumerate(lines, 1):
            if not line.strip():
                continue
            try:
                row = parse_document(line)[0]
                if not (isinstance(row, dict) and all(isinstance(row.get(key), str) for key in ("unique_id", "json_schema"))):
                    raise ParseFailure("the line is no object with the strings 'unique_id' and 'json_schema'")
            except ParseFailure as failure:
                self.omitted.append(Omitted(f"{JSONSCHEMABENCH}:{subset}/line {number}", f"is not valid JSON: {failure.reason}"))
                continue
            name, again = row["unique_id"], 1
            while name.casefold() in taken:
                again += 1
                name = f"{row['unique_id']}~{again}"
            taken.add(name.casefold())
            identifier, content = f"{JSONSCHEMABENCH}:{subset}/{name}", row["json_schema"].encode("utf-8")
            try:
                parse_document(content, MAX_SCHEMA_DEPTH)
            except ParseFailure as failure:
                self.omitted.append(Omitted(identifier, f"is not valid JSON: {failure}"))
                continue
            written = self.base / JSONSCHEMABENCH / subset / f"{quote(name, safe='')}.json"
            if not written.is_file() or written.read_bytes() != content:
                written.parent.mkdir(parents=True, exist_ok=True)
                written.write_bytes(content)
            self.entries.append(ManifestEntry(identifier, JSONSCHEMABENCH, self._relative(written), snapshot))


def load_corpus(manifest: str | os.PathLike[str], schemastore: Checkout | None, jsonschemabench: Checkout | None) -> CorpusManifest:
    """Read the sources given, write the corpus manifest to ``manifest``, and return it.

    Raises ``CorpusError``, and writes no manifest, when a source is not there, is at another revision, or has no
    readable catalog, and when no source is given.
    """
    target = Path(manifest)
    if schemastore is None and jsonschemabench is None:
        raise CorpusError("no source of the corpus is given: neither SchemaStore nor JSONSchemaBench")
    loader = _Loader(target)
    target.parent.mkdir(parents=True, exist_ok=True)
    if schemastore is not None:
        loader.schemastore(schemastore)
    if jsonschemabench is not None:
        loader.jsonschemabench(jsonschemabench)
    by_id = [tuple(sorted(found, key=lambda one: one.id)) for found in (loader.entries, loader.omitted)]
    corpus = CorpusManifest(by_id[0], target, by_id[1])
    corpus.write(target)
    return corpus
