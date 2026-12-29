"""The training configuration, the schemas of a run, and the stages (tasks 33.3 and 33.4)."""

from __future__ import annotations

import json
import pickle
from dataclasses import replace
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry
from jsinfer.config import registry, resources
from jsinfer.config.resources import TRAIN_MAX_SCHEMAS
from jsinfer.config.run_config import ConfigError
from jsinfer.config.thresholds import LOF_NEIGHBORS_GRID, THRESHOLDS
from jsinfer.learn import decision_models, fitting, trainer
from jsinfer.learn.bundle import TECHNIQUE_OFF, ModelBundle, Omission, TrainingManifest
from jsinfer.learn.decision_models import ModelMetrics
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.learn.synth import Distribution, GeneratorConfig
from jsinfer.learn.trainer import (
    CALIBRATE, STAGES, TRAINING_SETTINGS, KindExamples, Trainer, TrainingConfig, TrainingError, TrainingSetting, cap_schemas, handed_to_a_fit,
    model_technique, register_setting, run_counts, verify_inputs,
)  # fmt: skip
from tests.conftest import REPO_ROOT

INPUTS = {"corpus_manifest": "manifest.json", "schema_split": "split.json"}
NEEDED = {f"inputs.{name}": value for name, value in INPUTS.items()}


def problems(**tables: Any) -> dict[str, str]:
    """What is reported of a configuration, by setting."""
    with pytest.raises(ConfigError) as caught:
        TrainingConfig.from_tables({"inputs": INPUTS, **tables})
    return {", ".join(problem.settings): problem.message for problem in caught.value.problems}


# --- the configuration -------------------------------------------------------------------------


def test_a_file_gives_every_setting_and_the_rest_are_at_their_defaults(tmp_path: Path) -> None:
    file = tmp_path / "train.toml"
    file.write_text(
        '[inputs]\ncorpus_manifest = "corpus/manifest.json"\nschema_split = "/abs/split.json"\nschemas = ["b", "a"]\n'
        "[run]\nseed = 5\nworkers = 2\n"
        '[generator]\nsize = {distribution = "constant", value = 4}\n'
        '[techniques]\n"variants.dbscan" = false\n'
        '[resources]\n"train.max_schemas" = 10\n"ece.bins" = 5\n'
    )
    cfg = TrainingConfig.load(file)
    assert (cfg.seed, cfg.workers, cfg.schemas) == (5, 2, ["b", "a"])
    assert cfg.corpus_manifest == tmp_path / "corpus" / "manifest.json" and cfg.schema_split == Path("/abs/split.json")
    assert cfg.generator == replace(GeneratorConfig(), size=Distribution("constant", {"value": 4}))
    assert cfg.techniques == {name: spec.default_enabled and name != "variants.dbscan" for name, spec in registry.TECHNIQUES.items()}
    expected = {**resources.defaults(), TRAIN_MAX_SCHEMAS: 10, "ece.bins": 5}
    del expected["workers"]
    assert cfg.resources == expected

    held = cfg.to_json()
    assert held.keys() == {"generator", "inputs", "resources", "run", "techniques", "weak_supervision"}
    assert held["weak_supervision"] == {"enabled": False, "unlabeled_manifest": None, "real_datasets_manifest": None, "slice_sizes": [], "slices_per_size": 0}
    assert held["inputs"] == {"corpus_manifest": "corpus/manifest.json", "schema_split": "/abs/split.json", "schemas": ["b", "a"]}
    assert held["techniques"] == cfg.techniques and held["resources"] == cfg.resources and held["generator"].keys() == {"size", "presence", "array_length", "enum_skew"}


def test_the_defaults() -> None:
    cfg = TrainingConfig(NEEDED)
    assert (cfg.seed, cfg.schemas, cfg.generator) == (0, None, GeneratorConfig())
    assert cfg.workers == resources.defaults()["workers"] and cfg.resources[TRAIN_MAX_SCHEMAS] == 2_000
    assert cfg == TrainingConfig(NEEDED, Path("elsewhere")) and cfg != TrainingConfig({**NEEDED, "run.seed": 1})


def test_every_offending_setting_is_in_one_error() -> None:
    found = problems(
        inputs={"schema_split": "", "schemas": []}, run={"seed": -1, "workers": 0, "other": 1}, generator={"size": {"distribution": "constant", "value": 0}, "x": 1},
        techniques={"no.such": True}, resources={"ece.bins": 0, "no_such": 1, "workers": 2}, unknown={"a": 1}, seed=3,
    )  # fmt: skip
    assert found.keys() == {
        "inputs.corpus_manifest", "inputs.schema_split", "inputs.schemas", "run.seed", "run.workers", "run.other", "generator.size", "generator.x",
        "techniques.no.such", "ece.bins", "resources.no_such", "resources.workers", "unknown.a", "seed",
    }  # fmt: skip
    assert found["inputs.corpus_manifest"] == "is missing"
    assert found["run.other"] == found["resources.no_such"] == found["resources.workers"] == found["generator.x"] == "unknown setting"
    assert "unknown table" in found["unknown.a"] and "unknown table" in found["seed"]


@pytest.mark.parametrize(
    ("table", "key", "value"),
    [
        ("run", "seed", True), ("run", "seed", 1.0), ("run", "workers", True), ("inputs", "schemas", "a"), ("inputs", "schemas", ["a", 1]),
        ("inputs", "schemas", [""]), ("inputs", "schema_split", 3), ("generator", "size", 4), ("generator", "size", {"value": 4}),
        ("generator", "size", {"distribution": ["constant"], "value": 4}), ("generator", "size", {"distribution": "constant", "value": 1.5}),
        ("generator", "presence", {"distribution": "uniform", "low": 0, "high": 2}), ("generator", "size", {"distribution": "normal", "mean": 1}),
    ],
)  # fmt: skip
def test_a_value_a_setting_does_not_take(table: str, key: str, value: Any) -> None:
    assert problems(**{table: {**(INPUTS if table == "inputs" else {}), key: value}}).keys() == {f"{table}.{key}"}


def test_a_technique_that_is_not_built_cannot_be_enabled() -> None:
    technique = next(name for name, spec in registry.TECHNIQUES.items() if not spec.implemented)
    (name,) = problems(techniques={technique: True})
    assert technique in name


def test_a_later_task_adds_a_table_by_its_settings(monkeypatch) -> None:
    monkeypatch.setattr(trainer, "TRAINING_SETTINGS", dict(TRAINING_SETTINGS))
    register_setting(TrainingSetting("extra.rate", 0.5, lambda value: None if value < 1 else "is too high"))
    assert TrainingConfig(NEEDED).to_json()["extra"] == {"rate": 0.5}
    assert problems(extra={"rate": 2, "b": 1}) == {"extra.rate": "is too high", "extra.b": "unknown setting"}
    for name in ("extra.rate", "techniques.x", "resources.x"):
        with pytest.raises(ValueError, match="registered already"):
            register_setting(TrainingSetting(name, 0, lambda _: None))


def test_a_file_that_cannot_be_read_is_named(tmp_path: Path) -> None:
    with pytest.raises(ConfigError, match=r"absent\.toml"):
        TrainingConfig.load(tmp_path / "absent.toml")


# --- the schemas of a run ----------------------------------------------------------------------


def inputs(directory: Path, unlisted: str = "", unreadable: str = "") -> tuple[CorpusManifest, SchemaSplit]:
    """Training schemas a, b and c, validation schemas d and e, and a held-out schema h, written to ``directory``."""
    splits = {"a": TRAIN, "b": TRAIN, "c": TRAIN, "d": VAL, "e": VAL, "h": HELDOUT}
    schema = {"type": "object", "properties": {"name": {"type": "string"}, "size": {"type": "integer"}}, "required": ["name"]}
    for name in splits:
        if name != unreadable:
            (directory / f"{name}.json").write_text(json.dumps(schema))
    listed = tuple(ManifestEntry(name, "fixture", f"{name}.json") for name in splits if name != unlisted)
    CorpusManifest(listed, directory / "manifest.json").write(directory / "manifest.json")
    SchemaSplit("v1", 7, tuple(SplitEntry(name, name, split) for name, split in splits.items())).write(directory / "split.json")
    return CorpusManifest.load(directory / "manifest.json"), SchemaSplit.load(directory / "split.json")


def test_the_schemas_supplied_are_those_listed_or_every_one_that_is_not_held_out(tmp_path: Path) -> None:
    manifest, split = inputs(tmp_path)
    assert verify_inputs(TrainingConfig(NEEDED), manifest, split) == {TRAIN: ["a", "b", "c"], VAL: ["d", "e"]}
    assert verify_inputs(TrainingConfig({**NEEDED, "inputs.schemas": ["d", "c", "a", "c"]}), manifest, split) == {TRAIN: ["a", "c"], VAL: ["d"]}


def test_every_schema_that_cannot_be_used_is_in_one_error(tmp_path: Path) -> None:
    manifest, split = inputs(tmp_path, unlisted="b", unreadable="e")
    with pytest.raises(TrainingError) as caught:
        verify_inputs(TrainingConfig({**NEEDED, "inputs.schemas": ["x", "h", "e", "b", "a"]}), manifest, split)
    assert caught.value.schema_ids == ("b", "e", "h", "x") and caught.value.stage == "verify the inputs"
    for part in ("'b' is not in the corpus manifest", "'e' cannot be used", "'h' is held out by the Schema_Split v1", "'x' is not in the Schema_Split v1"):
        assert part in str(caught.value)
    again = pickle.loads(pickle.dumps(caught.value))  # noqa: S301 - made here
    assert (str(again), again.schema_ids) == (str(caught.value), caught.value.schema_ids)


def test_the_cap_keeps_the_proportions_and_is_decided_by_the_seed() -> None:
    supplied = {TRAIN: [f"t{i:03}" for i in range(80)], VAL: [f"v{i:03}" for i in range(20)]}
    chosen = cap_schemas(supplied, 10, 0)
    assert (len(chosen[TRAIN]), len(chosen[VAL])) == (8, 2)
    assert all(chosen[name] == sorted(set(chosen[name])) and set(chosen[name]) <= set(supplied[name]) for name in (TRAIN, VAL))
    assert chosen == cap_schemas({name: list(reversed(ids)) for name, ids in supplied.items()}, 10, 0) != cap_schemas(supplied, 10, 1)
    assert cap_schemas(supplied, 100, 0) == supplied
    assert sum(map(len, cap_schemas(supplied, 99, 0).values())) == 99


@pytest.mark.parametrize(
    ("train", "val", "most", "places"),
    [
        (80, 20, 99, (79, 20)), (3, 2, 4, (2, 2)), (2, 1, 2, (1, 1)), (1, 1, 1, (1, 0)), (5, 5, 5, (3, 2)), (100, 1, 10, (9, 1)), (1, 100, 10, (1, 9)),
        (5, 0, 3, (3, 0)), (0, 5, 3, (0, 3)), (0, 0, 3, (0, 0)),
    ],
)  # fmt: skip
def test_the_places_of_each_split(train: int, val: int, most: int, places: tuple[int, int]) -> None:
    chosen = cap_schemas({TRAIN: [f"t{i:03}" for i in range(train)], VAL: [f"v{i:03}" for i in range(val)]}, most, 0)
    assert (len(chosen[TRAIN]), len(chosen[VAL])) == places


# --- the stages --------------------------------------------------------------------------------

ORDER = [
    "verify the inputs", "build the Corpus_Index", "generate collections", "featurize", "fit the Labeling_Function thresholds", "run weak supervision",
    "train the Decision_Models", "train the Semantic_Type_Classifier", "calibrate", "fit the Learned_Thresholds", "write the metrics and the manifest",
    "write the Model_Bundle",
]  # fmt: skip


def test_the_stages_are_taken_in_order(tmp_path: Path, monkeypatch) -> None:
    taken = []
    for name in STAGES:
        monkeypatch.setitem(STAGES, name, lambda state, name=name: taken.append((name, state)))
    assert Trainer().run(TrainingConfig(NEEDED), tmp_path / "out") == ""
    assert [name for name, _ in taken] == ORDER and len({id(state) for _, state in taken}) == 1
    with pytest.raises(ValueError, match="registered twice"):
        trainer.stage(CALIBRATE)(lambda _: None)


@pytest.mark.parametrize("failing", ORDER)
def test_a_stage_that_fails_is_named_and_leaves_no_bundle(tmp_path: Path, monkeypatch, failing: str) -> None:
    taken = []

    def fail(_: Any) -> None:
        raise RuntimeError("out of memory")

    for name in STAGES:
        monkeypatch.setitem(STAGES, name, fail if name == failing else lambda _, name=name: taken.append(name))
    with pytest.raises(TrainingError, match="out of memory") as caught:
        Trainer().run(TrainingConfig(NEEDED), tmp_path / "out")
    assert caught.value.stage == failing and failing in str(caught.value) and isinstance(caught.value.__cause__, RuntimeError)
    assert taken == ORDER[: ORDER.index(failing)] and not (tmp_path / "out").exists()


def test_a_held_out_schema_stops_the_run_before_any_other_stage(tmp_path: Path, monkeypatch) -> None:
    inputs(tmp_path)
    for name in ORDER[1:]:
        monkeypatch.setitem(STAGES, name, lambda _: pytest.fail("a later stage was taken"))
    with pytest.raises(TrainingError) as caught:
        Trainer().run(TrainingConfig({**NEEDED, "inputs.schemas": ["a", "h", "x"]}, tmp_path), tmp_path / "out")
    assert (caught.value.stage, caught.value.schema_ids) == (ORDER[0], ("h", "x")) and not (tmp_path / "out").exists()


def test_files_that_cannot_be_read_fail_the_first_stage(tmp_path: Path) -> None:
    with pytest.raises(TrainingError, match=r"split\.json") as caught:
        Trainer().run(TrainingConfig(NEEDED, tmp_path), tmp_path / "out")
    assert caught.value.stage == ORDER[0]


def test_a_failure_while_the_bundle_is_written_leaves_nothing(here: Path, monkeypatch) -> None:
    monkeypatch.setattr(Path, "rename", lambda *_: (_ for _ in ()).throw(OSError("no space left")))
    with pytest.raises(TrainingError, match="no space left") as caught:
        Trainer().run(small(), here / "out")
    assert caught.value.stage == ORDER[-1] and list((here / "out").iterdir()) == []


def small(**settings: Any) -> TrainingConfig:
    """A run on the five small schemas, with no artifact that takes long."""
    off = {f"techniques.{model_technique(kind)}": False for kind in JUDGMENT_CLASSES}
    off |= {f"techniques.{name}": False for name in ("variants.minhash_lsh", "variants.dbscan", "variants.hdbscan", "rules.cooccurrence", "rules.decision_trees", "rules.exclusion", "robust.isolation_forest", "robust.lof")}
    given = {name.replace("__", "."): value for name, value in settings.items()}
    return TrainingConfig({**NEEDED, "run.workers": 1, "generator.size": {"distribution": "constant", "value": 2}, **off, **given}, Path.cwd())


@pytest.fixture
def here(tmp_path: Path, monkeypatch) -> Path:
    inputs(tmp_path)
    monkeypatch.chdir(tmp_path)
    return tmp_path


def manifest_of(directory: Path) -> TrainingManifest:
    return TrainingManifest.from_json(json.loads((directory / "manifest.json").read_bytes()))


def test_what_is_disabled_is_omitted_and_the_run_goes_on(here: Path) -> None:
    others = ("corpus.name_suggest", "corpus.cf_suggest", "corpus.nearest_schema", "rules.keys", "rules.fd_ind", "values.semantic_type")
    identifier = Trainer().run(small(**{f"techniques.{name}": False for name in others}), here / "out")
    read = ModelBundle.open(here / "out" / identifier, feature_spec())
    assert read.artifact_names() == [] and read.threshold_names() == []
    omitted = {one["artifact"]: one for one in manifest_of(read.directory).omitted_artifacts}
    models = {f"dm.{kind}.{trained}" for kind in JUDGMENT_CLASSES for trained in ("synthetic", "weak")}
    assert omitted.keys() == {"corpus.index", "semantic_type", "semantic_mapping", *models, *(f"label_model.{kind}" for kind in JUDGMENT_CLASSES), *THRESHOLDS}
    assert {(one["reason"], one["class_counts"]) for one in omitted.values()} == {(TECHNIQUE_OFF, None)}


def test_the_manifest_lists_what_was_used(here: Path) -> None:
    (here / "b.json").write_text('{"type": "string", "pattern": "[z-a]+"}')
    cfg = small(resources__train__max_schemas=5, run__seed=4)
    held = manifest_of(here / "out" / Trainer().run(cfg, here / "out"))
    assert held.schemas == {TRAIN: ["a", "c"], VAL: ["d", "e"]} and held.schema_split == {"id": "v1", "seed": 7} and held.seed == 4
    assert [one["id"] for one in held.excluded_schemas] == ["b"] and "cannot compile" in held.excluded_schemas[0]["reason"]
    assert [(one["schema_id"], one["k"], one["split"]) for one in held.collections] == [(name, k, TRAIN if name < "d" else VAL) for name in "acde" for k in range(3)]
    assert all(one["sampled_params"]["size"] == 2 for one in held.collections)
    assert held.example_exclusions.keys() == set(JUDGMENT_CLASSES) and held.training_config == cfg.to_json()


def test_a_run_over_the_cap_uses_and_lists_the_schemas_chosen(here: Path) -> None:
    cfg = small(resources__train__max_schemas=3)
    held = manifest_of(here / "out" / Trainer().run(cfg, here / "out"))
    assert held.schemas == cap_schemas({TRAIN: ["a", "b", "c"], VAL: ["d", "e"]}, 3, 0) and held.excluded_schemas == []
    assert {one["schema_id"] for one in held.collections} == {*held.schemas[TRAIN], *held.schemas[VAL]} and sum(map(len, held.schemas.values())) == 3


def test_a_model_without_examples_is_omitted_with_the_counts(here: Path) -> None:
    kind = "tuple_or_list"
    held = manifest_of(here / "out" / Trainer().run(small(**{f"techniques__{model_technique(kind)}".replace(".", "__"): True}), here / "out"))
    (found,) = [one for one in held.omitted_artifacts if one["artifact"] == f"dm.{kind}.synthetic"]
    assert found["reason"] != TECHNIQUE_OFF and found["class_counts"] == dict.fromkeys(JUDGMENT_CLASSES[kind], 0)


def test_the_configuration_reaches_the_runs_and_the_fits(here: Path, monkeypatch) -> None:
    seen: dict[str, Any] = {}
    real = trainer.build_examples
    monkeypatch.setattr(trainer, "build_examples", lambda data, workers, config: seen.update(oracle=config) or real(data, workers, config))
    monkeypatch.setattr(fitting, "fit_thresholds", lambda val, config, data, names, built=None: seen.update(val=val, config=config, data=data, names=names) or {"x": Omission("x", "r")})
    cfg = TrainingConfig({**NEEDED, "run.workers": 1, "run.seed": 9, "techniques.variants.dbscan": False, "resources.minhash.perm": 64,
                          **{f"techniques.{model_technique(kind)}": kind == "tuple_or_list" for kind in JUDGMENT_CLASSES}}, here)  # fmt: skip
    held = manifest_of(here / "out" / Trainer().run(cfg, here / "out"))
    for config in (seen["oracle"], seen["config"]):
        assert (config.seed, config.workers, config.model_bundle, config.resources["minhash.perm"]) == (9, 1, trainer.EMPTY_BUNDLE, 64)
        assert not any(config.techniques[model_technique(kind)] for kind in JUDGMENT_CLASSES)
    assert seen["oracle"].techniques["variants.dbscan"] and not seen["config"].techniques["variants.dbscan"]
    assert {collection.split for collection in seen["val"]} == {VAL} and {collection.schema_id for collection in seen["val"]} == {"d", "e"}
    assert seen["names"] == [name for name in THRESHOLDS if not name.startswith("lf.")]
    split = SchemaSplit.load(here / "split.json")
    assert seen["data"] == trainer.training_data_id(split, "abcde", cfg.generator, 9, cfg.resources)
    assert "x" in {one["artifact"] for one in held.omitted_artifacts}


def test_the_generator_gets_the_configuration(tmp_path: Path, monkeypatch) -> None:
    manifest, split = inputs(tmp_path)
    cfg = TrainingConfig({**NEEDED, "run.seed": 9, "run.workers": 3, "resources.synth.collections_per_schema": 1}, tmp_path)
    seen: list[Any] = []
    monkeypatch.setattr(trainer, "generate_training_data", lambda *given: seen.extend(given))
    STAGES["generate collections"](trainer.TrainingState(cfg, tmp_path, split=split, manifest=manifest, schemas={TRAIN: ["b", "a"], VAL: ["d"]}))
    assert seen == [split, manifest, ["a", "b", "d"], cfg.generator, 9, 3, cfg.resources]


def test_a_model_is_stored_calibrated_and_measured_before_and_after(tmp_path: Path, monkeypatch) -> None:
    """Three kinds: one is trained and calibrated, one is not trained, one cannot be calibrated."""
    _, split = inputs(tmp_path)
    good, untrained, uncalibrated = list(JUDGMENT_CLASSES)[:3]
    held = {kind: examples([TRAIN, TRAIN, VAL, VAL], ["a", "b", "d", "e"], kind) for kind in (good, untrained, uncalibrated)}
    cfg = TrainingConfig({**NEEDED, "run.seed": 9, "resources.ece.bins": 4}, tmp_path)
    state = trainer.TrainingState(cfg, tmp_path, split=split, examples=trainer.ExampleSet(held, {}))

    def train(kind: str, given: KindExamples, seed: int) -> Any:
        assert given is held[kind] and seed == 9
        return Omission(f"dm.{kind}.synthetic", "not trained") if kind == untrained else f"{kind} as trained"

    def calibrated(model: str, val: KindExamples) -> Any:
        assert val.splits == (VAL, VAL)
        return Omission(f"dm.{uncalibrated}.synthetic", "not calibrated") if model.startswith(uncalibrated) else "calibrated"

    def measured(before: str, after: str, val: KindExamples, bins: int) -> ModelMetrics:
        assert (before, after, val.splits, bins) == (f"{good} as trained", "calibrated", (VAL, VAL), 4)
        return ModelMetrics(2, 0.5, 0.25, 0.2, 0.1)

    for name, stub in (("train_decision_model", train), ("calibrate", calibrated), ("validation_metrics", measured)):
        monkeypatch.setattr(decision_models, name, stub)
    STAGES["train the Decision_Models"](state)
    STAGES[CALIBRATE](state)
    assert state.artifacts == {f"dm.{good}.synthetic": "calibrated"}
    assert state.metrics == {f"dm.{good}.synthetic": {"n_val": 2, "acc": 0.5, "macro_f1": 0.25, "ece_before": 0.2, "ece_after": 0.1}}
    assert [(one.artifact, one.reason) for one in state.omissions] == [(f"dm.{untrained}.synthetic", "not trained"), (f"dm.{uncalibrated}.synthetic", "not calibrated")]


# --- what a run costs ---------------------------------------------------------------------------


def test_the_observer_is_told_of_every_stage_and_the_manifest_is_not(here: Path) -> None:
    told: list[tuple[str, float]] = []
    identifier = Trainer().run(small(), here / "out", lambda name, seconds, _: told.append((name, seconds)))
    assert [name for name, _ in told] == ORDER and all(seconds >= 0 for _, seconds in told) and sum(seconds for _, seconds in told) > 0
    held = (here / "out" / identifier / "manifest.json").read_text()
    assert "seconds" not in held and "values generated" not in held


def test_the_observer_is_not_told_of_a_stage_that_fails(tmp_path: Path) -> None:
    told: list[str] = []
    with pytest.raises(TrainingError):
        Trainer().run(TrainingConfig(NEEDED, tmp_path), tmp_path / "out", lambda name, *_: told.append(name))
    assert told == []


def test_the_counts_of_a_run(here: Path) -> None:
    (here / "b.json").write_text('{"type": "string", "pattern": "[z-a]+"}')
    (here / "a.json").write_text('{"type": "array", "items": {"type": "null"}, "minItems": 2, "maxItems": 2}')
    states: list[Any] = []
    cfg = small(inputs__schemas=["a", "b", "d"], resources__synth__collections_per_schema=2)
    Trainer().run(cfg, here / "out", lambda *told: states.append(told[2]))
    counts = run_counts(states[-1])
    assert (counts["schemas used"], counts["collections"], counts["documents"]) == (2, 4, 8)
    assert counts["values generated"] == 4 * 3 + states[-1].data.written["d"] and states[-1].data.written["d"] >= 4 * 2
    assert {name: count for name, count in counts.items() if name.startswith("examples of ")} == {
        f"examples of {kind}": len(states[-1].examples.kinds[kind]) for kind in JUDGMENT_CLASSES
    }


def test_a_run_stays_within_small_caps(monkeypatch) -> None:
    """The fixture corpus under caps below what it takes without them."""
    caps = {"train.max_schemas": 20, "synth.collections_per_schema": 2, "synth.max_schema_nodes": 250, "synth.max_nodes": 30, "synth.doc_attempts": 4}
    settings = {
        "inputs.corpus_manifest": "manifest.json", "inputs.schema_split": "split.json", "run.workers": 1,
        "generator.size": {"distribution": "uniform", "low": 1, "high": 6}, "resources.train.grid_steps": 3, **{f"resources.{name}": cap for name, cap in caps.items()},
    }  # fmt: skip
    tried: list[int] = []
    real = fitting.candidate_values
    monkeypatch.setattr(fitting, "candidate_values", lambda *given: tried.append(len(real(*given))) or real(*given))
    cfg = TrainingConfig(settings, REPO_ROOT / "tests" / "fixtures" / "corpus")
    state = trainer.TrainingState(cfg, Path("unused"))
    for name in ORDER[:-1]:
        STAGES[name](state)
    counts = run_counts(state)
    assert len(state.chosen) == 20 and counts["schemas used"] <= 20 and counts["collections"] == 2 * counts["schemas used"]
    assert state.data is not None and state.data.written.keys() == set(state.chosen)
    assert all(written <= 250 for written in state.data.written.values()) and 250 in state.data.written.values()  # one schema meets its cap
    assert counts["values generated"] == sum(state.data.written.values()) <= 20 * 250
    assert all(len(collection.documents) <= 6 for collection in state.data.collections)
    # Three steps give four quantiles, and the two ends of the range; `lof.n_neighbors` has a grid of its own, of five sizes.
    assert tried and max(tried) <= len(LOF_NEIGHBORS_GRID) + 2 and sorted(set(tried))[-2] <= 3 + 3


# --- the splits at the boundaries --------------------------------------------------------------


def examples(tags: list[str], ids: list[str], kind: str = "record_or_map") -> KindExamples:
    labels = [JUDGMENT_CLASSES[kind][at % 2] for at in range(len(ids))]
    return KindExamples(kind, np.zeros((len(ids), feature_spec()["entries"][kind]["dimension"])), tuple(labels), tuple(tags), tuple(ids), (0,) * len(ids))


def test_examples_are_handed_on_only_of_the_split_they_are_for(tmp_path: Path) -> None:
    _, split = inputs(tmp_path)
    good = examples([VAL, VAL], ["d", "e"])
    assert handed_to_a_fit(good, VAL, split) is good
    for tags, ids in (([VAL, TRAIN], ["d", "a"]), ([VAL, VAL], ["d", "a"]), ([VAL, VAL], ["d", "h"]), ([TRAIN, VAL], ["d", "e"])):
        with pytest.raises(ValueError, match="handed to a fit"):
            handed_to_a_fit(examples(tags, ids), VAL, split)


@pytest.mark.parametrize(("stage", "wanted"), [("train the Decision_Models", TRAIN), (CALIBRATE, VAL)])
def test_a_matrix_of_the_other_split_stops_the_stage(tmp_path: Path, monkeypatch, stage: str, wanted: str) -> None:
    """The selection of the rows is broken, so the stage is handed every row: the check at its boundary sees it."""
    _, split = inputs(tmp_path)
    held = examples([TRAIN, TRAIN, VAL, VAL], ["a", "b", "d", "e"])
    monkeypatch.setattr(KindExamples, "part", lambda self, _: self)
    state = trainer.TrainingState(TrainingConfig(NEEDED, tmp_path), tmp_path / "out", split=split)
    state.examples = trainer.ExampleSet({held.kind: held}, {})
    state.models = {held.kind: None}  # type: ignore[dict-item]
    with pytest.raises(ValueError, match=f"handed to a fit on the split '{wanted}'"):
        STAGES[stage](state)


def test_a_technique_without_a_stage_is_an_error(tmp_path: Path) -> None:
    state = trainer.TrainingState(TrainingConfig(NEEDED), tmp_path)
    with pytest.raises(NotImplementedError, match=r"variants\.dbscan"):
        state.without(("robust.change_point", "variants.dbscan"), ("x",))
    assert state.omissions == []
