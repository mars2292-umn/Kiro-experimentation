"""The toolchain pin and its check (Requirement 39.1)."""

from __future__ import annotations

import dataclasses
import hashlib
from pathlib import Path

import pytest

PLATFORM = "arm64-macos"


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


@pytest.fixture
def installation(tmp_path: Path, verify):
    """A stand-in installation directory and a pin that matches it."""
    pinned = verify.load_toolchain()
    home = tmp_path / "dafny"
    solver = home / pinned.z3_file
    solver.parent.mkdir(parents=True)
    (home / "dafny").write_bytes(b"launcher")
    (home / pinned.dafny_core_file).write_bytes(b"core")
    solver.write_bytes(b"solver")
    toolchain = dataclasses.replace(
        pinned, dafny_core_sha256=_sha(b"core"), z3_sha256={**pinned.z3_sha256, PLATFORM: _sha(b"solver")}
    )

    def run(command):
        return f"Z3 version {toolchain.z3_version} - 64 bit" if "z3" in command[0] else f"{toolchain.dafny_version}+build"

    return toolchain, home, run


def names(mismatches) -> list[str]:
    return [m.name for m in mismatches]


def test_the_pin_names_one_dafny_and_one_z3_with_digests_per_platform(verify) -> None:
    toolchain = verify.load_toolchain()
    assert toolchain.dafny_version == "4.11.0" and toolchain.z3_version == "4.12.1"
    assert set(toolchain.archives) == set(toolchain.z3_sha256) == set(verify.PLATFORMS)
    assert toolchain.dafny_target == "py" and "--unicode-char:true" in toolchain.dafny_options
    assert toolchain.resource_limit > 0


def test_a_matching_installation_passes(verify, installation) -> None:
    toolchain, home, run = installation
    assert verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=run) == []


def test_a_wrong_version_is_reported_by_name(verify, installation) -> None:
    toolchain, home, _ = installation
    found = verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=lambda command: "4.9.1" if "z3" not in command[0] else "Z3 version 4.8.5")
    assert names(found) == ["dafny-version", "z3-version"]
    assert found[0].expected == toolchain.dafny_version and found[0].found == "4.9.1"
    assert "dafny-version: expected 4.11.0, found 4.9.1" == str(found[0])


def test_a_wrong_digest_is_reported_by_name(verify, installation) -> None:
    toolchain, home, run = installation
    (home / toolchain.dafny_core_file).write_bytes(b"another core")
    assert names(verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=run)) == ["dafny-digest"]
    (home / toolchain.dafny_core_file).write_bytes(b"core")
    (home / toolchain.z3_file).write_bytes(b"another solver")
    found = verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=run)
    assert names(found) == ["z3-digest"] and found[0].found == _sha(b"another solver")


def test_a_missing_installation_solver_or_platform_is_reported_by_name(verify, installation, tmp_path: Path) -> None:
    toolchain, home, run = installation
    assert names(verify.check_toolchain(toolchain, None, platform_key=PLATFORM, run=run)) == ["dafny-missing"]
    assert names(verify.check_toolchain(toolchain, tmp_path / "nowhere", platform_key=PLATFORM, run=run)) == ["dafny-missing"]
    assert names(verify.check_toolchain(toolchain, home, platform_key="sparc-solaris", run=run)) == ["platform"]
    (home / toolchain.z3_file).unlink()
    assert names(verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=run)) == ["z3-missing"]
    assert set(names(verify.check_toolchain(toolchain, home, platform_key=PLATFORM, run=run))) <= set(verify.MISMATCHES)


def test_the_platform_key_comes_from_the_machine_and_the_system(verify) -> None:
    assert verify.current_platform("arm64", "Darwin") == "arm64-macos"
    assert verify.current_platform("x86_64", "Linux") == "x64-linux"
    assert verify.current_platform("AMD64", "Darwin") == "x64-macos"
    assert verify.current_platform("arm64", "Windows") is None


def test_the_installation_is_located_by_the_environment_first(verify, tmp_path: Path) -> None:
    assert verify.locate_dafny({verify.DAFNY_HOME_ENV: str(tmp_path), "PATH": ""}) == tmp_path
    launcher = tmp_path / "bin" / "dafny"
    launcher.parent.mkdir()
    launcher.write_text("#!/bin/sh\n")
    launcher.chmod(0o755)
    if not (verify.LOCAL_DAFNY_HOME / "dafny").exists():
        assert verify.locate_dafny({"PATH": str(launcher.parent)}) == launcher.parent.resolve()
        assert verify.locate_dafny({"PATH": ""}) is None


@pytest.mark.parametrize(
    ("old", "new", "message"),
    [
        ('version = "4.11.0"', 'version = ">=4.11"', "dafny.version"),
        ('version = "4.12.1"', 'version = "4"', "z3.version"),
        ("resource_limit = 10000000", "resource_limit = 0", "resource_limit"),
        ("[dafny.archives.x64-linux]", "[dafny.archives.x64-plan9]", "x64-linux"),
        ("core_sha256", "core_digest", "core_sha256"),
    ],
)
def test_a_malformed_pin_is_rejected(verify, tmp_path: Path, old: str, new: str, message: str) -> None:
    text = verify.TOOLCHAIN_FILE.read_text(encoding="utf-8")
    assert old in text
    broken = tmp_path / "toolchain.toml"
    broken.write_text(text.replace(old, new, 1), encoding="utf-8")
    with pytest.raises(verify.ToolchainFileError, match=message):
        verify.load_toolchain(broken)


def test_the_proofs_run_without_dafnys_machine_dependent_time_limit(verify) -> None:
    toolchain = verify.load_toolchain()
    assert "--verification-time-limit:0" in toolchain.dafny_verify_options
    assert "--verification-time-limit:0" not in toolchain.dafny_options  # `dafny translate` does not take it
