"""The mutation register and the ``audit`` command of ``scripts/verify.py`` (task 52.5, Requirement 39.5).

The verifier is a stub here: it reads the mutated copy it is given and
answers with canned proofs. The register of the repository is checked for
its form only; trying its mutations takes the proof toolchain and is the
audit itself.
"""

from __future__ import annotations

from pathlib import Path

import pytest

SOURCE = """module M {
  function Twice(n: nat): nat { n + n }
  lemma TwiceIsEven(n: nat)
    requires n >= 0
    ensures Twice(n) % 2 == 0
  {}
}
"""
USER = "module N {\n  import M\n  lemma Uses(n: nat) ensures M.Twice(n) % 2 == 0 { M.TwiceIsEven(n); }\n}\n"
LAST = "module P {\n  import opened N\n}\n"
ALONE = "module Q {\n  // import M\n}\n"

HEAD = '[theorems]\nK1 = "M.TwiceIsEven"\nK10 = "Regex.Matches"\n'


def entry(kind: str, search: str, replace: str, lemma: str = "M.TwiceIsEven", theorem: str = "K1", file: str = "M.dfy") -> str:
    return f'\n[[mutation]]\ntheorem = "{theorem}"\nkind = "{kind}"\nfile = "{file}"\nlemma = "{lemma}"\nsearch = \'{search}\'\nreplace = \'{replace}\'\n'


CODE, STATEMENT = entry("code", "n + n", "n + n + 1"), entry("statement", "requires n >= 0", "requires true")


@pytest.fixture
def kernel(tmp_path: Path) -> Path:
    folder = tmp_path / "kernel"
    folder.mkdir()
    for name, text in (("M.dfy", SOURCE), ("N.dfy", USER), ("P.dfy", LAST), ("Q.dfy", ALONE)):
        (folder / name).write_text(text, encoding="utf-8")
    return folder


class Stub:
    """A verifier that sees the mutated copy and answers: the lemma named fails where the marker is found."""

    def __init__(self, verify, answers: dict[str, list[tuple[str, str]]]) -> None:
        self.verify, self.answers, self.calls = verify, answers, []

    def __call__(self, toolchain, home, kernel_dir: Path, *, files):
        text = (kernel_dir / "M.dfy").read_text(encoding="utf-8")
        self.calls.append((sorted(path.name for path in kernel_dir.iterdir()), list(files), text))
        failing = next((found for marker, found in self.answers.items() if marker in text), [])
        proofs = [self.verify.Proof(f"{name} (correctness)", name, outcome, 10) for name, outcome in [("M.Twice", self.verify.PASSED), *failing]]
        return self.verify.ProofRun(tuple(proofs), 4 if failing else 0, "", 1000)


def audit(verify, kernel: Path, tmp_path: Path, register: str, stub, **given) -> int:
    (tmp_path / "mutations.toml").write_text(register, encoding="utf-8")
    return verify.command_audit(kernel, mutations_file=tmp_path / "mutations.toml", home=tmp_path, check=lambda toolchain, home: [], prove=stub, **given)


def test_mutations_that_are_caught_by_their_lemmas(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    before = {path.name: path.read_bytes() for path in kernel.iterdir()}
    stub = Stub(verify, {"n + n + 1": [("M.TwiceIsEven", verify.FAILED), ("N.Uses", verify.FAILED)], "requires true": [("M.TwiceIsEven", verify.FAILED)]})
    assert audit(verify, kernel, tmp_path, HEAD + CODE + STATEMENT, stub) == 0
    captured = capsys.readouterr()
    assert captured.out.splitlines() == [
        "K1 code: M.TwiceIsEven: caught", "K1 statement: M.TwiceIsEven: caught",
        "audit: 2 of 2 mutations are caught by the lemma named; 0 missing kinds",
    ]  # fmt: skip
    assert captured.err == ""
    # Each was tried on a copy of its own, with the module and those that import it, and the Kernel is as it was.
    assert [(names, files) for names, files, _ in stub.calls] == [(["M.dfy", "N.dfy", "P.dfy", "Q.dfy"], ["M.dfy", "N.dfy", "P.dfy"])] * 2
    assert "n + n + 1" in stub.calls[0][2] and "requires n >= 0" in stub.calls[0][2] and "requires true" in stub.calls[1][2] and "n + n }" in stub.calls[1][2]
    assert {path.name: path.read_bytes() for path in kernel.iterdir()} == before


def test_a_mutation_that_is_not_caught_fails_the_audit(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    stub = Stub(verify, {"requires true": [("M.TwiceIsEven", verify.FAILED)]})
    assert audit(verify, kernel, tmp_path, HEAD + CODE + STATEMENT, stub) == 1
    out = capsys.readouterr().out.splitlines()
    assert out[0] == "K1 code: M.TwiceIsEven: not caught (all 1 proofs pass)" and out[1] == "K1 statement: M.TwiceIsEven: caught"
    assert out[2] == "audit: 1 of 2 mutations are caught by the lemma named; 0 missing kinds"


def test_a_mutation_caught_by_another_lemma_fails_the_audit(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    answers = {"n + n + 1": [("N.Uses", verify.FAILED)], "requires true": [("M.TwiceIsEven", verify.OVER_LIMIT)]}
    assert audit(verify, kernel, tmp_path, HEAD + CODE + STATEMENT, Stub(verify, answers)) == 1
    out = capsys.readouterr().out.splitlines()
    assert out[0] == "K1 code: M.TwiceIsEven: wrong lemma (the proofs that fail are of N.Uses)"
    # A proof that runs out of resource is not a proof that fails.
    assert out[1] == "K1 statement: M.TwiceIsEven: wrong lemma (the proofs that fail are of no declaration; over the limit or timed out: M.TwiceIsEven)"


def test_a_stale_search_string_fails_the_audit_without_a_proof(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    stub = Stub(verify, {"requires true": [("M.TwiceIsEven", verify.FAILED)]})
    register = HEAD + entry("code", "n * 2", "n") + entry("statement", "n", "m") + entry("code", "x", "y", file="Absent.dfy")
    assert audit(verify, kernel, tmp_path, register, stub) == 1
    out = capsys.readouterr().out.splitlines()
    assert out[0] == "K1 code: M.TwiceIsEven: stale (the search string occurs 0 times in M.dfy, not once)"
    assert out[1].startswith("K1 statement: M.TwiceIsEven: stale (the search string occurs ") and out[1].endswith(" times in M.dfy, not once)")
    assert out[2] == "K1 code: M.TwiceIsEven: stale (there is no file Absent.dfy)" and stub.calls == []


def test_a_theorem_the_kernel_holds_needs_both_kinds(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    stub = Stub(verify, {"n + n + 1": [("M.TwiceIsEven", verify.FAILED)]})
    assert audit(verify, kernel, tmp_path, HEAD + CODE, stub) == 1
    captured = capsys.readouterr()
    assert captured.err.splitlines() == ["K1 (M.TwiceIsEven): no statement mutation"]  # K10 is not in this Kernel: nothing is asked of it
    assert captured.out.splitlines()[-1] == "audit: 1 of 1 mutations are caught by the lemma named; 1 missing kinds"
    assert audit(verify, kernel, tmp_path, HEAD, stub) == 1 and "no code mutation" in capsys.readouterr().err
    # `only` narrows what is tried, not what is asked for.
    other = HEAD.replace('K10 = "Regex.Matches"', 'K2 = "N.Uses"')
    assert audit(verify, kernel, tmp_path, other + CODE + STATEMENT, Stub(verify, {"n": [("M.TwiceIsEven", verify.FAILED)]}), only=["K1"]) == 1
    assert capsys.readouterr().err.splitlines() == ["K2 (N.Uses): no code mutation", "K2 (N.Uses): no statement mutation"]


def test_a_source_dafny_refuses_shows_nothing(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    def refused(toolchain, home, kernel_dir, *, files):
        return verify.ProofRun((), 2, "M.dfy(2,31): Error: unresolved identifier: m\n1 resolution/type errors detected in M.dfy", 1000)

    assert audit(verify, kernel, tmp_path, HEAD + CODE + STATEMENT, refused) == 1
    assert capsys.readouterr().out.splitlines()[0] == (
        "K1 code: M.TwiceIsEven: refused (Dafny exited with status 2 before any proof failed: M.dfy(2,31): Error: unresolved identifier: m)"
    )


def test_a_malformed_register_is_an_input_error(verify, kernel: Path, tmp_path: Path, capsys) -> None:
    for register, problem in (
        ("[[mutation]]\n", "the table [theorems]"),
        (HEAD + entry("neither", "a", "b"), "mutation 1: the kind is one of ['code', 'statement'], not 'neither'"),
        (HEAD + entry("code", "a", "b", theorem="K7"), "mutation 1: 'K7' is not a theorem of [theorems]"),
        (HEAD + entry("code", "a", "a"), "mutation 1: the replacement is the search string"),
        (HEAD + entry("code", "a", "b", file="../M.dfy"), "mutation 1: the file is a path under the Kernel directory"),
        (HEAD + CODE.replace("lemma = ", "lemmas = "), "mutation 1: `lemma` must be a non-empty string"),
        (HEAD + CODE + "extra = 1\n", "mutation 1: unknown keys ['extra']"),
        ("not toml [", "TOMLDecodeError"),
    ):
        assert audit(verify, kernel, tmp_path, register, None) == 2
        assert problem in capsys.readouterr().err
    assert verify.command_audit(kernel, mutations_file=tmp_path / "absent.toml", home=tmp_path, check=lambda toolchain, home: []) == 2
    assert verify.command_audit(tmp_path / "absent", home=tmp_path, check=lambda toolchain, home: []) == 2
    capsys.readouterr()
    assert verify.command_audit(kernel, home=tmp_path / "no-dafny") == 1 and "no mutation was tried" in capsys.readouterr().err


def test_the_files_affected_are_the_module_and_its_importers(verify, kernel: Path) -> None:
    assert verify.affected_files(kernel, "M.dfy") == ["M.dfy", "N.dfy", "P.dfy"]  # P imports N, which imports M; Q names M in a comment only
    assert verify.affected_files(kernel, "N.dfy") == ["N.dfy", "P.dfy"] and verify.affected_files(kernel, "Q.dfy") == ["Q.dfy"]
    real = verify.affected_files(verify.KERNEL_DIR, "Widen.dfy")
    assert real == ["Api.dfy", "Canon.dfy", "Disjoint.dfy", "Include.dfy", "Widen.dfy"]
    assert verify.affected_files(verify.KERNEL_DIR, "Canon.dfy") == ["Api.dfy", "Canon.dfy"]


def test_only_the_files_named_are_verified_and_the_others_are_libraries(verify, kernel: Path, tmp_path: Path) -> None:
    calls = []

    def execute(command, cwd):
        calls.append(list(command))
        return 0, ""

    verify.run_proofs(verify.load_toolchain(), tmp_path, kernel, files=["N.dfy", "M.dfy"], execute=execute)
    (command,) = calls
    assert command[1] == "verify" and command[-2:] == ["M.dfy", "N.dfy"] and "--allow-warnings" in command
    assert [command[at + 1] for at, part in enumerate(command) if part == "--library"] == ["P.dfy", "Q.dfy"]
    verify.run_proofs(verify.load_toolchain(), tmp_path, kernel, execute=execute)
    assert "--library" not in calls[1] and "--allow-warnings" not in calls[1] and calls[1][-4:] == ["M.dfy", "N.dfy", "P.dfy", "Q.dfy"]


def test_the_register_of_the_repository_has_both_kinds_for_every_theorem_the_kernel_holds(verify) -> None:
    register = verify.load_mutations()
    assert verify.missing_kinds(register, verify.kernel_declarations(verify.KERNEL_DIR)) == []
    assert sorted(register.theorems, key=lambda name: int(name[1:])) == [f"K{number}" for number in range(1, 12)]
    assert sorted({mutation.theorem for mutation in register.mutations}, key=lambda name: int(name[1:])) == [f"K{n}" for n in (*range(1, 10), 11)]
    declarations = verify.kernel_declarations(verify.KERNEL_DIR)
    for mutation in register.mutations:
        text = (verify.KERNEL_DIR / mutation.file).read_text(encoding="utf-8")
        assert text.count(mutation.search) == 1, (mutation.theorem, mutation.kind)
        assert mutation.lemma in declarations and mutation.lemma.split(".")[0] + ".dfy" == mutation.file
    # The note beside each theorem's lemma names the register.
    for theorem, declaration in register.theorems.items():
        if declaration in declarations:
            assert "Mutation register" in (verify.KERNEL_DIR / f"{declaration.split('.')[0]}.dfy").read_text(encoding="utf-8"), theorem
