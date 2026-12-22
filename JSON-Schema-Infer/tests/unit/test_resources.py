"""The Resource_Parameter registry and reader (task 12.3)."""

from __future__ import annotations

import os

import pytest

from jsinfer.config import registry, resources
from jsinfer.config.resources import RESOURCES, ResourceReader, SettingSpec
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.report import ReportBuilder


OTHER_RANGES = {
    "variants.em_tol": (1e-12, None), "split.train": (None, None), "split.val": (None, None), "split.heldout": (None, None),
    "split.max_cutoff": (1e-6, 1.0), "nearest.ref_depth": (0, None), "nearest.next": (0, None), "bench.run_timeout_s": (1e-3, None), "bench.certify_max_documents": (0, None),
    "exceptions.max_share": (1e-9, 0.5), "ds.tol": (1e-15, None),
}  # fmt: skip
"""The parameters that are no count from 1 up."""


def test_the_registered_parameters_and_their_defaults() -> None:
    assert resources.defaults() == {
        "ingest.chunk_size": 2000, "lsh.bands": 32, "minhash.perm": 128, "variants.em_max_iter": 100, "variants.em_tol": 1e-6,
        "variants.max_components": 10, "sample.bmf": 20000, "sample.changepoint": 20000, "sample.dbscan": 5000, "sample.fd": 100000,
        "sample.fpgrowth": 50000, "sample.hdbscan": 5000, "sample.lof": 20000, "sample.patterns": 20000, "sample.trees": 50000,
        "patterns.max_alternatives": 4, "patterns.attempt_budget": 200, "fpgrowth.min_support": 2, "fpgrowth.max_itemsets": 2_000,
        "trees.max_depth": 4, "trees.max_values": 32, "exclusion.max_members": 64, "exclusion.max_cliques": 2_000,
        "shared_defs.max_sites": 64, "shared_defs.max_rounds": 32, "shared_defs.max_merges": 16, "hybrid.max_fields": 64,
        "outliers.hash_dims": 256, "iforest.n_estimators": 200, "exceptions.max_forms": 16, "exceptions.max_share": 0.01,
        "soundness.max_passes": 5, "certify.max_rejections": 20, "subschema.comparisons": 10000, "subschema.samples": 2000,
        "synth.collections_per_schema": 3, "synth.doc_attempts": 50, "synth.max_depth": 6, "synth.max_nodes": 2000, "synth.max_schema_nodes": 200000,
            "ece.bins": 15, "ds.max_iter": 100, "ds.tol": 1e-6, "train.max_schemas": 2000, "train.grid_steps": 32,
        "split.train": 0.7, "split.val": 0.1, "split.heldout": 0.2, "split.max_cutoff": 0.9, "nearest.max_paths": 20000, "nearest.ref_depth": 8, "nearest.next": 5,
        "bench.run_timeout_s": 1800, "bench.synth_attempts": 20000, "bench.certify_max_documents": 0, "bootstrap.resamples": 2000,
        "mutation.target": 5, "mutation.attempts": 50, "mutation.site_limit": 20,
        "workers": os.cpu_count() or 1,
    }  # fmt: skip
    assert set(registry.sample_params()) <= set(RESOURCES)
    for spec in RESOURCES.values():
        assert spec.problem(spec.default) is None
        if spec.name not in OTHER_RANGES:
            assert spec.type is int and spec.range == (1, None), spec.name
    assert {name: RESOURCES[name].range for name in OTHER_RANGES} == OTHER_RANGES
    positive = RESOURCES["variants.em_tol"]
    assert positive.type is float and positive.problem(0) is not None and positive.problem(-1e-3) is not None and positive.problem(0.5) is None


def test_a_setting_spec_says_why_a_value_is_refused() -> None:
    count = SettingSpec("x.count", int, (1, None), 5)
    assert count.problem(1) is None and count.problem(10**9) is None
    assert count.problem(0) == "is 0, outside the accepted range: an integer >= 1"
    assert count.problem(1.5) == "is 1.5, not an integer >= 1" and count.problem(2.0) == "is 2.0, not an integer >= 1"
    assert count.problem(True) == "is True, not an integer >= 1" and count.problem("3") == "is '3', not an integer >= 1"
    ratio = SettingSpec("x.ratio", float, (0.0, 1.0), 0.5)
    assert ratio.problem(0) is None and ratio.problem(1.0) is None and ratio.problem(0.25) is None
    assert ratio.problem(1.5) == "is 1.5, outside the accepted range: a number from 0.0 to 1.0"
    assert ratio.problem(float("nan")) is not None and ratio.problem(None) is not None
    assert SettingSpec("x.cap", int, (None, 9), 3).accepted() == "an integer <= 9"
    assert SettingSpec("x.any", float, (None, None), 3.0).accepted() == "a number"
    for bad in (("x", str, (None, None), "a"), ("x", int, (1, None), 0), ("x", int, (1, None), 1.5)):
        with pytest.raises(ValueError):
            SettingSpec(*bad)  # type: ignore[arg-type]


def test_registration_refuses_a_duplicate_and_another_settings_name(monkeypatch) -> None:
    monkeypatch.setattr(resources, "RESOURCES", dict(RESOURCES))
    added = resources.register(SettingSpec("x.perm", int, (1, None), 128))
    assert resources.spec("x.perm") is added and resources.defaults()["x.perm"] == 128
    with pytest.raises(ValueError, match="registered twice"):
        resources.register(SettingSpec("x.perm", int, (1, None), 64))
    with pytest.raises(ValueError, match="registered twice"):
        resources.register(SettingSpec("minhash.perm", int, (1, None), 64))
    for name in ("seed", "model_bundle", "input.depth", "techniques.x", "output.x", "corpus.x", "run.x", "resources.x"):
        with pytest.raises(ValueError, match="another setting"):
            resources.register(SettingSpec(name, int, (1, None), 1))


def reader(flags: dict | None = None, file: dict | None = None) -> tuple[ResourceReader, ReportBuilder]:
    report = ReportBuilder()
    return ResourceReader(RunConfiguration.resolve(flags or {}, file), report), report


def test_a_read_returns_the_value_and_lists_it_with_its_origin() -> None:
    held, report = reader({"sample.fd": 10}, {"run": {"workers": 3}, "resources": {"sample.lof": 7, "sample.fd": 8}})
    assert held.read("ingest.chunk_size") == 2000 and held.read("sample.fd") == 10
    assert held.read("sample.lof") == 7 and held.read("workers") == 3
    assert report.build()["resources"] == [
        {"name": "ingest.chunk_size", "value": 2000, "origin": "default"},
        {"name": "sample.fd", "value": 10, "origin": "flag"},
        {"name": "sample.lof", "value": 7, "origin": "file"},
        {"name": "workers", "value": 3, "origin": "file"},
    ]
    assert held.origin("sample.dbscan") == "default"


def test_a_parameter_is_listed_once_however_often_it_is_read() -> None:
    held, report = reader()
    assert [held.read("sample.dbscan") for _ in range(5)] == [5000] * 5
    assert report.build()["resources"] == [{"name": "sample.dbscan", "value": 5000, "origin": "default"}]


def test_value_returns_without_listing_and_only_what_was_read_is_listed() -> None:
    held, report = reader({"workers": 2})
    assert held.value("workers") == 2 and held.value("sample.trees") == 50000
    assert report.build()["resources"] == []


def test_an_unregistered_name_raises_key_error() -> None:
    held, report = reader()
    for method in (held.read, held.value, held.origin):
        for name in ("sample.nope", "soundness.max_pass", "seed", ""):
            with pytest.raises(KeyError):
                method(name)
    with pytest.raises(KeyError):
        resources.spec("sample.nope")
    assert report.build()["resources"] == []
