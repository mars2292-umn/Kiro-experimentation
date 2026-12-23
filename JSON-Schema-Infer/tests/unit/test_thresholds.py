"""The Learned_Threshold registry and reader (task 12.9)."""

from __future__ import annotations

import dataclasses
import math
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import ThresholdListing, ThresholdReader, ThresholdSpec, list_thresholds
from jsinfer.core.report import ReportBuilder
from jsinfer.learn.bundle import ModelBundle
from tests.conftest import write_bundle

KIND = registry.decision_point_kinds()[0]
TECHNIQUE = registry.DECISION_POINTS[KIND].serving[0]
RATIO, COUNT = "test.ratio", "test.count"
FALLBACK = registry.decision_point(KIND).fallback_doc


@pytest.fixture
def registered(monkeypatch) -> None:
    """Two test-only Learned_Thresholds, and the Technique that reads them implemented and enabled."""
    monkeypatch.setattr(thresholds, "THRESHOLDS", {})
    thresholds.register(ThresholdSpec(RATIO, TECHNIQUE, KIND, "f1", (0.0, 1.0)))
    thresholds.register(ThresholdSpec(COUNT, TECHNIQUE, KIND, "ari", (1, 50), integer=True))
    spec = dataclasses.replace(registry.TECHNIQUES[TECHNIQUE], implemented=True, default_enabled=True, prerequisites=())
    monkeypatch.setattr(registry, "TECHNIQUES", {**registry.TECHNIQUES, TECHNIQUE: spec})


def reader(tmp_path: Path, values: dict[str, Any], *, enabled: bool = True) -> tuple[ThresholdReader, ReportBuilder, ModelBundle]:
    directory = write_bundle(tmp_path / f"bundle-{len(list(tmp_path.iterdir()))}", bundle_id="b-7",
                             thresholds={name: {"value": value} for name, value in values.items()})  # fmt: skip
    bundle, report = ModelBundle.open(directory), ReportBuilder()
    config = RunConfiguration.resolve({f"techniques.{TECHNIQUE}": enabled})
    return ThresholdReader(bundle, report, config), report, bundle


def test_the_registry_holds_what_the_techniques_name() -> None:
    read_in_runs = {name: held for name, held in thresholds.THRESHOLDS.items() if not held.trainer_only}
    assert sorted(read_in_runs) == [
        "cooccur.min_confidence", "cooccur.min_support", "corpus.suggest_min_confidence", "dbscan.eps", "dbscan.min_samples", "exclusion.min_confidence", "fd.min_confidence",
        "hdbscan.min_cluster_size", "iforest.score", "ind.min_confidence", "keys.min_confidence", "lof.n_neighbors", "lof.score", "lsh.keyset_jaccard",
        "semantic.min_probability", "tagged.branch_support",
    ]  # fmt: skip
    named = sorted({name for spec in registry.TECHNIQUES.values() for name in spec.thresholds})
    assert named == sorted(read_in_runs)
    mined = {"keys.min_confidence": "key", "ind.min_confidence": "reference", "fd.min_confidence": "fd"}
    for name, held in read_in_runs.items():
        kind, objective = (mined[name], thresholds.SPLIT_HALF_F1) if name in mined else ("cooccurrence_rule", "F1 of emitted `dependentRequired` against the source schema") if name.startswith("cooccur.") else (
            "discriminator", "F1 of emitted Discriminator branches against the source schema") if name.startswith("tagged.") else (
            "exclusion_rule", "F1 of emitted Exclusion_Rules against the source schema") if name.startswith("exclusion.") else (
            "document_outlier", "F1 of flagging the corrupt documents") if name.startswith(("iforest.", "lof.")) else (
            "suggestion", "F1 of accepted suggestions versus the source schema's Constraints") if name.startswith("corpus.") else (
            "string_constraint", "F1 of the emitted Format or Pattern versus the declared Format") if name.startswith("semantic.") else (
            "variant_grouping", "adjusted Rand index of the grouping against the ground-truth branches")  # fmt: skip
        assert all(name in registry.TECHNIQUES[reader].thresholds for reader in held.readers) and (held.decision_point, held.objective) == (kind, objective)
        assert [spec.id for spec in registry.TECHNIQUES.values() if name in spec.thresholds] == sorted(held.readers, key=list(registry.TECHNIQUES).index)
    assert thresholds.spec("dbscan.eps").problem(0) == "invalid" and thresholds.spec("dbscan.eps").problem(0.3) is None
    assert thresholds.spec("dbscan.min_samples").problem(2.5) == "invalid" and thresholds.spec("hdbscan.min_cluster_size").problem(1) == "invalid"
    assert thresholds.spec("lof.n_neighbors").problem(0) == "invalid" and thresholds.spec("lof.n_neighbors").problem(20) is None
    assert thresholds.spec("iforest.score").problem(1.5) == "invalid" and thresholds.spec("lof.score").problem(-1.0) == "invalid"
    assert thresholds.spec("lof.n_neighbors").grid(None) == list(thresholds.LOF_NEIGHBORS_GRID)


def test_registration_checks_the_spec(registered) -> None:
    assert thresholds.spec(RATIO).admissible == (0.0, 1.0) and thresholds.read_by(TECHNIQUE, KIND) == [COUNT, RATIO]
    with pytest.raises(ValueError, match="registered twice"):
        thresholds.register(ThresholdSpec(RATIO, TECHNIQUE, KIND, "f1", (0.0, 1.0)))
    for bad in ({"technique": "nope.x"}, {"decision_point": "no_such_kind"}, {"admissible": (1.0, 0.0)}, {"admissible": (0.0, math.inf)},
                {"technique": "baseline:type"}):  # fmt: skip
        with pytest.raises(ValueError):
            ThresholdSpec(**{"name": "t", "technique": TECHNIQUE, "decision_point": KIND, "objective": "f1", "admissible": (0.0, 1.0), **bad})
    with pytest.raises(KeyError):
        thresholds.spec("unregistered")


def test_a_valid_value_is_read_and_listed_once_with_its_bundle(registered, tmp_path: Path) -> None:
    held, report, _ = reader(tmp_path, {RATIO: 0.25, COUNT: 5.0})
    assert held.check(RATIO) is None and held.check(COUNT) is None
    assert report.build()["thresholds"] == []  # a check lists nothing
    assert held.read(RATIO) == 0.25 and held.read(RATIO) == 0.25
    count = held.read(COUNT)
    assert count == 5 and type(count) is int
    assert report.build()["thresholds"] == [
        {"name": COUNT, "value": 5, "bundle": "b-7"},
        {"name": RATIO, "value": 0.25, "bundle": "b-7"},
    ]
    assert held.in_effect(TECHNIQUE, KIND) is True and report.build()["substitutions"] == []


@pytest.mark.parametrize(
    ("value", "problem"),
    [(None, "missing"), (math.nan, "invalid"), (math.inf, "invalid"), (1.5, "invalid"), (-0.1, "invalid"), ("0.5", "invalid"),
     (True, "invalid"), ([0.5], "invalid")],  # fmt: skip
    ids=["missing", "NaN", "infinite", "above the range", "below the range", "a string", "a boolean", "a list"],
)
def test_a_missing_or_invalid_value_keeps_the_technique_out_of_effect(registered, tmp_path: Path, value: Any, problem: str) -> None:
    values = {COUNT: 3} if value is None else {COUNT: 3, RATIO: value}
    held, report, _ = reader(tmp_path, values)
    assert held.check(RATIO) == problem and held.check(COUNT) is None
    with pytest.raises(ValueError, match="no valid value"):
        held.read(RATIO)
    assert held.in_effect(TECHNIQUE, KIND) is False and held.in_effect(TECHNIQUE, KIND) is False
    built = report.build()
    assert built["substitutions"] == [{"name": RATIO, "technique": TECHNIQUE, "kind": KIND, "reason": problem, "fallback": FALLBACK}]
    assert built["thresholds"] == []
    report.status_ok()
    assert report.build()["status"] == {"state": "ok"}  # the run completes


def test_a_non_integral_value_of_an_integer_threshold_is_invalid(registered, tmp_path: Path) -> None:
    held, report, _ = reader(tmp_path, {RATIO: 0.5, COUNT: 2.5})
    assert held.check(COUNT) == "invalid" and held.in_effect(TECHNIQUE, KIND) is False
    assert [entry["name"] for entry in report.build()["substitutions"]] == [COUNT]
    held, _, _ = reader(tmp_path, {RATIO: 0.5, COUNT: 0})
    assert held.check(COUNT) == "invalid"
    held, _, _ = reader(tmp_path, {RATIO: 1.0, COUNT: 50})
    assert held.check(COUNT) is None and held.check(RATIO) is None and held.in_effect(TECHNIQUE, KIND) is True


def test_each_unusable_threshold_is_its_own_substitution(registered, tmp_path: Path) -> None:
    held, report, _ = reader(tmp_path, {COUNT: -1})
    assert held.in_effect(TECHNIQUE, KIND) is False
    assert [(entry["name"], entry["reason"]) for entry in report.build()["substitutions"]] == [(COUNT, "invalid"), (RATIO, "missing")]


def test_a_disabled_technique_is_not_in_effect_and_records_nothing(registered, tmp_path: Path) -> None:
    held, report, _ = reader(tmp_path, {}, enabled=False)
    assert held.in_effect(TECHNIQUE, KIND) is False and report.build()["substitutions"] == []


def test_in_effect_is_asked_of_a_technique_at_a_kind_it_serves(registered, tmp_path: Path) -> None:
    held, _, _ = reader(tmp_path, {RATIO: 0.5, COUNT: 5})
    other = next(kind for kind in registry.decision_point_kinds() if TECHNIQUE not in registry.DECISION_POINTS[kind].serving)
    with pytest.raises(KeyError):
        held.in_effect(TECHNIQUE, other)
    with pytest.raises(KeyError):
        held.check("unregistered")
    with pytest.raises(KeyError):
        held.read("unregistered")


def test_a_technique_that_reads_no_threshold_at_a_kind_is_in_effect_when_enabled(registered, tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(thresholds, "THRESHOLDS", {})
    held, report, _ = reader(tmp_path, {})
    assert held.in_effect(TECHNIQUE, KIND) is True and report.build()["substitutions"] == []


def test_list_thresholds_enumerates_every_registered_threshold(registered, tmp_path: Path) -> None:
    _, _, bundle = reader(tmp_path, {RATIO: 0.25})
    assert list_thresholds(bundle) == [
        ThresholdListing(COUNT, TECHNIQUE, KIND, None, "missing"),
        ThresholdListing(RATIO, TECHNIQUE, KIND, 0.25, "valid"),
    ]
    _, _, bundle = reader(tmp_path, {RATIO: 7, COUNT: 4})
    assert [(listed.name, listed.value, listed.state) for listed in list_thresholds(bundle)] == [(COUNT, 4, "valid"), (RATIO, None, "invalid")]


def test_list_thresholds_of_the_real_registry_on_an_empty_bundle(empty_bundle: Path) -> None:
    listed = list_thresholds(ModelBundle.open(empty_bundle))
    assert [(held.name, held.technique, held.value, held.state) for held in listed] == [
        ("cooccur.min_confidence", "rules.cooccurrence", None, "missing"), ("cooccur.min_support", "rules.cooccurrence", None, "missing"),
        ("corpus.suggest_min_confidence", "corpus.name_suggest", None, "missing"),
        ("dbscan.eps", "variants.dbscan", None, "missing"), ("dbscan.min_samples", "variants.dbscan", None, "missing"),
        ("exclusion.min_confidence", "rules.exclusion", None, "missing"), ("fd.min_confidence", "rules.fd_ind", None, "missing"),
        ("hdbscan.min_cluster_size", "variants.hdbscan", None, "missing"), ("iforest.score", "robust.isolation_forest", None, "missing"),
        ("ind.min_confidence", "rules.fd_ind", None, "missing"), ("keys.min_confidence", "rules.keys", None, "missing"),
        ("lof.n_neighbors", "robust.lof", None, "missing"), ("lof.score", "robust.lof", None, "missing"),
        ("lsh.keyset_jaccard", "variants.minhash_lsh", None, "missing"), ("semantic.min_probability", "values.semantic_type", None, "missing"),
        ("tagged.branch_support", "rules.decision_trees", None, "missing"),
    ]  # fmt: skip
