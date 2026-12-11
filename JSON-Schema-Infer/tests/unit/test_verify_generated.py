"""The ``verify`` command's regeneration and comparison of the compiled Kernel (Requirement 39.3, task 8.3).

The comparison itself is tested on plain directories. The whole step runs on
the small Kernel under ``tests/fixtures/kernel_fixtures/passing``, with the
compiled Python and the stamp in a temporary directory, never on ``kernel/``;
those tests are skipped when Dafny is not installed.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from tests.conftest import REPO_ROOT

PASSING = REPO_ROOT / "tests" / "fixtures" / "kernel_fixtures" / "passing"


@pytest.fixture
def dafny(verify) -> Path:
    """The installed Dafny, or a skip."""
    home = verify.locate_dafny()
    if home is None or not (home / "dafny").exists():
        pytest.skip("Dafny is not installed")
    return home


def fill(directory: Path, files: dict[str, bytes]) -> Path:
    for name, content in files.items():
        (directory / name).parent.mkdir(parents=True, exist_ok=True)
        (directory / name).write_bytes(content)
    return directory


def snapshot(directory: Path) -> dict[str, bytes]:
    return {path.relative_to(directory).as_posix(): path.read_bytes() for path in sorted(directory.rglob("*")) if path.is_file()}


# --- the comparison ----------------------------------------------------------------------------

FILES = {"A.py": b"a = 1\n", "B.py": b"b = 2\n", "kernel-py.dtr": b"x\n"}


def test_identical_directories_have_no_difference(verify, tmp_path: Path) -> None:
    fresh, held = fill(tmp_path / "fresh", FILES), fill(tmp_path / "held", FILES)
    assert verify.compare_generated(fresh, held) == []


def test_an_edited_a_missing_and_an_extra_file_are_each_named(verify, tmp_path: Path) -> None:
    fresh = fill(tmp_path / "fresh", FILES)
    held = fill(tmp_path / "held", {"A.py": b"a = 2\n", "kernel-py.dtr": b"x\n", "C.py": b"", "sub/D.py": b""})
    assert verify.compare_generated(fresh, held) == [
        "A.py: differs from the compiler's output",
        f"B.py: missing from {held}",
        f"C.py: in {held}, but the compiler does not produce it",
        f"sub/D.py: in {held}, but the compiler does not produce it",
    ]


def test_one_changed_byte_is_a_difference(verify, tmp_path: Path) -> None:
    fresh = fill(tmp_path / "fresh", FILES)
    for change in (b"a = 1\r\n", b"a = 1", b"a = 1\n\n", b"A = 1\n"):
        held = fill(tmp_path / "held", {**FILES, "A.py": change})
        assert verify.compare_generated(fresh, held) == ["A.py: differs from the compiler's output"]


def test_byte_code_caches_are_not_compared(verify, tmp_path: Path) -> None:
    fresh = fill(tmp_path / "fresh", FILES)
    held = fill(tmp_path / "held", {**FILES, "__pycache__/A.cpython-311.pyc": b"\x00", "stray.pyc": b"\x00"})
    assert verify.compare_generated(fresh, held) == []


def test_a_compiled_kernel_that_does_not_exist_lacks_every_file(verify, tmp_path: Path) -> None:
    fresh = fill(tmp_path / "fresh", FILES)
    assert verify.compare_generated(fresh, tmp_path / "none") == [f"{name}: missing from {tmp_path / 'none'}" for name in sorted(FILES)]


def test_replacing_leaves_exactly_the_fresh_files(verify, tmp_path: Path) -> None:
    fresh = fill(tmp_path / "fresh", FILES)
    held = fill(tmp_path / "held", {"A.py": b"old", "C.py": b"extra", "__pycache__/C.pyc": b"\x00"})
    verify.replace_generated(fresh, held)
    assert snapshot(held) == FILES
    assert verify.compare_generated(fresh, held) == []


# --- the whole step, with Dafny ----------------------------------------------------------------


def run(verify, generated: Path, *extra: str) -> int:
    return verify.main(["verify", "--kernel", str(PASSING), "--generated", str(generated), *extra])


@pytest.fixture
def generated(verify, dafny: Path, tmp_path: Path, capsys) -> Path:
    """The fixture Kernel translated by ``verify --write`` into a fresh directory."""
    directory = tmp_path / "pkg" / "_generated"
    assert run(verify, directory, "--write") == 0
    out = capsys.readouterr().out
    assert f"compiled Kernel: {directory} replaced with the compiler's output" in out
    return directory


def test_write_produces_the_translation_and_the_stamp(verify, generated: Path) -> None:
    names = sorted(snapshot(generated))
    assert {"Arith.py", "Order.py", "module_.py", "kernel-py.dtr"} <= set(names)
    record = json.loads((generated.parent / "verified.json").read_text(encoding="utf-8"))
    toolchain = verify.load_toolchain()
    assert record == {
        "dafny": toolchain.dafny_version,
        "digest": verify.load_stamp().kernel_digest(generated),
        "kernel_version": None,  # the fixture Kernel has no `Api.Version`
        "z3": toolchain.z3_version,
    }
    assert f"import {verify.PYTHON_MODULE}.module_ as module_" in (generated / "Arith.py").read_text(encoding="utf-8")


def test_an_unchanged_compiled_kernel_passes_and_is_not_touched(verify, generated: Path, capsys) -> None:
    before, stamp = snapshot(generated), (generated.parent / "verified.json").read_bytes()
    assert run(verify, generated) == 0
    out = capsys.readouterr().out
    assert f"compiled Kernel: the {len(before)} files of {generated} are byte-identical to the compiler's output" in out
    assert snapshot(generated) == before and (generated.parent / "verified.json").read_bytes() == stamp


def test_translating_twice_gives_the_same_bytes(verify, dafny: Path, tmp_path: Path) -> None:
    toolchain = verify.load_toolchain()
    outputs = []
    for name in ("one", "two"):
        (tmp_path / name).mkdir()
        status, _, fresh = verify.translate(toolchain, dafny, PASSING, tmp_path / name)
        assert status == 0
        outputs.append(snapshot(fresh))
    assert outputs[0] == outputs[1] and outputs[0]


def damage_edit(generated: Path) -> str:
    with (generated / "Arith.py").open("ab") as file:
        file.write(b"# edited by hand\n")
    return "Arith.py: differs from the compiler's output"


def damage_delete(generated: Path) -> str:
    (generated / "Order.py").unlink()
    return f"Order.py: missing from {generated}"


def damage_add(generated: Path) -> str:
    (generated / "Extra.py").write_text("x = 1\n", encoding="utf-8")
    return f"Extra.py: in {generated}, but the compiler does not produce it"


@pytest.mark.parametrize("damage", [damage_edit, damage_delete, damage_add], ids=["edited", "deleted", "added"])
def test_a_changed_compiled_kernel_fails_and_is_reported(verify, generated: Path, capsys, damage) -> None:
    problem = damage(generated)
    damaged = snapshot(generated)
    (generated.parent / "verified.json").unlink()
    assert run(verify, generated) == 1
    captured = capsys.readouterr()
    assert [line.strip() for line in captured.err.splitlines() if line.startswith("  ")][:-1] == [problem]
    assert "proofs: all 8 pass" in captured.out
    # Without --write nothing is changed, and no stamp is written for a Kernel that failed a step.
    assert snapshot(generated) == damaged
    assert not (generated.parent / "verified.json").exists()
    # --write restores the compiler's output and the stamp.
    assert run(verify, generated, "--write") == 0
    assert run(verify, generated) == 0
    assert (generated.parent / "verified.json").is_file()


def test_a_failing_proof_stops_before_the_compiled_kernel_and_the_stamp(verify, dafny: Path, tmp_path: Path, capsys) -> None:
    generated = tmp_path / "pkg" / "_generated"
    false_lemma = PASSING.parent / "false_lemma"
    assert verify.main(["verify", "--kernel", str(false_lemma), "--generated", str(generated), "--write"]) == 1
    assert "compiled Kernel" not in capsys.readouterr().out
    assert not generated.exists() and not (generated.parent / "verified.json").exists()


def test_a_fixture_kernel_without_generated_code_skips_the_step(verify, dafny: Path, capsys) -> None:
    assert verify.main(["verify", "--kernel", str(PASSING)]) == 0
    out = capsys.readouterr().out
    assert "compiled Kernel" not in out and "stamp:" not in out


def test_write_needs_a_compiled_kernel_directory(verify) -> None:
    with pytest.raises(SystemExit) as raised:
        verify.main(["verify", "--kernel", str(PASSING), "--write"])
    assert raised.value.code == 2


# --- the repository ----------------------------------------------------------------------------


def test_the_committed_compiled_kernel_is_what_the_pinned_compiler_produces(verify, dafny: Path, tmp_path: Path) -> None:
    """The comparison `verify` makes on ``kernel/``, without running the proofs."""
    status, output, fresh = verify.translate(verify.load_toolchain(), dafny, verify.KERNEL_DIR, tmp_path)
    assert status == 0, output
    assert verify.compare_generated(fresh, verify.GENERATED_DIR) == []
