"""The command line in the calling process: flags, problems, exit codes, and what is left in ``--out`` (tasks 27.3, 27.4, 27.6)."""

from __future__ import annotations

import datetime
import json
import os
from collections.abc import Callable
from pathlib import Path
from typing import Any

import pytest

from jsinfer import cli
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core import stdin
from jsinfer.pipeline import infer as pipeline

LINES = '{"id": 1, "n\\u00e4me": "a"}\n{"id": 2, "n\\u00e4me": "b"}\n'
OUTPUTS = ["certificate.json", "effective-config.toml", "explanation.json", "report.json", "schema.json"]
Infer = Callable[..., int]


@pytest.fixture
def here(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    folder = tmp_path / "here"
    folder.mkdir()
    (folder / "data.jsonl").write_text(LINES, encoding="utf-8")
    monkeypatch.chdir(folder)
    return folder


@pytest.fixture
def infer(here: Path, empty_bundle: Path) -> Infer:
    return lambda *arguments: cli.main(["infer", *arguments, "--set", "workers=1", "--set", f"model_bundle={empty_bundle}"])


def names(directory: Path) -> list[str]:
    return sorted(path.name for path in directory.iterdir())


# --- flags ---------------------------------------------------------------------------------------


@pytest.mark.parametrize(("text", "value"), [
    ("4", 4), ("1.5", 1.5), ("true", True), ('"a"', "a"), ('["a", "b"]', ["a", "b"]), ("four", "four"), ("", ""), ("True", "True"), ("1 # no", "1 # no"),
    ("4,", "4,"), ("1, 2", "1, 2"), ("1\nseed = 2", "1\nseed = 2"), ("1]\nw = [2", "1]\nw = [2"), ("2020-01-02", datetime.date(2020, 1, 2)),
    ("[" * 5000, "[" * 5000), ("9" * 5000, "9" * 5000), ("a=b", "a=b"),
])  # fmt: skip
def test_a_flag_value_is_one_toml_value_or_the_text(text: str, value: Any) -> None:
    flags, problems = cli.read_flags([("--set", f"seed={text}")])
    assert flags == {"seed": value} and type(flags["seed"]) is type(value) and problems == []


def test_string_settings_are_taken_verbatim_and_the_last_flag_wins() -> None:
    flags, problems = cli.read_flags([
        ("--set", "model_bundle=7"), ("--set", "input.ordering_key=$.a=b"), ("--set", "techniques.decide.mdl=true"), ("--technique", "decide.mdl=off"),
        ("--technique", "values.bounds=off"), ("--set", "techniques.values.bounds=true"),
    ])  # fmt: skip
    assert problems == []
    assert flags == {"model_bundle": "7", "input.ordering_key": "$.a=b", "techniques.decide.mdl": False, "techniques.values.bounds": True}


def test_flags_go_before_the_file_and_the_file_before_the_default(infer: Infer, here: Path) -> None:
    (here / "c.toml").write_text('[run]\nseed = 5\n[resources]\n"ingest.chunk_size" = 7\n', encoding="utf-8")
    assert infer("data.jsonl", "-c", "c.toml", "--set", "seed=6", "--technique", "values.bounds=off", "--out", "out") == 0
    config = RunConfiguration.from_toml((here / "out/effective-config.toml").read_text(encoding="utf-8"))
    assert (config.seed, config.resources["ingest.chunk_size"], config.techniques["values.bounds"]) == (6, 7, False)
    reread = cli.main(["infer", "data.jsonl", "-c", "out/effective-config.toml", "--out", "again"])
    assert reread == 0 and all((here / "again" / name).read_bytes() == (here / "out" / name).read_bytes() for name in OUTPUTS if name != "report.json")


# --- exit codes ----------------------------------------------------------------------------------


def test_success_writes_the_outputs_into_the_current_directory_and_exits_zero(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    for seed in ("1", "2"):  # the second run replaces the files of the first
        assert infer("data.jsonl", "--set", f"seed={seed}") == 0
        assert names(here) == sorted([*OUTPUTS, "data.jsonl"]) == sorted([*cli.OUTPUT_FILES, "data.jsonl"])
        assert json.loads((here / "report.json").read_bytes())["run"]["seed"] == int(seed)
    assert capsys.readouterr() == ("", "")
    assert json.loads((here / "schema.json").read_bytes())["required"] == ["id", "n\u00e4me"]


def fail(*_: Any, **__: Any) -> Any:
    raise LookupError("broken")


def test_a_stage_error_exits_one_and_replaces_the_report_alone(
    infer: Infer, here: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:  # fmt: skip
    assert infer("data.jsonl", "--out", "old") == 0
    before = {name: (here / "old" / name).read_bytes() for name in OUTPUTS}
    monkeypatch.setattr(pipeline, "_make_sound", fail)
    for out in ("new/deep", "old"):
        assert infer("data.jsonl", "--out", out) == 1
        assert capsys.readouterr() == ("", "jsinfer: Soundness: LookupError: broken\n")
        report = json.loads((here / out / "report.json").read_bytes())
        assert report["status"] == {"state": "failed", "stage": "Soundness", "error": "LookupError: broken"} and "Structure_Analyzer" in report["timings"]
    assert names(here / "new/deep") == ["report.json"] and names(here / "old") == OUTPUTS
    assert all((here / "old" / name).read_bytes() == before[name] for name in OUTPUTS if name != "report.json")


def test_no_valid_document_exits_three_with_a_partial_report(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (here / "bad.jsonl").write_text("{\n", encoding="utf-8")
    assert infer("bad.jsonl", "--out", "out") == 3
    assert capsys.readouterr() == ("", "jsinfer: Ingestor: no valid documents were found\n") and names(here / "out") == ["report.json"]
    assert json.loads((here / "out/report.json").read_bytes())["ingestion"]["skipped"] == 1


def test_outputs_that_cannot_be_written_exit_one_and_leave_none_of_them(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    out = here / "out"
    (out / "effective-config.toml").mkdir(parents=True)  # the last file renamed
    (out / "schema.json").write_text("mine", encoding="utf-8")
    assert infer("data.jsonl", "--out", "out") == 1
    assert "the outputs cannot be written to out: effective-config.toml: " in capsys.readouterr().err
    assert names(out) == ["effective-config.toml", "report.json", "schema.json"] and (out / "schema.json").read_text(encoding="utf-8") == "mine"
    report = json.loads((out / "report.json").read_bytes())
    assert report["status"]["stage"] == "Schema_Emitter" and "Schema_Emitter" not in report["timings"] and str(here) not in json.dumps(report["status"])


def test_every_problem_is_in_one_message_in_order_and_nothing_is_written(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (here / "c.toml").write_text("[run]\nseed = -1\n[techniques]\nno-such = true\n", encoding="utf-8")
    flags = ["--set", "oops", "--technique", "values.bounds=maybe", "--technique", "other=maybe", "--set", "sample.fd=zero"]
    (here / "file").write_text("", encoding="utf-8")
    assert infer("data.jsonl", "-c", "c.toml", *flags, "--out", "file/out") == 2
    message = capsys.readouterr().err
    expected = ["--set oops: is not of the form KEY=VALUE", "techniques.values.bounds (flag): is 'maybe', not on or off", "sample.fd (flag): is 'zero'",
                "seed (configuration file): is -1", "not registered Technique ids: no-such, other", "--out file/out: file is not a directory"]  # fmt: skip
    places = [message.index(text) for text in expected]
    assert places == sorted(places) and "values.bounds, values.enum_estimation" in message
    assert names(here) == ["c.toml", "data.jsonl", "file"]


def test_an_unreadable_configuration_file_leaves_the_flags_checked_without_prerequisites(
    infer: Infer, here: Path, capsys: pytest.CaptureFixture[str], all_techniques: dict[str, Any]
) -> None:  # fmt: skip
    off = ["--technique", "decide.mdl=off", "--technique", "structure.hybrid_record_map=on"]  # both by flag
    assert infer("data.jsonl", *off) == 2 and "its prerequisite decide.mdl is disabled" in capsys.readouterr().err
    for bands, named in (([], False), (["--set", "lsh.bands=3"], False), (["--set", "lsh.bands=3", "--set", "minhash.perm=8"], True)):
        assert infer("data.jsonl", "-c", "missing.toml", "--set", "seed=x", *off, *bands) == 2
        message = capsys.readouterr().err
        assert message.index("configuration file missing.toml: cannot be read") < message.index("seed (flag): is 'x'")
        assert "prerequisite" not in message and ("3 bands do not divide 8" in message) == named and ("bands" in message) == named


def test_a_rejected_input_and_a_missing_bundle_exit_two_and_write_nothing(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    assert infer("data.jsonl", "missing.json", "--out", "out") == 2 and "input missing.json: does not exist" in capsys.readouterr().err
    assert cli.main(["infer", "data.jsonl", "--set", "model_bundle=absent", "--out", "out"]) == 2 and "Model_Bundle absent" in capsys.readouterr().err
    assert names(here) == ["data.jsonl"]


def test_an_unusable_output_directory_exits_two(infer: Infer, here: Path, capsys: pytest.CaptureFixture[str]) -> None:
    (here / "dangling").symlink_to(here / "nowhere")
    locked = here / "locked"
    locked.mkdir(mode=0o500)
    cases = [("", "is empty"), ("data.jsonl", "is not a directory"), ("dangling", "is not a directory")]
    if os.geteuid() != 0:
        cases.append(("locked/out", "cannot be written"))
    for out, why in cases:
        assert infer("data.jsonl", "--out", out) == 2 and why in capsys.readouterr().err
    # An input is never overwritten, however it is named.
    (here / "report.json").write_text("[1]", encoding="utf-8")
    assert infer("../here/report.json") == 2 and "would replace its input ../here/report.json" in capsys.readouterr().err
    assert (here / "report.json").read_text(encoding="utf-8") == "[1]"


@pytest.mark.parametrize("arguments", [["infer"], ["infer", "a", "--unknown"], ["infer", "a", "--tech", "x=on"], ["explain", "a", "b"],
                                       ["certify", "c"], ["certify", "c", "--input", "a"]])  # fmt: skip
def test_a_usage_error_exits_two(arguments: list[str]) -> None:
    with pytest.raises(SystemExit) as caught:
        cli.main(arguments)
    assert caught.value.code == 2


# --- descriptor 0 --------------------------------------------------------------------------------


def test_every_command_first_occupies_standard_input(monkeypatch: pytest.MonkeyPatch) -> None:
    order: list[str] = []
    monkeypatch.setattr(cli, "occupy_stdin", lambda: order.append("stdin"))
    monkeypatch.setattr(cli, "build_parser", lambda: order.append("parser") or fail())
    with pytest.raises(LookupError):
        cli.main([])
    assert order == ["stdin", "parser"] and stdin.occupy_stdin() is False  # open here, and left alone
