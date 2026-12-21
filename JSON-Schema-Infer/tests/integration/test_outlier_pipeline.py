"""The Outlier_Detector in whole runs (task 48): flagged documents, values and forms, the fallbacks, and abandonment."""

from __future__ import annotations

import itertools
import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.decide.context import make_context
from jsinfer.decide.engine import Candidate, DecisionPoint
from jsinfer.learn.bundle import ModelBundle
from jsinfer.mdl.scorer import Score
from jsinfer.pipeline.infer import ValueSource, run_pipeline
from jsinfer.robust import outliers
from jsinfer.robust.outliers import ALL_FLAGGED, EXCEPTION_KIND, EXCEPTIONS, IFOREST_SCORE, ISOLATION_FOREST, KIND, LOF, LOF_NEIGHBORS, LOF_SCORE, OutlierDetector
from tests.conftest import write_bundle

_numbers = itertools.count()
ROBUST = (ISOLATION_FOREST, LOF, EXCEPTIONS)


def run(documents: list[Any], tmp_path: Path, thresholds: dict[str, Any] | None = None, *off: str, **settings: Any) -> Any:
    bundle = write_bundle(tmp_path / f"run-{next(_numbers)}", thresholds={name: {"value": value} for name, value in (thresholds or {}).items()})
    values = {"model_bundle": str(bundle), "workers": 1, **{f"techniques.{name}": False for name in off}, **{name.replace("__", "."): value for name, value in settings.items()}}
    return run_pipeline(ValueSource(documents), RunConfiguration.resolve(values))


def valid(result: Any, documents: list[Any]) -> list[bool]:
    ctx = make_context()
    compiled = ctx.validator.compile(result.document)
    return [ctx.validator.is_valid(compiled, document) for document in documents]


def records(result: Any) -> dict[str, Any]:
    return json.loads(result.provenance.to_bytes())["records"]


def decisions(result: Any, kind: str) -> list[dict[str, Any]]:
    return [entry for entry in result.report["decisions"] if entry["kind"] == kind]


def flagged_of(result: Any) -> list[int]:
    return json.loads(result.certificate)["flagged"]


def plain(n: int) -> list[Any]:
    return [{"id": index, "name": f"n{index % 7}", "tags": ["a", "b"]} for index in range(n)]


CORRUPT = [{"zzz": [[1, 2], [3]], "yyy": {"a": {"b": {"c": 1}}}, "id": "none"}, {"qqq": None, "www": [{"e": 1.5}], "name": 12, "more": {"x": [], "y": {}}}]


def planted() -> tuple[list[Any], dict[str, float]]:
    """Sixty plain documents with two corrupt ones among them, and the Learned_Thresholds that separate them."""
    documents = plain(60)
    documents.insert(17, CORRUPT[0])
    documents.insert(40, CORRUPT[1])
    bundle = {IFOREST_SCORE: 0.5, LOF_SCORE: 1.0, LOF_NEIGHBORS: 10}
    return documents, bundle


def scores_of(documents: list[Any], tmp_path: Path, held: dict[str, Any]) -> dict[str, np.ndarray]:
    bundle = write_bundle(tmp_path / f"scores-{next(_numbers)}", thresholds={name: {"value": value} for name, value in held.items()})
    ctx = make_context(RunConfiguration.resolve({"model_bundle": str(bundle)}), ModelBundle.open(bundle))
    return OutlierDetector().document_scores(build_store(documents, 2000), ctx)


def between(scores: np.ndarray, corrupt: list[int]) -> float:
    """A cut-off the corrupt documents are above and every other document is not."""
    clean = np.delete(scores, corrupt)
    assert scores[corrupt].min() > clean.max()
    return float((scores[corrupt].min() + clean.max()) / 2)


# --- documents (48.3) -----------------------------------------------------------------------------


def test_two_planted_corrupt_documents_are_flagged_and_left_out_of_the_support(tmp_path: Path) -> None:
    documents, held = planted()
    scores = scores_of(documents, tmp_path, held)
    held = {**held, IFOREST_SCORE: between(scores[ISOLATION_FOREST], [17, 40]), LOF_SCORE: between(scores[LOF], [17, 40])}
    result = run(documents, tmp_path, held)
    items = result.report["outliers"]["items"]
    assert [(entry["kind"], entry["path"], entry["document"], entry["pointer"]) for entry in items] == [("document", "$", 17, ""), ("document", "$", 40, "")]
    for entry in items:
        assert [(reason["technique"], reason["score"] > reason["threshold"]) for reason in entry["techniques"]] == [(ISOLATION_FOREST, True), (LOF, True)]
        assert entry["loosened"] and all(pointer.startswith("/") for pointer in entry["loosened"])
    assert "/additionalProperties" in items[0]["loosened"] and "/properties/id/type" in items[0]["loosened"]
    assert flagged_of(result) == [17, 40] and "abandoned" not in result.report["outliers"]
    assert valid(result, documents) == [index not in (17, 40) for index in range(62)]
    assert set(result.document["properties"]) == {"id", "name", "tags"} and result.document["required"] == ["id", "name", "tags"]
    for pointer, record in records(result).items():
        assert record["support"]["total"] in (60, 120), pointer  # the plain documents, or their two tags each
    (entry,) = decisions(result, KIND)
    assert (entry["path"], entry["method"], entry["selected"], entry["details"]["flagged"]) == ("$", "priority", "flagged", 2)
    assert "Outlier_Detector" in result.report["timings"]
    # One Technique alone flags them too, and names itself only.
    alone = run(documents, tmp_path, held, LOF)
    assert flagged_of(alone) == [17, 40]
    assert {reason["technique"] for entry in alone.report["outliers"]["items"] for reason in entry["techniques"]} == {ISOLATION_FOREST}


def test_every_document_flagged_is_abandoned(tmp_path: Path) -> None:
    documents, held = planted()
    result = run(documents, tmp_path, {**held, IFOREST_SCORE: 0.0, LOF_SCORE: 1e9}, EXCEPTIONS)
    assert result.report["outliers"] == {"items": [], "abandoned": ALL_FLAGGED, "discarded": 62}
    assert flagged_of(result) == [] and all(valid(result, documents))
    assert max(record["support"]["total"] for record in records(result).values()) >= 62  # noqa: PLR2004


def test_with_the_three_techniques_off_nothing_is_flagged(tmp_path: Path) -> None:
    documents, held = planted()
    documents = [*documents, *({"id": index, "name": "n1", "tags": ["a"]} for index in range(10_000)), {"id": "text", "name": "n1", "tags": ["a"]}]
    result = run(documents, tmp_path, held, *ROBUST)
    assert result.report["outliers"] == {"items": []} and flagged_of(result) == [] and all(valid(result, documents))
    (entry,) = decisions(result, KIND)
    assert (entry["path"], entry["method"], entry["selected"]) == ("$", "fallback", "not_flagged")
    assert entry["details"]["fallback"] == {"technique": ISOLATION_FOREST, "reason": "disabled"}
    fallbacks = decisions(result, EXCEPTION_KIND)
    assert fallbacks and all((entry["method"], entry["selected"], entry["details"]["fallback"]) == ("fallback", "widen", {"technique": EXCEPTIONS, "reason": "disabled"}) for entry in fallbacks)
    assert {(entry["path"], entry["details"]["step"]) for entry in fallbacks} >= {("$", "form"), ("$.id", "type")}
    # With the two score Techniques off and exceptions on, only values are flagged (17.7).
    values_only = run(documents, tmp_path, held, ISOLATION_FOREST, LOF)
    assert {entry["kind"] for entry in values_only.report["outliers"]["items"]} == {"value"}
    assert decisions(values_only, KIND)[0]["method"] == "fallback"


# --- values (48.4) --------------------------------------------------------------------------------


def test_one_string_among_ten_thousand_integers_is_flagged(tmp_path: Path) -> None:
    documents = [*({"id": index} for index in range(10_000)), {"id": "oops"}]
    result = run(documents, tmp_path)
    (entry,) = result.report["outliers"]["items"]
    assert (entry["kind"], entry["path"], entry["document"], entry["pointer"], entry["loosened"]) == ("value", "$.id", 10_000, "/id", ["type"])
    (reason,) = entry["techniques"]
    assert reason["technique"] == EXCEPTIONS and reason["description_length"] < reason["compared_with"]
    assert result.document["properties"]["id"]["type"] == "integer"
    assert flagged_of(result) == [10_000] and valid(result, documents) == [True] * 10_000 + [False]
    assert records(result)["/properties/id/type"]["support"] == {"consistent": 10_000, "total": 10_000, "ratio": 1.0}
    (decision,) = [entry for entry in decisions(result, EXCEPTION_KIND) if entry["details"]["step"] == "type"]
    assert (decision["method"], decision["selected"], decision["details"]["values"]) == ("mdl", "flag: string", {"number": 10_000, "string": 1})
    # With the Technique off the type is widened, and the entry says so.
    widened = run(documents, tmp_path, None, EXCEPTIONS)
    assert widened.document["properties"]["id"]["type"] == ["integer", "string"] and widened.report["outliers"] == {"items": []} and all(valid(widened, documents))


def test_two_strings_of_five_values_widen_the_type(tmp_path: Path) -> None:
    documents = [{"v": 1}, {"v": 2}, {"v": 3}, {"v": "a"}, {"v": "b"}]
    for settings in ({}, {"exceptions__max_share": 0.5}):
        result = run(documents, tmp_path, **settings)
        assert result.document["properties"]["v"]["type"] == ["integer", "string"] and result.report["outliers"] == {"items": []}
    (decision,) = [entry for entry in decisions(result, EXCEPTION_KIND) if entry["details"]["step"] == "type"]
    lengths = {held["outcome"]: held["score"] for held in decision["candidates"]}
    assert decision["selected"] == "widen" and lengths["widen"] < lengths["flag: string"]


def test_a_format_that_fails_one_string_of_many_sets_it_aside(tmp_path: Path) -> None:
    documents = [*({"at": f"2024-{1 + index % 12:02d}-{1 + index % 28:02d}T{index % 24:02d}:{index % 60:02d}:{index * 7 % 60:02d}Z"} for index in range(4000)), {"at": "yesterday, I think"}]
    result = run(documents, tmp_path)
    assert result.document["properties"]["at"].get("format") == "date-time"
    (entry,) = result.report["outliers"]["items"]
    assert (entry["path"], entry["document"], entry["pointer"], entry["loosened"]) == ("$.at", 4000, "/at", ["format"])
    assert valid(result, documents) == [True] * 4000 + [False]
    assert not [held for held in result.report["rejected"] if held["path"] == "$.at" and held["candidate"] == "date-time"]
    off = run(documents, tmp_path, None, EXCEPTIONS)
    assert "format" not in off.document["properties"]["at"] and all(valid(off, documents))
    assert [held["details"]["rejected_strings"] for held in off.report["rejected"] if held["path"] == "$.at" and held["kind"] == "format" and held["candidate"] == "date-time"] == [1]


def test_a_tie_goes_to_widening_and_the_check_follows_a_decision_model(make_ctx) -> None:
    ctx = make_ctx()
    widen = Candidate(EXCEPTIONS, (0,), None, "widen", score=Score(2.0, 8.0, 0.0, 0, 9))
    tied = Candidate(EXCEPTIONS, (1,), None, "flag", rejects=(3,), score=Score(1.0, 9.0, 4.0, 1, 9))
    decision = ctx.engine.resolve(DecisionPoint(EXCEPTION_KIND, (), {"step": "type"}), [widen, tied], None)
    assert decision.outcome == "widen" and len(decision.rejects) == 0
    cheaper = Candidate(EXCEPTIONS, (1,), None, "flag", rejects=(3,), score=Score(1.0, 8.5, 4.0, 1, 9))
    assert ctx.engine.resolve(DecisionPoint(EXCEPTION_KIND, (), {"step": "type"}), [widen, cheaper], None).outcome == "flag"

    class Model:
        classes_ = np.array(["record", "map"])

        def predict_proba(self, features: Any) -> np.ndarray:
            return np.array([[0.9, 0.1]])

    judged = make_ctx(models={"dm.record_or_map.synthetic": Model()})
    record = Candidate("decide.dm_record_map", (0,), None, "record", score=Score(4.0, 11.0, 0.0, 0, 9))
    as_map = Candidate("decide.dm_record_map", (1,), None, "map", score=Score(1.0, 30.0, 0.0, 0, 9))
    but_one = Candidate(EXCEPTIONS, (2,), None, "record but one", rejects=(3,), score=Score(4.0, 9.0, 2.0, 1, 9))
    after = judged.engine.resolve(DecisionPoint("record_or_map", ()), [record, as_map, but_one], None, features=lambda: np.zeros((1, 1)))
    if after.resolution.method == "mdl":  # the Decision_Model chose the record, and the check compared it in bits with the candidate that rejects
        assert after.outcome == "record but one" and list(after.rejects) == [3]
    else:
        pytest.fail(f"the exception check did not run after the {after.resolution.method} step")


# --- forms, and abandonment after the walk (48.5, 48.6) -------------------------------------------


def test_a_malformed_object_is_flagged_in_a_run_and_the_record_is_decided_without_it(tmp_path: Path) -> None:
    documents = [*({"id": index, "name": f"n{index % 50}"} for index in range(3000)), {f"unexpected{index}": index for index in range(12)}]
    result = run(documents, tmp_path)
    (entry,) = result.report["outliers"]["items"]
    assert (entry["kind"], entry["path"], entry["document"], entry["loosened"], entry["variant"]["objects"]) == ("value", "$", 3000, [], 1)
    assert set(result.document["properties"]) == {"id", "name"} and result.document["required"] == ["id", "name"] and flagged_of(result) == [3000]
    assert len(decisions(result, "record_or_map")) == 1  # the entry decided with the object was forgotten
    off = run(documents, tmp_path, None, EXCEPTIONS)
    assert all(valid(off, documents)) and off.document.get("required") != ["id", "name"]


def test_the_would_have_loosened_list_of_a_flagged_document(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    documents = [*({"id": index % 100, "name": "n"} for index in range(400)), {"id": 10**9, "name": "n"}]
    monkeypatch.setattr(OutlierDetector, "document_scores", lambda self, store, ctx: {ISOLATION_FOREST: np.array([0.1] * 400 + [0.9])})
    result = run(documents, tmp_path, {IFOREST_SCORE: 0.5})
    (entry,) = result.report["outliers"]["items"]
    assert (entry["kind"], entry["document"]) == ("document", 400)
    assert entry["techniques"] == [{"technique": ISOLATION_FOREST, "score": 0.9, "threshold": 0.5}]
    assert entry["loosened"] == ["/properties/id/maximum"] and result.document["properties"]["id"]["maximum"] < 10**9
    assert valid(result, documents) == [True] * 400 + [False]
    # A flagged document the schema accepts would have loosened nothing.
    monkeypatch.setattr(OutlierDetector, "document_scores", lambda self, store, ctx: {ISOLATION_FOREST: np.array([0.9] + [0.1] * 400)})
    same, other = run(documents, tmp_path, {IFOREST_SCORE: 0.5}).report["outliers"]["items"]
    assert (same["kind"], same["document"], same["loosened"]) == ("document", 0, [])
    # The large number is now among the documents inferred from, and is set aside as a value.
    assert (other["kind"], other["path"], other["document"], other["loosened"]) == ("value", "$.id", 400, ["maximum"])


def test_value_flags_that_cover_every_document_are_discarded(tmp_path: Path) -> None:
    words = [f"s{index}" for index in range(10_000)]
    documents = [{"a": [*range(10_000), "x"], "b": words}, {"a": list(range(10_000)), "b": [*words, 5]}]
    result = run(documents, tmp_path)
    assert result.report["outliers"] == {"items": [], "abandoned": ALL_FLAGGED, "discarded": 2}
    assert flagged_of(result) == [] and all(valid(result, documents))
    assert result.document["properties"]["a"]["items"]["type"] == ["integer", "string"]
    assert not decisions(result, EXCEPTION_KIND)  # the second inference builds no candidate that rejects rows, and the first one's entries are gone
    # One of the two alone is flagged and stays flagged.
    one = run([documents[0], {"a": list(range(10_000)), "b": words}], tmp_path)
    assert flagged_of(one) == [0] and [entry["pointer"] for entry in one.report["outliers"]["items"]] == ["/a/10000"]
    assert outliers.flagged_documents is not None
