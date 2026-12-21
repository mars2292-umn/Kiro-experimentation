"""The stage runner, the Techniques in effect, and the orchestration of a run (tasks 25.1, 25.5 and 25.6)."""

from __future__ import annotations

import dataclasses
import json
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config import registry
from jsinfer.config.run_config import ConfigError, RunConfiguration
from jsinfer.core.report import InferenceError, NoDocumentsError, ReportBuilder, comparable_json
from jsinfer.core.workers import run_chunks
from jsinfer.decide import context
from jsinfer.decide.context import InferenceContext
from jsinfer.decide.engine import DecisionEngine
from jsinfer.learn.bundle import CORPUS_INDEX
from jsinfer.io.ingest import MAX_NESTING_DEPTH
from jsinfer.io.validator import Validator
from jsinfer.pipeline.infer import STAGES, StageRunner, ValueSource, run_pipeline
from jsinfer.pipeline.naive_merge import naive_merge, naive_merge_bytes
from tests.conftest import write_bundle
from tests.strategies import cross_check_equal

DOCUMENTS: list[Any] = [{"id": i, **({"street": f"s{i}", "zip": f"z{i}"} if i % 2 else {})} for i in range(40)]
RULES = {"cooccur.min_support": {"value": 2}, "cooccur.min_confidence": {"value": 0.8}}


def configured(bundle: Path, **flags: Any) -> RunConfiguration:
    return RunConfiguration.resolve({"workers": 1, "model_bundle": str(bundle), **{name.replace("__", "."): value for name, value in flags.items()}})


def implement(monkeypatch: pytest.MonkeyPatch, *ids: str) -> None:
    held = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) if id in ids else spec for id, spec in registry.TECHNIQUES.items()}
    monkeypatch.setattr(registry, "TECHNIQUES", held)


# --- 25.1 the stage runner -----------------------------------------------------------------------


def _explode(unit: int) -> int:
    if unit == 2:
        raise LookupError(f"unit {unit}")
    return unit


@pytest.mark.parametrize("fail", [lambda: _explode(2), lambda: run_chunks(_explode, [1, 2, 3], 2, "Soundness")], ids=["in-process", "in-a-worker"])
def test_a_failing_stage_yields_a_partial_report(fail: Any) -> None:
    runner = StageRunner(ReportBuilder())
    assert runner.run("Ingestor", lambda: 7) == 7
    runner.run("ObservationStore", lambda: None)
    with pytest.raises(InferenceError) as caught:
        runner.run("Soundness", fail)
    error, report = caught.value, caught.value.partial_report
    assert error.stage == "Soundness" and isinstance(error.__cause__, LookupError)
    assert report["status"] == {"state": "failed", "stage": "Soundness", "error": "LookupError: unit 2"}
    assert list(report["timings"]) == ["Ingestor", "ObservationStore"] and all(seconds >= 0 for seconds in report["timings"].values())


def test_a_config_error_is_not_wrapped() -> None:
    def fail() -> None:
        raise ConfigError("no")

    with pytest.raises(ConfigError, match="^no$"):
        StageRunner(ReportBuilder()).run("Model_Bundle", fail)


def test_an_inference_error_of_a_stage_gets_the_report_of_the_run() -> None:
    runner = StageRunner(ReportBuilder())
    runner.run("Ingestor", lambda: None)

    def fail() -> None:
        raise InferenceError("Soundness", ReportBuilder().build(), "why")

    with pytest.raises(InferenceError, match="^Soundness: why$") as caught:
        runner.run("Soundness", fail)
    assert list(caught.value.partial_report["timings"]) == ["Ingestor"] and caught.value.partial_report["status"]["error"] == "why"


# --- 25.5 the Techniques in effect ---------------------------------------------------------------


def test_a_bundle_without_the_support_threshold_gives_no_rules_and_one_substitution(tmp_path: Path) -> None:
    # One Variant, and no Field_Groups: the two fields would be one, whatever the thresholds.
    off = {"techniques__variants__bernoulli_mixture": False, "techniques__groups__fpgrowth_slim": False}
    whole = run_pipeline(ValueSource(DOCUMENTS), configured(write_bundle(tmp_path / "whole", thresholds=RULES), **off))
    assert whole.document["dependentRequired"] == {"street": ["zip"], "zip": ["street"]}
    lacking = write_bundle(tmp_path / "lacking", thresholds={"cooccur.min_confidence": RULES["cooccur.min_confidence"]})
    result = run_pipeline(ValueSource(DOCUMENTS), configured(lacking, **off))
    assert "dependentRequired" not in result.document
    assert [entry for entry in result.report["substitutions"] if entry["technique"] == "rules.cooccurrence"] == [
        {"name": "cooccur.min_support", "technique": "rules.cooccurrence", "kind": "cooccurrence_rule", "reason": "missing", "fallback": "none (no rules)"}
    ]


def test_an_out_of_range_threshold_is_invalid_once_also_where_no_decision_point_arises(tmp_path: Path) -> None:
    bundle = write_bundle(tmp_path / "b", thresholds={**RULES, "cooccur.min_confidence": {"value": 1.5}})
    result = run_pipeline(ValueSource([1, 2, 3]), configured(bundle))  # no object, so no rule could arise
    found = [(entry["name"], entry["reason"]) for entry in result.report["substitutions"] if entry["technique"] == "rules.cooccurrence"]
    assert found == [("cooccur.min_confidence", "invalid")]
    assert result.report["thresholds"] == []  # checking is not reading


def test_a_substitution_names_the_techniques_that_are_in_effect_instead(tmp_path: Path) -> None:
    bundle = write_bundle(tmp_path / "b", thresholds={"lsh.keyset_jaccard": {"value": 0.5}})
    report = run_pipeline(ValueSource([1]), configured(bundle)).report
    assert {entry["name"]: entry["fallback"] for entry in report["substitutions"] if entry["kind"] == "variant_grouping"} == {
        # Not the other clustering Technique, which lacks its thresholds too.
        "dbscan.eps": "variants.minhash_lsh, variants.bernoulli_mixture",
        "dbscan.min_samples": "variants.minhash_lsh, variants.bernoulli_mixture",
        "hdbscan.min_cluster_size": "variants.minhash_lsh, variants.bernoulli_mixture",
    }


def test_a_technique_that_serves_two_kinds_gets_one_entry_for_each(monkeypatch: pytest.MonkeyPatch, empty_bundle: Path) -> None:
    implement(monkeypatch, "corpus.name_suggest")
    row = {**context.ARTIFACTS, "corpus.name_suggest": lambda bundle, config, kind: (CORPUS_INDEX, bundle.corpus_index())}
    monkeypatch.setattr(context, "ARTIFACTS", row)
    held: list[InferenceContext] = []

    class Asking(DecisionEngine):
        def __init__(self, ctx: InferenceContext) -> None:
            super().__init__(ctx)
            held.append(ctx)

        def resolve(self, *rest: Any) -> Any:
            assert self.ctx.in_effect("corpus.name_suggest", "string_constraint") == (False, "missing-model")
            assert self.ctx.in_effect("corpus.name_suggest", "suggestion") == (False, "missing-model")
            return super().resolve(*rest)

    report = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle), engine_factory=Asking).report
    entries = [(e["name"], e["kind"], e["reason"]) for e in report["substitutions"] if e["technique"] == "corpus.name_suggest"]
    assert entries == [(CORPUS_INDEX, "string_constraint", "missing"), (CORPUS_INDEX, "suggestion", "missing")]
    assert len(held) == 1 and held[0].stages is not None and held[0].docs is not None and len(held[0].docs) == 40


# --- 25.6 the run --------------------------------------------------------------------------------


def test_the_stages_run_in_order_and_are_all_timed(monkeypatch: pytest.MonkeyPatch, empty_bundle: Path) -> None:
    names: list[str] = []
    real = StageRunner.run
    monkeypatch.setattr(StageRunner, "run", lambda self, name, work: names.append(name) or real(self, name, work))
    report = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle)).report
    assert tuple(names) == STAGES == (
        "Run_Configuration", "Model_Bundle", "Ingestor", "ObservationStore", "Outlier_Detector", "Version_Detector", "Structure_Analyzer", "Soundness",
        "Schema_Emitter",
    )  # fmt: skip
    assert sorted(report["timings"]) == sorted(STAGES) and report["status"] == {"state": "ok"}


def test_without_their_techniques_outliers_and_versions_fall_back_at_the_root(empty_bundle: Path) -> None:
    result = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle))
    # The outlier Techniques are implemented and enabled; the empty bundle holds no Learned_Threshold for them.
    for kind, outcome, first, reason in (
        ("document_outlier", "not_flagged", "robust.isolation_forest", "missing-threshold"), ("version_split", "single_schema", "robust.change_point", "disabled"),
    ):  # fmt: skip
        (entry,) = [entry for entry in result.report["decisions"] if entry["kind"] == kind]
        assert (entry["path"], entry["method"], entry["selected"]) == ("$", "fallback", outcome)
        assert entry["details"]["fallback"] == {"technique": first, "reason": reason}
    assert result.report["outliers"] == {"items": []} and result.report["versions"] == {"change_point_detection": "not applied"}
    assert result.versions == () and result.combined is None and result.diffs == () and result.schema is not None


@pytest.mark.parametrize(("technique", "stage"), [
    ("robust.change_point", "Version_Detector"),
    ("rules.keys", "Structure_Analyzer"), ("rules.fd_ind", "Structure_Analyzer"), ("corpus.nearest_schema", "Schema_Emitter"),
])  # fmt: skip
def test_an_implemented_technique_without_its_step_fails_the_run(monkeypatch: pytest.MonkeyPatch, empty_bundle: Path, technique: str, stage: str) -> None:
    implement(monkeypatch, technique)
    with pytest.raises(InferenceError, match=technique) as caught:
        run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle))
    assert caught.value.stage == stage and isinstance(caught.value.__cause__, NotImplementedError)


def test_configuration_errors_come_before_any_document_is_read(tmp_path: Path, empty_bundle: Path) -> None:
    def documents() -> Any:
        raise AssertionError("a document was read")
        yield

    with pytest.raises(ConfigError, match="no-such-bundle"):
        run_pipeline(ValueSource(documents()), configured(tmp_path / "no-such-bundle"))
    with pytest.raises(ConfigError, match="missing.json"):
        run_pipeline([tmp_path / "missing.json"], configured(empty_bundle))
    changed = configured(empty_bundle)
    changed.resources["ingest.chunk_size"] = 0  # type: ignore[index]
    with pytest.raises(ConfigError, match="ingest.chunk_size"):
        run_pipeline(ValueSource(documents()), changed)


def test_no_document_is_an_error_that_lists_the_parse_errors(tmp_path: Path, empty_bundle: Path) -> None:
    (tmp_path / "bad.jsonl").write_text("{nope\n\n[1,\n", encoding="utf-8")
    with pytest.raises(NoDocumentsError) as caught:
        run_pipeline([tmp_path / "bad.jsonl"], configured(empty_bundle))
    report = caught.value.partial_report
    assert [error["line"] for error in report["ingestion"]["errors"]] == [1, 3] and report["ingestion"]["skipped"] == 2
    assert report["status"]["stage"] == "Ingestor" and sorted(report["timings"]) == ["Model_Bundle", "Run_Configuration"]
    with pytest.raises(NoDocumentsError):
        run_pipeline(ValueSource([]), configured(empty_bundle))


def test_a_value_that_is_not_json_fails_the_run(empty_bundle: Path) -> None:
    with pytest.raises(InferenceError) as caught:
        run_pipeline(ValueSource([{"a": 1}, {"a": (1, 2)}]), configured(empty_bundle))
    assert caught.value.stage == "Ingestor" and isinstance(caught.value.__cause__, TypeError) and "/a" in str(caught.value)


def test_observers_and_the_engine_factory_change_no_output(empty_bundle: Path) -> None:
    seen: list[Any] = []

    def meddling(emission: Any) -> None:
        seen.append(emission)
        emission.document.clear()

    plain = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle))
    watched = run_pipeline(ValueSource(DOCUMENTS), configured(empty_bundle), engine_factory=lambda ctx: DecisionEngine(ctx), observers=(meddling,))
    assert watched.schema_bytes == plain.schema_bytes and watched.document == plain.document != {} and len(seen) == 1
    assert comparable_json(watched.report) == comparable_json(plain.report)


def test_the_deepest_documents_run_and_deeper_ones_are_skipped(empty_bundle: Path) -> None:
    def nested(depth: int, wrap: Any) -> Any:
        value: Any = 1
        for _ in range(depth):
            value = wrap(value)
        return value

    for wrap in (lambda value: {"a": value}, lambda value: [value]):
        deepest = nested(MAX_NESTING_DEPTH, wrap)
        result = run_pipeline(ValueSource([deepest, nested(MAX_NESTING_DEPTH + 1, wrap), {"k": 1}]), configured(empty_bundle))
        validator = Validator()
        assert validator.is_valid(validator.compile(result.document), deepest)
        ingestion = result.report["ingestion"]
        assert ingestion["skipped"] == 1 and [(error["line"], error["message"]) for error in ingestion["errors"]] == [(2, "nesting deeper than 120 levels")]
    # An `anyOf` at every level takes more than two schema levels each: such a schema can still be too deep, and the run then says so.
    with pytest.raises(InferenceError, match="cannot be compiled") as caught:
        run_pipeline(ValueSource([nested(MAX_NESTING_DEPTH, lambda value: [value, "s"])] * 3), configured(empty_bundle))
    assert caught.value.stage == "Soundness"


# --- 29.4 every Technique off ----------------------------------------------------------------------


def test_the_all_off_run_is_the_naive_merge_and_passes_the_cross_check(empty_bundle: Path) -> None:
    documents: list[Any] = [
        {"id": 1, "size": 1.0, "owner": {"name": "a", "tags": []}, "rows": [[1, "x"], [], [None]]},
        {"id": 1.0, "size": 1, "owner": {"name": None, "tags": ["t", {"deep": [1.5]}]}, "rows": []},
        {"id": 2, "size": 2.5, "owner": {}, "extra": True}, [], {}, [{"id": 3}, 4], "2026-01-01", None,
    ]  # fmt: skip
    result = run_pipeline(ValueSource(documents), RunConfiguration.all_off({"workers": 1, "model_bundle": str(empty_bundle)}))
    assert result.schema == naive_merge(documents) and result.schema_bytes == naive_merge_bytes(documents)
    rows = result.document["properties"]
    assert (rows["id"], rows["size"], rows["extra"]) == ({"type": "integer"}, {"type": "number"}, {"type": "boolean"})
    (counts,) = result.report["soundness"]
    assert (counts["relaxations"], counts["removals"], counts["flagged"]) == (0, 0, 0)
    cross_check_equal(result.document, json.loads(naive_merge_bytes(documents)))
    for other in (json.loads(naive_merge_bytes(documents[:3])), {**result.document, "required": ["id"]}):
        with pytest.raises(AssertionError):
            cross_check_equal(result.document, other, library=False)
