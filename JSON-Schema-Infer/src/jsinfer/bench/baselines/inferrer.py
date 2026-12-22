"""The Inferrer as a system of the benchmark, and the certification of its runs (Requirements 30.6, 31.2, 31.13, 34.2, 34.11, 38.7).

A run is ``python -m jsinfer infer DOCS -c CONFIG --out DIR`` in a child
process, through ``run_measured``. ``CONFIG`` is written for the run: the
adapter's Run_Configuration, which is the default one with the benchmark's
seed and Model_Bundle unless a study supplies another, with the run's
``corpus.exclude_ids``. The schema is read from ``DIR/schema.json``.

After the timed section, the Certificate of a run that returned a schema is
checked with ``certify`` (the Kernel's check of Requirement 38). The outcome
is stored with the run:

- *certified*, with the documents and schemas checked, the verdict
  differences between the Validator and the Kernel (``not checked`` when the
  cross-check is off, never 0), and the seconds of the check;
- *failed*, with the cause ``certify`` reports. The run then is a failure of
  kind "certification failed": it has no schema to evaluate. A certified
  result with a verdict difference is such a failure too;
- *skipped*, when the collection holds more documents than
  ``bench.certify_max_documents`` (0: no limit).

A run that exits with an error, as one whose covering schema the Kernel does
not take (exit 1 at stage ``Soundness``), is an error-exit failure and is
not passed to ``certify``.

With ``cross_check`` the Validator is asked about every document ``certify``
judges, and a verdict that differs from the Kernel's fails the certification
of that run with the cause ``verdict-difference``.
"""

from __future__ import annotations

import json
import os
import platform
import sys
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from typing import Any

import jsinfer
from jsinfer.bench.baselines.base import (
    AVAILABLE, CERTIFICATION_FAILED, CERTIFICATION_FAILED_STATE, CERTIFICATION_SKIPPED, CERTIFIED, NOT_CHECKED, Availability, BaselineInfo,
    Certification, Failure, RunOutcome, Schema, outcome_of, unavailable,
)  # fmt: skip
from jsinfer.bench.baselines.naive import child_environment, read_schema
from jsinfer.bench.measure import run_measured
from jsinfer.bench.runner import INFERRER
from jsinfer.config.run_config import ConfigError, RunConfiguration
from jsinfer.core.determinism import digest
from jsinfer.kernel.certify import CertifyError, CertifyResult
from jsinfer.kernel.certify import certify as kernel_certify
from jsinfer.learn.bundle import ModelBundle

CONFIG_FILE = "run-config.toml"
OUTPUT_DIRECTORY = "outputs"
SCHEMA_FILE = "schema.json"
EXPLANATION_FILE = "explanation.json"
CERTIFICATE_FILE = "certificate.json"
UNREADABLE = "unreadable"
"""The cause recorded when the Certificate or an input of a run cannot be read; ``certify`` has no cause for it."""

Certify = Callable[..., CertifyResult]


def default_configuration(seed: int, model_bundle: str, workers: int | None = None) -> RunConfiguration:
    """The default Run_Configuration with the benchmark's seed and Model_Bundle."""
    flags: dict[str, Any] = {"seed": seed, "model_bundle": model_bundle}
    if workers is not None:
        flags["workers"] = workers
    return RunConfiguration.resolve(flags)


def _documents(certificate: Path) -> int | None:
    """The number of documents a run's Certificate says its collection holds."""
    try:
        held = json.loads(certificate.read_bytes())
    except (OSError, ValueError):
        return None
    count = held.get("documents") if isinstance(held, dict) else None
    return count if type(count) is int else None


def _explanation(path: Path) -> Any:
    """The explanation file of a run as a parsed document; ``None`` when there is none that parses."""
    try:
        return json.loads(path.read_bytes())
    except (OSError, ValueError, RecursionError):
        return None


class InferrerAdapter:
    """The Inferrer under one Run_Configuration."""

    def __init__(
        self, config: RunConfiguration, *, name: str = INFERRER, label: str = "jsinfer", cross_check: bool = True, certify_max_documents: int = 0,
        certify: Certify | None = kernel_certify, configuration: str | None = None,
    ) -> None:  # fmt: skip
        self.name, self.label = name, label
        self.config = config
        # The identifier of the Run_Configuration in results: a digest of its settings unless a study names it.
        self.configuration = configuration if configuration is not None else digest(config.settings())[:16]
        self.cross_check = cross_check
        self.certify_max_documents = certify_max_documents
        # Without a check, as in the ablation study, a run that returns a schema is not certified (Requirement 35.3).
        self.certifies = certify is not None
        self._certify = certify or kernel_certify

    def available(self) -> Availability:
        try:
            ModelBundle.open(self.config.model_bundle)
        except ConfigError as error:
            return unavailable(str(error))
        return AVAILABLE

    def effective(self, exclude_ids: Sequence[str] = ()) -> RunConfiguration:
        """The Run_Configuration of a run: the adapter's, with the schemas the Corpus_Advisor must not use."""
        return self.config.with_flags({"corpus.exclude_ids": [*exclude_ids]}) if exclude_ids else self.config

    def arguments(self, docs_jsonl: str = "<documents>", config: str = "<configuration>", directory: str = "<directory>") -> tuple[str, ...]:
        return ("-m", "jsinfer", "infer", docs_jsonl, "-c", config, "--out", directory)

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float, exclude_ids: Sequence[str] = ()) -> RunOutcome:
        out.mkdir(parents=True, exist_ok=True)
        config, directory = out / CONFIG_FILE, out / OUTPUT_DIRECTORY
        config.write_text(self.effective(exclude_ids).to_toml(), encoding="utf-8")
        (directory / SCHEMA_FILE).unlink(missing_ok=True)
        measured = run_measured([sys.executable, *self.arguments(str(docs_jsonl), str(config), str(directory))], timeout_s, env=child_environment())
        outcome = outcome_of(measured, read_schema(directory / SCHEMA_FILE), timeout_s)
        if isinstance(outcome, Schema):
            outcome = replace(outcome, explanation=_explanation(directory / EXPLANATION_FILE))
        # The timed section is over: the check of the Certificate is no part of the run's runtime.
        return self.certified(outcome, docs_jsonl, directory) if isinstance(outcome, Schema) and self.certifies else outcome

    def certified(self, outcome: Schema, docs_jsonl: Path, directory: Path) -> RunOutcome:
        """The outcome of a run that returned a schema, with what the check of its Certificate gave."""
        certificate = directory / CERTIFICATE_FILE
        count = _documents(certificate)
        if self.certify_max_documents and count is not None and count > self.certify_max_documents:
            reason = f"the collection holds {count} documents, more than bench.certify_max_documents = {self.certify_max_documents}"
            return replace(outcome, certification=Certification(CERTIFICATION_SKIPPED, documents=count, detail=reason))
        try:
            result = self._certify(certificate, [os.fspath(docs_jsonl)], directory, cross_check=self.cross_check)
        except CertifyError as error:
            found = error.result
            differences: int | str = NOT_CHECKED if found.verdict_differences is None else found.verdict_differences
            return self._failed(outcome, Certification(CERTIFICATION_FAILED_STATE, found.documents, found.schemas, differences, found.seconds, error.cause, str(error)))
        except ConfigError as error:
            return self._failed(outcome, Certification(CERTIFICATION_FAILED_STATE, cause=UNREADABLE, detail=str(error)))
        if result.verdict_differences:
            detail = f"the Validator and the Kernel differ on {result.verdict_differences} verdicts"
            failed = Certification(CERTIFICATION_FAILED_STATE, result.documents, result.schemas, result.verdict_differences, result.seconds, "verdict-difference", detail)
            return self._failed(outcome, failed)
        differences = NOT_CHECKED if result.verdict_differences is None else result.verdict_differences
        return replace(outcome, certification=Certification(CERTIFIED, result.documents, result.schemas, differences, result.seconds))

    @staticmethod
    def _failed(outcome: Schema, certification: Certification) -> Failure:
        detail = f"{certification.cause}: {certification.detail}"
        return Failure(CERTIFICATION_FAILED, detail, 0, "", outcome.measurement, certification)

    def resume_identity(self) -> list[Any]:
        """What a stored result of this system depends on beside its description: how its runs are certified, and
        the digest of the Model_Bundle's manifest (35.9)."""
        try:
            manifest: str | None = digest(ModelBundle.open(self.config.model_bundle).manifest)
        except ConfigError:
            manifest = None
        return [self.certifies, self.cross_check, self.certify_max_documents, manifest]

    def describe(self) -> BaselineInfo:
        """The jsinfer version, the effective Run_Configuration, the Model_Bundle identifier, and the CPython version."""
        options: dict[str, Any] = dict(self.config.settings())
        try:
            options["model_bundle_id"] = ModelBundle.open(self.config.model_bundle).bundle_id
        except ConfigError:
            options["model_bundle_id"] = None
        return BaselineInfo(jsinfer.__version__, self.arguments(), options, f"CPython {platform.python_version()}")
