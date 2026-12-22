"""The Baseline_Adapter protocol and the acceptance of what a system returns (Requirements 34.1, 34.5, 34.6, 34.8, 34.11, 31.13).

A Baseline_Adapter takes a Document_Collection, as the path of a
newline-delimited file, and gives one outcome: a schema, a timeout, or a
failure. The Inferrer is run through an adapter too, so that every system is
started, limited and measured the same way.

``accept_output`` decides what the bytes a system wrote are worth:

1. They must parse as one JSON document. Otherwise: *invalid output*.
2. The draft is the one ``$schema`` declares, or the output draft of the
   Baseline's configuration when there is no ``$schema``. A ``$schema`` that
   names no supported draft is *invalid output*.
3. The document must be valid against the meta-schema of that draft.
   Otherwise: *invalid output*.
4. A schema of draft-04, draft-06, draft-07 or draft 2019-09 is translated
   to draft 2020-12 by the Schema_Loader and written again from the model.
   Every metric uses that schema. The record keeps the source draft, each
   keyword the translation rewrote, and each construct the Schema_Loader
   reports as unsupported, which the translated schema does not hold.
   A draft 2020-12 schema is evaluated as it was returned; it is loaded only
   to record what the Schema_Loader does not support.
5. The Validator must compile the returned schema under its draft, and the
   schema to be evaluated. Otherwise: *unloadable schema*, which is also the
   kind when a schema of an older draft cannot be loaded for translation.

The failure kinds are ``FAILURE_KINDS``. A failure carries the exit status
and the captured error output of the run (34.8).
"""

from __future__ import annotations

import json
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Final, Protocol, runtime_checkable

from jsinfer.bench.measure import Measured
from jsinfer.core.schema_model import node_to_document
from jsinfer.io.load import SchemaLoadError, load_schema, translation_log
from jsinfer.io.validator import DEFAULT_DRAFT, DRAFTS, META_SCHEMAS, CompileError, Validator, declared_draft

ERROR_EXIT: Final = "error exit"
TIMEOUT: Final = "timeout"
NO_SCHEMA: Final = "no schema"
INVALID_OUTPUT: Final = "invalid output"
UNLOADABLE_SCHEMA: Final = "unloadable schema"
CERTIFICATION_FAILED: Final = "certification failed"
FAILURE_KINDS: Final = (ERROR_EXIT, TIMEOUT, NO_SCHEMA, INVALID_OUTPUT, UNLOADABLE_SCHEMA, CERTIFICATION_FAILED)
"""Every way a run can end without a schema to evaluate (31.13)."""


@dataclass(frozen=True)
class Availability:
    """Whether a system can be started, and why not (34.6)."""

    available: bool
    reason: str = ""

    def __post_init__(self) -> None:
        if self.available == bool(self.reason):
            raise ValueError("an unavailable system has a reason, and an available one has none")


AVAILABLE: Final = Availability(True)


def unavailable(reason: str) -> Availability:
    return Availability(False, reason)


@dataclass(frozen=True)
class BaselineInfo:
    """What is recorded with every result of a system (34.11)."""

    version: str
    """The version or commit identifier of the system."""
    arguments: tuple[str, ...]
    """Every command-line argument the adapter passes."""
    options: Mapping[str, Any]
    """Every configuration option the adapter sets."""
    runtime: str
    """The version of the language runtime that executes the system."""


@dataclass(frozen=True)
class Translation:
    """How a returned schema became the schema that is evaluated (34.5)."""

    source_draft: str
    draft_from_configuration: bool
    """The schema had no ``$schema``, and the draft is the output draft of the Baseline's configuration."""
    translated: tuple[tuple[str, str, str], ...] = ()
    """Each keyword rewritten: the keyword, its pointer in the returned schema, its pointer in the evaluated one."""
    unsupported: tuple[tuple[str, str], ...] = ()
    """Each construct the Schema_Loader reports as unsupported: the pointer and the keyword."""
    not_loaded: str = ""
    """Why the Schema_Loader could not read a draft 2020-12 schema; its unsupported constructs are then not known."""


@dataclass(frozen=True)
class Measurement:
    """The cost of a run (34.3, 35.7)."""

    seconds: float
    peak_rss_mb: float


CERTIFIED: Final = "certified"
CERTIFICATION_FAILED_STATE: Final = "failed"
CERTIFICATION_SKIPPED: Final = "skipped"
NOT_CHECKED: Final = "not checked"


@dataclass(frozen=True)
class Certification:
    """What the check of a run's Certificate gave (Requirement 38.7); stored with the run's result."""

    state: str
    """``certified``, ``failed`` or ``skipped``."""
    documents: int = 0
    """The documents checked, for a certified run; the documents of the collection, for a skipped one."""
    schemas: int = 0
    verdict_differences: int | str = NOT_CHECKED
    """Between the Validator and the Kernel; ``not checked`` when the cross-check did not run, which is not 0."""
    seconds: float = 0.0
    """The wall-clock seconds of the check, which are no part of the run's runtime."""
    cause: str = ""
    """For a failed run, the cause ``certify`` reports."""
    detail: str = ""
    """For a failed run what was found, and for a skipped one why."""


@dataclass(frozen=True)
class Schema:
    """A run that returned a schema the benchmark can evaluate."""

    schema: Any
    """The draft 2020-12 schema every metric uses."""
    returned: Any
    """The document as the system wrote it."""
    translation: Translation
    measurement: Measurement | None = None
    certification: Certification | None = None
    repairs: tuple[str, ...] = ()
    """The JSON Pointers of what an adapter removed from the output before it was checked (34.12)."""
    explanation: Any = None
    """The run's explanation file as a parsed document, when the system writes one: the Confidence of each Constraint (35.6)."""


@dataclass(frozen=True)
class Timeout:
    """A run that was ended at the time limit (34.7)."""

    timeout_s: float
    stderr: str = ""
    measurement: Measurement | None = None


@dataclass(frozen=True)
class Failure:
    """A run that ended without a schema to evaluate (34.8, 31.13)."""

    kind: str
    detail: str
    exit_status: int | None = None
    stderr: str = ""
    measurement: Measurement | None = field(default=None)
    certification: Certification | None = None
    repairs: tuple[str, ...] = ()

    def __post_init__(self) -> None:
        if self.kind not in FAILURE_KINDS or self.kind == TIMEOUT:
            raise ValueError(f"{self.kind!r} is not a failure kind of a run that returned")


RunOutcome = Schema | Timeout | Failure


def failure_kind(outcome: RunOutcome) -> str | None:
    """The failure kind recorded for a run, ``None`` for one that returned a schema."""
    if isinstance(outcome, Schema):
        return None
    return TIMEOUT if isinstance(outcome, Timeout) else outcome.kind


@runtime_checkable
class BaselineAdapter(Protocol):
    """One system of the benchmark."""

    name: str
    """The identifier of the system in configurations and results files."""
    label: str
    """The name the tables show, which says so when the system is a reimplementation (34.10)."""

    def available(self) -> Availability:
        """Whether the system can be started on this machine."""
        ...

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        """Infer one schema from the documents; ``out`` is a directory of the run's own to write in."""
        ...

    def describe(self) -> BaselineInfo:
        """The version, the arguments and options, and the language runtime."""
        ...


def _text(captured: bytes | str) -> str:
    return captured.decode("utf-8", errors="replace") if isinstance(captured, bytes) else captured


def _refuse_constant(name: str) -> Any:
    raise ValueError(f"{name} is not a JSON value")


def accept_output(
    raw: bytes | str, configured_draft: str = DEFAULT_DRAFT, exit_status: int | None = None, stderr: bytes | str = "", validator: Validator | None = None
) -> Schema | Failure:
    """The schema a run's output is evaluated as, or the failure it is; see the module's text.

    ``configured_draft`` is the output draft of the Baseline's configuration, used when the output has no
    ``$schema``. The exit status and the captured error output go into a failure as they are.
    """
    if configured_draft not in DRAFTS:
        raise ValueError(f"{configured_draft!r} is not a supported draft; the drafts are {', '.join(DRAFTS)}")
    validator = validator or Validator()

    def failure(kind: str, detail: str) -> Failure:
        return Failure(kind, detail, exit_status, _text(stderr))

    try:
        returned = json.loads(raw, parse_constant=_refuse_constant)
    except (ValueError, RecursionError) as error:  # a JSONDecodeError and a UnicodeDecodeError are ValueErrors
        return failure(INVALID_OUTPUT, f"the output is not one JSON document: {error}")
    declares = isinstance(returned, dict) and "$schema" in returned
    draft = declared_draft(returned) if declares else configured_draft
    if draft is None:
        return failure(INVALID_OUTPUT, f"$schema names no supported draft: {returned['$schema']!r}")
    problems = validator.meta_errors(returned, draft)
    if problems:
        return failure(INVALID_OUTPUT, f"the output is not a schema of {draft}: {'; '.join(problems)}")
    try:
        validator.compile(returned, draft)
    except CompileError as error:
        return failure(UNLOADABLE_SCHEMA, f"the Validator cannot compile the schema of {draft}: {error.failure}")
    evaluated = returned
    try:
        model = load_schema({**returned, "$schema": META_SCHEMAS[draft]} if isinstance(returned, dict) else returned)
    except (SchemaLoadError, RecursionError) as error:
        if draft != DEFAULT_DRAFT:
            return failure(UNLOADABLE_SCHEMA, f"the schema of {draft} cannot be translated: {error}")
        translation = Translation(draft, not declares, not_loaded=str(error))
    else:
        translation = Translation(draft, not declares, tuple(translation_log(model)), tuple(sorted(model.unsupported)))
        if draft != DEFAULT_DRAFT:
            evaluated = node_to_document(model.root)
            if isinstance(evaluated, dict):
                evaluated = {"$schema": META_SCHEMAS[DEFAULT_DRAFT], **{key: value for key, value in evaluated.items() if key != "$schema"}}
    try:
        validator.compile(evaluated, DEFAULT_DRAFT)
    except CompileError as error:
        return failure(UNLOADABLE_SCHEMA, f"the Validator cannot compile the schema: {error.failure}")
    return Schema(evaluated, returned, translation)


def outcome_of(measured: Measured, raw: bytes | None, timeout_s: float, configured_draft: str = DEFAULT_DRAFT, validator: Validator | None = None) -> RunOutcome:
    """The outcome of a measured child process whose schema, when it wrote one, is ``raw``."""
    cost = Measurement(measured.seconds, measured.peak_rss_mb)
    stderr = _text(measured.stderr)
    if measured.timed_out:
        return Timeout(timeout_s, stderr, cost)
    if measured.status != 0:
        return Failure(ERROR_EXIT, f"the run exited with status {measured.status}", measured.status, stderr, cost)
    if raw is None or not raw.strip():
        return Failure(NO_SCHEMA, "the run wrote no schema", measured.status, stderr, cost)
    found = accept_output(raw, configured_draft, measured.status, stderr, validator)
    if isinstance(found, Failure):
        return Failure(found.kind, found.detail, found.exit_status, found.stderr, cost)
    return Schema(found.schema, found.returned, found.translation, cost)


@dataclass(frozen=True)
class UnavailableSystem:
    """A system the benchmark runs nothing of; it is named in every results file and summary table (34.6)."""

    name: str
    label: str
    reason: str


def probe(adapters: Iterable[BaselineAdapter]) -> list[UnavailableSystem]:
    """Ask each adapter once whether its system can be started, and return those that cannot, with the reasons."""
    found = []
    for adapter in adapters:
        try:
            state = adapter.available()
        except Exception as error:  # noqa: BLE001 - a probe that fails is a system that cannot be started
            state = unavailable(f"the availability check failed: {type(error).__name__}: {error}")
        if not state.available:
            found.append(UnavailableSystem(adapter.name, adapter.label, state.reason))
    return found
