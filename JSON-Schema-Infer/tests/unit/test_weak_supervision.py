"""Weak supervision in the Trainer: the Labeling_Function thresholds, the unlabeled collections, and the weak examples
(tasks 49.2, 49.4 and 49.5), the models a training run stores (49.6) and the statistics of the Labeling_Functions (49.7)."""

from __future__ import annotations

import json
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.real import RealDataset, RealDatasets
from jsinfer.bench.splits import TRAIN, VAL
from jsinfer.config.run_config import ConfigError
from jsinfer.config.thresholds import LABELING_VOTES, THRESHOLDS
from jsinfer.learn import decision_models, trainer
from jsinfer.learn.bundle import TECHNIQUE_OFF, Missing, ModelBundle, Omission
from jsinfer.learn.features import feature_spec
from jsinfer.learn.fitting import NO_EXAMPLE, ONE_CLASS, ThresholdRecord, fit_thresholds, labeling_validation
from jsinfer.learn.label_model import ABSTAIN, DawidSkene
from jsinfer.learn.labeling_functions import LabelingFunction, functions_of
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.trainer import (
    ALL_REAL, NO_DOCUMENT, NO_IDENTIFIER, NO_LOCATION, NO_WEAK_EXAMPLE, REAL_IDENTIFIER, REPEATED, STAGES, UNREADABLE, WEAK_SUPERVISION,
    WHOLE, KindExamples, Trainer, TrainingConfig, TrainingError, Unlabeled, oracle_configuration, read_unlabeled, record_unlabeled, recorded_features,
    labeling_statistics, slices_of, weak_labels,
)  # fmt: skip
from tests.unit.test_training_run import NEEDED, inputs, manifest_of, small

LABELING = sorted(name for name, spec in THRESHOLDS.items() if spec.trainer_only)
CONFIG = oracle_configuration(0)
COLLECTIONS = [SimpleNamespace(schema_id="d", k=0, split=VAL)]


# --- the Labeling_Function thresholds (49.2) -----------------------------------------------------


def examples_of(kind: str, classes: list[int], split: str = VAL, **columns: list[float]) -> KindExamples:
    """Examples of a kind with the features given, the others 0, of the classes given by index."""
    names = feature_spec()["entries"][kind]["features"]
    features = np.zeros((len(classes), len(names)), dtype=np.float64)
    for name, values in columns.items():
        features[:, names.index(name)] = values
    n = len(classes)
    return KindExamples(kind, features, tuple(JUDGMENT_CLASSES[kind][index] for index in classes), (split,) * n, ("d",) * n, (0,) * n)


def planted() -> dict[str, KindExamples]:
    return {
        "closed_or_open_enum": examples_of("closed_or_open_enum", [0, 0, 0, 1, 1, 1], distinct_ratio=[0.1, 0.2, 0.3, 0.6, 0.7, 0.9]),
        # Maps have many keys with values of one type; one Record has values of one type too, and few keys.
        "record_or_map": examples_of("record_or_map", [1, 1, 1, 0, 0, 0], keys=[50, 60, 70, 3, 4, 80], value_type_entropy=[0, 0, 0, 0, 1.0, 1.5]),
        "tuple_or_list": examples_of("tuple_or_list", [0, 0, 0], modal_length=[1.0, 1.0, 0.9]),
        "closed_or_open_record": examples_of("closed_or_open_record", []),
        "merge_or_split": examples_of("merge_or_split", [0, 1], jaccard_mean=[0.9, 0.2]),
    }


def fitted(kinds: dict[str, KindExamples]) -> dict[str, ThresholdRecord | Omission]:
    val = labeling_validation(kinds, COLLECTIONS, CONFIG, "data")
    return fit_thresholds(COLLECTIONS, CONFIG, "data", LABELING, built={LABELING_VOTES: val}, gated=False)  # type: ignore[arg-type]


def test_a_planted_separable_feature_gives_the_expected_cut_off() -> None:
    found = fitted(planted())
    assert sorted(found) == LABELING
    held = found["lf.distinct_ratio.max_ratio"]
    # The largest ratio of a Closed Enum: every vote is right from there to the smallest ratio of an Open one, and ties go to the smallest value.
    assert isinstance(held, ThresholdRecord) and (held.value, held.objective_value, held.n_examples, held.training_data) == (0.3, 6.0, 6, "data")
    assert (held.technique, held.decision_point, held.objective, held.admissible) == ("decide.weak_supervision", "judgment_model", LABELING_VOTES, (0.0, 1.0))
    assert found["lf.key_set_jaccard.min_jaccard"].value == 0.2 and found["lf.key_set_jaccard.min_jaccard"].objective_value == 2.0  # type: ignore[union-attr]  # noqa: PLR2004
    # A function of two cut-offs: the first by name is fitted with the other at the lower end of its range, the second with the first as fitted.
    entropy, keys = found["lf.jsonoid_dynamic_object.max_type_entropy"], found["lf.jsonoid_dynamic_object.min_keys"]
    assert (entropy.value, entropy.objective_value) == (0.0, 4.0) and (keys.value, keys.objective_value) == (3.0, 6.0)  # type: ignore[union-attr]
    # A statistic that is the same at every example separates nothing: the smallest value of the range.
    assert (found["lf.chao1_ratio.max_ratio"].value, found["lf.chao1_ratio.max_ratio"].objective_value) == (0.0, 0.0)  # type: ignore[union-attr]


def test_a_kind_with_one_class_or_no_example_has_its_cut_offs_omitted_with_the_reason() -> None:
    found = fitted(planted())
    counts = {"tuple": 3, "list": 0}
    assert set(counts) == set(JUDGMENT_CLASSES["tuple_or_list"])
    for name in ("lf.jxplain_fixed_length.min_kinds", "lf.jxplain_fixed_length.min_modal_share", "lf.positional_type_entropy.max_gain"):
        assert found[name] == Omission(name, ONE_CLASS, counts)
    for name in ("lf.key_set_stability.min_stability", "lf.good_turing_keys.max_unseen_mass"):
        assert found[name] == Omission(name, NO_EXAMPLE)
    # The functions of the omitted cut-offs abstain; the MDL function of the kind votes.
    cuts = {name: held.value for name, held in found.items() if isinstance(held, ThresholdRecord)}
    votes = trainer.vote_matrix(functions_of("tuple_or_list"), planted()["tuple_or_list"].features - 1.0, cuts)
    assert votes[:, :2].tolist() == [[ABSTAIN, ABSTAIN]] * 3 and set(votes[:, 2].tolist()) == {0}


def test_two_fits_of_the_same_examples_are_equal_and_only_validation_examples_are_fitted_on() -> None:
    assert fitted(planted()) == fitted(planted())
    mixed = {**planted(), "merge_or_split": examples_of("merge_or_split", [0, 1, 0, 1], split=TRAIN, jaccard_mean=[0.9, 0.2, 0.8, 0.1])}
    assert fitted(mixed)["lf.key_set_jaccard.min_jaccard"] == Omission("lf.key_set_jaccard.min_jaccard", NO_EXAMPLE)


# --- the unlabeled collections (49.4) ------------------------------------------------------------


def lines(*values: Any) -> str:
    return "".join(json.dumps(value) + "\n" for value in values)


@pytest.fixture
def unlabeled(tmp_path: Path) -> tuple[Path, RealDatasets]:
    """A manifest with one entry of each kind that is not used, and two that are."""
    (tmp_path / "real").mkdir()
    (tmp_path / "real" / "docs.jsonl").write_text(lines({"a": 1, "b": [1.0, 2]}, {"x": "y"}))
    (tmp_path / "real" / "bad.jsonl").write_text(lines({"a": "no"}))
    (tmp_path / "real" / "schema.json").write_text("{}")
    real = RealDatasets((RealDataset("orders", (tmp_path / "real" / "docs.jsonl",), tmp_path / "real" / "schema.json", None, (tmp_path / "real" / "bad.jsonl",)),), ())
    (tmp_path / "logs.jsonl").write_text(lines({"name": "n0", "size": 0}, {"name": "n1", "size": 1}, {"name": "n2"}) + "{not json\n")
    (tmp_path / "junk.jsonl").write_text("{not json\n[1,\n")
    (tmp_path / "shared.jsonl").write_text(lines({"b": [1, 2.0], "a": 1.0}, {"x": "y"}, {"own": 1}, {"a": "no"}))
    (tmp_path / "copy.jsonl").write_text(lines({"x": "y"}))
    (tmp_path / "more").mkdir()
    (tmp_path / "more" / "one.json").write_text('{"k": 1}')
    manifest = tmp_path / "unlabeled.json"
    manifest.write_text(json.dumps({"collections": [
        {"id": "logs", "documents": "logs.jsonl"}, {"id": "logs", "documents": "shared.jsonl"}, {"id": "gone", "documents": "missing.jsonl"},
        {"id": "junk", "documents": "junk.jsonl"}, {"id": "orders", "documents": "logs.jsonl"}, {"id": "shared", "documents": ["shared.jsonl", "more"]},
        {"id": "copy", "documents": "copy.jsonl"}, {"documents": "logs.jsonl"}, {"id": "nowhere"}, "logs.jsonl",
    ]}))  # fmt: skip
    return manifest, real


def test_the_entries_that_cannot_be_used_are_left_out_with_their_reasons(unlabeled: tuple[Path, RealDatasets]) -> None:
    read = read_unlabeled(*unlabeled)
    assert [(collection.id, [json.loads(document) for document in collection.documents]) for collection in read.collections] == [
        ("logs", [{"name": "n0", "size": 0}, {"name": "n1", "size": 1}, {"name": "n2"}]), ("shared", [{"own": 1}, {"k": 1}]),
    ]  # fmt: skip
    reasons = dict(read.excluded)
    assert list(reasons) == ["logs", "gone", "junk", "orders", "copy", "collections[7]", "nowhere", "collections[9]"]
    assert (reasons["logs"], reasons["junk"], reasons["orders"], reasons["copy"]) == (REPEATED, NO_DOCUMENT, REAL_IDENTIFIER, ALL_REAL)
    assert reasons["gone"].startswith(UNREADABLE) and "missing.jsonl" in reasons["gone"]
    assert (reasons["collections[7]"], reasons["nowhere"], reasons["collections[9]"]) == (NO_IDENTIFIER, NO_LOCATION, NO_IDENTIFIER)
    # Two documents and a Negative_Document of the Real_Dataset in `shared`, written another way, and the one of `copy`.
    assert read.removed == 4  # noqa: PLR2004
    assert all(b"\n" not in document for collection in read.collections for document in collection.documents)


def test_without_real_datasets_nothing_is_removed(unlabeled: tuple[Path, RealDatasets]) -> None:
    read = read_unlabeled(unlabeled[0], RealDatasets((), ()))
    assert [collection.id for collection in read.collections] == ["logs", "orders", "shared", "copy"] and read.removed == 0
    assert len(read.collections[2].documents) == 5  # noqa: PLR2004


def test_a_manifest_that_lists_nothing_is_refused(tmp_path: Path) -> None:
    for content in ("[]", '{"collections": 3}', "{nope"):
        (tmp_path / "m.json").write_text(content)
        with pytest.raises(ValueError, match="collections|JSON"):
            read_unlabeled(tmp_path / "m.json", RealDatasets((), ()))


def test_the_table_is_validated_with_the_other_settings() -> None:
    with pytest.raises(ConfigError) as caught:
        TrainingConfig({"weak_supervision.enabled": "yes", "weak_supervision.slice_sizes": [3, 0], "weak_supervision.slices_per_size": -1,
                        "weak_supervision.unlabeled_manifest": "", "weak_supervision.other": 1, "run.seed": -1})  # fmt: skip
    named = {", ".join(problem.settings) for problem in caught.value.problems}
    assert named == {
        "weak_supervision.enabled", "weak_supervision.slice_sizes", "weak_supervision.slices_per_size", "weak_supervision.unlabeled_manifest",
        "weak_supervision.other", "run.seed", "inputs.corpus_manifest", "inputs.schema_split",
    }  # fmt: skip
    cfg = TrainingConfig({**NEEDED, "weak_supervision.enabled": True, "weak_supervision.unlabeled_manifest": "u.json", "weak_supervision.slice_sizes": [9, 3, 9]}, Path("/base"))
    assert cfg.weak_supervision and cfg.unlabeled_manifest == Path("/base/u.json") and cfg.real_datasets_manifest is None
    assert (cfg.slice_sizes, cfg.slices_per_size) == ([3, 9], 0) and not TrainingConfig(NEEDED).weak_supervision


def test_enabled_without_its_manifests_fails_before_any_stage(tmp_path: Path, monkeypatch) -> None:
    for name in STAGES:
        monkeypatch.setitem(STAGES, name, lambda _: pytest.fail("a stage was taken"))
    (tmp_path / "u.json").write_text('{"collections": []}')
    for given, named in (
        ({}, ["unlabeled_manifest` is not given", "real_datasets_manifest` is not given"]),
        ({"weak_supervision.unlabeled_manifest": "u.json"}, ["real_datasets_manifest` is not given"]),
        ({"weak_supervision.unlabeled_manifest": "u.json", "weak_supervision.real_datasets_manifest": "none.json"}, ["none.json, cannot be read"]),
    ):
        with pytest.raises(TrainingError) as caught:
            Trainer().run(TrainingConfig({**NEEDED, "weak_supervision.enabled": True, **given}, tmp_path), tmp_path / "out")
        assert caught.value.stage == WEAK_SUPERVISION and all(text in str(caught.value) for text in named) and not (tmp_path / "out").exists()
        assert ("unlabeled_manifest" in str(caught.value)) == (not given)


# --- the weak examples (49.5) ---------------------------------------------------------------------

KIND = "tuple_or_list"
COLUMNS = ("length_mean", "length_std", "distinct_lengths")
STUBS = [LabelingFunction(f"stub{at}", KIND, "a stub", (), lambda read, cuts, name=name: int(read(name))) for at, name in enumerate(COLUMNS)]


def rows_of(votes: list[list[int]]) -> np.ndarray:
    """Feature vectors that make the stubs vote as given."""
    names = feature_spec()["entries"][KIND]["features"]
    features = np.zeros((len(votes), len(names)), dtype=np.float64)
    features[:, [names.index(name) for name in COLUMNS]] = votes
    return features


def test_a_row_without_a_vote_and_a_tied_row_give_no_example() -> None:
    votes = [[0, 0, ABSTAIN]] * 6 + [[ABSTAIN] * 3] * 2 + [[1, 1, 1]] * 5 + [[1, 0, ABSTAIN]] + [[0, ABSTAIN, 0]] * 3
    held = weak_labels(KIND, rows_of(votes), STUBS, {}, 100, 1e-9)
    assert held.votes.tolist() == votes and np.isnan(held.posteriors[6:8]).all()
    assert 6 not in held.rows and 7 not in held.rows and len(held) == len(held.rows) == len(held.targets) == len(held.weights)  # noqa: PLR2004
    assert held.targets[held.rows < 6].tolist() == [0] * 6 and held.targets[(held.rows >= 8) & (held.rows < 13)].tolist() == [1] * 5  # noqa: PLR2004
    # The weight of an example is the probability of its class, and its features are those recorded.
    assert held.weights.tolist() == held.posteriors[held.rows].max(axis=1).tolist() and np.all((held.weights > 0.5) & (held.weights <= 1))  # noqa: PLR2004
    assert held.targets.tolist() == held.posteriors[held.rows].argmax(axis=1).tolist() and np.array_equal(held.features, rows_of(votes)[held.rows])

    # Two functions that never agree, as often one way as the other: every class is as probable as the other at every row.
    tied = weak_labels(KIND, rows_of([[0, 1, ABSTAIN]] * 4 + [[1, 0, ABSTAIN]] * 4), STUBS, {}, 100, 1e-9)
    assert tied.posteriors.tolist() == [[0.5, 0.5]] * 8 and len(tied) == 0 and len(tied.features) == 0
    silent = weak_labels(KIND, rows_of([[ABSTAIN] * 3] * 3), STUBS, {}, 100, 1e-9)
    assert len(silent) == 0 and np.isnan(silent.posteriors).all()


def test_the_label_model_is_fitted_under_the_cap_given() -> None:
    votes = rows_of([[0, 0, 1]] * 7 + [[1, 1, 1]] * 9 + [[0, 1, 0]] * 3)
    assert weak_labels(KIND, votes, STUBS, {}, 1, 1e-9).model.n_iter == 1
    assert (weak_labels(KIND, votes, STUBS, {}, 100, 1e3).model.n_iter, weak_labels(KIND, votes, STUBS, {}, 100, 1e3).model.tol) == (2, 1e3)


DOCUMENTS = tuple(json.dumps({"name": f"n{at % 4}", "size": at, "pair": [at, f"s{at}"], "tags": ["a"] * (at % 3)}).encode() for at in range(24))


def test_the_slices_are_the_same_in_every_run() -> None:
    collection = Unlabeled("logs", DOCUMENTS)
    first = slices_of(collection, [5, 30, 5, 24], 2, 7)
    assert [name for name, _ in first] == [WHOLE, "5/0", "5/1"] and first[0][1] == DOCUMENTS  # a size the collection does not exceed gives no slice
    assert first == slices_of(collection, [5], 2, 7) and first != slices_of(collection, [5], 2, 8)
    for _, documents in first[1:]:
        places = [DOCUMENTS.index(document) for document in documents]
        assert len(places) == 5 and places == sorted(set(places))  # noqa: PLR2004
    assert first[1][1] != first[2][1] and slices_of(Unlabeled("other", DOCUMENTS), [5], 2, 7)[1] != first[1]
    assert slices_of(collection, [5], 0, 7) == [(WHOLE, DOCUMENTS)]


def test_the_recorded_judgment_calls_do_not_depend_on_the_worker_count() -> None:
    collections = [Unlabeled("logs", DOCUMENTS), Unlabeled("few", DOCUMENTS[:6])]
    first = record_unlabeled(collections, [5], 2, 3, 1, CONFIG)
    assert [(part.collection, part.part) for part in first] == [("logs", WHOLE), ("logs", "5/0"), ("logs", "5/1"), ("few", WHOLE), ("few", "5/0"), ("few", "5/1")]
    for again in (record_unlabeled(collections, [5], 2, 3, 1, CONFIG), record_unlabeled(collections, [5], 2, 3, 2, CONFIG)):
        assert [[(example.kind, example.path, example.label, example.features.tobytes()) for example in part.examples] for part in again] == [
            [(example.kind, example.path, example.label, example.features.tobytes()) for example in part.examples] for part in first
        ]
    # No label is forced or known, and every part has Judgment_Calls of its own.
    assert all(part.examples and {example.label for example in part.examples} == {"unknown"} for part in first)
    kinds = {example.kind for part in first for example in part.examples}
    assert {"tuple_or_list", "closed_or_open_record"} <= kinds
    for kind in JUDGMENT_CLASSES:
        features = recorded_features(first, kind)
        assert features.shape == (sum(1 for part in first for example in part.examples if example.kind == kind), feature_spec()["entries"][kind]["dimension"])


def manifest_json(directory: Path) -> dict[str, Any]:
    return {"thresholds": json.loads((directory / "thresholds.json").read_bytes())}


# --- a training run (49.2, 49.4, 49.5) -------------------------------------------------------------


def test_a_training_run_with_weak_supervision_records_what_it_read(tmp_path: Path, monkeypatch, unlabeled: tuple[Path, RealDatasets]) -> None:
    inputs(tmp_path)
    monkeypatch.chdir(tmp_path)
    (tmp_path / "real.json").write_text(json.dumps({"datasets": [{"id": "orders", "documents": "real/docs.jsonl", "schema": "real/schema.json", "negatives": "real/bad.jsonl"}]}))
    # Validation-split schemas with both classes of three kinds, and collections large enough to show them.
    closed = {"kind": {"enum": ["a", "b", "c"]}, "tags": {"type": "array", "items": {"type": "string"}}}
    opened = {"kind": {"type": "string"}, "pair": {"type": "array", "prefixItems": [{"type": "integer"}, {"type": "string"}], "items": False, "minItems": 2}}
    (tmp_path / "d.json").write_text(json.dumps({"type": "object", "properties": closed, "required": ["kind", "tags"], "additionalProperties": False}))
    (tmp_path / "e.json").write_text(json.dumps({"type": "object", "properties": opened, "required": ["kind", "pair"], "additionalProperties": True}))
    cfg = small(
        generator__size={"distribution": "constant", "value": 30}, weak_supervision__enabled=True, weak_supervision__unlabeled_manifest="unlabeled.json", weak_supervision__real_datasets_manifest="real.json",
        weak_supervision__slice_sizes=[2], weak_supervision__slices_per_size=1, resources__ds__max_iter=7,
        techniques__decide__dm_tuple_list=True, techniques__decide__dm_closed_enum=True,
    )  # fmt: skip
    states = {}
    identifier = Trainer().run(cfg, tmp_path / "out", lambda name, seconds, state: states.update({name: state}))
    state = states[WEAK_SUPERVISION]
    held = manifest_of(tmp_path / "out" / identifier)
    assert held.unlabeled_collections == ["logs", "shared"] and held.ws_removed_docs == 4  # noqa: PLR2004
    assert [one["id"] for one in held.ws_excluded] == sorted(["logs", "gone", "junk", "orders", "copy", "collections[7]", "nowhere", "collections[9]"])
    assert held.training_config["weak_supervision"] == {
        "enabled": True, "unlabeled_manifest": "unlabeled.json", "real_datasets_manifest": "real.json", "slice_sizes": [2], "slices_per_size": 1,
    }  # fmt: skip

    # Each cut-off of a Labeling_Function is in the Model_Bundle as fitted, or omitted with why.
    bundle, omitted = ModelBundle.open(tmp_path / "out" / identifier, feature_spec()), {one["artifact"]: one for one in held.omitted_artifacts}
    for name in LABELING:
        assert (name in bundle.threshold_names()) != (name in omitted), name
        assert name not in omitted or omitted[name]["reason"] in (ONE_CLASS, NO_EXAMPLE)
        assert name in omitted or THRESHOLDS[name].problem(bundle.threshold(name)) is None
    assert {"lf.jxplain_fixed_length.min_kinds", "lf.positional_type_entropy.max_gain", "lf.distinct_ratio.max_ratio"} <= set(bundle.threshold_names())
    assert omitted["lf.key_set_jaccard.min_jaccard"]["reason"] == NO_EXAMPLE and omitted["lf.jxplain_key_entropy.min_entropy"]["reason"] == ONE_CLASS
    assert omitted["lf.jxplain_key_entropy.min_entropy"]["class_counts"] == {"record": 6, "map": 0}
    assert manifest_json(tmp_path / "out" / identifier)["thresholds"]["lf.positional_type_entropy.max_gain"]["n_examples"] == 6  # noqa: PLR2004

    # The Judgment_Calls of the collections, voted on with those cut-offs and labeled by a model of the kind.
    assert state.weak and all(labels.model.max_iter == 7 and labels.model.n_iter <= 7 for labels in state.weak.values())  # noqa: PLR2004
    functions = {one["id"]: one for one in held.labeling_functions}
    assert sorted(functions) == sorted(function.id for kind in JUDGMENT_CLASSES for function in functions_of(kind))
    assert held.ws_examples == {kind: len(state.weak[kind]) if kind in state.weak else 0 for kind in JUDGMENT_CLASSES}
    for kind in JUDGMENT_CLASSES:
        labels = state.weak.get(kind)
        label_model, weak_model = f"label_model.{kind}", f"dm.{kind}.weak"
        if labels is not None and len(labels):
            # The label model is in the Model_Bundle as fitted; the second Decision_Model is there, or omitted with what stopped its fit.
            assert label_model not in omitted and DawidSkene.from_json(bundle.label_model(kind)) == labels.model
            assert held.artifacts[label_model]["path"] == f"models/label_model.{kind}.json"
            assert (weak_model in held.artifacts) != (weak_model in omitted) and (weak_model in held.artifacts) == (weak_model in held.metrics)
            assert weak_model not in omitted or omitted[weak_model]["reason"] != NO_WEAK_EXAMPLE
            # With the Decision_Model Technique of the kind off, neither model of the kind is trained.
            assert (omitted.get(weak_model, {}).get("reason") == TECHNIQUE_OFF) == (kind not in ("tuple_or_list", "closed_or_open_enum"))
        else:
            assert omitted[label_model]["reason"] == omitted[weak_model]["reason"] == NO_WEAK_EXAMPLE
            assert bundle.label_model(kind) == Missing("missing") and bundle.decision_model(kind, "synthetic+weak") == Missing("missing")
        for column, function in enumerate(functions_of(kind)):
            entry = functions[function.id]
            assert (entry["kind"], entry["source"]) == (kind, function.source)
            assert (entry["coverage"] is None) == (labels is None) == (entry["est_acc"] is None)
            if labels is not None:
                assert entry["coverage"] == (labels.votes[:, column] != ABSTAIN).mean() and entry["est_acc"] == labels.model.accuracies()[column]
                assert (entry["conflict"] is None) == (entry["coverage"] == 0)
        if labels is not None:
            assert labels.votes.shape == (len(labels.posteriors), len(functions_of(kind))) and len(labels.votes) > 0
            # A function whose cut-off was omitted abstained at every Judgment_Call.
            for column, function in enumerate(functions_of(kind)):
                assert all(name in bundle.threshold_names() for name in function.thresholds) or set(labels.votes[:, column].tolist()) == {ABSTAIN}
    assert any(len(labels) for labels in state.weak.values())
    # Some function voted at a labeled validation-split example, and one that could not vote has no measured accuracy.
    assert any(entry["measured_acc"] is not None for entry in functions.values()) and functions["key_set_jaccard"]["measured_acc"] is None
    stored = [kind for kind in JUDGMENT_CLASSES if f"dm.{kind}.weak" in held.artifacts]
    for kind in stored:
        weak, synthetic = bundle.decision_model(kind, "synthetic+weak"), bundle.decision_model(kind)
        assert weak.trained_with == "synthetic+weak" and weak is bundle.decision_model(kind, "weak") and synthetic.trained_with == "synthetic"
        # Both are measured on the validation-split examples alone, the same ones.
        assert held.metrics[f"dm.{kind}.weak"]["n_val"] == held.metrics[f"dm.{kind}.synthetic"]["n_val"] == len(state.examples.kinds[kind].part(VAL))


def test_a_training_run_without_weak_supervision_reads_nothing_and_omits_its_artifacts(tmp_path: Path, monkeypatch) -> None:
    inputs(tmp_path)
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(trainer, "read_unlabeled", lambda *_: pytest.fail("the manifest was read"))
    held = manifest_of(tmp_path / "out" / Trainer().run(small(weak_supervision__unlabeled_manifest="nowhere.json"), tmp_path / "out"))
    assert (held.unlabeled_collections, held.ws_excluded, held.ws_removed_docs) == ([], [], 0)
    omitted = {one["artifact"]: one["reason"] for one in held.omitted_artifacts}
    assert all(omitted[name] == TECHNIQUE_OFF for name in (*LABELING, *(f"label_model.{kind}" for kind in JUDGMENT_CLASSES), *(f"dm.{kind}.weak" for kind in JUDGMENT_CLASSES)))
    assert (held.labeling_functions, held.ws_examples) == ([], {})


def test_the_technique_switched_off_disables_weak_supervision_in_a_training_run() -> None:
    table = {"weak_supervision.enabled": True, "weak_supervision.unlabeled_manifest": "u.json", "weak_supervision.real_datasets_manifest": "r.json"}
    assert TrainingConfig({**NEEDED, **table}).weak_supervision
    assert not TrainingConfig({**NEEDED, **table, "techniques.decide.weak_supervision": False}).weak_supervision
    assert not TrainingConfig(NEEDED).weak_supervision  # on in the table `techniques` by default, and not enabled here


# --- the weakly supervised Decision_Model (49.6) ---------------------------------------------------


def test_the_weak_examples_join_the_training_split_alone_at_their_weights(monkeypatch) -> None:
    kind = "tuple_or_list"
    width = feature_spec()["entries"][kind]["dimension"]
    rows = np.zeros((8, width))
    rows[:, 0] = [0, 1, 0, 1, 0, 1, 0, 1]
    held = KindExamples(kind, rows, ("tuple", "list") * 4, (TRAIN,) * 4 + (VAL,) * 4, ("s",) * 8, (0,) * 8)
    weak = decision_models.WeakExamples(np.full((3, width), 2.0), np.array([1, 1, 0]), np.array([0.9, 0.6, 0.75]))
    seen: list[tuple[Any, ...]] = []

    class Stub:
        def __init__(self, **settings: Any) -> None:
            self.settings = settings

        def fit(self, x: np.ndarray, y: np.ndarray, sample_weight: np.ndarray | None = None) -> Stub:
            seen.append((self.settings, x.tolist(), y.tolist(), None if sample_weight is None else sample_weight.tolist()))
            return self

    monkeypatch.setattr(decision_models, "HistGradientBoostingClassifier", Stub)
    plain, joined = decision_models.train_decision_model(kind, held, 4), decision_models.train_decision_model(kind, held, 4, weak)
    assert (plain.trained_with, plain.artifact, joined.trained_with, joined.artifact) == ("synthetic", f"dm.{kind}.synthetic", "synthetic+weak", f"dm.{kind}.weak")
    (settings, x, y, weights), (again, x2, y2, weights2) = seen
    assert settings == again and weights is None and (x, y) == (rows[:4].tolist(), [0, 1, 0, 1])  # the same estimator and seed
    assert x2 == [*rows[:4].tolist(), *weak.features.tolist()] and y2 == [0, 1, 0, 1, 1, 1, 0] and weights2 == [1.0, 1.0, 1.0, 1.0, 0.9, 0.6, 0.75]

    # What is asked of the examples is asked of both together, and the counts are theirs.
    one_class = KindExamples(kind, rows, ("tuple",) * 8, held.splits, held.schema_ids, held.collections)
    assert isinstance(decision_models.train_decision_model(kind, one_class, 4, weak), decision_models.DecisionModel)
    omitted = decision_models.train_decision_model(kind, one_class, 4, decision_models.WeakExamples(weak.features[2:], weak.targets[2:], weak.weights[2:]))
    assert (omitted.artifact, omitted.reason, omitted.class_counts) == (f"dm.{kind}.weak", decision_models.ONE_CLASS, {"tuple": 5, "list": 0})
    with pytest.raises(ValueError, match="weak examples"):
        decision_models.train_decision_model(kind, held, 4, decision_models.WeakExamples(np.zeros((2, width + 1)), np.array([0, 1]), np.array([1.0, 1.0])))


def test_a_weak_model_is_calibrated_and_omitted_under_its_own_name() -> None:
    kind = "tuple_or_list"
    rows = np.zeros((80, feature_spec()["entries"][kind]["dimension"]))
    rows[:, 0] = np.tile([1.0, 30.0], 40)
    held = KindExamples(kind, rows, ("tuple", "list") * 40, (TRAIN,) * 40 + (VAL,) * 40, ("s",) * 80, (0,) * 80)
    weak = decision_models.WeakExamples(rows[:6], np.array([0, 1] * 3), np.full(6, 0.8))
    model = decision_models.train_decision_model(kind, held, 0, weak)
    found = decision_models.calibrate(model, held.part(VAL))
    assert found.trained_with == "synthetic+weak" and found.predict_proba(rows[40:42]).argmax(axis=1).tolist() == [0, 1]
    one = KindExamples(kind, rows[:4], ("tuple",) * 4, (VAL,) * 4, ("s",) * 4, (0,) * 4)
    assert decision_models.calibrate(model, one).artifact == f"dm.{kind}.weak"


# --- the statistics of the Labeling_Functions (49.7) -----------------------------------------------


def test_the_statistics_of_small_vote_matrices() -> None:
    votes = np.array([[0, 0, ABSTAIN], [0, 1, ABSTAIN], [1, ABSTAIN, ABSTAIN], [ABSTAIN, 1, ABSTAIN], [1, 0, ABSTAIN]])
    val_votes, val_targets = np.array([[0, ABSTAIN, ABSTAIN], [1, 1, ABSTAIN], [1, ABSTAIN, ABSTAIN], [0, 0, ABSTAIN]]), np.array([0, 0, 1, 0])
    first, second, silent = labeling_statistics(STUBS, votes, [0.9, 0.6, 0.5], val_votes, val_targets)
    assert first == {"id": "stub0", "kind": KIND, "source": "a stub", "coverage": 0.8, "conflict": 0.5, "est_acc": 0.9, "measured_acc": 0.75}
    assert (second["coverage"], second["conflict"], second["est_acc"], second["measured_acc"]) == (0.8, 0.5, 0.6, 0.5)
    # One that never votes covers nothing, and neither rate is defined for it.
    assert (silent["coverage"], silent["conflict"], silent["est_acc"], silent["measured_acc"]) == (0.0, None, 0.5, None)

    # No Judgment_Call recorded: no coverage, no conflict rate, and no label model to estimate with.
    for entry in labeling_statistics(STUBS, None, None, val_votes, val_targets):
        assert (entry["coverage"], entry["conflict"], entry["est_acc"]) == (None, None, None)
    for entry in labeling_statistics(STUBS, votes, None, np.zeros((0, 3)), np.zeros(0)):
        assert entry["measured_acc"] is None and entry["est_acc"] is None and entry["coverage"] is not None
    alone = labeling_statistics(STUBS[:1], votes[:, :1], [0.7], val_votes[:, :1], val_targets)
    assert alone[0]["conflict"] == 0.0  # no other function to differ from
