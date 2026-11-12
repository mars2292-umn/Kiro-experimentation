"""Seeded random streams, canonical ordering, and the canonical JSON encoder.

Everything that could make two runs differ goes through this module
(Requirement 27):

Random streams
    ``rng(seed, purpose, *keys)`` is the only source of random numbers. A
    stream is named by its use (a Technique and, where it applies, a Path),
    never by the order in which streams are requested, so the worker count
    and the order of execution cannot change what a use draws.

Ordering
    ``code_point_sorted``, ``sorted_members``, and ``sorted_items`` return
    strings, set members, and dict items in Unicode code-point order, so no
    caller iterates a hashed collection directly. Python's builtin hash is
    not used; the digests here are BLAKE2b and SHA-256, which do not depend
    on ``PYTHONHASHSEED``.

Canonical JSON
    ``canonical_dumps`` is the one encoder for every JSON file the tool
    writes. ``canonical_bytes`` is the compact single-line form used for
    digests and stored documents, and ``digest`` is its SHA-256. Both keep
    the key order of the value they are given: the order of a schema's
    keywords is the Schema_Emitter's, and a caller that wants a digest
    independent of key order builds its dicts with ``sorted_items``. The
    value must be a JSON value whose objects have string keys: the stdlib
    encoder turns any other key into a string without complaint, so
    ``{1: x}`` and ``{"1": x}`` would get the same bytes.
"""

from __future__ import annotations

import hashlib
import json
from collections.abc import Collection, Iterable, Mapping
from typing import Any, TypeVar

import numpy as np

DEFAULT_SEED = 0
"""The seed of a run that names none: a constant, not the clock or entropy (27.2)."""

Key = str | int
"""What names a stream: a string, an integer, or a Path rendered to a string."""

V = TypeVar("V")


def key_bytes(key: Key) -> bytes:
    """The canonical bytes of a stream key: UTF-8 for a string, decimal text for an integer."""
    # bool is an int to isinstance; True would otherwise pass as the key 1.
    if isinstance(key, bool):
        raise TypeError("a stream key is a str or an int, not a bool")
    if isinstance(key, str):
        return key.encode("utf-8")
    if isinstance(key, int):
        return str(key).encode("ascii")
    raise TypeError(
        f"a stream key is a str or an int, not {type(key).__name__}; render a Path to its string first"
    )


def key_hash(key: Key) -> int:
    """The 32-bit BLAKE2b digest of a key's canonical bytes, as an unsigned integer."""
    return int.from_bytes(hashlib.blake2b(key_bytes(key), digest_size=4).digest(), "big")


def rng(seed: int, purpose: str, *keys: Key) -> np.random.Generator:
    """The random stream for one use: the run's seed, the purpose, and the keys that name it."""
    if isinstance(seed, bool) or not isinstance(seed, int) or seed < 0:
        raise ValueError(f"the seed is a non-negative integer, not {seed!r}")
    if not isinstance(purpose, str):
        raise TypeError(f"the purpose of a stream is a str, not {type(purpose).__name__}")
    spawn_key = (key_hash(purpose), *(key_hash(key) for key in keys))
    return np.random.default_rng(np.random.SeedSequence(seed, spawn_key=spawn_key))


def code_point_sorted(strings: Iterable[str]) -> list[str]:
    """The strings in Unicode code-point order."""
    # Python compares str values code point by code point, with no locale.
    return sorted(strings)


def sorted_members(members: Collection[str]) -> list[str]:
    """The members of a set of strings in code-point order."""
    return code_point_sorted(members)


def sorted_items(mapping: Mapping[str, V]) -> list[tuple[str, V]]:
    """The items of a dict with string keys, in code-point order of the keys."""
    return [(key, mapping[key]) for key in code_point_sorted(mapping.keys())]


def canonical_dumps(value: Any) -> bytes:
    """The bytes of a JSON file the tool writes: indented, UTF-8, ending in a newline."""
    return (json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")


def canonical_bytes(value: Any) -> bytes:
    """The compact single-line form of a value, for digests and stored documents."""
    text = json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"))
    return text.encode("utf-8")


def sorted_canonical_bytes(value: Any) -> bytes:
    """The compact form with the keys of every object in code-point order.

    Two values that are equal as JSON apart from key order have the same
    bytes here. This is the form digests are taken over; stored documents use
    ``canonical_bytes``, which keeps the order the keys were written in.
    """
    text = json.dumps(value, ensure_ascii=False, allow_nan=False, separators=(",", ":"), sort_keys=True)
    return text.encode("utf-8")


def digest(value: Any) -> str:
    """The SHA-256 of ``sorted_canonical_bytes(value)``, in hexadecimal: key order does not change a digest."""
    return hashlib.sha256(sorted_canonical_bytes(value)).hexdigest()
