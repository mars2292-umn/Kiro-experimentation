"""The benchmark smoke tests (task 40.8): ``jsinfer split`` and the three ``jsinfer bench`` studies, end to end on the fixture.

The commands run once for the module, with the Inferrer, Naive_Merge and five stub Baselines: one that succeeds, one
that exits with an error, one that writes what is no JSON, one that does not end in time, and one that cannot be
started. What the tests look at is the wiring, not the numbers.
"""

from __future__ import annotations

import contextlib
import io
import itertools
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import pytest

from jsinfer import cli
from jsinfer.bench import harness
from jsinfer.bench.reporting import PRIMARY_TITLE, SYNTHETIC_TITLE, latex_text, read_csv, read_json
from jsinfer.bench.splits import SPLITS, CorpusManifest, SchemaSplit
from jsinfer.config import registry
from tests.bench_smoke import fixture

STUDIES = ("synthetic", "real", "ablation")
SYSTEMS = ("inferrer", "naive_merge", *fixture.MODES, "absent")
STATUS = {"inferrer": "schema", "naive_merge": "schema", **fixture.OUTCOMES}
SHEETS = ("aggregates", "paired", "operators", "inclusion", "certification", "datasets", "excluded")
ABSENT = ("absent (stub)", "the stub is not installed")
ENABLED = [spec.id for spec in registry.TECHNIQUES.values() if spec.default_enabled]


@dataclass
class Ran:
    directory: Path
    codes: dict[str, int]
    logs: dict[str, list[dict[str, Any]]]
    errors: dict[str, str]
    split: SchemaSplit

    def rows(self, study: str, sheet: str) -> list[dict[str, str]]:
        return read_csv(self.directory / "out" / study / f"{sheet}.csv")

    def text(self, study: str, name: str) -> str:
        return (self.directory / "out" / study / name).read_text(encoding="utf-8")


@pytest.fixture(scope="module")
def ran(tmp_path_factory: pytest.TempPathFactory) -> Ran:
    directory = tmp_path_factory.mktemp("smoke")
    config = fixture.build(directory)
    log: list[dict[str, Any]] = []
    found = Ran(directory, {}, {}, {}, None)  # type: ignore[arg-type]
    configured = harness.adapters_of
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(harness, "adapters_of", lambda config: [fixture.Watched(one, log) for one in (*configured(config), *fixture.stubs(directory))])
        found.codes["split"] = cli.main(["split", "-c", str(config)])
        found.split = SchemaSplit.load(directory / "split.json")
        fixture.bundle(directory, "bundle", found.split, found.split.ids("train"))
        for study in STUDIES:
            before = len(log)
            found.codes[study] = cli.main(["bench", study, "-c", str(config)])
            found.logs[study] = log[before:]
        # A Model_Bundle that was trained on a held-out schema.
        fixture.bundle(directory, "leaky", found.split, [*found.split.ids("train"), fixture.KNOWN])
        leaky = fixture.configure(directory, "leaky", "leaky-out")
        for study in STUDIES:
            before, said = len(log), io.StringIO()
            with contextlib.redirect_stderr(said):
                found.codes[f"leaky {study}"] = cli.main(["bench", study, "-c", str(leaky)])
            found.logs[f"leaky {study}"], found.errors[study] = log[before:], said.getvalue()
    return found


def test_split_assigns_the_five_schemas(ran: Ran) -> None:
    assert ran.codes["split"] == 0
    assert sorted(entry.id for entry in ran.split.schemas) == sorted(f"schemastore:{name}" for name in fixture.SCHEMAS) and all(ran.split.ids(name) for name in SPLITS)
    # The schemas with test files are the known schemas of Real_Datasets, and so are held out.
    assert ran.split.ids("heldout") == ["schemastore:order", "schemastore:person"] and ran.split.seed == 7
    corpus = CorpusManifest.load(ran.directory / "corpus" / "manifest.json")
    entry = corpus.entry("schemastore:order")
    assert entry is not None and entry.catalog == ("Order",) and len(entry.positives) == 2 and len(entry.negatives) == 1 and entry.snapshot == fixture.REVISION


def by_file(log: list[dict[str, Any]]) -> dict[Path, list[dict[str, Any]]]:
    found: dict[Path, list[dict[str, Any]]] = {}
    for entry in log:
        found.setdefault(entry["file"], []).append(entry)
    return found


def check_wiring(ran: Ran, study: str, sheet: str, datasets: list[str], files: int) -> None:
    """What holds for the synthetic and for the real-data benchmark alike."""
    assert ran.codes[study] == 0
    rows = ran.rows(study, sheet)
    # Every system has its one result for every dataset, and a stub's failure has its kind.
    assert [(row["dataset"], row["system"]) for row in rows] == [(dataset, system) for dataset in datasets for system in SYSTEMS]
    assert all(row["status"] == STATUS[row["system"]] for row in rows), [(row["system"], row["status"], row["detail"]) for row in rows]
    assert all(row["recall"] == f"missing: {reason}" for row in rows for name, reason in (("failing", "error"), ("invalid", "error"), ("slow", "timeout"), ("absent", "unavailable")) if row["system"] == name)
    assert all(row["recall"] not in ("", "undefined") and not row["recall"].startswith("missing") for row in rows if row["system"] in ("inferrer", "naive_merge", "succeeding"))
    assert {row["seed"] for row in rows} == {"7"} and {row["configuration"] for row in rows} == {"default"}
    counts = {(row["system"], row["metric"]): row for row in ran.rows(study, "aggregates") if row["group"] == rows[0]["group"]}
    assert (counts["failing", "recall"]["failures"], counts["invalid", "recall"]["failures"], counts["slow", "recall"]["timeouts"]) == (str(len(datasets)),) * 3
    assert counts["slow", "recall"]["failures"] == "0" and counts["inferrer", "recall"]["missing_combinations"] == "0" and counts["failing", "recall"]["count"] == "0"

    # Every system that runs read the same files, and the runs were made one at a time.
    log = ran.logs[study]
    read = by_file(log)
    assert len(read) == files
    for entries in read.values():
        assert [entry["system"] for entry in entries] == [name for name in SYSTEMS if name != "absent"] and len({entry["content"] for entry in entries}) == 1
    assert all(later["start"] >= earlier["end"] for earlier, later in itertools.pairwise(log)) and len(log) == files * (len(SYSTEMS) - 1)

    # The unavailable system is marked in every results file and in every table of both summaries.
    for name in (sheet, *SHEETS):
        from_csv, from_json = ran.rows(study, name), read_json(ran.directory / "out" / study / f"{name}.json")
        assert from_csv == from_json, name  # the CSV and the JSON file agree
        if name not in ("datasets", "excluded"):
            marked = [row for row in from_csv if row["system"] == "absent"]
            assert marked and all((row["status"], row["label"], row["detail"]) == ("unavailable", *ABSENT) for row in marked), name
    markdown, latex = ran.text(study, "summary.md"), ran.text(study, "summary.tex")
    sections = markdown.split("## ")[1:]
    assert sections and all(f"| {ABSENT[0]} | unavailable ({ABSENT[1]}) |" in section or f"{ABSENT[0]} is unavailable ({ABSENT[1]})." in section for section in sections)
    assert latex.count("\\begin{longtable}") == len(sections) == latex.count(latex_text(ABSENT[0]))

    # Every run of the Inferrer is certified, and no difference is reported where none was looked for.
    certified = [row for row in ran.rows(study, "certification") if row["system"] == "inferrer"]
    assert certified and all(row["certified"] == row["runs"] != "0" and (row["failed"], row["skipped"], row["verdict_differences"]) == ("0", "0", "not checked") for row in certified)
    assert int(certified[0]["runs"]) == files and [row for row in ran.rows(study, "certification") if row["system"] not in ("inferrer", "absent")] == []
    assert f"| jsinfer | {files} | {files} | 0 | 0 | not checked |" in markdown and f"jsinfer & {files} & {files} & 0 & 0 & not checked &" in latex
    mine = [row for row in rows if row["system"] == "inferrer"]
    assert all(row["certified"] != "0" and row["certification_failed"] == "0" and row["verdict_differences"] == "not checked" for row in mine)


def test_the_synthetic_benchmark(ran: Ran) -> None:
    check_wiring(ran, "synthetic", "per-schema", ["schemastore:order", "schemastore:person"], files=2)
    assert not (ran.directory / "out" / "synthetic" / "per-dataset.csv").exists()
    assert all(entry["content"].count(b"\n") == 8 for entry in ran.logs["synthetic"])  # the training collection of the configured size
    assert ran.text("synthetic", "summary.md").startswith(f"## {SYNTHETIC_TITLE}: training size 8\n")
    assert {row["relation"] for row in ran.rows("synthetic", "inclusion")} >= {"equivalent", "undecided", "unsupported"}
    assert {row["group"] for row in ran.rows("synthetic", "operators") if row["group"]} == {"synthetic-8"}


def test_the_real_benchmark_and_its_tables_first(ran: Ran) -> None:
    check_wiring(ran, "real", "per-dataset", ["orders", "schemastore:order#tests"], files=4)
    assert not (ran.directory / "out" / "real" / "per-schema.csv").exists()
    assert [(row["dataset"], row["n"], row["folds"], row["negatives"], row["size_group"]) for row in ran.rows("real", "datasets")] == [
        ("orders", "3", "2", "generated", "3 to 5"), ("schemastore:order#tests", "2", "2", "supplied", "2"),
    ]  # fmt: skip
    assert [(row["id"], row["reason"]) for row in ran.rows("real", "excluded")] == [("schemastore:person#tests", "fewer than 2 positive documents remain")]
    assert {row["group"] for row in ran.rows("real", "aggregates") if row["group"]} == {"real", "real, 2 documents", "real, 3 to 5 documents"}
    assert ran.text("real", "summary.md").startswith(f"## {PRIMARY_TITLE}\n") and "\\caption{" + latex_text(PRIMARY_TITLE) + "}" in ran.text("real", "summary.tex").split("\\end{longtable}")[0]


def test_the_ablation_study(ran: Ran) -> None:
    assert ran.codes["ablation"] == 0
    names = ["default", *(f"without {id}" for id in ENABLED)]
    for sheet, datasets in (("per-schema", ["schemastore:order", "schemastore:person"]), ("per-dataset", ["orders", "schemastore:order#tests"])):
        rows = ran.rows("ablation", sheet)
        assert [(row["dataset"], row["configuration"]) for row in rows] == [(dataset, name) for dataset in datasets for name in names]
        assert all((row["system"], row["status"], row["seed"]) == ("inferrer", "schema", "7") for row in rows), [(row["configuration"], row["status"], row["detail"]) for row in rows]
        assert [row["ablated_technique"] for row in rows[: len(names)]] == ["", *ENABLED] and all(row["ablated_technique"] in row["disabled_techniques"].split() for row in rows[1 : len(names)])
        assert all(row["certified"] == "" for row in rows) and rows == read_json(ran.directory / "out" / "ablation" / f"{sheet}.json")  # an ablation run is not certified
    differences = ran.rows("ablation", "paired")
    assert {row["ablated_technique"] for row in differences} == set(ENABLED) and {row["group"] for row in differences} == {"real", "real, 2 documents", "real, 3 to 5 documents", "synthetic-8"}
    assert all(row["configuration"] == f"without {row['ablated_technique']}" and row["pairs"] in ("0", "1", "2") for row in differences)
    assert ran.rows("ablation", "certification") == [] and ran.logs["ablation"] == []
    # The Real_Dataset tables come before the synthetic ones, in both summaries.
    for text, mark in ((ran.text("ablation", "summary.md"), "## "), (ran.text("ablation", "summary.tex"), "\\caption{")):
        titles = [part.split("\n")[0] for part in text.split(mark)[1:]]
        first = next(at for at, title in enumerate(titles) if "training size" in title)
        assert titles[0].startswith(latex_text(PRIMARY_TITLE) if mark != "## " else PRIMARY_TITLE) and first > 0
        assert not any("training size" in title for title in titles[:first]) and all("training size" in title or title.startswith("Held") for title in titles[first:])


@pytest.mark.parametrize("study", STUDIES)
def test_a_model_bundle_trained_on_a_held_out_schema_ends_the_command_before_any_run(ran: Ran, study: str) -> None:
    assert ran.codes[f"leaky {study}"] == 1 and ran.logs[f"leaky {study}"] == []
    assert "the benchmark was not run" in ran.errors[study] and repr(fixture.KNOWN) in ran.errors[study]
    assert not (ran.directory / "leaky-out").exists()
