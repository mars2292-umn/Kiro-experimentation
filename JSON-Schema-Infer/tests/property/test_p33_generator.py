"""Property 33: Generator correctness and determinism (Requirements 22.7, 22.9).

Corpora of one to four schemas of the supported keyword grammar, recursive,
contradictory and uncompilable ones included, are generated from twice with
one seed, by one worker and by two. Every document is valid against its
source schema, and the documents and labels of the two runs are the same
bytes in the same order. A schema that gives nothing is excluded with the
same reason in both runs, and one the Validator cannot compile always is.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.splits import TRAIN, VAL, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry
from jsinfer.config.resources import SYNTH_COLLECTIONS, SYNTH_DOC_ATTEMPTS, SYNTH_MAX_NODES
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.synth import UNCOMPILABLE, Distribution, GeneratorConfig, TrainingData, generate_training_data
from tests.strategies import supported_schema_documents

CONFIG = GeneratorConfig(size=Distribution("uniform", {"low": 1, "high": 4}), array_length=Distribution("uniform", {"low": 0, "high": 3}))
RESOURCES = {SYNTH_COLLECTIONS: 2, SYNTH_DOC_ATTEMPTS: 10, SYNTH_MAX_NODES: 60}


def compiles(document: Any) -> bool:
    try:
        Validator().compile(document)
    except CompileError:
        return False
    return True


def generate(documents: list[Any], seed: int, workers: int) -> TrainingData:
    names = [f"s{i}" for i in range(len(documents))]
    split = SchemaSplit("p33", 0, tuple(SplitEntry(name, name, (TRAIN, VAL)[i % 2]) for i, name in enumerate(names)))
    with tempfile.TemporaryDirectory() as held:
        for name, document in zip(names, documents, strict=True):
            (Path(held) / name).write_text(json.dumps(document), encoding="utf-8")
        manifest = CorpusManifest(tuple(ManifestEntry(name, "fixture", name) for name in names), Path(held) / "manifest.json")
        return generate_training_data(split, manifest, names, CONFIG, seed, workers, RESOURCES)


# Feature: json-schema-inference, Property 33: Generator correctness and determinism
@given(st.lists(supported_schema_documents(), min_size=1, max_size=4), st.integers(0, 2**32))
def test_documents_are_valid_and_the_same_for_every_worker_count(documents: list[Any], seed: int) -> None:
    alone, shared = generate(documents, seed, 1), generate(documents, seed, 2)
    assert [(c.schema_id, c.k, c.split, c.documents, list(c.labels.items())) for c in alone.collections] == [
        (c.schema_id, c.k, c.split, c.documents, list(c.labels.items())) for c in shared.collections
    ]
    assert alone == shared

    excluded = {e.schema_id: e.reason for e in alone.exclusions}
    validator = Validator()
    for i, document in enumerate(documents):
        given_here = [c for c in alone.collections if c.schema_id == f"s{i}"]
        if not compiles(document):
            assert excluded[f"s{i}"] == UNCOMPILABLE and not given_here
            continue
        assert len(given_here) == (0 if f"s{i}" in excluded else 2)
        compiled = validator.compile(document)
        assert all(len(c.documents) == c.params.size and all(validator.is_valid(compiled, value) for value in c.values()) for c in given_here)
