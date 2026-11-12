"""The proof workflow of the Kernel (Requirement 39).

This file is the one entry point for everything that keeps the proofs honest.
At this stage it holds the parts the later commands are built on:

- the toolchain check: is the installed Dafny and Z3 the pinned one
  (``verification/toolchain.toml``, Requirement 39.1);
- the loaders of the traceability matrix (``verification/traceability.csv``,
  Requirement 39.7) and of the Trusted_Assumption register
  (``verification/trusted.toml``, Requirement 39.8). Every command reads those
  files only through these loaders, so a malformed row is rejected in one
  place.

Usage: ``python scripts/verify.py toolchain``.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import os
import platform
import re
import shutil
import subprocess
import sys
import tomllib
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
VERIFICATION = REPO_ROOT / "verification"
TOOLCHAIN_FILE = VERIFICATION / "toolchain.toml"
TRACEABILITY_FILE = VERIFICATION / "traceability.csv"
TRUSTED_FILE = VERIFICATION / "trusted.toml"

# Where `locate_dafny` looks, in this order.
DAFNY_HOME_ENV = "JSINFER_DAFNY_HOME"
LOCAL_DAFNY_HOME = REPO_ROOT / ".toolchain" / "dafny"

# ---------------------------------------------------------------------------
# Toolchain (39.1)
# ---------------------------------------------------------------------------

PLATFORMS = ("arm64-macos", "x64-macos", "x64-linux")
_MACHINES = {"arm64": "arm64", "aarch64": "arm64", "x86_64": "x64", "amd64": "x64"}
_SYSTEMS = {"Darwin": "macos", "Linux": "linux"}

# The names a toolchain mismatch can have.
MISMATCHES = (
    "platform",
    "dafny-missing",
    "dafny-version",
    "dafny-digest",
    "z3-missing",
    "z3-version",
    "z3-digest",
)


class ToolchainFileError(ValueError):
    """``toolchain.toml`` does not pin exactly one Dafny and one Z3."""


@dataclass(frozen=True)
class Toolchain:
    """The pinned proof toolchain, as ``toolchain.toml`` states it."""

    dafny_version: str
    dafny_core_file: str
    dafny_core_sha256: str
    dafny_options: tuple[str, ...]
    dafny_target: str
    resource_limit: int
    archives: dict[str, tuple[str, str]]  # platform -> (archive file name, SHA-256)
    z3_version: str
    z3_file: str
    z3_sha256: dict[str, str]  # platform -> SHA-256 of the solver binary


@dataclass(frozen=True)
class Mismatch:
    """One way an installation differs from the pin: its name, what was expected, what was found."""

    name: str
    expected: str
    found: str

    def __str__(self) -> str:
        return f"{self.name}: expected {self.expected}, found {self.found}"


def _is_sha256(text: object) -> bool:
    return isinstance(text, str) and re.fullmatch(r"[0-9a-f]{64}", text) is not None


def load_toolchain(path: Path = TOOLCHAIN_FILE) -> Toolchain:
    """Read and check ``toolchain.toml``; a missing or malformed pin is a :class:`ToolchainFileError`."""
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        dafny, z3 = data["dafny"], data["z3"]
        archives = {name: (entry["file"], entry["sha256"]) for name, entry in dafny["archives"].items()}
        toolchain = Toolchain(
            dafny_version=dafny["version"],
            dafny_core_file=dafny["core_file"],
            dafny_core_sha256=dafny["core_sha256"],
            dafny_options=tuple(dafny["options"]),
            dafny_target=dafny["target"],
            resource_limit=dafny["resource_limit"],
            archives=archives,
            z3_version=z3["version"],
            z3_file=z3["file"],
            z3_sha256=dict(z3["sha256"]),
        )
    except (OSError, tomllib.TOMLDecodeError, KeyError, TypeError, AttributeError) as error:
        raise ToolchainFileError(f"{path}: {error!r}") from None
    problems = []
    for label, version in (("dafny.version", toolchain.dafny_version), ("z3.version", toolchain.z3_version)):
        if not isinstance(version, str) or re.fullmatch(r"\d+\.\d+\.\d+", version) is None:
            problems.append(f"{label} must be one exact version, got {version!r}")
    if not _is_sha256(toolchain.dafny_core_sha256):
        problems.append("dafny.core_sha256 must be a SHA-256 digest")
    if isinstance(toolchain.resource_limit, bool) or not isinstance(toolchain.resource_limit, int) or toolchain.resource_limit < 1:
        problems.append("dafny.resource_limit must be a positive integer")
    for name in PLATFORMS:
        if name not in toolchain.archives or not _is_sha256(toolchain.archives[name][1]):
            problems.append(f"dafny.archives.{name} needs a file and a SHA-256 digest")
        if not _is_sha256(toolchain.z3_sha256.get(name)):
            problems.append(f"z3.sha256.{name} must be a SHA-256 digest")
    for name in sorted({*toolchain.archives, *toolchain.z3_sha256} - set(PLATFORMS)):
        problems.append(f"unknown platform {name!r}; the platforms are {list(PLATFORMS)}")
    if problems:
        raise ToolchainFileError(f"{path}: " + "; ".join(problems))
    return toolchain


def current_platform(machine: str | None = None, system: str | None = None) -> str | None:
    """The platform key of this machine (for example ``arm64-macos``), or None when it is not a pinned one."""
    arch = _MACHINES.get((machine or platform.machine()).lower())
    kind = _SYSTEMS.get(system or platform.system())
    key = f"{arch}-{kind}"
    return key if key in PLATFORMS else None


def locate_dafny(environ: dict[str, str] | None = None) -> Path | None:
    """The Dafny installation directory: ``$JSINFER_DAFNY_HOME``, then ``.toolchain/dafny``, then the ``dafny`` on PATH."""
    environ = os.environ if environ is None else environ
    configured = environ.get(DAFNY_HOME_ENV)
    if configured:
        return Path(configured)
    if (LOCAL_DAFNY_HOME / "dafny").exists():
        return LOCAL_DAFNY_HOME
    found = shutil.which("dafny", path=environ.get("PATH"))
    return Path(found).resolve().parent if found else None


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def _run(command: Sequence[str]) -> str:
    """The combined output of ``command``, or a description of why it could not run."""
    try:
        done = subprocess.run(list(command), capture_output=True, text=True, timeout=120, check=False)
    except (OSError, subprocess.SubprocessError) as error:
        return f"<{type(error).__name__}: {error}>"
    return (done.stdout + done.stderr).strip()


def _version_in(output: str) -> str | None:
    found = re.search(r"\d+\.\d+\.\d+", output)
    return found.group(0) if found else None


def check_toolchain(
    toolchain: Toolchain,
    home: Path | None,
    *,
    platform_key: str | None = None,
    run: Callable[[Sequence[str]], str] = _run,
) -> list[Mismatch]:
    """Every way the installation at ``home`` differs from ``toolchain``; an empty list means it is the pinned one.

    The digests are checked as well as the versions, because a version string
    is what a binary says about itself. ``run`` executes a command and returns
    its output; tests pass a stub.
    """
    key = platform_key if platform_key is not None else current_platform()
    if key not in PLATFORMS:
        return [Mismatch("platform", f"one of {list(PLATFORMS)}", str(key))]
    if home is None or not (home / "dafny").exists():
        return [Mismatch("dafny-missing", f"a Dafny {toolchain.dafny_version} installation", f"none at {home}")]
    out: list[Mismatch] = []
    version = _version_in(run([str(home / "dafny"), "--version"]))
    if version != toolchain.dafny_version:
        out.append(Mismatch("dafny-version", toolchain.dafny_version, str(version)))
    core = home / toolchain.dafny_core_file
    digest = sha256_of(core) if core.is_file() else "no " + toolchain.dafny_core_file
    if digest != toolchain.dafny_core_sha256:
        out.append(Mismatch("dafny-digest", toolchain.dafny_core_sha256, digest))
    solver = home / toolchain.z3_file
    if not solver.is_file():
        out.append(Mismatch("z3-missing", f"Z3 {toolchain.z3_version} at {toolchain.z3_file}", "no such file"))
        return out
    version = _version_in(run([str(solver), "--version"]))
    if version != toolchain.z3_version:
        out.append(Mismatch("z3-version", toolchain.z3_version, str(version)))
    digest = sha256_of(solver)
    if digest != toolchain.z3_sha256[key]:
        out.append(Mismatch("z3-digest", toolchain.z3_sha256[key], digest))
    return out


# ---------------------------------------------------------------------------
# Traceability matrix (39.7)
# ---------------------------------------------------------------------------

# The Verification_Methods in the glossary's order, strongest first. Measured stands outside that order.
ORDERED_METHODS = ("Proof", "Checked", "Static", "Property", "Example", "Inspection")
METHODS = (*ORDERED_METHODS, "Measured")
EVIDENCE_KINDS = ("lemma", "test", "static", "check", "table")
TRACEABILITY_COLUMNS = ("criterion", "method", "evidence", "primary")


class RegisterError(ValueError):
    """A row of the traceability matrix or an entry of the Trusted_Assumption register is malformed."""


@dataclass(frozen=True)
class TraceRow:
    """One row: a criterion (requirement.criterion), how it is shown to hold, and where the evidence is."""

    criterion: str
    method: str
    kind: str  # one of EVIDENCE_KINDS
    reference: str
    primary: bool
    line: int


def load_traceability(path: Path = TRACEABILITY_FILE) -> list[TraceRow]:
    """The rows of ``traceability.csv``; a malformed row is a :class:`RegisterError` naming its line."""
    rows: list[TraceRow] = []
    with open(path, newline="", encoding="utf-8") as handle:
        reader = csv.reader(handle)
        header = next(reader, None)
        if header is None or tuple(header) != TRACEABILITY_COLUMNS:
            raise RegisterError(f"{path}: the header must be {','.join(TRACEABILITY_COLUMNS)}, got {header}")
        for number, fields in enumerate(reader, start=2):
            if not fields:
                continue
            where = f"{path}:{number}: {','.join(fields)}"
            if len(fields) != len(TRACEABILITY_COLUMNS):
                raise RegisterError(f"{where}: expected {len(TRACEABILITY_COLUMNS)} columns")
            criterion, method, evidence, primary = (field.strip() for field in fields)
            if re.fullmatch(r"[1-9]\d*\.[1-9]\d*", criterion) is None:
                raise RegisterError(f"{where}: {criterion!r} is not a criterion (requirement.criterion)")
            if method not in METHODS:
                raise RegisterError(f"{where}: unknown method {method!r}; the methods are {list(METHODS)}")
            kind, colon, reference = evidence.partition(":")
            if not colon or kind not in EVIDENCE_KINDS or not reference:
                raise RegisterError(f"{where}: evidence {evidence!r} is not <kind>:<reference> with a kind in {list(EVIDENCE_KINDS)}")
            if primary not in ("yes", "no"):
                raise RegisterError(f"{where}: primary must be yes or no, got {primary!r}")
            rows.append(TraceRow(criterion, method, kind, reference, primary == "yes", number))
    for criterion in sorted({row.criterion for row in rows}):
        primaries = [row for row in rows if row.criterion == criterion and row.primary]
        if len(primaries) > 1:
            lines = ", ".join(str(row.line) for row in primaries)
            raise RegisterError(f"{path}: criterion {criterion} has {len(primaries)} primary rows (lines {lines})")
    return rows


# ---------------------------------------------------------------------------
# Trusted_Assumption register (39.8)
# ---------------------------------------------------------------------------

# The assumptions Requirement 39.8 lists; the register must hold at least these.
REQUIRED_ASSUMPTIONS = (
    "dafny-verifier",
    "z3-solver",
    "dafny-python-compiler",
    "cpython",
    "ingestor-parsers",
    "adapter",
    "format-oracle",
)


@dataclass(frozen=True)
class Assumption:
    id: str
    assumes: str
    guarantees: tuple[str, ...]
    justification: str


@dataclass(frozen=True)
class Escape:
    """A Dafny escape (`assume`, an axiom, an unverified or external or bodyless declaration) the register allows."""

    file: str
    name: str
    justification: str


@dataclass(frozen=True)
class TrustedRegister:
    assumptions: tuple[Assumption, ...]
    escapes: tuple[Escape, ...]


def _text(entry: dict, key: str, where: str) -> str:
    value = entry.get(key)
    if not isinstance(value, str) or not value.strip():
        raise RegisterError(f"{where}: needs a non-empty {key}")
    return value


def load_trusted(path: Path = TRUSTED_FILE) -> TrustedRegister:
    """The register of ``trusted.toml``; an entry without a justification, or a missing required assumption, is a :class:`RegisterError`."""
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise RegisterError(f"{path}: {error}") from None
    assumptions: list[Assumption] = []
    for index, entry in enumerate(data.get("assumptions", [])):
        where = f"{path}: assumption {entry.get('id', index)!r}"
        guarantees = entry.get("guarantees")
        if not isinstance(guarantees, list) or not guarantees or not all(isinstance(g, str) and g for g in guarantees):
            raise RegisterError(f"{where}: needs the list of guarantees that depend on it")
        assumptions.append(
            Assumption(_text(entry, "id", where), _text(entry, "assumes", where), tuple(guarantees), _text(entry, "justification", where))
        )
    ids = [a.id for a in assumptions]
    for repeated in sorted({i for i in ids if ids.count(i) > 1}):
        raise RegisterError(f"{path}: assumption {repeated!r} is listed {ids.count(repeated)} times")
    missing = [name for name in REQUIRED_ASSUMPTIONS if name not in ids]
    if missing:
        raise RegisterError(f"{path}: required assumptions are missing: {missing}")
    escapes: list[Escape] = []
    for index, entry in enumerate(data.get("escapes", [])):
        where = f"{path}: escape {entry.get('name', index)!r}"
        escapes.append(Escape(_text(entry, "file", where), _text(entry, "name", where), _text(entry, "justification", where)))
    return TrustedRegister(tuple(assumptions), tuple(escapes))


# ---------------------------------------------------------------------------
# Command line
# ---------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="verify.py", description="The proof workflow of the Kernel (Requirement 39).")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("toolchain", help="check the installed Dafny and Z3 against verification/toolchain.toml")
    args = parser.parse_args(argv)
    if args.command == "toolchain":
        try:
            toolchain = load_toolchain()
        except ToolchainFileError as error:
            print(error, file=sys.stderr)
            return 2
        home = locate_dafny()
        mismatches = check_toolchain(toolchain, home)
        for mismatch in mismatches:
            print(mismatch, file=sys.stderr)
        if not mismatches:
            print(f"Dafny {toolchain.dafny_version} and Z3 {toolchain.z3_version} at {home} match the pin")
        return 1 if mismatches else 0
    return 2


if __name__ == "__main__":
    sys.exit(main())
