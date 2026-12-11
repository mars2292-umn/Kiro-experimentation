"""The Ingestor: parsing, enumeration, the DocumentStore, ingestion, and documents given as values (task 13)."""

from __future__ import annotations

import json
import math
import os
import sys
from decimal import Decimal
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config.run_config import ConfigError, InputOptions
from jsinfer.core.report import InferenceError, NoDocumentsError, ReportBuilder
from jsinfer.core.workers import run_chunks
from jsinfer.io.ingest import (
    MAX_NESTING_DEPTH,
    DocOrigin,
    DocumentStore,
    Ingestor,
    ParseError,
    ParseFailure,
    documents_to_jsonl,
    enumerate_inputs,
    parse_document,
)

BOM = b"\xef\xbb\xbf"


def nested(depth: int) -> bytes:
    return b"[" * depth + b"]" * depth


# --- 13.1 parsing ----------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "value"),
    [(b"null", None), (b"true", True), (b"0", 0), (b"-1.5", -1.5), (b'"a"', "a"), (b"[]", []), (b"{}", {}), (b' {"a": [1, {"b": null}]} ', {"a": [1, {"b": None}]})],
)
def test_any_top_level_json_type_is_a_document(text: bytes, value: Any) -> None:
    assert parse_document(text) == (value, "orjson")


@pytest.mark.parametrize("number", [2**64, 2**200, -(2**63) - 1, 2**63, -(2**64), 10**400, 2**63 - 1, -(2**63)])
def test_integers_outside_the_64_bit_range_are_preserved_exactly(number: int) -> None:
    value, parser = parse_document(str(number).encode())
    assert value == number and type(value) is int
    value, _ = parse_document(json.dumps({"n": [number, 1]}).encode())
    assert value == {"n": [number, 1]} and type(value["n"][0]) is int
    if abs(number) > 2**64:
        assert parser == "stdlib"


def test_a_large_float_parses_to_the_same_float() -> None:
    for text in (b"1e30", b"1E30", b"12345678901234567890.5", b"1.7976931348623157e308", b"-1e300", b"1e-320"):
        value, _ = parse_document(text)
        assert type(value) is float and value == float(text)
    assert parse_document(b"[1.0, -0.0, 1e3]")[0] == [1.0, -0.0, 1000.0]
    assert math.copysign(1, parse_document(b"-0.0")[0]) == -1


def test_one_leading_byte_order_mark_is_removed() -> None:
    assert parse_document(BOM + b'{"a": 1}') == ({"a": 1}, "orjson")
    assert parse_document(BOM + str(2**70).encode()) == (2**70, "stdlib")
    with pytest.raises(ParseFailure):
        parse_document(BOM + BOM + b"1")
    with pytest.raises(ParseFailure):
        parse_document(b"1" + BOM)


@pytest.mark.parametrize(
    "text",
    [b"NaN", b"[Infinity]", b"-Infinity", b'{"a": NaN}', b"// c\n1", b"/* c */ 1", b"[1,]", b'{"a": 1,}', b"'a'", b"{'a': 1}", b"1 2", b"{} {}",
     b"[1]\n[2]", b"\xff", b'"\xc3"', b'"\xed\xa0\x80"', b"", b"   ", b"{", b"[1", b"tru", b"01", b"1.", b".5", b"+1", b'"\t"', b'{"a" 1}', b'{a: 1}',
     b"\xff\xfe1\x00", b'"\\x41"', b"0x10", b"1_000", b"undefined"],  # fmt: skip
    ids=repr,
)
def test_what_rfc_8259_forbids_fails_with_both_parsers(text: bytes) -> None:
    with pytest.raises(ParseFailure) as raised:
        parse_document(text)
    assert raised.value.reason and raised.value.line >= 1 and raised.value.column >= 1


@pytest.mark.parametrize(
    ("text", "reason", "line", "column"),
    [
        (b"1e999", "a number overflows an IEEE double", 1, 1),
        (b'["1e999",\n\n -1e999]', "a number overflows an IEEE double", 3, 2),
        (b'"\\ud800"', "a string with an unpaired surrogate", 1, 2),
        (b'["\\ud83d\\ude00",\n "\\ude00"]', "a string with an unpaired surrogate", 2, 3),
        (b'{"\\udfff": 1}', "a string with an unpaired surrogate", 1, 3),
        (b"1" * 5000, "an integer longer than the interpreter's integer conversion limit", 1, 1),
        (b'[1,\n' + b"7" * 5000 + b"]", "an integer longer than the interpreter's integer conversion limit", 2, 1),
        (nested(MAX_NESTING_DEPTH + 1), "nesting deeper than 200 levels", 1, 1),
        (nested(900), "nesting deeper than 200 levels", 1, 1),
        (nested(100_000), "nesting deeper than 200 levels", 1, 1),
        (b'{"a":' * 201 + b"1" + b"}" * 201, "nesting deeper than 200 levels", 1, 1),
        (b"[1,\nNaN]", "NaN and Infinity are not JSON", 2, 1),
        (b'["Infinity", -Infinity]', "NaN and Infinity are not JSON", 1, 14),
        (b"[1,\n\xff]", "invalid UTF-8", 2, 1),
        (b'[1,\n 2,\n 3,]', "Illegal trailing comma before end of array", 3, 3),
        (b'{\n "a": 1,\n}', "Illegal trailing comma before end of object", 2, 8),
        (b"[1, ]", "Illegal trailing comma before end of array", 1, 3),
        (b"[1,,2]", "Expecting value", 1, 4),
        (b"[,]", "Expecting value", 1, 2),
        (b"1 2", "Extra data", 1, 3),
    ],
)
def test_a_failure_has_a_reason_and_the_place_it_was_found(text: bytes, reason: str, line: int, column: int) -> None:
    with pytest.raises(ParseFailure) as raised:
        parse_document(text)
    assert (raised.value.reason, raised.value.line, raised.value.column) == (reason, line, column)
    assert str(raised.value) == f"{reason} (line {line}, column {column})"


def test_the_deepest_accepted_nesting_and_the_conversion_limit() -> None:
    assert MAX_NESTING_DEPTH == 200
    value, _ = parse_document(nested(MAX_NESTING_DEPTH))
    depth = 0
    while value:
        value, depth = value[0], depth + 1
    assert depth == MAX_NESTING_DEPTH - 1
    assert parse_document(b'{"a":' * 200 + b"1" + b"}" * 200)[1] == "orjson"
    digits = sys.get_int_max_str_digits()
    assert parse_document(b"9" * digits)[0] == int("9" * digits)
    # Brackets inside strings are not nesting.
    assert parse_document(json.dumps("[" * 500).encode())[0] == "[" * 500


def test_a_repeated_key_keeps_its_last_value_with_both_parsers() -> None:
    assert parse_document(b'{"a": 1, "a": 2}') == ({"a": 2}, "orjson")
    assert parse_document(b'{"a": 1, "a": %d}' % 2**70) == ({"a": 2**70}, "stdlib")


def test_unicode_is_kept() -> None:
    text = "é😀 \u0000\U0010ffff"
    for ensure_ascii in (True, False):
        assert parse_document(json.dumps([text, {text: text}], ensure_ascii=ensure_ascii).encode())[0] == [text, {text: text}]
    assert parse_document(json.dumps([text, 2**70]).encode())[0] == [text, 2**70]


# --- 13.2 enumeration ------------------------------------------------------------------------


def write(root: Path, files: dict[str, bytes | str]) -> Path:
    for name, content in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_bytes(content.encode() if isinstance(content, str) else content)
    return root


@pytest.fixture
def tree(tmp_path: Path) -> Path:
    root = write(
        tmp_path / "data",
        {
            "b.json": "1", "a.JSON": "2", "sub/c.JsonL": "3\n", "sub/deep/er/d.ndjson": "4\n", ".hidden.json": "5", "sub/.dot.NDJSON": "6\n",
            "notes.txt": "x", "data.json5": "x", "data.json.bak": "x", "json": "x", "Z.json": "7", "sub/e.yaml": "x", "ä.json": "8",
        },
    )  # fmt: skip
    write(tmp_path / "elsewhere", {"linked.json": "9", "dir/inside.json": "10"})
    (root / "link.json").symlink_to(tmp_path / "elsewhere" / "linked.json")
    (root / "linkdir").symlink_to(tmp_path / "elsewhere" / "dir", target_is_directory=True)
    return root


def test_a_directory_is_walked_to_any_depth_in_code_point_order(tree: Path) -> None:
    files, errors = enumerate_inputs([tree])
    assert errors == []
    assert [entry.source for entry in files] == [
        ".hidden.json", "Z.json", "a.JSON", "b.json", "sub/.dot.NDJSON", "sub/c.JsonL", "sub/deep/er/d.ndjson", "ä.json",
    ]  # fmt: skip
    assert [entry.source for entry in files] == sorted(entry.source for entry in files)
    assert all(entry.path == tree / entry.source for entry in files)


def test_symbolic_links_are_not_followed_and_other_files_are_ignored(tree: Path) -> None:
    sources = [entry.source for entry in enumerate_inputs([tree])[0]]
    assert "link.json" not in sources and not any(source.startswith("linkdir") for source in sources)
    assert not any(source.endswith((".txt", ".json5", ".bak", ".yaml")) or source == "json" for source in sources)
    result = Ingestor(InputOptions()).ingest([tree])
    assert list(result.store) == [5, 7, 2, 1, 6, 3, 4, 8] and result.skipped == 0 and result.errors == []


def test_supplied_inputs_are_taken_in_argument_order(tree: Path, tmp_path: Path) -> None:
    extra = write(tmp_path / "more", {"x.jsonl": "100\n101\n", "A.json": "102"})
    files, _ = enumerate_inputs([extra / "x.jsonl", tree, str(extra / "A.json"), extra])
    assert [entry.source for entry in files][:1] == [str(extra / "x.jsonl")]
    assert [entry.source for entry in files][-3:] == [str(extra / "A.json"), "A.json", "x.jsonl"]
    result = Ingestor(InputOptions()).ingest([extra / "x.jsonl", extra / "A.json", extra])
    assert list(result.store) == [100, 101, 102, 102, 100, 101]
    assert result.files == [str(extra / "x.jsonl"), str(extra / "A.json"), "A.json", "x.jsonl"]
    assert result.origins[0] == DocOrigin(str(extra / "x.jsonl"), 1) and result.origins[3] == DocOrigin("A.json")


def test_three_kinds_of_rejected_supplied_path_are_reported_in_one_error(tree: Path, tmp_path: Path) -> None:
    unreadable = tmp_path / "secret.json"
    unreadable.write_text("1", encoding="utf-8")
    unreadable.chmod(0)
    if os.access(unreadable, os.R_OK):
        pytest.skip("this user can read a file without read permission")
    try:
        with pytest.raises(ConfigError) as raised:
            Ingestor(InputOptions()).ingest([tree, tmp_path / "absent.json", tree / "notes.txt", unreadable, tmp_path / "nodir"])
    finally:
        unreadable.chmod(0o600)
    assert [str(problem) for problem in raised.value.problems] == [
        f"input {tmp_path / 'absent.json'}: does not exist",
        f"input {tree / 'notes.txt'}: the extension is not one of .json, .jsonl, .ndjson",
        f"input {unreadable}: the file cannot be read",
        f"input {tmp_path / 'nodir'}: does not exist",
    ]


def test_a_supplied_file_is_judged_by_its_extension_whatever_its_case(tmp_path: Path) -> None:
    write(tmp_path, {"a.JSONL": "1\n2\n", "b.NdJson": "3\n", "c.Json": "[4]", "d": "5", "e.json.txt": "6"})
    assert list(Ingestor(InputOptions()).ingest([tmp_path / "a.JSONL", tmp_path / "b.NdJson", tmp_path / "c.Json"]).store) == [1, 2, 3, [4]]
    for name in ("d", "e.json.txt"):
        with pytest.raises(ConfigError, match="the extension is not one of"):
            enumerate_inputs([tmp_path / name])


def test_an_unreadable_file_or_directory_under_a_directory_is_skipped_and_recorded(tmp_path: Path) -> None:
    root = write(tmp_path / "data", {"a.json": "1", "locked.json": "2", "shut/inside.json": "3", "z.jsonl": "4\n"})
    (root / "locked.json").chmod(0)
    (root / "shut").chmod(0)
    if os.access(root / "locked.json", os.R_OK):
        pytest.skip("this user can read a file without read permission")
    try:
        result = Ingestor(InputOptions()).ingest([root])
    finally:
        (root / "locked.json").chmod(0o600)
        (root / "shut").chmod(0o700)
    assert list(result.store) == [1, 4] and result.skipped == 2 and result.files == ["a.json", "z.jsonl"]
    assert sorted((error.path, error.line) for error in result.errors) == [("locked.json", None), ("shut", None)]
    assert all("cannot be read" in error.description for error in result.errors)
    report = ReportBuilder()
    result.record(report)
    assert report.build()["ingestion"]["skipped"] == 2
    assert all("line" not in entry for entry in report.build()["ingestion"]["errors"])


# --- 13.3 the DocumentStore ------------------------------------------------------------------

VALUES: list[Any] = [
    {"n": 2**70, "m": -(2**200), "f": 0.1, "g": 1e300, "h": -0.0, "i": 1.0},
    "é😀 \u0000\U0010ffff",
    [],
    {},
    None,
    json.loads(nested(150)),
    [1, [2, [3, {"k": [True, False, None]}]]],
    {"": {"a/b": "~"}, "z": 1, "a": 2},
]


def test_a_stored_document_comes_back_equal() -> None:
    from jsinfer.core.determinism import canonical_bytes

    store = DocumentStore.of(canonical_bytes(value) for value in VALUES)
    assert len(store) == len(VALUES) and list(store) == VALUES
    for index, value in enumerate(VALUES):
        assert store[index] == value and store.raw(index) == canonical_bytes(value)
    assert [type(v) for v in store[0].values()] == [int, int, float, float, float, float]
    assert math.copysign(1, store[0]["h"]) == -1 and list(store[7]) == ["", "z", "a"]
    assert store.documents(range(1, 3)) == VALUES[1:3] and store.nbytes() == sum(len(canonical_bytes(v)) for v in VALUES)
    for bad in (-1, len(VALUES)):
        with pytest.raises(IndexError):
            store[bad]


def test_chunks_are_fixed_size_index_ranges() -> None:
    store = DocumentStore.of([b"1"] * 7)
    assert list(store.iter_chunks(3)) == [range(0, 3), range(3, 6), range(6, 7)]
    assert list(store.iter_chunks(100)) == [range(0, 7)] and list(DocumentStore.of([]).iter_chunks(3)) == []


def _read_in_worker(unit: tuple[str, range]) -> list[bytes]:
    store = DocumentStore.open(unit[0])
    return [json.dumps(document, sort_keys=True).encode() for document in store.documents(unit[1])]


def test_a_saved_store_is_memory_mapped_and_read_in_a_worker(tmp_path: Path) -> None:
    from jsinfer.core.determinism import canonical_bytes

    store = DocumentStore.of(canonical_bytes(value) for value in VALUES)
    directory = store.save(tmp_path / "store")
    mapped = DocumentStore.open(directory)
    assert mapped.same_as(store) and list(mapped) == VALUES and len(mapped) == len(store)
    assert type(mapped._buffer).__name__ == "mmap"
    units = [(str(directory), span) for span in store.iter_chunks(3)]
    expected = [json.dumps(value, sort_keys=True).encode() for value in VALUES]
    for workers in (1, 2):
        assert [line for lines in run_chunks(_read_in_worker, units, workers, "test") for line in lines] == expected
    empty = DocumentStore.open(DocumentStore.of([]).save(tmp_path / "empty"))
    assert len(empty) == 0 and list(empty) == []


# --- 13.4 ingestion --------------------------------------------------------------------------


def ingest(tmp_path: Path, files: dict[str, bytes | str], **options: Any) -> Any:
    root = write(tmp_path / "in", files)
    return Ingestor(InputOptions(**options), chunk_size=2).ingest([root])


def test_lf_and_crlf_lines_and_a_last_line_without_a_terminator(tmp_path: Path) -> None:
    result = ingest(tmp_path, {"lf.jsonl": '{"a": 1}\n{"a": 2}\n', "crlf.ndjson": '{"b": 1}\r\n{"b": 2}\r\n', "open.jsonl": "1\n2", "mixed.jsonl": "3\r\n4\n5"})
    assert list(result.store) == [{"b": 1}, {"b": 2}, {"a": 1}, {"a": 2}, 3, 4, 5, 1, 2]
    assert result.origins == [
        DocOrigin("crlf.ndjson", 1), DocOrigin("crlf.ndjson", 2), DocOrigin("lf.jsonl", 1), DocOrigin("lf.jsonl", 2),
        DocOrigin("mixed.jsonl", 1), DocOrigin("mixed.jsonl", 2), DocOrigin("mixed.jsonl", 3), DocOrigin("open.jsonl", 1), DocOrigin("open.jsonl", 2),
    ]  # fmt: skip
    assert result.errors == [] and result.skipped == 0 and result.files == ["crlf.ndjson", "lf.jsonl", "mixed.jsonl", "open.jsonl"]


def test_blank_and_whitespace_only_lines_are_skipped_without_an_index(tmp_path: Path) -> None:
    result = ingest(tmp_path, {"a.jsonl": '1\n\n  \t \n2\r\n\r\n \r\n3\n\t\n'})
    assert list(result.store) == [1, 2, 3] and [origin.line for origin in result.origins] == [1, 4, 7]
    assert result.errors == [] and result.skipped == 0


def test_an_invalid_line_between_valid_ones_is_skipped_and_recorded_at_its_line(tmp_path: Path) -> None:
    result = ingest(tmp_path, {"a.jsonl": '{"a": 1}\n{"a": NaN}\n\n[1,]\r\n{"a": 2}\n\x0c\n' + "1" * 5000 + "\n3\n"})
    assert list(result.store) == [{"a": 1}, {"a": 2}, 3] and [origin.line for origin in result.origins] == [1, 5, 8]
    assert result.errors == [
        ParseError("a.jsonl", 2, "NaN and Infinity are not JSON"),
        ParseError("a.jsonl", 4, "Illegal trailing comma before end of array"),
        ParseError("a.jsonl", 6, "Expecting value"),
        ParseError("a.jsonl", 7, "an integer longer than the interpreter's integer conversion limit"),
    ]
    assert result.skipped == 4


def test_a_json_file_is_one_document_and_its_error_line_is_a_line_of_the_file(tmp_path: Path) -> None:
    result = ingest(tmp_path, {"a.json": '{\n  "a": [1, 2],\n  "b": null\n}\n', "b.json": "[1, 2]\n", "bad.json": '{\n  "a": 1,\n  "b": }\n', "c.json": "[]",
                               "empty.json": "", "two.json": "1\n2\n", "utf.json": b'[1,\n\n"\xff"]'})  # fmt: skip
    assert list(result.store) == [{"a": [1, 2], "b": None}, [1, 2], []]
    assert result.origins == [DocOrigin("a.json"), DocOrigin("b.json"), DocOrigin("c.json")]
    assert result.errors == [
        ParseError("bad.json", 3, "Expecting value"), ParseError("empty.json", 1, "Expecting value"),
        ParseError("two.json", 2, "Extra data"), ParseError("utf.json", 3, "invalid UTF-8"),
    ]  # fmt: skip
    assert result.skipped == 4 and result.files == ["a.json", "b.json", "bad.json", "c.json", "empty.json", "two.json", "utf.json"]


def test_array_unwrapping(tmp_path: Path) -> None:
    files = {"a.json": '[{"x": 1}, [2, 3], "s"]', "b.json": '{"k": [1, 2]}', "c.json": "[]", "d.jsonl": "[1, 2]\n[]\n", "e.json": "7"}
    off = ingest(tmp_path / "off", files)
    assert list(off.store) == [[{"x": 1}, [2, 3], "s"], {"k": [1, 2]}, [], [1, 2], [], 7]
    assert all(origin.element is None for origin in off.origins)
    on = ingest(tmp_path / "on", files, unwrap_arrays=True)
    assert list(on.store) == [{"x": 1}, [2, 3], "s", {"k": [1, 2]}, [1, 2], [], 7]
    assert on.origins == [
        DocOrigin("a.json", None, 0), DocOrigin("a.json", None, 1), DocOrigin("a.json", None, 2), DocOrigin("b.json"),
        DocOrigin("d.jsonl", 1), DocOrigin("d.jsonl", 2), DocOrigin("e.json"),
    ]  # fmt: skip
    assert on.skipped == 0 and on.errors == [] and "c.json" in on.files


@pytest.mark.parametrize("workers", [1, 2, 3])
@pytest.mark.parametrize("chunk_size", [1, 3, 1000])
def test_indices_do_not_depend_on_the_worker_count_or_the_chunk_size(tmp_path: Path, workers: int, chunk_size: int) -> None:
    files = {f"f{n:02d}.jsonl": "".join(f'{{"file": {n}, "line": {k}}}\n' if k % 4 else "oops\n" for k in range(7)) for n in range(5)}
    files["g.json"] = json.dumps(list(range(10)))
    root = write(tmp_path / "in", files)
    reference = Ingestor(InputOptions(unwrap_arrays=True), 1, 10_000).ingest([root])
    result = Ingestor(InputOptions(unwrap_arrays=True), workers, chunk_size).ingest([root])
    assert result.store.same_as(reference.store) and result.origins == reference.origins
    assert result.errors == reference.errors and result.skipped == reference.skipped == 10 and len(result.store) == 5 * 5 + 10


@pytest.mark.parametrize(
    "files",
    [{}, {"notes.txt": "1", "a.json5": "1"}, {"a.jsonl": "\n \n\t\r\n", "b.ndjson": ""}, {"a.jsonl": "NaN\n[1,]\n", "b.json": "{"},
     {"a.json": "[]"}, {"a.json": ""}],  # fmt: skip
    ids=["empty directory", "no supported file", "every line blank", "every document invalid", "an empty array unwrapped", "an empty file"],
)
def test_no_valid_document_raises_no_documents_error(tmp_path: Path, files: dict[str, str]) -> None:
    root = write(tmp_path / "in", files)
    root.mkdir(exist_ok=True)
    with pytest.raises(NoDocumentsError) as raised:
        Ingestor(InputOptions(unwrap_arrays=True)).ingest([root])
    error = raised.value
    assert isinstance(error, InferenceError) and error.stage == "Ingestor" and "no valid documents were found" in str(error)
    assert error.partial_report["status"] == {"state": "failed", "stage": "Ingestor", "error": "no valid documents were found"}
    assert len(error.partial_report["ingestion"]["errors"]) == len(error.errors) and error.partial_report["ingestion"]["skipped"] == error.skipped
    if files == {"a.jsonl": "NaN\n[1,]\n", "b.json": "{"}:
        assert [(e.path, e.line) for e in error.errors] == [("a.jsonl", 1), ("a.jsonl", 2), ("b.json", 1)] and error.skipped == 3


def test_the_errors_and_the_skipped_count_go_to_the_report(tmp_path: Path) -> None:
    result = ingest(tmp_path, {"a.jsonl": "1\nNaN\n", "b.json": "{"})
    report = ReportBuilder()
    result.record(report)
    assert report.build()["ingestion"] == {
        "errors": [
            {"source": "a.jsonl", "line": 2, "message": "NaN and Infinity are not JSON"},
            {"source": "b.json", "line": 1, "message": "Expecting property name enclosed in double quotes"},
        ],
        "skipped": 2,
    }


# --- 13.5 documents given as values ----------------------------------------------------------


def test_values_are_written_one_per_line_as_json_dumps_writes_them() -> None:
    documents = [{"a": 1, "é": "😀"}, [1.5, None, True], "x\ny", 2**70, 1.0, {}]
    data = documents_to_jsonl(documents)
    assert data == "".join(json.dumps(d, ensure_ascii=True, separators=(",", ":")) + "\n" for d in documents).encode("ascii")
    assert data.count(b"\n") == len(documents) and documents_to_jsonl([]) == b"" and documents_to_jsonl(iter([1])) == b"1\n"


class Text(str):
    pass


def test_subclasses_are_written_as_their_base_type() -> None:
    import enum

    class Colour(enum.IntEnum):
        RED = 3

    assert documents_to_jsonl([Text("a"), Colour.RED, {Text("k"): [Colour.RED]}]) == b'"a"\n3\n{"k":[3]}\n'


@pytest.mark.parametrize(
    ("document", "pointer", "kind"),
    [
        ((1, 2), "(the document itself)", "tuple"),
        ({"a": {1, 2}}, "/a", "set"),
        ({"a": [1, b"x"]}, "/a/1", "bytes"),
        ([{"p/q": {"~": Decimal(1)}}], "/0/p~1q/~0", "Decimal"),
        ({"a": {"b": object()}}, "/a/b", "object"),
        ([[1, (2,)]], "/0/1", "tuple"),
        ({"a": 1j}, "/a", "complex"),
    ],
)
def test_a_value_outside_the_json_types_raises_type_error_with_its_pointer(document: Any, pointer: str, kind: str) -> None:
    with pytest.raises(TypeError) as raised:
        documents_to_jsonl([{"fine": 1}, "also fine", document])
    assert str(raised.value) == f"document 2, {pointer}: {kind} is not a JSON value"
    with pytest.raises(TypeError):
        Ingestor(InputOptions()).ingest_documents([document])


def test_a_key_that_is_not_a_string_raises_type_error() -> None:
    for key in (1, None, (1,), 1.5, True, b"k"):
        with pytest.raises(TypeError) as raised:
            documents_to_jsonl([{"a": [{key: 1}]}])
        assert str(raised.value) == f"document 0, /a/0: the key {key!r} is {type(key).__name__}, not str"


def test_a_container_that_contains_itself_raises_value_error() -> None:
    loop: list[Any] = [1]
    loop.append({"back": loop})
    with pytest.raises(ValueError) as raised:
        documents_to_jsonl([0, loop])
    assert str(raised.value) == "document 1, /1/back: the value contains itself"
    shared = [1, 2]
    assert documents_to_jsonl([{"a": shared, "b": shared}, [shared, shared]]) == b'{"a":[1,2],"b":[1,2]}\n[[1,2],[1,2]]\n'


def test_nothing_is_written_when_one_value_is_refused() -> None:
    seen = []

    def documents():
        for value in ({"a": 1}, {"b": {2}}):
            seen.append(value)
            yield value

    with pytest.raises(TypeError):
        documents_to_jsonl(documents())
    assert len(seen) == 2


def test_values_that_json_cannot_carry_are_written_and_fail_at_their_line() -> None:
    deep: list[Any] = []
    inner = deep
    for _ in range(3000):
        inner.append([])
        inner = inner[0]
    documents = [{"a": 1}, math.nan, [math.inf], {"x": -math.inf}, "\ud800", 10**5000, deep, json.loads(nested(201)), "last"]
    result = Ingestor(InputOptions(), chunk_size=2).ingest_documents(documents)
    assert list(result.store) == [{"a": 1}, "last"]
    assert result.origins == [DocOrigin("<documents>", 1), DocOrigin("<documents>", 9)] and result.files == ["<documents>"]
    assert [(error.path, error.line, error.description) for error in result.errors] == [
        ("<documents>", 2, "NaN and Infinity are not JSON"),
        ("<documents>", 3, "NaN and Infinity are not JSON"),
        ("<documents>", 4, "NaN and Infinity are not JSON"),
        ("<documents>", 5, "a string with an unpaired surrogate"),
        ("<documents>", 6, "an integer longer than the interpreter's integer conversion limit"),
        ("<documents>", 7, "nesting deeper than 200 levels"),
        ("<documents>", 8, "nesting deeper than 200 levels"),
    ]
    assert result.skipped == 7
    lines = result.jsonl.split(b"\n")
    assert lines[1] == b"NaN" and lines[5] == b"1" + b"0" * 5000 and lines[6] == nested(3001) and len(lines) == 10


def test_a_run_on_values_equals_a_run_on_a_file_holding_the_same_documents(tmp_path: Path) -> None:
    documents = [{"a": 1, "big": 2**70}, [1.0, "é😀"], math.nan, None, {"n": {"m": [-0.0, 1e300]}}, "s"]
    from_values = Ingestor(InputOptions(), chunk_size=2).ingest_documents(documents)
    path = tmp_path / "docs.jsonl"
    path.write_bytes(documents_to_jsonl(documents))
    from_file = Ingestor(InputOptions(), chunk_size=3).ingest([path])
    assert from_values.store.same_as(from_file.store) and from_values.skipped == from_file.skipped == 1
    assert [(o.line, o.element) for o in from_values.origins] == [(o.line, o.element) for o in from_file.origins]
    assert [(e.line, e.description) for e in from_values.errors] == [(e.line, e.description) for e in from_file.errors]
    assert from_values.jsonl == path.read_bytes() and from_file.jsonl is None
    assert from_values.files == ["<documents>"] and from_file.files == [str(path)]
    # Unwrapping never applies to the lines of the virtual file.
    assert list(Ingestor(InputOptions(unwrap_arrays=True)).ingest_documents([[1, 2], 3]).store) == [[1, 2], 3]


def test_an_iterable_that_yields_no_documents_raises_no_documents_error() -> None:
    for empty in ([], iter(()), (value for value in ())):
        with pytest.raises(NoDocumentsError, match="no valid documents were found"):
            Ingestor(InputOptions()).ingest_documents(empty)
    with pytest.raises(NoDocumentsError) as raised:
        Ingestor(InputOptions()).ingest_documents([math.nan])
    assert raised.value.skipped == 1 and raised.value.errors[0].line == 1
