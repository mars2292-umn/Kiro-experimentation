"""Property 1: ingestion matches the reference model (Requirements 1.1, 1.2, 1.3, 1.5, 1.7, 1.9, 1.11).

A generated tree of files is written to disk and ingested, with array
unwrapping on or off and with one or two worker processes. The documents,
their indices and origins, the skipped entries (path and line) and the
skipped count must equal those of the reference enumerator below.

The reference is written from the text of Requirement 1 and uses only the
standard library's ``json``: one process, no chunks, no second parser. It
shares no code with the Ingestor.
"""

from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config.run_config import InputOptions
from jsinfer.core.report import NoDocumentsError
from jsinfer.io.ingest import Ingestor
from tests.strategies import input_trees, write_tree

SUPPORTED = (".json", ".jsonl", ".ndjson")


def _refuse(constant: str) -> Any:
    raise ValueError(f"{constant} is not JSON")


def reference_parse(data: bytes) -> Any:
    """Criteria 4 and 11: UTF-8, at most one leading byte order mark, and nothing RFC 8259 forbids."""
    if data.startswith(b"\xef\xbb\xbf"):
        data = data[3:]
    return json.loads(data.decode("utf-8", errors="strict"), parse_constant=_refuse)


def reference_files(root: Path) -> list[str]:
    """Criterion 2: every regular file at any depth with a supported extension, compared without regard to case,
    dotfiles included, symbolic links not followed; criterion 5: in code-point order of the relative path."""
    found: list[str] = []
    pending = [root]
    while pending:
        directory = pending.pop()
        for entry in os.scandir(directory):
            if entry.is_symlink():
                continue
            if entry.is_dir():
                pending.append(Path(entry.path))
            elif entry.is_file() and entry.name.lower().endswith(SUPPORTED) and os.path.splitext(entry.name)[1] != "":
                found.append(Path(entry.path).relative_to(root).as_posix())
    return sorted(found)


def reference_ingest(root: Path, unwrap: bool) -> tuple[list[tuple[str, int | None, int | None, Any]], list[tuple[str, int | None]]]:
    """The documents in index order, each with its source, line and element, and the skipped entries."""
    documents: list[tuple[str, int | None, int | None, Any]] = []
    skipped: list[tuple[str, int | None]] = []
    for source in reference_files(root):
        data = (root / source).read_bytes()
        if source.lower().endswith(".json"):
            try:
                value = reference_parse(data)  # criterion 9: the entire content is one document
            except ValueError:
                skipped.append((source, None))
                continue
            if unwrap and isinstance(value, list):  # criterion 3
                documents += [(source, None, position, element) for position, element in enumerate(value)]
            else:
                documents.append((source, None, None, value))
            continue
        for number, line in enumerate(data.split(b"\n"), start=1):  # criterion 1: LF or CRLF, numbered from 1
            if line.endswith(b"\r"):
                line = line[:-1]
            if line.strip(b" \t") == b"":
                continue  # a blank line is not a document and takes no index
            try:
                documents.append((source, number, None, reference_parse(line)))
            except ValueError:
                skipped.append((source, number))  # criterion 7
    return documents, skipped


def identical(a: Any, b: Any) -> bool:
    """Equal with equal types at every depth: ``1`` is neither ``True`` nor ``1.0``."""
    if type(a) is not type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(identical(x, y) for x, y in zip(a, b, strict=True))
    if isinstance(a, dict):
        return list(a) == list(b) and all(identical(a[key], b[key]) for key in a)
    return a == b


# Feature: json-schema-inference, Property 1: Ingestion matches the reference model
@given(tree=input_trees(), unwrap=st.booleans(), workers=st.sampled_from([1, 1, 1, 2]), chunk_size=st.sampled_from([1, 2, 5, 1000]))
def test_ingestion_matches_the_reference_model(tree: dict[str, Any], unwrap: bool, workers: int, chunk_size: int) -> None:
    with tempfile.TemporaryDirectory(prefix="jsinfer-p1-") as scratch:
        root = Path(scratch) / "input"
        write_tree(root, tree)
        expected, expected_skipped = reference_ingest(root, unwrap)
        expected_files = reference_files(root)
        ingestor = Ingestor(InputOptions(unwrap_arrays=unwrap), workers, chunk_size)
        if not expected:
            try:
                ingestor.ingest([root])
            except NoDocumentsError as error:  # criterion 8
                found_skipped = [(e.path, e.line if not e.path.lower().endswith(".json") else None) for e in error.errors]
                assert sorted(found_skipped, key=repr) == sorted(expected_skipped, key=repr)
                assert error.skipped == len(expected_skipped)
                return
            raise AssertionError("the Ingestor returned a collection where the reference found no document")
        result = ingestor.ingest([root])

    assert len(result.store) == len(expected) == len(result.origins)
    for index, (source, line, element, value) in enumerate(expected):  # index order is criterion 5
        origin = result.origins[index]
        assert (origin.source, origin.line, origin.element) == (source, line, element), index
        assert identical(result.store[index], value), (index, source, line)
    # A skipped line is named by its file and line; a skipped .json file by its path (its error line is the parser's).
    found_skipped = [(error.path, error.line if not error.path.lower().endswith(".json") else None) for error in result.errors]
    assert sorted(found_skipped, key=repr) == sorted(expected_skipped, key=repr)
    assert all(error.line is not None and error.line >= 1 and error.description for error in result.errors)
    assert result.skipped == len(expected_skipped)
    assert result.files == expected_files  # every supported file, in enumeration order
