"""Property 32: Missing artifacts degrade to fallbacks (Requirements 20.6, 21.10, 22.14, 24.9).

Model_Bundles with a random subset of the Learned_Thresholds removed or set
to a value that is not admissible, and a random subset of the
Decision_Models removed or trained for another featurizer. The run
completes and its schema accepts every document. The expected substitutions
are worked out here from the bundle and the toggles; the report must list
exactly those, and no decision may show a Technique that lacked something.

The Semantic_Type_Classifier waits for task 57: no implemented Technique
asks for it yet. No bundle here has a Corpus_Index or the Learned_Threshold
of the suggestions, so ``corpus.name_suggest`` lacks both in every run where
it is enabled, and the two substitutions are expected; task 50.7 makes them
states that are drawn like the others.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry, thresholds
from jsinfer.io.validator import Validator
from tests.conftest import write_bundle
from tests.pipeline_runs import JUDGMENTS, VALID_THRESHOLDS, Model, artifact, run, run_collections, run_settings

BAD: dict[str, list[Any]] = {
    "lsh.keyset_jaccard": [-0.1, 1.5, "0.5"], "dbscan.eps": [0, 1.01, None], "dbscan.min_samples": [0, 2.5, True],
    "hdbscan.min_cluster_size": [1, 2.5, "2"], "cooccur.min_support": [0, 1.5, -1], "cooccur.min_confidence": [-1, 1.0001, [0.5]],
    "tagged.branch_support": [0, 1.2, "0.2"], "exclusion.min_confidence": [-0.5, 1.5, "0.9"],
    "iforest.score": [-0.1, 1.5, "0.6"], "lof.score": [-1, "2", None], "lof.n_neighbors": [0, 2.5, True],
}  # fmt: skip
"""Values outside the admissible range, or no number at all. ``None`` is what an absent value reads as."""

MISSING = "missing"
THRESHOLD_STATES = st.fixed_dictionaries({name: st.sampled_from(["valid", "valid", MISSING, *BAD[name]]) for name in VALID_THRESHOLDS})
MODEL_STATES = st.fixed_dictionaries({kind: st.sampled_from([(0.9, 0.1), (0.2, 0.8), MISSING, "feature-spec"]) for kind in JUDGMENTS.values()})


def consulted(kind: str, enabled: dict[str, bool]) -> bool:
    """Whether the toggles let the kind's Decision_Model be asked: without the enum estimation none judges an enum (15.7)."""
    return kind != "closed_or_open_enum" or enabled["values.enum_estimation"]


def expected_substitutions(states: dict[str, Any], models: dict[str, Any], enabled: dict[str, bool]) -> dict[tuple[str, str, str], str]:
    """The reason of every (threshold or artifact, Technique, kind) an enabled Technique asks for in vain."""
    out = {}
    for name, state in states.items():
        spec = thresholds.THRESHOLDS[name]
        if state != "valid" and enabled[spec.technique]:
            out[name, spec.technique, spec.decision_point] = MISSING if state in (MISSING, None) else "invalid"
    for technique, kind in JUDGMENTS.items():
        if enabled[technique] and consulted(kind, enabled) and isinstance(models[kind], str):
            out[artifact(kind), technique, kind] = models[kind]
    if enabled["corpus.name_suggest"]:  # the threshold where the Technique reads one, the index where it reads none (50.7 varies both)
        out["corpus.suggest_min_confidence", "corpus.name_suggest", "suggestion"] = MISSING
        out["corpus.index", "corpus.name_suggest", "string_constraint"] = MISSING
    return out


# Feature: json-schema-inference, Property 32: Missing artifacts degrade to fallbacks
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), states=THRESHOLD_STATES, models=MODEL_STATES)
def test_a_missing_artifact_gives_the_fallback_and_one_substitution(
    documents: list[Any], values: dict[str, Any], states: dict[str, Any], models: dict[str, Any]
) -> None:  # fmt: skip
    held = {name: {"value": VALID_THRESHOLDS[name] if state == "valid" else state} for name, state in states.items() if state != MISSING}
    # A Decision_Model listed in a bundle with another featurizer's specification is refused before its file is read.
    foreign = [kind for kind, state in models.items() if state == "feature-spec"]
    with tempfile.TemporaryDirectory() as directory:
        bundle = write_bundle(
            Path(directory) / "bundle", thresholds=held, files={f"models/{kind}.joblib": b"never read" for kind in foreign},
            artifacts={artifact(kind): f"models/{kind}.joblib" for kind in foreign}, feature_spec={"version": "other", "entries": {}},
        )  # fmt: skip
        stubs = {artifact(kind): Model(*state) for kind, state in models.items() if not isinstance(state, str)}
        done = run(documents, {**values, "model_bundle": str(bundle)}, stubs)
    result = done.result

    # The run completed, and its schema is sound.
    assert result.report["status"] == {"state": "ok"}
    validator = Validator()
    compiled = validator.compile(json.loads(result.schema_bytes))
    flagged = set(done.emission.flagged)
    assert all(validator.is_valid(compiled, document) for index, document in enumerate(documents) if index not in flagged)

    # One substitution for each thing an enabled Technique lacks, with the reason, and no other.
    enabled = dict(result.config.techniques)
    expected = expected_substitutions(states, models, enabled)
    listed = result.report["substitutions"]
    assert {(entry["name"], entry["technique"], entry["kind"]): entry["reason"] for entry in listed} == expected and len(listed) == len(expected)
    lacking = {technique: reason for (_, technique, _), reason in sorted(expected.items())}
    usable = {technique for technique, on in enabled.items() if on and technique not in lacking}
    for entry in listed:
        spec = registry.decision_point(entry["kind"])
        others = [technique for technique in spec.serving if technique in usable]
        assert entry["fallback"] == (", ".join(others) if others else spec.fallback_doc)
    fallbacks = {entry["kind"]: registry.decision_point(entry["kind"]).fallback_doc for entry in listed}
    assert all(fallbacks.values())

    # No Technique that lacks something produced a candidate or a Constraint, or read a threshold.
    for entry in result.report["decisions"]:
        assert not {candidate.get("technique") for candidate in entry["candidates"]} & lacking.keys()
        if entry["kind"] not in models:
            continue
        technique = next(name for name, kind in JUDGMENTS.items() if kind == entry["kind"])
        withheld = "withheld" in entry.get("details", {})
        if not consulted(entry["kind"], enabled):
            assert entry["method"] == "fallback" and entry["selected"] == "open"
        elif technique in usable and not withheld:
            assert entry["method"] == "decision_model"
        elif not withheld:  # by description length while `decide.mdl` is on and serves the kind, else the constant or the priority order
            assert entry["method"] != "decision_model"
            assert entry["method"] == "mdl" or not enabled["decide.mdl"]
            if entry["method"] in ("mdl", "fallback"):
                assert entry["details"]["fallback"] == {"technique": technique, "reason": "missing-model" if technique in lacking else "disabled"}
    assert result.schema is not None
    assert not {record.technique for record in result.schema.provenance.values()} & lacking.keys()
    assert not {entry["name"] for entry in result.report["thresholds"]} & {name for name, state in states.items() if state != "valid"}
    if "rules.cooccurrence" in lacking and not enabled["groups.fpgrowth_slim"]:  # a Field_Group is written under the same keyword
        assert b'"dependentRequired"' not in result.schema_bytes
