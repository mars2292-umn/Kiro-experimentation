"""The stored results of a benchmark, and what a restart reuses of them (Requirement 35.9, Property 59).

Every combination of a system, a dataset and a configuration has a resume key, which is the name of its results
file: the digest ``result_key`` takes over the system, the dataset with its Dataset_Group, training size, fold and
contamination rate, the identifier of the configuration, the seed, the *stamp* of the system, and the digest of
the run's *inputs*: the bytes of the file of documents the system reads, the identifiers of the excluded schemas,
and what the returned schema is evaluated with (the truth, the Positive_Documents and Negative_Documents, the
settings of the configuration). So another number of held-out documents or folds, another setting of the
mutations or the generator, or an edited dataset reuses no stored result. The stamp is a digest of

- the label of the system;
- what ``describe`` gives: the version, every argument and every option, which for the Inferrer is the whole
  Run_Configuration, and the runtime;
- what the adapter's ``resume_identity`` gives, when it has one: for the Inferrer whether and how its runs are
  certified, and the digest of the Model_Bundle's manifest;
- the digest of the ``jsinfer`` sources: every file of the installed package.

So a change of the code, a retrained Model_Bundle, or another argument of a Baseline reuses no stored result.

A result is written to ``<out>/<key>.json`` through a temporary file that is renamed into place, and only then
is the completion marker ``<out>/<key>.done`` written. ``ResultStore.load`` gives a stored result when both are
there and the result parses as the result of that key; otherwise ``discard`` removes what is there (a result
without a marker, a marker without a result, a temporary file) and the combination is computed again.
``run_combination`` asks the store before it runs anything, and returns the result as the store reads it back, so
a row is the same whether it was computed in this process or reused. Nothing is stored for a system that cannot
be started: nothing ran, and whether it can be started is asked again on every start.
"""

from __future__ import annotations

import functools
import hashlib
import json
import os
from dataclasses import fields
from pathlib import Path
from typing import Any, Final

import jsinfer
from jsinfer.bench.baselines.base import BaselineAdapter, BaselineInfo, Certification, Translation
from jsinfer.bench.runner import FORMAT, Combination, MetricValue, Missing, Result, result_file, write_result
from jsinfer.core.determinism import digest

MARKER_SUFFIX: Final = ".done"
PARTIAL_SUFFIX: Final = ".json.tmp"
_SKIPPED: Final = ("__pycache__",)


@functools.cache
def sources_digest() -> str:
    """The SHA-256 over every file of the ``jsinfer`` package: its path in the package, then its bytes."""
    root = Path(jsinfer.__file__).resolve().parent
    found = hashlib.sha256()
    for path in sorted(one for one in root.rglob("*") if one.is_file() and not any(part in _SKIPPED for part in one.relative_to(root).parts)):
        if path.suffix in (".pyc", ".pyo"):
            continue
        name = path.relative_to(root).as_posix().encode("utf-8")
        content = path.read_bytes()
        found.update(len(name).to_bytes(8, "big") + name + len(content).to_bytes(8, "big") + content)
    return found.hexdigest()


def stamp_of(adapter: BaselineAdapter, info: BaselineInfo) -> str:
    """The stamp of a system: its label, its description, its own identity, and the digest of the sources."""
    identity = getattr(adapter, "resume_identity", None)
    described = {"version": info.version, "arguments": list(info.arguments), "options": dict(info.options), "runtime": info.runtime}
    return digest([adapter.label, described, identity() if callable(identity) else None, sources_digest()])[:32]


def _metric(held: Any) -> MetricValue:
    if "missing" in held:
        return Missing(held["missing"], held["detail"])
    return None if held.get("undefined") else held["value"]


def _pairs(held: Any) -> tuple[tuple[Any, ...], ...]:
    return tuple(tuple(one) for one in held)


def result_from_json(held: Any) -> Result:
    """The result a results file holds. ``ValueError`` when it is not the file of a complete result of this format."""
    try:
        if held["format"] != FORMAT or held["complete"] is not True:
            raise ValueError("not a complete result of this format")
        info, translation, certification = held["info"], held["translation"], held["certification"]
        result = Result(
            held["system"], held["label"], Combination(**{one.name: held[one.name] for one in fields(Combination)}), held["configuration"], held["outcome"],
            {name: _metric(value) for name, value in held["metrics"].items()}, held["detail"],
            None if info is None else BaselineInfo(info["version"], tuple(info["arguments"]), info["options"], info["runtime"]),
            None if translation is None else Translation(**{**translation, "translated": _pairs(translation["translated"]), "unsupported": _pairs(translation["unsupported"])}),
            tuple(held["repairs"]), None if certification is None else Certification(**certification),
            held["seconds"], held["peak_rss_mb"], held["exit_status"], held["stderr"], held["schema"], held["details"], held["stamp"],
            held.get("inputs", ""),
        )  # fmt: skip
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError(f"not a result: {type(error).__name__}: {error}") from None
    if result.key != held["key"]:
        raise ValueError("the result is not the one its key names")
    return result


class ResultStore:
    """The results of the combinations below one directory."""

    def __init__(self, out: Path) -> None:
        self.out = out

    def file(self, key: str) -> Path:
        return result_file(self.out, key)

    def marker(self, key: str) -> Path:
        return self.out / f"{key}{MARKER_SUFFIX}"

    def partial(self, key: str) -> Path:
        return self.out / f"{key}{PARTIAL_SUFFIX}"

    def load(self, key: str) -> Result | None:
        """The stored result of a key: its marker is there, and its file parses as the result of the key."""
        if not self.marker(key).is_file():
            return None
        try:
            result = result_from_json(json.loads(self.file(key).read_text(encoding="utf-8")))
        except (OSError, ValueError, RecursionError):
            return None
        return result if result.key == key else None

    def discard(self, key: str) -> None:
        """Remove what an interrupted run left of a key."""
        for path in (self.marker(key), self.file(key), self.partial(key)):
            path.unlink(missing_ok=True)

    def store(self, result: Result) -> Result:
        """Write a result, then its marker; the result as a restart reads it."""
        key = result.key
        self.marker(key).unlink(missing_ok=True)  # the file is replaced: until it is, nothing says it is complete
        written = write_result(self.out, result)
        self.mark(key)
        return result_from_json(json.loads(written.read_text(encoding="utf-8")))

    def mark(self, key: str) -> None:
        with open(self.marker(key), "w", encoding="utf-8") as target:
            target.write(key + "\n")
            target.flush()
            os.fsync(target.fileno())


def comparable(result: Result) -> dict[str, Any]:
    """A result without what a recomputation measures anew: the seconds and the peak memory of the run and of its check."""
    held = result.to_json()
    held["seconds"] = held["peak_rss_mb"] = None
    held["metrics"] = {name: value for name, value in held["metrics"].items() if name not in ("runtime_s", "peak_memory_mb")}
    if held["certification"] is not None:
        held["certification"] = {**held["certification"], "seconds": 0.0}
    return held


__all__ = ["MARKER_SUFFIX", "PARTIAL_SUFFIX", "ResultStore", "comparable", "result_from_json", "sources_digest", "stamp_of"]
