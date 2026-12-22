"""The benchmark smoke tests of task 53: resume, the calibration study and the robustness study, end to end on the fixture.

The commands run once for the module, in one results directory, with the Inferrer, Naive_Merge, the ReCG
reimplementation and three stub Baselines (one that succeeds, one that fails, one that cannot be started):

1. ``jsinfer bench synthetic`` is interrupted when its third combination starts;
2. it is started again, and a third time;
3. ``jsinfer bench calibration``, whose runs are the Inferrer's of the synthetic benchmark;
4. ``jsinfer bench robustness``, whose uncontaminated runs are those of the synthetic benchmark.
"""

from __future__ import annotations

import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import pytest
import tomli_w

from jsinfer import cli
from jsinfer.bench import harness, studies
from jsinfer.bench.baselines.recg import REIMPLEMENTATION_LABEL
from jsinfer.bench.reporting import latex_text, read_csv, read_json
from jsinfer.bench.resume import MARKER_SUFFIX
from jsinfer.bench.splits import SchemaSplit
from tests.bench_smoke import fixture

RATES = (0.2, 0.5)
SIZE = 8
RUNNING = ("inferrer", "naive_merge", "recg", "succeeding", "failing")
HELDOUT = ("schemastore:order", "schemastore:person")
ORDER = [(dataset, system) for dataset in HELDOUT for system in RUNNING]
"""The combinations of the synthetic benchmark in the order they run."""


class Stop(BaseException):
    """The benchmark is ended from outside."""


class Stopping(fixture.Watched):
    """A watched system; the benchmark is ended when the run of a given number starts."""

    def __init__(self, inner: Any, log: list[dict[str, Any]], stop_at: int | None) -> None:
        super().__init__(inner, log)
        self.stop_at = stop_at

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float, exclude_ids: tuple[str, ...] = ()) -> Any:
        if self.stop_at is not None and len(self.log) == self.stop_at:
            raise Stop
        return super().run(docs_jsonl, out, timeout_s, exclude_ids)


@dataclass
class Ran:
    directory: Path
    logs: dict[str, list[dict[str, Any]]] = field(default_factory=dict)
    codes: dict[str, int] = field(default_factory=dict)
    files: dict[str, dict[str, bytes]] = field(default_factory=dict)
    stored: dict[str, set[str]] = field(default_factory=dict)

    @property
    def out(self) -> Path:
        return self.directory / "out"

    def rows(self, study: str, sheet: str) -> list[dict[str, str]]:
        return read_csv(self.out / study / f"{sheet}.csv")

    def text(self, study: str, name: str) -> str:
        return (self.out / study / name).read_text(encoding="utf-8")

    def systems(self, step: str) -> list[str]:
        return [entry["system"] for entry in self.logs[step]]


@pytest.fixture(scope="module")
def ran(tmp_path_factory: pytest.TempPathFactory) -> Ran:
    directory = tmp_path_factory.mktemp("studies")
    built = fixture.build(directory)
    tables = tomllib.loads(built.read_text(encoding="utf-8"))
    tables["run"]["systems"] = ["inferrer", "naive_merge", "recg"]
    tables["robustness"] = {"rates": list(RATES)}
    config = directory / "bench-studies.toml"
    config.write_text(tomli_w.dumps(tables), encoding="utf-8")
    found = Ran(directory)
    log: list[dict[str, Any]] = []
    configured = harness.adapters_of
    stubs = [stub for stub in fixture.stubs(directory) if stub.mode in ("succeeding", "failing", "absent")]

    def step(name: str, arguments: list[str], stop_at: int | None = None) -> None:
        before = len(log)
        with pytest.MonkeyPatch.context() as patch:
            patch.setattr(harness, "adapters_of", lambda config: [Stopping(one, log, None if stop_at is None else before + stop_at) for one in (*configured(config), *stubs)])
            try:
                found.codes[name] = cli.main([*arguments, "-c", str(config)])
            except Stop:
                found.codes[name] = -1
        found.logs[name] = log[before:]
        found.stored[name] = {path.name for path in found.out.iterdir() if path.is_file()} if found.out.is_dir() else set()
        study = found.out / arguments[1]
        found.files[name] = {path.name: path.read_bytes() for path in sorted(study.iterdir())} if study.is_dir() else {}

    assert cli.main(["split", "-c", str(config)]) == 0
    split = SchemaSplit.load(directory / "split.json")
    fixture.bundle(directory, "bundle", split, split.ids("train"))
    step("interrupted", ["bench", "synthetic"], stop_at=2)
    step("restarted", ["bench", "synthetic"])
    step("again", ["bench", "synthetic"])
    step("calibration", ["bench", "calibration"])
    step("robustness", ["bench", "robustness"])
    return found


def datasets(entries: list[dict[str, Any]]) -> list[tuple[str, str]]:
    """The combinations a step ran, each as its dataset and its system."""
    named = {studies.data_directory(Path("x"), dataset).name: dataset for dataset in HELDOUT}
    return [(named[entry["file"].parent.name], entry["system"]) for entry in entries]


def test_an_interrupted_benchmark_leaves_its_finished_combinations(ran: Ran) -> None:
    assert ran.codes["interrupted"] == -1 and datasets(ran.logs["interrupted"]) == ORDER[:2] and ran.files["interrupted"] == {}
    stored = ran.stored["interrupted"]
    assert len(stored) == 4 and sorted(name.rpartition(".")[2] for name in stored) == ["done", "done", "json", "json"]


def test_the_restart_runs_the_combinations_that_were_not_finished(ran: Ran) -> None:
    assert ran.codes["restarted"] == 0 and datasets(ran.logs["restarted"]) == ORDER[2:]
    stored = ran.stored["restarted"]
    assert len(stored) == 2 * len(ORDER) and sum(name.endswith(MARKER_SUFFIX) for name in stored) == len(ORDER) and not any(name.endswith(".tmp") for name in stored)
    rows = ran.rows("synthetic", "per-schema")
    assert sorted((row["dataset"], row["system"]) for row in rows if row["status"] != "unavailable") == sorted(ORDER)
    assert {row["system"]: row["status"] for row in rows} == {"inferrer": "schema", "naive_merge": "schema", "recg": "schema", "succeeding": "schema", "failing": "error exit", "absent": "unavailable"}


def test_a_start_with_everything_stored_runs_nothing_and_writes_the_same_files(ran: Ran) -> None:
    assert ran.codes["again"] == 0 and ran.logs["again"] == [] and ran.stored["again"] == ran.stored["restarted"]
    assert ran.files["again"] == ran.files["restarted"] and "summary.md" in ran.files["again"]


def test_the_reimplementation_of_recg_is_named_in_every_output(ran: Ran) -> None:
    assert {row["label"] for row in ran.rows("synthetic", "per-schema") if row["system"] == "recg"} == {REIMPLEMENTATION_LABEL}
    assert any(row["label"] == REIMPLEMENTATION_LABEL for row in read_json(ran.out / "synthetic" / "aggregates.json"))
    assert REIMPLEMENTATION_LABEL in ran.text("synthetic", "summary.md") and latex_text(REIMPLEMENTATION_LABEL) in ran.text("synthetic", "summary.tex")
    assert {row["label"] for row in ran.rows("robustness", "runs") if row["system"] == "recg"} == {REIMPLEMENTATION_LABEL}
    assert REIMPLEMENTATION_LABEL in ran.text("robustness", "summary.md") and latex_text(REIMPLEMENTATION_LABEL) in ran.text("robustness", "summary.tex")


def test_the_calibration_study_reuses_the_inferrers_runs(ran: Ran) -> None:
    assert ran.codes["calibration"] == 0 and ran.logs["calibration"] == []
    assert sorted(ran.files["calibration"]) == ["bins.csv", "bins.json", "calibration.csv", "calibration.json", "summary.md", "summary.tex"]
    bins, errors = ran.rows("calibration", "bins"), ran.rows("calibration", "calibration")
    assert bins == read_json(ran.out / "calibration" / "bins.json") and errors == read_json(ran.out / "calibration" / "calibration.json")
    everything = [row for row in bins if row["kind"] == "all"]
    assert len(everything) == 15 and len(bins) == 15 * 8 and [row["bin"] for row in everything] == [str(at) for at in range(15)]
    total = errors[0]
    assert total["kind"] == "all" and total["runs"] == "2" and total["runs_without_confidences"] == "0" and total["bins"] == "15"
    assert int(total["constraints"]) == sum(int(row["count"]) for row in everything) > 0 and 0.0 <= float(total["expected_calibration_error"]) <= 1.0
    assert sum(int(row["constraints"]) for row in errors[1:]) == int(total["constraints"])
    for row in everything:
        assert (row["mean_confidence"] == "not computable") == (row["count"] == "0") == (row["fraction_correct"] == "not computable")
        if row["count"] != "0":
            assert float(row["lower"]) <= float(row["mean_confidence"]) <= float(row["upper"]) and 0.0 <= float(row["fraction_correct"]) <= 1.0
    assert studies.CALIBRATION_TITLE in ran.text("calibration", "summary.md") and "longtable" in ran.text("calibration", "summary.tex")


def test_the_robustness_study_runs_every_system_on_the_same_contaminated_file(ran: Ran) -> None:
    assert ran.codes["robustness"] == 0
    log = ran.logs["robustness"]
    # The uncontaminated runs are those of the synthetic benchmark: nothing of them ran again.
    assert log and all("contaminated" in entry["file"].name for entry in log)
    runs, skipped = ran.rows("robustness", "runs"), ran.rows("robustness", "skipped")
    assert runs == read_json(ran.out / "robustness" / "runs.json")
    made = {(row["dataset"], row["rate"]) for row in runs}
    assert made | {(row["dataset"], row["rate"]) for row in skipped} == {(dataset, repr(rate)) for dataset in HELDOUT for rate in RATES} and made
    assert all(row["reason"] == studies.TOO_FEW and row["training_size"] == str(SIZE) for row in skipped)
    by_file: dict[Path, list[dict[str, Any]]] = {}
    for entry in log:
        by_file.setdefault(entry["file"], []).append(entry)
    assert len(by_file) == len(made) and all([entry["system"] for entry in entries] == list(RUNNING) for entries in by_file.values())
    assert len(runs) == len(made) * len(RUNNING)
    for row in runs:
        added = studies.corrupted_count(float(row["rate"]), SIZE)
        assert (int(row["added"]), int(row["documents"])) == (added, SIZE + added) and float(row["realized_fraction"]) == added / (SIZE + added)
        assert row["training_size"] == str(SIZE) and row["clean_status"] == row["status"] == {"failing": "error exit"}.get(row["system"], "schema")
        if row["system"] in ("inferrer", "naive_merge", "recg"):
            assert float(row["recall_change"]) == float(row["recall"]) - float(row["clean_recall"])
            assert float(row["negative_rejection_change"]) == float(row["negative_rejection"]) - float(row["clean_negative_rejection"])
            assert 0 <= int(row["loosened_constraints"]) <= int(row["clean_constraints"])
        if row["system"] == "failing":
            assert row["recall"] == "missing: error" and row["recall_change"] == row["loosened_constraints"] == "not computable"
    # Every system read the file with the corrupted documents in it.
    assert all(len(entries[0]["content"].splitlines()) == SIZE + studies.corrupted_count(float(entries[0]["file"].stem.rpartition("-")[2]), SIZE) for entries in by_file.values())
    aggregates = ran.rows("robustness", "aggregates")
    assert {(row["system"], row["rate"]) for row in aggregates} == {(row["system"], row["rate"]) for row in runs}
    assert [row["system"] for row in ran.rows("robustness", "unavailable")] == ["absent"]
    summary = ran.text("robustness", "summary.md")
    assert studies.ROBUSTNESS_TITLE in summary and "absent (stub) did not run: the stub is not installed" in summary
    assert sorted(ran.files["robustness"]) == sorted([*(f"{name}.{kind}" for name in ("runs", "aggregates", "skipped", "unavailable") for kind in ("csv", "json")), "summary.md", "summary.tex"])
