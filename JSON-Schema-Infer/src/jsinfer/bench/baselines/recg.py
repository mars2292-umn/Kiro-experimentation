"""ReCG as a system of the benchmark: a reimplementation, and the adapter (Requirements 34.1, 34.6, 34.10, 34.11).

``recg_infer`` is a reimplementation after the published ReCG algorithm, and
every output names it as one: the label of the system is "ReCG
(reimplementation)". When the benchmark configuration gives the command of
the official implementation, the adapter runs that instead, with the label
"ReCG".

The reimplementation
    The document tree is processed from the deepest level upward: the schema
    of a value is made from the schemas of its parts. At one Path the
    instances are told apart by kind (null, boolean, number, string, array,
    object). The objects are clustered by structure: two objects are of one
    structure when they hold the same keys with values of the same kinds.
    Clusters are merged, greedily, while that lowers a description length
    that counts the keys of a cluster and the presence of each optional key
    in each object. Then the candidates are generated,

    - a Record: the keys of all the objects as ``properties``, those every
      object holds as ``required``, and no other key allowed;
    - a Map: one schema for the value of every key;
    - a union: one Record per cluster, under ``anyOf``,

    and the one with the lowest two-part description length is kept: the
    bits of the schema, then the bits of the instances given the schema.
    Candidates of equal length are told apart by a draw from the seed.

    It shares nothing with the Inferrer: the cost function and the data
    structures are its own, and the documents are read with the standard
    library. Every document it reads is valid against the schema it
    returns.

The adapter
    ``baselines.recg`` in ``bench.toml`` may give ``command``, a list of
    arguments in which ``{input}`` stands for the file of documents and
    ``{output}`` for the file the schema is written to, ``draft`` (of an
    output without ``$schema``), ``release`` (the version or commit
    identifier) and ``runtime`` (the version of what executes it). The
    command is run in its own process group under the limit of a run, and is
    unavailable when its program cannot be found. Without ``command`` the
    reimplementation runs, as ``python -m jsinfer.bench.baselines.recg DOCS
    OUT SEED`` in a child process, like every other system.
"""

from __future__ import annotations

import json
import math
import os
import platform
import random
import shutil
import sys
from collections.abc import Sequence
from pathlib import Path
from typing import Any, Final

OFFICIAL_LABEL: Final = "ReCG"
REIMPLEMENTATION_LABEL: Final = "ReCG (reimplementation)"
MODULE: Final = "jsinfer.bench.baselines.recg"
VERSION: Final = "reimplementation-1"
SCHEMA_FILE: Final = "schema.json"
INPUT, OUTPUT = "{input}", "{output}"
DRAFT_2020_12: Final = "https://json-schema.org/draft/2020-12/schema"

MAX_CLUSTERS: Final = 24
"""The structures of one Path that are clustered one by one; the rarer ones start as one cluster."""

# The description length, in bits.
_NODE_BITS: Final = 3.0  # which of the kinds of schema a node is
_CHARACTER_BITS: Final = 8.0
_KINDS: Final = ("null", "boolean", "integer", "number", "string", "array", "object")


# ---------------------------------------------------------------------------
# The reimplementation
# ---------------------------------------------------------------------------


def _kind(value: Any) -> str:
    if value is None:
        return "null"
    if isinstance(value, bool):
        return "boolean"
    if isinstance(value, int):
        return "integer"
    if isinstance(value, float):
        return "integer" if value.is_integer() else "number"
    if isinstance(value, str):
        return "string"
    return "array" if isinstance(value, list) else "object"


def _name_bits(name: str) -> float:
    return _CHARACTER_BITS * (len(name) + 1)


def _count_bits(count: int) -> float:
    """The bits of a count that is not known in advance."""
    return 2.0 * math.log2(count + 1) + 1.0


def _scalar_bits(value: Any) -> float:
    if value is None:
        return 0.0
    if isinstance(value, bool):
        return 1.0
    if isinstance(value, str):
        return _name_bits(value)
    return 64.0 if isinstance(value, float) and not value.is_integer() else _count_bits(abs(int(value))) + 1.0


class _Generalizer:
    """One run: the seed's stream, and the schema and the data bits of a list of instances."""

    def __init__(self, seed: int) -> None:
        self.random = random.Random(seed)  # noqa: S311 - a seeded tie-break, no secret

    def pick(self, candidates: list[tuple[float, dict[str, Any], float]]) -> tuple[dict[str, Any], float]:
        """The candidate of the lowest description length; among equal ones, the seed's draw."""
        least = min(total for total, _, _ in candidates)
        tied = [one for one in candidates if one[0] == least]
        _, schema, bits = tied[self.random.randrange(len(tied))] if len(tied) > 1 else tied[0]
        return schema, bits

    def schema_bits(self, schema: dict[str, Any]) -> float:
        bits = _NODE_BITS
        for name, child in schema.get("properties", {}).items():
            bits += _name_bits(name) + 1.0 + self.schema_bits(child)
        for keyword in ("additionalProperties", "items"):
            if isinstance(schema.get(keyword), dict):
                bits += self.schema_bits(schema[keyword])
        for child in schema.get("anyOf", ()):
            bits += self.schema_bits(child)
        return bits

    def generalize(self, values: list[Any]) -> tuple[dict[str, Any], float]:
        """The schema of the instances at one Path, and the bits of the instances given it."""
        by_kind: dict[str, list[Any]] = {}
        for value in values:
            by_kind.setdefault(_kind(value), []).append(value)
        if "number" in by_kind and "integer" in by_kind:  # every integer is a number
            by_kind["number"] += by_kind.pop("integer")
        branches: list[tuple[dict[str, Any], float]] = []
        for kind in _KINDS:
            held = by_kind.get(kind)
            if not held:
                continue
            if kind == "array":
                branches.append(self.arrays(held))
            elif kind == "object":
                branches.append(self.objects(held))
            else:
                branches.append(({"type": kind}, math.fsum(map(_scalar_bits, held))))
        if not branches:
            return {}, 0.0
        if len(branches) == 1:
            return branches[0]
        choice = len(values) * math.log2(len(branches))
        return {"anyOf": [schema for schema, _ in branches]}, choice + math.fsum(bits for _, bits in branches)

    def arrays(self, arrays: list[list[Any]]) -> tuple[dict[str, Any], float]:
        elements = [element for array in arrays for element in array]
        lengths = math.fsum(_count_bits(len(array)) for array in arrays)
        if not elements:
            return {"type": "array"}, lengths
        schema, bits = self.generalize(elements)
        return {"type": "array", "items": schema}, lengths + bits

    # -- objects ---------------------------------------------------------

    def record(self, objects: list[dict[str, Any]]) -> tuple[dict[str, Any], float]:
        keys = sorted({key for held in objects for key in held})
        required = [key for key in keys if all(key in held for held in objects)]
        properties: dict[str, Any] = {}
        bits = float(len(objects) * (len(keys) - len(required)))  # one bit per optional key and object
        for key in keys:
            properties[key], below = self.generalize([held[key] for held in objects if key in held])
            bits += below
        schema: dict[str, Any] = {"type": "object", "properties": properties, "additionalProperties": False}
        if required:
            schema["required"] = required
        return schema, bits

    def map(self, objects: list[dict[str, Any]]) -> tuple[dict[str, Any], float]:
        bits = math.fsum(_count_bits(len(held)) + math.fsum(map(_name_bits, held)) for held in objects)
        values = [value for held in objects for value in held.values()]
        if not values:
            return {"type": "object"}, bits
        schema, below = self.generalize(values)
        return {"type": "object", "additionalProperties": schema}, bits + below

    def clusters(self, objects: list[dict[str, Any]]) -> list[list[dict[str, Any]]]:
        """The objects clustered by structure, clusters merged while the keys and their presence take fewer bits."""
        by_structure: dict[tuple[tuple[str, str], ...], list[dict[str, Any]]] = {}
        for held in objects:
            by_structure.setdefault(tuple(sorted((key, _kind(value)) for key, value in held.items())), []).append(held)
        ordered = sorted(by_structure.items(), key=lambda entry: (-len(entry[1]), entry[0]))
        found = [members for _, members in ordered[: MAX_CLUSTERS - 1]]
        rest = [held for _, members in ordered[MAX_CLUSTERS - 1 :] for held in members]
        if rest:
            found.append(rest)

        def cost(members: list[dict[str, Any]]) -> float:
            counts: dict[str, int] = {}
            for held in members:
                for key in held:
                    counts[key] = counts.get(key, 0) + 1
            optional = sum(count < len(members) for count in counts.values())
            return _NODE_BITS + math.fsum(_name_bits(key) + 1.0 for key in counts) + len(members) * optional

        def total(costs: list[float]) -> float:
            return math.fsum(costs) + (len(objects) * math.log2(len(costs)) if len(costs) > 1 else 0.0)

        costs = [cost(members) for members in found]
        while len(found) > 1:
            best: tuple[float, int, int, float] | None = None
            for a in range(len(found)):
                for b in range(a + 1, len(found)):
                    merged = cost(found[a] + found[b])
                    after = total([one for at, one in enumerate(costs) if at not in (a, b)] + [merged])
                    if best is None or after < best[0]:
                        best = (after, a, b, merged)
            if best is None or best[0] >= total(costs):
                break
            _, a, b, merged = best
            found[a], costs[a] = found[a] + found[b], merged
            del found[b], costs[b]
        return found

    def objects(self, objects: list[dict[str, Any]]) -> tuple[dict[str, Any], float]:
        candidates = [self.record(objects), self.map(objects)]
        clusters = self.clusters(objects)
        if len(clusters) > 1:
            records = [self.record(members) for members in clusters]
            choice = len(objects) * math.log2(len(records))
            candidates.append(({"anyOf": [schema for schema, _ in records]}, choice + math.fsum(bits for _, bits in records)))
        return self.pick([(self.schema_bits(schema) + bits, schema, bits) for schema, bits in candidates])


def recg_infer(docs: Sequence[Any], seed: int) -> dict[str, Any]:
    """The draft 2020-12 schema the reimplementation gives for a Document_Collection; the same for the same seed."""
    schema, _ = _Generalizer(seed).generalize(list(docs))
    return {"$schema": DRAFT_2020_12, **schema}


def schema_bytes(schema: Any) -> bytes:
    return (json.dumps(schema, ensure_ascii=False, sort_keys=True, indent=1) + "\n").encode("utf-8")


def _refuse_constant(name: str) -> Any:
    raise ValueError(f"{name} is not a JSON value")


def read_documents(path: str | os.PathLike[str]) -> list[Any]:
    """The documents of a newline-delimited file, read with the standard library."""
    with open(path, encoding="utf-8") as source:
        return [json.loads(line, parse_constant=_refuse_constant) for line in source if line.strip()]


def main(argv: Sequence[str] | None = None) -> int:
    """Write the schema of the documents in one file to another."""
    arguments = list(sys.argv[1:] if argv is None else argv)
    if len(arguments) != 3 or not arguments[2].isdigit():  # noqa: PLR2004
        print(f"usage: python -m {MODULE} DOCUMENTS SCHEMA SEED", file=sys.stderr)
        return 2
    Path(arguments[1]).write_bytes(schema_bytes(recg_infer(read_documents(arguments[0]), int(arguments[2]))))
    return 0


# ---------------------------------------------------------------------------
# The adapter
# ---------------------------------------------------------------------------


def _adapter_parts() -> Any:
    # Imported here, so that the child process that runs the reimplementation loads nothing of the harness.
    from jsinfer.bench.baselines import base, naive
    from jsinfer.bench.measure import run_measured

    return base, naive, run_measured


class RecgAdapter:
    """ReCG: the official command when one is configured, the reimplementation otherwise."""

    name = "recg"

    def __init__(self, settings: Any, seed: int) -> None:
        self.command: tuple[str, ...] = tuple(getattr(settings, "command", ()) or ())
        self.official = bool(self.command)
        self.label = OFFICIAL_LABEL if self.official else REIMPLEMENTATION_LABEL
        self.draft: str | None = getattr(settings, "draft", None)  # of an output without `$schema`; the harness's default without it
        self.release: str | None = getattr(settings, "release", None)
        self.runtime: str | None = getattr(settings, "runtime", None)
        self.seed = seed

    def available(self) -> Any:
        base, _, _ = _adapter_parts()
        if not self.official:
            return base.AVAILABLE
        program = self.command[0]
        if shutil.which(program) is None:
            return base.unavailable(f"the program of the ReCG command cannot be started: {program!r} is no executable file and no command on the search path")
        return base.AVAILABLE

    def arguments(self, docs_jsonl: str = "<documents>", schema: str = "<schema>") -> tuple[str, ...]:
        if self.official:
            return tuple(part.replace(INPUT, docs_jsonl).replace(OUTPUT, schema) for part in self.command)
        return ("-m", MODULE, docs_jsonl, schema, str(self.seed))

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> Any:
        base, naive, run_measured = _adapter_parts()
        out.mkdir(parents=True, exist_ok=True)
        written = out / SCHEMA_FILE
        written.unlink(missing_ok=True)
        arguments = self.arguments(str(docs_jsonl), str(written))
        if self.official:
            measured = run_measured(list(arguments), timeout_s)
        else:
            measured = run_measured([sys.executable, *arguments], timeout_s, env=naive.child_environment())
        raw = naive.read_schema(written)
        return base.outcome_of(measured, raw, timeout_s, self.draft) if self.draft else base.outcome_of(measured, raw, timeout_s)

    def describe(self) -> Any:
        """The version or commit identifier, every argument and option, and the runtime that executes the system."""
        base, _, _ = _adapter_parts()
        if self.official:
            options = {"command": list(self.command), "output_draft": self.draft, "release": self.release, "runtime": self.runtime}
            return base.BaselineInfo(self.release or "unknown version", self.arguments(), options, self.runtime or "not recorded (baselines.recg.runtime)")
        options = {"implementation": "reimplementation", "random_seed": self.seed, "max_clusters": MAX_CLUSTERS}
        return base.BaselineInfo(VERSION, self.arguments(), options, f"CPython {platform.python_version()}")


if __name__ == "__main__":
    sys.exit(main())
