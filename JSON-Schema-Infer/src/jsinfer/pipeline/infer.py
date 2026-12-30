"""The inference pipeline: a Document_Collection in, a schema every document validates against and a report out.

``infer`` takes parsed documents and ``infer_files`` takes input paths. Both call
``run_pipeline``, which runs the stages in a fixed order, each under the name of the
component that executes it:

    Run_Configuration, Model_Bundle, Ingestor, ObservationStore, Outlier_Detector,
    Version_Detector, Structure_Analyzer, Soundness, Schema_Emitter

With ``output.certify`` a last stage, Certification, follows: the check of
the Certificate that the ``certify`` command makes, on the bytes the run is
about to return (38.5). Nothing waits for input, and nothing is written to
disk but, for that check, the schema file and the Certificate into a
temporary directory that is gone when the stage ends.

Errors
    The ``StageRunner`` records how long each completed stage took. A
    ``ConfigError`` (an invalid setting, an unmet prerequisite, a
    Model_Bundle that cannot be opened, a rejected input path) passes
    through unchanged; all of them are raised before a document is read. Any
    other error ends the run as an ``InferenceError`` that names the stage,
    has the original error as its cause, and carries the report as far as it
    got. An error raised in a worker process is treated the same.

Techniques without a step
    The steps later tasks build have a call point each. While no Technique
    that serves the step's Decision_Point is in effect, the Fallback_Behavior
    applies; a Technique registered as implemented whose step is missing
    raises ``NotImplementedError``, which fails the stage.

This is one of the modules that may read the clock: for the two timestamps
of the run, which are exempt from the comparison of two reports (27.12).
"""

from __future__ import annotations

import copy
import os
import platform
import tempfile
from collections.abc import Callable, Iterable, Mapping, Sequence
from contextlib import nullcontext
from dataclasses import dataclass
from datetime import UTC, datetime
from importlib import metadata
from pathlib import Path
from typing import Any, Final, TypeVar

import jsinfer
from jsinfer.config import resources
from jsinfer.config.run_config import ConfigError, RunConfiguration, problems_of
from jsinfer.core.observations import STAGE as OBSERVATION_STORE
from jsinfer.core.observations import ObservationStore, PartialStore, flatten_chunk, merge_partials
from jsinfer.core.paths import ROOT
from jsinfer.core.report import InferenceError, InferenceReport, NoDocumentsError, ReportBuilder
from jsinfer.core.schema_model import ConstraintId, SchemaModel
from jsinfer.core.views import View, root_view
from jsinfer.core.workers import StageError, reserved_stdin, run_chunks, stopwatch
from jsinfer.decide.context import Ctx, InferenceContext, call_point, every_answer, make_context
from jsinfer.decide.engine import DecisionEngine, DecisionPoint
from jsinfer.io.emit import STAGE as SCHEMA_EMITTER
from jsinfer.io.emit import NO_LONGER_DISJOINT, SchemaEmitter, emit_checked
from jsinfer.io.explain import ExplanationFile
from jsinfer.io.ingest import STAGE as INGESTOR
from jsinfer.io.ingest import DocumentStore, IngestResult, Ingestor, documents_to_jsonl, parse_document, record_failures
from jsinfer.kernel.certify import certify
from jsinfer.kernel.certify import certificate as certificate_of
from jsinfer.kernel.stamp import kernel_stamp
from jsinfer.pipeline.soundness import STAGE as SOUNDNESS
from jsinfer.pipeline.soundness import Sound, finalize_provenance, flagged_places, recheck_one_of, run_soundness
from jsinfer.robust.outliers import OutlierDetector, abandon, apply_document_flags, flagged_documents
from jsinfer.deps.tagged_unions import DependencyMiner
from jsinfer.structure.analyzer import STAGE as STRUCTURE_ANALYZER
from jsinfer.structure.analyzer import StructureAnalyzer
from jsinfer.structure.shared_defs import SharedDefinitionPass
from jsinfer.values.induction import reinduce

__all__ = [
    "LOCKED_PACKAGES", "STAGES", "Ctx", "Emission", "InferenceContext", "InferenceResult", "JsonlSource", "StageRunner", "ValueSource", "infer",
    "infer_files", "run_pipeline",
]  # fmt: skip

T = TypeVar("T")

RUN_CONFIGURATION: Final = "Run_Configuration"
MODEL_BUNDLE: Final = "Model_Bundle"
OUTLIER_DETECTOR: Final = "Outlier_Detector"
VERSION_DETECTOR: Final = "Version_Detector"
STAGES: Final = (
    RUN_CONFIGURATION, MODEL_BUNDLE, INGESTOR, OBSERVATION_STORE, OUTLIER_DETECTOR, VERSION_DETECTOR, STRUCTURE_ANALYZER, SOUNDNESS, SCHEMA_EMITTER,
)  # fmt: skip
"""The stages of a run, in order."""
CERTIFICATION: Final = "Certification"
"""The stage after them in a run with ``output.certify``."""

LOCKED_PACKAGES: Final = (
    "cloudpickle", "dafnyruntimepython", "datasketch", "joblib", "jsonschema-rs", "narwhals", "numpy", "orjson", "psutil", "scikit-learn", "scipy",
    "threadpoolctl", "tomli-w",
)  # fmt: skip
"""Every package jsinfer needs at run time, directly or not, as ``uv.lock`` names it. The lock file is not shipped with
the package, so the list is written here; a unit test compares it with the file."""

SCHEMA_FILE: Final = "schema.json"
REPORT_FILE: Final = "report.json"
CERTIFICATE_FILE: Final = "certificate.json"


# ---------------------------------------------------------------------------
# Stages
# ---------------------------------------------------------------------------


def _now() -> str:
    return datetime.now(UTC).strftime("%Y-%m-%dT%H:%M:%S.%fZ")


def _described(error: BaseException) -> str:
    name, text = type(error).__name__, str(error)
    return f"{name}: {text}" if text else name


class StageRunner:
    """Runs the stages of one run, times them, and turns an error into the failure of the run."""

    def __init__(self, report: ReportBuilder) -> None:
        self.report = report

    def run(self, name: str, work: Callable[[], T]) -> T:
        """Run one stage and record its runtime.

        Raises ``ConfigError`` as it is, and ``InferenceError`` for anything else: the one the stage raised, with
        the report of the whole run so far, or a new one whose cause is the stage's error.
        """
        try:
            with stopwatch() as watch:
                result = work()
        except ConfigError:
            raise
        except InferenceError as error:
            error.partial_report = self._failed(name, error.message)
            raise
        except StageError as error:  # a work unit's: the stage is this one, and the unit's error is the cause
            raise self._error(name, error.cause) from error.cause
        except Exception as error:
            raise self._error(name, error) from error
        self.report.timing(name, watch.seconds)
        return result

    def _failed(self, name: str, message: str) -> InferenceReport:
        self.report.status_failed(name, message)
        self.report.run_exempt(finished=_now())
        return self.report.build()

    def _error(self, name: str, cause: BaseException) -> InferenceError:
        message = _described(cause)
        return InferenceError(name, self._failed(name, message), message)


# ---------------------------------------------------------------------------
# What goes in and what comes out
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class ValueSource:
    """Documents given as Python values. They are ingested as the lines of a ``.jsonl`` file would be."""

    documents: Iterable[Any]


@dataclass(frozen=True)
class JsonlSource:
    """Documents given as the bytes of the virtual ``.jsonl`` file ``<documents>``."""

    data: bytes


Source = Sequence[str | os.PathLike[str]] | ValueSource | JsonlSource
"""Input files and directories, or documents given as values or as the bytes of one virtual file."""


@dataclass(frozen=True)
class Emission:
    """One emitted schema document, as an observer of the run sees it."""

    document: Any  # a copy: changing it changes no output
    docs: DocumentStore  # every document of the run
    indices: tuple[int, ...]  # the documents the schema covers
    flagged: tuple[int, ...]  # those of them that are Flagged_Documents


Observer = Callable[[Emission], None]


@dataclass(frozen=True)
class InferenceResult:
    """What a run returns."""

    schema: SchemaModel | None  # the single schema; None when Schema_Versions are emitted instead
    provenance: ExplanationFile  # the Provenance_Record of each Constraint, by its pointer in `document`
    report: InferenceReport
    config: RunConfiguration  # the effective one
    document: Any  # the emitted schema document
    pointers: Mapping[ConstraintId, str]  # where each Constraint stands in it
    schema_bytes: bytes  # the bytes of `schema.json`
    explanation_bytes: bytes  # the bytes of `explanation.json`
    certificate: bytes  # the bytes of `certificate.json`
    versions: tuple[Any, ...] = ()  # the Schema_Versions, when change points were accepted
    combined: SchemaModel | None = None
    diffs: tuple[Any, ...] = ()

    def files(self) -> dict[str, bytes]:
        """The bytes of each output file of the run, by file name."""
        return {
            SCHEMA_FILE: self.schema_bytes, "explanation.json": self.explanation_bytes, REPORT_FILE: self.report.to_bytes(),
            "effective-config.toml": self.config.to_toml().encode("utf-8"), CERTIFICATE_FILE: self.certificate,
        }  # fmt: skip


# ---------------------------------------------------------------------------
# The run
# ---------------------------------------------------------------------------


def package_versions() -> dict[str, str]:
    """The installed version of every locked package; one that this interpreter does not have is left out."""
    found = {}
    for name in LOCKED_PACKAGES:
        try:
            found[name] = metadata.version(name)
        except metadata.PackageNotFoundError:
            continue
    return found


def _configured(config: RunConfiguration | None, report: ReportBuilder) -> RunConfiguration:
    """The effective Run_Configuration, checked again, and what the report says of the run as a whole."""
    config = config if config is not None else RunConfiguration()
    settings = config.settings()
    problems = problems_of(settings, config.provenance_of)  # its mappings can be changed after it was built
    if problems:
        raise ConfigError(problems)
    workers = settings.pop(resources.WORKERS)  # recorded on its own: two runs may differ in it
    report.run(
        configuration={name: list(value) if isinstance(value, tuple) else value for name, value in settings.items()}, seed=config.seed,
        jsinfer_version=jsinfer.__version__, cpython_version=platform.python_version(), packages=package_versions(),
    )  # fmt: skip
    report.run_exempt(workers=workers)
    stamp = kernel_stamp()
    report.kernel(version=stamp.version, source_sha256=stamp.digest, verified=stamp.verified)
    return config


def _context(config: RunConfiguration, report: ReportBuilder, stages: StageRunner, engine_factory: Callable[[InferenceContext], DecisionEngine]) -> Ctx:
    """The context of the run, with the Model_Bundle open and every substitution it makes necessary recorded."""
    ctx = make_context(config, None, report, engine_factory=engine_factory)
    ctx.stages = stages
    report.run(model_bundle=ctx.bundle.bundle_id)
    every_answer(ctx.in_effect, ctx.registry)  # type: ignore[arg-type]
    return ctx


def _ingest(source: Source, ctx: Ctx) -> IngestResult:
    ingestor = Ingestor(ctx.config.input, int(ctx.resources.read(resources.WORKERS)), int(ctx.resources.read(resources.CHUNK_SIZE)))
    try:
        if isinstance(source, ValueSource):
            result = ingestor.ingest_documents(source.documents)
        elif isinstance(source, JsonlSource):
            result = ingestor.ingest_bytes(source.data)
        else:
            result = ingestor.ingest([source] if isinstance(source, str | os.PathLike) else source)
    except NoDocumentsError as error:
        record_failures(ctx.report, error.errors, error.skipped)  # type: ignore[attr-defined]
        raise
    result.record(ctx.report)
    ctx.docs = result.store
    return result


def _flatten_unit(unit: tuple[list[bytes], int]) -> PartialStore:
    raw, first_index = unit
    return flatten_chunk([parse_document(document)[0] for document in raw], first_index)


def _flatten(docs: DocumentStore, ctx: Ctx) -> ObservationStore:
    size, workers = int(ctx.resources.read(resources.CHUNK_SIZE)), int(ctx.resources.read(resources.WORKERS))
    units = [([docs.raw(index) for index in span], span.start) for span in docs.iter_chunks(size)]
    return merge_partials(run_chunks(_flatten_unit, units, workers, OBSERVATION_STORE))


def _detect_outliers(store: ObservationStore, ctx: Ctx) -> None:
    """Flag the documents that do not belong (17.1): the ones a score of Isolation Forest or Local Outlier Factor puts
    above its Learned_Threshold. With both Techniques off no document is flagged (17.7), and ``document_outlier``
    records that; when every document would be flagged, none is, and the report says so (17.9)."""
    detector = OutlierDetector()
    flagged = detector.flags_from_scores(detector.document_scores(store, ctx), ctx)
    apply_document_flags(detector, flagged, store.n_docs, ctx)


def _detect_versions(store: ObservationStore, ctx: Ctx) -> list[Sequence[int]]:
    """The documents of each Schema_Version. Without change-point detection one segment holds them all (18.10)."""
    call_point(ctx, "version_split")
    ctx.engine.resolve(DecisionPoint("version_split", ROOT), [], root_view(store, ctx.flags))  # type: ignore[union-attr]
    ctx.report.versions(change_point_detection="not applied")
    return [range(store.n_docs)]


def _walk(store: ObservationStore, segments: Sequence[Sequence[int]], ctx: Ctx) -> list[SchemaModel]:
    models = []
    for _ in segments:  # one segment, every document; the version task takes the rows of each segment here
        view: View = root_view(store, ctx.flags)
        model = StructureAnalyzer().infer(view, ctx)
        model = SharedDefinitionPass().run(model, model.sites, ctx)
        _recheck(model, ctx)  # the pass may have put a `$ref` where a branch, or a property in one, stood
        models.append(model)
    return models


def _recheck(model: SchemaModel, ctx: Ctx) -> None:
    """Ask the Kernel again about every ``oneOf`` after a pass that can change a branch (5.5), and report what it took away."""
    for change in recheck_one_of(model):
        ctx.report.rejected("branch_form", ROOT, {"pointer": change.pointer, "before": change.before}, NO_LONGER_DISJOINT, details={"change": change.kind, "after": change.after})


def _analyze(store: ObservationStore, segments: Sequence[Sequence[int]], ctx: Ctx) -> list[SchemaModel]:
    """The schema of each segment. When the values and forms flagged on the way (17.2, 17.3), with the flagged
    documents, leave no document that holds no Flagged_Item, every flag is discarded and the schema is inferred
    once more from every Observation, with no candidate that rejects rows (17.9)."""
    first = ctx.report.mark()
    models = _walk(store, segments, ctx)
    if ctx.flags.n_items() and len(flagged_documents(store, ctx.flags)) >= store.n_docs:
        ctx.report.forget_between(first, ctx.report.mark())
        abandon(ctx)
        models = _walk(store, segments, ctx)
    # 17.5: no Flagged_Item without its entry. A flag raised where the report is thrown away would set a
    # document aside that the report does not name.
    flagged, reported = flagged_documents(store, ctx.flags), ctx.report.outlier_documents()
    if flagged != reported:
        raise RuntimeError(f"the Flagged_Documents and the documents of the report's outlier entries differ: {sorted(flagged ^ reported)[:10]}")
    for model in models:
        DependencyMiner().keys_refs_fds(model, root_view(store, ctx.flags), ctx)  # after the Shared_Definition pass, before the soundness check (12)
        _recheck(model, ctx)  # what the passes at these call points change may stand inside a branch
    return models


def _make_sound(covers: list[tuple[SchemaModel, Sequence[int]]], docs: DocumentStore, ctx: Ctx) -> list[Sound]:
    """The soundness stage: the models every document validates against, then the final Provenance_Records of each."""
    sounds = run_soundness(covers, docs, ctx.flags, ctx, inducer=lambda strings: reinduce(strings, ctx))
    workers, size = int(ctx.resources.read(resources.WORKERS)), int(ctx.resources.read(resources.CHUNK_SIZE))
    for sound, (_, indices) in zip(sounds, covers, strict=True):
        finalize_provenance(sound.model, docs, ctx.flags, indices=indices, workers=workers, chunk_size=size, enabled=ctx.enabled)
    return sounds


def _emit(sound: Sound, ingested: IngestResult, ctx: Ctx) -> tuple[bytes, bytes, bytes, Any, dict[ConstraintId, str], ExplanationFile]:
    emitter, inline = SchemaEmitter(), ctx.config.output.inline_provenance
    written = emit_checked(sound.model, sound.token, ctx.report, inline_provenance=inline)
    document, pointers = emitter.layout(sound.model, inline_provenance=inline)
    explanation = emitter.explanation(sound.model, pointers)
    # The nearest known schema (25): it reads the finished model and writes to the report alone.
    assert ctx.advisor is not None
    ctx.advisor.nearest_known(sound.model, ctx)
    records = ExplanationFile({pointers[constraint]: sound.model.provenance[constraint] for constraint in sorted(pointers, key=lambda c: pointers[c])})
    places = flagged_places(ingested.store, ctx.flags)
    flagged = [index for index in range(len(ingested.store)) if places.is_flagged_document(index)]
    if places.whole:
        # What each flagged whole document would have loosened (17.5): the Constraints of the emitted schema it fails.
        compiled = ctx.validator.compile(document)
        for index in sorted(places.whole):
            ctx.report.would_loosen(index, sorted({error.keyword_location for error in ctx.validator.errors(compiled, ingested.store[index])}))
    certificate = certificate_of(ingested, ctx.config.input, flagged, SCHEMA_FILE, written, document)
    return written, explanation, certificate, document, pointers, records


def _certify(source: Source, ingested: IngestResult, written: bytes, certificate: bytes, ctx: Ctx) -> None:
    """Check the Certificate of the run as the ``certify`` command does, before the run returns anything (38.5).

    The schema file and the Certificate are written into a temporary
    directory and read back from it; the input files are read again, and
    documents given in memory are the one file the virtual input
    ``<documents>`` is matched with by its digest. A failure is a
    ``CertifyError``, which names its causes. The numbers of documents and
    schemas checked go into the ``kernel`` section of the report.
    """
    with tempfile.TemporaryDirectory(prefix="jsinfer-certify-", ignore_cleanup_errors=True) as held:
        directory = Path(held)
        (directory / SCHEMA_FILE).write_bytes(written)
        (directory / CERTIFICATE_FILE).write_bytes(certificate)
        inputs: Sequence[str | os.PathLike[str]]
        if ingested.jsonl is not None:
            inputs = [directory / "documents.jsonl"]
            Path(inputs[0]).write_bytes(ingested.jsonl)
        else:
            inputs = [source] if isinstance(source, str | os.PathLike) else source  # type: ignore[assignment]
        checked = certify(directory / CERTIFICATE_FILE, inputs, directory, workers=int(ctx.resources.read(resources.WORKERS)))
    ctx.report.kernel(certified={"documents": checked.documents, "schemas": checked.schemas})


def run_pipeline(
    source: Source, config: RunConfiguration | None = None, *,
    engine_factory: Callable[[InferenceContext], DecisionEngine] = DecisionEngine, observers: Sequence[Observer] = (),
) -> InferenceResult:  # fmt: skip
    """Infer a schema from ``source`` under ``config`` (default: the default Run_Configuration).

    Raises ``ConfigError`` before any document is read, ``NoDocumentsError``
    when no document could be parsed, and ``InferenceError`` for any other
    failure. Given the same documents, Model_Bundle and settings, two runs
    return the same bytes and equal reports under ``comparable_json``,
    whatever the worker count. With ``output.certify`` the Certificate is
    checked before the run returns, and a failure of the check is an
    ``InferenceError`` of the stage Certification.

    The keyword-only parameters are internal. ``engine_factory`` builds the
    DecisionEngine. Each of ``observers`` is called once per emitted schema
    document when the result is final, and cannot change it; an error it
    raises reaches the caller as it is.
    """
    report = ReportBuilder()
    report.run_exempt(started=_now())
    stages = StageRunner(report)
    config = stages.run(RUN_CONFIGURATION, lambda: _configured(config, report))
    with reserved_stdin() if config.workers > 1 else nullcontext():
        ctx = stages.run(MODEL_BUNDLE, lambda: _context(config, report, stages, engine_factory))
        ingested = stages.run(INGESTOR, lambda: _ingest(source, ctx))
        docs = ingested.store
        store = stages.run(OBSERVATION_STORE, lambda: _flatten(docs, ctx))
        stages.run(OUTLIER_DETECTOR, lambda: _detect_outliers(store, ctx))
        segments = stages.run(VERSION_DETECTOR, lambda: _detect_versions(store, ctx))
        models = stages.run(STRUCTURE_ANALYZER, lambda: _analyze(store, segments, ctx))
        (sound,) = stages.run(SOUNDNESS, lambda: _make_sound(list(zip(models, segments, strict=True)), docs, ctx))
        written, explanation, certificate, document, pointers, records = stages.run(SCHEMA_EMITTER, lambda: _emit(sound, ingested, ctx))
        if config.output.certify:
            stages.run(CERTIFICATION, lambda: _certify(source, ingested, written, certificate, ctx))
    report.status_ok()
    report.run_exempt(finished=_now())
    result = InferenceResult(sound.model, records, report.build(), config, document, pointers, written, explanation, certificate)

    if observers:
        flagged = flagged_places(docs, ctx.flags)
        for observer in observers:
            for indices in segments:
                covered = tuple(int(index) for index in indices)
                observer(Emission(copy.deepcopy(document), docs, covered, tuple(index for index in covered if flagged.is_flagged_document(index))))
    return result


def unwritten(report: InferenceReport, why: str) -> InferenceReport:
    """The report of a run whose outputs could not be written: it failed in its last stage, which did not complete."""
    error = f"the outputs cannot be written: {why}"
    timings = {stage: seconds for stage, seconds in report["timings"].items() if stage != SCHEMA_EMITTER}
    return InferenceReport({**report.sections, "timings": timings, "status": {"state": "failed", "stage": SCHEMA_EMITTER, "error": error}})


def infer(documents: Iterable[Any], config: RunConfiguration | None = None) -> InferenceResult:
    """Infer a schema from parsed documents, each a ``dict``, ``list``, ``str``, ``int``, ``float``, ``bool`` or ``None``.

    The run is that of a ``.jsonl`` file with one document per line, in this order, and gives the same schema. No
    file is written. ``config`` defaults to the default Run_Configuration.

    Every document is read and checked before the run starts: ``TypeError`` for a value of another type at any
    depth, ``ValueError`` for a container that contains itself, each naming the document's position and the JSON
    Pointer. A value of these types that JSON cannot carry, such as NaN, is skipped and listed in the report, as
    such a line of a file is. Raises ``NoDocumentsError`` when there is no document, ``ConfigError`` for a
    Model_Bundle that cannot be opened, and ``InferenceError``, with the report so far, when a stage fails.
    """
    return run_pipeline(JsonlSource(documents_to_jsonl(documents)), config)


def infer_files(paths: Sequence[str | os.PathLike[str]], config: RunConfiguration | None = None) -> InferenceResult:
    """Infer a schema from ``.json``, ``.jsonl`` and ``.ndjson`` files and directories of them, in the order given.

    No file is written; ``InferenceResult.files()`` has what the command line writes. ``config`` defaults to the
    default Run_Configuration. Raises ``ConfigError`` for a path that cannot be used, and otherwise as ``infer``.
    """
    return run_pipeline(paths, config)
