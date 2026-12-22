"""The proof workflow of the Kernel (Requirement 39).

This file is the one entry point for everything that keeps the proofs honest:

- the toolchain check: is the installed Dafny and Z3 the pinned one
  (``verification/toolchain.toml``, Requirement 39.1);
- the ``verify`` command: the toolchain check, then the escape scan, then
  ``dafny verify`` over the whole Kernel directory under the per-proof
  resource limit, with one report line per module (Requirement 39.1); then
  the Kernel is translated again and compared byte for byte with the
  committed compiled Python (Requirement 39.3), and last the verified-build
  stamp is written (Requirement 39.9);
- the escape scan: every ``assume``, ``{:axiom}``, ``{:verify false}``,
  ``{:extern}`` and bodyless declaration in the Kernel source must be named
  in the register, and every register entry must match one (Requirement 39.2);
- the loaders of the traceability matrix (``verification/traceability.csv``,
  Requirement 39.7) and of the Trusted_Assumption register
  (``verification/trusted.toml``, Requirement 39.8). Every command reads those
  files only through these loaders, so a malformed row is rejected in one
  place;
- the ``trace`` command: every acceptance criterion of ``requirements.md``
  against the matrix, with each evidence reference resolved (Requirement 39.7);
- the ``audit`` command: every entry of the mutation register
  (``verification/mutations.toml``) is applied to a copy of the Kernel, and
  the proof of the lemma it names must fail (Requirement 39.5).

The ``verify`` command runs every proof once under each solver seed of
``toolchain.toml`` (Requirement 39.4).

Usage: ``python scripts/verify.py toolchain | verify [--write] | audit [--only K7] [--jobs N] | trace``. Each command
exits 0 on success, 1 when its check fails, and 2 when an input file cannot be
read.
"""

from __future__ import annotations

import argparse
import ast
import csv
import hashlib
import importlib.util
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from collections.abc import Callable, Mapping, Sequence
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
VERIFICATION = REPO_ROOT / "verification"
TOOLCHAIN_FILE = VERIFICATION / "toolchain.toml"
TRACEABILITY_FILE = VERIFICATION / "traceability.csv"
TRUSTED_FILE = VERIFICATION / "trusted.toml"
MUTATIONS_FILE = VERIFICATION / "mutations.toml"
KERNEL_DIR = REPO_ROOT / "kernel"
REQUIREMENTS_FILE = REPO_ROOT / ".kiro" / "specs" / "json-schema-inference" / "requirements.md"
TESTS_ROOT = REPO_ROOT / "tests"
SOURCE_ROOT = REPO_ROOT / "src" / "jsinfer"
# The compiled Kernel, the record `verify` writes beside it, and the module that defines the digest.
GENERATED_DIR = SOURCE_ROOT / "kernel" / "_generated"
VERIFIED_FILE = SOURCE_ROOT / "kernel" / "verified.json"
STAMP_MODULE = SOURCE_ROOT / "kernel" / "stamp.py"
# The Python package the compiled Kernel is translated as, so that its files import each other unedited.
PYTHON_MODULE = "jsinfer.kernel._generated"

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
    dafny_verify_options: tuple[str, ...]  # for `dafny verify` and `measure-complexity` only
    dafny_target: str
    resource_limit: int
    seeds: tuple[int, ...]  # the solver seeds every proof is checked under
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
            dafny_verify_options=tuple(dafny.get("verify_options", ())),
            dafny_target=dafny["target"],
            resource_limit=dafny["resource_limit"],
            seeds=tuple(dafny["seeds"]),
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
    count = dafny.get("seed_count")
    if any(isinstance(seed, bool) or not isinstance(seed, int) or seed < 0 for seed in toolchain.seeds) or len(set(toolchain.seeds)) != len(toolchain.seeds):
        problems.append("dafny.seeds must be distinct non-negative integers")
    if isinstance(count, bool) or not isinstance(count, int) or count < 1 or count != len(toolchain.seeds):
        problems.append(f"dafny.seed_count must be a positive integer and the number of dafny.seeds, got {count!r} for {len(toolchain.seeds)} seeds")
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
# Reading Dafny source
# ---------------------------------------------------------------------------

DEFAULT_MODULE = "(default module)"
_DFY_NAME = r"[A-Za-z_][\w'?]*"
_DFY_TOKEN = re.compile(
    rf"\b(?:abstract\s+)?module\s+(?P<module>{_DFY_NAME}(?:\.{_DFY_NAME})*)"
    rf"|\b(?P<kind>lemma|function|predicate|method)\b\s*(?:\{{:[^{{}}]*\}}\s*)*(?P<name>{_DFY_NAME})"
    rf"|\b(?:class|trait|datatype|codatatype|newtype)\b\s*(?:\{{:[^{{}}]*\}}\s*)*(?P<type>{_DFY_NAME})"
    r"|(?P<open>\{)|(?P<close>\})"
)


def kernel_files(kernel_dir: Path) -> list[Path]:
    """The ``.dfy`` files under ``kernel_dir``, in code-point order of their relative paths."""
    return sorted(kernel_dir.rglob("*.dfy"), key=lambda path: path.relative_to(kernel_dir).as_posix())


def dafny_code(text: str) -> str:
    """``text`` with every comment and the content of every string and character literal blanked.

    Line breaks and the length of each line are kept, so a position in the
    result is the same position in the source.
    """
    out = list(text)
    size = len(text)

    def blank(start: int, stop: int) -> None:
        for index in range(start, min(stop, size)):
            if out[index] != "\n":
                out[index] = " "

    i = 0
    while i < size:
        two = text[i : i + 2]
        char = text[i]
        if two == "//":
            end = text.find("\n", i)
            end = size if end < 0 else end
            blank(i, end)
            i = end
        elif two == "/*":
            depth, j = 1, i + 2  # block comments nest
            while j < size and depth:
                if text[j : j + 2] == "/*":
                    depth, j = depth + 1, j + 2
                elif text[j : j + 2] == "*/":
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif two == '@"':
            j = i + 2  # a verbatim string: "" stands for one quote
            while j < size and (text[j] != '"' or text[j + 1 : j + 2] == '"'):
                j += 2 if text[j] == '"' else 1
            blank(i + 2, j)
            i = j + 1
        elif char == '"':
            j = i + 1
            while j < size and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            blank(i + 1, j)
            i = j + 1
        elif char == "'" and (i == 0 or re.match(r"[\w'?]", text[i - 1]) is None):
            # A character literal; a quote that follows a name character is part of an identifier.
            literal = re.compile(r"'(?:\\u\{[0-9A-Fa-f]+\}|\\.|[^\\'\n])'").match(text, i)
            if literal:
                blank(i + 1, literal.end() - 1)
                i = literal.end()
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def kernel_declarations(kernel_dir: Path) -> dict[str, str]:
    """The declarations of the Dafny source under ``kernel_dir``: qualified name -> kind.

    The kinds are ``module``, ``lemma``, ``function``, ``predicate`` and
    ``method``. A name is qualified as Dafny displays it: by the modules
    around it, and by its class, trait or datatype when it is a member
    (``Module.Name``, ``Module.Type.Member``); a declaration outside every
    module has its bare name.
    """
    found: dict[str, str] = {}
    for path in kernel_files(kernel_dir):
        scopes: list[str | None] = []  # one entry per open brace: the module or type it opens, or None
        opening: str | None = None  # a module or type whose brace has not come yet
        for token in _DFY_TOKEN.finditer(dafny_code(path.read_text(encoding="utf-8", errors="replace"))):
            modules = [name for name in scopes if name is not None]
            if token.group("module"):
                opening = token.group("module")
                found.setdefault(".".join([*modules, opening]), "module")
            elif token.group("type"):
                opening = token.group("type")  # its members, if it has any, are in the next braces
            elif token.group("kind"):
                opening = None  # the type declared before this one had no member
                found.setdefault(".".join([*modules, token.group("name")]), token.group("kind"))
            elif token.group("open"):
                scopes.append(opening)
                opening = None
            elif scopes:
                scopes.pop()
    return found


# ---------------------------------------------------------------------------
# Proofs (39.1)
# ---------------------------------------------------------------------------

# How one proof ended. Dafny's log says only Passed or Failed; its messages tell the three failures apart.
PASSED, FAILED, TIMED_OUT, OVER_LIMIT = "passed", "failed", "timed-out", "over-limit"
_OUT_OF_RESOURCE = re.compile(r"Verification out of resource \((?P<name>[^()\s]+)\)")
_TIMED_OUT = re.compile(r"Verification of '(?P<name>[^']+)' timed out")
_LOG_COLUMNS = ("TestResult.DisplayName", "TestResult.Outcome", "TestResult.ResourceCount")


@dataclass(frozen=True)
class Proof:
    """One proof Dafny attempted: the declaration it belongs to, how it ended, and the solver resource it used."""

    name: str  # as Dafny displays it, for example "Check.CheckCorrect (correctness)"
    declaration: str  # the lemma, function or method: "Check.CheckCorrect"
    outcome: str  # PASSED, FAILED, TIMED_OUT or OVER_LIMIT
    resource: int


@dataclass(frozen=True)
class ProofRun:
    """The result of ``dafny verify`` over a Kernel directory."""

    proofs: tuple[Proof, ...]
    status: int  # Dafny's exit status
    output: str  # what Dafny printed
    resource_limit: int

    @property
    def failures(self) -> tuple[Proof, ...]:
        """The proofs that did not pass, one per declaration and outcome, by name."""
        distinct = {(proof.declaration, proof.outcome): proof for proof in self.proofs if proof.outcome != PASSED}
        return tuple(distinct[key] for key in sorted(distinct))

    @property
    def ok(self) -> bool:
        return self.status == 0 and not self.failures


def _dafny(command: Sequence[str], cwd: Path) -> tuple[int, str]:
    """Run Dafny; no overall time limit, because Dafny bounds each proof itself."""
    try:
        done = subprocess.run(list(command), cwd=cwd, capture_output=True, text=True, check=False)
    except OSError as error:
        return 127, f"<{type(error).__name__}: {error}>"
    # The "Results File" line names the temporary log, which is gone when the caller reads this.
    lines = [line for line in (done.stdout + done.stderr).splitlines() if not line.startswith("Results File:")]
    return done.returncode, "\n".join(lines).strip()


def parse_proof_log(log: str, output: str) -> tuple[Proof, ...]:
    """The proofs of a ``--log-format csv`` log, classified with the messages of ``output``."""
    over = {match.group("name") for match in _OUT_OF_RESOURCE.finditer(output)}
    timed_out = {match.group("name") for match in _TIMED_OUT.finditer(output)}
    proofs: list[Proof] = []
    reader = csv.DictReader(log.splitlines())
    if reader.fieldnames is None:
        return ()
    missing = [column for column in _LOG_COLUMNS if column not in reader.fieldnames]
    if missing:
        raise ValueError(f"the Dafny proof log lacks the columns {missing}")
    for row in reader:
        name = row["TestResult.DisplayName"]
        # A proof Dafny cut into parts is named with the part after the kind:
        # "M.L (correctness) (assertion batch 3)".
        declaration = re.sub(r"(\s*\([^()]*\))+$", "", name)
        if row["TestResult.Outcome"] == "Passed":
            outcome = PASSED
        elif declaration in over:
            outcome = OVER_LIMIT
        elif declaration in timed_out:
            outcome = TIMED_OUT
        else:
            outcome = FAILED
        proofs.append(Proof(name, declaration, outcome, int(row["TestResult.ResourceCount"])))
    # A declaration Dafny reported but did not log is still a failure.
    logged = {(proof.declaration, proof.outcome) for proof in proofs}
    for outcome, names in ((OVER_LIMIT, over), (TIMED_OUT, timed_out)):
        for declaration in sorted(names):
            if (declaration, outcome) not in logged:
                proofs.append(Proof(declaration, declaration, outcome, 0))
    return tuple(proofs)


def run_proofs(
    toolchain: Toolchain,
    home: Path,
    kernel_dir: Path,
    *,
    resource_limit: int | None = None,
    seed: int | None = None,
    files: Sequence[str] | None = None,
    execute: Callable[[Sequence[str], Path], tuple[int, str]] = _dafny,
) -> ProofRun:
    """Run the Dafny verifier over every ``.dfy`` file under ``kernel_dir`` with the pinned options.

    ``resource_limit`` replaces the limit of ``toolchain.toml`` (tests pass a
    tiny one). A directory without Dafny files is an empty, successful run.
    Without ``seed`` the command is ``dafny verify``. With one it is ``dafny
    measure-complexity --random-seed``: the same verifier, run once, with
    what goes to the solver and the solver itself randomized from the seed.
    ``dafny verify`` takes no seed.

    With ``files`` only those are verified, and the other Dafny files of the
    directory are given as libraries: read, and not verified. Dafny warns of
    each library file, so warnings are allowed in that case.
    """
    limit = toolchain.resource_limit if resource_limit is None else resource_limit
    every = [path.relative_to(kernel_dir).as_posix() for path in kernel_files(kernel_dir)]
    if not every:
        return ProofRun((), 0, "", limit)
    libraries = [] if files is None else [name for name in every if name not in files]
    files = every if files is None else [name for name in every if name in files]
    with tempfile.TemporaryDirectory(prefix="jsinfer-verify-") as scratch:
        log = Path(scratch) / "proofs.csv"
        command = [
            str(home / "dafny"),
            *(("verify",) if seed is None else ("measure-complexity", "--random-seed", str(seed))),
            *toolchain.dafny_options,
            *toolchain.dafny_verify_options,
            "--resource-limit",
            str(limit),
            "--log-format",
            f"csv;LogFileName={log}",
            *(part for name in libraries for part in ("--library", name)),
            *(("--allow-warnings",) if libraries else ()),
            *files,
        ]
        status, output = execute(command, kernel_dir)
        proofs = parse_proof_log(log.read_text(encoding="utf-8"), output) if log.is_file() else ()
    return ProofRun(proofs, status, output, limit)


NOT_RUN = "not-run"  # of a declaration a seed's run did not log: Dafny stopped before it


@dataclass(frozen=True)
class Unstable:
    """A declaration whose proof passes under some seeds and not under others."""

    declaration: str
    passing: tuple[int, ...]
    failing: tuple[tuple[int, str], ...]  # each seed with how the proof ended under it


@dataclass(frozen=True)
class SeededRuns:
    """The runs of the verifier under each seed (39.4), in the order of the seeds."""

    runs: tuple[tuple[int, ProofRun], ...]

    def outcomes(self) -> dict[str, dict[int, str]]:
        """For each declaration and seed: PASSED when every proof of it passed, else how the first that did not ended."""
        found: dict[str, dict[int, str]] = {}
        for seed, run in self.runs:
            for proof in sorted(run.proofs, key=lambda proof: (proof.outcome == PASSED, proof.name)):
                found.setdefault(proof.declaration, {}).setdefault(seed, proof.outcome)
        seeds = [seed for seed, _ in self.runs]
        return {declaration: {seed: found[declaration].get(seed, NOT_RUN) for seed in seeds} for declaration in sorted(found)}

    @property
    def unstable(self) -> tuple[Unstable, ...]:
        found = []
        for declaration, by_seed in self.outcomes().items():
            passing = tuple(seed for seed, outcome in by_seed.items() if outcome == PASSED)
            if passing and len(passing) < len(by_seed):
                found.append(Unstable(declaration, passing, tuple((seed, outcome) for seed, outcome in by_seed.items() if outcome != PASSED)))
        return tuple(found)

    @property
    def failed(self) -> tuple[tuple[str, str], ...]:
        """The declarations whose proof passes under no seed, each with how it ended under the first."""
        return tuple(
            (declaration, next(iter(by_seed.values())))
            for declaration, by_seed in self.outcomes().items() if PASSED not in by_seed.values()
        )  # fmt: skip

    @property
    def ok(self) -> bool:
        """Whether every proof passed under every seed."""
        return all(run.ok for _, run in self.runs)


def run_seeds(toolchain: Toolchain, home: Path, kernel_dir: Path, *, resource_limit: int | None = None, seeds: Sequence[int] | None = None) -> SeededRuns:
    """Run every proof once under each seed of ``toolchain.toml`` (or of ``seeds``), all within the resource limit."""
    chosen = toolchain.seeds if seeds is None else tuple(seeds)
    return SeededRuns(tuple((seed, run_proofs(toolchain, home, kernel_dir, resource_limit=resource_limit, seed=seed)) for seed in chosen))


def seeds_report(seeded: SeededRuns) -> list[str]:
    """One line per declaration that did not pass under every seed: failed under all of them, or unstable."""
    limit = seeded.runs[0][1].resource_limit if seeded.runs else 0
    reasons = {
        FAILED: "the proof fails", TIMED_OUT: "the proof timed out", OVER_LIMIT: f"the proof is over the resource limit of {limit}",
        NOT_RUN: "the proof was not run",
    }  # fmt: skip
    seeds = [seed for seed, _ in seeded.runs]
    lines = [f"{declaration}: failed: {reasons[outcome]} under every seed {seeds}" for declaration, outcome in seeded.failed]
    for one in seeded.unstable:
        failing = ", ".join(f"{seed} ({reasons[outcome]})" for seed, outcome in one.failing)
        lines.append(f"{one.declaration}: unstable: the proof passes under the seeds {list(one.passing)} and not under {failing}")
    for seed, run in seeded.runs:
        if run.status != 0 and not run.failures:
            lines.append(f"seed {seed}: Dafny exited with status {run.status} without naming a proof that failed; see its output")
    return lines


def module_of(declaration: str, modules: Sequence[str]) -> str:
    """The longest module in ``modules`` that ``declaration`` lies in, or the default module."""
    parts = declaration.split(".")
    for length in range(len(parts) - 1, 0, -1):
        if ".".join(parts[:length]) in modules:
            return ".".join(parts[:length])
    return DEFAULT_MODULE


def module_report(run: ProofRun, modules: Sequence[str]) -> list[str]:
    """One line per module: the proofs checked and the largest resource use, with the proof that used it."""
    by_module: dict[str, list[Proof]] = {}
    for proof in run.proofs:
        by_module.setdefault(module_of(proof.declaration, modules), []).append(proof)
    lines = []
    for module in sorted(by_module):
        proofs = by_module[module]
        passed = sum(1 for proof in proofs if proof.outcome == PASSED)
        largest = max(proofs, key=lambda proof: (proof.resource, proof.name))
        share = 100 * largest.resource / run.resource_limit
        lines.append(
            f"{module}: {passed} of {len(proofs)} proofs pass; largest resource use {largest.resource} "
            f"({share:.1f}% of the limit {run.resource_limit}) by {largest.name}"
        )
    return lines


def failure_report(run: ProofRun) -> list[str]:
    """One line per declaration whose proof failed, timed out, or went over the resource limit."""
    reasons = {
        FAILED: "the proof fails",
        TIMED_OUT: "the proof timed out",
        OVER_LIMIT: f"the proof is over the resource limit of {run.resource_limit}",
    }
    lines = [f"{proof.declaration}: {reasons[proof.outcome]}" for proof in run.failures]
    if run.status != 0 and not lines:
        lines.append(f"dafny verify exited with status {run.status} without naming a proof that failed; see its output")
    return lines


# ---------------------------------------------------------------------------
# The compiled Kernel (39.3) and the verified-build stamp (39.9)
# ---------------------------------------------------------------------------


def load_stamp(path: Path = STAMP_MODULE):  # noqa: ANN201 - a module
    """``src/jsinfer/kernel/stamp.py`` as a module, loaded by path: the one definition of the Kernel source digest.

    Loading it by path keeps this script usable when jsinfer is not installed
    and never imports the compiled Kernel.
    """
    key = "jsinfer_kernel_stamp_for_verify"
    if key not in sys.modules:
        spec = importlib.util.spec_from_file_location(key, path)
        if spec is None or spec.loader is None:
            raise ImportError(f"{path}: cannot be loaded")
        module = importlib.util.module_from_spec(spec)
        sys.modules[key] = module
        try:
            spec.loader.exec_module(module)
        except BaseException:
            del sys.modules[key]
            raise
    return sys.modules[key]


def translate(
    toolchain: Toolchain,
    home: Path,
    kernel_dir: Path,
    scratch: Path,
    *,
    execute: Callable[[Sequence[str], Path], tuple[int, str]] = _dafny,
) -> tuple[int, str, Path]:
    """Translate the Kernel under ``kernel_dir`` with the pinned compiler into a directory under ``scratch``.

    Returns Dafny's exit status, what it printed, and the directory it wrote.
    The proofs are not run again (``--no-verify``): ``verify`` translates only
    after they passed. The output name is fixed, because Dafny names the
    translation record after it.
    """
    files = [path.relative_to(kernel_dir).as_posix() for path in kernel_files(kernel_dir)]
    command = [
        str(home / "dafny"),
        "translate",
        toolchain.dafny_target,
        *toolchain.dafny_options,
        "--no-verify",
        "--python-module-name",
        PYTHON_MODULE,
        "-o",
        str(scratch / "kernel"),
        *files,
    ]
    status, output = execute(command, kernel_dir)
    return status, output, scratch / f"kernel-{toolchain.dafny_target}"


def compare_generated(fresh: Path, committed: Path) -> list[str]:
    """How the committed compiled Kernel differs from a fresh translation: one line per file, none when identical.

    The files compared are the ones the digest covers, so byte-code caches are
    ignored on both sides.
    """
    stamp = load_stamp()
    wanted = stamp.kernel_files(fresh)
    held = stamp.kernel_files(committed) if committed.is_dir() else []
    problems = [f"{name}: missing from {committed}" for name in wanted if name not in held]
    problems += [f"{name}: in {committed}, but the compiler does not produce it" for name in held if name not in wanted]
    problems += [
        f"{name}: differs from the compiler's output"
        for name in wanted
        if name in held and (fresh / name).read_bytes() != (committed / name).read_bytes()
    ]
    return sorted(problems)


def replace_generated(fresh: Path, committed: Path) -> None:
    """Make ``committed`` hold exactly the files of ``fresh`` (the ``--write`` flag)."""
    if committed.exists():
        shutil.rmtree(committed)
    committed.mkdir(parents=True)
    for name in load_stamp().kernel_files(fresh):
        (committed / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(fresh / name, committed / name)


def check_generated(toolchain: Toolchain, home: Path, kernel_dir: Path, generated_dir: Path, *, write: bool) -> int:
    """Translate the Kernel and compare the result with ``generated_dir``; the exit status of that step."""
    with tempfile.TemporaryDirectory(prefix="jsinfer-translate-") as scratch:
        status, output, fresh = translate(toolchain, home, kernel_dir, Path(scratch))
        if status != 0 or not fresh.is_dir():
            if output:
                print(output, file=sys.stderr)
            print(f"compiled Kernel: dafny translate exited with status {status}; nothing was compared", file=sys.stderr)
            return 1
        problems = compare_generated(fresh, generated_dir)
        count = len(load_stamp().kernel_files(fresh))
        if problems and write:
            replace_generated(fresh, generated_dir)
            print(f"compiled Kernel: {generated_dir} replaced with the compiler's output ({count} files; {len(problems)} differed)")
            return 0
    if problems:
        print(f"compiled Kernel: {generated_dir} is not what the pinned compiler produces from {kernel_dir}", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        print("  run `scripts/verify.py verify --write` to replace it", file=sys.stderr)
        return 1
    print(f"compiled Kernel: the {count} files of {generated_dir} are byte-identical to the compiler's output")
    return 0


def write_stamp(toolchain: Toolchain, generated_dir: Path, verified_file: Path) -> None:
    """Record the digest of the verified compiled Kernel, its version, and the toolchain. No timestamp."""
    stamp = load_stamp()
    digest = stamp.kernel_digest(generated_dir)
    version = stamp.kernel_version(generated_dir)
    record = stamp.verified_record(digest, version, toolchain.dafny_version, toolchain.z3_version)
    if not verified_file.is_file() or verified_file.read_text(encoding="utf-8") != record:
        verified_file.write_text(record, encoding="utf-8")
    print(f"stamp: {verified_file.name} records Kernel {version}, digest {digest}")


def command_verify(
    kernel_dir: Path = KERNEL_DIR,
    *,
    resource_limit: int | None = None,
    toolchain_file: Path = TOOLCHAIN_FILE,
    home: Path | None = None,
    check: Callable[[Toolchain, Path | None], list[Mismatch]] = check_toolchain,
    trusted_file: Path | None = None,
    generated_dir: Path | None = None,
    verified_file: Path | None = None,
    write: bool = False,
    seeds: Sequence[int] | None = None,
) -> int:
    """The ``verify`` command: the toolchain check, the escape scan, every proof under ``kernel_dir``, the compiled Kernel, the stamp.

    Every proof is run once under each solver seed of ``toolchain.toml``
    (``seeds`` replaces them). A proof that passes under every seed passes.
    One that passes under none is reported as failed, and one that passes
    under some and not others as unstable, with the seeds on each side; the
    command fails for either.

    ``home`` is the Dafny installation (located when None) and
    ``trusted_file`` the Trusted_Assumption register (``trusted.toml`` when
    None). ``generated_dir`` is the committed compiled Kernel: after the
    proofs pass, the Kernel is translated again and compared with it byte for
    byte, and ``write`` replaces it with the fresh output instead of failing.
    Only when every earlier step passed is the verified-build stamp written
    to ``verified_file`` (``verified.json`` beside ``generated_dir`` when
    None). With ``generated_dir`` None both steps are left out, which is how
    a Kernel directory without compiled Python (a test fixture) is verified.

    Returns the exit status: 0 when everything passed; 1 on a toolchain
    mismatch, a register that is malformed or lacks a required assumption, an
    escape the register does not name, a register entry that matches no
    escape, a proof that did not pass under every seed, or compiled Python that differs from
    the compiler's output; 2 when an input cannot be read.
    """
    trusted_file = TRUSTED_FILE if trusted_file is None else trusted_file
    try:
        toolchain = load_toolchain(toolchain_file)
    except ToolchainFileError as error:
        print(error, file=sys.stderr)
        return 2
    if not kernel_dir.is_dir():
        print(f"{kernel_dir}: no such Kernel directory", file=sys.stderr)
        return 2
    home = locate_dafny() if home is None else home
    mismatches = check(toolchain, home)
    if mismatches:
        print("the installed toolchain is not the pinned one; no proof was run", file=sys.stderr)
        for mismatch in mismatches:
            print(mismatch, file=sys.stderr)
        return 1
    assert home is not None
    print(f"toolchain: Dafny {toolchain.dafny_version} and Z3 {toolchain.z3_version} at {home} match the pin")
    files = kernel_files(kernel_dir)
    # The escape scan comes before any proof: a proof that rests on an unregistered escape shows nothing.
    if not trusted_file.is_file():
        print(f"{trusted_file}: no such Trusted_Assumption register", file=sys.stderr)
        return 2
    try:
        register = load_trusted(trusted_file)
    except RegisterError as error:  # a malformed entry, or a required assumption that is missing
        print("the Trusted_Assumption register is not acceptable; no proof was run", file=sys.stderr)
        print(error, file=sys.stderr)
        return 1
    escapes = scan_escapes(kernel_dir)
    problems = check_escapes(escapes, register, kernel_dir)
    if problems:
        print("the Kernel source and the escapes of the Trusted_Assumption register differ; no proof was run", file=sys.stderr)
        for problem in problems:
            print(problem, file=sys.stderr)
        return 1
    if escapes:
        print(f"escapes: {len(escapes)} in {len(files)} Dafny files, each named in {trusted_file.name}")
        for escape in escapes:
            print(f"  {escape}")
    else:
        print(f"escapes: none in {len(files)} Dafny files")
    if not files:
        print(f"proofs: no Dafny file under {kernel_dir}; nothing to verify")
        return 0
    seeded = run_seeds(toolchain, home, kernel_dir, resource_limit=resource_limit, seeds=seeds)
    modules = sorted(name for name, kind in kernel_declarations(kernel_dir).items() if kind == "module")
    for seed, run in seeded.runs:
        print(f"seed {seed}: {sum(1 for proof in run.proofs if proof.outcome == PASSED)} of {len(run.proofs)} proofs pass")
        for line in module_report(run, modules):
            print(f"  {line}")
    if not seeded.ok:
        for seed, run in seeded.runs:
            if not run.ok and run.output:
                print(f"seed {seed}:\n{run.output}", file=sys.stderr)
        for line in seeds_report(seeded):
            print(line, file=sys.stderr)
        return 1
    (_, run), *_ = seeded.runs
    print(
        f"proofs: all {len(run.proofs)} pass under each of the seeds {[seed for seed, _ in seeded.runs]} "
        f"within the resource limit {run.resource_limit} ({len(files)} Dafny files)"
    )
    if generated_dir is None:
        return 0
    status = check_generated(toolchain, home, kernel_dir, generated_dir, write=write)
    if status != 0:
        return status
    write_stamp(toolchain, generated_dir, generated_dir.parent / "verified.json" if verified_file is None else verified_file)
    return 0


# ---------------------------------------------------------------------------
# Mutation register and its audit (39.5)
# ---------------------------------------------------------------------------

MUTATION_KINDS = ("code", "statement")
CAUGHT, NOT_CAUGHT, WRONG_LEMMA, STALE, REFUSED = "caught", "not caught", "wrong lemma", "stale", "refused"
_DFY_MODULE = re.compile(rf"^\s*(?:abstract\s+)?module\s+(?:\{{[^{{}}]*\}}\s*)*({_DFY_NAME})", re.MULTILINE)
_DFY_IMPORT = re.compile(rf"^\s*import\s+(?:opened\s+)?(?:{_DFY_NAME}\s*=\s*)?({_DFY_NAME})", re.MULTILINE)


class MutationFileError(ValueError):
    """``mutations.toml`` is malformed."""


@dataclass(frozen=True)
class Mutation:
    """One entry of the mutation register: a change of the Kernel source under which a theorem is false."""

    theorem: str  # "K1" to "K11"
    kind: str  # "code": an executable function is changed; "statement": a hypothesis of the theorem is weakened
    file: str  # under the Kernel directory
    search: str  # occurs exactly once in the file
    replace: str
    lemma: str  # the declaration whose proof must fail, as Dafny names it: "Check.PassesDecides"


@dataclass(frozen=True)
class MutationRegister:
    theorems: dict[str, str]  # each theorem with a declaration the Kernel holds exactly when it holds the theorem
    mutations: tuple[Mutation, ...]


def load_mutations(path: Path = MUTATIONS_FILE) -> MutationRegister:
    """Read and check ``mutations.toml``; a malformed file is a :class:`MutationFileError`."""
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise MutationFileError(f"{path}: {error!r}") from None
    theorems, entries, problems = data.get("theorems"), data.get("mutation", []), []
    if not isinstance(theorems, dict) or not theorems or not all(isinstance(name, str) and name for name in theorems.values()):
        raise MutationFileError(f"{path}: the table [theorems] must name a declaration for each theorem")
    if not isinstance(entries, list) or not all(isinstance(entry, dict) for entry in entries):
        raise MutationFileError(f"{path}: the entries are tables [[mutation]]")
    found = []
    for number, entry in enumerate(entries, start=1):
        where = f"mutation {number}"
        for key in ("theorem", "kind", "file", "search", "replace", "lemma"):
            if not isinstance(entry.get(key), str) or (key != "replace" and not entry[key]):
                problems.append(f"{where}: `{key}` must be a non-empty string" if key != "replace" else f"{where}: `replace` must be a string")
        unknown = sorted(set(entry) - {"theorem", "kind", "file", "search", "replace", "lemma"})
        if unknown:
            problems.append(f"{where}: unknown keys {unknown}")
        if problems and problems[-1].startswith(where):
            continue
        if entry["theorem"] not in theorems:
            problems.append(f"{where}: {entry['theorem']!r} is not a theorem of [theorems]")
        if entry["kind"] not in MUTATION_KINDS:
            problems.append(f"{where}: the kind is one of {list(MUTATION_KINDS)}, not {entry['kind']!r}")
        if entry["search"] == entry["replace"]:
            problems.append(f"{where}: the replacement is the search string")
        if Path(entry["file"]).is_absolute() or ".." in Path(entry["file"]).parts:
            problems.append(f"{where}: the file is a path under the Kernel directory, not {entry['file']!r}")
        found.append(Mutation(*(entry[key] for key in ("theorem", "kind", "file", "search", "replace", "lemma"))))
    if problems:
        raise MutationFileError(f"{path}: " + "; ".join(problems))
    return MutationRegister(dict(theorems), tuple(found))


def missing_kinds(register: MutationRegister, declarations: Mapping[str, str]) -> list[str]:
    """One line per theorem the Kernel holds that lacks a code entry or a statement entry."""
    lines = []
    for theorem, declaration in register.theorems.items():
        if declaration not in declarations:
            continue  # the Kernel does not hold the theorem yet
        held = {mutation.kind for mutation in register.mutations if mutation.theorem == theorem}
        lines += [f"{theorem} ({declaration}): no {kind} mutation" for kind in MUTATION_KINDS if kind not in held]
    return lines


def affected_files(kernel_dir: Path, file: str) -> list[str]:
    """The file and every Dafny file that holds a module importing one of its modules, directly or through others."""
    modules: dict[str, set[str]] = {}
    imports: dict[str, set[str]] = {}
    for path in kernel_files(kernel_dir):
        code = dafny_code(path.read_text(encoding="utf-8"))
        name = path.relative_to(kernel_dir).as_posix()
        modules[name], imports[name] = set(_DFY_MODULE.findall(code)), set(_DFY_IMPORT.findall(code))
    chosen = {file}
    while True:
        held = set().union(*(modules.get(name, set()) for name in chosen))
        more = {name for name in imports if imports[name] & held} - chosen
        if not more:
            return sorted(chosen)
        chosen |= more


def mutate(kernel_dir: Path, target: Path, mutation: Mutation) -> str | None:
    """Copy the Kernel sources to ``target`` with the mutation applied. Returns why the entry is stale, if it is."""
    source = kernel_dir / mutation.file
    if not source.is_file():
        return f"there is no file {mutation.file}"
    text = source.read_text(encoding="utf-8")
    count = text.count(mutation.search)
    if count != 1:
        return f"the search string occurs {count} times in {mutation.file}, not once"
    for path in kernel_files(kernel_dir):
        copy = target / path.relative_to(kernel_dir)
        copy.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, copy)
    (target / mutation.file).write_text(text.replace(mutation.search, mutation.replace), encoding="utf-8")
    return None


def audit_entry(
    toolchain: Toolchain, home: Path, kernel_dir: Path, mutation: Mutation, *, prove: Callable[..., ProofRun] | None = None
) -> tuple[str, str]:  # fmt: skip
    """Apply one mutation to a copy of the Kernel and verify its module and those that import it.

    Returns the outcome and a detail: ``caught`` when the proof of the named
    lemma fails; ``wrong lemma`` when proofs fail and its is not among them;
    ``not caught`` when every proof passes; ``stale`` when the search string
    does not occur exactly once; ``refused`` when Dafny stops before any
    proof (the mutated source does not resolve), which shows nothing.
    """
    prove = run_proofs if prove is None else prove
    with tempfile.TemporaryDirectory(prefix="jsinfer-audit-") as scratch:
        target = Path(scratch) / "kernel"
        stale = mutate(kernel_dir, target, mutation)
        if stale is not None:
            return STALE, stale
        run = prove(toolchain, home, target, files=affected_files(target, mutation.file))
    failed = sorted({proof.declaration for proof in run.proofs if proof.outcome == FAILED})
    other = sorted({proof.declaration for proof in run.proofs if proof.outcome not in (PASSED, FAILED)})
    if mutation.lemma in failed:
        return CAUGHT, ""
    if failed or other:
        over = f"; over the limit or timed out: {', '.join(other)}" if other else ""
        return WRONG_LEMMA, f"the proofs that fail are of {', '.join(failed) if failed else 'no declaration'}{over}"
    if run.status != 0:
        lines = [line for line in run.output.splitlines() if "Error" in line]
        return REFUSED, f"Dafny exited with status {run.status} before any proof failed" + (f": {lines[0].strip()}" if lines else "")
    return NOT_CAUGHT, f"all {len(run.proofs)} proofs pass"


def command_audit(
    kernel_dir: Path = KERNEL_DIR,
    *,
    mutations_file: Path = MUTATIONS_FILE,
    toolchain_file: Path = TOOLCHAIN_FILE,
    home: Path | None = None,
    check: Callable[[Toolchain, Path | None], list[Mismatch]] = check_toolchain,
    prove: Callable[..., ProofRun] | None = None,
    only: Sequence[str] = (),
    jobs: int = 1,
) -> int:
    """The ``audit`` command: every mutation of the register must make the proof of its lemma fail.

    Each entry is tried on a copy of ``kernel_dir`` in a temporary directory;
    neither the Kernel sources nor the compiled Kernel are changed. One line
    is printed per entry, then a summary. ``only`` restricts the run to the
    theorems named (the check for missing kinds is still made over all), and
    ``jobs`` entries are tried at a time.

    Returns 0 when every mutation is caught by its lemma and every theorem
    the Kernel holds has an entry of each kind; 1 when a mutation is not
    caught, is caught by another lemma, is stale or is refused, when a kind
    is missing, or on a toolchain mismatch; 2 when an input cannot be read.
    """
    try:
        toolchain = load_toolchain(toolchain_file)
        register = load_mutations(mutations_file)
    except (ToolchainFileError, MutationFileError) as error:
        print(error, file=sys.stderr)
        return 2
    if not kernel_dir.is_dir():
        print(f"{kernel_dir}: no such Kernel directory", file=sys.stderr)
        return 2
    home = locate_dafny() if home is None else home
    mismatches = check(toolchain, home)
    if mismatches:
        print("the installed toolchain is not the pinned one; no mutation was tried", file=sys.stderr)
        for mismatch in mismatches:
            print(mismatch, file=sys.stderr)
        return 1
    assert home is not None
    missing = missing_kinds(register, kernel_declarations(kernel_dir))
    chosen = [mutation for mutation in register.mutations if not only or mutation.theorem in only]
    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        outcomes = list(pool.map(lambda mutation: audit_entry(toolchain, home, kernel_dir, mutation, prove=prove), chosen))
    for mutation, (outcome, detail) in zip(chosen, outcomes, strict=True):
        print(f"{mutation.theorem} {mutation.kind}: {mutation.lemma}: {outcome}" + (f" ({detail})" if detail else ""))
    for line in missing:
        print(line, file=sys.stderr)
    caught = sum(1 for outcome, _ in outcomes if outcome == CAUGHT)
    print(f"audit: {caught} of {len(chosen)} mutations are caught by the lemma named; {len(missing)} missing kinds")
    return 0 if caught == len(chosen) and not missing else 1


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
# Escape scan (39.2)
# ---------------------------------------------------------------------------

# The kinds of Dafny escape the scan reports: an `assume` statement, an
# `{:axiom}`, `{:verify false}` or `{:extern}` attribute, and a function,
# predicate, lemma, method or constructor without a body.
ASSUME, AXIOM, VERIFY_FALSE, EXTERN, BODYLESS = "assume", "axiom", "verify-false", "extern", "bodyless"
ESCAPE_KINDS = (ASSUME, AXIOM, VERIFY_FALSE, EXTERN, BODYLESS)
TOP_LEVEL = "(top level)"  # the name of an escape outside every declaration and module

_ESCAPE_WORDING = {
    ASSUME: "an assume statement",
    AXIOM: "an {:axiom} attribute",
    VERIFY_FALSE: "a {:verify false} attribute",
    EXTERN: "an {:extern} attribute",
    BODYLESS: "a declaration without a body",
}
_ATTRIBUTE_LIST = r"(?:\{\s*:[^{}]*\}\s*)*"
_ESC_TOKEN = re.compile(
    r"(?P<attribute>\{\s*:)|(?P<open>\{)|(?P<close>\})|(?P<lpar>[(\[])|(?P<rpar>[)\]])"
    rf"|(?P<at>@[A-Za-z_]\w*)|(?P<word>{_DFY_NAME}|\d\w*)"
    r"|(?P<symbol>\|\||:\||<==>|==>|<==|::|:=|[^\s\w])"
)
# What follows a declaration keyword: its attributes, then its name (a constructor may have none).
_ESC_HEAD = re.compile(rf"\s*(?:method(?![\w'?])\s*)?(?P<attributes>{_ATTRIBUTE_LIST})(?P<name>{_DFY_NAME}(?:\.{_DFY_NAME})*)?")
_ESC_ATTRIBUTE = re.compile(r"\{\s*:\s*(?P<name>[A-Za-z_]\w*)(?P<arguments>[^{}]*)(?P<end>\}?)")
_ESC_AT_ARGUMENTS = re.compile(r"\s*\((?P<arguments>[^()]*)\)")
# From the end of an @-attribute to the name of the declaration it is on.
_ESC_AT_TARGET = re.compile(
    r"(?:\s*\([^()]*\))?(?:\s*(?:@[A-Za-z_]\w*(?:\s*\([^()]*\))?|[a-z]+(?![\w'?])))*?"
    r"\s*(?:module|class|trait|datatype|codatatype|newtype|type|const|function|predicate|lemma|method|copredicate|colemma)(?![\w'?])"
    rf"\s*(?:method(?![\w'?])\s*)?{_ATTRIBUTE_LIST}(?P<name>{_DFY_NAME}(?:\.{_DFY_NAME})*)"
)
_BODY_KEYWORDS = ("function", "predicate", "lemma", "method", "constructor", "copredicate", "colemma")
_SCOPE_KEYWORDS = ("module", "class", "trait", "datatype", "codatatype", "newtype", "type")
_OTHER_DECLARATION_KEYWORDS = ("const", "import", "export", "include", "iterator", "abstract")
_CLAUSE_KEYWORDS = ("requires", "ensures", "decreases", "reads", "modifies", "invariant")
# After one of these a `{` does not open the body: an expression is still expected (so it opens a set
# display), the display's own keyword stands before it (`multiset{1}`), or it opens the block of a
# statement inside an expression (`assert P by { }`, `calc { }`).
_OPERAND_EXPECTED = frozenset(
    (*_CLAUSE_KEYWORDS, "in", "then", "else", "if", "match", "assert", "assume", "expect", "by", "calc", "multiset", "iset")
    + ("||", ":|", "<==>", "==>", "<==", "::", ":=", *"=<+-/%!,:;&")
)
# The same for a `{` after the head of a type, where it would otherwise open the members.
_TYPE_OPERAND_EXPECTED = _OPERAND_EXPECTED | frozenset(("(", "[", "|", "*", "witness"))


@dataclass(frozen=True)
class FoundEscape:
    """One escape in the Kernel source: its file (relative to the Kernel directory), the declaration it is in, its kind, its line."""

    file: str
    name: str
    kind: str  # one of ESCAPE_KINDS
    line: int

    def __str__(self) -> str:
        return f"{self.file}:{self.line}: {_ESCAPE_WORDING[self.kind]} ({self.kind}) in {self.name}"


@dataclass
class _Signature:
    """A function, predicate, lemma, method or constructor whose body has not come yet."""

    name: str
    position: int
    depth: int  # the number of braces open where it is declared
    parens: int = 0
    in_clause: bool = False
    bars: int = 0  # the single `|` of the current clause, to tell the closing bar of |s| from an opening one
    matches: int = 0  # `match` expressions of the current clause whose braces have not come


def _attribute_kind(name: str, arguments: str | None) -> str | None:
    """The escape an attribute is, if it is one. ``arguments`` is None when they could not be read."""
    name = name.lower()
    if name in (AXIOM, EXTERN):
        return name
    if name == "verify" and (arguments is None or arguments.strip() not in ("", "true")):
        return VERIFY_FALSE  # anything but a plain `true` is taken as switching verification off
    return None


def _operand_expected(previous: str | None, before: str | None, signature: _Signature) -> bool:
    """Does a `{` after the token ``previous`` continue an expression, rather than open the body?"""
    if previous == "*":  # `decreases *` and `reads *` are complete; elsewhere `*` multiplies
        return before not in _CLAUSE_KEYWORDS
    if previous == ">":  # closes the type arguments of a result type, or compares inside a clause
        return signature.in_clause
    if previous == "|":
        return signature.bars % 2 == 1
    return previous in _OPERAND_EXPECTED


def scan_source(text: str, file: str) -> list[FoundEscape]:
    """The escapes of one Dafny source text, in source order. ``file`` is the name they are reported under.

    Comments and literals are blanked first (:func:`dafny_code`), so nothing
    inside them is reported. An escape is named after the declaration it is
    on or in, qualified as :func:`kernel_declarations` qualifies names; one
    on a module, type or constant has that name, and one outside everything
    has :data:`TOP_LEVEL`.

    This is a scan, not a parser. A `{` after a declaration's signature is
    taken as its body unless the token before it shows that an expression
    continues (``reads {this}``, ``ensures s == {1}``) or a ``match`` of the
    same clause still waits for its braces. Where that guess can be wrong it
    is wrong towards reporting a declaration as bodyless. A bodyless member
    of a trait or of an abstract module is reported like any other.
    """
    code = dafny_code(text)
    line_starts = [0, *(match.end() for match in re.finditer(r"\n", code))]
    found: list[FoundEscape] = []
    stack: list[tuple[str, str | None]] = []  # one per open brace: ("scope", name), ("body", name) or ("expression", None)
    signature: _Signature | None = None
    opening: str | None = None  # a module or type whose brace has not come yet
    type_keyword: str | None = None  # the keyword that declared it
    constrained = False  # that type is a `type` or `newtype` and its `|` has come, so a `>` compares
    closed_body: str | None = None  # the declaration whose body has just closed; `by method` may follow
    by_method = 0  # how much of `by method` has been read after that body
    previous: str | None = None
    before: str | None = None

    def qualified(name: str) -> str:
        return ".".join([*(scope for kind, scope in stack if kind == "scope" and scope is not None), name])

    def owner() -> str:
        """The declaration an escape at the current position belongs to."""
        if signature is not None:
            return signature.name
        for kind, name in reversed(stack):
            if kind == "body" and name is not None:
                return name
        scopes = [scope for kind, scope in stack if kind == "scope" and scope is not None]
        return ".".join(scopes) if scopes else TOP_LEVEL

    def report(name: str, kind: str, position: int) -> None:
        line = next(n for n in range(len(line_starts), 0, -1) if line_starts[n - 1] <= position)
        escape = FoundEscape(file, name, kind, line)
        if escape not in found:
            found.append(escape)

    def report_attribute(name: str, position: int) -> None:
        attribute = _ESC_ATTRIBUTE.match(code, position)
        if attribute is not None:
            kind = _attribute_kind(attribute.group("name"), attribute.group("arguments") if attribute.group("end") else None)
            if kind is not None:
                report(name, kind, position)

    def flush() -> None:
        nonlocal signature
        if signature is not None:
            report(signature.name, BODYLESS, signature.position)
            signature = None

    def at_declaration_level() -> bool:
        if signature is not None:
            return signature.parens == 0 and len(stack) == signature.depth
        return not stack or stack[-1][0] == "scope"

    position = 0
    while (token := _ESC_TOKEN.search(code, position)) is not None:
        position = token.end()
        text_of = token.group(0)
        kind = token.lastgroup
        if closed_body is not None:  # a body has just closed: `by method { ... }` is a second body of the same declaration
            if (by_method, text_of) in ((0, "by"), (1, "method")):
                by_method += 1
                continue
            if by_method == 2 and kind == "open":
                stack.append(("body", closed_body))
                closed_body, by_method, previous, before = None, 0, None, None
                continue
            closed_body, by_method = None, 0
        if kind == "word" and at_declaration_level():
            word = text_of
            if word in (*_BODY_KEYWORDS, *_SCOPE_KEYWORDS, *_OTHER_DECLARATION_KEYWORDS):
                flush()
                opening = None
                if word in (*_BODY_KEYWORDS, *_SCOPE_KEYWORDS, "const"):
                    head = _ESC_HEAD.match(code, position)
                    assert head is not None  # every part of the pattern is optional
                    name = qualified(head.group("name") or word)
                    for attribute in re.finditer(r"\{\s*:", head.group("attributes")):
                        report_attribute(name, head.start("attributes") + attribute.start())
                    position = head.end()
                    if word in _BODY_KEYWORDS:
                        signature = _Signature(name, token.start(), len(stack))
                    elif word in _SCOPE_KEYWORDS:
                        opening, constrained, type_keyword = head.group("name"), False, word
                previous, before = None, None
                continue
        if kind == "word":
            if text_of == "assume":
                report(owner(), ASSUME, token.start())
            elif signature is not None and at_declaration_level():
                if text_of in _CLAUSE_KEYWORDS:
                    signature.in_clause, signature.bars, signature.matches = True, 0, 0
                elif text_of == "match":
                    signature.matches += 1
        elif kind == "at":
            arguments = _ESC_AT_ARGUMENTS.match(code, position)
            unread = arguments is None and code[position:].lstrip().startswith("(")  # nested parentheses
            at_kind = _attribute_kind(text_of[1:], None if unread else arguments.group("arguments") if arguments else "")
            target = _ESC_AT_TARGET.match(code, position) if at_declaration_level() else None
            if target is not None:
                flush()  # an @-attribute stands before the declaration it is on, so the one before has ended
            if at_kind is not None:
                report(qualified(target.group("name")) if target is not None else owner(), at_kind, token.start())
        elif kind == "attribute":
            report_attribute(owner(), token.start())
            stack.append(("expression", None))
        elif kind == "open":
            if signature is not None and at_declaration_level():
                if _operand_expected(previous, before, signature):
                    stack.append(("expression", None))
                elif signature.matches:
                    signature.matches -= 1
                    stack.append(("expression", None))
                else:
                    stack.append(("body", signature.name))
                    signature = None
            elif signature is None and opening is not None and at_declaration_level():
                if previous in _TYPE_OPERAND_EXPECTED or (previous == ">" and constrained):
                    stack.append(("expression", None))  # a display in a default value, a constraint or a witness
                else:
                    stack.append(("scope", opening))
                    opening = None
            else:
                stack.append(("expression", None))
        elif kind == "close":
            if signature is not None and len(stack) == signature.depth:
                flush()  # the module or type around it closes
            if stack:
                closed = stack.pop()
                if closed[0] == "body":
                    closed_body, by_method = closed[1], 0
                if closed[0] != "expression":
                    opening = None  # a type declared in the scope that closes had no member
            else:
                opening = None
        elif signature is not None:
            if kind == "lpar":
                signature.parens += 1
            elif kind == "rpar":
                signature.parens = max(0, signature.parens - 1)
            elif text_of == "|" and at_declaration_level():
                signature.bars += 1
        elif text_of == "|" and opening is not None and type_keyword in ("type", "newtype"):
            constrained = True
        before, previous = previous, text_of
    flush()
    return sorted(found, key=lambda escape: (escape.line, ESCAPE_KINDS.index(escape.kind), escape.name))


def scan_escapes(kernel_dir: Path) -> list[FoundEscape]:
    """Every escape in the Dafny files under ``kernel_dir``, by file (in code-point order of the relative paths) and line."""
    found: list[FoundEscape] = []
    for path in kernel_files(kernel_dir):
        file = path.relative_to(kernel_dir).as_posix()
        found.extend(scan_source(path.read_text(encoding="utf-8", errors="replace"), file))
    return found


def _register_file(file: str, kernel_dir: Path) -> str:
    """A register entry's file as the scan names files: relative to the Kernel directory, whose own name may lead it."""
    file = file.replace("\\", "/").removeprefix("./")
    return file.removeprefix(kernel_dir.name + "/")


def check_escapes(found: Sequence[FoundEscape], register: TrustedRegister, kernel_dir: Path = KERNEL_DIR) -> list[str]:
    """Compare the escapes found with the register's ``escapes``, by file and declaration name (Requirement 39.2).

    Returns one line per escape the register does not name, then one per
    register entry that matches nothing in the source; an empty list means
    the two agree.
    """
    registered = {(_register_file(entry.file, kernel_dir), entry.name) for entry in register.escapes}
    present = {(escape.file, escape.name) for escape in found}
    problems = [f"{escape}: not listed in the Trusted_Assumption register" for escape in found if (escape.file, escape.name) not in registered]
    for entry in register.escapes:
        if (_register_file(entry.file, kernel_dir), entry.name) not in present:
            problems.append(f"register entry {entry.file} {entry.name}: no escape in the source matches it; remove the stale entry")
    return problems


# ---------------------------------------------------------------------------
# The trace command (39.7)
# ---------------------------------------------------------------------------

_REQUIREMENT_HEADING = re.compile(r"### Requirement (\d+):")
_CRITERION_START = re.compile(r"(\d+)\. ")
_CRITERION_ID = re.compile(r"[1-9]\d*\.[1-9]\d*")
_THEOREM = re.compile(r"\bK(1[01]|[1-9])\b")
TABLE_2 = "**Table 2"
THEOREM_REQUIREMENT = 37  # theorem Kn is criterion 37.n


class RequirementsError(ValueError):
    """``requirements.md`` does not have the shape the trace command reads."""


@dataclass(frozen=True)
class Criterion:
    """One acceptance criterion: ``requirement.number``, and whether it is phrased "FOR ALL"."""

    id: str
    requirement: int
    number: int
    for_all: bool


@dataclass(frozen=True)
class TableRow:
    """One row of Table 2: its criteria, the methods of its Method cell in order, and the theorems (n of Kn) its Evidence cell names."""

    criteria: tuple[str, ...]
    methods: tuple[str, ...]
    theorems: tuple[int, ...]
    line: int


@dataclass(frozen=True)
class Requirements:
    criteria: tuple[Criterion, ...]
    table: tuple[TableRow, ...]

    def criterion(self, criterion_id: str) -> Criterion | None:
        return next((c for c in self.criteria if c.id == criterion_id), None)

    def row_of(self, criterion_id: str) -> TableRow | None:
        return next((row for row in self.table if criterion_id in row.criteria), None)


def _is_for_all(text: str) -> bool:
    """Is the criterion phrased "FOR ALL"? A quoted "FOR ALL" (criterion 39.7 talks about the phrase) does not count."""
    return re.search(r"\bFOR ALL\b", re.sub(r'"[^"]*"', "", text)) is not None


def _table_row(line: str, number: int, where: str) -> TableRow:
    cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
    if len(cells) != 4:
        raise RequirementsError(f"{where}:{number}: a Table 2 row has the cells Criteria, Property, Method, Evidence")
    criteria = tuple(part.strip() for part in cells[0].split(","))
    for criterion in criteria:
        if _CRITERION_ID.fullmatch(criterion) is None:
            raise RequirementsError(f"{where}:{number}: {criterion!r} in the Criteria cell is not a criterion")
    methods = []
    for part in cells[2].split(";"):
        words = part.split()
        if not words or words[0] not in METHODS:
            raise RequirementsError(f"{where}:{number}: the Method cell part {part.strip()!r} does not start with a method of {list(METHODS)}")
        methods.append(words[0])
    theorems = tuple(dict.fromkeys(int(n) for n in _THEOREM.findall(cells[3])))
    return TableRow(criteria, tuple(methods), theorems, number)


def parse_requirements(path: Path = REQUIREMENTS_FILE) -> Requirements:
    """The acceptance criteria and the Table 2 rows of ``requirements.md``.

    A criterion is a numbered line under the "Acceptance Criteria" heading of a
    "Requirement N" section. The criteria of a requirement must be numbered
    1, 2, 3, ... without a gap, and every criterion Table 2 names must exist;
    otherwise the file is rejected with a :class:`RequirementsError`.
    """
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except (OSError, UnicodeDecodeError) as error:
        raise RequirementsError(f"{path}: {error}") from None
    texts: dict[tuple[int, int], list[str]] = {}
    table: list[TableRow] = []
    requirement: int | None = None
    in_criteria = False
    current: tuple[int, int] | None = None
    in_table = False
    for number, line in enumerate(lines, start=1):
        if in_table:
            if line.lstrip().startswith("|"):
                cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
                is_heading = cells[0] == "Criteria" or all(re.fullmatch(r":?-+:?", cell) for cell in cells)
                if not is_heading:
                    table.append(_table_row(line, number, str(path)))
                continue
            if not line.strip() and not table:
                continue
            in_table = False
        if line.startswith(TABLE_2):
            in_table, requirement, in_criteria, current = True, None, False, None
            continue
        if line.startswith("#"):
            heading = _REQUIREMENT_HEADING.match(line)
            if heading:
                requirement = int(heading.group(1))
                if any(key[0] == requirement for key in texts):
                    raise RequirementsError(f"{path}:{number}: Requirement {requirement} appears twice")
                in_criteria = False
            elif line.startswith("#### "):
                in_criteria = requirement is not None and line.strip() == "#### Acceptance Criteria"
            else:
                requirement, in_criteria = None, False
            current = None
            continue
        if not in_criteria or requirement is None:
            continue
        start = _CRITERION_START.match(line)
        if start:
            current = (requirement, int(start.group(1)))
            expected = sum(1 for key in texts if key[0] == requirement) + 1
            if current[1] != expected:
                raise RequirementsError(f"{path}:{number}: Requirement {requirement} numbers a criterion {current[1]} where {expected} is next")
            texts[current] = [line[start.end() :]]
        elif not line.strip():
            current = None
        elif current is not None:
            texts[current].append(line)
    criteria = tuple(
        Criterion(f"{key[0]}.{key[1]}", key[0], key[1], _is_for_all(" ".join(texts[key]))) for key in sorted(texts)
    )
    known = {criterion.id for criterion in criteria}
    seen: dict[str, int] = {}
    for row in table:
        for criterion_id in row.criteria:
            if criterion_id not in known:
                raise RequirementsError(f"{path}:{row.line}: Table 2 names criterion {criterion_id}, which does not exist")
            if criterion_id in seen:
                raise RequirementsError(f"{path}:{row.line}: Table 2 names criterion {criterion_id} twice (also line {seen[criterion_id]})")
            seen[criterion_id] = row.line
    return Requirements(criteria, tuple(table))


def _python_functions(path: Path) -> set[str]:
    """The functions of a Python file by dotted name: ``function`` and ``Class.method``."""
    try:
        tree = ast.parse(path.read_text(encoding="utf-8"))
    except (OSError, SyntaxError, ValueError):
        return set()
    names: set[str] = set()

    def visit(body: list[ast.stmt], prefix: str) -> None:
        for node in body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                names.add(prefix + node.name)
            elif isinstance(node, ast.ClassDef):
                visit(node.body, f"{prefix}{node.name}.")

    visit(tree.body, "")
    return names


def _python_strings(path: Path) -> set[str]:
    """Every string literal of a Python file."""
    try:
        tree = ast.parse(path.read_text(encoding="utf-8"))
    except (OSError, SyntaxError, ValueError):
        return set()
    return {node.value for node in ast.walk(tree) if isinstance(node, ast.Constant) and isinstance(node.value, str)}


def _inside(path: Path, root: Path) -> bool:
    return path.resolve().is_relative_to(root.resolve())


class EvidenceResolver:
    """Decides whether the evidence a matrix row names exists.

    - ``lemma:Module.Name``: a lemma of that module in the Kernel directory. A
      function, predicate or method of that name also resolves, because
      Requirement 37 lets a theorem hold as a postcondition.
    - ``test:<pytest node id>``: a test function in a file under the tests
      root; the id starts with the path relative to the directory that holds
      the tests root (``tests/unit/test_x.py::test_y``).
    - ``static:<test name>``: a test function of that name in any test file
      under the tests root.
    - ``check:<module>:<function>``: a function of a module under the source
      root. The module is dotted and relative to the source root; the name of
      the source root itself may lead it (``jsinfer.pipeline.x`` or
      ``pipeline.x``).
    - ``table:<title>``: a string literal of ``bench/reporting.py`` under the
      source root.
    """

    TABLE_MODULE = Path("bench") / "reporting.py"

    def __init__(self, kernel_dir: Path = KERNEL_DIR, tests_root: Path = TESTS_ROOT, source_root: Path = SOURCE_ROOT) -> None:
        self.kernel_dir = kernel_dir
        self.tests_root = tests_root
        self.source_root = source_root
        self._declarations: dict[str, str] | None = None
        self._test_names: set[str] | None = None

    def problem(self, row: TraceRow) -> str | None:
        """None when the evidence of ``row`` exists; otherwise why it does not resolve."""
        return {"lemma": self._lemma, "test": self._test, "static": self._static, "check": self._check, "table": self._table}[row.kind](
            row.reference
        )

    def _lemma(self, reference: str) -> str | None:
        if self._declarations is None:
            self._declarations = kernel_declarations(self.kernel_dir) if self.kernel_dir.is_dir() else {}
        kind = self._declarations.get(reference)
        if "." not in reference:
            return "a lemma is named Module.Name"
        if kind is None or kind == "module":
            return f"no lemma {reference} in {self.kernel_dir}"
        return None

    def _test(self, reference: str) -> str | None:
        file, _, rest = reference.partition("::")
        name = re.sub(r"\[.*\]$", "", rest).replace("::", ".")
        path = self.tests_root.parent / file
        if not name:
            return "a test is named <file>::<function>"
        if not _inside(path, self.tests_root) or not path.is_file():
            return f"no test file {file} under {self.tests_root}"
        *classes, function = name.split(".")
        if not function.startswith("test") or not all(part.startswith("Test") for part in classes):
            return f"{rest} is not a name pytest collects (test*, in classes Test*)"
        if name not in _python_functions(path):
            return f"no test {rest} in {file}"
        return None

    def _static(self, reference: str) -> str | None:
        if self._test_names is None:
            self._test_names = set()
            if self.tests_root.is_dir():
                files = sorted(path for pattern in ("test_*.py", "*_test.py") for path in self.tests_root.rglob(pattern))
                for path in files:
                    names = (name.rpartition(".")[2] for name in _python_functions(path))
                    self._test_names.update(name for name in names if name.startswith("test"))
        if reference not in self._test_names:
            return f"no test named {reference} under {self.tests_root}"
        return None

    def _check(self, reference: str) -> str | None:
        module, colon, function = reference.partition(":")
        parts = module.split(".")
        if not colon or not function or not all(part.isidentifier() for part in parts):
            return "a run-time check is named <module>:<function>"
        if parts[0] == self.source_root.name:
            parts = parts[1:]  # the source root itself is its __init__.py
        base = self.source_root.joinpath(*parts)
        for path in (base.with_suffix(".py"), base / "__init__.py"):
            if path.is_file():
                if function in _python_functions(path):
                    return None
                return f"no function {function} in {path}"
        return f"no module {module} under {self.source_root}"

    def _table(self, reference: str) -> str | None:
        path = self.source_root / self.TABLE_MODULE
        if not path.is_file():
            return f"no {self.TABLE_MODULE.as_posix()} under {self.source_root}"
        if reference not in _python_strings(path):
            return f"no table titled {reference!r} in {path}"
        return None


@dataclass(frozen=True)
class TraceReport:
    """What the trace command found. ``failures`` fail every run; the two pending lists fail only a strict run."""

    failures: tuple[str, ...]
    pending_criteria: tuple[str, ...]  # criteria without a primary row
    pending_secondary: tuple[str, ...]  # one line per method a Table 2 row names after its first and the matrix lacks
    pending_by_requirement: tuple[tuple[int, int, int], ...]  # (requirement, pending criteria, criteria)
    criteria: int
    rows: int
    strict: bool

    @property
    def ok(self) -> bool:
        return not self.failures and not (self.strict and (self.pending_criteria or self.pending_secondary))


def _weaker(method: str, than: str) -> bool:
    """Does ``method`` fall short of ``than``, the first method of a Table 2 row?"""
    if than == "Measured" or method == "Measured":
        return method != than  # Measured stands outside the order and never stands in for another method
    return ORDERED_METHODS.index(method) > ORDERED_METHODS.index(than)


def trace(requirements: Requirements, rows: Sequence[TraceRow], resolver: EvidenceResolver, *, strict: bool = False) -> TraceReport:
    """Check the matrix ``rows`` against ``requirements`` (Requirement 39.7).

    The rows come from :func:`load_traceability`, which has already rejected a
    criterion with two primary rows.
    """
    failures: list[str] = []
    known = {criterion.id: criterion for criterion in requirements.criteria}
    by_criterion: dict[str, list[TraceRow]] = {}
    resolved: set[int] = set()  # the lines of the rows whose evidence exists
    for row in rows:
        label = f"line {row.line}: {row.criterion} {row.method} {row.kind}:{row.reference}"
        if row.criterion not in known:
            failures.append(f"{label}: there is no criterion {row.criterion}")
            continue
        by_criterion.setdefault(row.criterion, []).append(row)
        problem = resolver.problem(row)
        if problem is None:
            resolved.add(row.line)
        else:
            failures.append(f"{label}: the evidence does not resolve: {problem}")

    def theorem_is_proven(theorem: int) -> bool:
        own = by_criterion.get(f"{THEOREM_REQUIREMENT}.{theorem}", [])
        return any(row.kind == "lemma" and row.line in resolved for row in own)

    pending_criteria: list[str] = []
    pending_secondary: list[str] = []
    for criterion in requirements.criteria:
        own = by_criterion.get(criterion.id, [])
        primary = next((row for row in own if row.primary), None)
        table_row = requirements.row_of(criterion.id)
        if primary is None:
            pending_criteria.append(criterion.id)
        else:
            if criterion.for_all and primary.method in ("Example", "Inspection"):
                failures.append(f'line {primary.line}: {criterion.id} is phrased "FOR ALL" and has the primary method {primary.method}')
            if table_row is not None and _weaker(primary.method, table_row.methods[0]):
                failures.append(
                    f"line {primary.line}: {criterion.id} has the primary method {primary.method}, "
                    f"weaker than {table_row.methods[0]}, the first method Table 2 names for it"
                )
        if table_row is None:
            continue
        for method in table_row.methods[1:]:
            if any(row.method == method for row in own):
                continue
            proven = [f"K{n}" for n in table_row.theorems if theorem_is_proven(n)]
            if method == "Proof" and proven:
                failures.append(
                    f"{criterion.id}: Table 2 names Proof as further evidence and {', '.join(proven)} has a lemma row, "
                    f"so a secondary Proof row is required"
                )
            else:
                pending_secondary.append(f"{criterion.id} {method}")
    by_requirement = []
    for requirement in sorted({criterion.requirement for criterion in requirements.criteria}):
        ids = [criterion.id for criterion in requirements.criteria if criterion.requirement == requirement]
        by_requirement.append((requirement, sum(1 for i in ids if i in pending_criteria), len(ids)))
    return TraceReport(
        tuple(failures), tuple(pending_criteria), tuple(pending_secondary), tuple(by_requirement), len(requirements.criteria), len(rows), strict
    )


def command_trace(
    requirements_file: Path = REQUIREMENTS_FILE,
    matrix_file: Path = TRACEABILITY_FILE,
    *,
    kernel_dir: Path = KERNEL_DIR,
    tests_root: Path = TESTS_ROOT,
    source_root: Path = SOURCE_ROOT,
    strict: bool = False,
) -> int:
    """The ``trace`` command. Returns 0 when the matrix passes, 1 when it fails, 2 when the requirements cannot be read."""
    try:
        requirements = parse_requirements(requirements_file)
    except RequirementsError as error:
        print(error, file=sys.stderr)
        return 2
    try:
        rows = load_traceability(matrix_file)
    except OSError as error:
        print(f"{matrix_file}: {error}", file=sys.stderr)
        return 2
    except RegisterError as error:  # a malformed row, or a criterion with two primary rows
        print(error, file=sys.stderr)
        return 1
    report = trace(requirements, rows, EvidenceResolver(kernel_dir, tests_root, source_root), strict=strict)
    pending = len(report.pending_criteria)
    print(
        f"trace: {report.criteria} criteria in {len(report.pending_by_requirement)} requirements, "
        f"{len(requirements.table)} Table 2 rows, {report.rows} matrix rows"
    )
    if pending:
        print(f"pending: {pending} of {report.criteria} criteria have no primary row")
        for requirement, count, total in report.pending_by_requirement:
            if count:
                print(f"  Requirement {requirement}: {count} of {total} pending")
    if report.pending_secondary:
        print(f"pending: {len(report.pending_secondary)} secondary rows Table 2 names are not in the matrix yet")
        print("  " + "; ".join(report.pending_secondary))
    for failure in report.failures:
        print(failure, file=sys.stderr)
    if strict and (report.pending_criteria or report.pending_secondary):
        print("strict: a criterion without a primary row and a pending secondary row are failures", file=sys.stderr)
    if report.ok:
        print("trace: passed" if not (pending or report.pending_secondary) else "trace: passed, with the pending rows above")
        return 0
    print(f"trace: failed ({len(report.failures)} failures)", file=sys.stderr)
    return 1


# ---------------------------------------------------------------------------
# Command line
# ---------------------------------------------------------------------------


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="verify.py", description="The proof workflow of the Kernel (Requirement 39).")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("toolchain", help="check the installed Dafny and Z3 against verification/toolchain.toml")
    verify = commands.add_parser("verify", help="check the toolchain, then prove every lemma of the Kernel")
    verify.add_argument("--kernel", type=Path, default=KERNEL_DIR, help="the Kernel directory (default: kernel/)")
    verify.add_argument("--resource-limit", type=int, default=None, help="per-proof resource limit (default: the one in toolchain.toml)")
    verify.add_argument("--trusted", type=Path, default=TRUSTED_FILE, help="the Trusted_Assumption register (default: verification/trusted.toml)")
    verify.add_argument(
        "--generated",
        type=Path,
        default=None,
        help="the committed compiled Kernel to compare with a fresh translation "
        "(default: src/jsinfer/kernel/_generated for kernel/, none for another Kernel directory)",
    )
    verify.add_argument("--write", action="store_true", help="replace the compiled Kernel with the fresh translation instead of failing")
    audit = commands.add_parser("audit", help="try every mutation of verification/mutations.toml: each must make its lemma fail")
    audit.add_argument("--kernel", type=Path, default=KERNEL_DIR, help="the Kernel directory (default: kernel/); it is copied, never changed")
    audit.add_argument("--mutations", type=Path, default=MUTATIONS_FILE, help="the mutation register (default: verification/mutations.toml)")
    audit.add_argument("--only", action="append", default=[], metavar="THEOREM", help="try the entries of this theorem only (may be repeated)")
    audit.add_argument("--jobs", type=int, default=1, help="how many entries to try at a time (default: 1)")
    tracer = commands.add_parser("trace", help="check the traceability matrix against the requirements")
    tracer.add_argument("--requirements", type=Path, default=REQUIREMENTS_FILE, help="the requirements document")
    tracer.add_argument("--matrix", type=Path, default=TRACEABILITY_FILE, help="the traceability matrix")
    tracer.add_argument("--kernel", type=Path, default=KERNEL_DIR, help="where lemma evidence is looked up")
    tracer.add_argument("--tests", type=Path, default=TESTS_ROOT, help="where test and static evidence is looked up")
    tracer.add_argument("--source", type=Path, default=SOURCE_ROOT, help="where run-time checks and benchmark tables are looked up")
    tracer.add_argument("--strict", action="store_true", help="a criterion without a row and a pending secondary row are failures")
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
    if args.command == "verify":
        if args.resource_limit is not None and args.resource_limit < 1:
            parser.error("--resource-limit must be a positive integer")
        generated = args.generated
        if generated is None and args.kernel.resolve() == KERNEL_DIR.resolve():
            generated = GENERATED_DIR
        if args.write and generated is None:
            parser.error("--write needs --generated for a Kernel directory other than kernel/")
        return command_verify(
            args.kernel, resource_limit=args.resource_limit, trusted_file=args.trusted, generated_dir=generated, write=args.write
        )
    if args.command == "audit":
        if args.jobs < 1:
            parser.error("--jobs must be a positive integer")
        return command_audit(args.kernel, mutations_file=args.mutations, only=args.only, jobs=args.jobs)
    if args.command == "trace":
        return command_trace(
            args.requirements, args.matrix, kernel_dir=args.kernel, tests_root=args.tests, source_root=args.source, strict=args.strict
        )
    return 2


if __name__ == "__main__":
    sys.exit(main())
