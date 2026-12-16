"""Training data from the fixture corpus (task 31.10): the same for every worker count, and nothing held out."""

from __future__ import annotations

import json

from jsinfer.bench.splits import TRAIN, VAL, CorpusManifest, SchemaSplit
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import render
from jsinfer.io.validator import Validator
from jsinfer.learn.labels import semantic_examples
from jsinfer.learn.synth import NO_DOCUMENT, UNCOMPILABLE, GeneratorConfig, TrainingData, generate_training_data
from tests.conftest import REPO_ROOT

CORPUS = REPO_ROOT / "tests" / "fixtures" / "corpus"


def as_bytes(data: TrainingData) -> bytes:
    """Everything that was generated, in the order it was returned."""
    return canonical_bytes([
        [
            c.schema_id, c.k, c.split, c.params.to_json(), [document.decode() for document in c.documents],
            [[render(path), kind, label] for (path, kind), label in c.labels.items()],
            [[choice.document, choice.instance, render(choice.path), choice.keyword, choice.branch] for choice in c.choices],
            [[field.pointer, field.name, field.parent, field.label, list(field.values)] for field in c.fields],
        ]
        for c in data.collections
    ] + [[e.schema_id, e.reason, e.detail] for e in data.exclusions])  # fmt: skip


def test_the_fixture_corpus_gives_the_same_data_for_every_worker_count() -> None:
    manifest, split = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
    ids = [*split.ids(VAL), *split.ids(TRAIN)]
    alone, shared = (generate_training_data(split, manifest, ids, GeneratorConfig(), 0, workers) for workers in (1, 4))
    assert as_bytes(alone) == as_bytes(shared)
    assert as_bytes(generate_training_data(split, manifest, ids, GeneratorConfig(), 1, 1)) != as_bytes(alone)

    assert [(e.schema_id, e.reason) for e in alone.exclusions] == [("bad-pattern", UNCOMPILABLE), ("impossible-order", NO_DOCUMENT)]
    used = sorted(set(ids) - {"bad-pattern", "impossible-order"})
    assert [(c.schema_id, c.k) for c in alone.collections] == [(schema_id, k) for schema_id in used for k in range(3)]
    assert all(c.split == split.split_of(c.schema_id) and c.split in (TRAIN, VAL) for c in alone.collections)
    validator = Validator()
    for c in alone.collections:
        compiled = validator.compile(json.loads(manifest.schema_bytes(c.schema_id)))
        assert len(c.documents) == c.params.size and all(validator.is_valid(compiled, value) for value in c.values())

    # `full_name` declares no values; those of `fullName` in another schema are used.
    rows = list(semantic_examples(alone.collections))
    assert {value for values, name, *_ in rows if name == "full_name" for value in values} == {"Ada Pohl", "Ben Ito", "Cleo Marsh"}
    assert {split for *_, split in rows} == {TRAIN, VAL} and {"email", "none", "semver"} <= {label for *_, label, _ in rows}
