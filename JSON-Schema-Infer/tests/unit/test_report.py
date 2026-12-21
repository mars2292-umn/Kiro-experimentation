"""The Inference_Report and the run errors (task 11.8)."""

from __future__ import annotations

import itertools
import json
import random
from typing import Any

import pytest

from jsinfer.config import registry
from jsinfer.core.paths import parse
from jsinfer.core.report import (
    SECTIONS,
    InferenceError,
    InferenceReport,
    NoDocumentsError,
    ReportBuilder,
    Substitution,
    comparable_json,
)

TECHNIQUE, OTHER = registry.technique_ids()[:2]
KIND, OTHER_KIND = registry.decision_point_kinds()[:2]

# Every kind of entry, as (method name, positional arguments, keyword arguments).
ENTRIES: list[tuple[str, tuple, dict[str, Any]]] = [
    ("run", (), {"seed": 7, "config": {"decide.mdl": True}, "bundle": "b-1", "versions": {"jsinfer": "0.1.0"}}),
    ("run_exempt", (), {"started": "2026-01-01T00:00:00Z", "finished": "2026-01-01T00:00:09Z", "workers": 4}),
    ("parse_error", ("b.jsonl", "unexpected end"), {"line": 12}),
    ("parse_error", ("a.json", "not UTF-8"), {}),
    ("parse_error", ("b.jsonl", "trailing data"), {"line": 3}),
    ("parse_error", ("<documents>", "NaN"), {"document": 5}),
    ("skipped", (2,), {}),
    ("skipped", (), {}),
    ("threshold_read", ("enum.max_ratio", 0.2, "b-1"), {}),
    ("threshold_read", ("bounds.margin", 3, "b-1"), {}),
    ("threshold_read", ("enum.max_ratio", 0.2, "b-1"), {}),
    ("resource_read", ("sample.fd", 5000, "default"), {}),
    ("resource_read", ("ingest.chunk_size", 100, "file"), {}),
    ("resource_read", ("workers", 4, "flag"), {}),
    ("resource_read", ("sample.fd", 5000, "default"), {}),
    ("substitution", (Substitution("dm.record_or_map.weak", TECHNIQUE, KIND, "missing", "synthetic-only model"),), {}),
    ("substitution", (Substitution("enum.max_ratio", OTHER, OTHER_KIND, "invalid", "Fallback_Behavior"),), {}),
    ("decision", (KIND, parse("$.users[*]"), "mdl", "record", [{"outcome": "record", "score": 10.0}, {"outcome": "map", "score": 12.0}]),
     {"cutoff": {"source": "MDL comparison", "scores": {"record": 10.0, "map": 12.0}}}),
    ("decision", (OTHER_KIND, parse("$.a"), "fallback", "open", [{"outcome": "open"}]), {"details": {"withheld": []}}),
    ("decision", (KIND, parse("$"), "priority", "map", [{"outcome": "map"}]), {}),
    ("decision", (KIND, parse("$.a"), "priority", "map", [{"outcome": "map"}]), {}),
    ("rejected", ("enum", parse("$.status"), ["a", "b"], "below the cut-off"), {"details": {"ratio": 0.9}}),
    ("rejected", ("pattern", parse("$.code"), "^[A-Z]+$", "longer description"), {}),
    ("rejected", ("enum", parse("$.code"), [1], "one value"), {}),
    ("outlier", ("document", None, {"document": 9, "score": 0.99}), {}),
    ("outlier", ("value", parse("$.age"), {"document": 3, "value": -1}), {}),
    ("outlier", ("document", None, {"document": 2, "score": 0.97}), {}),
    ("soundness", ("counts", None, {"version": 0, "validated": 100, "failed_first_pass": 2, "relaxations": 1, "removed": 0, "passes": 2, "limit_reached": False}), {}),
    ("soundness", ("removed", parse("$.code"), {"keyword": "pattern", "documents": [4], "monotonicity": "widening-check"}), {}),
    ("nearest", ("schema", None, {"name": "package.json", "similarity": 0.8}), {}),
    ("versions", (), {"ordering_key": "$.ts", "segments": [[0, 50], [50, 100]]}),
    ("kernel", (), {"version": "0.1.0", "digest": "ab" * 32, "verified": True}),
    ("timing", ("Ingestor", 0.5), {}),
    ("timing", ("Soundness", 1.25), {}),
    ("timing", ("Ingestor", 0.25), {}),
    ("status_ok", (), {}),
]


def build(entries: list[tuple[str, tuple, dict[str, Any]]]) -> InferenceReport:
    builder = ReportBuilder()
    for method, args, kwargs in entries:
        getattr(builder, method)(*args, **kwargs)
    return builder.build()


def test_a_report_has_the_fourteen_sections_in_order() -> None:
    assert SECTIONS == (
        "run", "ingestion", "thresholds", "resources", "substitutions", "outliers", "versions",
        "decisions", "rejected", "soundness", "kernel", "nearest", "timings", "status",
    )  # fmt: skip
    for report in (build(ENTRIES), ReportBuilder().build()):
        assert tuple(report.to_json()) == SECTIONS and tuple(json.loads(report.to_bytes())) == SECTIONS
    empty = ReportBuilder().build()
    assert empty["ingestion"] == {"errors": [], "skipped": 0} and empty["decisions"] == [] and empty["timings"] == {}
    assert empty["outliers"] == {"items": []} and empty["thresholds"] == [] and empty["kernel"] == {}
    with pytest.raises(ValueError):
        InferenceReport({"run": {}})


def test_the_sections_hold_what_was_recorded() -> None:
    report = build(ENTRIES)
    assert report["run"] == {
        "bundle": "b-1", "config": {"decide.mdl": True}, "finished": "2026-01-01T00:00:09Z", "seed": 7,
        "started": "2026-01-01T00:00:00Z", "versions": {"jsinfer": "0.1.0"}, "workers": 4,
    }  # fmt: skip
    assert report["ingestion"]["skipped"] == 3
    assert report["ingestion"]["errors"] == [
        {"source": "<documents>", "document": 5, "message": "NaN"},
        {"source": "a.json", "message": "not UTF-8"},
        {"source": "b.jsonl", "line": 3, "message": "trailing data"},
        {"source": "b.jsonl", "line": 12, "message": "unexpected end"},
    ]
    assert report["thresholds"] == [
        {"name": "bounds.margin", "value": 3, "bundle": "b-1"},
        {"name": "enum.max_ratio", "value": 0.2, "bundle": "b-1"},
    ]
    assert report["resources"] == [
        {"name": "ingest.chunk_size", "value": 100, "origin": "file"},
        {"name": "sample.fd", "value": 5000, "origin": "default"},
        {"name": "workers", "value": 4, "origin": "flag"},
    ]
    assert [(d["path"], d["kind"]) for d in report["decisions"]] == sorted(
        [("$", KIND), ("$.a", KIND), ("$.a", OTHER_KIND), ("$.users[*]", KIND)], key=lambda pair: (parse(pair[0]), pair[1])
    )
    assert report["decisions"][0] == {"kind": KIND, "path": "$", "method": "priority", "selected": "map", "candidates": [{"outcome": "map"}]}
    assert [(r["path"], r["kind"]) for r in report["rejected"]] == [("$.code", "enum"), ("$.code", "pattern"), ("$.status", "enum")]
    assert [o.get("path") for o in report["outliers"]["items"]] == [None, None, "$.age"]
    assert [o["document"] for o in report["outliers"]["items"]] == [2, 9, 3]
    assert report["timings"] == {"Ingestor": 0.75, "Soundness": 1.25}
    assert report["kernel"] == {"digest": "ab" * 32, "verified": True, "version": "0.1.0"}
    assert report["status"] == {"state": "ok"}


def test_two_builders_fed_the_same_entries_in_different_orders_write_identical_bytes() -> None:
    reference = build(ENTRIES).to_bytes()
    assert build(list(reversed(ENTRIES))).to_bytes() == reference
    for seed in range(20):
        shuffled = list(ENTRIES)
        random.Random(seed).shuffle(shuffled)
        assert build(shuffled).to_bytes() == reference
    assert reference.endswith(b"\n") and json.loads(reference) == build(ENTRIES).to_json()


def test_paths_are_sorted_as_paths_not_as_text() -> None:
    builder = ReportBuilder()
    # As text "$.a[*]" sorts before "$.a.b"; as Paths the key step comes before the element step.
    for text in ("$.a[*]", "$.a.b", "$.a{*}", "$.a", '$["a b"]', "$.B"):
        builder.rejected("enum", parse(text), None, "r")
    listed = [entry["path"] for entry in builder.build()["rejected"]]
    assert listed == ["$.B", "$.a", "$.a.b", "$.a[*]", "$.a{*}", '$["a b"]']
    assert [parse(text) for text in listed] == sorted(parse(text) for text in listed)


def test_a_substitution_recorded_twice_for_one_triple_is_listed_once() -> None:
    builder = ReportBuilder()
    first = Substitution("dm.record_or_map.weak", TECHNIQUE, KIND, "missing", "synthetic-only model")
    assert builder.substitution(first) is True
    assert builder.substitution(first) is False
    assert builder.substitution(Substitution("dm.record_or_map.weak", TECHNIQUE, KIND, "invalid", "something else")) is False
    assert builder.build()["substitutions"] == [
        {"name": "dm.record_or_map.weak", "technique": TECHNIQUE, "kind": KIND, "reason": "missing", "fallback": "synthetic-only model"}
    ]
    # The same artifact for a second Technique, or a second kind, is a second entry.
    assert builder.substitution(Substitution("dm.record_or_map.weak", OTHER, KIND, "missing", "f")) is True
    assert builder.substitution(Substitution("dm.record_or_map.weak", TECHNIQUE, OTHER_KIND, "missing", "f")) is True
    listed = builder.build()["substitutions"]
    assert len(listed) == 3
    assert [(s["name"], s["technique"], s["kind"]) for s in listed] == sorted((s["name"], s["technique"], s["kind"]) for s in listed)


def test_a_substitution_names_a_technique_a_kind_and_a_reason() -> None:
    for bad in (("a", "no.such", KIND, "missing", "f"), ("a", TECHNIQUE, "no_such_kind", "missing", "f"), ("a", TECHNIQUE, KIND, "lost", "f"),
                ("a", "baseline:type", KIND, "missing", "f"), ("a", f"fallback:{KIND}", KIND, "missing", "f")):  # fmt: skip
        with pytest.raises(ValueError):
            Substitution(*bad)


def test_comparable_json_removes_the_three_exempt_items_and_nothing_else() -> None:
    report = build(ENTRIES)
    full, comparable = report.to_json(), comparable_json(report)
    assert set(full) - set(comparable) == {"timings"}
    assert set(full["run"]) - set(comparable["run"]) == {"started", "finished", "workers"}
    for section in SECTIONS:
        if section not in ("timings", "run", "resources"):
            assert comparable[section] == full[section]
    assert comparable["run"] == {name: value for name, value in full["run"].items() if name not in ("started", "finished", "workers")}
    assert comparable["resources"] == [entry for entry in full["resources"] if entry["name"] != "workers"] != full["resources"]
    assert "timings" in report.to_json() and "workers" in report["run"]  # the report itself is unchanged


def test_two_runs_that_differ_only_in_the_exempt_items_compare_equal() -> None:
    other = [entry for entry in ENTRIES if entry[0] not in ("run_exempt", "timing") and entry[1][:1] != ("workers",)]
    other += [("resource_read", ("workers", 1, "default"), {}), ("run_exempt", (), {"started": "2027-05-05T05:05:05Z", "finished": "2027-05-05T05:06:00Z", "workers": 1}), ("timing", ("Ingestor", 9.0), {})]
    assert build(other).to_bytes() != build(ENTRIES).to_bytes()
    assert comparable_json(build(other)) == comparable_json(build(ENTRIES))
    changed = [entry if entry[0] != "skipped" else ("skipped", (5,), {}) for entry in ENTRIES]
    assert comparable_json(build(changed)) != comparable_json(build(ENTRIES))


def test_reads_are_listed_once_and_a_conflicting_read_is_an_error() -> None:
    builder = ReportBuilder()
    builder.threshold_read("t", 1, "b")
    builder.threshold_read("t", 1, "b")
    builder.resource_read("r", 2, "default")
    with pytest.raises(ValueError, match="read as"):
        builder.threshold_read("t", 2, "b")
    with pytest.raises(ValueError, match="read as"):
        builder.resource_read("r", 2, "flag")
    with pytest.raises(ValueError):
        builder.resource_read("q", 2, "guessed")
    report = builder.build()
    assert len(report["thresholds"]) == 1 and len(report["resources"]) == 1


def test_typed_methods_check_their_arguments() -> None:
    builder = ReportBuilder()
    with pytest.raises(ValueError):
        builder.decision("no_such_kind", parse("$"), "mdl", "a", [])
    with pytest.raises(ValueError):
        builder.run(workers=3)
    with pytest.raises(ValueError):
        builder.run(started="now")
    for bad in (-1.0, float("nan"), float("inf"), "1", True):
        with pytest.raises(ValueError):
            builder.timing("Ingestor", bad)  # type: ignore[arg-type]


def test_status() -> None:
    builder = ReportBuilder()
    assert builder.build()["status"] == {"state": "failed", "stage": "unknown", "error": "the run did not finish"}
    builder.status_failed("Ingestor", "no document could be read")
    assert builder.build()["status"] == {"state": "failed", "stage": "Ingestor", "error": "no document could be read"}
    builder.status_ok()
    assert builder.build()["status"] == {"state": "ok"}
    builder.outliers_abandoned("too few documents")
    assert builder.build()["outliers"] == {"items": [], "abandoned": "too few documents"}


def test_the_run_errors_carry_the_stage_and_the_partial_report() -> None:
    builder = ReportBuilder()
    builder.parse_error("a.json", "not JSON")
    builder.status_failed("Ingestor", "no document could be read")
    partial = builder.build()
    error = NoDocumentsError("Ingestor", partial, "no document could be read")
    assert isinstance(error, InferenceError) and isinstance(error, Exception)
    assert error.stage == "Ingestor" and error.partial_report is partial and str(error) == "Ingestor: no document could be read"
    assert error.partial_report["ingestion"]["errors"] == [{"source": "a.json", "message": "not JSON"}]
    plain = InferenceError("Soundness", partial)
    assert str(plain) == "Soundness" and not isinstance(plain, NoDocumentsError)
    with pytest.raises(InferenceError) as raised:
        raise error
    assert raised.value.partial_report.to_bytes() == partial.to_bytes()


def test_every_permutation_of_a_few_entries_gives_the_same_bytes() -> None:
    few = [entry for entry in ENTRIES if entry[0] in ("decision", "rejected")][:6]
    reference = build(few).to_bytes()
    for order in itertools.islice(itertools.permutations(few), 0, 720, 7):
        assert build(list(order)).to_bytes() == reference


def test_a_builder_absorbs_what_a_work_unit_recorded() -> None:
    per_unit = ("threshold_read", "resource_read", "substitution", "decision", "rejected", "outlier", "soundness", "nearest")
    whole, parts = ReportBuilder(), [ReportBuilder() for _ in range(3)]
    for index, (name, positional, keywords) in enumerate(ENTRIES):
        getattr(whole, name)(*positional, **keywords)
        getattr(parts[index % 3] if name in per_unit else parts[0], name)(*positional, **keywords)
    # A read or a substitution that several units made is listed once.
    for name, positional, keywords in ENTRIES:
        if name in ("threshold_read", "resource_read", "substitution"):
            getattr(parts[2], name)(*positional, **keywords)
    for part in (parts[2], parts[1]):
        parts[0].absorb(part)
    assert parts[0].build().to_bytes() == whole.build().to_bytes()


def test_absorbing_a_conflicting_read_is_an_error() -> None:
    ours, theirs = ReportBuilder(), ReportBuilder()
    ours.threshold_read("t", 1, "b")
    theirs.threshold_read("t", 2, "b")
    with pytest.raises(ValueError, match="read as"):
        ours.absorb(theirs)


def test_entries_recorded_between_two_marks_are_forgotten_and_no_others() -> None:
    builder, path = ReportBuilder(), parse("$.a")
    builder.rejected("enum", path, "kept", "first")
    first = builder.mark()
    builder.rejected("enum", path, "dropped", "second")
    builder.soundness("removed", path, {"keyword": "pattern"})
    last = builder.mark()
    builder.rejected("enum", path, "kept too", "third")
    assert first == (0, 0, 1, 0, 0) and last == (0, 0, 2, 1, 0)
    assert builder.forget_between(first, last) == 2 and builder.forget_between(first, last) == 0
    report = builder.build()
    # The entries are found by when they were recorded: the others at the same Path stay.
    assert sorted(entry["candidate"] for entry in report["rejected"]) == ["kept", "kept too"] and report["soundness"] == []
    assert builder.mark() == (0, 0, 3, 1, 0), "a mark taken before stays a mark of the same place"


def test_absorbing_returns_the_mark_the_units_entries_start_at() -> None:
    whole, unit, path = ReportBuilder(), ReportBuilder(), parse("$.a")
    whole.rejected("enum", path, "ours", "first")
    low = unit.mark()
    unit.rejected("enum", path, "theirs", "second")
    high = unit.mark()
    unit.rejected("enum", path, "theirs too", "third")
    start = whole.absorb(unit)
    assert start == (0, 0, 1, 0, 0)
    shifted = [tuple(a + b for a, b in zip(start, mark, strict=True)) for mark in (low, high)]
    assert whole.forget_between(*shifted) == 1
    assert sorted(entry["candidate"] for entry in whole.build()["rejected"]) == ["ours", "theirs too"]
