"""Training data and Decision_Models from the fixture corpus (tasks 31.10 and 32.4 to 32.8): the same for every worker count, nothing held out."""

from __future__ import annotations

import json

import numpy as np

from jsinfer.bench.splits import TRAIN, VAL, CorpusManifest, SchemaSplit
from jsinfer.config.resources import SYNTH_COLLECTIONS
from jsinfer.config.thresholds import THRESHOLDS
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import render
from jsinfer.io.validator import Validator
from jsinfer.learn.decision_models import DecisionModel, Omission, calibrate, train_decision_model, validation_metrics
from jsinfer.learn.bundle import TECHNIQUE_OFF
from jsinfer.learn.fitting import NO_EXAMPLE, ONE_CLASS, ThresholdRecord, fit_thresholds
from jsinfer.learn.labeling_functions import function_of
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import semantic_examples
from jsinfer.learn.semantic_model import calibrate_semantic, semantic_rows, train_semantic_model
from jsinfer.learn.synth import NO_DOCUMENT, UNCOMPILABLE, GeneratorConfig, TrainingData, generate_training_data
from jsinfer.learn.trainer import NO_OBSERVATION, build_examples, oracle_configuration
from jsinfer.values.semantic import SemanticModel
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


def test_the_fixture_corpus_gives_the_same_semantic_rows_and_classifier_for_every_worker_count() -> None:
    """Task 57: the rows of the Semantic_Type_Classifier, and the model fitted to them, with one worker and with four."""
    manifest, split = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
    data = generate_training_data(split, manifest, [*split.ids(VAL), *split.ids(TRAIN)], GeneratorConfig(), 0, 4)
    alone, shared = (semantic_rows(data.collections, 0, workers) for workers in (1, 4))
    assert alone.features.tobytes() == shared.features.tobytes() and np.isfinite(alone.features).all()
    assert (alone.labels, alone.splits, alone.schema_ids) == (shared.labels, shared.splits, shared.schema_ids)
    assert alone.features.shape == (len(alone), feature_spec()["entries"]["semantic"]["dimension"]) and len(alone.part(TRAIN)) and len(alone.part(VAL))
    # A row for each field that was given a string, with the label and the split `semantic_examples` gives it.
    expected = [(label, part) for values, _, _, label, part in semantic_examples(data.collections) if any(isinstance(value, str) for value in values)]
    assert list(zip(alone.labels, alone.splits, strict=True)) == expected
    assert all(split.split_of(schema_id) == given for schema_id, given in zip(alone.schema_ids, alone.splits, strict=True))
    first, second = (train_semantic_model(rows, 0) for rows in (alone, shared))
    assert isinstance(first, SemanticModel) and first.classes == second.classes and {"email", "none"} <= set(first.classes)
    assert set(first.classes) == set(alone.part(TRAIN).labels)
    val = alone.part(VAL)
    one, other = calibrate_semantic(first, val), calibrate_semantic(second, shared.part(VAL))
    assert one.sigmoids == other.sigmoids and one.predict_proba(val.features).tobytes() == other.predict_proba(val.features).tobytes()


def test_the_fixture_corpus_trains_the_same_models_for_every_worker_count() -> None:
    """From the schemas to the Decision_Models: equal examples and equal probabilities with one worker and with four.

    With one collection per schema every calibrated model gives one class only and would be omitted; two are enough for Record-or-Map.
    """
    manifest, split = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
    data = generate_training_data(split, manifest, [*split.ids(VAL), *split.ids(TRAIN)], GeneratorConfig(), 0, 4, {SYNTH_COLLECTIONS: 2})
    alone, shared = (build_examples(data.collections, workers, oracle_configuration(0)) for workers in (1, 4))
    assert alone.excluded == shared.excluded and sum(counts[NO_OBSERVATION] for counts in alone.excluded.values()) > 0
    for kind, held in alone.kinds.items():
        other = shared.kinds[kind]
        assert held.features.tobytes() == other.features.tobytes() and np.isfinite(held.features).all()
        assert (held.labels, held.splits, held.schema_ids, held.collections) == (other.labels, other.splits, other.schema_ids, other.collections)
        assert all(split.split_of(schema_id) == given for schema_id, given in zip(held.schema_ids, held.splits, strict=True))
        first, second = train_decision_model(kind, held, 0), train_decision_model(kind, other, 0)
        if isinstance(first, Omission):
            assert first == second and min(first.class_counts.values()) == 0
        else:
            assert first.predict_proba(held.features).tobytes() == second.predict_proba(held.features).tobytes()
    held = alone.kinds["record_or_map"]
    model = train_decision_model("record_or_map", held, 0)
    assert isinstance(model, DecisionModel)
    calibrated = calibrate(model, held.part(VAL))
    assert isinstance(calibrated, DecisionModel)
    metrics = validation_metrics(model, calibrated, held.part(VAL))
    assert metrics.n_val == held.splits.count(VAL) and 0 <= metrics.ece_after <= 1 and metrics.acc > 0.5  # noqa: PLR2004


def test_the_fixture_corpus_fits_the_same_thresholds_whatever_the_order() -> None:
    """The validation split has Variants, and neither `dependentRequired` nor fields declared exclusive."""
    manifest, split = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
    data = generate_training_data(split, manifest, [*split.ids(VAL), *split.ids(TRAIN)], GeneratorConfig(), 0, 4)
    found = fit_thresholds(data.collections, oracle_configuration(0), "data")
    assert list(found) == sorted(THRESHOLDS) and fit_thresholds(reversed(data.collections), oracle_configuration(0), "data") == found
    places = {(c.schema_id, c.k, choice.path) for c in data.collections if c.split == VAL for choice in c.choices}
    for name, held in found.items():
        if THRESHOLDS[name].trainer_only:
            assert isinstance(held, ThresholdRecord) or (held.artifact == name and held.reason != TECHNIQUE_OFF)  # see the next test
        elif name.startswith(("cooccur.", "exclusion.", "corpus.", "semantic.")):  # no Corpus_Index and no classifier is handed over here: the Trainer's stages do that
            assert isinstance(held, Omission) and held.artifact == name
        elif name.startswith(("keys.", "ind.", "fd.")):
            # One example per candidate mined on the first half of a validation collection, whatever the schema's branches.
            assert held == Omission(name, NO_EXAMPLE) or (isinstance(held, ThresholdRecord) and THRESHOLDS[name].problem(held.value) is None and held.n_examples > 0)
        elif name.startswith(("iforest.", "lof.")):
            # One example per validation collection the Mutation_Operators give a Negative_Document for.
            collections = sum(1 for c in data.collections if c.split == VAL)
            assert isinstance(held, ThresholdRecord) and THRESHOLDS[name].problem(held.value) is None and 0 < held.n_examples <= collections
        else:
            assert isinstance(held, ThresholdRecord) and THRESHOLDS[name].problem(held.value) is None and held.n_examples == len(places) > 0


def test_the_fixture_corpus_fits_the_cut_offs_of_the_labeling_functions() -> None:
    """Whatever the state of the Technique, from the validation-split collections, featurized as the Trainer does."""
    manifest, split = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
    data = generate_training_data(split, manifest, [*split.ids(VAL), *split.ids(TRAIN)], GeneratorConfig(), 0, 4)
    names = [name for name, spec in THRESHOLDS.items() if spec.trainer_only]
    found = fit_thresholds(data.collections, oracle_configuration(0), "data", names, gated=False)
    assert list(found) == sorted(names) and fit_thresholds(reversed(data.collections), oracle_configuration(0), "data", names, gated=False) == found
    examples = build_examples([c for c in data.collections if c.split == VAL], 1, oracle_configuration(0)).kinds
    fitted = {name: held for name, held in found.items() if isinstance(held, ThresholdRecord)}
    assert fitted
    for name, held in found.items():
        of_kind = examples[function_of(name).kind]
        if isinstance(held, ThresholdRecord):
            assert THRESHOLDS[name].problem(held.value) is None and held.n_examples == len(of_kind) and min(of_kind.class_counts().values()) > 0
            assert -held.n_examples <= held.objective_value <= held.n_examples and held.objective_value >= 0
        else:
            assert held.reason == (ONE_CLASS if len(of_kind) else NO_EXAMPLE)

