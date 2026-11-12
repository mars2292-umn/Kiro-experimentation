"""The dependency pins, the supported interpreters, and the CI matrix (Requirements 29.1, 29.5, 36.1)."""

from __future__ import annotations

import re
import tomllib
from collections import Counter
from pathlib import Path

from tests.conftest import REPO_ROOT

_PIN = re.compile(r"([A-Za-z0-9_.-]+)(?:\[[A-Za-z0-9_.,-]+\])?==([0-9][0-9A-Za-z.]*)")
_CLASSIFIER = "Programming Language :: Python :: "
_WORKFLOW = Path(".github") / "workflows" / "jsinfer-tests.yml"

Minor = tuple[int, int]


def _pyproject() -> dict:
    return tomllib.loads((REPO_ROOT / "pyproject.toml").read_text(encoding="utf-8"))


def _lock() -> dict:
    return tomllib.loads((REPO_ROOT / "uv.lock").read_text(encoding="utf-8"))


def _group(groups: dict, name: str) -> list[str]:
    """One dependency group, with each `{include-group = ...}` entry replaced by that group's members."""
    members: list[str] = []
    for entry in groups[name]:
        members.extend(_group(groups, entry["include-group"]) if isinstance(entry, dict) else [entry])
    return members


def _requirements() -> list[str]:
    """Every direct dependency: runtime, extras, and dependency groups.

    The Trainer's and the Evaluation_Harness's own dependencies are declared
    in one of these places, so the checks below cover them.
    """
    project = _pyproject()
    extras = project["project"].get("optional-dependencies", {})
    groups = project.get("dependency-groups", {})
    return [
        *project["project"]["dependencies"],
        *project.get("tool", {}).get("uv", {}).get("dev-dependencies", []),
        *(r for name in sorted(extras) for r in extras[name]),
        *(r for name in sorted(groups) for r in _group(groups, name)),
    ]


def _normalized(name: str) -> str:
    return re.sub(r"[-_.]+", "-", name).lower()


def _minor(text: str) -> Minor:
    major, minor = text.split(".")
    return int(major), int(minor)


def _classified_minors() -> list[Minor]:
    """The CPython minor versions the classifiers of the project metadata name."""
    classifiers = _pyproject()["project"].get("classifiers", [])
    names = [c.removeprefix(_CLASSIFIER) for c in classifiers if c.startswith(_CLASSIFIER)]
    return sorted(_minor(name) for name in names if re.fullmatch(r"\d+\.\d+", name))


def _workflow() -> str:
    # The git root is the project directory or its parent.
    for root in (REPO_ROOT, REPO_ROOT.parent):
        if (root / _WORKFLOW).is_file():
            return (root / _WORKFLOW).read_text(encoding="utf-8")
    raise AssertionError(f"{_WORKFLOW} not found")


def _matrix_axis(name: str) -> list[str]:
    """One axis of the workflow's matrix, which is written as a one-line list."""
    lines = re.findall(rf"^ +{re.escape(name)}: \[(.*)\]$", _workflow(), flags=re.MULTILINE)
    assert len(lines) == 1, (name, lines)
    items = [item.strip().strip("\"'") for item in lines[0].split(",")]
    assert all(items), (name, lines)
    return items


def _run_commands() -> list[str]:
    return [line.strip() for line in re.findall(r"^ +run: (.+)$", _workflow(), flags=re.MULTILINE)]


def _runner_platform(system: str) -> tuple[str, tuple[str, ...]]:
    """The wheel platform family and the architectures a GitHub-hosted runner image installs."""
    arm = system.endswith("-arm")
    if system.startswith("macos-"):
        # The hosted macOS images are Apple silicon unless the label says Intel.
        return "macosx", ("x86_64", "universal2") if system.endswith("-intel") else ("arm64", "universal2")
    if system.startswith("ubuntu-"):
        return "manylinux", ("aarch64",) if arm else ("x86_64",)
    raise AssertionError(f"no wheel platform known for the runner {system}")


def _wheel_fits(filename: str, minor: Minor, platform: str, architectures: tuple[str, ...]) -> bool:
    """Whether a wheel file installs on that CPython minor version, platform, and architecture."""
    python_tag, abi_tag, platform_tag = filename.removesuffix(".whl").split("-")[-3:]
    if platform_tag != "any" and not any(
        part.startswith(platform) and part.endswith(architectures) for part in platform_tag.split(".")
    ):
        return False
    for tag in python_tag.split("."):
        if tag == "py3":
            return True
        if tag.startswith("cp3") and tag[3:].isdigit():
            built_for = (3, int(tag[3:]))
            abis = abi_tag.split(".")
            if built_for == minor and (f"cp3{minor[1]}" in abis or "abi3" in abis or "none" in abis):
                return True
            if built_for < minor and "abi3" in abis:
                return True
    return False


def test_the_lock_file_resolves_each_package_to_one_version() -> None:
    versions = Counter(package["name"] for package in _lock()["package"])
    assert versions and all(count == 1 for count in versions.values()), versions


def test_every_dependency_is_pinned_to_one_version() -> None:
    requirements = _requirements()
    assert requirements
    for requirement in requirements:
        assert _PIN.fullmatch(requirement), requirement


def test_every_pinned_dependency_is_the_locked_version() -> None:
    locked = {package["name"]: package["version"] for package in _lock()["package"]}
    for requirement in _requirements():
        pin = _PIN.fullmatch(requirement)
        assert pin, requirement
        assert locked.get(_normalized(pin[1])) == pin[2], requirement


def test_the_dafny_runtime_is_pinned_to_the_toolchain_release(verify) -> None:
    pins = dict(requirement.split("==") for requirement in _pyproject()["project"]["dependencies"])
    assert pins["DafnyRuntimePython"] == verify.load_toolchain().dafny_version


def test_the_lock_file_holds_every_package_it_depends_on() -> None:
    packages = _lock()["package"]
    locked = {package["name"] for package in packages}
    for package in packages:
        groups = package.get("dev-dependencies", {})
        extras = package.get("optional-dependencies", {})
        edges = [
            *package.get("dependencies", []),
            *(edge for name in sorted(groups) for edge in groups[name]),
            *(edge for name in sorted(extras) for edge in extras[name]),
        ]
        for edge in edges:
            assert edge["name"] in locked, (package["name"], edge["name"])
            assert "version" not in edge, (package["name"], edge)  # only a forked lock names one


def test_the_lock_file_was_made_from_the_declared_dependencies() -> None:
    project = _pyproject()
    (root,) = [p for p in _lock()["package"] if p["name"] == _normalized(project["project"]["name"])]
    metadata = root.get("metadata", {})

    def locked_pins(entries: list[dict]) -> list[str]:
        return sorted(f"{entry['name']}{entry['specifier']}" for entry in entries if "extra" not in entry)

    def declared_pins(requirements: list[str]) -> list[str]:
        pins = [_PIN.fullmatch(requirement) for requirement in requirements]
        return sorted(f"{_normalized(pin[1])}=={pin[2]}" if pin else "unpinned" for pin in pins)

    assert locked_pins(metadata.get("requires-dist", [])) == declared_pins(project["project"]["dependencies"])
    groups = project.get("dependency-groups", {})
    locked_groups = metadata.get("requires-dev", {})
    assert sorted(locked_groups) == sorted(groups)
    for name in sorted(groups):
        assert locked_pins(locked_groups[name]) == declared_pins(sorted(set(_group(groups, name)))), name
    extras = project["project"].get("optional-dependencies", {})
    locked_extras = sorted(
        (entry["extra"], f"{entry['name']}{entry['specifier']}")
        for entry in metadata.get("requires-dist", [])
        if "extra" in entry
    )
    declared_extras = sorted((name, pin) for name in extras for pin in declared_pins(extras[name]))
    assert locked_extras == declared_extras


def test_the_supported_interpreters_start_at_cpython_3_11() -> None:
    requires = _pyproject()["project"]["requires-python"]
    lower_bounds = re.findall(r">=\s*(\d+\.\d+)(?![.\d])", requires)
    assert [_minor(bound) for bound in lower_bounds] == [(3, 11)], requires
    assert _lock()["requires-python"] == requires
    classified = _classified_minors()
    if classified:  # the classifiers list the supported minor versions one by one
        assert classified[0] == (3, 11), classified
        assert classified == [(3, 11 + i) for i in range(len(classified))], classified


def test_the_ci_matrix_covers_every_supported_interpreter_on_macos_and_linux() -> None:
    minors = [_minor(version) for version in _matrix_axis("python-version")]
    assert minors[0] == (3, 11), minors
    assert minors == [(3, 11 + i) for i in range(len(minors))], minors
    classified = _classified_minors()
    if classified:
        assert minors == classified, (minors, classified)
    for bound in re.findall(r"<\s*(\d+\.\d+)", _pyproject()["project"]["requires-python"]):
        assert minors[-1] == (_minor(bound)[0], _minor(bound)[1] - 1), (minors, bound)
    systems = _matrix_axis("os")
    assert any(system.startswith("macos-") for system in systems), systems
    assert any(system.startswith("ubuntu-") for system in systems), systems
    workflow = _workflow()
    for removed_cell in ("exclude:", "include:", "continue-on-error", "if:"):
        assert removed_cell not in workflow, removed_cell
    # Every job takes its runner and its interpreter from the matrix cell.
    assert re.findall(r"^ +runs-on: (.+)$", workflow, flags=re.MULTILINE) == ["${{ matrix.os }}"]
    assert "UV_PYTHON: ${{ matrix.python-version }}" in workflow
    assert re.search(r"^  push:$", workflow, flags=re.MULTILINE)
    assert re.search(r"^  pull_request:$", workflow, flags=re.MULTILINE)
    assert "working-directory: " + REPO_ROOT.name in workflow


def test_every_ci_cell_installs_from_the_lock_file_and_runs_the_whole_suite() -> None:
    commands = _run_commands()
    assert "uv sync --locked" in commands, commands
    # No path, -k, -m, or --ignore: tests/integration runs on every cell.
    assert "uv run --locked pytest" in commands, commands
    options = _pyproject()["tool"]["pytest"]["ini_options"]
    assert options["testpaths"] == ["tests"], options
    for selection in ("-k", "-m", "--ignore", "--deselect", "--co", "-x", "--maxfail", "--lf", "--sw"):
        assert selection not in options.get("addopts", "").replace("=", " ").split(), selection
    assert "PYTEST_ADDOPTS" not in _workflow()
    assert (REPO_ROOT / "tests" / "integration").is_dir()
    for command in commands:
        if command.startswith("uv "):
            assert "--locked" in command, command


def test_every_locked_package_has_a_wheel_for_every_ci_cell() -> None:
    # An interpreter that a pinned native package has no wheel for cannot
    # install from the lock file without a compiler.
    minors = [_minor(version) for version in _matrix_axis("python-version")]
    systems = _matrix_axis("os")
    for package in _lock()["package"]:
        wheels = [wheel["url"].rsplit("/", 1)[1] for wheel in package.get("wheels", [])]
        if not wheels:
            assert package["source"].keys() & {"editable", "virtual"}, package["name"]
            continue
        if all(name.endswith("-any.whl") for name in wheels):
            continue
        for minor in minors:
            for system in systems:
                fits = [name for name in wheels if _wheel_fits(name, minor, *_runner_platform(system))]
                assert fits, (package["name"], minor, system)


def test_a_wheel_fits_only_its_own_interpreter_platform_and_architecture() -> None:
    arm_mac, intel_linux = ("macosx", ("arm64", "universal2")), ("manylinux", ("x86_64",))
    assert _wheel_fits("numpy-2.4.6-cp314-cp314-macosx_14_0_arm64.whl", (3, 14), *arm_mac)
    assert not _wheel_fits("numpy-2.4.6-cp314-cp314-macosx_14_0_arm64.whl", (3, 15), *arm_mac)
    assert not _wheel_fits("numpy-2.4.6-cp314-cp314-macosx_14_0_x86_64.whl", (3, 14), *arm_mac)
    assert not _wheel_fits("numpy-2.4.6-cp314-cp314t-macosx_14_0_arm64.whl", (3, 14), *arm_mac)
    assert not _wheel_fits("numpy-2.4.6-pp311-pypy311_pp73-macosx_14_0_arm64.whl", (3, 11), *arm_mac)
    universal = "orjson-3.13.0-cp312-cp312-macosx_10_15_x86_64.macosx_11_0_arm64.macosx_10_15_universal2.whl"
    assert _wheel_fits(universal, (3, 12), *arm_mac) and not _wheel_fits(universal, (3, 12), *intel_linux)
    stable = "jsonschema_rs-0.61.2-cp310-abi3-manylinux2014_x86_64.manylinux_2_17_x86_64.whl"
    assert _wheel_fits(stable, (3, 11), *intel_linux) and _wheel_fits(stable, (3, 14), *intel_linux)
    assert not _wheel_fits("hypothesis-6.170.15-cp315-abi3.abi3t-manylinux_2_31_riscv64.whl", (3, 14), *intel_linux)
    assert not _wheel_fits("hypothesis-6.170.15-cp315-abi3.abi3t-manylinux2014_x86_64.whl", (3, 14), *intel_linux)
    assert not _wheel_fits("regress-2026.9.1-cp313-cp313-musllinux_1_2_x86_64.whl", (3, 13), *intel_linux)
    assert not _wheel_fits("regress-2026.9.1-cp313-cp313-manylinux_2_17_aarch64.whl", (3, 13), *intel_linux)
    assert _wheel_fits("pytest-9.2.0-py3-none-any.whl", (3, 13), *intel_linux)
    assert _runner_platform("macos-latest") == arm_mac and _runner_platform("ubuntu-24.04") == intel_linux
