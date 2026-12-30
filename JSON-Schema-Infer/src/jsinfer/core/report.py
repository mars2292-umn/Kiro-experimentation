"""The Inference_Report and the errors that end a run.

``report.json`` is canonical JSON with fourteen top-level sections, always
all present and always in this order: ``run``, ``ingestion``,
``thresholds``, ``resources``, ``substitutions``, ``outliers``, ``versions``,
``decisions``, ``rejected``, ``soundness``, ``kernel``, ``nearest``,
``timings`` and ``status``.

The components of a run write to a ``ReportBuilder``, which has one typed
method per kind of entry. Entries arrive in whatever order the work was done
in, which with several workers or several Paths is not fixed. The builder
therefore keeps no order of its own: when the report is built, every list is
sorted into a canonical order (Path, then kind, then a key of the entry), so
two runs that record the same entries write the same bytes (Requirement
27.5).

Three things in a report may differ between two runs of the same input and
are exempt from that comparison (27.12): the ``timings`` section, the two
run timestamps, and the worker count, which stands in the ``run`` section and,
as the Resource_Parameter ``workers``, in the ``resources`` section.
``comparable_json`` removes exactly those.
"""

from __future__ import annotations

import math
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Final

from jsinfer.config import registry
from jsinfer.core.determinism import canonical_dumps, sorted_canonical_bytes
from jsinfer.core.paths import Path, render

SECTIONS: Final = (
    "run", "ingestion", "thresholds", "resources", "substitutions", "outliers", "versions",
    "decisions", "rejected", "soundness", "kernel", "nearest", "timings", "status",
)  # fmt: skip
# The contents of a report that are exempt from the reproducibility comparison.
TIMESTAMPS: Final = ("started", "finished")
WORKERS: Final = "workers"
ORIGINS: Final = ("default", "file", "flag")
SUBSTITUTION_REASONS: Final = ("missing", "invalid", "checksum", "feature-spec")


NEAREST_KIND: Final = "nearest"
"""The kind of a substitution made for the nearest-schema lookup: the report section it writes to."""


@dataclass(frozen=True)
class Substitution:
    """A model or Learned_Threshold that was missing or invalid, and what was done instead (Requirement 20.5).

    One entry is kept per (artifact or threshold name, Technique, Decision_Point kind).
    """

    name: str  # the Model_Bundle artifact or the Learned_Threshold
    technique: str  # the Technique that asked for it
    kind: str  # the Decision_Point kind it was asked for, or `nearest` for the lookup of the nearest known schema, which serves none
    reason: str  # "missing", "invalid" (a Learned_Threshold), "checksum" or "feature-spec" (an artifact)
    fallback: str  # the fallback applied

    def __post_init__(self) -> None:
        if self.technique not in registry.TECHNIQUES:
            raise ValueError(f"a substitution names a registered Technique, not {self.technique!r}")
        if self.kind not in registry.decision_point_kinds() and self.kind != NEAREST_KIND:
            raise ValueError(f"a substitution names a Decision_Point kind, not {self.kind!r}")
        if self.reason not in SUBSTITUTION_REASONS:
            raise ValueError(f"a substitution's reason is one of {', '.join(SUBSTITUTION_REASONS)}, not {self.reason!r}")

    @property
    def triple(self) -> tuple[str, str, str]:
        return (self.name, self.technique, self.kind)


@dataclass(frozen=True)
class InferenceReport:
    """A finished report: one JSON value per section."""

    sections: Mapping[str, Any]

    def __post_init__(self) -> None:
        if tuple(self.sections) != SECTIONS:
            raise ValueError(f"a report holds exactly the sections {', '.join(SECTIONS)}, in that order")

    def __getitem__(self, section: str) -> Any:
        return self.sections[section]

    def to_json(self) -> dict[str, Any]:
        return {name: self.sections[name] for name in SECTIONS}

    def to_bytes(self) -> bytes:
        """The bytes of ``report.json``."""
        return canonical_dumps(self.to_json())


def comparable_json(report: InferenceReport) -> dict[str, Any]:
    """The report without what may differ between two runs of the same input: the ``timings`` section, the two run
    timestamps, and the worker count in both places it is written. Nothing else is removed."""
    out = {name: value for name, value in report.to_json().items() if name != "timings"}
    out["run"] = {name: value for name, value in out["run"].items() if name not in (*TIMESTAMPS, WORKERS)}
    out["resources"] = [entry for entry in out["resources"] if entry["name"] != WORKERS]
    return out


def _entry_order(entry: tuple[Path | None, str, dict[str, Any]]) -> tuple[int, Path, str, bytes]:
    path, kind, body = entry
    # Entries without a Path come first; among the rest the Path order decides, not the text of the Path.
    return (0 if path is None else 1, () if path is None else path, kind, sorted_canonical_bytes(body))


Mark = tuple[int, ...]
"""A place in the recording order of a builder's entries per Path: how many each section held, in ``PATH_SECTIONS`` order."""

PATH_SECTIONS: Final = ("outliers", "decisions", "rejected", "soundness", "nearest")
"""The sections whose entries are collected per Path."""


class ReportBuilder:
    """Collects the entries of a run's Inference_Report, in any order."""

    def __init__(self) -> None:
        self._run: dict[str, Any] = {}
        self._parse_errors: list[dict[str, Any]] = []
        self._skipped = 0
        self._thresholds: dict[str, dict[str, Any]] = {}
        self._resources: dict[str, dict[str, Any]] = {}
        self._substitutions: dict[tuple[str, str, str], Substitution] = {}
        # In recording order. A forgotten entry leaves `None` at its place, so that a mark taken earlier stays valid.
        self._entries: dict[str, list[tuple[Path | None, str, dict[str, Any]] | None]] = {section: [] for section in PATH_SECTIONS}
        self._versions: dict[str, Any] = {}
        self._kernel: dict[str, Any] = {}
        self._outliers_abandoned: str | None = None
        self._outliers_discarded: int | None = None
        self._timings: dict[str, list[float]] = {}
        self._status: dict[str, Any] | None = None

    # --- run ---------------------------------------------------------------------------------

    def run(self, **facts: Any) -> None:
        """Facts about the run: the effective configuration, the seed, the bundle id, versions. Later facts replace earlier ones."""
        if any(name in (*TIMESTAMPS, WORKERS) for name in facts):
            raise ValueError("the timestamps and the worker count are recorded with run_exempt")
        self._run.update(facts)

    def run_exempt(self, *, started: str | None = None, finished: str | None = None, workers: int | None = None) -> None:
        """The two run timestamps and the worker count: the parts of ``run`` exempt from reproducibility comparison."""
        for name, value in (("started", started), ("finished", finished), (WORKERS, workers)):
            if value is not None:
                self._run[name] = value

    # --- ingestion ---------------------------------------------------------------------------

    def parse_error(self, source: str, message: str, *, line: int | None = None, document: int | None = None) -> None:
        """A document, or a line of a JSON Lines file, that could not be parsed (Requirement 1.7)."""
        entry: dict[str, Any] = {"source": source}
        if line is not None:
            entry["line"] = line
        if document is not None:
            entry["document"] = document
        entry["message"] = message
        self._parse_errors.append(entry)

    def skipped(self, count: int = 1) -> None:
        """Documents skipped at ingestion."""
        self._skipped += count

    # --- thresholds, resources, substitutions --------------------------------------------------

    def _read(self, held: dict[str, dict[str, Any]], what: str, name: str, entry: dict[str, Any]) -> None:
        if name in held and held[name] != entry:
            raise ValueError(f"{what} {name!r} was read as {held[name]} and then as {entry}")
        held[name] = entry

    def threshold_read(self, name: str, value: Any, bundle_id: str) -> None:
        """A Learned_Threshold a Technique read, with its value and the Model_Bundle it came from. Read twice, listed once."""
        self._read(self._thresholds, "Learned_Threshold", name, {"name": name, "value": value, "bundle": bundle_id})

    def resource_read(self, name: str, value: Any, origin: str) -> None:
        """A Resource_Parameter that was read, with its value and where the value came from (the default, the
        configuration file, or a flag). Listed once."""
        if origin not in ORIGINS:
            raise ValueError(f"the origin of a Resource_Parameter is one of {', '.join(ORIGINS)}, not {origin!r}")
        self._read(self._resources, "Resource_Parameter", name, {"name": name, "value": value, "origin": origin})

    def substitution(self, substitution: Substitution) -> bool:
        """Record a substitution; recording the same (name, Technique, kind) again changes nothing. Returns whether it was new."""
        if substitution.triple in self._substitutions:
            return False
        self._substitutions[substitution.triple] = substitution
        return True

    # --- entries collected per Path -------------------------------------------------------------

    def _add(self, section: str, path: Path | None, kind: str, body: Mapping[str, Any]) -> None:
        self._entries[section].append((None if path is None else tuple(path), kind, dict(body)))

    def decision(
        self,
        kind: str,
        path: Path,
        method: str,
        selected: str,
        candidates: list[Mapping[str, Any]],
        *,
        cutoff: Mapping[str, Any] | None = None,
        details: Mapping[str, Any] | None = None,
    ) -> None:
        """A resolved Decision_Point: its kind and Path, the method, the candidates with their scores, the cut-off source."""
        if kind not in registry.decision_point_kinds():
            raise ValueError(f"a decision names a Decision_Point kind, not {kind!r}")
        body: dict[str, Any] = {"method": method, "selected": selected, "candidates": [dict(c) for c in candidates]}
        if cutoff is not None:
            body["cutoff"] = dict(cutoff)
        if details:
            body["details"] = dict(details)
        self._add("decisions", path, kind, body)

    def rejected(self, kind: str, path: Path, what: Any, reason: str, *, details: Mapping[str, Any] | None = None) -> None:
        """A candidate that was considered and not emitted: a Field_Group, a rule, an enum, a Format, a Pattern, a name."""
        body: dict[str, Any] = {"candidate": what, "reason": reason}
        if details:
            body["details"] = dict(details)
        self._add("rejected", path, kind, body)

    def mark(self) -> Mark:
        """The place the next entry per Path is recorded at. Two marks delimit what was recorded between them."""
        return tuple(len(self._entries[section]) for section in PATH_SECTIONS)

    def forget_between(self, first: Mark, last: Mark) -> int:
        """Forget the entries per Path recorded from ``first`` up to ``last``; returns how many there were.

        This is how the entries of a subschema that is not emitted are removed: by when they were recorded, never
        by their Path, where other entries may stand that are to stay. Marks taken before or after stay valid.
        The entries of Flagged_Items are not among them: ``forget_outliers`` is what discards those.
        """
        forgotten = 0
        for section, start, stop in zip(PATH_SECTIONS, first, last, strict=True):
            if section == "outliers":
                continue  # a Flagged_Item stays flagged, and keeps its entry, whatever becomes of the subschema (17.5)
            held = self._entries[section]
            for at in range(start, min(stop, len(held))):
                forgotten += held[at] is not None
                held[at] = None
        return forgotten

    def outlier(self, kind: str, path: Path | None, body: Mapping[str, Any]) -> None:
        """A Flagged_Item: a flagged document (no Path) or a flagged value at a Path."""
        self._add("outliers", path, kind, body)

    def outliers_abandoned(self, reason: str, discarded: int | None = None) -> None:
        """Outlier exclusion was abandoned, why, and how many Flagged_Items were discarded (17.9).

        The numbers of more than one call are added. A run abandons once: after the flagged documents are discarded
        no value is flagged (``robust.outliers.apply_document_flags``).
        """
        self._outliers_abandoned = reason
        if discarded is not None:
            self._outliers_discarded = (self._outliers_discarded or 0) + discarded

    def would_loosen(self, document: int, pointers: Sequence[str]) -> None:
        """Set, on the entry of a flagged whole document, the Constraints it would have loosened (17.5)."""
        for entry in self._entries["outliers"]:
            if entry is not None and entry[1] == "document" and entry[2].get("document") == document:
                entry[2]["loosened"] = list(pointers)

    def outlier_documents(self) -> set[int]:
        """The documents the entries of the Flagged_Items name."""
        return {int(entry[2]["document"]) for entry in self._entries["outliers"] if entry is not None}

    def forget_outliers(self) -> int:
        """Forget every Flagged_Item recorded so far; returns how many there were. Marks taken earlier stay valid."""
        held = self._entries["outliers"]
        forgotten = sum(1 for entry in held if entry is not None)
        held[:] = [None] * len(held)
        return forgotten

    def soundness(self, kind: str, path: Path | None, body: Mapping[str, Any]) -> None:
        """An entry of the soundness loop: the counts of a version, a removed Constraint, a relaxation."""
        self._add("soundness", path, kind, body)

    def nearest(self, kind: str, path: Path | None, body: Mapping[str, Any]) -> None:
        """A nearest-known-schema result."""
        self._add("nearest", path, kind, body)

    # --- sections set as a whole ----------------------------------------------------------------

    def versions(self, **facts: Any) -> None:
        """The Schema_Versions of the run: the ordering key, the change-point criterion values, the segments."""
        self._versions.update(facts)

    def kernel(self, **facts: Any) -> None:
        """The Kernel in use: its version, the digest of its compiled source, the verified-build stamp."""
        self._kernel.update(facts)

    # --- entries collected elsewhere ------------------------------------------------------------

    def absorb(self, other: ReportBuilder) -> Mark:
        """Take what a work unit recorded in a builder of its own: the reads, the substitutions and the entries per Path.

        What was read or substituted in several units is listed once. The facts of the run as a whole (its
        metadata, timings, versions, status) are recorded by the run and never by a unit. Returns the mark the
        unit's entries start at here: a mark of the unit's builder, shifted by it, is a mark of this one.
        """
        start = self.mark()
        for mine, theirs, what in (
            (self._thresholds, other._thresholds, "Learned_Threshold"), (self._resources, other._resources, "Resource_Parameter"),
        ):  # fmt: skip
            for name, entry in theirs.items():
                self._read(mine, what, name, entry)
        for substitution in other._substitutions.values():
            self.substitution(substitution)
        for section, entries in other._entries.items():
            self._entries[section] += entries
        return start

    # --- timings and status ---------------------------------------------------------------------

    def timing(self, stage: str, seconds: float) -> None:
        """Wall-clock seconds spent in a stage; several entries of one stage are added up."""
        if not isinstance(seconds, int | float) or isinstance(seconds, bool) or not math.isfinite(seconds) or seconds < 0:
            raise ValueError(f"a stage timing is a non-negative number of seconds, not {seconds!r}")
        self._timings.setdefault(stage, []).append(float(seconds))

    def status_ok(self) -> None:
        self._status = {"state": "ok"}

    def status_failed(self, stage: str, error: str) -> None:
        self._status = {"state": "failed", "stage": stage, "error": error}

    # --- the report -----------------------------------------------------------------------------

    def _listed(self, section: str) -> list[dict[str, Any]]:
        out = []
        for path, kind, body in sorted((entry for entry in self._entries[section] if entry is not None), key=_entry_order):
            entry: dict[str, Any] = {"kind": kind}
            if path is not None:
                entry["path"] = render(path)
            entry.update(body)
            out.append(entry)
        return out

    def build(self) -> InferenceReport:
        """The report of everything recorded so far. A run that has not set its status is ``failed`` at an unknown stage."""
        errors = sorted(self._parse_errors, key=lambda e: (e["source"], e.get("line", -1), e.get("document", -1), e["message"]))
        run = {name: self._run[name] for name in sorted(self._run)}
        outliers: dict[str, Any] = {"items": self._listed("outliers")}
        if self._outliers_abandoned is not None:
            outliers["abandoned"] = self._outliers_abandoned
        if self._outliers_discarded is not None:
            outliers["discarded"] = self._outliers_discarded
        substitutions = [
            {"name": s.name, "technique": s.technique, "kind": s.kind, "reason": s.reason, "fallback": s.fallback}
            for s in (self._substitutions[triple] for triple in sorted(self._substitutions))
        ]
        status = self._status if self._status is not None else {"state": "failed", "stage": "unknown", "error": "the run did not finish"}
        return InferenceReport(
            {
                "run": run,
                "ingestion": {"errors": errors, "skipped": self._skipped},
                "thresholds": [self._thresholds[name] for name in sorted(self._thresholds)],
                "resources": [self._resources[name] for name in sorted(self._resources)],
                "substitutions": substitutions,
                "outliers": outliers,
                "versions": {name: self._versions[name] for name in sorted(self._versions)},
                "decisions": self._listed("decisions"),
                "rejected": self._listed("rejected"),
                "soundness": self._listed("soundness"),
                "kernel": {name: self._kernel[name] for name in sorted(self._kernel)},
                "nearest": self._listed("nearest"),
                "timings": {stage: math.fsum(self._timings[stage]) for stage in sorted(self._timings)},
                "status": dict(status),
            }
        )


class InferenceError(Exception):
    """A run that could not finish. It carries the stage that failed and the Inference_Report as far as it got."""

    def __init__(self, stage: str, partial_report: InferenceReport, message: str = "") -> None:
        super().__init__(f"{stage}: {message}" if message else stage)
        self.stage = stage
        self.partial_report = partial_report
        self.message = message

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.stage, self.partial_report, self.message)


class NoDocumentsError(InferenceError):
    """No document could be read from the inputs (Requirement 1.7)."""
