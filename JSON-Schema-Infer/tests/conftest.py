"""Shared test configuration.

Hypothesis profiles
    ``ci`` (the default) runs 100 examples per property and is derandomized,
    so a failure reproduces on every machine. ``nightly`` runs 500. Select
    one with ``HYPOTHESIS_PROFILE``.

Property tests
    Each property of the design is implemented by exactly one test in
    ``tests/property/``, and every such test carries the tag comment
    ``# Feature: json-schema-inference, Property N: <title>`` directly above
    it, with the title exactly as in the design.
"""

from __future__ import annotations

import importlib.util
import os
import sys
from pathlib import Path
from types import ModuleType

import pytest
from hypothesis import settings

REPO_ROOT = Path(__file__).resolve().parent.parent

settings.register_profile("ci", max_examples=100, derandomize=True, deadline=None)
settings.register_profile("nightly", max_examples=500, deadline=None)
settings.load_profile(os.environ.get("HYPOTHESIS_PROFILE", "ci"))


def load_script(name: str) -> ModuleType:
    """Import ``scripts/<name>.py`` as a module (the scripts directory is not a package)."""
    key = f"jsinfer_scripts_{name}"
    if key not in sys.modules:
        spec = importlib.util.spec_from_file_location(key, REPO_ROOT / "scripts" / f"{name}.py")
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        sys.modules[key] = module
        spec.loader.exec_module(module)
    return sys.modules[key]


@pytest.fixture(scope="session")
def verify() -> ModuleType:
    """``scripts/verify.py``."""
    return load_script("verify")


def write_bundle(directory: Path, *, thresholds: dict | None = None, feature_spec: dict | None = None, files: dict[str, bytes] | None = None,
                 artifacts: dict[str, str] | None = None, bundle_id: str = "test-bundle") -> Path:  # fmt: skip
    """Write a Model_Bundle directory by hand.

    ``files`` maps a path inside the bundle to its bytes; ``artifacts`` maps
    an artifact name to one of those paths, and the manifest records the
    SHA-256 of that file.
    """
    import hashlib
    import json

    files = files or {}
    directory.mkdir(parents=True, exist_ok=True)
    for name, content in files.items():
        (directory / name).parent.mkdir(parents=True, exist_ok=True)
        (directory / name).write_bytes(content)
    listed = {name: {"path": path, "sha256": hashlib.sha256(files[path]).hexdigest()} for name, path in (artifacts or {}).items()}
    (directory / "manifest.json").write_text(json.dumps({"bundle_id": bundle_id, "artifacts": listed}), encoding="utf-8")
    (directory / "thresholds.json").write_text(json.dumps(thresholds or {}), encoding="utf-8")
    (directory / "feature_spec.json").write_text(json.dumps(feature_spec or {"entries": {}}), encoding="utf-8")
    return directory


@pytest.fixture
def empty_bundle(tmp_path: Path) -> Path:
    """A valid Model_Bundle with no artifacts and no Learned_Thresholds: every run on it uses the Fallback_Behaviors."""
    return write_bundle(tmp_path / "empty-bundle", bundle_id="empty")


@pytest.fixture
def all_techniques(monkeypatch: pytest.MonkeyPatch) -> dict:
    """A registry in which every Technique is implemented and on by default, as it will be when the tool is complete."""
    import dataclasses

    from jsinfer.config import registry

    specs = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
    monkeypatch.setattr(registry, "TECHNIQUES", specs)
    return specs


@pytest.fixture
def make_ctx(empty_bundle: Path):  # noqa: ANN201
    """``make_ctx(config=None, bundle=None, models=None)``: an inference context.

    The Run_Configuration is the defaults when none is given, and the
    Model_Bundle the ``empty_bundle`` fixture (a bundle or its directory may
    be given). ``models`` maps a Decision_Model artifact name to a stub.
    """
    from jsinfer.decide.context import make_context
    from jsinfer.learn.bundle import ModelBundle

    def build(config=None, bundle=None, models=None):  # noqa: ANN001, ANN202
        held = bundle if isinstance(bundle, ModelBundle) else ModelBundle.open(bundle if bundle is not None else empty_bundle)
        return make_context(config, held, models=models)

    return build


SCHEMA_FIXTURES = REPO_ROOT / "tests" / "fixtures" / "schemas"


def corpus_schemas() -> list[tuple[str, object, list, list]]:
    """Every schema with test documents the tests run over: ``(name, schema, positives, negatives)``.

    At this point these are the hand-written fixtures of ``tests/fixtures/schemas``. The corpus loader extends
    this function to add each fully supported pinned-corpus schema with its SchemaStore test files.
    """
    import json

    found = []
    for path in sorted(SCHEMA_FIXTURES.glob("*.json")):
        body = json.loads(path.read_text(encoding="utf-8"))
        found.append((path.stem, body["schema"], body["positives"], body["negatives"]))
    return found


def pytest_generate_tests(metafunc: pytest.Metafunc) -> None:
    """A test that takes ``corpus_schema`` runs once per entry of ``corpus_schemas()`` and names none of them."""
    if "corpus_schema" in metafunc.fixturenames:
        entries = corpus_schemas()
        metafunc.parametrize("corpus_schema", entries, ids=[entry[0] for entry in entries])
