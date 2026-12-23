"""`jsinfer list-techniques` and `jsinfer list-thresholds`, run as a subprocess (task 12.10)."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

import pytest

from jsinfer.config import registry
from tests.conftest import REPO_ROOT, write_bundle

# Every file the process opens is printed to stderr, so the tests can see that no input was read.
AUDIT = """
import sys

def hook(event, args):
    if event == "open" and isinstance(args[0], str):
        print("OPENED " + args[0], file=sys.stderr)

sys.addaudithook(hook)
from jsinfer.cli import main
sys.exit(main(sys.argv[1:]))
"""


def run(*arguments: str, cwd: Path, audit: bool = False) -> subprocess.CompletedProcess[str]:
    command = [sys.executable, "-c", AUDIT, *arguments] if audit else [sys.executable, "-m", "jsinfer", *arguments]
    return subprocess.run(command, cwd=cwd, capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=120, check=False)


def opened(result: subprocess.CompletedProcess[str]) -> list[str]:
    return [line.removeprefix("OPENED ") for line in result.stderr.splitlines() if line.startswith("OPENED ")]


def test_list_techniques_prints_one_line_per_registered_technique(tmp_path: Path) -> None:
    result = run("list-techniques", cwd=tmp_path)
    assert result.returncode == 0 and result.stderr == ""
    lines = result.stdout.splitlines()
    assert [line.split("\t")[0] for line in lines] == sorted(registry.technique_ids())
    by_id = {line.split("\t")[0]: line.split("\t") for line in lines}
    for described in registry.describe():
        fields = by_id[described.id]
        assert fields[1] == ("default=on" if described.default_enabled else "default=off")
        assert fields[2].startswith("serves: ") and fields[3].startswith("requires: ")
        for point in described.served:
            assert f"{point.kind} (rank {point.rank}, fallback: {point.fallback_doc})" in fields[2]
        assert fields[3] == "requires: " + (", ".join(described.prerequisites) or "none")
    assert "structure.hybrid_record_map" in by_id and by_id["structure.hybrid_record_map"][3] == "requires: decide.mdl"


def test_list_techniques_opens_no_collection_and_no_bundle(tmp_path: Path) -> None:
    (tmp_path / "data.jsonl").write_text('{"a": 1}\n', encoding="utf-8")
    result = run("list-techniques", cwd=tmp_path, audit=True)
    assert result.returncode == 0 and len(result.stdout.splitlines()) == len(registry.technique_ids())
    files = opened(result)
    assert not [name for name in files if name.endswith((".json", ".jsonl", ".ndjson", ".joblib", ".sqlite", ".toml"))], files
    assert not [name for name in files if "bundles" in Path(name).parts or str(tmp_path) in name], files


def test_list_thresholds_of_the_default_bundle_exits_zero(tmp_path: Path) -> None:
    result = run("list-thresholds", cwd=tmp_path, audit=True)
    names = [line.split("\t")[0] for line in result.stdout.splitlines()]
    assert result.returncode == 0 and names == [
        "cooccur.min_confidence", "cooccur.min_support", "corpus.suggest_min_confidence", "dbscan.eps", "dbscan.min_samples", "exclusion.min_confidence", "fd.min_confidence",
        "hdbscan.min_cluster_size", "iforest.score", "ind.min_confidence", "keys.min_confidence", "lof.n_neighbors", "lof.score", "lsh.keyset_jaccard",
        "semantic.min_probability", "tagged.branch_support",
    ]  # fmt: skip
    assert all("bundle=" in line for line in result.stdout.splitlines())
    files = opened(result)
    assert any(name.endswith("bundles/default/manifest.json") for name in files)
    assert not [name for name in files if name.endswith((".jsonl", ".ndjson", ".joblib", ".sqlite"))], files


def test_list_thresholds_reads_the_named_bundle(tmp_path: Path) -> None:
    bundle = write_bundle(tmp_path / "mine", bundle_id="mine-1", thresholds={"a.b": {"value": 0.5}})
    result = run("list-thresholds", "--bundle", str(bundle), cwd=tmp_path, audit=True)
    assert result.returncode == 0
    assert str(bundle / "manifest.json") in opened(result) and str(bundle / "thresholds.json") in opened(result)


def test_list_thresholds_prints_one_line_per_registered_threshold(tmp_path: Path) -> None:
    kind = registry.decision_point_kinds()[0]
    technique = registry.DECISION_POINTS[kind].serving[0]
    bundle = write_bundle(tmp_path / "mine", bundle_id="mine-1", thresholds={"test.ratio": {"value": 0.25}})
    script = f"""
import sys
from jsinfer.config import thresholds
from jsinfer.config.thresholds import ThresholdSpec
thresholds.THRESHOLDS.clear()
thresholds.register(ThresholdSpec("test.ratio", {technique!r}, {kind!r}, "f1", (0.0, 1.0)))
thresholds.register(ThresholdSpec("test.count", {technique!r}, {kind!r}, "ari", (1, 9), integer=True))
from jsinfer.cli import main
sys.exit(main(["list-thresholds", "--bundle", {str(bundle)!r}]))
"""
    result = subprocess.run([sys.executable, "-c", script], cwd=tmp_path, capture_output=True, text=True, timeout=120, check=False)
    assert result.returncode == 0, result.stderr
    assert result.stdout.splitlines() == [
        f"test.count\ttechnique={technique}\tdecision_point={kind}\tno valid value (missing)\tbundle=mine-1",
        f"test.ratio\ttechnique={technique}\tdecision_point={kind}\tvalue=0.25\tbundle=mine-1",
    ]


def test_a_bundle_that_cannot_be_loaded_exits_two_with_a_message_naming_it(tmp_path: Path) -> None:
    result = run("list-thresholds", "--bundle", "bundles/absent", cwd=tmp_path)
    assert result.returncode == 2 and result.stdout == ""
    assert "Model_Bundle bundles/absent: no such bundle" in result.stderr
    broken = write_bundle(tmp_path / "broken")
    (broken / "manifest.json").write_text("{", encoding="utf-8")
    result = run("list-thresholds", "--bundle", str(broken), cwd=tmp_path)
    assert result.returncode == 2 and f"Model_Bundle {broken}: manifest.json cannot be parsed" in result.stderr


@pytest.mark.parametrize("arguments", [[], ["no-such-command"], ["list-techniques", "--bundle", "x"], ["list-thresholds", "extra"]])
def test_a_malformed_command_line_exits_two(tmp_path: Path, arguments: list[str]) -> None:
    result = run(*arguments, cwd=tmp_path)
    assert result.returncode == 2 and result.stdout == "" and "usage: jsinfer" in result.stderr


def test_the_installed_script_runs_the_same_command(tmp_path: Path) -> None:
    script = Path(sys.executable).parent / "jsinfer"
    if not script.exists():
        pytest.skip("the jsinfer script is not installed in this environment")
    result = subprocess.run([str(script), "list-techniques"], cwd=tmp_path, capture_output=True, text=True, timeout=120, check=False)
    assert result.returncode == 0 and len(result.stdout.splitlines()) == len(registry.technique_ids())
    assert REPO_ROOT.is_dir()
