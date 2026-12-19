"""The JSONoid Baseline_Adapter (Requirements 34.1, 34.5, 34.6, 34.8, 34.11, 34.12).

A run is ``java -jar jsonoid.jar --random-seed S DOCS -w OUT`` through
``run_measured``, with JSONoid's default property set and equivalence
relation unless the configuration passes arguments. The jar is pinned in the
benchmark configuration by its release and its SHA-256; it is no Python
package and is not in the lock file.

JSONoid is unavailable, with the reason, when no jar is configured, the jar
is missing, its SHA-256 is not pinned or differs from the pin, or no Java
runtime starts.

A configured variant, with further arguments (another property set or
equivalence relation), is a system of its own: ``jsonoid-<variant>``.

One repair is made to JSONoid's output, and to that of no other system: an
``items`` keyword whose value is an empty array is removed, and the JSON
Pointer of each removal is recorded with the run. JSONoid writes it beside
``maxItems: 0`` for an array it only saw empty. It constrains no array in any
draft, and from draft 2019-09 on the meta-schema refuses it.
"""

from __future__ import annotations

import hashlib
import json
import subprocess
from dataclasses import replace
from pathlib import Path
from typing import Any, Final

from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineInfo, Failure, RunOutcome, Schema, outcome_of, unavailable
from jsinfer.bench.baselines.naive import read_schema
from jsinfer.bench.measure import run_measured
from jsinfer.bench.runner import JSONOID, BaselineSettings
from jsinfer.core.determinism import code_point_sorted
from jsinfer.core.schema_model import join_pointer
from jsinfer.io.validator import DEFAULT_DRAFT

SCHEMA_FILE: Final = "schema.json"
JAVA: Final = "java"
PROBE_TIMEOUT_S: Final = 60.0

# Where a schema document of any draft holds subschemas.
_ONE: Final = (
    "additionalProperties", "propertyNames", "items", "contains", "not", "if", "then", "else", "additionalItems", "unevaluatedItems",
    "unevaluatedProperties", "contentSchema",
)  # fmt: skip
_MANY: Final = ("prefixItems", "anyOf", "oneOf", "allOf", "items")
_NAMED: Final = ("properties", "patternProperties", "$defs", "definitions", "dependentSchemas", "dependencies")


def remove_empty_items(document: Any) -> tuple[Any, list[str]]:
    """A copy of a schema document without each ``items`` whose value is an empty array, and the pointers of those removed."""
    removed: list[str] = []

    def visit(schema: Any, pointer: str) -> Any:
        if not isinstance(schema, dict):
            return schema
        kept: dict[str, Any] = {}
        for keyword, value in schema.items():
            here = join_pointer(pointer, keyword)
            if keyword == "items" and value == [] and isinstance(value, list):
                removed.append(here)
            elif keyword in _MANY and isinstance(value, list):
                kept[keyword] = [visit(member, join_pointer(here, index)) for index, member in enumerate(value)]
            elif keyword in _ONE and isinstance(value, dict):
                kept[keyword] = visit(value, here)
            elif keyword in _NAMED and isinstance(value, dict):
                kept[keyword] = {name: visit(member, join_pointer(here, name)) for name, member in value.items()}
            else:
                kept[keyword] = value
        return kept

    return visit(document, ""), code_point_sorted(removed)


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as held:
        for block in iter(lambda: held.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def java_version(java: str) -> str:
    """What ``java -version`` says of the runtime, as one line. ``OSError`` or ``ValueError`` when none starts."""
    try:
        found = subprocess.run([java, "-version"], capture_output=True, stdin=subprocess.DEVNULL, timeout=PROBE_TIMEOUT_S, check=False)  # noqa: S603
    except subprocess.TimeoutExpired:
        raise ValueError(f"{java} -version did not return in {PROBE_TIMEOUT_S:g} s") from None
    lines = [line.strip() for line in (found.stderr + found.stdout).decode("utf-8", errors="replace").splitlines() if line.strip()]
    if found.returncode != 0:
        raise ValueError(f"{java} -version exited with status {found.returncode}: {' '.join(lines)[:300]}")
    return "; ".join(lines)


class JsonoidAdapter:
    """JSONoid, or one configured variant of it."""

    def __init__(self, settings: BaselineSettings, seed: int, *, name: str = JSONOID, label: str = "JSONoid", extra_args: tuple[str, ...] = ()) -> None:
        self.name, self.label = name, label
        self.jar, self.sha256, self.release = settings.jar, settings.sha256, settings.release
        self.java = settings.java or JAVA
        self.draft = settings.draft or DEFAULT_DRAFT
        self.seed = seed
        self.args = (*settings.args, *extra_args)
        self._runtime: str | None = None

    def available(self) -> Availability:
        if self.jar is None:
            return unavailable("no JSONoid jar is configured (baselines.jsonoid.jar)")
        if not self.jar.is_file():
            return unavailable(f"the JSONoid jar {self.jar} is missing")
        if self.sha256 is None:
            return unavailable("the JSONoid jar is not pinned by its SHA-256 (baselines.jsonoid.sha256)")
        try:
            found = file_sha256(self.jar)
        except OSError as error:
            return unavailable(f"the JSONoid jar {self.jar} cannot be read: {error}")
        if found != self.sha256:
            return unavailable(f"the SHA-256 of the JSONoid jar {self.jar} is {found}, not the pinned {self.sha256}")
        try:
            self._runtime = java_version(self.java)
        except (OSError, ValueError) as error:
            return unavailable(f"no Java runtime starts: {error}")
        return AVAILABLE

    def arguments(self, docs_jsonl: str = "<documents>", schema: str = "<schema>") -> tuple[str, ...]:
        return ("-jar", str(self.jar), "--random-seed", str(self.seed), *self.args, docs_jsonl, "-w", schema)

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        out.mkdir(parents=True, exist_ok=True)
        written = out / SCHEMA_FILE
        written.unlink(missing_ok=True)
        measured = run_measured([self.java, *self.arguments(str(docs_jsonl), str(written))], timeout_s)
        return accept_jsonoid(measured, read_schema(written), timeout_s, self.draft)

    def describe(self) -> BaselineInfo:
        """The jar's release and digest, every argument passed, and the Java runtime version."""
        if self._runtime is None:
            try:
                self._runtime = java_version(self.java)
            except (OSError, ValueError) as error:
                self._runtime = f"unknown ({error})"
        options = {"release": self.release, "sha256": self.sha256, "java": self.java, "output_draft": self.draft, "random_seed": self.seed}
        return BaselineInfo(f"{self.release or 'unknown release'} (sha256 {self.sha256})", self.arguments(), options, self._runtime)


def accept_jsonoid(measured: Any, raw: bytes | None, timeout_s: float, draft: str = DEFAULT_DRAFT) -> RunOutcome:
    """The outcome of a JSONoid run: its output with each empty ``items`` removed, then judged as any system's."""
    repairs: list[str] = []
    returned: Any = None
    if raw is not None and not measured.timed_out and measured.status == 0:
        try:
            returned = json.loads(raw)
        except (ValueError, RecursionError):
            returned = None  # what does not parse is refused below, as it was written
        else:
            repaired, repairs = remove_empty_items(returned)
            if repairs:
                raw = json.dumps(repaired, ensure_ascii=False).encode("utf-8")
    outcome = outcome_of(measured, raw, timeout_s, draft)
    if isinstance(outcome, Schema):
        return replace(outcome, returned=returned, repairs=tuple(repairs))
    return replace(outcome, repairs=tuple(repairs)) if isinstance(outcome, Failure) else outcome


def jsonoid_adapters(settings: BaselineSettings, seed: int) -> list[JsonoidAdapter]:
    """JSONoid and each configured variant, every one a system with its own name, label and arguments."""
    found = [JsonoidAdapter(settings, seed)]
    for variant in settings.variants:
        label = variant.label or f"JSONoid ({variant.name})"
        found.append(JsonoidAdapter(settings, seed, name=f"{JSONOID}-{variant.name}", label=label, extra_args=variant.args))
    return found
