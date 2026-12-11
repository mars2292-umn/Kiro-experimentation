"""The verified-build stamp (Requirement 39.9, task 8.4)."""

from __future__ import annotations

import json
import shutil
import subprocess
import zipfile
from pathlib import Path

import pytest

from jsinfer.kernel import adapter, stamp
from tests.conftest import REPO_ROOT

FILES = {"Api.py": b"x = 1\n", "Json.py": b"y = 2\n", "kernel-py.dtr": b"z\n"}


def fill(directory: Path, files: dict[str, bytes]) -> Path:
    for name, content in files.items():
        (directory / name).parent.mkdir(parents=True, exist_ok=True)
        (directory / name).write_bytes(content)
    return directory


@pytest.fixture
def installed(tmp_path: Path) -> tuple[Path, Path]:
    """A copy of the committed compiled Kernel and of its record."""
    generated = tmp_path / "kernel" / "_generated"
    shutil.copytree(stamp.GENERATED_DIR, generated, ignore=shutil.ignore_patterns("__pycache__"))
    shutil.copyfile(stamp.VERIFIED_FILE, tmp_path / "kernel" / "verified.json")
    return generated, tmp_path / "kernel" / "verified.json"


def test_a_clean_tree_is_verified() -> None:
    result = stamp.kernel_stamp()
    assert result.verified is True
    assert result.version == adapter.VERSION == "0.1.0"
    assert result.digest == stamp.kernel_digest() and len(result.digest) == 64


def test_the_record_holds_the_digest_the_versions_and_no_timestamp(verify) -> None:
    text = stamp.VERIFIED_FILE.read_text(encoding="utf-8")
    toolchain = verify.load_toolchain()
    assert json.loads(text) == {
        "dafny": toolchain.dafny_version,
        "digest": stamp.kernel_digest(),
        "kernel_version": adapter.VERSION,
        "z3": toolchain.z3_version,
    }
    assert text == stamp.verified_record(stamp.kernel_digest(), adapter.VERSION, toolchain.dafny_version, toolchain.z3_version)


def test_the_verify_command_uses_this_definition_of_the_digest(verify, tmp_path: Path) -> None:
    loaded = verify.load_stamp()
    assert Path(loaded.__file__) == Path(stamp.__file__)
    directory = fill(tmp_path / "g", FILES)
    assert loaded.kernel_digest(directory) == stamp.kernel_digest(directory)
    verify.write_stamp(verify.load_toolchain(), directory, tmp_path / "verified.json")
    assert json.loads((tmp_path / "verified.json").read_text(encoding="utf-8"))["digest"] == stamp.kernel_digest(directory)


def test_one_changed_byte_in_a_generated_file_is_not_verified(installed: tuple[Path, Path]) -> None:
    generated, record = installed
    clean = stamp.kernel_stamp(generated, record)
    assert clean.verified is True
    content = (generated / "Check.py").read_bytes()
    (generated / "Check.py").write_bytes(content[:100] + bytes([content[100] ^ 1]) + content[101:])
    changed = stamp.kernel_stamp(generated, record)
    assert changed.verified is False and changed.digest != clean.digest and changed.version == clean.version


@pytest.mark.parametrize("change", ["added", "removed", "renamed"])
def test_a_changed_file_set_is_not_verified(installed: tuple[Path, Path], change: str) -> None:
    generated, record = installed
    if change == "added":
        (generated / "Extra.py").write_bytes(b"")
    elif change == "removed":
        (generated / "module_.py").unlink()
    else:
        (generated / "module_.py").rename(generated / "module__.py")
    assert stamp.kernel_stamp(generated, record).verified is False


def test_a_missing_or_unreadable_record_is_not_verified(installed: tuple[Path, Path]) -> None:
    generated, record = installed
    digest = stamp.kernel_digest(generated)
    for content in (None, b"", b"not json", b"[]", b"{}", json.dumps({"digest": digest[:-1]}).encode(), b"\xff\xfe"):
        record.unlink(missing_ok=True)
        if content is not None:
            record.write_bytes(content)
        result = stamp.kernel_stamp(generated, record)
        assert result == (adapter.VERSION, digest, False)


def test_a_missing_compiled_kernel_does_not_raise(tmp_path: Path) -> None:
    assert stamp.kernel_stamp(tmp_path / "none", tmp_path / "verified.json") == (None, None, False)
    assert stamp.kernel_stamp(fill(tmp_path / "g", {"Json.py": b""}), tmp_path / "verified.json").version is None


def test_byte_code_caches_do_not_change_the_digest(installed: tuple[Path, Path]) -> None:
    generated, record = installed
    fill(generated, {"__pycache__/Api.cpython-311.pyc": b"\x00\x01", "Api.pyc": b"\x00"})
    assert stamp.kernel_stamp(generated, record).verified is True


def test_the_digest_does_not_depend_on_the_order_the_file_system_lists_files(tmp_path: Path, monkeypatch) -> None:
    files = {**FILES, "sub/Deep.py": b"d\n", "a.py": b"", "Z.py": b"\n"}
    forward = fill(tmp_path / "forward", files)
    backward = fill(tmp_path / "backward", dict(reversed(files.items())))
    expected = stamp.kernel_digest(forward)
    assert stamp.kernel_digest(backward) == expected
    listed = Path.rglob

    def reversed_rglob(self: Path, pattern: str):  # noqa: ANN202
        return reversed(list(listed(self, pattern)))

    monkeypatch.setattr(Path, "rglob", reversed_rglob)
    assert stamp.kernel_digest(forward) == expected
    assert stamp.kernel_files(forward) == ["Api.py", "Json.py", "Z.py", "a.py", "kernel-py.dtr", "sub/Deep.py"]


def test_the_digest_separates_paths_from_contents(tmp_path: Path) -> None:
    one = fill(tmp_path / "one", {"a": b"bc"})
    two = fill(tmp_path / "two", {"ab": b"c"})
    three = fill(tmp_path / "three", {"a": b"b", "c": b""})
    assert len({stamp.kernel_digest(d) for d in (one, two, three)}) == 3


def test_a_built_wheel_contains_the_record_and_the_compiled_kernel(tmp_path: Path) -> None:
    uv = shutil.which("uv")
    if uv is None:
        pytest.skip("uv is not installed")
    built = subprocess.run(
        [uv, "build", "--wheel", "--offline", "--out-dir", str(tmp_path)], cwd=REPO_ROOT, capture_output=True, text=True, check=False
    )
    if built.returncode != 0 and "hatchling" in built.stderr:
        pytest.skip("the build backend is not available offline")
    assert built.returncode == 0, built.stderr
    (wheel,) = tmp_path.glob("jsinfer-*.whl")
    with zipfile.ZipFile(wheel) as archive:
        names = set(archive.namelist())
        assert "jsinfer/kernel/verified.json" in names
        assert archive.read("jsinfer/kernel/verified.json") == stamp.VERIFIED_FILE.read_bytes()
        shipped = sorted(name.removeprefix("jsinfer/kernel/_generated/") for name in names if "/_generated/" in name)
    assert shipped == stamp.kernel_files()
