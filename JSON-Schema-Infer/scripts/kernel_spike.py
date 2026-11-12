"""Feasibility spike of the Kernel (task 2): compile the Dafny spike to Python, call it, and time it.

Usage:
    python scripts/kernel_spike.py build     verify and translate kernel/spike/Spike.dfy
    python scripts/kernel_spike.py facts     check the values the stub adapter must carry faithfully
    python scripts/kernel_spike.py bench     documents per second of the compiled checker

Nothing here is imported by later code; the file is deleted with the spike.
"""

from __future__ import annotations

import argparse
import json
import random
import statistics
import subprocess
import sys
import time
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import orjson

REPO_ROOT = Path(__file__).resolve().parent.parent
SPIKE = REPO_ROOT / "kernel" / "spike"
BUILD = SPIKE / "_build"
PACKAGE = "spikegen"

sys.path.insert(0, str(REPO_ROOT / "scripts"))
import verify  # noqa: E402  (the toolchain pin)


def build() -> int:
    toolchain = verify.load_toolchain()
    home = verify.locate_dafny()
    mismatches = verify.check_toolchain(toolchain, home)
    if mismatches:
        print("\n".join(map(str, mismatches)), file=sys.stderr)
        return 1
    dafny = str(home / "dafny")
    options = [*toolchain.dafny_options]
    done = subprocess.run(
        [dafny, "verify", *options, "--resource-limit", str(toolchain.resource_limit), "Spike.dfy"], cwd=SPIKE, check=False
    )
    if done.returncode:
        return done.returncode
    done = subprocess.run(
        [dafny, "translate", toolchain.dafny_target, *options, "--no-verify", "--python-module-name", PACKAGE,
         "--output", str(BUILD / "out" / "Spike"), "Spike.dfy"],
        cwd=SPIKE, check=False,
    )
    if done.returncode:
        return done.returncode
    target = BUILD / PACKAGE
    target.mkdir(parents=True, exist_ok=True)
    for source in sorted((BUILD / "out" / "Spike-py").glob("*.py")):
        if source.name != "__main__.py":
            (target / source.name).write_bytes(source.read_bytes())
    print(f"translated to {target}")
    return 0


# ---------------------------------------------------------------------------
# The stub adapter: Python values <-> the compiled types
# ---------------------------------------------------------------------------


def load():
    sys.path.insert(0, str(BUILD))
    import _dafny
    from spikegen import Spike

    return _dafny, Spike


class Adapter:
    def __init__(self) -> None:
        self.d, self.k = load()

    def string(self, text: str):
        return self.d.SeqWithoutIsStrInference(map(self.d.CodePoint, text))

    def to_json(self, value):
        d, k = self.d, self.k
        if value is None:
            return k.Json_Null()
        if value is True or value is False:
            return k.Json_Bool(value)
        if isinstance(value, int):
            return k.Json_Num(d.BigRational(value, 1))
        if isinstance(value, float):
            return k.Json_Num(d.BigRational(*value.as_integer_ratio()))
        if isinstance(value, str):
            return k.Json_Str(self.string(value))
        if isinstance(value, list):
            return k.Json_Arr(d.SeqWithoutIsStrInference([self.to_json(x) for x in value]))
        if isinstance(value, dict):
            return k.Json_Obj(d.SeqWithoutIsStrInference([(self.string(key), self.to_json(value[key])) for key in sorted(value)]))
        raise TypeError(type(value))

    def from_json(self, value):
        if value.is_Null:
            return None
        if value.is_Bool:
            return value.b
        if value.is_Num:
            n = value.n
            return n.numerator if n.denominator == 1 else n.numerator / n.denominator
        if value.is_Str:
            return "".join(str(c) for c in value.s)
        if value.is_Arr:
            return [self.from_json(x) for x in value.items]
        return {"".join(str(c) for c in key): self.from_json(x) for key, x in value.members}

    def to_schema(self, schema: dict):
        d, k = self.d, self.k
        names = {"null": k.Type_TNull, "boolean": k.Type_TBoolean, "integer": k.Type_TInteger, "number": k.Type_TNumber,
                 "string": k.Type_TString, "array": k.Type_TArray, "object": k.Type_TObject}
        types = k.Option_None()
        if "type" in schema:
            listed = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
            types = k.Option_Some(d.SeqWithoutIsStrInference([names[t]() for t in listed]))
        properties = schema.get("properties", {})
        return k.Schema_Schema(
            types, d.SeqWithoutIsStrInference([(self.string(key), self.to_schema(properties[key])) for key in sorted(properties)])
        )


def facts() -> int:
    adapter = Adapter()
    d, k = adapter.d, adapter.k
    check = k.default__.Check
    failures = []

    def expect(label: str, condition: bool) -> None:
        print(("ok   " if condition else "FAIL ") + label)
        if not condition:
            failures.append(label)

    big = 10**99 + 7
    astral = "a\U0001F600b"
    for label, value in (("astral character", astral), ("100-digit integer", big), ("1.0", 1.0), ("-0.0", -0.0),
                         ("0.1 (exact binary64 value)", 0.1), ("nested", {"k": [1, "x", None, True, {"z": 2.5}]})):
        back = adapter.from_json(adapter.to_json(value))
        expect(f"round trip of {label}: {back!r}", back == value and (not isinstance(value, float) or True))
    expect("an astral character is one element of the string", len(adapter.to_json(astral).s) == 3)
    expect("real is an exact rational: 0.1 is 3602879701896397/36028797018963968",
           adapter.to_json(0.1).n == d.BigRational(3602879701896397, 36028797018963968))
    expect("1.0 and 1 are the same number", adapter.to_json(1.0) == adapter.to_json(1))
    expect("-0.0 is 0", adapter.to_json(-0.0) == adapter.to_json(0))
    integer = adapter.to_schema({"type": "integer"})
    expect("integer accepts 1.0, the 100-digit integer, and -0.0",
           all(check(integer, adapter.to_json(v)) for v in (1.0, big, -0.0)))
    expect("integer rejects 1.5 and a string", not check(integer, adapter.to_json(1.5)) and not check(integer, adapter.to_json("1")))
    schema = adapter.to_schema({"type": "object", "properties": {"a": {"type": "string"}, "b": {"type": ["integer", "null"]}}})
    expect("properties: accepted", check(schema, adapter.to_json({"a": "x", "b": None, "c": [1]})))
    expect("properties: rejected", not check(schema, adapter.to_json({"a": 1})))
    wide = {f"k{i}": i for i in range(5000)}
    wide_schema = adapter.to_schema({"type": "object", "properties": {key: {"type": "integer"} for key in list(wide)[:50]}})
    expect("an object with 5,000 members is checked without deep recursion", check(wide_schema, adapter.to_json(wide)))
    return 1 if failures else 0


# ---------------------------------------------------------------------------
# The measurement
# ---------------------------------------------------------------------------

DEPTH = 10
WORDS = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet"]


def make_document(rng: random.Random) -> dict:
    """One document of the 29.6 shape: about 1.5 KB, a few hundred distinct Paths over the collection, depth 10."""
    doc: dict = {
        "id": rng.randrange(10**9),
        "name": " ".join(rng.choice(WORDS) for _ in range(3)),
        "active": rng.random() < 0.5,
        "score": round(rng.random() * 100, 3),
        "note": None if rng.random() < 0.3 else rng.choice(WORDS),
        "tags": [rng.choice(WORDS) for _ in range(rng.randrange(1, 6))],
        "items": [
            {"sku": f"{rng.choice(WORDS)}-{rng.randrange(1000)}", "qty": rng.randrange(1, 20), "price": round(rng.random() * 50, 2),
             "attrs": {"color": rng.choice(WORDS), "size": rng.randrange(1, 50)}}
            for _ in range(rng.randrange(2, 7))
        ],
    }
    for i in range(20):
        doc[f"field_{i:02d}"] = rng.choice(WORDS) + str(rng.randrange(10**6)) if i % 2 else rng.randrange(10**6)
    node = doc
    for level in range(DEPTH - 1):
        node[f"level_{level}"] = {"n": level, "label": rng.choice(WORDS), "ratio": rng.random()}
        node = node[f"level_{level}"]
    return doc


def collection_schema() -> dict:
    """The `type` and `properties` schema that describes :func:`make_document`, written out by hand."""
    string, integer, number = {"type": "string"}, {"type": "integer"}, {"type": "number"}
    item = {"type": "object", "properties": {
        "sku": string, "qty": integer, "price": number,
        "attrs": {"type": "object", "properties": {"color": string, "size": integer}}}}
    properties: dict = {
        "id": integer, "name": string, "active": {"type": "boolean"}, "score": number,
        "note": {"type": ["string", "null"]}, "tags": {"type": "array"}, "items": {"type": "array"},
    }
    for i in range(20):
        properties[f"field_{i:02d}"] = string if i % 2 else integer
    root = {"type": "object", "properties": properties}
    node = root
    for level in range(DEPTH - 1):
        child = {"type": "object", "properties": {"n": integer, "label": string, "ratio": number}}
        node["properties"][f"level_{level}"] = child
        node = child
    # arrays' elements are not reachable with `type` and `properties` alone; `item` documents the element shape
    del item
    return root


def write_collection(path: Path, count: int, seed: int) -> None:
    rng = random.Random(seed)
    with open(path, "wb") as handle:
        for _ in range(count):
            handle.write(orjson.dumps(make_document(rng)) + b"\n")


def _time_chunk(args: tuple[list[bytes], str]) -> tuple[float, float, float, int]:
    lines, schema_text = args
    adapter = Adapter()
    schema = adapter.to_schema(json.loads(schema_text))
    check = adapter.k.default__.Check
    t0 = time.perf_counter()
    parsed = [orjson.loads(line) for line in lines]
    t1 = time.perf_counter()
    converted = [adapter.to_json(doc) for doc in parsed]
    t2 = time.perf_counter()
    accepted = sum(1 for value in converted if check(schema, value))
    t3 = time.perf_counter()
    return t1 - t0, t2 - t1, t3 - t2, accepted


def bench(count: int, workers: int, chunk: int, repeats: int, seed: int) -> int:
    data = BUILD / f"collection-{count}-{seed}.jsonl"
    if not data.exists():
        write_collection(data, count, seed)
    lines = data.read_bytes().splitlines()
    size = sum(map(len, lines)) / len(lines)
    schemas = {"full (nested properties to depth 10)": collection_schema(), "root type only": {"type": "object"}}
    print(f"collection: {len(lines)} documents, mean {size:.0f} bytes, seed {seed}")
    chunks = [lines[i:i + chunk] for i in range(0, len(lines), chunk)]
    results: dict[str, dict] = {}
    for label, schema in schemas.items():
        text = json.dumps(schema)
        single, wall = [], []
        for _ in range(repeats):
            parts = [_time_chunk((c, text)) for c in chunks]
            assert sum(p[3] for p in parts) == len(lines), "the schema must accept every generated document"
            single.append(tuple(sum(p[i] for p in parts) for i in range(3)))
            with ProcessPoolExecutor(max_workers=workers) as pool:
                start = time.perf_counter()
                done = list(pool.map(_time_chunk, [(c, text) for c in chunks]))
                wall.append(time.perf_counter() - start)
            assert sum(p[3] for p in done) == len(lines)
        parse, convert, check = (statistics.median(s[i] for s in single) for i in range(3))
        n = len(lines)
        results[label] = {
            "parse_docs_per_s": n / parse, "convert_docs_per_s": n / convert, "check_docs_per_s": n / check,
            "one_process_docs_per_s": n / (parse + convert + check),
            f"{workers}_workers_docs_per_s": n / statistics.median(wall),
            "seconds_one_process": parse + convert + check, f"seconds_{workers}_workers": statistics.median(wall),
        }
        print(f"\nschema: {label} (median of {repeats})")
        for key, value in results[label].items():
            print(f"  {key:28s} {value:12.1f}")
    full, root = results["full (nested properties to depth 10)"], results["root type only"]
    print(f"\ncheck cost, nested depth-10 schema over root type only: {root['check_docs_per_s'] / full['check_docs_per_s']:.1f}x")
    (BUILD / "bench.json").write_text(json.dumps({"documents": len(lines), "mean_bytes": size, "results": results}, indent=1))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build")
    commands.add_parser("facts")
    b = commands.add_parser("bench")
    b.add_argument("--documents", type=int, default=100_000)
    b.add_argument("--workers", type=int, default=8)
    b.add_argument("--chunk", type=int, default=2_000)
    b.add_argument("--repeats", type=int, default=3)
    b.add_argument("--seed", type=int, default=0)
    args = parser.parse_args()
    if args.command == "build":
        return build()
    if args.command == "facts":
        return facts()
    return bench(args.documents, args.workers, args.chunk, args.repeats, args.seed)


if __name__ == "__main__":
    sys.exit(main())
