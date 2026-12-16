"""Property 30: DecisionEngine resolution order.

A generated Decision_Point (any registered kind), a generated candidate
list, stub Decision_Models with fixed probabilities and a random toggle
state are given to the engine, with every Technique of the registry
treated as implemented. The stub scores and order keys come from small
ranges, so ties at every level of the tie chain are common.

The test holds its own statement of the resolution order (``expected``),
written as a specification and sharing no code with the engine, and
compares the method, the selected outcome, the Confidence, the rejected
rows and every recorded candidate with what the engine returned and wrote
to the report.
"""

from __future__ import annotations

import dataclasses
import math
from pathlib import Path
from typing import Any
from unittest import mock

import numpy as np
import pytest
from hypothesis import given

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import DECISION_MODEL_COMPARISON, MDL_COMPARISON
from jsinfer.core.schema_model import node_from_document
from jsinfer.core.views import FlagSet, root_view
from jsinfer.decide.context import make_context
from jsinfer.decide.engine import Candidate, DecisionPoint
from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.mdl.scorer import Score
from tests.conftest import write_bundle
from tests.strategies import EXCEPTION_ENCODING, decision_cases

VIEW = root_view(build_store([{"a": 1}, {"a": 2}, {"b": "x"}, {"b": "y"}], 3), FlagSet())
EVERY_TECHNIQUE = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
PREFERRED = {"record_or_map": "record", "tuple_or_list": "list", "array_pattern": "plain_array", "closed_or_open_enum": "open"}


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> ModelBundle:
    return ModelBundle.open(write_bundle(Path(tmp_path_factory.mktemp("p30")) / "bundle"))


class Model:
    def __init__(self, probabilities: tuple[float, float]) -> None:
        self.probabilities = probabilities

    def predict_proba(self, features: Any) -> np.ndarray:
        return np.array([self.probabilities])


def dl(c: dict[str, Any]) -> int:
    return sum(c["bits"])


def label(c: dict[str, Any]) -> str:
    return c["outcome"] if isinstance(c["outcome"], str) else str(c["outcome"])


def mandated(case: dict[str, Any], c: dict[str, Any]) -> Any:
    """The place the kind's mandated tie rule gives a candidate; lower wins."""
    kind = case["kind"]
    if kind in PREFERRED:
        return 0 if c["outcome"] == PREFERRED[kind] else 1
    if kind == "string_constraint":
        return (0, 0) if c["pattern"] is None else (1, c["pattern"].count("|") + 1)
    if kind == "bound":
        return (1, 0) if isinstance(c["outcome"], str) else (0, abs(c["outcome"] - case["extreme"]))
    if kind == "value_exception":
        return 1 if c["rejects"] else 0
    return 0


def posterior(pool: list[dict[str, Any]], selected: dict[str, Any]) -> float:
    return 2.0 ** -dl(selected) / math.fsum(2.0 ** -dl(c) for c in pool)


def expected(case: dict[str, Any]) -> dict[str, Any]:
    """The resolution order, restated."""
    kind, off = case["kind"], set(case["off"])
    spec = registry.decision_point(kind)
    gates = dict(spec.gates)

    def rank(c: dict[str, Any]) -> int:
        return spec.serving.index(c["technique"]) if c["technique"] in spec.serving else len(spec.serving)

    def on(technique: str) -> bool:
        return technique not in off and gates.get(technique) not in off

    exceptions_on = EXCEPTION_ENCODING not in off
    withheld = [c for c in case["candidates"] if c["withheld"]]
    offered = [c for c in case["candidates"] if not c["withheld"] and (c["technique"] is None or on(c["technique"])) and (exceptions_on or not c["rejects"])]
    offered.sort(key=lambda c: (rank(c), c["order"], label(c)))
    bearing = [c for c in offered if c["rejects"]]

    def chain(c: dict[str, Any]) -> tuple[Any, ...]:
        return (dl(c), bool(c["rejects"]), mandated(case, c), c["bits"][0], rank(c), c["order"], label(c))

    def by_length(pool: list[dict[str, Any]]) -> dict[str, Any]:
        selected = min(pool, key=chain)
        return {"method": "mdl", "selected": selected, "pool": pool, "confidence": posterior(pool, selected), "scores": {label(c): float(dl(c)) for c in pool}}

    def exception_check(result: dict[str, Any]) -> dict[str, Any]:
        winner = result["selected"]
        if winner["rejects"] or not bearing:
            return result
        best = min(bearing, key=lambda c: (dl(c), mandated(case, c), c["bits"][0], c["order"], label(c)))
        return by_length([winner, *bearing]) | {"selected": best, "confidence": posterior([winner, *bearing], best)} if dl(best) < dl(winner) else result

    # 1. the Decision_Model, the weakly supervised one when that Technique is on and the bundle holds it
    model_technique = next((t for t in spec.serving if t.startswith("decide.dm_")), None)
    weak = case["models"]["weak"] if "decide.weak_supervision" not in off else None
    probabilities = weak or case["models"]["synthetic"]
    if model_technique and on(model_technique) and probabilities and not withheld:
        classes = {c["outcome"]: c for c in offered if not c["rejects"]}
        first, second = (classes[name] for name in JUDGMENT_CLASSES[kind])
        if probabilities[0] == probabilities[1]:
            return exception_check(by_length([first, second]))
        selected = first if probabilities[0] > probabilities[1] else second
        scores = {label(first): probabilities[0], label(second): probabilities[1]}
        return exception_check({"method": "decision_model", "selected": selected, "pool": [first, second], "confidence": max(probabilities), "scores": scores})
    # 2. the description length
    if offered and ("decide.mdl" not in off or spec.always_mdl):
        return by_length(offered)
    # 3. the registry priority
    if any(c["technique"] is not None for c in offered):
        widening = [c for c in offered if not c["rejects"]]
        return exception_check({"method": "priority", "selected": (widening or offered)[0], "pool": offered, "confidence": None, "scores": None})
    # 4. the Fallback_Behavior
    constant = spec.fallback(VIEW)
    return {"method": "fallback", "outcome": constant, "selected": next((c for c in offered if c["outcome"] == constant), None), "pool": offered, "confidence": None, "scores": None}


# Feature: json-schema-inference, Property 30: DecisionEngine resolution order
@given(decision_cases())
def test_decision_engine_resolution_order(bundle: ModelBundle, case: dict[str, Any]) -> None:
    kind = case["kind"]
    # The Techniques stand in for "a Technique that produced a candidate": none of them reads a Learned_Threshold here.
    with mock.patch.object(registry, "TECHNIQUES", EVERY_TECHNIQUE), mock.patch.object(thresholds, "THRESHOLDS", {}):
        config = RunConfiguration.resolve({f"techniques.{id}": False for id in case["off"]})
        models = {f"dm.{kind}.{trained}": Model(p) for trained, p in case["models"].items() if p is not None}
        ctx = make_context(config, bundle, models=models)
        candidates = [
            Candidate(
                c["technique"], c["order"], node_from_document({"pattern": c["pattern"]} if c["pattern"] else {}), c["outcome"], c["rejects"],
                {"documents": 1} if c["withheld"] else None, Score(c["bits"][0], c["bits"][1] + c["bits"][2], c["bits"][2], len(c["rejects"]), 4),
            )
            for c in case["candidates"]
        ]  # fmt: skip
        decision = ctx.engine.resolve(DecisionPoint(kind, VIEW.path, {"extreme": case["extreme"]}), candidates, VIEW, lambda: np.zeros((1, 2)))
        want = expected(case)
        (entry,) = ctx.report.build()["decisions"]

    # The method, the outcome, the rows a winning exception-bearing candidate rejects.
    selected = want["selected"]
    assert decision.method == entry["method"] == want["method"]
    assert decision.outcome == (selected["outcome"] if want["method"] != "fallback" else want["outcome"])
    assert entry["selected"] == (label(selected) if want["method"] != "fallback" else want["outcome"])
    assert tuple(decision.rejects) == (selected["rejects"] if selected is not None and want["method"] != "fallback" else ())
    if selected is None:
        assert decision.selected is None
    else:
        assert (decision.selected.technique, decision.selected.outcome) == (selected["technique"], selected["outcome"])

    # Every candidate that took part is recorded once, with its score; no other candidate is.
    recorded = {c.outcome: c for c in decision.resolution.candidates}
    assert len(recorded) == len(decision.resolution.candidates) == len(entry["candidates"])
    listed = {label(c): c for c in want["pool"]}
    if want["method"] == "fallback" and selected is None:
        assert recorded.keys() == listed.keys() | {want["outcome"]}
    else:
        assert recorded.keys() == listed.keys()
    for name, c in listed.items():
        assert recorded[name].technique == c["technique"]
        if want["method"] == "mdl":
            assert recorded[name].score == dl(c) and recorded[name].model_bits == c["bits"][0] and recorded[name].exception_bits == c["bits"][2]
            assert recorded[name].data_bits == c["bits"][1] + c["bits"][2] and (recorded[name].n_rejected, recorded[name].n_scored) == (len(c["rejects"]), 4)
        elif want["method"] == "decision_model":
            assert recorded[name].score == want["scores"][name] and recorded[name].model_bits is None
        else:
            assert recorded[name].score is None and recorded[name].model_bits is None
    off = set(case["off"])
    for c in case["candidates"]:
        if c["withheld"] or (c["rejects"] and EXCEPTION_ENCODING in off) or (c["technique"] is not None and c["technique"] in off):
            # Withheld, or its Technique is off: it takes part in nothing. (The constant of a Fallback_Behavior is
            # recorded under its own name, which may be the outcome such a candidate had.)
            assert label(c) not in recorded or (want["method"] == "fallback" and selected is None and label(c) == want["outcome"])

    # The Confidence and the cut-off.
    if want["confidence"] is None:
        assert decision.confidence is None and decision.template.confidence is None
    else:
        assert math.isclose(decision.confidence, want["confidence"], rel_tol=1e-12) and entry["details"]["confidence"] == decision.confidence
    if want["method"] == "mdl":
        assert decision.cutoff.source == MDL_COMPARISON and decision.cutoff.scores == want["scores"]
    elif want["method"] == "decision_model":
        assert decision.cutoff.source == DECISION_MODEL_COMPARISON and decision.cutoff.scores == want["scores"]
        trained = "weak" if case["models"]["weak"] and "decide.weak_supervision" not in off else "synthetic"
        assert decision.details["decision_model"] == f"dm.{kind}.{trained}"
    else:
        assert decision.cutoff is None and "cutoff" not in entry
    assert decision.template.resolution == decision.resolution and decision.template.cutoff == decision.cutoff
    assert decision.template.technique.startswith("fallback:") == (want["method"] == "fallback")
