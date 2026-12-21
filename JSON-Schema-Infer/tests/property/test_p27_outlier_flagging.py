"""Property 27: Outlier flagging and exclusion (Requirements 17.1, 17.4, 17.5, 17.9).

The scores of the two score Techniques are generated, with their
Learned_Thresholds, and stand in for the ones the Outlier_Detector computes:
a document is flagged exactly when the score of a Technique in effect is
strictly above that Technique's threshold, first through
``flags_from_scores`` alone and then in a whole run. Many scores are drawn
equal to a threshold, where the strict comparison decides.

The whole runs are on collections part of which hold documents and values
that do not belong, with every Technique toggled and the share of the values
a candidate may set aside drawn, so that the walk flags values and structural
forms as well. In each run:

- the flagged whole documents are those of the scores, unless they are every
  document, and then none is and the report says outlier exclusion was
  abandoned and how many Flagged_Items were discarded;
- there is exactly one Inference_Report entry per Flagged_Item, with the
  document, the Path, where the value stands, the Techniques with what was
  compared, and what the item would have loosened or added;
- the Flagged_Documents of the Certificate are the documents of the entries;
- the Support of the root ``type`` counts the documents that are no
  Flagged_Item, and no Support counts more values than there are outside
  the flagged ones;
- every document that is no Flagged_Document is accepted.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.decide.context import make_context
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.fitting import _WithThresholds
from jsinfer.robust.outliers import ALL_FLAGGED, EXCEPTIONS, IFOREST_SCORE, ISOLATION_FOREST, KIND, LOF, LOF_SCORE, SCORE_THRESHOLD, OutlierDetector
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, outlier_collections, run, run_collections, run_settings

LEVELS = [0.0, 0.25, 0.5, 0.75, 1.0, 2.0]
"""The scores and the thresholds are drawn from the same few values, so that a score often equals its threshold."""


@pytest.fixture(scope="module")
def bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[tuple[float, float], str]:
    """A Model_Bundle for each pair of thresholds drawn."""
    root = Path(tmp_path_factory.mktemp("p27"))
    held = {}
    for at, iforest in enumerate(LEVELS[:-1]):  # an Isolation Forest threshold is at most 1
        for lof in LEVELS:
            values = {**VALID_THRESHOLDS, IFOREST_SCORE: iforest, LOF_SCORE: lof}
            held[iforest, lof] = str(write_bundle(root / f"b{at}-{LEVELS.index(lof)}", thresholds={name: {"value": value} for name, value in values.items()}))
    return held


@st.composite
def scored(draw: st.DrawFn, n: int) -> dict[str, list[float]]:
    return {technique: draw(st.lists(st.sampled_from(LEVELS), min_size=n, max_size=n)) for technique in (ISOLATION_FOREST, LOF)}


def expected(scores: dict[str, list[float]], limits: dict[str, float], enabled: dict[str, bool], n: int) -> list[int]:
    return [doc for doc in range(n) if any(enabled[technique] and scores[technique][doc] > limits[technique] for technique in scores)]


# Feature: json-schema-inference, Property 27: Outlier flagging and exclusion
@given(n=st.integers(1, 12), data=st.data(), iforest=st.sampled_from(LEVELS[:-1]), lof=st.sampled_from(LEVELS), on=st.tuples(st.booleans(), st.booleans()))
def test_a_document_is_flagged_exactly_when_an_enabled_score_strictly_exceeds_its_threshold(
    bundles: dict[tuple[float, float], str], n: int, data: st.DataObject, iforest: float, lof: float, on: tuple[bool, bool]
) -> None:  # fmt: skip
    scores = data.draw(scored(n), label="scores")
    limits, enabled = {ISOLATION_FOREST: iforest, LOF: lof}, dict(zip((ISOLATION_FOREST, LOF), on, strict=True))
    config = RunConfiguration.resolve({TECHNIQUES_PREFIX + technique: state for technique, state in enabled.items()})
    ctx = make_context(config, ModelBundle.open(bundles[iforest, lof]))
    detector = OutlierDetector()
    given_scores = {technique: np.array(scores[technique]) for technique in SCORE_THRESHOLD if ctx.in_effect(technique, KIND)[0]}
    assert set(given_scores) == {technique for technique, state in enabled.items() if state}
    flags = detector.flags_from_scores(given_scores, ctx)
    want = expected(scores, limits, enabled, n)
    assert flags.documents().tolist() == want and sorted(detector.reasons) == want
    for doc, reasons in detector.reasons.items():
        assert reasons == [
            {"technique": technique, "score": scores[technique][doc], "threshold": limits[technique]}
            for technique in (ISOLATION_FOREST, LOF) if enabled[technique] and scores[technique][doc] > limits[technique]
        ]  # fmt: skip
    (entry,) = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == KIND]
    assert entry["path"] == "$" and (entry["method"] == "fallback") == (not any(on))
    assert entry["selected"] == ("flagged" if want else "not_flagged")
    assert _WithThresholds is not None


# Feature: json-schema-inference, Property 27: Outlier flagging and exclusion
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(
    documents=st.one_of(outlier_collections(), run_collections()), values=run_settings(), models=MODELS, iforest=st.sampled_from(LEVELS[:-1]),
    lof=st.sampled_from(LEVELS), quiet=st.booleans(), data=st.data(),
)  # fmt: skip
def test_flagged_items_are_excluded_and_reported_once(
    bundles: dict[tuple[float, float], str], documents: list[Any], values: dict[str, Any], models: dict[str, Any], iforest: float, lof: float,
    quiet: bool, data: st.DataObject,
) -> None:  # fmt: skip
    n = len(documents)
    # In the quiet runs no score is above a threshold, and only the walk flags.
    scores = {ISOLATION_FOREST: [0.0] * n, LOF: [0.0] * n} if quiet else data.draw(scored(n), label="scores")
    done = run(documents, {**values, "model_bundle": bundles[iforest, lof]}, models, scores=scores)
    result, report = done.result, done.result.report
    enabled = {technique: result.config.techniques[technique] for technique in (ISOLATION_FOREST, LOF)}
    want = expected(scores, {ISOLATION_FOREST: iforest, LOF: lof}, enabled, n)
    items, outliers = report["outliers"]["items"], report["outliers"]
    whole = [item for item in items if item["kind"] == "document"]
    values_flagged = [item for item in items if item["kind"] == "value"]
    assert len(whole) + len(values_flagged) == len(items)

    # 17.1 and 17.9: the documents of the scores, or none when they are every document.
    if len(want) == n:
        assert whole == [] and outliers["abandoned"] == ALL_FLAGGED and outliers["discarded"] >= n
    elif "abandoned" not in outliers:
        assert sorted(item["document"] for item in whole) == want  # the report lists its entries in canonical order, not by number
    else:
        # The values the walk flagged, with the documents of the scores, covered every document: every flag was discarded.
        assert items == [] and outliers["abandoned"] == ALL_FLAGGED and outliers["discarded"] > len(want)
    assert EXCEPTIONS in {name for name, state in result.config.techniques.items() if state} or not values_flagged

    # 17.5: one entry per Flagged_Item, each with what the criterion lists.
    assert len({(item["document"], item["pointer"]) for item in items}) == len(items)
    for item in whole:
        assert (item["path"], item["pointer"]) == ("$", "") and isinstance(item["loosened"], list)
        assert item["techniques"] and all(reason["score"] > reason["threshold"] and enabled[reason["technique"]] for reason in item["techniques"])
    for item in values_flagged:
        (reason,) = item["techniques"]
        assert reason["technique"] == EXCEPTIONS and reason["description_length"] < reason["compared_with"]
        assert isinstance(item["loosened"], list) and (item["loosened"] or "variant" in item)
        assert item["document"] not in want  # a value of a flagged document is no Observation of the walk
    flagged = sorted({item["document"] for item in items})
    assert json.loads(result.certificate)["flagged"] == flagged == list(done.emission.flagged) and len(flagged) < n

    # 17.4: the Flagged_Items are in no Support.
    records = json.loads(result.provenance.to_bytes())["records"]
    at_root = len([item for item in items if item["pointer"] == ""])
    for pointer in ("/type", "/anyOf/0"):
        if pointer in records:
            assert records[pointer]["support"]["total"] == n - at_root, pointer
    (counts,) = (entry for entry in report["soundness"] if entry["kind"] == "counts")
    assert (counts["validated"], counts["flagged"]) == (n - len(flagged), len(flagged))

    validator = Validator()
    compiled = validator.compile(json.loads(result.schema_bytes))
    assert all(validator.is_valid(compiled, documents[index]) for index in range(n) if index not in flagged)
