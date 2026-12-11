"""Property 2: parsing fidelity (Requirements 1.4, 1.6).

A JSON value is written as UTF-8, with or without one leading byte order
mark, with or without non-ASCII characters escaped, as a ``.json`` file and
as a line of a ``.jsonl`` file. Ingestion must give back a value equal to
the original, type for type, with every integer exact, whichever parser read
it, and the same holds for the value read from the stored document.

Values the Ingestor declares parse failures are outside the strategy: Python
floats never overflow a double, and the strings hold no surrogate.
"""

from __future__ import annotations

import json
import math
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config.run_config import InputOptions
from jsinfer.io.ingest import Ingestor, parse_document
from tests.strategies import json_values

BOM = b"\xef\xbb\xbf"


def identical(a: Any, b: Any) -> bool:
    """Equal with equal types at every depth, and the same sign of zero: ``1`` is neither ``True`` nor ``1.0``."""
    if type(a) is not type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(identical(x, y) for x, y in zip(a, b, strict=True))
    if isinstance(a, dict):
        return list(a) == list(b) and all(identical(a[key], b[key]) for key in a)
    if isinstance(a, float):
        return a == b and math.copysign(1, a) == math.copysign(1, b)
    return a == b


# Feature: json-schema-inference, Property 2: Parsing fidelity
@given(value=json_values(), bom=st.booleans(), ensure_ascii=st.booleans(), indent=st.sampled_from([None, 2]), others=st.lists(json_values(max_leaves=3, max_depth=2), max_size=2))
def test_parsing_fidelity(value: Any, bom: bool, ensure_ascii: bool, indent: int | None, others: list[Any]) -> None:
    text = json.dumps(value, ensure_ascii=ensure_ascii, indent=indent).encode("utf-8")
    line = json.dumps(value, ensure_ascii=ensure_ascii).encode("utf-8")
    prefix = BOM if bom else b""

    parsed, parser = parse_document(prefix + text)
    assert identical(parsed, value) and parser in ("orjson", "stdlib")

    with tempfile.TemporaryDirectory(prefix="jsinfer-p2-") as scratch:
        root = Path(scratch)
        (root / "a.json").write_bytes(prefix + text)
        before = [json.dumps(other).encode("utf-8") for other in others]
        (root / "b.jsonl").write_bytes(b"".join(entry + b"\n" for entry in [*before, prefix + line]))
        result = Ingestor(InputOptions(), chunk_size=2).ingest([root])

    assert result.errors == [] and result.skipped == 0 and len(result.store) == len(others) + 2
    assert identical(result.store[0], value)  # the .json file
    assert identical(result.store[len(result.store) - 1], value)  # the .jsonl line, after the other lines
    for index, other in enumerate(others, start=1):
        assert identical(result.store[index], other)
    assert result.origins[0].source == "a.json" and result.origins[-1].line == len(others) + 1
