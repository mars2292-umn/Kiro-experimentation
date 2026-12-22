"""The escape scan of ``scripts/verify.py`` (Requirements 39.2 and 39.8).

The scan runs on the small Dafny files under
``tests/fixtures/escape_fixtures/``, never on ``kernel/``, and no test here
needs Dafny: the ``verify`` command is called with a stub toolchain check, and
the proof step is replaced where a test would reach it.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

FIXTURES = REPO_ROOT / "tests" / "fixtures" / "escape_fixtures"
REGISTERED = FIXTURES / "registered"
STALE = FIXTURES / "stale"


def found(verify, case: str) -> list[tuple[str, str, str, int]]:
    return [(escape.file, escape.name, escape.kind, escape.line) for escape in verify.scan_escapes(FIXTURES / case)]


def scan(verify, source: str) -> list[tuple[str, str]]:
    return [(escape.name, escape.kind) for escape in verify.scan_source(source, "Inline.dfy")]


def register_with(verify, *escapes: tuple[str, str]):
    """A register with the required assumptions of a fixture register and the given (file, name) escapes."""
    assumptions = verify.load_trusted(STALE / "trusted.toml").assumptions
    return verify.TrustedRegister(assumptions, tuple(verify.Escape(file, name, "A test entry.") for file, name in escapes))


def run_command(verify, kernel: Path, trusted: Path, tmp_path: Path) -> int:
    """The ``verify`` command on a fixture, with a toolchain check that passes."""
    return verify.command_verify(kernel, home=tmp_path, check=lambda toolchain, home: [], trusted_file=trusted)


@pytest.fixture
def proofs(verify, monkeypatch) -> list[Path]:
    """Replace the proof step by one that passes; the list holds the Kernel directory of each call."""
    calls: list[Path] = []

    def run_proofs(toolchain, home, kernel_dir, *, resource_limit=None, seed=None):
        if seed == toolchain.seeds[0]:  # the step runs once per seed
            calls.append(kernel_dir)
        return verify.ProofRun((), 0, "", toolchain.resource_limit)

    monkeypatch.setattr(verify, "run_proofs", run_proofs)
    return calls


# --- one test per escape kind ------------------------------------------------------------------


def test_an_assume_statement_is_found_in_its_lemma(verify) -> None:
    assert found(verify, "assume") == [("Assume.dfy", "Assume.HalfIsSmall", "assume", 10)]


def test_an_axiom_attribute_is_found_on_its_lemma(verify) -> None:
    assert found(verify, "axiom") == [("Axiom.dfy", "Axiom.Trusted", "axiom", 3)]


def test_a_verify_false_attribute_is_found_and_verify_true_is_not(verify) -> None:
    assert found(verify, "verify_false") == [("Skipped.dfy", "Skipped.NotChecked", "verify-false", 3)]


def test_an_extern_attribute_is_found_with_arguments_and_with_spaces(verify) -> None:
    assert found(verify, "extern") == [
        ("Extern.dfy", "Extern.Now", "extern", 4),
        ("Extern.dfy", "Extern.Clock", "extern", 9),
    ]


def test_declarations_without_a_body_are_found_and_those_with_one_are_not(verify) -> None:
    assert found(verify, "bodyless") == [
        ("Bodyless.dfy", "Bodyless.Undefined", "bodyless", 9),
        ("Bodyless.dfy", "Bodyless.Unknown", "bodyless", 11),
        ("Bodyless.dfy", "Bodyless.Unproven", "bodyless", 14),
        ("Bodyless.dfy", "Bodyless.Last", "bodyless", 24),
        ("Bodyless.dfy", "Bodyless.Shape.Area", "bodyless", 28),
        ("Bodyless.dfy", "Bodyless.Counter.Reset", "bodyless", 39),
        ("Bodyless.dfy", "Bodyless.Inner.Hidden", "bodyless", 50),
        ("Bodyless.dfy", "Outside", "bodyless", 54),
    ]


def test_every_escape_kind_is_covered_by_a_fixture(verify) -> None:
    kinds = {kind for case in ("assume", "axiom", "verify_false", "extern", "bodyless") for _, _, kind, _ in found(verify, case)}
    assert kinds == set(verify.ESCAPE_KINDS)


# --- what is not an escape ---------------------------------------------------------------------


def test_an_assume_inside_a_comment_is_not_reported(verify) -> None:
    text = (FIXTURES / "clean" / "Clean.dfy").read_text(encoding="utf-8")
    assert "//   assume false;" in text and "/* a nested comment: assume false;" in text and "// assume Sum(s) >= 0;" in text
    assert found(verify, "clean") == []
    # The same statement outside the comment is reported, so the fixture passes because of where it stands.
    uncommented = text.replace("// assume Sum(s) >= 0;", "assume Sum(s) >= 0;")
    assert scan(verify, uncommented) == [("Clean.SumIsNatural", "assume")]


def test_escapes_inside_string_and_character_literals_are_not_reported(verify) -> None:
    source = """
        const A: string := "assume false; {:axiom} lemma \\"L\\"()"
        const B: string := @"{:extern ""x""} assume false; \\"
        const C: char := '"'
        const D: char := '\\''
        lemma Proven() ensures true { }
    """
    assert scan(verify, source) == []
    assert scan(verify, source + "lemma Open()") == [("Open", "bodyless")]
    # An escaped quote does not close a string, and a backslash does not escape the quote that closes a verbatim one.
    assert scan(verify, 'const A: string := "\\" assume false; {:axiom} \\""') == []
    assert scan(verify, 'const B: string := @"c:\\"\nlemma L() { assume false; }') == [("L", "assume")]
    assert scan(verify, "const C: char := '\\u{1F600}'  const D := '\U0001F600'  const E := '{'\nlemma L() { assume false; }") == [("L", "assume")]


def test_an_assume_in_a_by_method_body_is_reported_under_its_function(verify) -> None:
    assert scan(verify, "module M { function F(): nat { 1 } by method { assume false; return 1; } }") == [("M.F", "assume")]


def test_a_comment_closes_where_dafny_closes_it(verify) -> None:
    source = "/* outer /* inner */ still a comment: assume false; */ lemma L() { assume false; }"
    assert scan(verify, source) == [("L", "assume")]
    assert scan(verify, "lemma L() // { }\n") == [("L", "bodyless")]


@pytest.mark.parametrize(
    "declaration",
    [
        "function F(): nat { 1 }",
        "function F(): set<nat> { {1} }",
        "function F(s: seq<nat>): nat decreases |s| { 0 }",
        "function F(s: set<nat> := {}): nat { 0 }",
        "function F(): nat { 1 } by method { return 1; }",
        "function method F(): nat { 1 }",
        "twostate function F(): nat { 1 }",
        "least predicate P(n: nat) { n == 0 }",
        "predicate P(s: set<nat>) requires s != {} { true }",
        "predicate P(s: set<nat>) requires s == {1} + {2} ensures P(s) ==> s > {} { true }",
        "lemma L(n: nat) ensures match n { case 0 => true case _ => true } { }",
        "lemma {:induction false} L<T(==)>(s: seq<T>) ensures |s| >= 0 { }",
        "method M() decreases * { }",
        "method M(ghost n: nat) returns (ghost r: nat) { r := n; }",
        "class C { var x: nat  constructor() { x := 0; }  method M() modifies {this} { x := 1; } }",
        "datatype D = A | B(n: nat) { function F(): nat { 1 } }",
        "type Small = n: nat | n < 3 witness 0",
        "const S: set<nat> := {1, 2}",
        "lemma L(m: multiset<nat>) requires m == multiset{1} ensures m != multiset{} { }",
        "lemma L(s: iset<nat>) requires s == iset{1} { }",
        "function F(s: set<nat>): nat requires if {1} == s then true else false { 1 }",
        "lemma L(s: set<nat>) requires match {1} { case _ => true } { }",
        "lemma L() ensures assert true by { } true { }",
        "lemma L() ensures calc { 1; 1; } true { }",
        "lemma L ... { }",
        "datatype D = A(s: set<nat> := {}) | B { function F(): nat { 1 } }",
        "newtype N = s: set<nat> | s > {} witness {1} { function F(): nat { 1 } }",
    ],
)
def test_a_declaration_with_a_body_is_not_reported(verify, declaration: str) -> None:
    assert scan(verify, f"module M {{\n{declaration}\n}}\n") == []


@pytest.mark.parametrize(
    ("declaration", "name"),
    [
        ("function F(): nat", "M.F"),
        ("ghost function F(s: set<nat> := {}): set<nat>", "M.F"),
        ("opaque predicate P(n: nat) requires n in {1, 2}", "M.P"),
        ("lemma L(s: seq<nat>) ensures |s| >= |{1}|", "M.L"),
        ("lemma L() ensures forall n: nat {:trigger n + 0} :: n + 0 == n", "M.L"),
        ("twostate lemma L() ensures true", "M.L"),
        ("method M1() decreases *", "M.M1"),
        ("class C { static function F(): nat }", "M.C.F"),
        ("class C { constructor() }", "M.C.constructor"),
        ("trait T { lemma L() }", "M.T.L"),
        ("module N { lemma L() } lemma After() { }", "M.N.L"),
        ("function F(): nat  const K := {1}", "M.F"),
        ("function F(): nat  function G(): nat { 1 }", "M.F"),
        # A final clause that ends in a display or a block: its braces are not the body.
        ("lemma L(m: multiset<nat>) ensures m == multiset{1}", "M.L"),
        ("lemma L(s: iset<nat>) ensures s == iset{1}", "M.L"),
        ("lemma L(s: set<nat>) requires if {1} == s then true else false", "M.L"),
        ("lemma L(s: set<nat>) requires match {1} { case _ => true }", "M.L"),
        ("lemma L() ensures assert true by { } true", "M.L"),
        ("lemma L() ensures calc { 1; 1; } true", "M.L"),
        ("lemma L ...", "M.L"),
        ("lemma L(s: set<nat>) ensures s > {}", "M.L"),
        ("lemma L(f: nat -> set<nat>) ensures f == x => {x}", "M.L"),
        # Members of a type whose head holds a display: the display's braces are not the member block.
        ("datatype D = A(s: set<nat> := {}) { lemma L() }", "M.D.L"),
        ("datatype D = A(m: multiset<nat> := multiset{1}) | B { function F(): nat { 1 }  lemma L() }", "M.D.L"),
        ("newtype N = x: int | x in {1, 2} { function F(): nat }", "M.N.F"),
        ("newtype N = s: set<nat> | s > {} { function F(): nat }", "M.N.F"),
        ("newtype N = s: set<nat> | {1} <= s { function F(): nat }", "M.N.F"),
        ("newtype N = s: set<nat> | true witness {} { function F(): nat }", "M.N.F"),
        ("class C<T> { lemma L() }", "M.C.L"),
        ("type T = s: set<nat> | s != {} witness {1}  class C { lemma L() }", "M.C.L"),
        ("type T  lemma L()", "M.L"),
    ],
)
def test_a_declaration_without_a_body_is_reported_under_its_qualified_name(verify, declaration: str, name: str) -> None:
    assert scan(verify, f"module M {{\n{declaration}\n}}\n") == [(name, "bodyless")]


def test_attributes_are_found_wherever_dafny_accepts_them(verify) -> None:
    assert scan(verify, "lemma L() { assume {:axiom} false; }") == [("L", "assume"), ("L", "axiom")]
    assert scan(verify, 'module {:extern "host"} M { }') == [("M", "extern")]
    assert scan(verify, "module M { const {:extern} K: nat }") == [("M.K", "extern")]
    assert scan(verify, "lemma {:verify false} L() { }  lemma {:verify true} K() { }") == [("L", "verify-false")]
    assert scan(verify, "lemma {:verify  false } L() { }") == [("L", "verify-false")]
    assert scan(verify, "lemma {:axiom} L()") == [("L", "axiom"), ("L", "bodyless")]
    assert scan(verify, "@Axiom\nlemma L() { }\n@Verify(false)\nghost function F(): nat { 1 }") == [("L", "axiom"), ("F", "verify-false")]
    assert scan(verify, "lemma {:trigger} {:induction false} L() { }  function F(): nat { 1 }") == []
    # Arguments the scan cannot read count as switching verification off.
    assert [kind for _, kind in scan(verify, "@Verify(!(true))\nlemma L() { }")] == ["verify-false"]
    assert scan(verify, "@Verify(true)\nlemma L() { }  @Verify\nlemma K() { }") == []
    assert scan(verify, "lemma {:verify !true} L() { }") == [("L", "verify-false")]


def test_an_identifier_that_only_contains_the_word_is_not_an_assume(verify) -> None:
    assert scan(verify, "lemma L() { var assumed := 1; var assume' := 2; var pre_assume := 3; }") == []


def test_an_escape_outside_every_declaration_has_the_top_level_name(verify) -> None:
    assert scan(verify, "const K: nat := assume false; 3") == [(verify.TOP_LEVEL, "assume")]


def test_the_files_are_scanned_in_code_point_order(verify, tmp_path: Path) -> None:
    for name in ("b.dfy", "A.dfy", "sub/c.dfy"):
        (tmp_path / name).parent.mkdir(exist_ok=True)
        (tmp_path / name).write_text("lemma L()\n", encoding="utf-8")
    (tmp_path / "notes.txt").write_text("lemma NotDafny()\n", encoding="utf-8")
    assert [escape.file for escape in verify.scan_escapes(tmp_path)] == ["A.dfy", "b.dfy", "sub/c.dfy"]


# --- the comparison with the register ----------------------------------------------------------


def test_registered_escapes_pass(verify) -> None:
    escapes = verify.scan_escapes(REGISTERED)
    assert {(escape.name, escape.kind) for escape in escapes} == {
        ("Oracle.Answer", "extern"),
        ("Oracle.Answer", "bodyless"),
        ("Oracle.Table.Total", "axiom"),
        ("Oracle.Table.Total", "bodyless"),
    }
    register = verify.load_trusted(REGISTERED / "trusted.toml")
    assert len(register.escapes) == 2
    assert verify.check_escapes(escapes, register, REGISTERED) == []


def test_the_verify_command_passes_registered_escapes_on_to_the_proofs(verify, proofs, tmp_path: Path, capsys) -> None:
    assert run_command(verify, REGISTERED, REGISTERED / "trusted.toml", tmp_path) == 0
    assert proofs == [REGISTERED]
    out = capsys.readouterr().out
    assert "escapes: 4 in 1 Dafny files, each named in trusted.toml" in out
    assert "Oracle.dfy:3: an {:extern} attribute (extern) in Oracle.Answer" in out


def test_an_escape_the_register_does_not_name_fails_before_any_proof(verify, proofs, tmp_path: Path, capsys) -> None:
    # The stale fixture's register names no escape of the registered fixture's source.
    assert run_command(verify, REGISTERED, STALE / "trusted.toml", tmp_path) == 1
    assert proofs == []
    err = capsys.readouterr().err
    assert "no proof was run" in err
    for line in (
        "Oracle.dfy:3: an {:extern} attribute (extern) in Oracle.Answer: not listed in the Trusted_Assumption register",
        "Oracle.dfy:3: a declaration without a body (bodyless) in Oracle.Answer: not listed",
        "Oracle.dfy:11: an {:axiom} attribute (axiom) in Oracle.Table.Total: not listed",
        "Oracle.dfy:11: a declaration without a body (bodyless) in Oracle.Table.Total: not listed",
        "register entry Plain.dfy Plain.Removed: no escape in the source matches it",
    ):
        assert line in err


@pytest.mark.parametrize("case", ["assume", "axiom", "verify_false", "extern", "bodyless"])
def test_each_escape_kind_fails_the_verify_command_under_a_register_without_escapes(verify, proofs, tmp_path: Path, capsys, case: str) -> None:
    trusted = tmp_path / "trusted.toml"
    text = (STALE / "trusted.toml").read_text(encoding="utf-8")
    start, end = text.index("escapes = ["), text.index("]\n") + 2
    trusted.write_text(text[:start] + "escapes = []\n" + text[end:], encoding="utf-8")
    assert verify.load_trusted(trusted).escapes == ()
    assert run_command(verify, FIXTURES / case, trusted, tmp_path) == 1
    assert proofs == []
    escapes = verify.scan_escapes(FIXTURES / case)
    err = capsys.readouterr().err
    assert escapes and all(f"{escape}: not listed in the Trusted_Assumption register" in err for escape in escapes)
    # The clean fixture passes under the same register, so the failure comes from the escape.
    assert run_command(verify, FIXTURES / "clean", trusted, tmp_path) == 0
    assert proofs == [FIXTURES / "clean"]


def test_a_stale_register_entry_fails(verify, proofs, tmp_path: Path, capsys) -> None:
    assert verify.scan_escapes(STALE) == []
    register = verify.load_trusted(STALE / "trusted.toml")
    assert verify.check_escapes([], register, STALE) == [
        "register entry Plain.dfy Plain.Removed: no escape in the source matches it; remove the stale entry"
    ]
    assert run_command(verify, STALE, STALE / "trusted.toml", tmp_path) == 1
    assert proofs == []
    assert "register entry Plain.dfy Plain.Removed" in capsys.readouterr().err


def test_an_entry_matches_by_file_and_by_declaration_name(verify) -> None:
    escapes = verify.scan_escapes(REGISTERED)
    both = [("Oracle.dfy", "Oracle.Answer"), ("Oracle.dfy", "Oracle.Table.Total")]
    assert verify.check_escapes(escapes, register_with(verify, *both), REGISTERED) == []
    wrong_file = register_with(verify, ("Other.dfy", "Oracle.Answer"), both[1])
    problems = verify.check_escapes(escapes, wrong_file, REGISTERED)
    assert len(problems) == 3 and problems[2].startswith("register entry Other.dfy Oracle.Answer")
    assert all("in Oracle.Answer: not listed" in problem for problem in problems[:2])
    wrong_name = register_with(verify, ("Oracle.dfy", "Answer"), both[1])
    problems = verify.check_escapes(escapes, wrong_name, REGISTERED)
    assert len(problems) == 3 and problems[2].startswith("register entry Oracle.dfy Answer")
    # The Kernel directory's own name may lead the file, as in "kernel/Json.dfy"; another directory's may not.
    led = register_with(verify, ("registered/Oracle.dfy", "Oracle.Answer"), ("./Oracle.dfy", "Oracle.Table.Total"))
    assert verify.check_escapes(escapes, led, REGISTERED) == []
    elsewhere = register_with(verify, ("kernel/Oracle.dfy", "Oracle.Answer"), both[1])
    assert len(verify.check_escapes(escapes, elsewhere, REGISTERED)) == 3


# --- the required assumptions (39.8) -----------------------------------------------------------


@pytest.mark.parametrize("missing", ["dafny-verifier", "z3-solver", "dafny-python-compiler", "cpython", "ingestor-parsers", "adapter", "format-oracle"])
def test_a_register_without_a_required_assumption_fails_before_any_proof(verify, proofs, tmp_path: Path, capsys, missing: str) -> None:
    assert missing in verify.REQUIRED_ASSUMPTIONS
    text = (REGISTERED / "trusted.toml").read_text(encoding="utf-8")
    blocks = text.split("[[assumptions]]\n")
    kept = [block for block in blocks if not block.startswith(f'id = "{missing}"')]
    assert len(kept) == len(blocks) - 1
    trusted = tmp_path / "trusted.toml"
    trusted.write_text("[[assumptions]]\n".join(kept), encoding="utf-8")
    assert run_command(verify, REGISTERED, trusted, tmp_path) == 1
    assert proofs == []
    err = capsys.readouterr().err
    assert f"required assumptions are missing: ['{missing}']" in err and "no proof was run" in err


def test_the_required_assumptions_are_the_list_of_criterion_39_8(verify) -> None:
    assert set(verify.REQUIRED_ASSUMPTIONS) == {
        "dafny-verifier",
        "z3-solver",
        "dafny-python-compiler",
        "cpython",
        "ingestor-parsers",
        "adapter",
        "format-oracle",
    }


def test_an_escape_entry_without_a_justification_fails_the_command(verify, proofs, tmp_path: Path, capsys) -> None:
    text = (REGISTERED / "trusted.toml").read_text(encoding="utf-8")
    trusted = tmp_path / "trusted.toml"
    trusted.write_text(text.replace(', justification = "The oracle is supplied by the host."', ""), encoding="utf-8")
    assert run_command(verify, REGISTERED, trusted, tmp_path) == 1
    assert proofs == []
    assert "needs a non-empty justification" in capsys.readouterr().err


# --- the command -------------------------------------------------------------------------------


def test_a_missing_register_is_an_input_error(verify, proofs, tmp_path: Path, capsys) -> None:
    assert run_command(verify, FIXTURES / "clean", tmp_path / "absent.toml", tmp_path) == 2
    assert proofs == []
    assert "no such Trusted_Assumption register" in capsys.readouterr().err


def test_the_scan_runs_after_the_toolchain_check(verify, proofs, tmp_path: Path, monkeypatch, capsys) -> None:
    scanned: list[Path] = []
    real_scan = verify.scan_escapes
    monkeypatch.setattr(verify, "scan_escapes", lambda kernel_dir: scanned.append(kernel_dir) or real_scan(kernel_dir))
    mismatch = [verify.Mismatch("dafny-version", "4.11.0", "4.9.1")]
    assert verify.command_verify(FIXTURES / "assume", home=tmp_path, check=lambda toolchain, home: mismatch, trusted_file=STALE / "trusted.toml") == 1
    assert scanned == [] and proofs == []
    assert "dafny-version" in capsys.readouterr().err
    assert run_command(verify, FIXTURES / "clean", REGISTERED / "trusted.toml", tmp_path) == 1  # its entries are stale here
    assert scanned == [FIXTURES / "clean"] and proofs == []


def test_the_command_line_takes_the_register_as_a_parameter(verify, proofs, tmp_path: Path, monkeypatch, capsys) -> None:
    monkeypatch.setattr(verify, "check_toolchain", lambda toolchain, home: [])
    monkeypatch.setattr(verify, "locate_dafny", lambda: tmp_path)
    seen: list[Path] = []
    real = verify.command_verify

    def command_verify(kernel_dir, *, resource_limit=None, trusted_file=None, **rest):
        seen.append(trusted_file)
        assert rest == {"generated_dir": None, "write": False}  # a fixture Kernel has no compiled Python
        return real(kernel_dir, resource_limit=resource_limit, trusted_file=trusted_file, check=verify.check_toolchain)

    monkeypatch.setattr(verify, "command_verify", command_verify)
    assert verify.main(["verify", "--kernel", str(REGISTERED), "--trusted", str(REGISTERED / "trusted.toml")]) == 0
    assert verify.main(["verify", "--kernel", str(REGISTERED), "--trusted", str(STALE / "trusted.toml")]) == 1
    assert seen == [REGISTERED / "trusted.toml", STALE / "trusted.toml"]
    assert "Oracle.Answer: not listed in the Trusted_Assumption register" in capsys.readouterr().err


def test_the_fixture_kernels_of_the_proof_tests_have_no_escape(verify) -> None:
    # The proof tests run the command on these with the project's register, whose escapes list is empty.
    for case in ("passing", "false_lemma", "over_limit", "members"):
        assert verify.scan_escapes(REPO_ROOT / "tests" / "fixtures" / "kernel_fixtures" / case) == []
