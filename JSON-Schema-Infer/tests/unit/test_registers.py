"""The traceability matrix and the Trusted_Assumption register (Requirements 39.7, 39.8)."""

from __future__ import annotations

import ast
from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

HEADER = "criterion,method,evidence,primary\n"


def test_the_traceability_matrix_parses(verify) -> None:
    rows = verify.load_traceability()
    assert rows and all(row.method in verify.METHODS and row.kind in verify.EVIDENCE_KINDS for row in rows)
    assert verify.ORDERED_METHODS == ("Proof", "Checked", "Static", "Property", "Example", "Inspection")
    assert set(verify.METHODS) - set(verify.ORDERED_METHODS) == {"Measured"}


def test_every_test_named_as_evidence_exists(verify) -> None:
    for row in verify.load_traceability():
        if row.kind != "test":
            continue
        file, _, function = row.reference.partition("::")
        tree = ast.parse((REPO_ROOT / file).read_text(encoding="utf-8"))
        assert function in {node.name for node in ast.walk(tree) if isinstance(node, ast.FunctionDef)}, row


@pytest.mark.parametrize(
    ("row", "message"),
    [
        ("3.1,Hoped,test:tests/unit/test_x.py::test_y,yes", "unknown method 'Hoped'"),
        ("3.1,Proof,rumour:Check.CheckCorrect,yes", "evidence 'rumour:Check.CheckCorrect'"),
        ("3.1,Proof,Check.CheckCorrect,yes", "evidence 'Check.CheckCorrect'"),
        ("3.1,Proof,lemma:,yes", "evidence 'lemma:'"),
        ("three,Proof,lemma:Check.CheckCorrect,yes", "'three' is not a criterion"),
        ("3.1,Proof,lemma:Check.CheckCorrect,maybe", "primary must be yes or no"),
        ("3.1,Proof,lemma:Check.CheckCorrect", "expected 4 columns"),
    ],
)
def test_a_malformed_row_is_rejected_with_the_row(verify, tmp_path: Path, row: str, message: str) -> None:
    path = tmp_path / "traceability.csv"
    path.write_text(HEADER + "3.5,Checked,check:soundness.widening,yes\n" + row + "\n", encoding="utf-8")
    with pytest.raises(verify.RegisterError, match=message) as info:
        verify.load_traceability(path)
    assert ":3:" in str(info.value) and row in str(info.value)


def test_a_criterion_has_one_primary_row_and_any_number_of_secondary_rows(verify, tmp_path: Path) -> None:
    path = tmp_path / "traceability.csv"
    path.write_text(HEADER + "3.5,Checked,check:soundness.widening,yes\n3.5,Proof,lemma:Widen.WidensSound,no\n", encoding="utf-8")
    rows = verify.load_traceability(path)
    assert [(r.criterion, r.method, r.kind, r.reference, r.primary) for r in rows] == [
        ("3.5", "Checked", "check", "soundness.widening", True),
        ("3.5", "Proof", "lemma", "Widen.WidensSound", False),
    ]
    path.write_text(path.read_text(encoding="utf-8") + "3.5,Property,test:tests/property/test_p08.py::test_x,yes\n", encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="criterion 3.5 has 2 primary rows"):
        verify.load_traceability(path)
    path.write_text("criterion,method,evidence\n", encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="header"):
        verify.load_traceability(path)


def test_every_required_assumption_is_registered(verify) -> None:
    register = verify.load_trusted()
    ids = [assumption.id for assumption in register.assumptions]
    assert set(verify.REQUIRED_ASSUMPTIONS) <= set(ids) and len(ids) == len(set(ids))
    assert all(a.assumes and a.guarantees and a.justification for a in register.assumptions)
    assert register.escapes == ()  # the Kernel is designed to need no Dafny escape


def _register_text(verify) -> str:
    return verify.TRUSTED_FILE.read_text(encoding="utf-8")


def test_an_entry_without_a_justification_is_rejected_with_the_entry(verify, tmp_path: Path) -> None:
    text = _register_text(verify)
    start = text.index('id = "adapter"')
    end = text.index("justification", start)
    path = tmp_path / "trusted.toml"
    path.write_text(text[:end] + "note" + text[end + len("justification"):], encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="assumption 'adapter': needs a non-empty justification"):
        verify.load_trusted(path)


def test_a_missing_required_assumption_and_a_bad_escape_are_rejected(verify, tmp_path: Path) -> None:
    text = _register_text(verify)
    path = tmp_path / "trusted.toml"
    path.write_text(text.replace('id = "format-oracle"', 'id = "format-guess"'), encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="format-oracle"):
        verify.load_trusted(path)
    path.write_text(text.replace("escapes = []", 'escapes = [{file = "kernel/Valid.dfy", name = "Hole"}]'), encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="escape 'Hole': needs a non-empty justification"):
        verify.load_trusted(path)
    path.write_text(
        text.replace("escapes = []", 'escapes = [{file = "kernel/Valid.dfy", name = "Hole", justification = "stated in the design"}]'),
        encoding="utf-8",
    )
    assert verify.load_trusted(path).escapes == (verify.Escape("kernel/Valid.dfy", "Hole", "stated in the design"),)
    path.write_text(text.replace('id = "cpython"', 'id = "adapter"'), encoding="utf-8")
    with pytest.raises(verify.RegisterError, match="'adapter' is listed 2 times"):
        verify.load_trusted(path)
