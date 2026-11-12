"""The dependency pins (Requirements 29.5, 36.1)."""

from __future__ import annotations

import re
import tomllib
from collections import Counter

from tests.conftest import REPO_ROOT


def _pyproject() -> dict:
    return tomllib.loads((REPO_ROOT / "pyproject.toml").read_text(encoding="utf-8"))


def _requirements() -> list[str]:
    project = _pyproject()
    groups = project.get("dependency-groups", {})
    return [*project["project"]["dependencies"], *(r for group in groups.values() for r in group)]


def test_the_lock_file_resolves_each_package_to_one_version() -> None:
    lock = tomllib.loads((REPO_ROOT / "uv.lock").read_text(encoding="utf-8"))
    versions = Counter(package["name"] for package in lock["package"])
    assert versions and all(count == 1 for count in versions.values()), versions


def test_every_dependency_is_pinned_to_one_version() -> None:
    requirements = _requirements()
    assert requirements
    for requirement in requirements:
        assert re.fullmatch(r"[A-Za-z0-9_.-]+==[0-9][0-9A-Za-z.]*", requirement), requirement


def test_every_pinned_dependency_is_the_locked_version() -> None:
    lock = tomllib.loads((REPO_ROOT / "uv.lock").read_text(encoding="utf-8"))
    locked = {package["name"]: package["version"] for package in lock["package"]}
    for requirement in _requirements():
        name, version = requirement.split("==")
        assert locked[name.lower().replace("_", "-")] == version, requirement


def test_the_dafny_runtime_is_pinned_to_the_toolchain_release(verify) -> None:
    pins = dict(requirement.split("==") for requirement in _pyproject()["project"]["dependencies"])
    assert pins["DafnyRuntimePython"] == verify.load_toolchain().dafny_version
