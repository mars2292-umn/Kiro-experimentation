"""The inference context and which Techniques are in effect (tasks 20.1 and 20.2)."""

from __future__ import annotations

import io
from pathlib import Path
from typing import Any

import joblib
import numpy as np
import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import ThresholdSpec
from jsinfer.decide import context
from jsinfer.decide.context import DISABLED, MISSING_MODEL, MISSING_THRESHOLD, Ctx, InferenceContext
from jsinfer.decide.engine import DecisionEngine
from jsinfer.learn.bundle import CORPUS_INDEX, SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING, ModelBundle
from jsinfer.mdl.scorer import MDLScorer
from tests.conftest import write_bundle
from tests.strategies import MDL_OFF

LIMIT = "test.bound_ratio"


class Model:
    """A stub Decision_Model."""

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([[0.5, 0.5]])


def pickled(value: object) -> bytes:
    buffer = io.BytesIO()
    joblib.dump(value, buffer)
    return buffer.getvalue()


def off(*ids: str) -> RunConfiguration:
    return RunConfiguration.resolve({f"techniques.{id}": False for id in ids})


def substitutions(ctx: InferenceContext) -> list[tuple[str, str, str, str, str]]:
    return [(e["name"], e["technique"], e["kind"], e["reason"], e["fallback"]) for e in ctx.report.build()["substitutions"]]


@pytest.fixture
def bound_threshold(monkeypatch: pytest.MonkeyPatch) -> None:
    """A test-only Learned_Threshold that `values.bounds` reads at `bound`."""
    monkeypatch.setattr(thresholds, "THRESHOLDS", {})
    thresholds.register(ThresholdSpec(LIMIT, "values.bounds", "bound", "f1", (0.0, 1.0)))


# --- 20.1 the context ----------------------------------------------------------------------------


def test_make_ctx_without_arguments_uses_the_defaults_and_the_empty_bundle(make_ctx, empty_bundle) -> None:
    ctx = make_ctx()
    assert Ctx is InferenceContext and isinstance(ctx, InferenceContext)
    assert ctx.config == RunConfiguration() and ctx.registry is registry and ctx.bundle.bundle_id == empty_bundle.name
    assert isinstance(ctx.scorer, MDLScorer) and isinstance(ctx.engine, DecisionEngine) and ctx.engine.ctx is ctx
    assert ctx.scorer.validator is ctx.validator
    assert ctx.thresholds is not None and ctx.resources is not None and callable(ctx.in_effect)
    assert ctx.enabled("decide.mdl") and ctx.enabled("values.bounds") and not ctx.enabled("robust.change_point")
    assert ctx.rng("sample", "a").integers(1 << 30) == ctx.rng("sample", "a").integers(1 << 30)
    assert ctx.rng("sample", "a").integers(1 << 30) != ctx.rng("sample", "b").integers(1 << 30)
    assert ctx.report.build()["decisions"] == [] and ctx.report.build()["substitutions"] == []


def test_make_ctx_with_a_configuration_and_a_bundle(make_ctx, tmp_path: Path) -> None:
    config = RunConfiguration.resolve({"seed": 9, **MDL_OFF})
    directory = write_bundle(tmp_path / "other", bundle_id="other")
    for bundle in (directory, ModelBundle.open(directory)):
        ctx = make_ctx(config, bundle)
        assert ctx.config is config and ctx.bundle.bundle_id == "other" and not ctx.enabled("decide.mdl")
    assert make_ctx(config).rng("x").integers(1 << 30) != make_ctx().rng("x").integers(1 << 30)


def test_stub_models_stand_in_for_the_bundles(empty_bundle, make_ctx) -> None:
    model = Model()
    ctx = make_ctx(models={"dm.record_or_map.synthetic": model})
    assert ctx.bundle.decision_model("record_or_map") is model and not ctx.bundle.decision_model("record_or_map", "weak")
    assert not ctx.bundle.decision_model("tuple_or_list") and ctx.bundle.bundle_id == empty_bundle.name


# --- 20.2 in effect ------------------------------------------------------------------------------


def test_an_enabled_technique_with_nothing_missing_is_in_effect(make_ctx, all_techniques) -> None:
    ctx = make_ctx()
    assert ctx.in_effect("values.bounds", "bound") == (True, None)
    assert ctx.in_effect("decide.mdl", "record_or_map") == (True, None)
    assert substitutions(ctx) == []


def test_a_disabled_technique_is_not_in_effect(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off("values.bounds"))
    assert ctx.in_effect("values.bounds", "bound") == (False, DISABLED)
    assert make_ctx().in_effect("values.format", "string_constraint") == (True, None)
    assert substitutions(ctx) == []


def test_without_the_registry_change_an_unimplemented_technique_is_disabled(make_ctx) -> None:
    assert make_ctx().in_effect("robust.change_point", "version_split") == (False, DISABLED)


def test_a_closed_serving_gate_reads_as_disabled(make_ctx, all_techniques) -> None:
    models = {"dm.closed_or_open_enum.synthetic": Model()}
    assert make_ctx(models=models).in_effect("decide.dm_closed_enum", "closed_or_open_enum") == (True, None)
    gated = make_ctx(off("values.enum_estimation"), models=models)
    assert gated.in_effect("decide.dm_closed_enum", "closed_or_open_enum") == (False, DISABLED)
    assert substitutions(gated) == []


@pytest.mark.parametrize(("stored", "reason"), [(None, "missing"), (7.5, "invalid")])
def test_a_technique_without_its_threshold_is_not_in_effect(make_ctx, all_techniques, bound_threshold, tmp_path: Path, stored: Any, reason: str) -> None:
    held = {} if stored is None else {LIMIT: {"value": stored}}
    ctx = make_ctx(bundle=write_bundle(tmp_path / "b", thresholds=held))
    assert ctx.in_effect("values.bounds", "bound") == (False, MISSING_THRESHOLD)
    # `bound` has one serving Technique, so the Fallback_Behavior is what resolves it.
    assert substitutions(ctx) == [(LIMIT, "values.bounds", "bound", reason, "omit")]
    assert ctx.report.build()["thresholds"] == []  # checking is not reading


def test_a_valid_threshold_keeps_the_technique_in_effect(make_ctx, all_techniques, bound_threshold, tmp_path: Path) -> None:
    ctx = make_ctx(bundle=write_bundle(tmp_path / "b", thresholds={LIMIT: {"value": 0.25}}))
    assert ctx.in_effect("values.bounds", "bound") == (True, None)
    assert substitutions(ctx) == [] and ctx.report.build()["thresholds"] == []


def test_each_source_is_asked_once_and_one_substitution_is_written(make_ctx, all_techniques, bound_threshold, monkeypatch: pytest.MonkeyPatch) -> None:
    ctx = make_ctx()
    asked: list[tuple[str, str]] = []
    real = ctx.thresholds.in_effect
    monkeypatch.setattr(ctx.thresholds, "in_effect", lambda technique, kind, *rest: asked.append((technique, kind)) or real(technique, kind, *rest))
    answers = [ctx.in_effect("values.bounds", "bound") for _ in range(3)]
    assert answers == [(False, MISSING_THRESHOLD)] * 3 and asked == [("values.bounds", "bound")]
    assert len(substitutions(ctx)) == 1
    written: list[tuple[Any, ...]] = []
    monkeypatch.setattr(context, "record_substitution", lambda report, *rest: written.append(rest))
    assert [ctx.in_effect("decide.dm_tuple_list", "tuple_or_list") for _ in range(3)] == [(False, MISSING_MODEL)] * 3
    assert written == [("dm.tuple_or_list.synthetic", "decide.dm_tuple_list", "tuple_or_list", "missing", "decide.mdl")]


def test_a_decision_model_technique_needs_its_model(make_ctx, all_techniques) -> None:
    ctx = make_ctx(models={"dm.record_or_map.synthetic": Model(), "dm.merge_or_split.weak": Model()})
    assert ctx.in_effect("decide.dm_record_map", "record_or_map") == (True, None)
    assert ctx.in_effect("decide.dm_merge_split", "merge_or_split") == (True, None)  # the weakly supervised one serves
    assert ctx.in_effect("decide.dm_closed_record", "closed_or_open_record") == (False, MISSING_MODEL)
    assert substitutions(ctx) == [("dm.closed_or_open_record.synthetic", "decide.dm_closed_record", "closed_or_open_record", "missing", "decide.mdl")]


def test_a_weak_model_does_not_serve_while_weak_supervision_is_off(make_ctx, all_techniques) -> None:
    ctx = make_ctx(off("decide.weak_supervision"), models={"dm.merge_or_split.weak": Model()})
    assert ctx.in_effect("decide.dm_merge_split", "merge_or_split") == (False, MISSING_MODEL)
    # With `decide.mdl` off as well, nothing is left but the Fallback_Behavior.
    alone = make_ctx(off("decide.mdl", "structure.hybrid_record_map"))
    assert alone.in_effect("decide.dm_merge_split", "merge_or_split") == (False, MISSING_MODEL)
    assert substitutions(alone)[0][4] == "split (keep separate)"


def test_missing_model_for_each_accessor_of_the_empty_bundle(make_ctx, all_techniques, monkeypatch: pytest.MonkeyPatch) -> None:
    ctx = make_ctx()
    assert ctx.in_effect("decide.dm_record_map", "record_or_map") == (False, MISSING_MODEL)
    # At `suggestion` the Technique reads a Learned_Threshold, which is looked at first; at `string_constraint` it reads none.
    assert ctx.in_effect("corpus.name_suggest", "string_constraint") == (False, MISSING_MODEL)
    assert ctx.in_effect("corpus.name_suggest", "suggestion") == (False, MISSING_THRESHOLD)
    # The Semantic_Type_Classifier reads a Learned_Threshold too, which the empty bundle lacks.
    assert ctx.in_effect("values.semantic_type", "string_constraint") == (False, MISSING_THRESHOLD)
    assert [(name, technique, reason) for name, technique, _, reason, _ in substitutions(ctx)] == [
        (CORPUS_INDEX, "corpus.name_suggest", "missing"),
        ("corpus.suggest_min_confidence", "corpus.name_suggest", "missing"),
        ("dm.record_or_map.synthetic", "decide.dm_record_map", "missing"),
        ("semantic.min_probability", "values.semantic_type", "missing"),
    ]


def test_the_semantic_type_classifier_needs_its_model_and_its_mapping(make_ctx, tmp_path: Path) -> None:
    """With the threshold there: the model is looked at first, then the mapping, and one substitution names what is not there."""
    held, spec = {"semantic.min_probability": {"value": 0.5}}, context.feature_spec()
    mapping, model = b'{"email": {"format": "email"}, "none": null}', pickled(["a model"])
    files = {"models/semantic_type.joblib": model, "models/semantic_mapping.json": mapping}
    names = {SEMANTIC_CLASSIFIER: "models/semantic_type.joblib", SEMANTIC_MAPPING: "models/semantic_mapping.json"}
    other = {**spec, "entries": {**spec["entries"], "semantic": {**spec["entries"]["semantic"], "version": "0"}}}
    cases = [
        ({}, {}, spec, (SEMANTIC_CLASSIFIER, "missing")),
        (files, {SEMANTIC_CLASSIFIER: names[SEMANTIC_CLASSIFIER]}, spec, (SEMANTIC_MAPPING, "missing")),
        ({**files, "models/semantic_mapping.json": b'{"email": "email"}'}, names, spec, (SEMANTIC_MAPPING, "checksum")),
        ({**files, "models/semantic_type.joblib": b"not a pickle"}, names, spec, (SEMANTIC_CLASSIFIER, "checksum")),
        (files, names, other, (SEMANTIC_CLASSIFIER, "feature-spec")),
        (files, names, spec, None),
    ]
    for number, (written, artifacts, written_spec, lacking) in enumerate(cases):
        directory = write_bundle(tmp_path / f"bundle-{number}", thresholds=held, files=written, artifacts=artifacts, feature_spec=written_spec)
        ctx = make_ctx(bundle=ModelBundle.open(directory, spec))
        if lacking is None:
            assert ctx.in_effect("values.semantic_type", "string_constraint") == (True, None) and substitutions(ctx) == []
            assert ctx.bundle.semantic_classifier() == ["a model"] and ctx.bundle.semantic_mapping() == {"email": {"format": "email"}, "none": None}
            continue
        assert ctx.in_effect("values.semantic_type", "string_constraint") == (False, MISSING_MODEL)
        # The Format detection and the Latent_Types are in effect, and resolve the Decision_Point without it.
        assert substitutions(ctx) == [(*lacking[:1], "values.semantic_type", "string_constraint", lacking[1], "values.latent_type, values.format, values.pattern")]


def test_the_five_decision_model_techniques_have_an_artifact_row() -> None:
    others = ["corpus.name_suggest", "corpus.cf_suggest", "corpus.nearest_schema", "values.semantic_type"]
    assert sorted(context.ARTIFACTS) == sorted([*others, *(id for id in registry.TECHNIQUES if id.startswith("decide.dm_"))])


def test_asking_about_a_kind_the_technique_does_not_serve_is_an_error(make_ctx) -> None:
    with pytest.raises(KeyError):
        make_ctx().in_effect("values.bounds", "record_or_map")
