"""The ``verify`` command of ``scripts/verify.py``: toolchain check and proofs (Requirement 39.1).

The proofs run on the small Dafny files under
``tests/fixtures/kernel_fixtures/``, never on ``kernel/``. Tests that need
Dafny are skipped when no installation is found.
"""

from __future__ import annotations

import dataclasses
import re
from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

FIXTURES = REPO_ROOT / "tests" / "fixtures" / "kernel_fixtures"
WORKFLOW = REPO_ROOT.parent / ".github" / "workflows" / "jsinfer-verify.yml"

LOG_HEADER = "TestResult.DisplayName,TestResult.Outcome,TestResult.Duration,TestResult.ResourceCount,RandomSeed\n"


@pytest.fixture
def dafny(verify) -> Path:
    """The installed Dafny, or a skip."""
    home = verify.locate_dafny()
    if home is None or not (home / "dafny").exists():
        pytest.skip("Dafny is not installed")
    return home


def run_verify(verify, kernel: Path, *extra: str) -> int:
    return verify.main(["verify", "--kernel", str(kernel), *extra])


# --- with Dafny --------------------------------------------------------------------------------


def test_a_passing_kernel_exits_zero_with_one_line_per_module(verify, dafny: Path, capsys) -> None:
    assert run_verify(verify, FIXTURES / "passing") == 0
    lines = [line.strip() for line in capsys.readouterr().out.splitlines()]
    limit, seeds = verify.load_toolchain().resource_limit, verify.load_toolchain().seeds
    arith = [line for line in lines if line.startswith("Arith: ")]
    order = [line for line in lines if line.startswith("Order: ")]
    assert len(arith) == len(order) == len(seeds) == 3  # one line per module and seed
    assert [line for line in lines if line.startswith("seed ")] == [f"seed {seed}: 8 of 8 proofs pass" for seed in seeds]
    assert arith[0].startswith("Arith: 5 of 5 proofs pass; largest resource use ") and f"of the limit {limit}" in arith[0]
    assert order[0].startswith("Order: 3 of 3 proofs pass; largest resource use ") and " by Order." in order[0]
    assert f"proofs: all 8 pass under each of the seeds {list(seeds)} within the resource limit {limit} (2 Dafny files)" in lines


def test_a_false_lemma_exits_non_zero_and_is_named(verify, dafny: Path, capsys) -> None:
    assert run_verify(verify, FIXTURES / "false_lemma") == 1
    captured = capsys.readouterr()
    assert "Wrong.HalvesAddUp: failed: the proof fails under every seed [1, 2, 3]" in captured.err.splitlines()
    assert "Wrong.HalfIsSmaller:" not in captured.err
    assert sum(line.startswith("  Wrong: 2 of 3 proofs pass") for line in captured.out.splitlines()) == 3


def test_a_lemma_that_exceeds_a_tiny_resource_limit_is_reported_as_over_the_limit(verify, dafny: Path, capsys) -> None:
    assert run_verify(verify, FIXTURES / "over_limit", "--resource-limit", "1000") == 1
    err = capsys.readouterr().err.splitlines()
    assert "Heavy.PowAdds: failed: the proof is over the resource limit of 1000 under every seed [1, 2, 3]" in err
    assert not any(line.endswith("the proof fails") for line in err)


def test_the_same_lemma_passes_under_the_pinned_limit(verify, dafny: Path, capsys) -> None:
    assert run_verify(verify, FIXTURES / "over_limit") == 0
    assert sum(line.startswith("  Heavy: 3 of 3 proofs pass") for line in capsys.readouterr().out.splitlines()) == 3


def test_the_proof_run_reports_each_proof_with_its_resource_use(verify, dafny: Path) -> None:
    run = verify.run_proofs(verify.load_toolchain(), dafny, FIXTURES / "false_lemma")
    assert not run.ok and run.status != 0
    assert sorted(proof.name for proof in run.proofs) == [
        "Wrong.Half (well-formedness)",
        "Wrong.HalfIsSmaller (correctness)",
        "Wrong.HalvesAddUp (correctness)",
    ]
    assert all(proof.resource > 0 for proof in run.proofs)
    assert [(proof.declaration, proof.outcome) for proof in run.failures] == [("Wrong.HalvesAddUp", verify.FAILED)]


def test_a_file_dafny_cannot_parse_exits_non_zero(verify, dafny: Path, tmp_path: Path, capsys) -> None:
    (tmp_path / "Broken.dfy").write_text("module Broken {\n  lemma Unfinished() ensures true {\n", encoding="utf-8")
    assert run_verify(verify, tmp_path) == 1
    err = capsys.readouterr().err
    assert "Broken.dfy" in err and "without naming a proof that failed; see its output" in err


# --- without Dafny -----------------------------------------------------------------------------


def test_a_toolchain_mismatch_stops_the_command_before_any_proof(verify, tmp_path: Path, monkeypatch, capsys) -> None:
    def no_proofs(*args, **kwargs):
        raise AssertionError("a proof was run with a toolchain that is not the pinned one")

    monkeypatch.setattr(verify, "run_proofs", no_proofs)
    assert verify.command_verify(FIXTURES / "false_lemma", home=tmp_path / "no-dafny-here") == 1
    captured = capsys.readouterr()
    assert "no proof was run" in captured.err
    assert any(line.split(":")[0] in verify.MISMATCHES for line in captured.err.splitlines())
    assert "Wrong" not in captured.out + captured.err

    wrong_version = [verify.Mismatch("dafny-version", "4.11.0", "4.9.1")]
    assert verify.command_verify(FIXTURES / "passing", home=tmp_path, check=lambda toolchain, home: wrong_version) == 1
    assert "dafny-version: expected 4.11.0, found 4.9.1" in capsys.readouterr().err


def test_an_empty_kernel_directory_is_a_success(verify, tmp_path: Path, capsys) -> None:
    (tmp_path / "notes.txt").write_text("not Dafny\n", encoding="utf-8")
    assert verify.command_verify(tmp_path, home=tmp_path, check=lambda toolchain, home: []) == 0
    assert "nothing to verify" in capsys.readouterr().out
    assert verify.run_proofs(verify.load_toolchain(), tmp_path, tmp_path).ok


def test_a_missing_kernel_directory_or_a_malformed_pin_is_an_input_error(verify, tmp_path: Path, capsys) -> None:
    assert verify.command_verify(tmp_path / "absent", home=tmp_path, check=lambda toolchain, home: []) == 2
    assert "no such Kernel directory" in capsys.readouterr().err
    (tmp_path / "toolchain.toml").write_text("[dafny]\n", encoding="utf-8")
    assert verify.command_verify(tmp_path, toolchain_file=tmp_path / "toolchain.toml", home=tmp_path) == 2
    with pytest.raises(SystemExit):
        verify.main(["verify", "--kernel", str(tmp_path), "--resource-limit", "0"])


def test_dafny_is_run_over_every_file_with_the_pinned_options_and_limit(verify, tmp_path: Path) -> None:
    for name in ("B.dfy", "A.dfy", "sub/C.dfy", "README.md"):
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text("", encoding="utf-8")
    toolchain = dataclasses.replace(verify.load_toolchain(), dafny_options=("--unicode-char:true", "--some-option"), resource_limit=123456)
    calls = []

    def execute(command, cwd):
        calls.append((list(command), cwd))
        log = next(part for part in command if part.startswith("csv;LogFileName=")).partition("=")[2]
        Path(log).write_text(LOG_HEADER + "A.L (correctness),Passed,00:00:00.01,77,0\n", encoding="utf-8")
        return 0, ""

    run = verify.run_proofs(toolchain, tmp_path / "home", tmp_path, execute=execute)
    command, cwd = calls[0]
    assert command[:2] == [str(tmp_path / "home" / "dafny"), "verify"] and cwd == tmp_path
    assert "--unicode-char:true" in command and "--some-option" in command
    assert command[command.index("--resource-limit") + 1] == "123456"
    assert command[-3:] == ["A.dfy", "B.dfy", "sub/C.dfy"]
    assert "--random-seed" not in command and "measure-complexity" not in command
    assert run.ok and run.resource_limit == 123456 and [proof.resource for proof in run.proofs] == [77]

    verify.run_proofs(toolchain, tmp_path / "home", tmp_path, resource_limit=9, execute=execute)
    assert calls[1][0][calls[1][0].index("--resource-limit") + 1] == "9"

    # With a seed the command is the one that takes it; the options, the limit and the files are the same.
    verify.run_proofs(toolchain, tmp_path / "home", tmp_path, seed=41, execute=execute)
    seeded = calls[2][0]
    assert seeded[1:4] == ["measure-complexity", "--random-seed", "41"] and seeded[4:] == command[2:-5] + seeded[-5:] and seeded[-3:] == command[-3:]


# --- three solver seeds (52.4), over canned verifier outputs ------------------------------------


def canned(verify, monkeypatch, tmp_path: Path, logs: dict[int, tuple[str, str]], limit: int = 4000) -> tuple[list[int], list[str]]:
    """Make the proof step answer each seed with a canned log and output. Returns the seeds asked for and the steps
    taken after the proofs, as they come."""
    asked: list[int] = []
    after: list[str] = []

    def run_proofs(toolchain, home, kernel_dir, *, resource_limit=None, seed=None):
        asked.append(seed)
        log, output = logs[seed]
        proofs = verify.parse_proof_log(LOG_HEADER + log, output)
        return verify.ProofRun(proofs, 0 if all(proof.outcome == verify.PASSED for proof in proofs) else 4, output, limit)

    monkeypatch.setattr(verify, "run_proofs", run_proofs)
    monkeypatch.setattr(verify, "check_generated", lambda *given, **named: after.append("compiled") or 0)
    monkeypatch.setattr(verify, "write_stamp", lambda *given: after.append("stamp"))
    (tmp_path / "kernel").mkdir(exist_ok=True)
    (tmp_path / "kernel/M.dfy").write_text("module M {}\n", encoding="utf-8")
    return asked, after


def seeded_command(verify, tmp_path: Path) -> int:
    return verify.command_verify(
        tmp_path / "kernel", home=tmp_path, check=lambda toolchain, home: [], trusted_file=verify.TRUSTED_FILE, generated_dir=tmp_path / "generated"
    )


GOOD = "M.Good (correctness),Passed,00:00:00.01,100,0\nM.Other (well-formedness),Passed,00:00:00.01,90,0\nM.Other (correctness),Passed,00:00:00.01,95,0\n"


def test_the_seeds_are_a_fixed_list_of_three_in_the_configuration(verify, tmp_path: Path) -> None:
    toolchain = verify.load_toolchain()
    assert toolchain.seeds == (1, 2, 3)
    text = verify.TOOLCHAIN_FILE.read_text(encoding="utf-8")
    assert "seed_count = 3\n" in text
    for old, new, problem in (
        ("seed_count = 3", "seed_count = 2", "dafny.seed_count must be a positive integer and the number of dafny.seeds, got 2 for 3 seeds"),
        ("seeds = [1, 2, 3]", "seeds = [1, 1, 3]", "dafny.seeds must be distinct non-negative integers"),
        ("seeds = [1, 2, 3]", "seeds = [1, -2, 3]", "dafny.seeds must be distinct non-negative integers"),
        ("seed_count = 3\n", "", "dafny.seed_count must be a positive integer"),
    ):
        assert old in text
        (tmp_path / "toolchain.toml").write_text(text.replace(old, new), encoding="utf-8")
        with pytest.raises(verify.ToolchainFileError, match=re.escape(problem)):
            verify.load_toolchain(tmp_path / "toolchain.toml")
    (tmp_path / "toolchain.toml").write_text(text.replace("seeds = [1, 2, 3]\n", ""), encoding="utf-8")
    with pytest.raises(verify.ToolchainFileError):
        verify.load_toolchain(tmp_path / "toolchain.toml")


def test_proofs_that_pass_under_every_seed_pass_and_the_stamp_is_written(verify, tmp_path: Path, monkeypatch, capsys) -> None:
    asked, after = canned(verify, monkeypatch, tmp_path, {1: (GOOD, ""), 2: (GOOD, ""), 3: (GOOD, "")})
    assert seeded_command(verify, tmp_path) == 0
    captured = capsys.readouterr()
    assert asked == [1, 2, 3] and after == ["compiled", "stamp"] and captured.err == ""
    assert "proofs: all 3 pass under each of the seeds [1, 2, 3] within the resource limit 4000 (1 Dafny files)" in captured.out.splitlines()
    assert [line for line in captured.out.splitlines() if line.startswith("seed ")] == [f"seed {seed}: 3 of 3 proofs pass" for seed in (1, 2, 3)]


def test_a_proof_that_fails_under_one_seed_of_three_is_unstable(verify, tmp_path: Path, monkeypatch, capsys) -> None:
    second = GOOD.replace("M.Other (correctness),Passed", "M.Other (correctness),Failed")
    asked, after = canned(verify, monkeypatch, tmp_path, {1: (GOOD, ""), 2: (second, "M.dfy(3,8): Error: a postcondition could not be proved"), 3: (GOOD, "")})
    assert seeded_command(verify, tmp_path) == 1
    captured = capsys.readouterr()
    assert asked == [1, 2, 3] and after == []  # neither the compiled Kernel is compared nor the stamp written
    assert "M.Other: unstable: the proof passes under the seeds [1, 3] and not under 2 (the proof fails)" in captured.err.splitlines()
    assert "M.Good" not in captured.err and "failed:" not in captured.err and "seed 2:\nM.dfy(3,8): Error" in captured.err
    assert "seed 2: 2 of 3 proofs pass" in captured.out and "proofs: all" not in captured.out


def test_a_proof_over_the_limit_under_every_seed_is_failed_and_one_under_two_is_unstable(verify, tmp_path: Path, monkeypatch, capsys) -> None:
    heavy = GOOD.replace("M.Good (correctness),Passed,00:00:00.01,100", "M.Good (correctness),Failed,00:00:00.01,5000")
    out = "M.dfy(12,8): Error: Verification out of resource (M.Good)"
    slow = heavy.replace("M.Other (well-formedness),Passed", "M.Other (well-formedness),Failed")
    timed = out + "\nM.dfy(9,8): Error: Verification of 'M.Other' timed out after 30 seconds."
    asked, after = canned(verify, monkeypatch, tmp_path, {1: (slow, timed), 2: (heavy, out), 3: (slow, timed)})
    assert seeded_command(verify, tmp_path) == 1
    err = capsys.readouterr().err.splitlines()
    assert asked == [1, 2, 3] and after == []
    assert "M.Good: failed: the proof is over the resource limit of 4000 under every seed [1, 2, 3]" in err
    assert "M.Other: unstable: the proof passes under the seeds [2] and not under 1 (the proof timed out), 3 (the proof timed out)" in err


def test_the_outcomes_of_the_seeds_are_collected_by_declaration(verify) -> None:
    def run(log: str, output: str = "", status: int = 0) -> object:
        return verify.ProofRun(verify.parse_proof_log(LOG_HEADER + log, output), status, output, 4000)

    failing = GOOD.replace("M.Good (correctness),Passed", "M.Good (correctness),Failed")
    seeded = verify.SeededRuns(((7, run(GOOD)), (8, run(failing, status=4)), (9, run("M.Good (correctness),Passed,00:00:00.01,100,0\n", status=3))))
    assert seeded.outcomes() == {
        "M.Good": {7: verify.PASSED, 8: verify.FAILED, 9: verify.PASSED}, "M.Other": {7: verify.PASSED, 8: verify.PASSED, 9: verify.NOT_RUN},
    }  # fmt: skip
    assert not seeded.ok and seeded.failed == ()
    assert seeded.unstable == (
        verify.Unstable("M.Good", (7, 9), ((8, verify.FAILED),)), verify.Unstable("M.Other", (7, 8), ((9, verify.NOT_RUN),)),
    )  # fmt: skip
    assert verify.seeds_report(seeded)[-1] == "seed 9: Dafny exited with status 3 without naming a proof that failed; see its output"
    assert verify.SeededRuns(((7, run(GOOD)), (8, run(GOOD)))).ok and verify.seeds_report(verify.SeededRuns(((7, run(GOOD)),))) == []


def test_the_log_is_classified_into_failed_timed_out_and_over_the_limit(verify) -> None:
    log = LOG_HEADER + (
        "M.Good (correctness),Passed,00:00:00.01,100,0\n"
        "M.False (correctness),Failed,00:00:00.01,200,0\n"
        "M.Slow (correctness),Failed,00:00:30.00,900000,0\n"
        "M.Heavy (well-formedness),Passed,00:00:00.01,300,0\n"
        "M.Heavy (correctness),Failed,00:00:00.01,5000,0\n"
        "M.Heavy (correctness),Failed,00:00:00.01,5001,0\n"
    )
    output = (
        "M.dfy(3,8): Error: a postcondition could not be proved on this return path\n"
        "M.dfy(9,8): Error: Verification of 'M.Slow' timed out after 30 seconds. (the limit can be increased using --verification-time-limit)\n"
        "M.dfy(12,8): Error: Verification out of resource (M.Heavy)\n"
        "N.dfy(2,8): Error: Verification out of resource (N.Unlogged)\n"
    )
    run = verify.ProofRun(verify.parse_proof_log(log, output), 4, output, 4000)
    assert [(proof.declaration, proof.outcome) for proof in run.failures] == [
        ("M.False", verify.FAILED),
        ("M.Heavy", verify.OVER_LIMIT),
        ("M.Slow", verify.TIMED_OUT),
        ("N.Unlogged", verify.OVER_LIMIT),
    ]
    assert verify.failure_report(run) == [
        "M.False: the proof fails",
        "M.Heavy: the proof is over the resource limit of 4000",
        "M.Slow: the proof timed out",
        "N.Unlogged: the proof is over the resource limit of 4000",
    ]
    assert not run.ok


def test_a_part_of_a_proof_cut_into_batches_belongs_to_its_declaration(verify) -> None:
    log = LOG_HEADER + (
        "M.Split (well-formedness),Passed,00:00:00.01,300,0\n"
        "M.Split (correctness) (assertion batch 1),Passed,00:00:00.01,400,0\n"
        "M.Split (correctness) (assertion batch 2),Failed,00:00:00.01,5000,0\n"
    )
    output = "M.dfy(12,8): Error: Verification out of resource (M.Split)\n"
    run = verify.ProofRun(verify.parse_proof_log(log, output), 4, output, 4000)
    assert [(proof.name, proof.declaration, proof.outcome) for proof in run.proofs] == [
        ("M.Split (well-formedness)", "M.Split", verify.PASSED),
        ("M.Split (correctness) (assertion batch 1)", "M.Split", verify.PASSED),
        ("M.Split (correctness) (assertion batch 2)", "M.Split", verify.OVER_LIMIT),
    ]
    assert verify.failure_report(run) == ["M.Split: the proof is over the resource limit of 4000"]


def test_the_module_report_shows_the_largest_resource_use_of_each_module(verify) -> None:
    log = LOG_HEADER + (
        "Check.CheckCorrect (correctness),Passed,00:00:00.01,9000000,0\n"
        "Check.Valid (well-formedness),Passed,00:00:00.01,1200,0\n"
        "Json.Inner.Lemma (correctness),Passed,00:00:00.01,40,0\n"
        "Json.Equal (well-formedness),Failed,00:00:00.01,50,0\n"
        "Top (correctness),Passed,00:00:00.01,7,0\n"
        "SomeClass.Method (correctness),Passed,00:00:00.01,8,0\n"
    )
    run = verify.ProofRun(verify.parse_proof_log(log, ""), 4, "", 10_000_000)
    assert verify.module_report(run, ["Check", "Json", "Json.Inner"]) == [
        "(default module): 2 of 2 proofs pass; largest resource use 8 (0.0% of the limit 10000000) by SomeClass.Method (correctness)",
        "Check: 2 of 2 proofs pass; largest resource use 9000000 (90.0% of the limit 10000000) by Check.CheckCorrect (correctness)",
        "Json: 0 of 1 proofs pass; largest resource use 50 (0.0% of the limit 10000000) by Json.Equal (well-formedness)",
        "Json.Inner: 1 of 1 proofs pass; largest resource use 40 (0.0% of the limit 10000000) by Json.Inner.Lemma (correctness)",
    ]


def test_a_dafny_failure_without_a_named_proof_is_still_a_failure(verify) -> None:
    run = verify.ProofRun((), 2, "1 parse errors detected in Bad.dfy", 1000)
    assert not run.ok
    assert verify.failure_report(run) == ["dafny verify exited with status 2 without naming a proof that failed; see its output"]
    assert verify.ProofRun((), 0, "", 1000).ok
    with pytest.raises(ValueError, match="lacks the columns"):
        verify.parse_proof_log("Name,Outcome\nA,Passed\n", "")


def test_the_fixture_modules_are_found_in_the_source(verify) -> None:
    declarations = verify.kernel_declarations(FIXTURES / "passing")
    assert sorted(name for name, kind in declarations.items() if kind == "module") == ["Arith", "Order"]
    assert verify.module_of("Arith.Sum", ["Arith", "Order"]) == "Arith"
    assert verify.module_of("Sum", ["Arith", "Order"]) == verify.DEFAULT_MODULE


def test_members_of_types_are_named_as_dafny_names_them(verify, dafny: Path) -> None:
    declarations = verify.kernel_declarations(FIXTURES / "members")
    assert declarations == {
        "Shapes": "module",
        "Shapes.Shape.Area": "function",
        "Shapes.Shape.AreaOfADotIsZero": "lemma",
        "Shapes.ColoursDiffer": "lemma",  # Colour has no member, so the lemma after it is not one
        "Shapes.Counter.Step": "method",
    }
    run = verify.run_proofs(verify.load_toolchain(), dafny, FIXTURES / "members")
    assert run.ok and run.proofs
    logged = {proof.declaration for proof in run.proofs}
    assert {"Shapes.Shape.AreaOfADotIsZero", "Shapes.ColoursDiffer", "Shapes.Counter.Step"} <= logged
    assert {verify.module_of(name, ["Shapes"]) for name in logged} == {"Shapes"}


# --- the CI job --------------------------------------------------------------------------------


def test_the_ci_job_runs_verify_on_kernel_changes_and_nightly() -> None:
    if not WORKFLOW.parent.parent.parent.joinpath(".git").exists():
        pytest.skip("the project is not inside the repository that holds the workflow")
    text = WORKFLOW.read_text(encoding="utf-8")
    push, pull_request, schedule = text.index("\n  push:"), text.index("\n  pull_request:"), text.index("\n  schedule:")
    assert push < pull_request < schedule
    assert '"JSON-Schema-Infer/kernel/**"' in text[push:pull_request]
    assert '"JSON-Schema-Infer/kernel/**"' in text[pull_request:schedule]
    assert "- cron:" in text[schedule:]
    assert "working-directory: JSON-Schema-Infer" in text
    assert "run: python scripts/verify.py verify" in text
    assert "sha256sum --check" in text and "verification/toolchain.toml" in text
