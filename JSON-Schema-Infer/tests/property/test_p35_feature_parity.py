"""Property 35: Feature parity (Requirement 22.10).

A collection is generated from a schema of the supported keyword grammar, or from one built here that has every kind
of Judgment_Call, and goes through the Trainer's featurization pass. The same documents, in another order, then go
through an ordinary run with the plain DecisionEngine and the Decision_Model Techniques on, and, as in the pass, the
Techniques that work across Paths off. Its models are stubs:
each keeps the vector the Inferrer hands it and answers with the class the pass had taken at that point, so that both
runs meet the same views. The two sequences of vectors are equal bit for bit.
"""

from __future__ import annotations

import random
from typing import Any
from unittest import mock

import numpy as np
from hypothesis import assume, given
from hypothesis import strategies as st

from jsinfer.config.resources import SYNTH_DOC_ATTEMPTS, SYNTH_MAX_DEPTH, SYNTH_MAX_NODES
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import render
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.learn import trainer
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.synth import Distribution, GeneratedCollection, GeneratorConfig, SchemaExcluded, SyntheticGenerator
from jsinfer.learn.trainer import EMPTY_BUNDLE, RecordingEngine, featurize_collection, oracle_configuration
from tests.pipeline_runs import PATH_BY_PATH, artifact, run
from tests.strategies import supported_schema_documents

CONFIG = GeneratorConfig(size=Distribution("uniform", {"low": 2, "high": 50}), array_length=Distribution("uniform", {"low": 0, "high": 4}))
GENERATOR = SyntheticGenerator(resources={SYNTH_DOC_ATTEMPTS: 10, SYNTH_MAX_NODES: 60, SYNTH_MAX_DEPTH: 2})

SCALARS = st.sampled_from([{"type": "string"}, {"type": "integer"}, {"enum": ["a", "b", 3]}, {"type": "string", "format": "uuid"}, {"type": ["number", "null"]}])


def _containers(inner: st.SearchStrategy[Any]) -> st.SearchStrategy[Any]:
    names = st.sampled_from(["id", "kind", "unitPrice", "tags", "by_id"])
    records = st.builds(
        lambda fields, extra, required: {"type": "object", "properties": fields, "additionalProperties": extra, "required": sorted(fields)[:required]},
        st.dictionaries(names, inner, min_size=1, max_size=4), st.booleans(), st.integers(0, 3),
    )  # fmt: skip
    return st.one_of(
        records, inner.map(lambda held: {"type": "object", "additionalProperties": held}), inner.map(lambda held: {"type": "array", "items": held}),
        st.lists(inner, min_size=1, max_size=3).map(lambda held: {"type": "array", "prefixItems": held, "items": False}),
        st.lists(records, min_size=2, max_size=3).map(lambda held: {"anyOf": held}),
    )  # fmt: skip


SCHEMAS = st.one_of(_containers(_containers(_containers(SCALARS) | SCALARS) | SCALARS), supported_schema_documents())


def generated(schema: Any, seed: int) -> GeneratedCollection | None:
    try:
        return GENERATOR.collection(load_schema(canonical_bytes(schema)), "s", 0, CONFIG, seed)
    except (SchemaLoadError, SchemaExcluded):
        return None


class Scripted:
    """A stub Decision_Model that gives the classes taken before, in order, and keeps the vectors it is given."""

    def __init__(self, kind: str, taken: list[str]) -> None:
        self.kind, self.taken, self.vectors = kind, iter(taken), []

    def predict_proba(self, x: np.ndarray) -> np.ndarray:
        self.vectors.append(x)
        return np.array([[0.9, 0.1]]) if next(self.taken) == JUDGMENT_CLASSES[self.kind][0] else np.array([[0.1, 0.9]])


# Feature: json-schema-inference, Property 35: Feature parity
@given(SCHEMAS, st.integers(0, 2**32), st.randoms(use_true_random=False))
def test_the_trainer_and_the_inferrer_compute_the_same_features(schema: Any, seed: int, order: random.Random) -> None:
    collection = generated(schema, seed)
    assume(collection is not None)
    assert collection is not None and len(collection.documents) <= 50
    taken: dict[str, list[str]] = {kind: [] for kind in JUDGMENT_CLASSES}

    class Watched(RecordingEngine):
        def resolve(self, dp: Any, *given: Any) -> Any:
            before = len(self.examples)
            decision = super().resolve(dp, *given)
            if len(self.examples) > before:
                taken[dp.kind].append(decision.outcome)
            return decision

    with mock.patch.object(trainer, "RecordingEngine", Watched):
        examples = featurize_collection(collection, collection.labels, oracle_configuration(seed))

    models = {artifact(kind): Scripted(kind, taken[kind]) for kind in JUDGMENT_CLASSES}
    documents = collection.values()
    order.shuffle(documents)
    plain = run(documents, {**PATH_BY_PATH, "seed": seed, "model_bundle": EMPTY_BUNDLE, "workers": 1}, models)
    asked = [(entry["kind"], entry["path"]) for entry in plain.result.report["decisions"] if entry["method"] == "decision_model"]
    for kind in JUDGMENT_CLASSES:
        held = [example for example in examples if example.kind == kind]
        assert sorted(render(example.path) for example in held) == sorted(path for of, path in asked if of == kind)
        assert [vector.tobytes() for vector in models[artifact(kind)].vectors] == [example.features.tobytes() for example in held]
