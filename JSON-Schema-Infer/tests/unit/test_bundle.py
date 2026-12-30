"""The Model_Bundle reader (task 12.8)."""

from __future__ import annotations

import io
import json
from pathlib import Path

import joblib
import pytest

from jsinfer.config import registry
from jsinfer.config.run_config import DEFAULT_BUNDLE, ConfigError
from jsinfer.core.report import ReportBuilder
from jsinfer.learn.bundle import PACKAGE_ROOT, Missing, ModelBundle, decision_model_artifact, record_substitution
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES
from tests.conftest import write_bundle

KIND, OTHER_KIND = registry.decision_point_kinds()[:2]
TECHNIQUE = registry.technique_ids()[0]
SPEC = {"version": "1", "entries": {KIND: {"dims": 12, "classes": ["record", "map"]}, OTHER_KIND: {"dims": 4}}}


def pickled(value: object) -> bytes:
    buffer = io.BytesIO()
    joblib.dump(value, buffer)
    return buffer.getvalue()


@pytest.fixture
def trained(tmp_path: Path) -> Path:
    """A bundle with two Decision_Models, a classifier, a corpus index and two Learned_Thresholds."""
    return write_bundle(
        tmp_path / "trained",
        bundle_id="b-1",
        thresholds={"enum.max_ratio": {"value": 0.2, "objective": 0.9, "n": 40}, "dbscan.min_samples": {"value": 3}},
        feature_spec={**SPEC, "entries": {**SPEC["entries"], "semantic": {"dims": 7}}},
        files={
            "models/dm.a.joblib": pickled({"model": "synthetic"}),
            "models/dm.b.joblib": pickled({"model": "weak"}),
            "models/semantic_type.joblib": pickled(["classifier"]),
            "corpus/index.sqlite": b"SQLite format 3\x00",
        },
        artifacts={
            decision_model_artifact(KIND, "synthetic"): "models/dm.a.joblib",
            decision_model_artifact(KIND, "weak"): "models/dm.b.joblib",
            "semantic_type": "models/semantic_type.joblib",
            "corpus.index": "corpus/index.sqlite",
        },
    )


def test_an_empty_bundle_is_valid_and_every_accessor_returns_missing(empty_bundle: Path) -> None:
    bundle = ModelBundle.open(empty_bundle, SPEC)
    assert bundle.bundle_id == empty_bundle.name and bundle.artifact_names() == [] and bundle.threshold_names() == []
    for kind in registry.decision_point_kinds():
        for trained_with in ("synthetic", "weak"):
            assert bundle.decision_model(kind, trained_with) == Missing("missing")
    assert bundle.semantic_classifier() == Missing("missing") and bundle.corpus_index() == Missing("missing")
    assert bundle.threshold("enum.max_ratio") == Missing("missing")
    assert not Missing("missing") and Missing("checksum") != Missing("missing")
    with pytest.raises(ValueError):
        Missing("lost")


def test_the_default_bundle_ships_with_the_package_and_is_empty() -> None:
    bundle = ModelBundle.open(DEFAULT_BUNDLE)
    assert bundle.bundle_id == "default-empty" and bundle.artifact_names() == [] and bundle.threshold_names() == []
    assert bundle.decision_model(KIND) == Missing("missing")
    assert bundle.directory.name == "default" and (bundle.directory / "manifest.json").is_file()


def test_a_bundle_without_the_two_optional_files_is_valid(tmp_path: Path) -> None:
    directory = tmp_path / "bare"
    directory.mkdir()
    (directory / "manifest.json").write_text('{"bundle_id": "bare"}', encoding="utf-8")
    bundle = ModelBundle.open(directory)
    assert bundle.threshold_names() == [] and bundle.artifact_names() == [] and bundle.semantic_classifier() == Missing("missing")


def test_artifacts_and_thresholds_of_a_trained_bundle(trained: Path) -> None:
    bundle = ModelBundle.open(trained, {**SPEC, "entries": {**SPEC["entries"], "semantic": {"dims": 7}}})
    assert bundle.decision_model(KIND, "synthetic") == {"model": "synthetic"} and bundle.decision_model(KIND, "weak") == {"model": "weak"}
    assert bundle.decision_model(KIND) is bundle.decision_model(KIND)  # loaded once
    assert bundle.decision_model(OTHER_KIND) == Missing("missing")
    assert bundle.semantic_classifier() == ["classifier"]
    assert bundle.corpus_index().path == trained / "corpus" / "index.sqlite"
    assert bundle.threshold("enum.max_ratio") == 0.2 and bundle.threshold("dbscan.min_samples") == 3
    assert bundle.threshold("absent") == Missing("missing") and bundle.threshold_names() == ["dbscan.min_samples", "enum.max_ratio"]
    assert len(bundle.artifact_names()) == 4
    for bad in (("no_such_kind", "synthetic"), (KIND, "guessed")):
        with pytest.raises(KeyError):
            bundle.decision_model(*bad)


def test_artifacts_load_on_first_use(trained: Path, monkeypatch) -> None:
    loads: list[str] = []
    real = joblib.load
    monkeypatch.setattr(joblib, "load", lambda path: loads.append(Path(path).name) or real(path))
    bundle = ModelBundle.open(trained, SPEC)
    assert loads == []
    bundle.decision_model(KIND)
    bundle.decision_model(KIND)
    assert loads == ["dm.a.joblib"]


def test_a_corrupted_artifact_is_missing_with_cause_checksum_and_is_not_unpickled(trained: Path, monkeypatch) -> None:
    (trained / "models" / "dm.a.joblib").write_bytes(pickled({"model": "swapped"}))
    (trained / "corpus" / "index.sqlite").write_bytes(b"other")
    monkeypatch.setattr(joblib, "load", lambda path: pytest.fail(f"{path} was unpickled before its digest was compared"))
    bundle = ModelBundle.open(trained, SPEC)
    assert bundle.decision_model(KIND, "synthetic") == Missing("checksum")
    assert bundle.corpus_index() == Missing("checksum")


def test_an_untouched_artifact_beside_a_corrupted_one_still_loads(trained: Path) -> None:
    (trained / "models" / "dm.a.joblib").write_bytes(b"garbage")
    bundle = ModelBundle.open(trained, SPEC)
    assert bundle.decision_model(KIND, "synthetic") == Missing("checksum")
    assert bundle.decision_model(KIND, "weak") == {"model": "weak"}


def test_a_deleted_artifact_is_missing_with_cause_checksum(trained: Path) -> None:
    (trained / "models" / "dm.b.joblib").unlink()
    (trained / "corpus" / "index.sqlite").unlink()
    bundle = ModelBundle.open(trained, SPEC)
    assert bundle.decision_model(KIND, "weak") == Missing("checksum") and bundle.corpus_index() == Missing("checksum")
    assert bundle.decision_model(KIND, "synthetic") == {"model": "synthetic"}


def test_a_file_that_matches_its_digest_but_does_not_unpickle_is_missing(tmp_path: Path) -> None:
    directory = write_bundle(tmp_path / "b", feature_spec=SPEC, files={"models/x.joblib": b"not a pickle"},
                             artifacts={decision_model_artifact(KIND, "synthetic"): "models/x.joblib"})  # fmt: skip
    assert ModelBundle.open(directory, SPEC).decision_model(KIND) == Missing("checksum")


@pytest.mark.parametrize(
    "running",
    [
        None,
        {"version": "2", "entries": SPEC["entries"]},
        {"version": "1", "entries": {**SPEC["entries"], KIND: {"dims": 13, "classes": ["record", "map"]}}},
        {"version": "1", "entries": {**SPEC["entries"], OTHER_KIND: {"dims": 5}}},
        {"version": "1", "entries": {KIND: SPEC["entries"][KIND]}},
        {"version": "1", "entries": {}},
    ],
    ids=["no featurizer", "version", "the kind's entry", "another kind's entry", "a kind's entry absent", "no entries"],
)
def test_a_feature_spec_mismatch_makes_every_decision_model_missing(trained: Path, running: dict | None) -> None:
    bundle = ModelBundle.open(trained, running)
    assert bundle.decision_model(KIND, "synthetic") == Missing("feature-spec")
    assert bundle.decision_model(KIND, "weak") == Missing("feature-spec")
    assert bundle.decision_model(OTHER_KIND) == Missing("missing")  # the bundle never held it
    assert bundle.corpus_index().path == trained / "corpus" / "index.sqlite"


def test_an_entry_of_an_unknown_name_leaves_the_decision_models_loadable(trained: Path) -> None:
    running = {"version": "1", "entries": {**SPEC["entries"], "something_else": {"dims": 99}, "semantic": {"dims": 8}}}
    bundle = ModelBundle.open(trained, running)
    assert bundle.decision_model(KIND, "synthetic") == {"model": "synthetic"}
    # The `semantic` entry belongs to the classifier and is compared only by its accessor.
    assert bundle.semantic_classifier() == Missing("feature-spec")
    assert ModelBundle.open(trained, SPEC).semantic_classifier() == Missing("feature-spec")  # entry absent


def test_a_classifier_of_another_featurizer_version_is_missing_while_the_decision_models_load(tmp_path: Path) -> None:
    """Task 57.1: the entry `semantic` of the running featurizer is compared by the classifier's accessor alone."""
    running = feature_spec()
    kind = next(iter(JUDGMENT_CLASSES))
    older = {**running, "entries": {**running["entries"], "semantic": {**running["entries"]["semantic"], "version": "0"}}}
    files = {"models/dm.joblib": pickled({"model": "synthetic"}), "models/semantic_type.joblib": pickled(["classifier"])}
    artifacts = {decision_model_artifact(kind, "synthetic"): "models/dm.joblib", "semantic_type": "models/semantic_type.joblib"}
    for number, (written, expected) in enumerate([(older, Missing("feature-spec")), (running, ["classifier"])]):
        bundle = ModelBundle.open(write_bundle(tmp_path / f"b{number}", feature_spec=written, files=files, artifacts=artifacts), running)
        assert bundle.semantic_classifier() == expected and bundle.decision_model(kind) == {"model": "synthetic"}


@pytest.mark.parametrize(
    ("content", "expected"),
    [
        (b'{"email": {"format": "email"}, "currency": {"pattern": "^(?:[A-Z]{3})$(?!\\n)"}, "none": null}', None),
        (b'{"email": "email"}', Missing("checksum")),
        (b'{"email": {"format": "email", "pattern": "a"}}', Missing("checksum")),
        (b'{"email": {"minLength": "1"}}', Missing("checksum")),
        (b'{"email": {"format": 3}}', Missing("checksum")),
        (b'["email"]', Missing("checksum")),
        (b"not JSON", Missing("checksum")),
    ],
    ids=["a mapping", "no Constraint", "two keywords", "another keyword", "no string", "no object", "no JSON"],
)
def test_the_mapping_of_the_classifier_is_read_whole_or_is_missing(tmp_path: Path, content: bytes, expected: Missing | None) -> None:
    listed = write_bundle(tmp_path / "b", files={"models/semantic_mapping.json": content}, artifacts={"semantic_mapping": "models/semantic_mapping.json"})
    bundle = ModelBundle.open(listed)
    assert bundle.semantic_mapping() == (json.loads(content) if expected is None else expected)
    assert expected is not None or bundle.semantic_mapping() is bundle.semantic_mapping()  # read once
    (listed / "models" / "semantic_mapping.json").write_bytes(content + b" ")
    assert ModelBundle.open(listed).semantic_mapping() == Missing("checksum")  # other bytes than the manifest's digest is of
    assert ModelBundle.open(write_bundle(tmp_path / "none")).semantic_mapping() == Missing("missing")


def test_a_packaged_name_is_not_taken_from_the_working_directory(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    # A run that names no bundle opens `bundles/default`. A directory of that name where the run starts was
    # opened in its place, and its pickles loaded.
    planted = write_bundle(tmp_path / "bundles" / "default", thresholds={"cooccur.min_support": {"value": 0.5}})
    other = write_bundle(tmp_path / "bundles" / "mine")
    monkeypatch.chdir(tmp_path)
    packaged = ModelBundle.open("bundles/default")
    assert packaged.directory == PACKAGE_ROOT / "bundles" / "default" and packaged.directory != planted.resolve()
    assert ModelBundle.open("bundles/empty").directory == PACKAGE_ROOT / "bundles" / "empty"
    # Given as a path it is the directory that is opened; a name the package does not hold is a path as before.
    for explicit in ("./bundles/default", planted, str(planted.resolve()), Path("bundles/default")):
        assert ModelBundle.open(explicit).directory.resolve() == planted.resolve()
    assert ModelBundle.open("bundles/mine").directory.resolve() == other.resolve()
    with pytest.raises(ConfigError, match="no such bundle"):
        ModelBundle.open("./bundles/empty")  # not the packaged one: the working directory holds none


def test_a_bundle_that_cannot_be_found_raises_config_error_naming_it(tmp_path: Path) -> None:
    with pytest.raises(ConfigError, match="Model_Bundle bundles/nope: no such bundle"):
        ModelBundle.open("bundles/nope")
    with pytest.raises(ConfigError, match="no such bundle"):
        ModelBundle.open(tmp_path / "absent")
    file = tmp_path / "file"
    file.write_text("x", encoding="utf-8")
    with pytest.raises(ConfigError, match="no such bundle"):
        ModelBundle.open(file)


@pytest.mark.parametrize(
    ("file", "content", "message"),
    [
        ("manifest.json", None, "manifest.json is missing"),
        ("manifest.json", "{not json", "manifest.json cannot be parsed"),
        ("manifest.json", "[]", "is not an object"),
        ("manifest.json", '{"artifacts": {}}', "has no bundle_id"),
        ("manifest.json", '{"bundle_id": "b", "artifacts": []}', "artifacts is not an object"),
        ("manifest.json", '{"bundle_id": "b", "artifacts": {"x": {"path": "models/x", "sha256": "abc"}}}', "artifact 'x'"),
        ("manifest.json", '{"bundle_id": "b", "artifacts": {"x": {"path": "../x", "sha256": "' + "a" * 64 + '"}}}', "artifact 'x'"),
        ("manifest.json", '{"bundle_id": "b", "artifacts": {"x": {"path": "/etc/passwd", "sha256": "' + "a" * 64 + '"}}}', "artifact 'x'"),
        ("manifest.json", '{"bundle_id": "b", "artifacts": {"x": {"path": "other/x", "sha256": "' + "a" * 64 + '"}}}', "artifact 'x'"),
        ("thresholds.json", "{", "thresholds.json cannot be parsed"),
        ("thresholds.json", '{"t": 0.5}', "the record of 't' has no value"),
        ("thresholds.json", "3", "thresholds.json: is not an object"),
        ("feature_spec.json", '{"entries": []}', "feature_spec.json"),
        ("feature_spec.json", "nope", "feature_spec.json cannot be parsed"),
    ],
)
def test_a_malformed_bundle_raises_config_error_naming_it(empty_bundle: Path, file: str, content: str | None, message: str) -> None:
    if content is None:
        (empty_bundle / file).unlink()
    else:
        (empty_bundle / file).write_text(content, encoding="utf-8")
    with pytest.raises(ConfigError) as raised:
        ModelBundle.open(empty_bundle)
    assert message in str(raised.value) and f"Model_Bundle {empty_bundle}" in str(raised.value)


def test_record_substitution_writes_one_entry_per_missing_artifact_a_technique_asked_for() -> None:
    report = ReportBuilder()
    artifact = decision_model_artifact(KIND, "weak")
    assert record_substitution(report, artifact, TECHNIQUE, KIND, "checksum", "synthetic-only model") is True
    assert record_substitution(report, artifact, TECHNIQUE, KIND, "checksum", "synthetic-only model") is False
    assert record_substitution(report, artifact, TECHNIQUE, OTHER_KIND, "feature-spec", "Fallback_Behavior") is True
    listed = report.build()["substitutions"]
    assert sorted((entry["kind"], entry["reason"], entry["fallback"]) for entry in listed) == sorted(
        [(KIND, "checksum", "synthetic-only model"), (OTHER_KIND, "feature-spec", "Fallback_Behavior")]
    )
    assert all(entry["name"] == artifact and entry["technique"] == TECHNIQUE for entry in listed)
    with pytest.raises(ValueError):
        record_substitution(report, artifact, TECHNIQUE, KIND, "lost", "f")


def test_the_manifest_is_plain_json_and_is_kept(trained: Path) -> None:
    bundle = ModelBundle.open(trained)
    assert bundle.manifest == json.loads((trained / "manifest.json").read_text(encoding="utf-8"))
    assert bundle.identifier == str(trained) and bundle.directory == trained
