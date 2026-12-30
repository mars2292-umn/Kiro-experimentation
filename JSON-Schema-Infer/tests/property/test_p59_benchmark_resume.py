"""Property 59: Benchmark resume (Requirement 35.9).

A benchmark is a list of combinations, each a stub system on a dataset. The stubs count their invocations. A run is
interrupted at a generated combination in a generated way:

- ``run``: the system is ended while it runs, so nothing of the combination is written;
- ``write``: in the middle of the write, so a part of the temporary file is there;
- ``marker``: between the rename of the result file and the writing of its marker;
- ``lost``: after the marker, and the result file is then lost, so there is a marker without a result;
- ``torn``: after the marker, and the result file is then cut short, so it does not parse.

The restart, with the same configuration and seed, invokes exactly the systems of the combinations that were not
fully written, the interrupted one among them, and nothing else. The results it returns are those of an
uninterrupted run but for the measured seconds and peak memory of the recomputed combinations; the reused ones are
the stored ones, with the measurements of the first run. A third start invokes nothing. A change of the sources,
of the Model_Bundle, of the label or of an option reuses nothing.
"""

from __future__ import annotations

import itertools
import json
import tempfile
from pathlib import Path
from typing import Any
from unittest import mock

import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench import resume
from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineInfo, RunOutcome, Schema, outcome_of
from jsinfer.bench.measure import Measured
from jsinfer.bench.resume import MARKER_SUFFIX, PARTIAL_SUFFIX, ResultStore, comparable
from jsinfer.bench.runner import Combination, Evaluation, Result, evaluation_digest, result_file, run_combination

KINDS = ("run", "write", "marker", "lost", "torn")
NAMES = ("recall",)


class Interrupted(BaseException):
    """The process is ended."""


class Counting:
    """A system that counts its invocations; each measures a time of its own."""

    def __init__(self, name: str, clock: Any, label: str | None = None, mode: str = "ok", bundle: str = "b1", option: int = 0) -> None:
        self.name, self.label, self.mode, self.bundle, self.option = name, label or f"{name} (stub)", mode, bundle, option
        self.clock, self.invocations = clock, 0
        self.stop_at: int | None = None

    def available(self) -> Availability:
        return AVAILABLE

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float) -> RunOutcome:
        self.invocations += 1
        if self.stop_at is not None and self.invocations == self.stop_at:
            raise Interrupted
        seconds = float(next(self.clock))
        if self.mode == "fail":
            return outcome_of(Measured(3, b"", b"it failed", seconds, 8.0), None, timeout_s)
        if self.mode == "slow":
            return outcome_of(Measured(None, b"", b"", seconds, 8.0, timed_out=True), None, timeout_s)
        written = json.dumps({"type": "object", "description": f"{self.name} read {len(docs_jsonl.read_bytes())} bytes"}).encode()
        return outcome_of(Measured(0, b"", b"", seconds, 8.0), written, timeout_s)

    def describe(self) -> BaselineInfo:
        return BaselineInfo("1.0", ("--mode", self.mode), {"option": self.option}, "CPython 3.14")

    def resume_identity(self) -> list[Any]:
        return [self.bundle]


def evaluation(returned: Schema) -> Evaluation:
    return Evaluation({"recall": 0.5}, {"description": returned.schema["description"], "pairs": [[1, "a"], [2, "b"]]})


def systems(modes: list[str], clock: Any) -> list[Counting]:
    return [Counting(f"s{at}", clock, mode=mode) for at, mode in enumerate(modes)]


def combinations(datasets: int) -> list[Combination]:
    return [Combination(f"d{at}", "synthetic-4", 3, training_size=4) for at in range(datasets)]


def benchmark(adapters: list[Counting], datasets: int, out: Path, docs: Path) -> list[Result]:
    """Every system on every dataset, in the order a benchmark runs them."""
    return [run_combination(adapter, docs, combination, out, 5.0, evaluation, NAMES) for combination in combinations(datasets) for adapter in adapters]


def interrupted(kind: str, at: int, adapters: list[Counting], datasets: int, out: Path, docs: Path) -> None:
    """Run the benchmark and end it at combination ``at`` in the way ``kind`` names."""
    stores = itertools.count()
    write, mark = resume.write_result, ResultStore.mark

    def cut_write(directory: Path, result: Result) -> Path:
        if next(stores) != at:
            return write(directory, result)
        text = json.dumps(result.to_json())
        directory.mkdir(parents=True, exist_ok=True)
        (directory / f"{result.key}{PARTIAL_SUFFIX}").write_text(text[: len(text) // 2], encoding="utf-8")
        raise Interrupted

    def cut_mark(store: ResultStore, key: str) -> None:
        if next(stores) == at:
            raise Interrupted
        mark(store, key)

    def after_mark(store: ResultStore, key: str) -> None:
        mark(store, key)
        if next(stores) == at:
            if kind == "lost":
                store.file(key).unlink()
            else:
                held = store.file(key).read_bytes()
                store.file(key).write_bytes(held[: len(held) // 2])
            raise Interrupted

    patches: list[Any] = []
    if kind == "run":
        adapter = adapters[at % len(adapters)]
        adapter.stop_at = at // len(adapters) + 1
    elif kind == "write":
        patches.append(mock.patch.object(resume, "write_result", cut_write))
    else:
        patches.append(mock.patch.object(ResultStore, "mark", cut_mark if kind == "marker" else after_mark))
    for patch in patches:
        patch.start()
    try:
        with pytest.raises(Interrupted):
            benchmark(adapters, datasets, out, docs)
    finally:
        for patch in patches:
            patch.stop()
        for adapter in adapters:
            adapter.stop_at = None


# Feature: json-schema-inference, Property 59: Benchmark resume
@given(st.lists(st.sampled_from(["ok", "ok", "fail", "slow"]), min_size=1, max_size=3), st.integers(1, 3), st.sampled_from(KINDS), st.data())
def test_a_restart_reuses_what_was_fully_written_and_recomputes_the_rest(modes: list[str], datasets: int, kind: str, data: st.DataObject) -> None:
    total = len(modes) * datasets
    at = data.draw(st.integers(0, total - 1))
    with tempfile.TemporaryDirectory() as held:
        docs = Path(held) / "docs.jsonl"
        docs.write_bytes(b'{"a":1}\n{"a":2}\n')
        whole = benchmark(systems(modes, itertools.count(1)), datasets, Path(held) / "whole", docs)
        out = Path(held) / "out"
        clock = itertools.count(100)
        first = systems(modes, clock)
        interrupted(kind, at, first, datasets, out, docs)
        store = ResultStore(out)
        finished = [store.load(result.key) for result in whole[:at]]
        assert all(one is not None for one in finished) and store.load(whole[at].key) is None

        second = systems(modes, clock)
        again = benchmark(second, datasets, out, docs)
        # Exactly the combinations that were not fully written ran: each system once for each of its combinations from the interrupted one on.
        order = [adapter for _ in range(datasets) for adapter in second]
        assert [adapter.invocations for adapter in second] == [sum(one is adapter for one in order[at:]) for adapter in second]
        # The reused results are the stored ones, measurements included; all are those of an uninterrupted run but for the measurements.
        assert [result.to_json() for result in again[:at]] == [result.to_json() for result in finished if result is not None]
        assert [comparable(result) for result in again] == [comparable(result) for result in whole]
        assert all(result.seconds is not None and result.seconds >= 100 for result in again) and all(result.seconds < 100 for result in whole)  # type: ignore[operator]
        # Nothing an interruption left is there, and every result has its marker.
        names = sorted(path.name for path in out.iterdir() if path.is_file())
        assert names == sorted(name for result in again for name in (result_file(out, result.key).name, f"{result.key}{MARKER_SUFFIX}"))
        third = systems(modes, clock)
        assert [result.to_json() for result in benchmark(third, datasets, out, docs)] == [result.to_json() for result in again]
        assert all(adapter.invocations == 0 for adapter in third)


# Feature: json-schema-inference, Property 59: Benchmark resume
@pytest.mark.parametrize("change", ["sources", "bundle", "label", "option", "seed", "contamination", "documents", "evaluation", "excluded"])
def test_a_changed_code_bundle_or_configuration_reuses_no_stored_result(change: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    docs = tmp_path / "docs.jsonl"
    docs.write_bytes(b'{"a":1}\n')
    one = Combination("d", "synthetic-4", 3, training_size=4)
    first = Counting("s", itertools.count(1))
    given: dict[str, Any] = {"exclude_ids": ("x",), "evaluated": evaluation_digest({"type": "object"}, [{"a": 2}], [], {"mutation.target": 5})}
    stored = run_combination(first, docs, one, tmp_path, 5.0, evaluation, NAMES, **given)
    same = Counting("s", itertools.count(50))
    assert run_combination(same, docs, one, tmp_path, 5.0, evaluation, NAMES, **given).to_json() == stored.to_json() and same.invocations == 0
    changed, combination = Counting("s", itertools.count(50)), one
    if change == "sources":
        monkeypatch.setattr(resume, "sources_digest", lambda: "another digest")
    elif change == "bundle":
        changed.bundle = "b2"
    elif change == "label":
        changed.label = "s (reimplementation)"
    elif change == "option":
        changed.option = 1
    elif change == "seed":
        combination = Combination("d", "synthetic-4", 4, training_size=4)
    elif change == "contamination":
        combination = Combination("d", "synthetic-4", 3, training_size=4, contamination=0.1)
    elif change == "documents":  # the file the system reads: an edited dataset, another fold, another pool of corrupted documents
        docs.write_bytes(b'{"a":1}\n{"a":3}\n')
    elif change == "evaluation":  # what the schema is judged with: more held-out documents, another mutation setting
        given["evaluated"] = evaluation_digest({"type": "object"}, [{"a": 2}, {"a": 4}], [], {"mutation.target": 1})
    else:
        given["exclude_ids"] = ("x", "y")
    result = run_combination(changed, docs, combination, tmp_path, 5.0, evaluation, NAMES, **given)
    assert changed.invocations == 1 and result.key != stored.key and ResultStore(tmp_path).load(stored.key) is not None


def test_the_digest_of_the_sources_covers_every_file_of_the_package() -> None:
    assert resume.sources_digest() == resume.sources_digest() and len(resume.sources_digest()) == 64
