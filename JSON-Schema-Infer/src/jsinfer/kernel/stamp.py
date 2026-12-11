"""The verified-build stamp of the Kernel (Requirement 39 criterion 9).

``scripts/verify.py verify`` ends, when every proof passed and the committed
compiled Kernel is what the pinned compiler produces, by writing
``verified.json`` beside this file: the digest of the compiled Kernel, the
Kernel's version, and the Dafny and Z3 versions. ``kernel_stamp()`` compares
that record with the compiled Kernel actually installed.

``kernel_digest`` is the only definition of the Kernel source digest. The
``verify`` command loads this file to compute it, and the Certificate uses it
too, so the values cannot drift.

This module imports only the standard library and does not import the
compiled Kernel, so it works, and reports ``verified = False``, when the
compiled files are damaged.
"""

from __future__ import annotations

import hashlib
import json
import re
from pathlib import Path
from typing import NamedTuple

GENERATED_DIR = Path(__file__).resolve().parent / "_generated"
VERIFIED_FILE = Path(__file__).resolve().parent / "verified.json"

# How the pinned compiler writes the constant `Api.Version`.
_VERSION = re.compile(r'def Version\(instance\):\s*return _dafny\.SeqWithoutIsStrInference\(map\(_dafny\.CodePoint, "([^"\\]*)"\)\)')


class KernelStamp(NamedTuple):
    """What a run records about the Kernel it used."""

    version: str | None  # the Kernel's `Version`, None when it cannot be read
    digest: str | None  # the digest of the installed compiled Kernel, None when it cannot be read
    verified: bool  # the digest equals the one the last successful `verify` recorded


def kernel_files(generated: Path = GENERATED_DIR) -> list[str]:
    """The files of a compiled Kernel, as relative POSIX paths in code-point order.

    Byte-code caches are not part of it: the interpreter writes them when the
    Kernel is first imported.
    """
    paths = [path.relative_to(generated) for path in generated.rglob("*") if path.is_file()]
    return sorted(path.as_posix() for path in paths if "__pycache__" not in path.parts and path.suffix != ".pyc")


def kernel_digest(generated: Path = GENERATED_DIR) -> str:
    """The Kernel source digest: SHA-256 over each file's relative path and then its bytes, in code-point order of the paths.

    Each path and each content is preceded by its length in bytes, so that no
    two different sets of files give the same input to the hash.
    """
    digest = hashlib.sha256()
    for name in kernel_files(generated):
        for part in (name.encode("utf-8"), (generated / name).read_bytes()):
            digest.update(f"{len(part)}:".encode("ascii"))
            digest.update(part)
    return digest.hexdigest()


def kernel_version(generated: Path = GENERATED_DIR) -> str | None:
    """The Kernel's `Version` constant, read from the text of the compiled `Api` module."""
    try:
        found = _VERSION.search((generated / "Api.py").read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError):
        return None
    return found.group(1) if found else None


def verified_record(digest: str, version: str | None, dafny: str, z3: str) -> str:
    """The text of ``verified.json``. It holds no timestamp, so the same Kernel gives the same file."""
    record = {"dafny": dafny, "digest": digest, "kernel_version": version, "z3": z3}
    return json.dumps(record, indent=2, sort_keys=True) + "\n"


def kernel_stamp(generated: Path = GENERATED_DIR, verified_file: Path = VERIFIED_FILE) -> KernelStamp:
    """The stamp of the installed Kernel. It never raises: what cannot be read is reported as not verified."""
    version = kernel_version(generated)
    try:
        if not generated.is_dir():
            return KernelStamp(version, None, False)
        digest = kernel_digest(generated)
    except OSError:
        return KernelStamp(version, None, False)
    try:
        record = json.loads(verified_file.read_text(encoding="utf-8"))
        verified = isinstance(record, dict) and record.get("digest") == digest
    except (OSError, ValueError):
        verified = False
    return KernelStamp(version, digest, verified)
