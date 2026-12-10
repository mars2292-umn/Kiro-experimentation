"""Seeded streams, canonical ordering, and the canonical encoder (Requirements 27.2, 27.14)."""

from __future__ import annotations

import ast
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

import numpy as np
import pytest

from jsinfer.core import determinism
from jsinfer.core.determinism import (
    DEFAULT_SEED,
    canonical_bytes,
    canonical_dumps,
    code_point_sorted,
    digest,
    key_bytes,
    key_hash,
    rng,
    sorted_items,
    sorted_members,
)

SRC = Path(determinism.__file__).resolve().parents[2]

# Draws from a few streams and prints them; the set literal makes the script's
# own behaviour depend on PYTHONHASHSEED if anything in rng() were to.
DRAW_SCRIPT = """
import json
from jsinfer.core.determinism import rng, sorted_members
names = {"alpha", "beta", "gamma", "delta", "\\u00e9", "\\U0001f600"}
out = {name: rng(7, "kmeans", name, 3).integers(0, 2**62, size=4).tolist() for name in sorted_members(names)}
out["no keys"] = rng(0, "sampling").random(3).tolist()
out["hash order"] = list(names)
print(json.dumps(out))
"""


def draws(generator: np.random.Generator) -> list[int]:
    return generator.integers(0, 2**62, size=8).tolist()


def run_with_hash_seed(hash_seed: str) -> dict:
    env = {**os.environ, "PYTHONHASHSEED": hash_seed, "PYTHONPATH": str(SRC)}
    done = subprocess.run(
        [sys.executable, "-c", DRAW_SCRIPT], env=env, capture_output=True, text=True, check=True
    )
    return json.loads(done.stdout)


def test_same_seed_purpose_and_keys_give_the_same_stream_under_different_hash_seeds():
    first = run_with_hash_seed("0")
    second = run_with_hash_seed("1")
    # The two processes do differ in hash order, so the comparison is not vacuous.
    assert first.pop("hash order") != second.pop("hash order")
    assert first == second
    # And this process agrees with both.
    assert first["alpha"] == rng(7, "kmeans", "alpha", 3).integers(0, 2**62, size=4).tolist()


def test_same_name_gives_the_same_stream_in_one_process():
    assert draws(rng(5, "dbscan", "$.a.b", 2)) == draws(rng(5, "dbscan", "$.a.b", 2))


def test_requesting_other_streams_first_does_not_change_a_stream():
    alone = draws(rng(1, "lof", "$.x"))
    rng(1, "lof", "$.w").random(100)
    rng(1, "kmeans", "$.x").random(100)
    assert draws(rng(1, "lof", "$.x")) == alone


def test_different_purposes_give_different_streams():
    assert draws(rng(0, "kmeans", "$.a")) != draws(rng(0, "dbscan", "$.a"))


def test_different_keys_give_different_streams():
    base = draws(rng(0, "kmeans", "$.a"))
    assert draws(rng(0, "kmeans", "$.b")) != base
    assert draws(rng(0, "kmeans")) != base
    assert draws(rng(0, "kmeans", "$.a", 0)) != base
    assert draws(rng(0, "kmeans", "$.a", 0)) != draws(rng(0, "kmeans", "$.a", 1))
    assert draws(rng(0, "kmeans", "$.a", "$.b")) != draws(rng(0, "kmeans", "$.b", "$.a"))


def test_different_seeds_give_different_streams():
    assert draws(rng(0, "kmeans", "$.a")) != draws(rng(1, "kmeans", "$.a"))


def test_rng_is_the_documented_seed_sequence_construction():
    def h(data: bytes) -> int:
        return int.from_bytes(hashlib.blake2b(data, digest_size=4).digest(), "big")

    sequence = np.random.SeedSequence(3, spawn_key=(h(b"kmeans"), h("$.é".encode()), h(b"12")))
    assert draws(rng(3, "kmeans", "$.é", 12)) == draws(np.random.default_rng(sequence))


def test_key_bytes_are_utf8_for_a_string_and_decimal_text_for_an_integer():
    assert key_bytes("é\U0001f600") == "é\U0001f600".encode("utf-8")
    assert key_bytes(-12) == b"-12"
    assert key_bytes(10**30) == b"1" + b"0" * 30


def test_key_hash_is_32_bits_and_fixed():
    assert all(0 <= key_hash(key) < 2**32 for key in ("", "a", "$.a.b", 0, 10**30))
    assert key_hash("kmeans") == int.from_bytes(hashlib.blake2b(b"kmeans", digest_size=4).digest(), "big")


@pytest.mark.parametrize("key", [True, 1.5, None, b"a", ("a",)])
def test_a_key_that_is_not_a_string_or_an_integer_is_rejected(key):
    with pytest.raises(TypeError):
        rng(0, "kmeans", key)


@pytest.mark.parametrize("seed", [-1, True, 1.0, "0", None])
def test_a_seed_that_is_not_a_non_negative_integer_is_rejected(seed):
    with pytest.raises(ValueError):
        rng(seed, "kmeans")


def test_default_seed_is_the_constant_zero():
    assert DEFAULT_SEED == 0 and type(DEFAULT_SEED) is int
    tree = ast.parse(Path(determinism.__file__).read_text(encoding="utf-8"))
    values = [
        node.value
        for node in tree.body
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "DEFAULT_SEED" for t in node.targets)
    ]
    assert len(values) == 1 and isinstance(values[0], ast.Constant)


def test_module_does_not_use_hash_the_clock_or_entropy():
    tree = ast.parse(Path(determinism.__file__).read_text(encoding="utf-8"))
    imported = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            imported.update(alias.name.split(".")[0] for alias in node.names)
        elif isinstance(node, ast.ImportFrom):
            imported.add((node.module or "").split(".")[0])
    assert not imported & {"time", "datetime", "random", "secrets", "uuid", "os"}
    called = sorted(n.func.id for n in ast.walk(tree) if isinstance(n, ast.Call) and isinstance(n.func, ast.Name))
    assert "hash" not in called


def test_strings_sort_by_code_point():
    # Z < a < é < U+FF5E < U+1F600: code-point order, where UTF-16 order would put U+1F600 before U+FF5E.
    strings = ["\U0001f600", "a", "～", "Z", "é", "", "aa"]
    assert code_point_sorted(strings) == ["", "Z", "a", "aa", "é", "～", "\U0001f600"]


def test_set_members_come_back_in_code_point_order():
    assert sorted_members({"b", "a", "B", "é"}) == ["B", "a", "b", "é"]
    assert sorted_members(frozenset()) == []


def test_dict_items_come_back_in_code_point_order_of_their_keys():
    assert sorted_items({"b": 1, "a": [2], "B": None}) == [("B", None), ("a", [2]), ("b", 1)]
    assert sorted_items({}) == []


def test_canonical_dumps_is_the_indented_stdlib_form_with_a_final_newline():
    value = {"b": [1, 2.5, "é\U0001f600", None, True], "a": {}}
    expected = json.dumps(value, indent=2, ensure_ascii=False, allow_nan=False) + "\n"
    assert canonical_dumps(value) == expected.encode("utf-8")
    assert canonical_dumps({"b": 1, "a": "é"}) == '{\n  "b": 1,\n  "a": "é"\n}\n'.encode("utf-8")


@pytest.mark.parametrize("bad", [float("nan"), float("inf"), float("-inf")])
@pytest.mark.parametrize("encode", [canonical_dumps, canonical_bytes, digest])
def test_nan_and_infinities_are_rejected(encode, bad):
    with pytest.raises(ValueError):
        encode(bad)
    with pytest.raises(ValueError):
        encode({"a": [1, bad]})


def test_a_100_digit_integer_is_written_exactly():
    big = 10**99 + 12345678901234567890123456789
    assert len(str(big)) == 100
    assert canonical_dumps(big) == (str(big) + "\n").encode("ascii")
    assert canonical_dumps({"n": -big}) == ('{\n  "n": -' + str(big) + "\n}\n").encode("ascii")
    assert canonical_bytes([big]) == ("[" + str(big) + "]").encode("ascii")
    assert json.loads(canonical_dumps(big)) == big


def test_canonical_bytes_is_compact_and_on_one_line():
    value = {"b": [1, 2.5, "é\n"], "a": {"c": None}}
    assert canonical_bytes(value) == '{"b":[1,2.5,"é\\n"],"a":{"c":null}}'.encode("utf-8")
    assert b"\n" not in canonical_bytes(value)


def test_both_forms_decode_to_the_value_they_encode():
    value = {"k": [0, -1, 1.0, -0.0, 1e300, "", " ", {"é": False}]}
    assert json.loads(canonical_dumps(value)) == value
    assert json.loads(canonical_bytes(value)) == value
    assert canonical_bytes(1.0) == b"1.0" and canonical_bytes(-0.0) == b"-0.0"


def test_digest_is_the_sha256_of_the_compact_form():
    value = {"a": [1, "é"]}
    assert digest(value) == hashlib.sha256(canonical_bytes(value)).hexdigest()
    assert digest(value) == hashlib.sha256('{"a":[1,"é"]}'.encode("utf-8")).hexdigest()
    assert digest(value) != digest({"a": [1, "e"]})


def test_a_digest_does_not_depend_on_key_order_but_stored_bytes_keep_it() -> None:
    from jsinfer.core.determinism import sorted_canonical_bytes

    first, second = {"b": 1, "a": {"y": [1, {"q": 0, "p": 1}], "x": 2}}, {"a": {"x": 2, "y": [1, {"p": 1, "q": 0}]}, "b": 1}
    assert first == second
    assert canonical_bytes(first) != canonical_bytes(second)  # stored documents keep the written order
    assert sorted_canonical_bytes(first) == sorted_canonical_bytes(second) == b'{"a":{"x":2,"y":[1,{"p":1,"q":0}]},"b":1}'
    assert digest(first) == digest(second)
    assert digest(first) != digest({"a": {"x": 2, "y": [{"p": 1, "q": 0}, 1]}, "b": 1})  # array order is content
