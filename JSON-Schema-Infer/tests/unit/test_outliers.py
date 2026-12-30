"""The Outlier_Detector (task 48): document features, the two score Techniques, the flags, and the exception steps."""

from __future__ import annotations

import dataclasses
import itertools
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import VAL
from jsinfer.config import thresholds
from jsinfer.config.resources import EXCEPTIONS_MAX_FORMS, OUTLIERS_HASH_DIMS
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ROOT
from jsinfer.core.report import InferenceError, ReportBuilder
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.io.load import load_schema
from jsinfer.learn.fitting import OBJECTIVES, ThresholdRecord, fit_thresholds
from jsinfer.learn.synth import Distribution, GeneratorConfig, SyntheticGenerator
from jsinfer.learn.trainer import oracle_configuration
from jsinfer.pipeline.infer import ValueSource, infer, run_pipeline
from jsinfer.robust.outliers import (
    ALL_FLAGGED, EXCEPTION_KIND, EXCEPTIONS, IFOREST_SCORE, ISOLATION_FOREST, KIND, LOF, LOF_NEIGHBORS, LOF_SCORE, N_SUMMARIES, OutlierDetector,
    abandon, apply_document_flags, canonical_order, document_features, flagged_documents, robust_z,
)  # fmt: skip
from jsinfer.structure.variants import FLAG_FORM, form_exceptions
from jsinfer.values.inferrer import ValueInferrer, decide_type_exception
from tests.conftest import write_bundle

_numbers = itertools.count()
VALUES, DEPTH, MEMBERS, ARRAYS, MEAN_RARITY, MAX_RARITY, Z_NUMBER, Z_LENGTH = range(-N_SUMMARIES, 0)


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


@pytest.fixture
def ctx_of(make_ctx, tmp_path: Path):  # noqa: ANN001, ANN201
    """``ctx_of(held, *off, **settings)``: a context whose bundle holds the Learned_Thresholds ``held``."""

    def build(held: dict[str, Any] | None = None, *off: str, **settings: Any) -> Any:
        values = {name: {"value": value} for name, value in (held or {}).items()}
        config = RunConfiguration.resolve({**{f"techniques.{name}": False for name in off}, **{name.replace("__", "."): value for name, value in settings.items()}})
        return make_ctx(config, bundle=write_bundle(tmp_path / f"bundle-{next(_numbers)}", thresholds=values))

    return build


BOTH = {IFOREST_SCORE: 0.6, LOF_SCORE: 2.0, LOF_NEIGHBORS: 5}


def entries(ctx: Any, section: str, kind: str | None = None) -> list[dict[str, Any]]:
    held = ctx.report.build()[section]
    held = held["items"] if section == "outliers" else held
    return [entry for entry in held if kind is None or entry["kind"] == kind]


# --- features (48.1) ------------------------------------------------------------------------------


def plain(n: int = 40) -> list[Any]:
    return [{"id": index, "name": f"n{index % 7}", "tags": ["a", "b"]} for index in range(n)]


def test_a_document_with_a_unique_key_has_buckets_of_its_own(ctx_of) -> None:
    documents = [*plain(), {"id": 3, "name": "n3", "tags": ["a", "b"], "surprise": 1}]
    features = document_features(build_store(documents, 3), ctx_of())
    dims = features.shape[1] - N_SUMMARIES
    assert dims == 256  # noqa: PLR2004
    assert (features[:-1, :dims] == features[0, :dims]).all()
    assert features[-1, :dims].sum() == features[0, :dims].sum() + 2  # the key path, and the path with its type
    assert features[-1, MEMBERS] > features[0, MEMBERS]


def test_a_rare_type_at_a_common_path_is_rare(ctx_of) -> None:
    documents = [*plain(), {"id": "three", "name": "n3", "tags": ["a", "b"]}]
    features = document_features(build_store(documents, 3), ctx_of())
    assert features[-1, MAX_RARITY] == pytest.approx(np.log2(41))
    assert features[:-1, MAX_RARITY].max() < 0.1  # noqa: PLR2004
    assert features[-1, MEAN_RARITY] > features[:-1, MEAN_RARITY].max()


def test_an_extreme_number_and_an_extreme_length_stand_out(ctx_of) -> None:
    documents = [*plain(), {"id": 10**9, "name": "n3", "tags": ["a", "b"]}, {"id": 5, "name": "n" * 500, "tags": ["a", "b"]}]
    features = document_features(build_store(documents, 3), ctx_of())
    assert features[:, Z_NUMBER].argmax() == 40 and features[:, Z_LENGTH].argmax() == 41  # noqa: PLR2004
    assert features[40, Z_NUMBER] > 4 * features[:40, Z_NUMBER].max()
    assert (features[:, [VALUES, DEPTH, ARRAYS]] == features[0, [VALUES, DEPTH, ARRAYS]]).all()


def test_robust_z() -> None:
    found = robust_z(np.array([1.0, 2.0, 3.0, 4.0, 100.0, 7.0, 7.0]), np.array([0, 0, 0, 0, 0, 1, 1]))
    assert found[4] == pytest.approx(97.0 / 1.4826) and found[2] == 0 and found[5:].tolist() == [0.0, 0.0]
    # Where the median absolute deviation is 0 the mean one stands in.
    assert robust_z(np.array([5.0, 5.0, 5.0, 9.0]), np.zeros(4, dtype=np.int64))[3] == pytest.approx(4.0 / (1.2533 * 1.0))


def test_a_permuted_collection_has_the_same_features_and_scores(ctx_of) -> None:
    documents = [*plain(30), {"id": "x", "other": [1, 2, {"deep": None}]}, {"id": 4.5, "name": "n" * 40, "tags": []}]
    order = np.random.default_rng(3).permutation(len(documents))
    ctx = ctx_of(BOTH)
    first, second = build_store(documents, 3), build_store([documents[index] for index in order], 3)
    assert (document_features(first, ctx)[order] == document_features(second, ctx)).all()
    one, other = OutlierDetector().document_scores(first, ctx), OutlierDetector().document_scores(second, ctx_of(BOTH))
    assert set(one) == {ISOLATION_FOREST, LOF}
    for technique in one:
        assert (one[technique][order] == other[technique]).all()
    rows = document_features(first, ctx)
    assert (rows[canonical_order(rows)] == np.array(sorted(rows.tolist()))).all()


def test_the_number_of_buckets_is_a_resource_parameter(ctx_of) -> None:
    assert document_features(build_store(plain(5), 3), ctx_of(outliers__hash_dims=16)).shape == (5, 16 + N_SUMMARIES)
    assert OUTLIERS_HASH_DIMS == "outliers.hash_dims"


# --- scores and flags (48.2) ----------------------------------------------------------------------


def test_the_scores_put_a_corrupt_document_first(ctx_of) -> None:
    documents = [*plain(60), {"zzz": [[1, 2], [3]], "yyy": {"a": {"b": {"c": 1}}}, "id": "none"}]
    detector, ctx = OutlierDetector(), ctx_of(BOTH, sample__lof=20)
    scores = detector.document_scores(build_store(documents, 3), ctx)
    for technique in (ISOLATION_FOREST, LOF):
        assert scores[technique].argmax() == 60  # noqa: PLR2004
    assert detector.samples == {ISOLATION_FOREST: {"sampled": 61, "total": 61}, LOF: {"sampled": 20, "total": 61}}


def test_a_sample_of_one_document_gives_every_document_the_factor_of_an_inlier(ctx_of) -> None:
    detector, ctx = OutlierDetector(), ctx_of(BOTH, sample__lof=1)
    scores = detector.document_scores(build_store([*plain(5), {"zzz": [[1]]}], 3), ctx)
    assert scores[LOF].tolist() == [1.0] * 6 and detector.samples[LOF] == {"sampled": 1, "total": 6}


def test_a_score_flags_only_strictly_above_the_threshold(ctx_of) -> None:
    detector, ctx = OutlierDetector(), ctx_of(BOTH)
    flags = detector.flags_from_scores({ISOLATION_FOREST: np.array([0.6, 0.61, 0.1]), LOF: np.array([2.0, 1.0, 1.0])}, ctx)
    assert flags.documents().tolist() == [1]
    assert detector.reasons == {1: [{"technique": ISOLATION_FOREST, "score": 0.61, "threshold": 0.6}]}
    (entry,) = entries(ctx, "decisions", KIND)
    assert (entry["path"], entry["method"], entry["selected"]) == ("$", "priority", "flagged")
    assert entry["details"]["techniques"][LOF]["flagged"] == 0 and entry["details"]["flagged"] == 1


def test_one_firing_technique_is_enough_and_both_are_named(ctx_of) -> None:
    detector, ctx = OutlierDetector(), ctx_of(BOTH)
    flags = detector.flags_from_scores({ISOLATION_FOREST: np.array([0.9, 0.2, 0.7]), LOF: np.array([1.0, 1.0, 9.0])}, ctx)
    assert flags.documents().tolist() == [0, 2]
    assert [reason["technique"] for reason in detector.reasons[2]] == [ISOLATION_FOREST, LOF] and len(detector.reasons[0]) == 1
    assert apply_document_flags(detector, flags, 3, ctx)
    assert [(entry["document"], entry["path"], entry["pointer"], entry["loosened"]) for entry in entries(ctx, "outliers")] == [(0, "$", "", []), (2, "$", "", [])]
    assert entries(ctx, "outliers")[1]["techniques"] == [
        {"technique": ISOLATION_FOREST, "score": 0.7, "threshold": 0.6}, {"technique": LOF, "score": 9.0, "threshold": 2.0},
    ]  # fmt: skip
    assert ctx.flags.documents().tolist() == [0, 2]


def test_one_enabled_technique_scores_alone(ctx_of) -> None:
    store = build_store(plain(20), 3)
    assert set(OutlierDetector().document_scores(store, ctx_of(BOTH, LOF))) == {ISOLATION_FOREST}
    assert set(OutlierDetector().document_scores(store, ctx_of(BOTH, ISOLATION_FOREST))) == {LOF}


def test_a_missing_threshold_leaves_the_technique_out(ctx_of) -> None:
    ctx = ctx_of({IFOREST_SCORE: 0.6, LOF_SCORE: 2.0})  # no `lof.n_neighbors`
    detector = OutlierDetector()
    scores = detector.document_scores(build_store(plain(20), 3), ctx)
    assert set(scores) == {ISOLATION_FOREST}
    assert [(held["name"], held["technique"], held["reason"]) for held in ctx.report.build()["substitutions"] if held["technique"] == LOF] == [
        (LOF_NEIGHBORS, LOF, "missing"),
    ]  # fmt: skip
    none = ctx_of()
    assert OutlierDetector().document_scores(build_store(plain(20), 3), none) == {}
    assert not len(OutlierDetector().flags_from_scores({}, none).documents())
    (entry,) = entries(none, "decisions", KIND)
    assert (entry["method"], entry["selected"], entry["details"]["fallback"]["technique"]) == ("fallback", "not_flagged", ISOLATION_FOREST)


def test_every_document_flagged_is_abandoned(ctx_of) -> None:
    detector, ctx = OutlierDetector(), ctx_of(BOTH)
    flags = detector.flags_from_scores({ISOLATION_FOREST: np.array([0.9, 0.9, 0.7])}, ctx)
    assert not apply_document_flags(detector, flags, 3, ctx)
    assert not len(ctx.flags.documents())
    assert ctx.report.build()["outliers"] == {"items": [], "abandoned": ALL_FLAGGED, "discarded": 3}


def test_the_three_thresholds_are_fitted_on_generated_collections() -> None:
    schema = {
        "type": "object", "required": ["id", "name", "at"], "additionalProperties": False,
        "properties": {"id": {"type": "integer", "minimum": 0, "maximum": 1000}, "name": {"enum": ["a", "b", "c"]}, "at": {"type": "array", "items": {"type": "boolean"}, "maxItems": 2}},
    }  # fmt: skip
    cfg = GeneratorConfig(size=Distribution("constant", {"value": 120}))
    held = [dataclasses.replace(SyntheticGenerator().collection(load_schema(canonical_bytes(schema)), "o", 0, cfg, 0), split=VAL)]
    config = oracle_configuration(0)
    names = [IFOREST_SCORE, LOF_NEIGHBORS, LOF_SCORE]
    found = fit_thresholds(held, config, "data", names)
    for name in names:
        record = found[name]
        assert isinstance(record, ThresholdRecord) and record.objective == thresholds.OUTLIER_FLAG_F1 and record.n_examples == 1, name
        assert record.objective_value > 0, name
    assert found == fit_thresholds(held, config, "data", names)
    assert found[LOF_NEIGHBORS].value in {1, 1000, *thresholds.LOF_NEIGHBORS_GRID}
    (example,) = OBJECTIVES[thresholds.OUTLIER_FLAG_F1][1](held, config, "data")
    assert example.truth.corrupt.sum() == 12 and len(example.truth.corrupt) == 132  # noqa: PLR2004


# --- structural forms (48.5) ----------------------------------------------------------------------


def records(n: int) -> list[Any]:
    return [{"id": index, "name": f"n{index % 50}"} for index in range(n)]


def test_one_malformed_object_among_thousands_is_flagged(ctx_of) -> None:
    ctx = ctx_of()
    objects = view([*records(3000), {f"unexpected{index}": index for index in range(12)}])
    kept = form_exceptions(objects, ctx)
    assert len(kept) == 3000 and kept.is_current() and not objects.is_current()  # noqa: PLR2004
    (entry,) = entries(ctx, "outliers")
    assert (entry["kind"], entry["path"], entry["document"], entry["pointer"], entry["loosened"]) == ("value", "$", 3000, "", [])
    assert entry["variant"]["objects"] == 1 and len(entry["variant"]["form"]) == 12  # noqa: PLR2004
    (technique,) = entry["techniques"]
    assert technique["technique"] == EXCEPTIONS and technique["description_length"] < technique["compared_with"]
    (decision,) = entries(ctx, "decisions", EXCEPTION_KIND)
    assert (decision["method"], decision["selected"], decision["details"]["step"]) == ("mdl", FLAG_FORM, "form")
    assert set(decision["details"]["lengths"]) == {"merged", "variant"}


def test_a_form_of_a_tenth_of_the_objects_is_kept(ctx_of) -> None:
    assert form_exceptions(view([*records(900), *({"code": f"c{index}", "flag": True} for index in range(100))]), ctx_of()) is not None
    ctx = ctx_of(exceptions__max_share=0.2)  # by default a tenth of the objects is more than a candidate may set aside
    objects = view([*records(900), *({"code": f"c{index}", "flag": True} for index in range(100))])
    assert form_exceptions(objects, ctx) is objects
    (decision,) = entries(ctx, "decisions", EXCEPTION_KIND)
    assert decision["selected"] == "widen" and decision["details"]["kept_as"] == "variant" and not entries(ctx, "outliers")
    result = infer([*records(900), *({"code": f"c{index}", "flag": True} for index in range(100))])
    assert len(result.document["oneOf"]) == 2 and result.report["outliers"] == {"items": []}  # noqa: PLR2004 - closed and disjoint (5.5)


def test_a_tie_keeps_the_form(ctx_of, monkeypatch) -> None:
    from jsinfer.structure import variants

    ctx = ctx_of(exceptions__max_share=0.5)
    monkeypatch.setattr(variants, "universal_bits", lambda rows: 0.0)
    monkeypatch.setattr(variants, "_SPLIT_OVERHEAD", -variants.LN0(2))
    objects = view([*records(50), {"id": 1}])
    # With these two the flag candidate and the form's own Variant differ by the form's own schema, which a third stub removes.
    score = ctx.scorer.score
    monkeypatch.setattr(ctx.scorer, "score", lambda node, rows, **given: dataclasses.replace(score(node, rows, **given), model_bits=0.0, data_bits=0.0) if len(rows) == 1 else score(node, rows, **given))
    assert form_exceptions(objects, ctx) is objects
    (decision,) = entries(ctx, "decisions", EXCEPTION_KIND)
    lengths = {held["outcome"]: held["score"] for held in decision["candidates"]}
    assert decision["selected"] == "widen" and lengths["widen"] <= lengths[FLAG_FORM]


def test_the_form_step_has_a_cap_and_never_takes_the_last_form(ctx_of) -> None:
    ctx = ctx_of(exceptions__max_forms=1)
    odd = [{f"unexpected{index}": index for index in range(12)}, {f"another{index}": [index] for index in range(12)}]
    kept = form_exceptions(view([*records(3000), *odd]), ctx)
    assert len(kept) == 3001 and len(entries(ctx, "decisions", EXCEPTION_KIND)) == 1  # noqa: PLR2004
    assert entries(ctx, "decisions", EXCEPTION_KIND)[0]["details"]["cap_reached"] is True
    assert ctx.resources.value(EXCEPTIONS_MAX_FORMS) == 1
    same = ctx_of()
    assert form_exceptions(view(records(40)), same) is not None and not entries(same, "decisions", EXCEPTION_KIND)  # one form: nothing to decide


def test_the_disabled_technique_records_its_fallback(ctx_of) -> None:
    ctx = ctx_of(None, EXCEPTIONS)
    objects = view([*records(3000), {f"unexpected{index}": index for index in range(12)}])
    assert form_exceptions(objects, ctx) is objects
    mixed = view([*range(10_000), "oops"])
    assert decide_type_exception(mixed, ctx) is mixed
    found = entries(ctx, "decisions", EXCEPTION_KIND)
    assert [(entry["method"], entry["selected"], entry["details"]["step"], entry["details"]["fallback"]["technique"]) for entry in found] == [
        ("fallback", "widen", "form", EXCEPTIONS), ("fallback", "widen", "type", EXCEPTIONS),
    ]  # fmt: skip
    assert not entries(ctx, "outliers") and not ctx.flags.n_items()


# --- values (48.4) --------------------------------------------------------------------------------


def test_integers_and_numbers_are_one_kind(ctx_of) -> None:
    ctx = ctx_of()
    mixed = view([*range(1000), 2.5])
    assert decide_type_exception(mixed, ctx) is mixed and not entries(ctx, "decisions", EXCEPTION_KIND)
    half = view([1, 2, "a", "b"])
    assert decide_type_exception(half, ctx) is half and not entries(ctx, "decisions", EXCEPTION_KIND)  # no kind is held by few enough


def test_a_candidate_sets_aside_at_most_the_share(ctx_of) -> None:
    # Three arrays among twenty values are cheaper as exceptions than as a type of the Path: the share keeps them.
    documents = [*({"a": index, "b": f"s{index}"} for index in range(12)), *([index] for index in range(3)), *(f"s{index}" for index in range(5))]
    ctx = ctx_of()
    mixed = view(documents)
    assert decide_type_exception(mixed, ctx) is mixed and not entries(ctx, "decisions", EXCEPTION_KIND)
    assert [held["value"] for held in ctx.report.build()["resources"] if held["name"] == "exceptions.max_share"] == [0.01]
    loose = ctx_of(exceptions__max_share=0.2)
    kept = decide_type_exception(view(documents), loose)
    assert len(kept) == 17 and [entry["document"] for entry in entries(loose, "outliers")] == [12, 13, 14]  # noqa: PLR2004


def test_the_bound_candidate_sets_the_extreme_number_aside(ctx_of) -> None:
    ctx = ctx_of()
    values = [index % 100 for index in range(20_000)] + [10**12]
    found = ValueInferrer().infer_scalar(view(values), ctx)
    assert found.flagged and found.node.kw["maximum"] == 99 and found.node.kw["minimum"] == 0  # noqa: PLR2004
    (entry,) = entries(ctx, "outliers")
    assert (entry["document"], entry["loosened"], entry["techniques"][0]["technique"]) == (20_000, ["maximum"], EXCEPTIONS)
    assert found.records["maximum"].support.total == 20_000 and found.records["type"].support.total == 20_000  # noqa: PLR2004
    off = ctx_of(None, EXCEPTIONS)
    assert not ValueInferrer().infer_scalar(view(values), off).flagged and not entries(off, "outliers")


def test_a_value_set_aside_leaves_its_key_required(tmp_path: Path) -> None:
    # 9.2: the object holds the key. One extreme age among 300 made `age` optional.
    documents = [{"id": number, "age": 20 + number % 60} for number in range(300)]
    documents[150]["age"] = 10**9
    bundle = write_bundle(tmp_path / "plain")
    result = run_pipeline(ValueSource(documents), RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1}))
    assert result.document["required"] == ["age", "id"]
    assert (result.document["properties"]["age"]["minimum"], result.document["properties"]["age"]["maximum"]) == (20, 79)
    (entry,) = result.report.to_json()["outliers"]["items"]
    assert (entry["path"], entry["document"], entry["loosened"]) == ("$.age", 150, ["maximum"])
    off = RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, f"techniques.{EXCEPTIONS}": False})
    assert run_pipeline(ValueSource(documents), off).document["required"] == ["age", "id"]


def test_a_flag_without_a_report_entry_fails_the_run(tmp_path: Path, monkeypatch) -> None:  # noqa: ANN001
    # 17.5, checked at the end of the walk: here the entries are thrown away while the flags stay.
    monkeypatch.setattr(ReportBuilder, "outlier", lambda self, kind, path, body: None)
    documents = [{"id": number, "age": 20 + number % 60} for number in range(300)]
    documents[150]["age"] = 10**9
    config = RunConfiguration.resolve({"model_bundle": str(write_bundle(tmp_path / "plain")), "workers": 1})
    with pytest.raises(InferenceError, match="Flagged_Documents and the documents of the report's outlier entries differ"):
        run_pipeline(ValueSource(documents), config)


# --- abandonment after the walk (48.6) ------------------------------------------------------------


def test_abandon_discards_every_flag(ctx_of) -> None:
    ctx = ctx_of()
    store = build_store([*range(10_000), "oops"], 3)
    kept = decide_type_exception(root_view(store, ctx.flags), ctx)
    assert len(kept) == 10_000 and flagged_documents(store, ctx.flags) == {10_000}  # noqa: PLR2004
    old = ctx.flags
    assert abandon(ctx) == 1
    assert ctx.flags is not old and not ctx.flags.n_items() and ctx.exceptions_off
    assert ctx.report.build()["outliers"] == {"items": [], "abandoned": ALL_FLAGGED, "discarded": 1}
    again = root_view(store, ctx.flags)
    assert decide_type_exception(again, ctx) is again  # no candidate that rejects rows from here on, and no fallback entry either
    assert len(entries(ctx, "decisions", EXCEPTION_KIND)) == 1
    assert ROOT == ()
