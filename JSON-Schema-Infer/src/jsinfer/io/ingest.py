"""The Ingestor: from supplied paths, or Python values, to a Document_Collection with indices.

Parsing (``parse_document``)
    A document is UTF-8 with at most one leading byte order mark, and any
    JSON type at the top. orjson parses it. The standard library's parser
    runs when orjson refuses the document, or returns a number that may be an
    integer it could not hold exactly; its result keeps every integer exactly
    (Requirement 1.6). What both refuse is a parse failure: everything RFC
    8259 forbids (1.11). Four things are parse failures although the text is
    well-formed, because no later stage can carry them: a number that
    overflows a double, a string with an unpaired surrogate, an integer
    longer than the interpreter converts, and nesting deeper than
    ``MAX_NESTING_DEPTH``. A key repeated in one object keeps its last value,
    which is what both parsers return.

Enumeration
    Supplied paths are taken in argument order. A directory is walked to any
    depth without following symbolic links; its files with a supported
    extension are taken in code-point order of their paths relative to it. A
    supplied path that does not exist, cannot be read, or is a file with
    another extension is refused with every other such path in one
    ``ConfigError``, before anything is read (1.10).

Indices
    Successfully parsed documents are numbered from 0: files in enumeration
    order, lines by line number, unwrapped array elements by position. A
    document that fails to parse, or a file under a directory that cannot be
    read, is skipped and recorded, and takes no index (1.5, 1.7). The indices
    do not depend on the worker count.

The DocumentStore holds the canonical bytes of every document in one buffer,
which worker processes can map from a file instead of copying.
"""

from __future__ import annotations

import hashlib
import json
import mmap
import os
import re
from collections.abc import Iterable, Iterator, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Final, Literal

import numpy as np
import orjson

from jsinfer.config.run_config import ConfigError, InputOptions, Problem
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.report import InferenceReport, NoDocumentsError, ReportBuilder
from jsinfer.core.workers import chunks, run_chunks

STAGE: Final = "Ingestor"
MAX_NESTING_DEPTH: Final = 120
"""The deepest nesting a document may have. jsonschema-rs compiles no schema whose JSON is nested deeper than 255
levels, and the schema of nested objects takes two levels for each level of the documents, so 127 is the most it can
check. The compiled Kernel and the recursive stages recurse once or a few times per level, which stays well inside
Python's default recursion limit."""
EXTENSIONS: Final = (".json", ".jsonl", ".ndjson")
LINE_EXTENSIONS: Final = (".jsonl", ".ndjson")
DOCUMENTS_SOURCE: Final = "<documents>"
NO_DOCUMENTS: Final = "no valid documents were found"
NONE_SUPPLIED: Final = "no documents were supplied"  # an iterable of values that yields none

_BOM: Final = b"\xef\xbb\xbf"
_TWO_63: Final = 2.0**63
# A number orjson may have read as a float although it is an integer, or as an infinity: 19 digits in a row, or an
# exponent. A match only means the parsed value is looked at; a match inside a string costs that look and no more.
_MAYBE_INEXACT: Final = re.compile(rb"[0-9]{19}|[0-9][eE]")
# Tokens of a JSON text that the fallback parser's hooks are called for, with strings matched first so that
# nothing inside a string is taken for one.
_TOKEN: Final = re.compile(r'"(?:[^"\\]|\\.)*"|-?Infinity|NaN|-?[0-9][0-9.eE+-]*')
_LONE_SURROGATE: Final = re.compile(
    r"\\u[dD][89abAB][0-9a-fA-F]{2}(?!\\u[dD][c-fC-F][0-9a-fA-F]{2})|(?<!\\u[dD][89abAB][0-9a-fA-F]{2})\\u[dD][c-fC-F][0-9a-fA-F]{2}"
)


class ParseFailure(Exception):
    """A document that is not accepted JSON: why, and the 1-based line and column of the document where it was found."""

    def __init__(self, reason: str, line: int = 1, column: int = 1) -> None:
        super().__init__(f"{reason} (line {line}, column {column})")
        self.reason = reason
        self.line = line
        self.column = column

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.reason, self.line, self.column)


# ---------------------------------------------------------------------------
# Parsing
# ---------------------------------------------------------------------------


def _position(text: str, offset: int) -> tuple[int, int]:
    return text.count("\n", 0, offset) + 1, offset - (text.rfind("\n", 0, offset) + 1) + 1


def _locate(text: str, wanted: Any) -> tuple[int, int]:
    """The line and column of the first token outside a string that ``wanted`` accepts, or of the start."""
    for match in _TOKEN.finditer(text):
        token = match.group()
        if not token.startswith('"') and wanted(token):
            return _position(text, match.start())
    return 1, 1


def _overflows(token: str) -> bool:
    try:
        return float(token) in (float("inf"), float("-inf"))
    except ValueError:
        return False


class _Refused(ValueError):
    """Raised by a hook of the fallback parser for a token it does not accept."""


def _reject_constant(name: str) -> Any:
    raise _Refused("constant")


def _finite_float(token: str) -> float:
    value = float(token)
    if value in (float("inf"), float("-inf")):
        raise _Refused("overflow")
    return value


def _inspect(value: Any) -> tuple[bool, int, bool]:
    """One pass over a parsed value, without recursion: whether it holds a float that is infinite or is integral
    with magnitude at least 2^63, how deeply it is nested, and whether a string holds an unpaired surrogate."""
    inexact, deepest, surrogate = False, 0, False
    stack: list[tuple[Any, int]] = [(value, 0)]
    while stack:
        item, depth = stack.pop()
        kind = type(item)
        if kind is float:
            if abs(item) >= _TWO_63:  # an infinity, or a float of magnitude 2^63 or more, which is always integral
                inexact = True
        elif kind is str:
            if not item.isascii() and not surrogate:
                try:
                    item.encode("utf-8")
                except UnicodeEncodeError:
                    surrogate = True
        elif kind is list:
            deepest = max(deepest, depth + 1)
            stack.extend((member, depth + 1) for member in item)
        elif kind is dict:
            deepest = max(deepest, depth + 1)
            for key, member in item.items():
                stack.append((key, depth + 1))
                stack.append((member, depth + 1))
    return inexact, deepest, surrogate


def _syntax_failure(text: str, error: json.JSONDecodeError) -> ParseFailure:
    """The failure of a syntax error, worded and placed the same way under every interpreter version.

    The standard parser names a trailing comma, at the comma, from Python
    3.13 on; before that it reports the closing bracket after it as a missing
    value or property name. A recorded parse error must not depend on the
    interpreter, so the older report is turned into the newer one.
    """
    closing = text[error.pos : error.pos + 1]
    before = text[: error.pos].rstrip(" \t\n\r")
    if closing in ("]", "}") and before.endswith(",") and error.msg.startswith("Expecting"):
        kind = "array" if closing == "]" else "object"
        return ParseFailure(f"Illegal trailing comma before end of {kind}", *_position(text, len(before) - 1))
    return ParseFailure(error.msg, error.lineno, error.colno)


def _parse_with_stdlib(data: bytes, max_depth: int) -> Any:
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as error:
        line = data.count(b"\n", 0, error.start) + 1
        raise ParseFailure("invalid UTF-8", line, error.start - (data.rfind(b"\n", 0, error.start) + 1) + 1) from None
    try:
        value = json.loads(text, parse_constant=_reject_constant, parse_float=_finite_float)
    except json.JSONDecodeError as error:
        raise _syntax_failure(text, error) from None
    except _Refused as error:
        if str(error) == "constant":
            raise ParseFailure("NaN and Infinity are not JSON", *_locate(text, lambda t: t in ("NaN", "Infinity", "-Infinity"))) from None
        raise ParseFailure("a number overflows an IEEE double", *_locate(text, _overflows)) from None
    except RecursionError:
        raise ParseFailure(f"nesting deeper than {max_depth} levels") from None
    except ValueError:  # int() refuses a digit string past the interpreter's conversion limit
        numbers = [match for match in _TOKEN.finditer(text) if not match.group().startswith('"')]
        longest = max(numbers, key=lambda match: len(match.group()), default=None)
        where = _position(text, longest.start()) if longest is not None else (1, 1)
        raise ParseFailure("an integer longer than the interpreter's integer conversion limit", *where) from None
    return value


def parse_document(data: bytes, max_depth: int = MAX_NESTING_DEPTH) -> tuple[Any, Literal["orjson", "stdlib"]]:
    """Parse one document. Returns the value and which parser produced it; raises ``ParseFailure``.

    One leading UTF-8 byte order mark is removed. orjson parses first. The
    standard library's parser runs when orjson raises, or when orjson's
    result holds a float that is integral with magnitude at least 2^63, the
    mark of an integer orjson could not hold exactly. ``max_depth`` is the
    deepest nesting accepted; a schema may be nested deeper than a document.
    """
    if data.startswith(_BOM):
        data = data[len(_BOM) :]
    parser: Literal["orjson", "stdlib"] = "orjson"
    try:
        value = orjson.loads(data)
    except orjson.JSONDecodeError:
        parser = "stdlib"
    else:
        deep = data.count(b"[") + data.count(b"{") > max_depth
        if not deep and _MAYBE_INEXACT.search(data) is None:
            return value, parser  # no number can be inexact, the nesting is shallow, and orjson refuses surrogates
        inexact, depth, _ = _inspect(value)
        if depth > max_depth:
            raise ParseFailure(f"nesting deeper than {max_depth} levels")
        if not inexact:
            return value, parser
        parser = "stdlib"
    value = _parse_with_stdlib(data, max_depth)
    _, depth, surrogate = _inspect(value)
    if depth > max_depth:
        raise ParseFailure(f"nesting deeper than {max_depth} levels")
    if surrogate:
        text = data.decode("utf-8")
        found = _LONE_SURROGATE.search(text)
        raise ParseFailure("a string with an unpaired surrogate", *(_position(text, found.start()) if found else (1, 1)))
    return value, parser


# ---------------------------------------------------------------------------
# Enumeration
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class DocOrigin:
    """Where a document came from."""

    source: str  # the path relative to the supplied directory, or the supplied file path as given
    line: int | None = None  # the 1-based line, for a document of a .jsonl or .ndjson file
    element: int | None = None  # the position, for a document made by array unwrapping


@dataclass(frozen=True)
class ParseError:
    """A document that failed to parse, or a file or directory under a supplied directory that could not be read."""

    path: str
    line: int | None  # the 1-based line of the file where the error was found; None for what could not be read
    description: str


@dataclass(frozen=True)
class InputFile:
    """One file to ingest: its source form and where it is."""

    source: str
    path: Path


def _extension(name: str) -> str:
    return os.path.splitext(name)[1].casefold()


def _error_text(error: OSError) -> str:
    return error.strerror or type(error).__name__


def enumerate_inputs(inputs: Sequence[str | os.PathLike[str]]) -> tuple[list[InputFile], list[ParseError]]:
    """The files to ingest, in ingestion order, and what under a supplied directory could not be listed.

    Raises one ``ConfigError`` naming every supplied path that does not
    exist, cannot be read, or is a file with an unsupported extension.
    """
    problems: list[Problem] = []
    files: list[InputFile] = []
    errors: list[ParseError] = []
    for given in inputs:
        path, shown = Path(given), os.fspath(given)
        if not path.exists():
            problems.append(Problem((), (), f"input {shown}: does not exist"))
        elif path.is_dir():
            if not os.access(path, os.R_OK | os.X_OK):
                problems.append(Problem((), (), f"input {shown}: the directory cannot be read"))
                continue
            found: list[InputFile] = []

            def unlistable(error: OSError, base: Path = path) -> None:
                relative = Path(error.filename).relative_to(base).as_posix() if error.filename else "."
                errors.append(ParseError(relative, None, f"the directory cannot be read: {_error_text(error)}"))

            for directory, _, names in os.walk(path, followlinks=False, onerror=unlistable):
                for name in names:
                    full = Path(directory) / name
                    if _extension(name) in EXTENSIONS and not full.is_symlink() and full.is_file():
                        found.append(InputFile(full.relative_to(path).as_posix(), full))
            files += sorted(found, key=lambda entry: entry.source)
        elif not path.is_file():
            problems.append(Problem((), (), f"input {shown}: is neither a file nor a directory"))
        elif _extension(path.name) not in EXTENSIONS:
            problems.append(Problem((), (), f"input {shown}: the extension is not one of {', '.join(EXTENSIONS)}"))
        elif not os.access(path, os.R_OK):
            problems.append(Problem((), (), f"input {shown}: the file cannot be read"))
        else:
            files.append(InputFile(shown, path))
    if problems:
        raise ConfigError(problems)
    return files, errors


# ---------------------------------------------------------------------------
# The DocumentStore
# ---------------------------------------------------------------------------

_BUFFER_FILE: Final = "documents.bin"
_OFFSETS_FILE: Final = "offsets.npy"


class DocumentStore:
    """The parsed documents of a collection: the canonical bytes of each in one buffer, and where each starts.

    ``store[i]`` parses document ``i`` again and returns a value equal to the
    one stored, big integers and floats included.
    """

    def __init__(self, buffer: Any, offsets: np.ndarray) -> None:
        self._buffer = buffer  # bytes, or a memory map of the file `save` wrote
        self.offsets = offsets  # int64, one more entry than there are documents

    @classmethod
    def of(cls, documents: Iterable[bytes]) -> DocumentStore:
        """The store of documents given as their canonical bytes."""
        parts = list(documents)
        offsets = np.zeros(len(parts) + 1, dtype=np.int64)
        np.cumsum([len(part) for part in parts], out=offsets[1:])
        return cls(b"".join(parts), offsets)

    def __len__(self) -> int:
        return len(self.offsets) - 1

    def raw(self, index: int) -> bytes:
        """The canonical bytes of document ``index``."""
        if not 0 <= index < len(self):
            raise IndexError(f"document {index} of {len(self)}")
        return bytes(self._buffer[int(self.offsets[index]) : int(self.offsets[index + 1])])

    def __getitem__(self, index: int) -> Any:
        return parse_document(self.raw(index))[0]

    def __iter__(self) -> Iterator[Any]:
        return (self[index] for index in range(len(self)))

    def documents(self, span: range) -> list[Any]:
        """The documents of an index range, parsed."""
        return [self[index] for index in span]

    def iter_chunks(self, chunk_size: int) -> Iterator[range]:
        """Index ranges of ``chunk_size`` documents, the last one possibly shorter: the work units of ``run_chunks``."""
        return iter(chunks(len(self), chunk_size))

    def nbytes(self) -> int:
        return int(self.offsets[-1])

    def save(self, directory: str | os.PathLike[str]) -> Path:
        """Write the buffer and the offsets into ``directory``, for worker processes to map with ``open``."""
        target = Path(directory)
        target.mkdir(parents=True, exist_ok=True)
        (target / _BUFFER_FILE).write_bytes(bytes(self._buffer))
        np.save(target / _OFFSETS_FILE, self.offsets)
        return target

    @classmethod
    def open(cls, directory: str | os.PathLike[str]) -> DocumentStore:
        """A store saved in ``directory``, with its buffer memory-mapped: the documents are not copied into the process."""
        target = Path(directory)
        offsets = np.load(target / _OFFSETS_FILE)
        with (target / _BUFFER_FILE).open("rb") as handle:
            buffer: Any = mmap.mmap(handle.fileno(), 0, access=mmap.ACCESS_READ) if offsets[-1] else b""
        return cls(buffer, offsets)

    def same_as(self, other: DocumentStore) -> bool:
        """Whether two stores hold the same documents, byte for byte."""
        return np.array_equal(self.offsets, other.offsets) and bytes(self._buffer) == bytes(other._buffer)


# ---------------------------------------------------------------------------
# Ingestion
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class IngestResult:
    """A Document_Collection: the documents, where each came from, and what was skipped."""

    store: DocumentStore
    origins: list[DocOrigin]
    errors: list[ParseError]
    skipped: int  # skipped documents and files together
    files: list[str]  # the files read, in ingestion order, each by its source form
    digests: list[str]  # the SHA-256 of the bytes of each of `files`
    jsonl: bytes | None = field(default=None, repr=False)  # the bytes of the virtual input, for documents given as values

    def record(self, report: ReportBuilder) -> None:
        """Write the parse errors and the skipped count to the ``ingestion`` section of the Inference_Report."""
        record_failures(report, self.errors, self.skipped)


@dataclass
class InputContents:
    """Input files as they were read: each file's source form and bytes, in ingestion order, and what could not be read."""

    contents: list[tuple[str, bytes]]
    errors: list[ParseError]
    skipped: int


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def record_failures(report: ReportBuilder, errors: Sequence[ParseError], skipped: int) -> None:
    """Write parse errors and a skipped count to the ``ingestion`` section."""
    for error in errors:
        report.parse_error(error.path, error.description, line=error.line)
    report.skipped(skipped)


def _no_documents(errors: list[ParseError], skipped: int, message: str = NO_DOCUMENTS) -> NoDocumentsError:
    builder = ReportBuilder()
    record_failures(builder, errors, skipped)
    builder.status_failed(STAGE, message)
    partial: InferenceReport = builder.build()
    error = NoDocumentsError(STAGE, partial, message)
    error.errors = list(errors)  # type: ignore[attr-defined]
    error.skipped = skipped  # type: ignore[attr-defined]
    return error


# A record is one piece of a file to parse: (index of its file, 1-based line or None, bytes).
_Record = tuple[int, int | None, bytes]
# What parsing a record gives: the canonical bytes of each document it holds, or the failure's (line, reason).
_Parsed = tuple[list[bytes] | None, int, str, bool]


def _records_of(source_index: int, name: str, data: bytes) -> list[_Record]:
    if _extension(name) not in LINE_EXTENSIONS:
        return [(source_index, None, data)]
    records: list[_Record] = []
    for number, line in enumerate(data.split(b"\n"), start=1):
        if line.endswith(b"\r"):
            line = line[:-1]
        if line.strip(b" \t"):
            records.append((source_index, number, line))
    return records


def _parse_unit(unit: tuple[list[_Record], bool]) -> list[_Parsed]:
    records, unwrap = unit
    out: list[_Parsed] = []
    for _, line, data in records:
        try:
            value, _ = parse_document(data)
        except ParseFailure as failure:
            # A line of a .jsonl file has no newline in it, so the failure's line is the record's own line.
            out.append((None, failure.line if line is None else line + failure.line - 1, failure.reason, False))
            continue
        if unwrap and line is None and isinstance(value, list):
            out.append(([canonical_bytes(element) for element in value], 0, "", True))
        else:
            out.append(([canonical_bytes(value)], 0, "", False))
    return out


class Ingestor:
    """Reads supplied inputs into a Document_Collection."""

    def __init__(self, opts: InputOptions, workers: int = 1, chunk_size: int = 2_000) -> None:
        self.opts = opts
        self.workers = workers
        self.chunk_size = chunk_size  # the Resource_Parameter `ingest.chunk_size`

    def ingest(self, inputs: Sequence[str | os.PathLike[str]]) -> IngestResult:
        """Ingest files and directories. ``ConfigError`` for a rejected supplied path; ``NoDocumentsError`` when no
        document was parsed."""
        return self.ingest_files(self.read(inputs))

    def read(self, inputs: Sequence[str | os.PathLike[str]]) -> InputContents:
        """The bytes of each input file, in ingestion order. ``ConfigError`` for a rejected supplied path."""
        files, errors = enumerate_inputs(inputs)
        contents: list[tuple[str, bytes]] = []
        skipped = len(errors)  # each subdirectory that could not be listed
        for entry in files:
            try:
                contents.append((entry.source, entry.path.read_bytes()))
            except OSError as error:
                errors.append(ParseError(entry.source, None, f"the file cannot be read: {_error_text(error)}"))
                skipped += 1
        return InputContents(contents, errors, skipped)

    def ingest_files(self, read: InputContents) -> IngestResult:
        """Ingest files already read. ``NoDocumentsError`` when no document was parsed."""
        return self._ingest(read.contents, list(read.errors), read.skipped, None)

    def ingest_bytes(self, data: bytes, source: str = DOCUMENTS_SOURCE) -> IngestResult:
        """Ingest one virtual newline-delimited file held in memory, as a ``.jsonl`` file with the same bytes would be."""
        return self._ingest([(source, data)], [], 0, data, lines=True)

    def ingest_documents(self, documents: Iterable[Any]) -> IngestResult:
        """Ingest Python values, each as one line of the virtual file ``<documents>`` (see ``documents_to_jsonl``)."""
        return self.ingest_bytes(documents_to_jsonl(documents))

    def _ingest(self, contents: list[tuple[str, bytes]], errors: list[ParseError], skipped: int, jsonl: bytes | None, *, lines: bool = False) -> IngestResult:
        records: list[_Record] = []
        for index, (source, data) in enumerate(contents):
            records += _records_of(index, "documents.jsonl" if lines else source, data)
        units = [(records[span.start : span.stop], self.opts.unwrap_arrays) for span in chunks(len(records), self.chunk_size)]
        parsed = [result for results in run_chunks(_parse_unit, units, self.workers, STAGE) for result in results]
        documents: list[bytes] = []
        origins: list[DocOrigin] = []
        for (source_index, line, _), (found, error_line, reason, unwrapped) in zip(records, parsed, strict=True):
            source = contents[source_index][0]
            if found is None:
                errors.append(ParseError(source, error_line, reason))
                skipped += 1
                continue
            documents += found
            origins += [DocOrigin(source, line, position if unwrapped else None) for position in range(len(found))]
        if not documents:
            raise _no_documents(errors, skipped, NONE_SUPPLIED if jsonl == b"" else NO_DOCUMENTS)
        digests = [sha256(data) for _, data in contents]
        return IngestResult(DocumentStore.of(documents), origins, errors, skipped, [source for source, _ in contents], digests, jsonl)


# ---------------------------------------------------------------------------
# Documents given as Python values
# ---------------------------------------------------------------------------


def _pointer(tokens: tuple[str, ...]) -> str:
    return "".join("/" + token.replace("~", "~0").replace("/", "~1") for token in tokens) or "(the document itself)"


def _check_value(document: Any, position: int) -> None:
    """Refuse a value that is not made of dict, list, str, int, float, bool and None, or that contains itself."""
    open_containers: set[int] = set()
    # An entry is a value to visit with its pointer, or a container to close once its members were visited.
    stack: list[tuple[Any, tuple[str, ...], bool]] = [(document, (), False)]
    while stack:
        value, tokens, closing = stack.pop()
        if closing:
            open_containers.discard(id(value))
            continue
        if value is None or isinstance(value, bool | int | float | str):
            continue
        if not isinstance(value, dict | list):
            raise TypeError(f"document {position}, {_pointer(tokens)}: {type(value).__name__} is not a JSON value")
        if id(value) in open_containers:
            raise ValueError(f"document {position}, {_pointer(tokens)}: the value contains itself")
        open_containers.add(id(value))
        stack.append((value, tokens, True))
        if isinstance(value, dict):
            for key, member in value.items():
                if not isinstance(key, str):
                    raise TypeError(f"document {position}, {_pointer(tokens)}: the key {key!r} is {type(key).__name__}, not str")
                stack.append((member, (*tokens, key), False))
        else:
            stack.extend((member, (*tokens, str(index)), False) for index, member in enumerate(value))


def _digits(number: int) -> str:
    """The decimal digits of a non-negative integer of any size, without the interpreter's conversion limit."""
    block = 10**1000
    parts = []
    while number >= block:
        number, low = divmod(number, block)
        parts.append(f"{low:01000d}")
    return str(number) + "".join(reversed(parts))


def _write_value(value: Any) -> str:
    """A value as JSON text, written without recursion and for integers of any size.

    The fallback of ``json.dumps`` for the two values it cannot write: nesting
    past the recursion limit and integers past the conversion limit. Both are
    written as they are, and then fail at parsing like such a line of a file.
    """
    out: list[str] = []
    stack: list[Any] = [value]
    while stack:
        item = stack.pop()
        if isinstance(item, _Text):
            out.append(item.text)
        elif isinstance(item, dict):
            stack.append(_Text("}"))
            members = list(item.items())
            for position in range(len(members) - 1, -1, -1):
                key, member = members[position]
                stack.append(member)
                stack.append(_Text(("," if position else "") + json.dumps(str(key), ensure_ascii=True) + ":"))
            out.append("{")
        elif isinstance(item, list):
            stack.append(_Text("]"))
            for position in range(len(item) - 1, -1, -1):
                stack.append(item[position])
                if position:
                    stack.append(_Text(","))
            out.append("[")
        elif isinstance(item, int) and not isinstance(item, bool):
            out.append(("-" if item < 0 else "") + _digits(abs(int(item))))
        else:
            out.append(json.dumps(item, ensure_ascii=True))
    return "".join(out)


@dataclass(frozen=True)
class _Text:
    text: str


def documents_to_jsonl(documents: Iterable[Any]) -> bytes:
    """Python values as the bytes of a newline-delimited file: value ``k`` is line ``k + 1``.

    Each line is ``json.dumps(value, ensure_ascii=True, separators=(",", ":"))``.
    Before anything is written every value, at every depth, must be a
    ``dict`` with ``str`` keys, a ``list``, ``str``, ``int``, ``float``,
    ``bool`` or ``None``; anything else raises ``TypeError`` and a container
    that contains itself raises ``ValueError``, each naming the document's
    position and the JSON Pointer. No conversion is applied. A value in that
    domain that accepted JSON cannot carry (NaN, an infinity, an unpaired
    surrogate, an over-long integer, over-deep nesting) is written as it is,
    and fails at parsing like such a line of a file.
    """
    values = list(documents)
    for position, value in enumerate(values):
        _check_value(value, position)
    lines = []
    for value in values:
        try:
            lines.append(json.dumps(value, ensure_ascii=True, separators=(",", ":")))
        except (RecursionError, ValueError):
            lines.append(_write_value(value))
    return "".join(line + "\n" for line in lines).encode("ascii")
