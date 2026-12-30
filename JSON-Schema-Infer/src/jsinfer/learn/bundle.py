"""The Model_Bundle: what training produced, written once by the Trainer and opened read-only for a run.

A bundle is a directory:

    manifest.json        the training manifest, with the SHA-256 of every file under models/ and corpus/
    thresholds.json      one record per Learned_Threshold, each with its "value"
    feature_spec.json    the featurizer the Decision_Models were trained with
    models/, corpus/     the artifacts

``ModelBundle.open`` finds the directory and reads the three JSON files. A
bundle that cannot be found, or whose JSON cannot be parsed or has the wrong
shape, raises ``ConfigError`` naming the bundle, before any document is
ingested (Requirement 27.11).

After that nothing raises. An accessor returns the artifact, or a
``Missing(cause)`` value: ``missing`` when the bundle does not hold it,
``checksum`` when its file is absent or does not have the SHA-256 the
manifest records, ``feature-spec`` when the featurizer it was trained with is
not the one running (21.10). The run then applies the Fallback_Behavior and
records the substitution. Artifacts load on first use, and a file is hashed
before it is unpickled or read.

Joblib files are pickles, and unpickling can run arbitrary code: load only
bundles you trust. The digest catches a corrupted or swapped file, not a
malicious bundle whose manifest matches its files.

A bundle with a valid manifest, no artifacts and no Learned_Thresholds is
valid: every accessor returns ``Missing``. One ships as the default bundle,
so a run that is given only a Document_Collection completes on the
Fallback_Behaviors.

``write_bundle`` writes one as ``bundle-<uuid>``. The directory is put
together beside its place and renamed into it, so a bundle is there whole or
not at all. Two values in it are new in every training run, the identifier
and the time in ``created``; ``comparable`` leaves them out. The bytes of an
artifact depend on its content alone, so two equal runs record equal digests.
"""

from __future__ import annotations

import hashlib
import json
import re
import shutil
import tempfile
import uuid
from collections.abc import Iterable, Mapping
from dataclasses import dataclass, field, fields, replace
from datetime import UTC, datetime
from pathlib import Path, PurePosixPath
from typing import TYPE_CHECKING, Any, Final

import joblib

import jsinfer
from jsinfer.config import registry
from jsinfer.config.run_config import ConfigError
from jsinfer.core.determinism import canonical_dumps, sorted_canonical_bytes, sorted_items
from jsinfer.core.report import ReportBuilder, Substitution
from jsinfer.learn.features import feature_spec

if TYPE_CHECKING:
    from jsinfer.learn.fitting import ThresholdRecord

MISSING, CHECKSUM, FEATURE_SPEC = "missing", "checksum", "feature-spec"
CAUSES: Final = (MISSING, CHECKSUM, FEATURE_SPEC)
TRAINED_WITH: Final = ("synthetic", "weak")
SYNTHETIC_AND_WEAK: Final = "synthetic+weak"  # what a `weak` Decision_Model was trained with, and another name to ask for it by
SEMANTIC_CLASSIFIER: Final = "semantic_type"
CORPUS_INDEX: Final = "corpus.index"
CORPUS_PATHS: Final = "corpus.paths"
SEMANTIC_MAPPING: Final = "semantic_mapping"
ARTIFACT_DIRECTORIES: Final = ("models", "corpus")
# Where bundles named by an identifier, not by a path, are looked for: inside the installed package.
PACKAGE_ROOT: Final = Path(__file__).resolve().parent.parent

_SHA256 = re.compile(r"[0-9a-f]{64}")


@dataclass(frozen=True)
class Missing:
    """An artifact or a Learned_Threshold the bundle cannot supply, and why."""

    cause: str

    def __post_init__(self) -> None:
        if self.cause not in CAUSES:
            raise ValueError(f"the cause of a missing artifact is one of {', '.join(CAUSES)}, not {self.cause!r}")

    def __bool__(self) -> bool:
        return False


def decision_model_artifact(kind: str, trained_with: str) -> str:
    """The name of the Decision_Model of a Judgment_Call kind: ``dm.<kind>.synthetic`` or ``dm.<kind>.weak``.

    ``trained_with`` is ``synthetic``, or ``weak`` (also written ``synthetic+weak``) for the weakly supervised one.
    """
    if kind not in registry.decision_point_kinds():
        raise KeyError(f"{kind!r} is not a Decision_Point kind")
    trained_with = "weak" if trained_with == SYNTHETIC_AND_WEAK else trained_with
    if trained_with not in TRAINED_WITH:
        raise KeyError(f"a Decision_Model is trained with one of {', '.join(TRAINED_WITH)}, not {trained_with!r}")
    return f"dm.{kind}.{trained_with}"


def _json(path: Path, identifier: str, *, required: bool) -> Any:
    if not path.is_file():
        if required:
            raise ConfigError(f"Model_Bundle {identifier}: {path.name} is missing")
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise ConfigError(f"Model_Bundle {identifier}: {path.name} cannot be parsed ({error})") from None


def _shape(condition: bool, identifier: str, file: str, what: str) -> None:
    if not condition:
        raise ConfigError(f"Model_Bundle {identifier}: {file}: {what}")


def _artifact_path_ok(path: Any) -> bool:
    if not isinstance(path, str) or not path:
        return False
    parts = PurePosixPath(path).parts
    return not PurePosixPath(path).is_absolute() and ".." not in parts and len(parts) >= 2 and parts[0] in ARTIFACT_DIRECTORIES


# ---------------------------------------------------------------------------
# Reading
# ---------------------------------------------------------------------------


def _is_mapped(to: Any) -> bool:
    """Whether ``to`` is what a semantic type can be mapped to: nothing, a Format, or a Pattern."""
    if to is None:
        return True
    return isinstance(to, dict) and len(to) == 1 and next(iter(to)) in ("format", "pattern") and isinstance(next(iter(to.values())), str)


class ModelBundle:
    """An opened Model_Bundle. Build one with ``ModelBundle.open``."""

    def __init__(
        self, identifier: str, directory: Path, manifest: dict[str, Any], thresholds: dict[str, Any], feature_spec: dict[str, Any],
        running_spec: Mapping[str, Any] | None,
    ) -> None:  # fmt: skip
        self.identifier = identifier
        self.directory = directory
        self.manifest = manifest
        self.bundle_id: str = manifest["bundle_id"]
        self._thresholds = thresholds
        self.feature_spec = feature_spec
        self._running_spec = running_spec
        self._loaded: dict[str, Any] = {}

    @classmethod
    def open(cls, identifier_or_path: str | Path, feature_spec: Mapping[str, Any] | None = None) -> ModelBundle:
        """Open the bundle an identifier names inside the installed package, or the one at a path.

        An identifier of a packaged bundle (``bundles/default``, ``bundles/empty``) names that bundle whatever
        the working directory holds: a run that names no bundle unpickles nothing it finds lying about. A
        directory of the same name is opened only when it is given as a path: a ``Path``, an absolute path,
        or one that starts with ``./`` or ``../``. Any other name is looked for in the package, then as a path.

        ``feature_spec`` is the specification of the running featurizer:
        ``{"version": ..., "entries": {name: ...}}``. Without one no
        Decision_Model can be shown to fit, and each is ``Missing("feature-spec")``.
        """
        identifier = str(identifier_or_path)
        given = Path(identifier_or_path)
        explicit = isinstance(identifier_or_path, Path) or given.is_absolute() or identifier.startswith(("./", "../", ".\\", "..\\")) or ".." in given.parts
        candidates = [given] if explicit else [PACKAGE_ROOT / identifier, given]
        directory = next((candidate for candidate in candidates if candidate.is_dir()), None)
        if directory is None:
            raise ConfigError(f"Model_Bundle {identifier}: no such bundle (looked for {' and '.join(str(c) for c in candidates)})")
        manifest = _json(directory / "manifest.json", identifier, required=True)
        _shape(isinstance(manifest, dict), identifier, "manifest.json", "is not an object")
        _shape(isinstance(manifest.get("bundle_id"), str) and manifest["bundle_id"] != "", identifier, "manifest.json", "has no bundle_id")
        artifacts = manifest.setdefault("artifacts", {})
        _shape(isinstance(artifacts, dict), identifier, "manifest.json", "artifacts is not an object")
        for name in sorted(artifacts):
            entry = artifacts[name]
            ok = isinstance(entry, dict) and _artifact_path_ok(entry.get("path")) and isinstance(entry.get("sha256"), str)
            _shape(ok and _SHA256.fullmatch(entry["sha256"]) is not None, identifier, "manifest.json",
                   f"artifact {name!r} needs a path under models/ or corpus/ and a SHA-256")  # fmt: skip
        thresholds = _json(directory / "thresholds.json", identifier, required=False)
        _shape(isinstance(thresholds, dict), identifier, "thresholds.json", "is not an object")
        for name in sorted(thresholds):
            _shape(isinstance(thresholds[name], dict) and "value" in thresholds[name], identifier, "thresholds.json",
                   f"the record of {name!r} has no value")  # fmt: skip
        spec = _json(directory / "feature_spec.json", identifier, required=False)
        _shape(isinstance(spec, dict) and isinstance(spec.get("entries", {}), dict), identifier, "feature_spec.json",
               "is not an object with an entries object")  # fmt: skip
        return cls(identifier, directory, manifest, thresholds, spec, feature_spec)

    # --- artifacts ---------------------------------------------------------------------------

    def artifact_names(self) -> list[str]:
        """The artifacts the manifest lists, in code-point order."""
        return sorted(self.manifest["artifacts"])

    def _verified(self, name: str) -> Path | Missing:
        """The file of an artifact, once its bytes have the digest the manifest records."""
        entry = self.manifest["artifacts"].get(name)
        if entry is None:
            return Missing(MISSING)
        path = self.directory / PurePosixPath(entry["path"])
        try:
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
        except OSError:
            return Missing(CHECKSUM)
        return path if digest == entry["sha256"] else Missing(CHECKSUM)

    def _load(self, name: str) -> Any:
        """A joblib artifact, loaded on first use. A file that does not load is a missing artifact with cause ``checksum``."""
        if name not in self._loaded:
            path = self._verified(name)
            if isinstance(path, Missing):
                return path
            try:
                self._loaded[name] = joblib.load(path)
            except Exception:  # a pickle can fail in any way; the run goes on without the artifact
                return Missing(CHECKSUM)
        return self._loaded[name]

    def _decision_models_fit(self) -> bool:
        """Whether the Decision_Models were trained with the running featurizer.

        The featurizer version and the entry of every Judgment_Call kind must
        be equal. An entry of any other name belongs to another artifact and
        is not compared here.
        """
        running = self._running_spec
        if running is None or running.get("version") != self.feature_spec.get("version"):
            return False
        ours, theirs = self.feature_spec.get("entries", {}), running.get("entries", {})
        kinds = [kind for kind in registry.decision_point_kinds() if kind in ours or kind in theirs]
        return all(kind in ours and kind in theirs and ours[kind] == theirs[kind] for kind in kinds)

    def decision_model(self, kind: str, trained_with: str = "synthetic") -> Any:
        """The Decision_Model of a Judgment_Call kind, or ``Missing``."""
        name = decision_model_artifact(kind, trained_with)
        if name not in self.manifest["artifacts"]:
            return Missing(MISSING)
        if not self._decision_models_fit():
            return Missing(FEATURE_SPEC)
        return self._load(name)

    def semantic_classifier(self) -> Any:
        """The Semantic_Type_Classifier, or ``Missing``. Its own feature-spec entry is compared, and only by this accessor."""
        if SEMANTIC_CLASSIFIER not in self.manifest["artifacts"]:
            return Missing(MISSING)
        ours = self.feature_spec.get("entries", {}).get("semantic")
        theirs = (self._running_spec or {}).get("entries", {}).get("semantic")
        if ours is None or ours != theirs:
            return Missing(FEATURE_SPEC)
        return self._load(SEMANTIC_CLASSIFIER)

    def semantic_mapping(self) -> Any:
        """What the Semantic_Type_Classifier maps each semantic type to, or ``Missing``: by type, ``{"format": name}``,
        ``{"pattern": source}``, or ``None`` for a type with no Constraint. A file of another shape is a missing
        artifact with cause ``checksum``."""
        if SEMANTIC_MAPPING not in self._loaded:
            path = self._verified(SEMANTIC_MAPPING)
            if isinstance(path, Missing):
                return path
            try:
                held = json.loads(path.read_bytes())
            except ValueError:
                return Missing(CHECKSUM)
            if not isinstance(held, dict) or not all(_is_mapped(to) for to in held.values()):
                return Missing(CHECKSUM)
            self._loaded[SEMANTIC_MAPPING] = held
        return self._loaded[SEMANTIC_MAPPING]

    def label_model(self, kind: str) -> Any:
        """The label model of a Judgment_Call kind as the JSON value the Trainer wrote, or ``Missing``. No run reads it."""
        path = self._verified(f"label_model.{kind}")
        if isinstance(path, Missing):
            return path
        try:
            return json.loads(path.read_bytes())
        except ValueError:
            return Missing(CHECKSUM)

    def corpus_index(self) -> Any:
        """The Corpus_Index, opened read-only once its file has the digest the manifest records, or ``Missing``."""
        from jsinfer.corpus.index import CorpusIndex  # noqa: PLC0415

        if CORPUS_INDEX not in self._loaded:
            path = self._verified(CORPUS_INDEX)
            if isinstance(path, Missing):
                return path
            paths = self._verified(CORPUS_PATHS)
            self._loaded[CORPUS_INDEX] = CorpusIndex(path, None if isinstance(paths, Missing) else paths)
        return self._loaded[CORPUS_INDEX]

    def corpus_paths(self) -> Path | Missing:
        """The file of the normalized Path sets of the indexed schemas, verified, or ``Missing``."""
        return self._verified(CORPUS_PATHS)

    # --- Learned_Thresholds --------------------------------------------------------------------

    def threshold(self, name: str) -> Any:
        """The value the bundle holds for a Learned_Threshold, as stored, or ``Missing("missing")``."""
        record = self._thresholds.get(name)
        return Missing(MISSING) if record is None else record["value"]

    def threshold_record(self, name: str) -> dict[str, Any] | Missing:
        """Everything the bundle holds of a Learned_Threshold: its value, and what the Trainer recorded with it."""
        record = self._thresholds.get(name)
        return Missing(MISSING) if record is None else dict(record)

    def threshold_names(self) -> list[str]:
        return sorted(self._thresholds)


def record_substitution(report: ReportBuilder, artifact: str, technique: str, kind: str, cause: str, fallback: str) -> bool:
    """Write the ``substitutions`` entry of an artifact a Technique asked for and the bundle could not supply.

    One entry is kept per (artifact, Technique, Decision_Point kind); returns
    whether this one was new.
    """
    if cause not in CAUSES:
        raise ValueError(f"the cause of a missing artifact is one of {', '.join(CAUSES)}, not {cause!r}")
    return report.substitution(Substitution(artifact, technique, kind, cause, fallback))


# ---------------------------------------------------------------------------
# The training manifest
# ---------------------------------------------------------------------------

BundleId = str

TECHNIQUE_OFF: Final = "the Technique that produces it is disabled in the training configuration"
NOT_REPRODUCIBLE: Final = ("bundle_id", "created")


@dataclass(frozen=True)
class Omission:
    """An artifact or a Learned_Threshold the Model_Bundle goes without, as the training manifest records it."""

    artifact: str
    reason: str
    class_counts: Mapping[str, int] | None = None  # of the examples of the split the reason names; None where it does not apply

    def to_json(self) -> dict[str, Any]:
        return {"artifact": self.artifact, "reason": self.reason, "class_counts": None if self.class_counts is None else dict(self.class_counts)}


# The lists of the manifest whose order says nothing, with what each is put in order of.
_ORDERED: Final[dict[str, tuple[str, ...]]] = {
    "excluded_schemas": ("id",), "ws_excluded": ("id",), "collections": ("schema_id", "k"), "omitted_artifacts": ("artifact",), "labeling_functions": ("id",),
}  # fmt: skip


@dataclass(frozen=True)
class TrainingManifest:
    """What a training run used, left out, and made.

    Every field holds JSON values. Objects have their keys, and lists their entries, in one fixed order, so equal
    runs give equal bytes but for the two fields ``comparable`` removes. The writer of the Model_Bundle fills in
    ``bundle_id``, ``created`` and ``artifacts``.
    """

    training_config: Mapping[str, Any]  # every setting, the defaults included
    seed: int
    schema_split: Mapping[str, Any]  # its id and seed
    schemas: Mapping[str, Any]  # the identifiers of the schemas used, by split
    excluded_schemas: list[dict[str, Any]] = field(default_factory=list)  # id, reason
    collections: list[dict[str, Any]] = field(default_factory=list)  # schema_id, k, split, sampled_params
    example_exclusions: Mapping[str, Any] = field(default_factory=dict)  # counts by kind and cause
    omitted_artifacts: list[dict[str, Any]] = field(default_factory=list)  # artifact, reason, class_counts
    metrics: Mapping[str, Any] = field(default_factory=dict)  # by the name of the model: n_val, acc, macro_f1, ece_before, ece_after
    unlabeled_collections: list[str] = field(default_factory=list)
    ws_excluded: list[dict[str, Any]] = field(default_factory=list)  # id, reason
    ws_removed_docs: int = 0
    labeling_functions: list[dict[str, Any]] = field(default_factory=list)
    ws_examples: Mapping[str, int] = field(default_factory=dict)  # by kind
    trainer_version: str = jsinfer.__version__
    artifacts: Mapping[str, Any] = field(default_factory=dict)  # path and sha256, by name
    bundle_id: str = ""
    created: str = ""

    def __post_init__(self) -> None:
        for held in fields(self):
            value = json.loads(sorted_canonical_bytes(getattr(self, held.name)))
            if held.name in _ORDERED:
                value.sort(key=lambda entry, keys=_ORDERED[held.name]: tuple(entry[key] for key in keys))
            elif held.name == "unlabeled_collections":
                value.sort()
            elif held.name == "schemas":
                value = {split: sorted(ids) for split, ids in value.items()}
            object.__setattr__(self, held.name, value)

    def to_json(self) -> dict[str, Any]:
        return {name: getattr(self, name) for name in sorted(held.name for held in fields(self))}

    @classmethod
    def from_json(cls, held: Mapping[str, Any]) -> TrainingManifest:
        """The manifest in ``manifest.json``. Raises ``ValueError`` unless it has exactly the fields of one."""
        names = {one.name for one in fields(cls)}
        if held.keys() != names:
            raise ValueError(f"not a training manifest: the fields {', '.join(sorted(held.keys() ^ names))} are missing or unknown")
        return cls(**held)


def comparable(manifest: TrainingManifest) -> dict[str, Any]:
    """The manifest without the two values that are new in every training run (21.7)."""
    return {name: value for name, value in manifest.to_json().items() if name not in NOT_REPRODUCIBLE}


# ---------------------------------------------------------------------------
# Writing
# ---------------------------------------------------------------------------

_PICKLE_PROTOCOL: Final = 5


def artifact_path(name: str) -> str:
    """The file of an artifact inside a Model_Bundle. Raises ``KeyError`` for a name no artifact has."""
    group, _, rest = name.partition(".")
    if name == SEMANTIC_CLASSIFIER or (group == "dm" and rest):
        return f"models/{name}.joblib"
    if name == SEMANTIC_MAPPING or (group == "label_model" and rest):
        return f"models/{name}.json"
    if name == CORPUS_INDEX:
        return "corpus/index.sqlite"
    if name == CORPUS_PATHS:
        return "corpus/paths.jsonl"
    if name.startswith("corpus.minhash."):
        return f"corpus/{name.removeprefix('corpus.')}.npz"
    raise KeyError(f"{name!r} is not the name of an artifact")


def _write_artifact(file: Path, held: Any) -> str:
    """Write one artifact and return the SHA-256 of its bytes, which are a function of ``held`` alone."""
    file.parent.mkdir(exist_ok=True)
    if file.suffix == ".joblib":
        joblib.dump(held, file, compress=0, protocol=_PICKLE_PROTOCOL)
    elif file.suffix == ".json":
        file.write_bytes(canonical_dumps(json.loads(sorted_canonical_bytes(held))))  # in order of the keys
    elif isinstance(held, bytes):
        file.write_bytes(held)
    else:
        shutil.copyfile(held, file)
    with file.open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def write_bundle(out_dir: Path, artifacts: Mapping[str, Any], thresholds: Iterable[ThresholdRecord], manifest: TrainingManifest) -> BundleId:
    """Write the Model_Bundle ``out_dir/bundle-<uuid>`` and return its identifier, the name of the directory.

    ``artifacts`` are by name: an object to pickle for a model, a JSON value for a ``.json`` file, and the bytes
    of a file under ``corpus/`` or the path to copy it from. Raises ``ValueError`` when the manifest lists as omitted
    something that is given. After an error ``out_dir`` holds nothing of the bundle.
    """
    records = {record.name: record.to_json() for record in thresholds}
    both = sorted({entry["artifact"] for entry in manifest.omitted_artifacts} & (artifacts.keys() | records.keys()))
    if both:
        raise ValueError(f"the manifest lists as omitted what is to be written: {', '.join(both)}")
    out_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".jsinfer-", dir=out_dir) as held:
        identifier = f"bundle-{uuid.uuid4()}"
        directory = Path(held) / identifier
        directory.mkdir()
        listed = {name: {"path": artifact_path(name), "sha256": _write_artifact(directory / artifact_path(name), content)} for name, content in sorted_items(artifacts)}
        complete = replace(manifest, artifacts=listed, bundle_id=identifier, created=datetime.now(UTC).isoformat(timespec="seconds"))
        for file, content in (("thresholds.json", dict(sorted_items(records))), ("feature_spec.json", feature_spec()), ("manifest.json", complete.to_json())):
            (directory / file).write_bytes(canonical_dumps(content))
        directory.rename(out_dir / identifier)
    return identifier
