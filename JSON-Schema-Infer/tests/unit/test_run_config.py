"""The Run_Configuration: its model, its TOML form, resolution and validation (tasks 12.4 and 12.5)."""

from __future__ import annotations

import dataclasses
import os
import pickle
import tomllib
from pathlib import Path
from typing import Any

import pytest

from jsinfer.config import registry, resources, run_config
from jsinfer.config.run_config import (
    CROSS_CHECKS,
    ConfigError,
    CorpusOptions,
    InputOptions,
    OutputOptions,
    Problem,
    RunConfiguration,
    load_config_file,
    setting_names,
)

IDS = registry.technique_ids()


def problems(flags: dict | None = None, file: dict | None = None) -> list[str]:
    with pytest.raises(ConfigError) as raised:
        RunConfiguration.resolve(flags or {}, file)
    assert str(raised.value) == "\n".join(str(problem) for problem in raised.value.problems)
    return [str(problem) for problem in raised.value.problems]


@pytest.fixture
def implemented(monkeypatch):
    """A registry in which every Technique is implemented and on by default, as it will be when the tool is complete."""
    specs = {id: dataclasses.replace(spec, implemented=True, default_enabled=True) for id, spec in registry.TECHNIQUES.items()}
    monkeypatch.setattr(registry, "TECHNIQUES", specs)
    return specs


# --- the model -------------------------------------------------------------------------------


def test_every_setting_has_a_default() -> None:
    config = RunConfiguration()
    assert config.seed == 0 and config.model_bundle == "bundles/default" and config.workers == (os.cpu_count() or 1)
    assert config.input == InputOptions(False, "") and config.output == OutputOptions(False, False) and config.corpus == CorpusOptions(())
    assert config.techniques == {spec.id: spec.default_enabled for spec in registry.TECHNIQUES.values()}
    assert list(config.techniques) == sorted(IDS) and len(config.techniques) == len(IDS)
    assert config.resources == {name: value for name, value in resources.defaults().items() if name != "workers"}
    assert RunConfiguration.resolve() == config == RunConfiguration.resolve({}, {})
    assert set(config.provenance_of.values()) == {"default"} and sorted(config.provenance_of) == setting_names()
    assert sorted(config.settings()) == setting_names()


def test_a_configuration_is_frozen_and_can_be_sent_to_a_worker() -> None:
    config = RunConfiguration.resolve({"seed": 3})
    with pytest.raises(dataclasses.FrozenInstanceError):
        config.seed = 4  # type: ignore[misc]
    assert pickle.loads(pickle.dumps(config)) == config


def test_equality_compares_every_setting_and_not_where_it_came_from() -> None:
    base = RunConfiguration()
    assert RunConfiguration.resolve({"seed": 0}) == base and RunConfiguration.resolve({}, {"run": {"seed": 0}}) == base
    assert RunConfiguration.resolve({"seed": 0}).provenance_of != base.provenance_of
    for flags in ({"seed": 1}, {"model_bundle": "other"}, {"workers": base.workers + 1}, {"input.unwrap_arrays": True},
                  {"input.ordering_key": "$.ts"}, {"output.inline_provenance": True}, {"corpus.exclude_ids": ["a"]}, {"sample.fd": 5}):  # fmt: skip
        assert RunConfiguration.resolve(flags) != base, flags


def test_building_one_directly_validates_it() -> None:
    held = RunConfiguration(seed=5, techniques={IDS[0]: False}).techniques
    assert held[IDS[0]] is False and held[IDS[1]] is registry.TECHNIQUES[IDS[1]].default_enabled
    for bad in ({"seed": -1}, {"seed": True}, {"workers": 0}, {"model_bundle": ""}, {"techniques": {"nope.x": True}},
                {"techniques": {IDS[0]: 1}}, {"resources": {"sample.fd": 0}}, {"resources": {"nope": 1}},
                {"input": InputOptions(ordering_key="not a path")}, {"output": OutputOptions(certify=1)},  # type: ignore[arg-type]
               
                {"provenance_of": {"seed": "guess"}}, {"corpus": CorpusOptions(exclude_ids=(1,))}):  # fmt: skip
        with pytest.raises(ConfigError):
            RunConfiguration(**bad)  # type: ignore[arg-type]


def test_bands_that_do_not_divide_the_permutations_are_refused() -> None:
    assert RunConfiguration.resolve({"minhash.perm": 96, "lsh.bands": 32}).resources["lsh.bands"] == 32
    assert RunConfiguration.resolve({"minhash.perm": 7, "lsh.bands": 1}).resources["minhash.perm"] == 7
    with pytest.raises(ConfigError) as refused:
        RunConfiguration.resolve({"lsh.bands": 5}, {"resources": {"minhash.perm": 128}})
    assert [str(problem) for problem in refused.value.problems] == ["lsh.bands (flag), minhash.perm (configuration file): 5 bands do not divide 128 permutations"]
    with pytest.raises(ConfigError, match="32 bands do not divide 100 permutations"):
        RunConfiguration.resolve({"minhash.perm": 100})
    # A value that is no count is reported on its own, once.
    with pytest.raises(ConfigError) as refused:
        RunConfiguration.resolve({"lsh.bands": 0})
    assert len(refused.value.problems) == 1


# --- TOML ------------------------------------------------------------------------------------


def test_the_toml_form_has_every_setting_in_its_section_in_code_point_order() -> None:
    config = RunConfiguration.resolve({"seed": 9, "corpus.exclude_ids": ["b", "a"], "input.ordering_key": '$["a b"].c', "sample.fd": 12})
    document = tomllib.loads(config.to_toml())
    assert list(document) == ["run", "input", "output", "corpus", "techniques", "resources"]
    assert document["run"] == {"model_bundle": "bundles/default", "seed": 9, "workers": config.workers}
    assert document["input"] == {"ordering_key": '$["a b"].c', "unwrap_arrays": False}
    assert document["output"] == {"certify": False, "inline_provenance": False}
    assert document["corpus"] == {"exclude_ids": ["b", "a"]}
    assert document["techniques"] == dict(config.techniques) and document["resources"] == dict(config.resources)
    for table in document.values():
        assert list(table) == sorted(table)
    assert "workers" not in document["resources"] and document["resources"]["sample.fd"] == 12


def test_writing_and_reading_gives_an_equal_configuration() -> None:
    for flags in ({}, {"seed": 2**40, "model_bundle": 'b "quoted" \\ é😀', "workers": 3, "input.unwrap_arrays": True,
                       "input.ordering_key": "$.a[*]", "output.inline_provenance": True, "corpus.exclude_ids": ["x", "y/z"],
                       "ingest.chunk_size": 1, "sample.dbscan": 10**9}):  # fmt: skip
        config = RunConfiguration.resolve(flags)
        again = RunConfiguration.from_toml(config.to_toml())
        assert again == config and again.to_toml() == config.to_toml()
        assert set(again.provenance_of.values()) == {"file"}


def test_from_toml_reports_bad_text_and_bad_settings() -> None:
    with pytest.raises(ConfigError, match="not valid TOML"):
        RunConfiguration.from_toml("[run\nseed = 1")
    with pytest.raises(ConfigError, match="seed"):
        RunConfiguration.from_toml("[run]\nseed = -4\n")
    assert RunConfiguration.from_toml("") == RunConfiguration()
    assert RunConfiguration.from_toml("[run]\nseed = 4\n").seed == 4


# --- resolution ------------------------------------------------------------------------------


def test_a_flag_wins_over_the_file_and_the_file_over_the_default() -> None:
    file = {"run": {"seed": 3, "workers": 2}, "input": {"unwrap_arrays": True}, "resources": {"sample.fd": 7, "sample.lof": 9}}
    config = RunConfiguration.resolve({"seed": 5, "sample.fd": 10, "output.inline_provenance": True}, file)
    assert (config.seed, config.workers, config.input.unwrap_arrays, config.output.inline_provenance) == (5, 2, True, True)
    assert config.resources["sample.fd"] == 10 and config.resources["sample.lof"] == 9 and config.resources["sample.trees"] == 50000
    origins = config.provenance_of
    assert origins["seed"] == "flag" and origins["sample.fd"] == "flag" and origins["output.inline_provenance"] == "flag"
    assert origins["workers"] == "file" and origins["input.unwrap_arrays"] == "file" and origins["sample.lof"] == "file"
    assert origins["model_bundle"] == "default" and origins["sample.trees"] == "default" and origins[f"techniques.{IDS[0]}"] == "default"


def test_setting_one_technique_changes_no_other(implemented) -> None:
    base = RunConfiguration.resolve()
    assert all(base.techniques.values())
    for technique in sorted(implemented):
        if any(technique in spec.prerequisites for spec in implemented.values()):
            continue  # disabling a prerequisite alone is refused; see below
        config = RunConfiguration.resolve({f"techniques.{technique}": False})
        assert config.techniques == {**base.techniques, technique: False}
        from_file = RunConfiguration.resolve({}, {"techniques": {technique: False}})
        assert from_file == config and from_file.provenance_of[f"techniques.{technique}"] == "file"


def test_with_flags_replaces_settings_and_validates() -> None:
    config = RunConfiguration.resolve({}, {"run": {"seed": 3}})
    changed = config.with_flags({"workers": 2, "sample.fd": 4})
    assert (changed.seed, changed.workers, changed.resources["sample.fd"]) == (3, 2, 4)
    assert changed.provenance_of["seed"] == "file" and changed.provenance_of["workers"] == "flag"
    with pytest.raises(ConfigError):
        config.with_flags({"workers": 0})


# --- validation ------------------------------------------------------------------------------


def test_workers_and_sample_sizes_below_one_are_rejected_with_their_ranges() -> None:
    assert problems({"workers": 0, "sample.dbscan": 1.5}) == [
        "sample.dbscan (flag): is 1.5, not an integer >= 1",
        "workers (flag): is 0, outside the accepted range: an integer >= 1",
    ]
    assert problems({}, {"run": {"workers": -2}, "resources": {"sample.fd": 0, "ingest.chunk_size": "big"}}) == [
        "ingest.chunk_size (configuration file): is 'big', not an integer >= 1",
        "sample.fd (configuration file): is 0, outside the accepted range: an integer >= 1",
        "workers (configuration file): is -2, outside the accepted range: an integer >= 1",
    ]
    for name in registry.sample_params():
        for bad in (0, -5, 2.0, True, None, "9"):
            assert any(text.startswith(f"{name} (flag)") and "an integer >= 1" in text for text in problems({name: bad}))


def test_wrong_types_name_the_setting_its_source_and_what_is_accepted() -> None:
    assert problems({"seed": "seven"}) == ["seed (flag): is 'seven', not an integer >= 0"]
    assert problems({"seed": 1.0}) == ["seed (flag): is 1.0, not an integer >= 0"]
    assert problems({"input.unwrap_arrays": "yes"}) == ["input.unwrap_arrays (flag): is 'yes', not true or false"]
    assert problems({"model_bundle": 3}) == ["model_bundle (flag): is 3, not a non-empty string"]
    assert problems({}, {"corpus": {"exclude_ids": "a"}}) == ["corpus.exclude_ids (configuration file): is 'a', not a list of strings"]
    assert problems({"input.ordering_key": "users.name"}) == ['input.ordering_key (flag): is \'users.name\', not a Path such as "$.created", or ""']
    assert problems({f"techniques.{IDS[0]}": "on"}) == [f"techniques.{IDS[0]} (flag): is 'on', not true or false"]


def test_unknown_settings_are_named_with_their_source() -> None:
    assert problems({"sped": 1, "sample.nope": 3}) == ["sample.nope (flag): unknown setting", "sped (flag): unknown setting"]
    assert problems({}, {"run": {"speed": 1}, "input": {"depth": 3}, "resources": {"nope": 1, "workers": 2}, "extra": {"a": 1}, "output": 5}) == [
        "extra (configuration file): unknown section; the sections are run, input, output, corpus, techniques, resources",
        "output (configuration file): is not a table",
        "input.depth (configuration file): unknown setting",
        "resources.nope (configuration file): unknown setting",
        "resources.workers (configuration file): unknown setting",
        "run.speed (configuration file): unknown setting",
    ]


def test_unregistered_technique_ids_share_one_problem_that_lists_the_registered_ids() -> None:
    found = problems({"techniques.nope.x": True, "techniques.values.typo": False}, {"techniques": {"other.y": True}})
    assert len(found) == 1
    assert found[0].startswith("techniques.nope.x (flag), techniques.other.y (configuration file), techniques.values.typo (flag): ")
    assert "not registered Technique ids: nope.x, other.y, values.typo." in found[0]
    assert found[0].endswith("The registered ids are: " + ", ".join(sorted(IDS)))


def test_enabling_an_unimplemented_technique_is_a_problem_that_names_it() -> None:
    unimplemented = next(spec.id for spec in registry.TECHNIQUES.values() if not spec.implemented and not spec.prerequisites)
    assert problems({f"techniques.{unimplemented}": True}) == [
        f"techniques.{unimplemented} (flag): Technique {unimplemented} is registered but not implemented; it cannot be enabled"
    ]
    assert RunConfiguration.resolve({f"techniques.{unimplemented}": False}).techniques[unimplemented] is False


def test_every_enabled_technique_with_a_disabled_prerequisite_is_reported(implemented) -> None:
    dependent, needed = next((spec.id, spec.prerequisites[0]) for spec in implemented.values() if spec.prerequisites)
    assert problems({f"techniques.{needed}": False}) == [
        f"techniques.{dependent} (default), techniques.{needed} (flag): Technique {dependent} is enabled and its prerequisite {needed} is disabled"
    ]
    assert problems({}, {"techniques": {needed: False, dependent: True}}) == [
        f"techniques.{dependent} (configuration file), techniques.{needed} (configuration file): "
        f"Technique {dependent} is enabled and its prerequisite {needed} is disabled"
    ]
    # Disabling both, or the dependent alone, is a valid configuration.
    both = RunConfiguration.resolve({f"techniques.{needed}": False, f"techniques.{dependent}": False})
    assert both.techniques[needed] is False and both.techniques[dependent] is False
    assert RunConfiguration.resolve({f"techniques.{dependent}": False}).techniques[needed] is True


def test_certify_is_a_setting_that_is_false_unless_given() -> None:
    assert RunConfiguration.resolve({}, {"output": {"certify": True}}).output.certify is True
    assert problems({"output.certify": 1}) == ["output.certify (flag): is 1, not true or false"]
    config = RunConfiguration.resolve({})
    assert config.output.certify is False and "certify = false" in config.to_toml()
    config = RunConfiguration.resolve({"output.certify": True})
    assert config.output.certify is True and "certify = true" in config.to_toml()


def test_several_problems_are_reported_in_one_error() -> None:
    found = problems(
        {"workers": 0, "bogus": 1, "output.certify": "yes", "techniques.nope.x": True, "seed": -1},
        {"run": {"model_bundle": ""}, "resources": {"sample.fd": 2.5}},
    )
    assert len(found) == 7
    assert [text.split(":")[0] for text in found] == [
        "bogus (flag)", "model_bundle (configuration file)", "output.certify (flag)", "sample.fd (configuration file)",
        "seed (flag)", "workers (flag)", "techniques.nope.x (flag)",
    ]  # fmt: skip


def test_a_cross_setting_check_is_reported_together_with_a_per_setting_problem(monkeypatch) -> None:
    def chunk_not_above_sample(settings: dict[str, Any], sources: dict[str, str]) -> list[Problem]:
        chunk, sample = settings.get("ingest.chunk_size"), settings.get("sample.fd")
        if isinstance(chunk, int) and isinstance(sample, int) and chunk > sample:
            names = ("ingest.chunk_size", "sample.fd")
            return [Problem(names, tuple(sources[name] for name in names), "the chunk size is above the sample size")]
        return []

    monkeypatch.setattr(run_config, "CROSS_CHECKS", [*CROSS_CHECKS, chunk_not_above_sample])
    assert problems({"ingest.chunk_size": 50, "workers": 0}, {"resources": {"sample.fd": 10}}) == [
        "workers (flag): is 0, outside the accepted range: an integer >= 1",
        "ingest.chunk_size (flag), sample.fd (configuration file): the chunk size is above the sample size",
    ]
    assert RunConfiguration.resolve({"ingest.chunk_size": 5}, {"resources": {"sample.fd": 10}}).resources["sample.fd"] == 10
    assert CROSS_CHECKS[0] is run_config.check_prerequisites


# --- configuration files ---------------------------------------------------------------------


def test_a_configuration_file_is_loaded(tmp_path: Path) -> None:
    path = tmp_path / "config.toml"
    path.write_text(RunConfiguration.resolve({"seed": 11}).to_toml(), encoding="utf-8")
    file = load_config_file(path)
    assert RunConfiguration.resolve({}, file).seed == 11 and RunConfiguration.resolve({"seed": 12}, file).seed == 12


def test_an_unreadable_or_unparseable_file_raises_config_error_naming_it(tmp_path: Path) -> None:
    bad = tmp_path / "bad.toml"
    bad.write_text("[run\nseed = ", encoding="utf-8")
    with pytest.raises(ConfigError, match="bad.toml: not valid TOML"):
        load_config_file(bad)
    binary = tmp_path / "binary.toml"
    binary.write_bytes(b"\xff\xfe\x00")
    with pytest.raises(ConfigError, match="binary.toml: not valid TOML"):
        load_config_file(binary)
    with pytest.raises(ConfigError, match="absent.toml: cannot be read"):
        load_config_file(tmp_path / "absent.toml")
    with pytest.raises(ConfigError, match="cannot be read"):
        load_config_file(tmp_path)


# --- every Technique off (task 29.4) ----------------------------------------------------------


def test_all_off_disables_every_registered_technique_and_keeps_the_other_settings(implemented) -> None:
    config = RunConfiguration.all_off()
    assert sorted(config.techniques) == sorted(IDS) and not any(config.techniques.values())
    assert config == RunConfiguration.resolve({f"techniques.{id}": False for id in IDS})
    given = RunConfiguration.all_off({"seed": 7, "ingest.chunk_size": 3, "techniques.decide.mdl": False})
    assert (given.seed, given.resources["ingest.chunk_size"], given.provenance_of["seed"]) == (7, 3, "flag") and given.techniques == config.techniques
    for flags, named in (({"techniques.decide.mdl": True}, "techniques.decide.mdl"), ({"no.such": 1}, "no.such"), ({"seed": -1}, "seed")):
        with pytest.raises(ConfigError, match=named):
            RunConfiguration.all_off(flags)
