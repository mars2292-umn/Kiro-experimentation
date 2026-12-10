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
