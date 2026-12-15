"""Property 31: Cut-off provenance (Requirements 20.1, 20.5, 20.7).

Every decision entry of a whole run and every Provenance_Record of its
schema is read back. A cut-off has one of the four sources of 20.1, the one
its method can have, with the value or the compared scores; a constant
Fallback_Behavior and a choice by priority alone say that none was applied.
In half the runs over-tight Constraints are put into the model, so that the
soundness stage resolves ``relaxation`` Decision_Points as well.

The reads are watched at the two readers, the only way to a Learned_Threshold
or a Resource_Parameter, and compared with the lists of the report.

Stub Decision_Models stand in until task 32 trains real ones.
"""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import thresholds
from jsinfer.core.provenance import to_json
from tests.conftest import write_bundle
from tests.pipeline_runs import JUDGMENTS, MODELS, VALID_THRESHOLDS, artifact, run, run_collections, run_settings
from tests.property.test_p09_soundness_bookkeeping import tighten

BUNDLE_ID = "p31-bundle"
CRITERIA = ("BIC",)  # the model-selection criteria in use


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return str(write_bundle(Path(tmp_path_factory.mktemp("p31")) / "bundle", thresholds=full, bundle_id=BUNDLE_ID))


def check_cutoff(method: str, cutoff: dict[str, Any] | None, candidates: list[dict[str, Any]], selected: str, listed: dict[str, Any]) -> None:
    """The cut-off of one resolution: its source fits the method, and it holds what was compared."""
    scores = {candidate["outcome"]: candidate["score"] for candidate in candidates if "score" in candidate}
    if method == "fallback":
        assert cutoff is None and not scores  # a constant outcome: no cut-off was applied
    elif method == "mdl":
        assert cutoff == {"source": "MDL comparison", "scores": scores} and len(scores) == len(candidates)
        assert scores[selected] == min(scores.values())
    elif method == "decision_model":
        assert cutoff == {"source": "Decision_Model comparison", "scores": scores} and len(scores) == len(candidates) == 2  # noqa: PLR2004
        assert scores[selected] == max(scores.values()) and all(0 <= score <= 1 for score in scores.values())
    else:
        assert method == "priority" and not scores  # a priority choice compares nothing; the producing Technique may have
        if cutoff is None:
            return
        assert len({"value", "scores"} & set(cutoff)) == 1
        if cutoff["source"] in CRITERIA:
            assert cutoff["scores"] and all(math.isfinite(score) for score in cutoff["scores"].values())
        else:
            # A registered Learned_Threshold of the Technique that was selected, with the value the bundle holds.
            (technique,) = (candidate["technique"] for candidate in candidates if candidate["outcome"] == selected)
            assert thresholds.THRESHOLDS[cutoff["source"]].technique == technique
            assert cutoff["value"] == VALID_THRESHOLDS[cutoff["source"]] == listed[cutoff["source"]]["value"]


# Feature: json-schema-inference, Property 31: Cut-off provenance
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, tight=st.booleans(), data=st.data())
def test_every_cutoff_has_its_source_and_every_read_is_listed(
    bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], tight: bool, data: st.DataObject
) -> None:  # fmt: skip
    values = {**values, "model_bundle": bundle}
    done = run(documents, values, models, change=(lambda model: tighten(model.root, data)) if tight else None)
    report, schema = done.result.report, done.result.schema
    listed = {entry["name"]: entry for entry in report["thresholds"]}

    for entry in report["decisions"]:
        check_cutoff(entry["method"], entry.get("cutoff"), entry["candidates"], entry["selected"], listed)
        details = entry.get("details", {})
        if entry["method"] == "decision_model":
            assert details["decision_model"] == artifact(entry["kind"]) and details["decision_model"] in models
            scores = dict(zip((c["outcome"] for c in entry["candidates"]), models[details["decision_model"]].probabilities, strict=True))
            assert entry["cutoff"]["scores"] == scores
        elif "decision_model" in details:  # equal probabilities, broken by description length: both comparisons are recorded
            assert entry["method"] == "mdl" and len(set(details["probabilities"].values())) == 1 and entry["kind"] in JUDGMENTS.values()
    assert any(entry["kind"] == "relaxation" for entry in report["decisions"]) == any(entry["kind"] == "relaxation" for entry in report["soundness"])

    assert schema is not None
    for record in schema.provenance.values():
        held = to_json(record)
        resolution = held.get("resolution")
        if resolution is None:  # a Baseline_Rule or a fixed step: nothing was chosen
            assert "cutoff" not in held
        else:
            check_cutoff(resolution["method"], held.get("cutoff"), resolution["candidates"], resolution["selected"], listed)

    # Every read is listed once with its value and origin, and nothing that was not read is.
    assert report["thresholds"] == [{"name": name, "value": done.thresholds[name], "bundle": BUNDLE_ID} for name in sorted(done.thresholds)]
    assert all(value == VALID_THRESHOLDS[name] for name, value in done.thresholds.items())
    expected = [{"name": name, "value": done.resources[name], "origin": "flag" if name in values else "default"} for name in sorted(done.resources)]
    assert report["resources"] == expected and done.resources["workers"] == 1
    assert all(done.resources[name] == values[name] for name in done.resources if name in values)
