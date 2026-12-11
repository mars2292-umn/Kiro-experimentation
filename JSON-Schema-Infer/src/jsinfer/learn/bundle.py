"""The Model_Bundle reader: what training produced, opened read-only for a run.

A bundle is a directory:

    manifest.json        identity, and the SHA-256 of every file under models/ and corpus/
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
"""

from __future__ import annotations

import hashlib
import json
import re
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any, Final

import joblib

from jsinfer.config import registry
from jsinfer.config.run_config import ConfigError
from jsinfer.core.report import ReportBuilder, Substitution

MISSING, CHECKSUM, FEATURE_SPEC = "missing", "checksum", "feature-spec"
CAUSES: Final = (MISSING, CHECKSUM, FEATURE_SPEC)
TRAINED_WITH: Final = ("synthetic", "weak")
SEMANTIC_CLASSIFIER: Final = "semantic_type"
CORPUS_INDEX: Final = "corpus.index"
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
    """The name of the Decision_Model of a Judgment_Call kind: ``dm.<kind>.synthetic`` or ``dm.<kind>.weak``."""
    if kind not in registry.decision_point_kinds():
        raise KeyError(f"{kind!r} is not a Decision_Point kind")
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
        """Open the bundle at a path, or the one an identifier names inside the installed package.

        ``feature_spec`` is the specification of the running featurizer:
        ``{"version": ..., "entries": {name: ...}}``. Without one no
        Decision_Model can be shown to fit, and each is ``Missing("feature-spec")``.
        """
        identifier = str(identifier_or_path)
        candidates = [Path(identifier_or_path), PACKAGE_ROOT / identifier]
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

    def corpus_index(self) -> Path | Missing:
        """The file of the Corpus_Index, verified, or ``Missing``. The Corpus_Advisor opens it."""
        return self._verified(CORPUS_INDEX)

    # --- Learned_Thresholds --------------------------------------------------------------------

    def threshold(self, name: str) -> Any:
        """The value the bundle holds for a Learned_Threshold, as stored, or ``Missing("missing")``."""
        record = self._thresholds.get(name)
        return Missing(MISSING) if record is None else record["value"]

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
