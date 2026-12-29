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
looked at first: without either none is made. That holds for each of the two
suggesting Techniques, by the name and by the siblings (task 58), which read
the one threshold and the one index: each has its own substitutions. The
nearest-schema lookup
needs the index and then the Path sets; its substitution has the kind
``nearest``, and the report says ``missing_index``.

The Semantic_Type_Classifier (task 57.4) is a stub in the bundle, with a
mapping that gives its type a Pattern every printable ASCII string
satisfies. Its model is there, removed, of other bytes, or trained for
another featurizer; its mapping is there, removed, or of other bytes; and
``semantic.min_probability`` is one of the Learned_Thresholds above. The
threshold is looked at first, then the model, then the mapping: one
substitution names the first that is lacking, and then nothing in the report
or the schema comes from ``values.semantic_type``. A second test takes each
of these away alone, from a run in which the classifier's candidate is
emitted.
"""

from __future__ import annotations

import io
import json
import tempfile
from pathlib import Path
from typing import Any

import joblib
import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config import registry, thresholds
from jsinfer.corpus.advisor import NO_LOOKUP
from jsinfer.corpus.index import index_bytes, indexed_schema, paths_bytes
from jsinfer.io.load import load_schema
from jsinfer.io.validator import Validator
from jsinfer.learn.features import feature_spec
from jsinfer.values.patterns import CharClass, print_pattern, repeat
from tests.conftest import write_bundle
from tests.pipeline_runs import JUDGMENTS, KEEP_ALL, VALID_THRESHOLDS, Classifier, Model, artifact, run, run_collections, run_settings

BAD: dict[str, list[Any]] = {
    "lsh.keyset_jaccard": [-0.1, 1.5, "0.5"], "dbscan.eps": [0, 1.01, None], "dbscan.min_samples": [0, 2.5, True],
    "hdbscan.min_cluster_size": [1, 2.5, "2"], "cooccur.min_support": [0, 1.5, -1], "cooccur.min_confidence": [-1, 1.0001, [0.5]],
    "tagged.branch_support": [0, 1.2, "0.2"], "exclusion.min_confidence": [-0.5, 1.5, "0.9"],
    "iforest.score": [-0.1, 1.5, "0.6"], "lof.score": [-1, "2", None], "lof.n_neighbors": [0, 2.5, True],
    "corpus.suggest_min_confidence": [-0.1, 1.5, "0.5"],
    "keys.min_confidence": [-0.1, 1.5, "0.9"], "ind.min_confidence": [-1, 1.0001, None], "fd.min_confidence": [-0.5, 2, [0.9]],
    "semantic.min_probability": [-0.1, 1.5, "0.5"],
}  # fmt: skip
"""Values outside the admissible range, or no number at all. ``None`` is what an absent value reads as."""

MISSING = "missing"
VALID = {**VALID_THRESHOLDS, "corpus.suggest_min_confidence": 0.0, "semantic.min_probability": 0.5}
THRESHOLD_STATES = st.fixed_dictionaries({name: st.sampled_from(["valid", "valid", MISSING, *BAD[name]]) for name in VALID})

NAME_SUGGEST, CF_SUGGEST, NEAREST = "corpus.name_suggest", "corpus.cf_suggest", "corpus.nearest_schema"
SUGGESTING = (NAME_SUGGEST, CF_SUGGEST)
INDEX, PATHS = "corpus.index", "corpus.paths"
CORPUS_FILES = {INDEX: "corpus/index.sqlite", PATHS: "corpus/paths.jsonl"}
CORPUS_STATES = st.fixed_dictionaries({name: st.sampled_from(["valid", "valid", MISSING, "checksum"]) for name in CORPUS_FILES})
_KNOWN = [
    indexed_schema("people", "known", load_schema({"type": "object", "properties": {"id": {"minimum": 0}, "name": {"minLength": 1}, "a": {"maxLength": 40}}}), 8, 1000),
    indexed_schema("tags", "known", load_schema({"type": "object", "properties": {"tag": {"enum": ["x", "y"]}, "b": {"format": "date"}, "kind": {"minLength": 1}}}), 8, 1000),
]
CORPUS_BYTES = {INDEX: index_bytes(_KNOWN), PATHS: paths_bytes(_KNOWN)}
SEMANTIC, SEMANTIC_KIND, MIN_PROBABILITY = "values.semantic_type", "string_constraint", "semantic.min_probability"
CLASSIFIER, MAPPING = "semantic_type", "semantic_mapping"
SEMANTIC_FILES = {CLASSIFIER: "models/semantic_type.joblib", MAPPING: "models/semantic_mapping.json"}
PRINTABLE = print_pattern(repeat(CharClass((" ", "~")), 0, None))
SEMANTIC_MAPPING = {"text": {"pattern": PRINTABLE}, "date": {"format": "date"}, "none": None, "rest": None}
# Accepted with a Pattern, accepted with a Format, below the threshold, and the type that maps to nothing.
STUBS = st.sampled_from([("text", 0.9), ("date", 0.8), ("text", 0.4), ("none", 0.9)])
SEMANTIC_STATES = st.fixed_dictionaries({
    CLASSIFIER: st.sampled_from(["valid", "valid", MISSING, "checksum", "feature-spec"]), MAPPING: st.sampled_from(["valid", "valid", MISSING, "checksum"]),
})  # fmt: skip


def pickled(value: object) -> bytes:
    buffer = io.BytesIO()
    joblib.dump(value, buffer)
    return buffer.getvalue()


def semantic_parts(stub: tuple[str, float], semantic: dict[str, str]) -> tuple[dict[str, bytes], dict[str, str], dict[str, Any]]:
    """The files, the artifact names and the feature-spec entry of a bundle whose classifier is in the given states."""
    content = {CLASSIFIER: pickled(Classifier(*stub)), MAPPING: json.dumps(SEMANTIC_MAPPING).encode()}
    there = [name for name, state in semantic.items() if state != MISSING]
    entry = feature_spec()["entries"]["semantic"]
    entries = {"semantic": {**entry, "version": "another"} if semantic[CLASSIFIER] == "feature-spec" else entry}
    return {SEMANTIC_FILES[name]: content[name] for name in there}, {name: SEMANTIC_FILES[name] for name in there}, entries


def spoil(bundle: Path, semantic: dict[str, str]) -> None:
    """Other bytes than the manifest's digest is of, for each file of the classifier in the state ``checksum``."""
    for name, state in semantic.items():
        if state == "checksum":
            file = bundle / SEMANTIC_FILES[name]
            file.write_bytes(file.read_bytes() + b"\n")


def semantic_substitution(states: dict[str, Any], semantic: dict[str, str], enabled: dict[str, bool]) -> dict[tuple[str, str, str], str]:
    """What the classifier's Technique lacks beyond its threshold, which is looked at first: the model, or else the mapping."""
    if not enabled[SEMANTIC] or states[MIN_PROBABILITY] != "valid":
        return {}
    lacking = next((name for name in (CLASSIFIER, MAPPING) if semantic[name] != "valid"), None)
    return {} if lacking is None else {(lacking, SEMANTIC, SEMANTIC_KIND): semantic[lacking]}


def from_the_classifier(report: dict[str, Any]) -> list[Any]:
    """Every entry of the report that the classifier's Technique made: its candidates, and its predictions that gave none."""
    candidates = [candidate for entry in report["decisions"] for candidate in entry["candidates"] if candidate.get("technique") == SEMANTIC]
    return [*candidates, *(entry for entry in report["rejected"] if entry["kind"] == "semantic_type" or entry.get("details", {}).get("technique") == SEMANTIC)]


MODEL_STATES = st.fixed_dictionaries({kind: st.sampled_from([(0.9, 0.1), (0.2, 0.8), MISSING, "feature-spec"]) for kind in JUDGMENTS.values()})


def consulted(kind: str, enabled: dict[str, bool]) -> bool:
    """Whether the toggles let the kind's Decision_Model be asked: without the enum estimation none judges an enum (15.7)."""
    return kind != "closed_or_open_enum" or enabled["values.enum_estimation"]


def expected_substitutions(
    states: dict[str, Any], models: dict[str, Any], corpus: dict[str, str], semantic: dict[str, str], enabled: dict[str, bool]
) -> dict[tuple[str, str, str], str]:
    """The reason of every (threshold or artifact, Technique, kind) an enabled Technique asks for in vain."""
    out = semantic_substitution(states, semantic, enabled)
    for name, state in states.items():
        spec = thresholds.THRESHOLDS[name]
        for technique in spec.readers:  # the suggestions' threshold is read by both of their Techniques
            if state != "valid" and enabled[technique]:
                out[name, technique, spec.decision_point] = MISSING if state in (MISSING, None) else "invalid"
    for technique, kind in JUDGMENTS.items():
        if enabled[technique] and consulted(kind, enabled) and isinstance(models[kind], str):
            out[artifact(kind), technique, kind] = models[kind]
    index, paths = corpus[INDEX], corpus[PATHS]
    for technique in SUGGESTING:
        if enabled[technique] and index != "valid":
            out[INDEX, technique, "string_constraint"] = index
            if states["corpus.suggest_min_confidence"] == "valid":  # else the threshold is what the Technique lacks there
                out[INDEX, technique, "suggestion"] = index
    if enabled[NEAREST] and index != "valid":
        out[INDEX, NEAREST, "nearest"] = index
    elif enabled[NEAREST] and paths != "valid":
        out[PATHS, NEAREST, "nearest"] = paths
    return out


# Feature: json-schema-inference, Property 32: Missing artifacts degrade to fallbacks
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(
    documents=run_collections(), values=run_settings(), states=THRESHOLD_STATES, models=MODEL_STATES, corpus=CORPUS_STATES,
    semantic=SEMANTIC_STATES, stub=STUBS,
)  # fmt: skip
def test_a_missing_artifact_gives_the_fallback_and_one_substitution(
    documents: list[Any], values: dict[str, Any], states: dict[str, Any], models: dict[str, Any], corpus: dict[str, str],
    semantic: dict[str, str], stub: tuple[str, float],
) -> None:  # fmt: skip
    held = {name: {"value": VALID[name] if state == "valid" else state} for name, state in states.items() if state != MISSING}
    # A Decision_Model listed in a bundle with another featurizer's specification is refused before its file is read.
    foreign = [kind for kind, state in models.items() if state == "feature-spec"]
    with tempfile.TemporaryDirectory() as directory:
        there = [name for name, state in corpus.items() if state != MISSING]
        files, names, entries = semantic_parts(stub, semantic)
        bundle = write_bundle(
            Path(directory) / "bundle", thresholds=held,
            files={**{f"models/{kind}.joblib": b"never read" for kind in foreign}, **{CORPUS_FILES[name]: CORPUS_BYTES[name] for name in there}, **files},
            artifacts={**{artifact(kind): f"models/{kind}.joblib" for kind in foreign}, **{name: CORPUS_FILES[name] for name in there}, **names},
            feature_spec={"version": "other", "entries": entries},
        )  # fmt: skip
        spoil(bundle, semantic)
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
    expected = expected_substitutions(states, models, corpus, semantic, enabled)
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
        # A Technique that serves two kinds may lack something at one of them and resolve the other: the suggestions
        # without their threshold still stand among the Techniques of `string_constraint`.
        others = [technique for technique in spec.serving if enabled[technique] and (technique, entry["kind"]) not in lacking_at]
        assert entry["fallback"] == (", ".join(others) if others else spec.fallback_doc)
    fallbacks = {entry["kind"]: registry.decision_point(entry["kind"]).fallback_doc for entry in listed if entry["kind"] != "nearest"}
    assert all(fallbacks.values())

    # Without the index or the threshold no suggestion is made; without the index or its Path sets nothing is looked up.
    silent = [technique for technique in SUGGESTING if technique in lacking or not enabled[technique]]
    if len(silent) == len(SUGGESTING):
        assert not any(entry["kind"] == "suggestion" for entry in [*result.report["decisions"], *result.report["rejected"]])
    for technique in silent:
        assert not any(entry.get("details", {}).get("technique") == technique for entry in result.report["rejected"])
    # Without its threshold, its model or its mapping, or disabled, the classifier predicts nothing.
    if SEMANTIC in lacking or not enabled[SEMANTIC]:
        assert from_the_classifier(result.report) == []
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
    if "rules.cooccurrence" in lacking and not enabled["groups.fpgrowth_slim"] and not enabled["groups.bmf"]:  # a Field_Group is written under the same keyword
        assert b'"dependentRequired"' not in result.schema_bytes


CODES = [{"code": f"{letter}{number}", "n": number} for number in range(4) for letter in "abcdefgh"]
"""A field whose strings are printable, with no Format and too many values for a Closed_Enum."""

WITHOUT = [
    ({CLASSIFIER: MISSING}, None, (CLASSIFIER, "missing")),
    ({CLASSIFIER: "checksum"}, None, (CLASSIFIER, "checksum")),
    ({CLASSIFIER: "not a pickle"}, None, (CLASSIFIER, "checksum")),
    ({CLASSIFIER: "feature-spec"}, None, (CLASSIFIER, "feature-spec")),
    ({MAPPING: MISSING}, None, (MAPPING, "missing")),
    ({MAPPING: "checksum"}, None, (MAPPING, "checksum")),
    ({}, MISSING, (MIN_PROBABILITY, "missing")),
    ({}, 1.5, (MIN_PROBABILITY, "invalid")),
    ({CLASSIFIER: MISSING, MAPPING: MISSING}, MISSING, (MIN_PROBABILITY, "missing")),
    ({CLASSIFIER: MISSING, MAPPING: MISSING}, None, (CLASSIFIER, "missing")),
]


# Feature: json-schema-inference, Property 32: Missing artifacts degrade to fallbacks
@pytest.mark.parametrize(("changed", "threshold", "lacking"), WITHOUT, ids=[f"{' and '.join(changed) or 'threshold'}: {lacking[1]}" for changed, _, lacking in WITHOUT])
def test_the_classifier_without_one_of_its_parts_predicts_nothing(tmp_path: Path, changed: dict[str, str], threshold: Any, lacking: tuple[str, str]) -> None:
    """Task 57.4: from a bundle with a stub classifier whose candidate is emitted, each part taken away alone."""
    settings_ = {**KEEP_ALL, "workers": 1, "techniques.values.pattern": False}

    def bundle_of(name: str, semantic: dict[str, str], least: Any) -> Path:
        files, names, entries = semantic_parts(("text", 0.9), {key: "valid" if state == "not a pickle" else state for key, state in semantic.items()})
        if semantic[CLASSIFIER] == "not a pickle":  # the manifest records the digest of these bytes: the file is whole and does not load
            files[SEMANTIC_FILES[CLASSIFIER]] = b"not a pickle"
        held = {} if least == MISSING else {MIN_PROBABILITY: {"value": least}}
        bundle = write_bundle(tmp_path / name, thresholds=held, files=files, artifacts=names, feature_spec={"version": "other", "entries": entries})
        spoil(bundle, semantic)
        return bundle

    whole = {CLASSIFIER: "valid", MAPPING: "valid"}
    with_it = run(CODES, {**settings_, "model_bundle": str(bundle_of("whole", whole, 0.5))}).result
    assert with_it.schema is not None and with_it.document["properties"]["code"]["pattern"] == PRINTABLE
    assert [record.technique for record in with_it.schema.provenance.values()].count(SEMANTIC) == 1 and from_the_classifier(with_it.report)
    assert not [entry for entry in with_it.report["substitutions"] if entry["technique"] == SEMANTIC]

    without = run(CODES, {**settings_, "model_bundle": str(bundle_of("lacking", {**whole, **changed}, 0.5 if threshold is None else threshold))}).result
    assert without.report["status"] == {"state": "ok"} and "pattern" not in without.document["properties"]["code"]
    assert [(entry["name"], entry["kind"], entry["reason"]) for entry in without.report["substitutions"] if entry["technique"] == SEMANTIC] == [
        (lacking[0], SEMANTIC_KIND, lacking[1])
    ]
    assert from_the_classifier(without.report) == [] and SEMANTIC not in {record.technique for record in without.schema.provenance.values()}
    assert MIN_PROBABILITY not in {entry["name"] for entry in without.report["thresholds"]}
