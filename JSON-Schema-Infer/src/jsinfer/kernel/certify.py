"""Certificates: what a run claims about its schema, and the check of that claim (Requirement 38).

``certificate`` writes ``certificate.json``. It names the inputs, the schema
and the Kernel by SHA-256 digest and claims that the schema accepts every
covered document that is not a Flagged_Document, in the sense of the
Kernel's ``Valid``.

``certify`` re-checks a Certificate without any code that inferred the
schema: it uses the Ingestor, the adapter, the Kernel and the Validator as
Format_Oracle, beside the registry of Resource_Parameters and the helpers of
``core.workers``. A static rule keeps it so. A check that fails has one of
these causes, in this order:

    input-digest        the input files or their contents are not the listed ones
    schema-digest       a schema file is not the listed one
    kernel-digest       the installed Kernel is not the one the run used
    document-count      the inputs hold another number of documents
    covers              the covered ranges leave a document out or overlap
    unsupported-schema  a schema is outside the Kernel_Fragment or not Guarded
    rejected-document   the Kernel's checker rejects a covered document
    verdict-difference  the Validator and the Kernel disagree (the cross-check)

Documents are checked only when nothing before that failed. The cross-check
is on request: it asks the Validator, with ``format`` asserted, for its
verdict on every document the Kernel judged, and a difference fails the check
whichever of the two is right. Without it the Validator answers only as
Format_Oracle. What cannot be
checked at all (a Certificate that is no such file, an input path that does
not exist) is a ``ConfigError``.
"""

from __future__ import annotations

import json
import os
import sys
from collections.abc import Mapping, Sequence
from contextlib import nullcontext
from dataclasses import dataclass, replace
from importlib import metadata
from pathlib import Path
from typing import Any, Final

from jsinfer.config import resources
from jsinfer.config.run_config import ConfigError, InputOptions
from jsinfer.core.determinism import canonical_dumps
from jsinfer.core.report import NoDocumentsError
from jsinfer.core.schema_model import join_pointer, node_from_document, walk
from jsinfer.core.workers import StageError, chunks, reserved_stdin, run_chunks, stopwatch
from jsinfer.io.ingest import DOCUMENTS_SOURCE, IngestResult, Ingestor, ParseFailure, parse_document, sha256
from jsinfer.io.load import MAX_SCHEMA_DEPTH
from jsinfer.io.validator import CompileError, Validator
from jsinfer.kernel import adapter
from jsinfer.kernel.stamp import kernel_stamp

FORMAT: Final = 1
CLAIM: Final = (
    "every covered document that is not flagged is accepted by its schema, and by the combined schema when one is listed, "
    "in the sense of the Kernel's Valid"
)
CAUSES: Final = (
    "input-digest", "schema-digest", "kernel-digest", "document-count", "covers", "unsupported-schema", "rejected-document", "verdict-difference",
)  # fmt: skip
FORMAT_ORACLE: Final = "jsonschema-rs"
STAGE: Final = "Certify"
CHUNK: Final = 1_000
CHECK_FRAMES: Final = 20_000
"""The interpreter's recursion limit while the Kernel checks a chunk. The compiled ``Check`` recurses once for each
level of a document and once more for each ``$ref`` it follows, some ten frames a step: a document at the deepest
nesting ingestion accepts, read by a definition that refers to itself, needs more than the interpreter's default."""
"""Documents checked per work unit. Each unit converts and admits the schema once, which for one of 1,756 keywords was
measured at what 100 of its documents take."""


# ---------------------------------------------------------------------------
# Writing
# ---------------------------------------------------------------------------


def opaque_patterns(document: Any) -> list[str]:
    """The pointers of the Patterns of a schema document the Kernel takes, in code-point order.

    The oracle decides each of them: the Kernel has no matcher of its own yet.
    """
    found = []
    for at, node in walk(node_from_document(adapter.from_root(adapter.to_root(document)))):
        found += [f"{at}/pattern"] if "pattern" in node.kw else []
        found += [join_pointer(at, "patternProperties", key) for key in node.kw.get("patternProperties", {})]
    return sorted(found)


def certificate(ingested: IngestResult, options: InputOptions, flagged: Sequence[int], file: str, schema: bytes, document: Any) -> bytes:
    """The bytes of ``certificate.json`` for a run with one schema, given as its file's name and bytes and as the document.

    Raises ``KernelUnsupported`` for a schema the Kernel does not take. The bytes hold no time, runtime or worker count.
    """
    stamp = kernel_stamp()
    return canonical_dumps({
        "format": FORMAT,
        "claim": CLAIM,
        "inputs": [{"path": path, "sha256": digest} for path, digest in zip(ingested.files, ingested.digests, strict=True)],
        "options": {"unwrap_arrays": options.unwrap_arrays},
        "documents": len(ingested.store),
        "flagged": sorted(flagged),
        "schemas": [{"file": file, "sha256": sha256(schema), "covers": [[0, len(ingested.store) - 1]]}],
        "combined": None,
        "kernel": {"version": stamp.version, "source_sha256": stamp.digest, "verified": stamp.verified},
        "format_oracle": {"name": FORMAT_ORACLE, "version": metadata.version(FORMAT_ORACLE)},
        "opaque_patterns": opaque_patterns(document),
    })  # fmt: skip


# ---------------------------------------------------------------------------
# What a check says
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Rejection:
    """A document its schema rejects: one keyword that fails, and where in the document."""

    file: str  # the schema file
    index: int  # the document
    origin: str  # where the document comes from
    keyword: str  # the JSON Pointer of the keyword in the schema
    instance: str  # the JSON Pointer of the value in the document

    def __str__(self) -> str:
        value = self.instance or "the document itself"
        return f"document {self.index} ({self.origin}) is rejected by {self.file} at {self.keyword or 'the root'}, for {value}"


@dataclass(frozen=True)
class Difference:
    """A document on which the Kernel's checker and the Validator give different verdicts for one schema."""

    file: str  # the schema file
    index: int  # the document
    origin: str  # where the document comes from
    kernel: str  # "accept" or "reject"
    validator: str

    def __str__(self) -> str:
        return f"document {self.index} ({self.origin}), {self.file}: the Kernel's verdict is {self.kernel} and the Validator's is {self.validator}"


@dataclass(frozen=True)
class CertifyResult:
    """The outcome of a check, as far as it got."""

    documents: int = 0  # documents checked
    flagged: int = 0  # Flagged_Documents, which the claim leaves out and nothing checks
    schemas: int = 0  # schemas checked, the combined one included
    seconds: float = 0.0  # wall-clock runtime of the whole check
    verified: bool = False  # whether the installed Kernel is the last verified build
    rejected: int = 0  # rejected documents, counted once per schema
    rejections: tuple[Rejection, ...] = ()  # the first of them, at most `certify.max_rejections`
    verdict_differences: int | None = None  # None: the Validator was not asked
    differences: tuple[Difference, ...] = ()  # the first of them, at most `certify.max_rejections`

    @property
    def documents_per_second(self) -> float:
        return self.documents / self.seconds if self.seconds > 0 else 0.0


class CertifyError(Exception):
    """A Certificate that does not check. ``cause`` is the first of ``CAUSES`` that applies; the message names them all."""

    def __init__(self, failures: Sequence[tuple[str, str]], result: CertifyResult) -> None:
        self.failures = tuple(sorted(failures, key=lambda failure: CAUSES.index(failure[0])))
        super().__init__("\n".join(f"{cause}: {message}" for cause, message in self.failures))
        self.cause = self.failures[0][0]
        self.result = result

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.failures, self.result)


# ---------------------------------------------------------------------------
# Reading a Certificate
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class _Listed:
    """A schema file a Certificate lists."""

    file: str
    digest: str
    covers: tuple[tuple[int, int], ...] | None  # None: the combined schema, which covers every document


def _is_count(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _read_certificate(source: os.PathLike[str] | bytes) -> tuple[dict[str, Any], list[_Listed]]:
    """The Certificate and the schema files it lists. ``ConfigError`` when it cannot be read or is no Certificate."""
    name = "the Certificate" if isinstance(source, bytes) else f"the Certificate {os.fspath(source)}"

    def need(condition: bool, what: str) -> None:
        if not condition:
            raise ConfigError(f"{name}: {what}")

    def listed(entry: Any, *, combined: bool) -> _Listed:
        need(isinstance(entry, dict) and isinstance(entry.get("file"), str) and isinstance(entry.get("sha256"), str), "a schema has no file and digest")
        file, ranges = entry["file"], entry.get("covers")
        need(file not in ("", ".", "..") and not any(mark in file for mark in "/\\\0"), f"{file!r} is not the name of a schema file")
        if combined:
            return _Listed(file, entry["sha256"], None)
        need(isinstance(ranges, list) and all(isinstance(r, list) and len(r) == 2 and all(map(_is_count, r)) for r in ranges),  # noqa: PLR2004
             f"the covers of {file} are not a list of index ranges")  # fmt: skip
        return _Listed(file, entry["sha256"], tuple((first, last) for first, last in ranges))

    if not isinstance(source, bytes | os.PathLike):
        raise TypeError(f"a Certificate is given as a path or as bytes, not as {type(source).__name__}")
    try:
        held = json.loads(source if isinstance(source, bytes) else Path(source).read_bytes())
    except OSError as error:
        raise ConfigError(f"{name}: cannot be read ({error.strerror or error})") from None
    except (ValueError, RecursionError) as error:
        raise ConfigError(f"{name}: is not JSON ({error})") from None
    need(isinstance(held, dict) and held.get("format") == FORMAT and not isinstance(held["format"], bool), f"is not a Certificate of format {FORMAT}")
    inputs, options, documents, flagged, schemas, kernel = (
        held.get(member) for member in ("inputs", "options", "documents", "flagged", "schemas", "kernel")
    )  # fmt: skip
    need(isinstance(inputs, list) and all(isinstance(i, dict) and isinstance(i.get("path"), str) and isinstance(i.get("sha256"), str) for i in inputs),
         "its inputs are not a list of paths and digests")  # fmt: skip
    need(isinstance(options, dict) and isinstance(options.get("unwrap_arrays"), bool), "its options have no unwrap_arrays")
    need(_is_count(documents) and documents > 0, "its number of documents is not a positive integer")
    need(isinstance(flagged, list) and all(_is_count(i) and i < documents for i in flagged) and len(set(flagged)) == len(flagged),
         "its flagged documents are not distinct indices of documents")  # fmt: skip
    need(isinstance(schemas, list) and schemas != [], "it lists no schema")
    need(isinstance(kernel, dict) and isinstance(kernel.get("source_sha256"), str), "it has no digest of the Kernel")
    found = [listed(entry, combined=False) for entry in schemas]
    if held.get("combined") is not None:
        found.append(listed(held["combined"], combined=True))
    return held, found


def _covers_problems(schemas: Sequence[_Listed], documents: int) -> list[str]:
    """What is wrong with the covered ranges: together they hold every document index exactly once."""
    ranges = sorted((first, last, schema.file) for schema in schemas if schema.covers is not None for first, last in schema.covers)
    problems = [f"[{first}, {last}] of {file} is not a range of the {documents} documents" for first, last, file in ranges if not first <= last < documents]
    if problems:
        return problems

    def named(first: int, last: int) -> str:
        return f"document {first}" if first == last else f"documents {first} to {last}"

    reached = -1
    for first, last, _ in ranges:
        if first > reached + 1:
            problems.append(f"no schema covers {named(reached + 1, first - 1)}")
        elif first <= reached:
            problems.append(f"{named(first, min(last, reached))} covered twice")
        reached = max(reached, last)
    if reached < documents - 1:
        problems.append(f"no schema covers {named(reached + 1, documents - 1)}")
    return problems


# ---------------------------------------------------------------------------
# Checking
# ---------------------------------------------------------------------------


def _input_problems(listed: Sequence[Mapping[str, str]], files: Sequence[str], digests: Sequence[str]) -> list[str]:
    if len(listed) == 1 and listed[0]["path"] == DOCUMENTS_SOURCE:  # documents given as values: any one file with those bytes
        same = list(digests) == [listed[0]["sha256"]]
        return [] if same else ["the input is not one file holding the documents of the run"]
    if [entry["path"] for entry in listed] != list(files):
        return [f"the input files are {', '.join(files) or 'none'}, and the Certificate lists {', '.join(entry['path'] for entry in listed) or 'none'}"]
    return [f"{entry['path']} has another content" for entry, digest in zip(listed, digests, strict=True) if entry["sha256"] != digest]


# A schema document with a chunk of documents to check, each with its index, how many rejections and differences to
# name, and whether the Validator is asked too.
_Unit = tuple[Any, list[tuple[int, bytes]], int, bool]
VERDICTS: Final = ("reject", "accept")


def _check_unit(unit: _Unit) -> tuple[int, list[tuple[int, str, str]], int, list[tuple[int, str, str]]]:
    """How many documents of a chunk the schema rejects, and the first of them with their pointers; and, when the
    Validator is asked, on how many its verdict is another, and the first of them with the two verdicts."""
    document, documents, limit, cross = unit
    validator = Validator()
    values = [parse_document(raw)[0] for _, raw in documents]
    frames = sys.getrecursionlimit()
    sys.setrecursionlimit(max(frames, CHECK_FRAMES))
    try:
        answers = adapter.check_all(adapter.to_root(document), [adapter.to_json(value) for value in values], adapter.oracles(validator))
    finally:
        sys.setrecursionlimit(frames)
    rejected = [(index, *answer) for (index, _), answer in zip(documents, answers, strict=True) if answer is not None]
    differ: list[tuple[int, str, str]] = []
    if cross:
        compiled = validator.compile(document)
        for (index, _), value, answer in zip(documents, values, answers, strict=True):
            said = validator.is_valid(compiled, value)
            if said != (answer is None):
                differ.append((index, VERDICTS[answer is None], VERDICTS[said]))
    return len(rejected), rejected[:limit], len(differ), differ[:limit]  # type: ignore[return-value]


def _resource(name: str, value: int | None) -> int:
    spec = resources.spec(name)
    if value is None:
        return int(spec.default)
    problem = spec.problem(value)
    if problem is not None:
        raise ConfigError(f"{name}: {problem}")
    return value


def certify(
    certificate: os.PathLike[str] | bytes, inputs: Sequence[str | os.PathLike[str]], out_dir: str | os.PathLike[str], *,
    cross_check: bool = False, workers: int | None = None, max_rejections: int | None = None,
) -> CertifyResult:  # fmt: skip
    """Check a Certificate, given as a path or as its bytes, against the inputs of its run and the files in ``out_dir``.

    ``inputs`` are the input arguments of the run, in the same form and order. For a run on documents given as
    values it is one ``.jsonl`` file that holds the bytes ``io.ingest.documents_to_jsonl`` gives.

    Returns what was checked when the claim holds and raises ``CertifyError`` when anything does not check, with
    what was found until then in ``result``. ``ConfigError`` for a Certificate or an input path that cannot be
    read. ``workers`` defaults to the number of CPU cores and ``max_rejections`` to ``certify.max_rejections``.

    With ``cross_check`` the Validator, ``format`` asserted, is asked about every document the Kernel judged, in the
    same work units. ``verdict_differences`` is then the number of documents on which the two differ, and any
    difference fails the check with the cause ``verdict-difference``, also when the Kernel accepts every document.
    """
    workers, limit = _resource(resources.WORKERS, workers), _resource(resources.MAX_REJECTIONS, max_rejections)
    with stopwatch() as watch, reserved_stdin() if workers > 1 else nullcontext():
        stamp = kernel_stamp()
        held, schemas = _read_certificate(certificate)
        result = CertifyResult(flagged=len(held["flagged"]), verified=stamp.verified)
        failures: list[tuple[str, str]] = []

        ingestor = Ingestor(InputOptions(unwrap_arrays=held["options"]["unwrap_arrays"]), workers, int(resources.spec(resources.CHUNK_SIZE).default))
        read = ingestor.read([inputs] if isinstance(inputs, str | os.PathLike) else inputs)
        files, digests = [source for source, _ in read.contents], [sha256(data) for _, data in read.contents]
        failures += [("input-digest", problem) for problem in _input_problems(held["inputs"], files, digests)]
        if stamp.digest != held["kernel"]["source_sha256"]:
            failures.append(("kernel-digest", f"the installed Kernel has the digest {stamp.digest}, and the run used {held['kernel']['source_sha256']}"))
        documents: list[Any] = []
        for schema in schemas:
            try:
                data = (Path(out_dir) / schema.file).read_bytes()
            except OSError as error:
                failures.append(("schema-digest", f"{schema.file} cannot be read ({error.strerror or error})"))
                continue
            if sha256(data) != schema.digest:
                failures.append(("schema-digest", f"{schema.file} has another content"))
            try:
                documents.append(parse_document(data, MAX_SCHEMA_DEPTH)[0])
                adapter.to_root(documents[-1])
            except ParseFailure as failure:
                failures.append(("unsupported-schema", f"{schema.file} is not JSON: {failure}"))
            except adapter.KernelUnsupported as error:
                failures.append(("unsupported-schema", f"{schema.file}: {error}"))
        failures += [("covers", problem) for problem in _covers_problems(schemas, held["documents"])]
        try:
            ingested = ingestor.ingest_files(read)
            count = len(ingested.store)
        except NoDocumentsError:
            count = 0
        if count != held["documents"]:
            failures.append(("document-count", f"the inputs hold {count} documents, and the Certificate says {held['documents']}"))

        if not failures:
            left_out = dict.fromkeys(held["flagged"], True)
            units: list[_Unit] = []
            names: list[str] = []
            for schema, document in zip(schemas, documents, strict=True):
                covered = schema.covers if schema.covers is not None else ((0, count - 1),)
                indices = [index for first, last in sorted(covered) for index in range(first, last + 1) if index not in left_out]
                for span in chunks(len(indices), CHUNK):
                    units.append((document, [(index, ingested.store.raw(index)) for index in indices[span.start : span.stop]], limit, cross_check))
                    names.append(schema.file)
            try:
                answers = run_chunks(_check_unit, units, workers, STAGE)
            except StageError as error:
                if not isinstance(error.cause, CompileError):
                    raise
                # The oracle has no answer for a Pattern it cannot compile, so the claim has no meaning.
                raise CertifyError([("unsupported-schema", str(error.cause))], replace(result, seconds=watch.seconds)) from error.cause

            def place(index: int) -> str:
                origin = ingested.origins[index]
                places = [origin.source, *([f"line {origin.line}"] if origin.line is not None else []),
                          *([f"element {origin.element}"] if origin.element is not None else [])]  # fmt: skip
                return " ".join(places)

            found: list[Rejection] = []
            differ: list[Difference] = []
            for file, (_, rejected, _, differing) in zip(names, answers, strict=True):
                found += [Rejection(file, index, place(index), keyword, instance) for index, keyword, instance in rejected[: limit - len(found)]]
                differ += [Difference(file, index, place(index), kernel, other) for index, kernel, other in differing[: limit - len(differ)]]
            total = sum(number for number, _, _, _ in answers)
            result = replace(result, documents=count - len(left_out), schemas=len(schemas), rejected=total, rejections=tuple(found))
            failures += [("rejected-document", str(rejection)) for rejection in found]
            if total > len(found):
                failures.append(("rejected-document", f"{total - len(found)} more rejections are not listed"))
            if cross_check:
                differences = sum(number for _, _, number, _ in answers)
                result = replace(result, verdict_differences=differences, differences=tuple(differ))
                failures += [("verdict-difference", str(difference)) for difference in differ]
                if differences > len(differ):
                    failures.append(("verdict-difference", f"{differences - len(differ)} more differences are not listed"))
    result = replace(result, seconds=watch.seconds)
    if failures:
        raise CertifyError(failures, result)
    return result
