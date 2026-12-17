"""The ``trace`` command of ``scripts/verify.py`` (Requirement 39.7).

The tests run on the fixture requirements file and Kernel source under
``tests/fixtures/trace/`` and on a small Python tree each test builds in a
temporary directory; one test parses the real ``requirements.md``.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

FIXTURES = REPO_ROOT / "tests" / "fixtures" / "trace"
REQUIREMENTS = FIXTURES / "requirements.md"
KERNEL = FIXTURES / "kernel"
HEADER = "criterion,method,evidence,primary\n"

TEST = "test:tests/unit/test_sample.py::"
# One row per name; the tests assemble matrices from these.
ROWS = {
    "1.1": f"1.1,Example,{TEST}test_a_file_is_parsed,yes",
    "1.2": f"1.2,Property,{TEST}TestRuns::test_two_runs_agree,yes",
    "1.3": "1.3,Checked,check:pipeline.soundness:final_pass,yes",
    "1.3 proof": "1.3,Proof,lemma:Theorems.CheckIsSound,no",
    "1.4": f"1.4,Property,{TEST}test_the_output_is_canonical[empty-object],yes",
    "1.4 proof": "1.4,Proof,lemma:Theorems.Canonical,no",
    "1.5": "1.5,Measured,table:Runtime on the reference laptop,yes",
    "1.6": "1.6,Static,static:test_no_set_is_iterated,yes",
    "1.7": f"1.7,Property,{TEST}test_the_order_does_not_matter,yes",
    "1.7 static": "1.7,Static,static:test_no_set_is_iterated,no",
    "37.1": "37.1,Proof,lemma:Theorems.CheckIsSound,yes",
    "37.2": "37.2,Proof,lemma:Theorems.Canonical,yes",
}
BASE = ("1.1", "1.2", "1.3", "1.5")  # passes, with criteria and secondary rows pending
COMPLETE = tuple(ROWS)  # passes a strict run


@pytest.fixture
def project(tmp_path: Path) -> Path:
    """A tests root and a source root holding the evidence the fixture rows name."""
    files = {
        "tests/unit/test_sample.py": (
            "import pytest\n\n"
            "def test_a_file_is_parsed():\n    pass\n\n"
            "class TestRuns:\n    def test_two_runs_agree(self):\n        pass\n\n"
            "@pytest.mark.parametrize('case', ['empty-object'])\n"
            "def test_the_output_is_canonical(case):\n    pass\n\n"
            "async def test_the_order_does_not_matter():\n    pass\n\n"
            "def helper():\n    pass\n\n"
            "class Helpers:\n    def test_in_a_class_pytest_skips(self):\n        pass\n"
        ),
        "tests/unit/test_lint.py": "def test_no_set_is_iterated():\n    pass\n",
        "tests/helpers.py": "def test_in_a_helper_file():\n    pass\n",
        "src/jsinfer/pipeline/soundness.py": (
            "def final_pass(schema, documents):\n    return True\n\n"
            "class Gate:\n    def admit(self):\n        return True\n"
        ),
        "src/jsinfer/pipeline/__init__.py": "def run():\n    pass\n",
        "src/jsinfer/__init__.py": "def version():\n    pass\n",
        "src/jsinfer/bench/reporting.py": 'RUNTIME = "Runtime on the reference laptop"\n',
        "elsewhere/test_outside.py": "def test_outside_the_tests_root():\n    pass\n",
    }
    for name, text in files.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return tmp_path


def run_trace(verify, project: Path, rows, *, strict: bool = False, requirements: Path = REQUIREMENTS) -> int:
    """Write ``rows`` (names of ROWS or literal rows) as the matrix and run the command on the fixtures."""
    matrix = project / "traceability.csv"
    matrix.write_text(HEADER + "".join(ROWS.get(row, row) + "\n" for row in rows), encoding="utf-8")
    arguments = ["trace", "--requirements", str(requirements), "--matrix", str(matrix), "--kernel", str(KERNEL)]
    arguments += ["--tests", str(project / "tests"), "--source", str(project / "src" / "jsinfer")]
    return verify.main(arguments + (["--strict"] if strict else []))


def replaced(rows, name: str, row: str) -> list[str]:
    assert name in rows
    return [row if entry == name else entry for entry in rows]


# --- parsing the requirements ---------------------------------------------------------------


def test_the_real_requirements_parse_to_the_full_criterion_list(verify) -> None:
    requirements = verify.parse_requirements(verify.REQUIREMENTS_FILE)
    per_requirement: dict[int, list[int]] = {}
    for criterion in requirements.criteria:
        per_requirement.setdefault(criterion.requirement, []).append(criterion.number)
    assert sorted(per_requirement) == list(range(1, 40))
    assert all(numbers == list(range(1, len(numbers) + 1)) for numbers in per_requirement.values())
    assert len(requirements.criteria) == 400
    assert (len(per_requirement[1]), len(per_requirement[37]), len(per_requirement[39])) == (11, 11, 9)
    for_all = [criterion.id for criterion in requirements.criteria if criterion.for_all]
    assert for_all == ["2.7", "2.8", "2.9", "2.13", "3.1", "3.5", "8.9", "14.3", "16.6", "25.7", "26.7", "26.8", "26.11", "27.4", "36.5"]


def test_the_real_table_2_parses_into_ordered_methods_and_theorems(verify) -> None:
    requirements = verify.parse_requirements(verify.REQUIREMENTS_FILE)
    assert len(requirements.table) == 20
    assert sum(len(row.criteria) for row in requirements.table) == 40

    def row(criterion: str) -> tuple[tuple[str, ...], tuple[int, ...]]:
        found = requirements.row_of(criterion)
        return found.methods, found.theorems

    assert row("3.1") == (("Checked",), (1,))
    assert row("3.5") == (("Checked", "Proof"), (3,))
    assert row("2.8") == (("Property", "Proof"), (7,))  # "Proof for the canonical form" reads as Proof
    assert row("16.6") == (("Checked", "Proof"), (5,))
    assert row("14.4") == (("Property", "Proof"), (10,))
    assert row("27.6") == (("Property", "Static", "Proof"), (2,))
    assert row("28.5") == (("Property",), (2, 3))
    assert row("31.7") == (("Property", "Proof"), (11, 1))
    assert row("29.9") == (("Measured",), ())
    assert requirements.row_of("1.1") is None


def test_the_fixture_requirements_parse(verify) -> None:
    requirements = verify.parse_requirements(REQUIREMENTS)
    assert [criterion.id for criterion in requirements.criteria] == ["1.1", "1.2", "1.3", "1.4", "1.5", "1.6", "1.7", "37.1", "37.2"]
    # 1.6 only quotes the phrase; 1.3 uses it in the middle of the sentence.
    assert [criterion.id for criterion in requirements.criteria if criterion.for_all] == ["1.2", "1.3"]
    assert [(row.criteria, row.methods, row.theorems) for row in requirements.table] == [
        (("1.3",), ("Checked", "Proof"), (1,)),
        (("1.4",), ("Property", "Proof"), (2,)),
        (("1.5",), ("Measured",), ()),
        (("1.7",), ("Property", "Static"), ()),
    ]


@pytest.mark.parametrize(
    ("old", "new", "message"),
    [
        ("2. FOR ALL inputs", "3. FOR ALL inputs", "numbers a criterion 3 where 2 is next"),
        ("| 1.5 | Runtime", "| 1.9 | Runtime", "Table 2 names criterion 1.9, which does not exist"),
        ("| 1.5 | Runtime", "| 1.3 | Runtime", "Table 2 names criterion 1.3 twice"),
        ("| Measured |", "| Benchmarked |", "does not start with a method"),
        ("| Checked; Proof |", "| Checked; |", "does not start with a method"),
        ("| 1.5 | Runtime", "| the fifth | Runtime", "'the fifth' in the Criteria cell is not a criterion"),
        ("### Requirement 37:", "### Requirement 1:", "Requirement 1 appears twice"),
    ],
)
def test_a_malformed_requirements_file_is_rejected(verify, project: Path, capsys, old: str, new: str, message: str) -> None:
    text = REQUIREMENTS.read_text(encoding="utf-8")
    assert old in text
    broken = project / "requirements.md"
    broken.write_text(text.replace(old, new, 1), encoding="utf-8")
    with pytest.raises(verify.RequirementsError, match=message):
        verify.parse_requirements(broken)
    assert run_trace(verify, project, BASE, requirements=broken) == 2
    assert message in capsys.readouterr().err


def test_a_missing_requirements_or_matrix_file_is_an_input_error(verify, project: Path) -> None:
    assert run_trace(verify, project, BASE, requirements=project / "absent.md") == 2
    assert verify.command_trace(REQUIREMENTS, project / "absent.csv") == 2


def test_a_requirements_file_that_is_not_utf_8_is_an_input_error(verify, project: Path, capsys) -> None:
    broken = project / "requirements.md"
    broken.write_bytes(REQUIREMENTS.read_bytes() + b"\xff\xfe\n")
    assert run_trace(verify, project, BASE, requirements=broken) == 2
    assert "requirements.md" in capsys.readouterr().err


# --- reading Dafny source ---------------------------------------------------------------------


def test_the_kernel_declarations_are_found_by_qualified_name(verify) -> None:
    assert verify.kernel_declarations(KERNEL) == {
        "Theorems": "module",
        "Theorems.Check": "function",
        "Theorems.CheckIsSound": "lemma",
        "Theorems.Canonical": "function",
        "Theorems.Shape.SideIsNatural": "lemma",  # a member, named as Dafny names it
        "Theorems.ColoursDiffer": "lemma",  # Colour has no member
        "Theorems.Inner": "module",
        "Theorems.Inner.Nested": "lemma",
        "OutsideEveryModule": "lemma",
    }


def test_comments_and_literals_are_blanked_in_place(verify) -> None:
    source = 'var c := \'"\'; var s := "a // \\" lemma X"; x\' /* a /* lemma Y */ b */ lemma Z() // lemma Q\n@"C:\\" lemma W'
    code = verify.dafny_code(source)
    assert len(code) == len(source) and code.count("\n") == 1
    assert [word for word in ("X", "Y", "Q", "Z", "W") if f"lemma {word}" in code] == ["Z", "W"]
    assert "x'" in code


# --- the matrix against the requirements ------------------------------------------------------


def test_a_matrix_with_pending_criteria_passes_and_counts_them_per_requirement(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, BASE) == 0
    out = capsys.readouterr().out
    assert "9 criteria in 2 requirements, 4 Table 2 rows, 4 matrix rows" in out
    assert "5 of 9 criteria have no primary row" in out
    assert "Requirement 1: 3 of 7 pending" in out and "Requirement 37: 2 of 2 pending" in out
    assert "1.3 Proof; 1.4 Proof; 1.7 Static" in out


def test_the_fixture_matrix_file_is_the_base_matrix(verify, project: Path) -> None:
    assert (FIXTURES / "traceability.csv").read_text(encoding="utf-8") == HEADER + "".join(ROWS[name] + "\n" for name in BASE)


def test_a_complete_matrix_passes_a_strict_run(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, COMPLETE, strict=True) == 0
    out = capsys.readouterr().out
    assert "pending" not in out and "trace: passed" in out


def test_a_criterion_with_two_primary_rows_fails(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, [*BASE, f"1.1,Example,{TEST}TestRuns::test_two_runs_agree,yes"]) == 1
    assert "criterion 1.1 has 2 primary rows" in capsys.readouterr().err


def test_a_row_for_a_criterion_that_does_not_exist_fails(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, [*BASE, f"1.8,Example,{TEST}test_a_file_is_parsed,yes"]) == 1
    assert "there is no criterion 1.8" in capsys.readouterr().err
    assert run_trace(verify, project, [*BASE, f"2.1,Example,{TEST}test_a_file_is_parsed,no"]) == 1


@pytest.mark.parametrize(
    ("row", "message"),
    [
        ("1.4,Proof,lemma:Theorems.Missing,yes", "no lemma Theorems.Missing"),
        ("1.4,Proof,lemma:Theorems.OnlyInAComment,yes", "no lemma Theorems.OnlyInAComment"),
        ("1.4,Proof,lemma:Theorems.OnlyInAString,yes", "no lemma Theorems.OnlyInAString"),
        ("1.4,Proof,lemma:Theorems.Inner,yes", "no lemma Theorems.Inner"),
        ("1.4,Proof,lemma:CheckIsSound,yes", "a lemma is named Module.Name"),
        ("1.4,Proof,lemma:Other.CheckIsSound,yes", "no lemma Other.CheckIsSound"),
        ("1.4,Proof,lemma:Theorems.SideIsNatural,yes", "no lemma Theorems.SideIsNatural"),  # it is a member of Shape
        ("1.4,Proof,lemma:Theorems.Colour.ColoursDiffer,yes", "no lemma Theorems.Colour.ColoursDiffer"),
        (f"1.4,Property,{TEST}helper,yes", "helper is not a name pytest collects"),
        (f"1.4,Property,{TEST}Helpers::test_in_a_class_pytest_skips,yes", "is not a name pytest collects"),
        ("1.4,Static,static:helper,yes", "no test named helper"),
        (f"1.4,Property,{TEST}test_not_written,yes", "no test test_not_written"),
        (f"1.4,Property,{TEST}test_two_runs_agree,yes", "no test test_two_runs_agree"),  # it is a method of TestRuns
        ("1.4,Property,test:tests/unit/test_absent.py::test_a_file_is_parsed,yes", "no test file tests/unit/test_absent.py"),
        ("1.4,Property,test:elsewhere/test_outside.py::test_outside_the_tests_root,yes", "no test file elsewhere/test_outside.py"),
        ("1.4,Property,test:tests/unit/test_sample.py,yes", "a test is named <file>::<function>"),
        ("1.4,Static,static:test_no_such_rule,yes", "no test named test_no_such_rule"),
        ("1.4,Static,static:test_in_a_helper_file,yes", "no test named test_in_a_helper_file"),
        ("1.4,Checked,check:pipeline.soundness:first_pass,yes", "no function first_pass"),
        ("1.4,Checked,check:pipeline.absent:final_pass,yes", "no module pipeline.absent"),
        ("1.4,Checked,check:pipeline.soundness,yes", "a run-time check is named <module>:<function>"),
        ("1.4,Checked,check:../tests/helpers:test_in_a_helper_file,yes", "a run-time check is named <module>:<function>"),
        ("1.4,Property,table:Memory on the reference laptop,yes", "no table titled 'Memory on the reference laptop'"),
    ],
)
def test_evidence_that_does_not_exist_fails(verify, project: Path, capsys, row: str, message: str) -> None:
    assert run_trace(verify, project, [*BASE, row]) == 1
    err = capsys.readouterr().err
    assert "the evidence does not resolve" in err and message in err


def test_table_evidence_needs_the_reporting_module(verify, project: Path, capsys) -> None:
    (project / "src" / "jsinfer" / "bench" / "reporting.py").unlink()
    assert run_trace(verify, project, BASE) == 1
    assert "no bench/reporting.py" in capsys.readouterr().err


@pytest.mark.parametrize(
    "row",
    [
        "1.4,Proof,lemma:Theorems.Inner.Nested,yes",
        "1.4,Proof,lemma:Theorems.Canonical,yes",  # a function with a postcondition
        f"1.4,Property,{TEST}test_the_output_is_canonical,yes",
        "1.4,Checked,check:jsinfer.pipeline.soundness:final_pass,yes",
        "1.4,Checked,check:pipeline.soundness:Gate.admit,yes",
        "1.4,Checked,check:pipeline:run,yes",
        "1.4,Checked,check:jsinfer:version,yes",
        "1.4,Proof,lemma:Theorems.Shape.SideIsNatural,yes",
    ],
)
def test_each_spelling_of_existing_evidence_resolves(verify, project: Path, row: str) -> None:
    assert run_trace(verify, project, [*BASE, row]) == 0


@pytest.mark.parametrize("method", ["Example", "Inspection"])
def test_a_for_all_criterion_with_a_weak_primary_method_fails(verify, project: Path, capsys, method: str) -> None:
    rows = replaced(BASE, "1.2", f"1.2,{method},{TEST}TestRuns::test_two_runs_agree,yes")
    assert run_trace(verify, project, rows) == 1
    assert f'1.2 is phrased "FOR ALL" and has the primary method {method}' in capsys.readouterr().err


def test_a_for_all_criterion_may_have_weak_secondary_evidence_and_a_quoted_phrase_does_not_count(verify, project: Path) -> None:
    rows = [*BASE, f"1.2,Example,{TEST}test_a_file_is_parsed,no", f"1.6,Example,{TEST}test_a_file_is_parsed,yes"]
    assert run_trace(verify, project, rows) == 0


def test_a_checked_proof_row_with_primary_property_fails(verify, project: Path, capsys) -> None:
    rows = replaced(BASE, "1.3", f"1.3,Property,{TEST}test_a_file_is_parsed,yes")
    assert run_trace(verify, project, rows) == 1
    assert "1.3 has the primary method Property, weaker than Checked" in capsys.readouterr().err


def test_a_property_proof_row_with_primary_checked_passes(verify, project: Path) -> None:
    assert run_trace(verify, project, [*BASE, "1.4,Checked,check:pipeline.soundness:final_pass,yes"]) == 0
    assert run_trace(verify, project, [*BASE, "1.4"]) == 0  # the first method itself
    assert run_trace(verify, project, [*BASE, "1.4,Proof,lemma:Theorems.Canonical,yes"]) == 0


def test_a_measured_row_with_primary_proof_fails(verify, project: Path, capsys) -> None:
    rows = replaced(BASE, "1.5", "1.5,Proof,lemma:Theorems.CheckIsSound,yes")
    assert run_trace(verify, project, rows) == 1
    assert "1.5 has the primary method Proof, weaker than Measured" in capsys.readouterr().err


def test_measured_never_satisfies_another_row(verify, project: Path, capsys) -> None:
    rows = replaced(BASE, "1.3", "1.3,Measured,table:Runtime on the reference laptop,yes")
    assert run_trace(verify, project, rows) == 1
    assert "1.3 has the primary method Measured, weaker than Checked" in capsys.readouterr().err


def test_a_secondary_proof_row_is_pending_while_its_theorem_has_no_lemma_row(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, BASE) == 0
    assert "1.3 Proof" in capsys.readouterr().out
    # A row for 37.1 that is not a resolving lemma row does not make the theorem exist.
    assert run_trace(verify, project, [*BASE, f"37.1,Example,{TEST}test_a_file_is_parsed,yes"]) == 0


def test_a_secondary_proof_row_is_required_once_its_theorem_has_a_lemma_row(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, [*BASE, "37.1"]) == 1
    err = capsys.readouterr().err
    assert "1.3: Table 2 names Proof as further evidence and K1 has a lemma row" in err
    assert run_trace(verify, project, [*BASE, "37.1", "1.3 proof"]) == 0
    # K2 is the theorem of 1.4, not of 1.3.
    assert run_trace(verify, project, [*BASE, "37.2"]) == 1
    assert "1.4: Table 2 names Proof" in capsys.readouterr().err


def test_a_secondary_proof_row_naming_a_missing_lemma_fails(verify, project: Path, capsys) -> None:
    assert run_trace(verify, project, [*BASE, "1.3,Proof,lemma:Theorems.NotProvenYet,no"]) == 1
    assert "no lemma Theorems.NotProvenYet" in capsys.readouterr().err


def test_a_pending_criterion_passes_without_strict_and_fails_with_it(verify, project: Path, capsys) -> None:
    rows = [name for name in COMPLETE if name != "1.6"]
    assert run_trace(verify, project, rows) == 0
    assert "Requirement 1: 1 of 7 pending" in capsys.readouterr().out
    assert run_trace(verify, project, rows, strict=True) == 1
    assert "strict" in capsys.readouterr().err


def test_a_criterion_with_only_secondary_rows_is_pending(verify, project: Path, capsys) -> None:
    rows = replaced(COMPLETE, "1.6", "1.6,Static,static:test_no_set_is_iterated,no")
    assert run_trace(verify, project, rows) == 0
    assert "Requirement 1: 1 of 7 pending" in capsys.readouterr().out
    assert run_trace(verify, project, rows, strict=True) == 1


def test_a_pending_secondary_row_passes_without_strict_and_fails_with_it(verify, project: Path, capsys) -> None:
    rows = [name for name in COMPLETE if name != "1.7 static"]
    assert run_trace(verify, project, rows) == 0
    out = capsys.readouterr().out
    assert "1 secondary rows Table 2 names are not in the matrix yet" in out and "1.7 Static" in out
    assert run_trace(verify, project, rows, strict=True) == 1


def test_the_report_lists_failures_and_pending_rows_separately(verify, project: Path) -> None:
    requirements = verify.parse_requirements(REQUIREMENTS)
    matrix = project / "traceability.csv"
    matrix.write_text(HEADER + "".join(ROWS[name] + "\n" for name in BASE) + "1.4,Proof,lemma:Theorems.Missing,no\n", encoding="utf-8")
    resolver = verify.EvidenceResolver(KERNEL, project / "tests", project / "src" / "jsinfer")
    report = verify.trace(requirements, verify.load_traceability(matrix), resolver)
    assert len(report.failures) == 1 and not report.ok
    assert report.pending_criteria == ("1.4", "1.6", "1.7", "37.1", "37.2")
    assert report.pending_secondary == ("1.3 Proof", "1.7 Static")
    assert report.pending_by_requirement == ((1, 3, 7), (37, 2, 2))
