"""The benchmark configuration ``bench.toml`` (task 35.1)."""

from __future__ import annotations

import tomllib
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.runner import SYSTEMS, BaselineSettings, Variant, BenchConfig, Checkout
from jsinfer.config import resources
from jsinfer.config.run_config import ConfigError

FULL = """
[run]
seed = 3
workers = 2
model_bundle = "bundles/b"
out = "out"
systems = ["inferrer", "jsonoid"]

[corpus]
manifest = "c/manifest.json"
split = "c/split.json"
schemastore = "checkouts/schemastore"
schemastore_revision = "abc"
jsonschemabench = "/data/bench"
jsonschemabench_revision = "def"

[data]
real_datasets = "datasets/manifest.json"
training_sizes = [5, 50]
heldout_documents = 20
folds = 3

[certify]
cross_check = false

[baselines.jsonoid]
jar = "jsonoid.jar"
sha256 = "%s"
draft = "draft-07"
args = ["--prop", "Simple"]
release = "v0.40.1"
java = "jre/bin/java"

[baselines.jsonoid.variants.open]
label = "JSONoid (open)"
args = ["--additional-properties"]

[baselines.jsonoid.variants.min]

[baselines.recg]
executable = "bin/recg"

[resources]
"split.max_cutoff" = 0.8
"mutation.target" = 7
""" % ("0a" * 32)


def problems(tables: dict[str, Any]) -> list[str]:
    with pytest.raises(ConfigError) as raised:
        BenchConfig.from_tables(tables)
    return [str(problem) for problem in raised.value.problems]


def test_an_empty_file_gives_the_defaults() -> None:
    config = BenchConfig.from_tables({})
    assert (config.seed, config.model_bundle, config.out) == (0, "bundles/default", Path("results"))
    assert config.systems == SYSTEMS == ("inferrer", "naive_merge", "jsonoid", "recg")
    assert (config.training_sizes, config.heldout_documents, config.folds, config.cross_check) == ((10, 100, 1000), 1000, 5, True)
    assert config.checkout("schemastore") is config.checkout("jsonschemabench") is config.real_datasets is None
    assert config.baseline("jsonoid") == BaselineSettings()
    assert config.workers == resources.spec("workers").default
    assert config.resources == {name: value for name, value in resources.defaults().items() if name != "workers"}


def test_a_full_file_is_read_and_survives_a_round_trip(tmp_path: Path) -> None:
    (tmp_path / "bench.toml").write_text(FULL, encoding="utf-8")
    config = BenchConfig.load(tmp_path / "bench.toml")
    assert (config.seed, config.workers, config.model_bundle, config.out) == (3, 2, "bundles/b", tmp_path / "out")
    assert config.systems == ("inferrer", "jsonoid")
    assert (config.corpus_manifest, config.schema_split) == (tmp_path / "c/manifest.json", tmp_path / "c/split.json")
    assert config.checkout("schemastore") == Checkout(tmp_path / "checkouts/schemastore", "abc")
    assert config.checkout("jsonschemabench") == Checkout(Path("/data/bench"), "def")
    assert config.real_datasets == tmp_path / "datasets/manifest.json"
    assert (config.training_sizes, config.heldout_documents, config.folds, config.cross_check) == ((5, 50), 20, 3, False)
    variants = (Variant("min"), Variant("open", "JSONoid (open)", ("--additional-properties",)))
    assert config.baseline("jsonoid") == BaselineSettings(
        None, tmp_path / "jsonoid.jar", "0a" * 32, "draft-07", ("--prop", "Simple"), "v0.40.1", str(tmp_path / "jre/bin/java"), variants
    )
    assert BenchConfig.from_tables({"baselines": {"jsonoid": {"java": "java"}}}, tmp_path).baseline("jsonoid").java == "java"  # a command stays one
    assert config.baseline("recg") == BaselineSettings(executable=tmp_path / "bin/recg")
    assert config.resources == {**BenchConfig().resources, "split.max_cutoff": 0.8, "mutation.target": 7}
    assert BenchConfig.from_tables(tomllib.loads(config.to_toml())) == config
    assert BenchConfig.from_tables(tomllib.loads(BenchConfig().to_toml())) == BenchConfig()


@pytest.mark.parametrize(
    ("tables", "words"),
    [
        ({"data": {"training_sizes": [10, 0]}}, "data.training_sizes"),
        ({"data": {"training_sizes": [10, True]}}, "data.training_sizes"),
        ({"data": {"training_sizes": [10, 10]}}, "data.training_sizes"),
        ({"data": {"training_sizes": []}}, "data.training_sizes"),
        ({"data": {"folds": 1}}, "data.folds"),
        ({"data": {"heldout_documents": 0}}, "data.heldout_documents"),
        ({"run": {"seed": -1}}, "run.seed"),
        ({"run": {"workers": 0}}, "run.workers"),
        ({"run": {"systems": ["inferrer", "magic"]}}, "unknown system 'magic'"),
        ({"run": {"systems": []}}, "run.systems"),
        ({"run": {"systems": ["recg", "recg"]}}, "run.systems"),
        ({"certify": {"cross_check": 1}}, "certify.cross_check"),
        ({"resources": {"split.max_cutoff": 2.0}}, "split.max_cutoff"),
        ({"resources": {"bench.synth_attempts": 0}}, "bench.synth_attempts"),
        ({"resources": {"nearest.ref_depth": -1}}, "nearest.ref_depth"),
        ({"resources": {"no.such": 1}}, "no.such"),
        ({"run": {"sed": 1}}, "run.sed"),
        ({"extra": {"a": 1}}, "extra"),
        ({"corpus": {"schemastore": "x"}}, "corpus.schemastore_revision"),
        ({"corpus": {"jsonschemabench_revision": "x"}}, "corpus.jsonschemabench"),
        ({"baselines": {"recg": {"executable": "a", "jar": "b"}}}, "both 'executable' and 'jar'"),
        ({"baselines": {"recg": {"sha256": "AB"}}}, "'sha256'"),
        ({"baselines": {"recg": {"draft": "draft-05"}}}, "'draft'"),
        ({"baselines": {"recg": {"args": "x"}}}, "'args'"),
        ({"baselines": {"jsonoid": {"release": ""}}}, "'release'"),
        ({"baselines": {"jsonoid": {"java": 3}}}, "'java'"),
        ({"baselines": {"jsonoid": {"variants": ["a"]}}}, "not a table of variants"),
        ({"baselines": {"jsonoid": {"variants": {"A b": {}}}}}, "the variant name 'A b'"),
        ({"baselines": {"jsonoid": {"variants": {"a": {"extra_args": []}}}}}, "the variant 'a' is not a table of 'label' and 'args'"),
        ({"baselines": {"jsonoid": {"variants": {"a": {"args": "x"}}}}}, "the variant 'a' needs"),
        ({"baselines": {"jsonoid": {"variants": {"a": {"label": ""}}}}}, "the variant 'a' needs"),
        ({"baselines": {"recg": {"path": "x"}}}, "'path' is no setting of a Baseline"),
        ({"baselines": {"other": {}}}, "baselines.other"),
    ],
)
def test_each_bad_setting_is_named(tables: dict[str, Any], words: str) -> None:
    found = problems(tables)
    assert len(found) == 1 and words in found[0]


def test_every_problem_is_in_one_error() -> None:
    found = problems({"data": {"folds": 1, "training_sizes": []}, "run": {"systems": ["magic"]}, "resources": {"mutation.target": 0}})
    assert len(found) == 4
    assert all(any(name in one for one in found) for name in ("data.folds", "data.training_sizes", "run.systems", "mutation.target"))


def test_the_split_proportions_are_left_to_the_split_step() -> None:
    assert BenchConfig.from_tables({"resources": {"split.train": 1.5, "split.val": -1.0}}).resources["split.train"] == 1.5


def test_a_file_that_is_not_there_is_a_configuration_error(tmp_path: Path) -> None:
    with pytest.raises(ConfigError):
        BenchConfig.load(tmp_path / "absent.toml")
