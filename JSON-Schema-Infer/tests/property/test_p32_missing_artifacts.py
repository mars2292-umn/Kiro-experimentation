"""Property 32: Missing artifacts degrade to fallbacks (Requirements 20.6, 21.10, 22.14, 24.9).

Model_Bundles with a random subset of the Learned_Thresholds removed or set
to a value that is not admissible, a random subset of the Decision_Models
removed or trained for another featurizer, and the Corpus_Index and its
file of Path sets each there, removed, or with other bytes than the manifest
records. The run completes and its schema accepts every document. The
expected substitutions are worked out here from the bundle and the toggles;
the report must list exactly those, and no decision may show a Technique
that lacked something.

The suggestions need the Corpus_Index at both kinds they serve and
``corpus.suggest_min_confidence`` at ``suggestion``, where the threshold is
looked at first: without either none is made. The nearest-schema lookup
needs the index and then the Path sets; its substitution has the kind
``nearest``, and the report says ``missing_index``.

The Semantic_Type_Classifier waits for task 57: no implemented Technique
asks for it yet.
"""

from __future__ import annotations

import json
import tempfile
from pathlib import Path
from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry, thresholds
from jsinfer.corpus.advisor import NO_LOOKUP
from jsinfer.corpus.index import index_bytes, indexed_schema, paths_bytes
from jsinfer.io.load import load_schema
from jsinfer.io.validator import Validator
from tests.conftest import write_bundle
from tests.pipeline_runs import JUDGMENTS, VALID_THRESHOLDS, Model, artifact, run, run_collections, run_settings

BAD: dict[str, list[Any]] = {
    "lsh.keyset_jaccard": [-0.1, 1.5, "0.5"], "dbscan.eps": [0, 1.01, None], "dbscan.min_samples": [0, 2.5, True],
    "hdbscan.min_cluster_size": [1, 2.5, "2"], "cooccur.min_support": [0, 1.5, -1], "cooccur.min_confidence": [-1, 1.0001, [0.5]],
    "tagged.branch_support": [0, 1.2, "0.2"], "exclusion.min_confidence": [-0.5, 1.5, "0.9"],
    "iforest.score": [-0.1, 1.5, "0.6"], "lof.score": [-1, "2", None], "lof.n_neighbors": [0, 2.5, True],
    "corpus.suggest_min_confidence": [-0.1, 1.5, "0.5"],
    "keys.min_confidence": [-0.1, 1.5, "0.9"], "ind.min_confidence": [-1, 1.0001, None], "fd.min_confidence": [-0.5, 2, [0.9]],
}  # fmt: skip
"""Values outside the admissible range, or no number at all. ``None`` is what an absent value reads as."""

MISSING = "missing"
VALID = {**VALID_THRESHOLDS, "corpus.suggest_min_confidence": 0.0}
THRESHOLD_STATES = st.fixed_dictionaries({name: st.sampled_from(["valid", "valid", MISSING, *BAD[name]]) for name in VALID})

NAME_SUGGEST, NEAREST = "corpus.name_suggest", "corpus.nearest_schema"
INDEX, PATHS = "corpus.index", "corpus.paths"
CORPUS_FILES = {INDEX: "corpus/index.sqlite", PATHS: "corpus/paths.jsonl"}
CORPUS_STATES = st.fixed_dictionaries({name: st.sampled_from(["valid", "valid", MISSING, "checksum"]) for name in CORPUS_FILES})
_KNOWN = [
    indexed_schema("people", "known", load_schema({"type": "object", "properties": {"id": {"minimum": 0}, "name": {"minLength": 1}, "a": {"maxLength": 40}}}), 8, 1000),
    indexed_schema("tags", "known", load_schema({"type": "object", "properties": {"tag": {"enum": ["x", "y"]}, "b": {"format": "date"}, "kind": {"minLength": 1}}}), 8, 1000),
]
CORPUS_BYTES = {INDEX: index_bytes(_KNOWN), PATHS: paths_bytes(_KNOWN)}
MODEL_STATES = st.fixed_dictionaries({kind: st.sampled_from([(0.9, 0.1), (0.2, 0.8), MISSING, "feature-spec"]) for kind in JUDGMENTS.values()})


def consulted(kind: str, enabled: dict[str, bool]) -> bool:
    """Whether the toggles let the kind's Decision_Model be asked: without the enum estimation none judges an enum (15.7)."""
    return kind != "closed_or_open_enum" or enabled["values.enum_estimation"]


def expected_substitutions(states: dict[str, Any], models: dict[str, Any], corpus: dict[str, str], enabled: dict[str, bool]) -> dict[tuple[str, str, str], str]:
    """The reason of every (threshold or artifact, Technique, kind) an enabled Technique asks for in vain."""
    out = {}
    for name, state in states.items():
        spec = thresholds.THRESHOLDS[name]
        if state != "valid" and enabled[spec.technique]:
            out[name, spec.technique, spec.decision_point] = MISSING if state in (MISSING, None) else "invalid"
    for technique, kind in JUDGMENTS.items():
        if enabled[technique] and consulted(kind, enabled) and isinstance(models[kind], str):
            out[artifact(kind), technique, kind] = models[kind]
    index, paths = corpus[INDEX], corpus[PATHS]
    if enabled[NAME_SUGGEST] and index != "valid":
        out[INDEX, NAME_SUGGEST, "string_constraint"] = index
        if states["corpus.suggest_min_confidence"] == "valid":  # else the threshold is what the Technique lacks there
            out[INDEX, NAME_SUGGEST, "suggestion"] = index
    if enabled[NEAREST] and index != "valid":
        out[INDEX, NEAREST, "nearest"] = index
    elif enabled[NEAREST] and paths != "valid":
        out[PATHS, NEAREST, "nearest"] = paths
    return out


# Feature: json-schema-inference, Property 32: Missing artifacts degrade to fallbacks
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), states=THRESHOLD_STATES, models=MODEL_STATES, corpus=CORPUS_STATES)
def test_a_missing_artifact_gives_the_fallback_and_one_substitution(
    documents: list[Any], values: dict[str, Any], states: dict[str, Any], models: dict[str, Any], corpus: dict[str, str]
) -> None:  # fmt: skip
    held = {name: {"value": VALID[name] if state == "valid" else state} for name, state in states.items() if state != MISSING}
    # A Decision_Model listed in a bundle with another featurizer's specification is refused before its file is read.
    foreign = [kind for kind, state in models.items() if state == "feature-spec"]
    with tempfile.TemporaryDirectory() as directory:
        there = [name for name, state in corpus.items() if state != MISSING]
        bundle = write_bundle(
            Path(directory) / "bundle", thresholds=held,
            files={**{f"models/{kind}.joblib": b"never read" for kind in foreign}, **{CORPUS_FILES[name]: CORPUS_BYTES[name] for name in there}},
            artifacts={**{artifact(kind): f"models/{kind}.joblib" for kind in foreign}, **{name: CORPUS_FILES[name] for name in there}},
            feature_spec={"version": "other", "entries": {}},
        )  # fmt: skip
        for name, state in corpus.items():
            if state == "checksum":  # other bytes than the manifest's digest is of
                (bundle / CORPUS_FILES[name]).write_bytes(CORPUS_BYTES[name] + b"\n")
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
    expected = expected_substitutions(states, models, corpus, enabled)
    listed = result.report["substitutions"]
    assert {(entry["name"], entry["technique"], entry["kind"]): entry["reason"] for entry in listed} == expected and len(listed) == len(expected)
    lacking = {technique: reason for (_, technique, _), reason in sorted(expected.items())}
    lacking_at = {(technique, kind) for _, technique, kind in expected}  # a Technique that serves two kinds may lack something at one of them
    usable = {technique for technique, on in enabled.items() if on and technique not in lacking}
    for entry in listed:
        if entry["kind"] == "nearest":  # the lookup serves no Decision_Point
            assert (entry["technique"], entry["fallback"]) == (NEAREST, NO_LOOKUP)
            continue
        spec = registry.decision_point(entry["kind"])
        others = [technique for technique in spec.serving if technique in usable]
        assert entry["fallback"] == (", ".join(others) if others else spec.fallback_doc)
    fallbacks = {entry["kind"]: registry.decision_point(entry["kind"]).fallback_doc for entry in listed if entry["kind"] != "nearest"}
    assert all(fallbacks.values())

    # Without the index or the threshold no suggestion is made; without the index or its Path sets nothing is looked up.
    if NAME_SUGGEST in lacking or not enabled[NAME_SUGGEST]:
        assert not any(entry["kind"] == "suggestion" for entry in [*result.report["decisions"], *result.report["rejected"]])
    (nearest,) = result.report["nearest"]
    if not enabled[NEAREST]:
        assert nearest["status"] == "disabled"
    elif NEAREST in lacking:
        (name,) = [name for (name, technique, _) in expected if technique == NEAREST]
        assert (nearest["status"], nearest["artifact"], nearest["reason"]) == ("missing_index", name, lacking[NEAREST])
    else:
        assert nearest["status"] in ("found", "not_found")

    # No Technique that lacks something produced a candidate or a Constraint, or read a threshold.
    for entry in result.report["decisions"]:
        assert not {(candidate.get("technique"), entry["kind"]) for candidate in entry["candidates"]} & lacking_at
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
    whole = {technique for technique in lacking if all((technique, kind) in lacking_at for kind in registry.serves(technique))}
    assert not {record.technique for record in result.schema.provenance.values()} & whole
    assert not {entry["name"] for entry in result.report["thresholds"]} & {name for name, state in states.items() if state != "valid"}
    if "rules.cooccurrence" in lacking and not enabled["groups.fpgrowth_slim"]:  # a Field_Group is written under the same keyword
        assert b'"dependentRequired"' not in result.schema_bytes
