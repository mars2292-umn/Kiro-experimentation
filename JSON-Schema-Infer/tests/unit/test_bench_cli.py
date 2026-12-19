"""The ``split`` and ``bench`` commands (task 40.7), with the Harness methods replaced."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
import tomli_w

from jsinfer import cli
from jsinfer.bench.harness import Harness
from jsinfer.bench.leakage import LeakageError
from jsinfer.bench.reporting import read_csv
from jsinfer.bench.runner import BenchConfig, ResultSet
from jsinfer.bench.splits import SPLITS, SchemaSplit, SplitFileError
from jsinfer.bench.studies import AblationRun, ablation_configs
from jsinfer.config.run_config import RunConfiguration
from tests.unit.test_reporting import real_set, result
from tests.unit.test_schema_split import TEN, corpus_of


def bench_toml(directory: Path, **tables: Any) -> str:
    held = {"run": {"out": "out", "seed": 3}, "corpus": {"manifest": "manifest.json", "split": "split.json"}, "resources": {"bootstrap.resamples": 50}}
    for name, table in tables.items():
        held[name] = {**held.get(name, {}), **table}
    (directory / "bench.toml").write_text(tomli_w.dumps(held), encoding="utf-8")
    return str(directory / "bench.toml")


def synthetic_set() -> ResultSet:
    return ResultSet((result("inferrer", "d1", recall=1.0), result("base", "d1", recall=0.5), result("inferrer", "d2", recall=0.5), result("base", "d2", recall=0.25)))


@pytest.mark.parametrize("arguments", [["bench"], ["bench", "synthetic"], ["bench", "calibration", "-c", "x"], ["bench", "-c", "x"], ["split"], ["bench", "real", "-c", "x", "--out", "y"], ["split", "-c"]])
def test_arguments_that_are_no_command(arguments: list[str], capsys: pytest.CaptureFixture[str]) -> None:
    with pytest.raises(SystemExit) as ended:
        cli.main(arguments)
    assert ended.value.code == 2 and "usage: jsinfer" in capsys.readouterr().err


@pytest.mark.parametrize("study", ["synthetic", "real", "ablation"])
def test_bench_runs_the_study_and_writes_its_files(study: str, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    called: list[tuple[str, BenchConfig]] = []
    configurations = ablation_configs(RunConfiguration.resolve())[:1]
    ablated = tuple(result("inferrer", f"d{at}", configuration=configurations[0].identifier, recall=0.25) for at in (1, 2))
    given = {"synthetic": synthetic_set(), "real": real_set(), "ablation": AblationRun(configurations, ResultSet((*synthetic_set().results, *ablated)), real_set())}
    for name, found in given.items():
        monkeypatch.setattr(Harness, name, lambda self, config, name=name, found=found: called.append((name, config)) or found)
    out = tmp_path / "out" / study
    out.mkdir(parents=True)
    (out / "aggregates.csv").write_text("of an earlier run", encoding="utf-8")

    assert cli.main(["bench", study, "-c", bench_toml(tmp_path)]) == 0
    assert [name for name, _ in called] == [study] and called[0][1].out == tmp_path / "out" and called[0][1].seed == 3
    printed = capsys.readouterr()
    written = sorted(path.name for path in out.iterdir())
    assert printed.err == "" and sorted(Path(line).name for line in printed.out.splitlines()) == written and all(Path(line).parent == out for line in printed.out.splitlines())
    expected = {"synthetic": ["per-schema"], "real": ["per-dataset"], "ablation": ["per-dataset", "per-schema"]}[study]
    sheets = sorted([*expected, "aggregates", "paired", "operators", "inclusion", "certification", "datasets", "excluded"])
    assert written == sorted([*(f"{name}.{kind}" for name in sheets for kind in ("csv", "json")), "summary.md", "summary.tex"])
    rows = read_csv(out / "aggregates.csv")  # the file that was there is replaced, and nobody is asked
    assert {row["system"] for row in rows} == {"inferrer", "base"} and {row["metric"] for row in rows} >= {"recall"}
    differences = [row for row in read_csv(out / "paired.csv") if row["metric"] == "recall" and row["group"] == "synthetic-10"]
    if study == "synthetic":
        assert [(row["system"], row["mean_difference"], row["pairs"], row["ablated_technique"]) for row in differences] == [("base", "0.375", "2", "")]
    if study == "ablation":  # the ablated configuration minus the default one, with the Technique named
        assert (differences[1]["configuration"], differences[1]["mean_difference"], differences[1]["ablated_technique"]) == (configurations[0].identifier, "-0.5", configurations[0].technique)
        assert "Ablation: the ablated minus the default Run_Configuration" in (out / "summary.md").read_text(encoding="utf-8")
    assert (out / "summary.md").read_text(encoding="utf-8").startswith("## Real_Dataset results (primary comparison)") == (study != "synthetic")


def test_the_resamples_and_the_seed_of_the_configuration_are_used(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    several = ResultSet(tuple(result("inferrer", f"d{at}", recall=value) for at, value in enumerate((0.1, 0.35, 0.5, 0.72, 0.9, 1.0))))
    monkeypatch.setattr(Harness, "synthetic", lambda self, config: several)
    intervals = []
    for seed, resamples in ((3, 50), (3, 50), (4, 50), (3, 7)):
        assert cli.main(["bench", "synthetic", "-c", bench_toml(tmp_path, run={"seed": seed}, resources={"bootstrap.resamples": resamples})]) == 0
        intervals.append([(row["interval_lower"], row["interval_upper"]) for row in read_csv(tmp_path / "out" / "synthetic" / "aggregates.csv")])
    assert intervals[0] == intervals[1] and len({json.dumps(found) for found in intervals}) == 3


def test_leakage_ends_the_command_before_anything_is_written(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    def leaking(self: Harness, config: BenchConfig) -> ResultSet:
        raise LeakageError({"s:a": "g1", "s:b": "g2"}, ("orders",), ("s:gone",))

    for study in ("synthetic", "real", "ablation"):
        monkeypatch.setattr(Harness, study, leaking)
        assert cli.main(["bench", study, "-c", bench_toml(tmp_path)]) == 1
        printed = capsys.readouterr()
        assert printed.out == "" and printed.err.startswith("jsinfer: the benchmark was not run:\n")
        assert all(name in printed.err for name in ("'s:a'", "'g1'", "'s:b'", "'g2'", "'orders'", "'s:gone'"))
        assert not (tmp_path / "out").exists()
    monkeypatch.setattr(Harness, "real", lambda self, config: (_ for _ in ()).throw(LeakageError(missing="the bundle has none")))
    assert cli.main(["bench", "real", "-c", bench_toml(tmp_path)]) == 1 and "no training manifest" in capsys.readouterr().err


def test_a_configuration_error_lists_every_problem(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(Harness, "synthetic", lambda self, config: pytest.fail("nothing is run"))
    wrong = bench_toml(tmp_path, run={"seed": -1}, data={"folds": 1, "training_sizes": []})
    for arguments in (["bench", "synthetic", "-c", wrong], ["split", "-c", wrong]):
        assert cli.main(arguments) == 2
        printed = capsys.readouterr()
        assert printed.out == "" and all(name in printed.err for name in ("run.seed", "data.folds", "data.training_sizes"))
    assert cli.main(["bench", "synthetic", "-c", str(tmp_path / "nowhere.toml")]) == 2 and "nowhere.toml" in capsys.readouterr().err
    assert not (tmp_path / "out").exists() and not (tmp_path / "split.json").exists()


def test_inputs_that_cannot_be_read_and_a_missing_cross_check(tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    def unread(self: Harness, config: BenchConfig) -> ResultSet:
        raise SplitFileError(config.schema_split, "is not there")

    monkeypatch.setattr(Harness, "synthetic", unread)
    assert cli.main(["bench", "synthetic", "-c", bench_toml(tmp_path)]) == 2 and "split.json" in capsys.readouterr().err
    monkeypatch.setattr(Harness, "real", lambda self, config: (_ for _ in ()).throw(NotImplementedError("the cross-check is not implemented")))
    assert cli.main(["bench", "real", "-c", bench_toml(tmp_path)]) == 2 and "cross-check is not implemented" in capsys.readouterr().err
    assert not (tmp_path / "out").exists()


def test_split_writes_the_schema_split(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    corpus_of(tmp_path, TEN).write(tmp_path / "manifest.json")
    (tmp_path / "known.json").write_text(json.dumps(TEN["c"]), encoding="utf-8")
    (tmp_path / "docs.jsonl").write_text("{}\n{}\n", encoding="utf-8")
    definitions = [{"id": "of-b", "documents": "docs.jsonl", "corpus_schema": "b"}, {"id": "like-c", "documents": "docs.jsonl", "schema": "known.json"}]
    (tmp_path / "real.json").write_text(json.dumps({"datasets": definitions}), encoding="utf-8")
    config = bench_toml(tmp_path, data={"real_datasets": "real.json"}, run={"seed": 11, "workers": 1})
    (tmp_path / "split.json").write_text("of an earlier run", encoding="utf-8")

    assert cli.main(["split", "-c", config]) == 0
    split = SchemaSplit.load(tmp_path / "split.json")
    printed = capsys.readouterr()
    assert printed.err == "" and printed.out.splitlines() == [*(f"{name}: {len(split.ids(name))} schemas" for name in SPLITS), f"Schema_Split: {tmp_path / 'split.json'}"]
    assert split.seed == 11 and sorted(entry.id for entry in split.schemas) == sorted(TEN) and all(split.ids(name) for name in SPLITS)
    # The known schema of a Real_Dataset is held out, in the corpus or like one of it.
    assert split.split_of("b") == "heldout" and split.split_of("c") == "heldout"
    first = (tmp_path / "split.json").read_bytes()
    assert cli.main(["split", "-c", config]) == 0 and (tmp_path / "split.json").read_bytes() == first


@pytest.mark.parametrize(
    ("resources", "schemas", "words"),
    [
        ({"split.train": 0.7, "split.val": 0.1, "split.heldout": 0.1}, TEN, ("add up to 0.9", "split.train = 0.7", "split.heldout = 0.1")),
        ({}, {name: TEN[name] for name in "ab"}, ("no schema is left for the split", "2 schemas")),
    ],
)
def test_split_writes_nothing_when_no_split_can_be_made(tmp_path: Path, capsys: pytest.CaptureFixture[str], resources: dict[str, float], schemas: dict[str, Any], words: tuple[str, ...]) -> None:
    corpus_of(tmp_path, schemas).write(tmp_path / "manifest.json")
    assert cli.main(["split", "-c", bench_toml(tmp_path, resources=resources)]) == 1
    printed = capsys.readouterr()
    assert printed.out == "" and printed.err.startswith("jsinfer: ") and all(word in printed.err for word in words)
    assert not (tmp_path / "split.json").exists()


def test_split_with_inputs_that_cannot_be_read(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert cli.main(["split", "-c", bench_toml(tmp_path)]) == 2 and "manifest.json" in capsys.readouterr().err
    assert cli.main(["split", "-c", bench_toml(tmp_path, corpus={"schemastore": "nowhere", "schemastore_revision": "abc"})]) == 2
    assert "nowhere" in capsys.readouterr().err
    corpus_of(tmp_path, TEN).write(tmp_path / "manifest.json")
    (tmp_path / "real.json").write_text("{", encoding="utf-8")
    assert cli.main(["split", "-c", bench_toml(tmp_path, data={"real_datasets": "real.json"})]) == 2 and "real.json" in capsys.readouterr().err
    assert not (tmp_path / "split.json").exists()
