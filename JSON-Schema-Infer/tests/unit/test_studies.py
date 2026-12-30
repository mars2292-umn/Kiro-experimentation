"""The ablation study (task 40.4)."""

from __future__ import annotations

import tomllib
from pathlib import Path

import pytest

from jsinfer.bench.baselines.base import AVAILABLE, Availability, BaselineAdapter, BaselineInfo, Measurement, RunOutcome, Schema, Translation
from jsinfer.bench.baselines.inferrer import InferrerAdapter
from jsinfer.bench.harness import Harness, ablated_inferrer
from jsinfer.bench.studies import Ablation, ablation_configs, ablation_sets, disabled_set
from jsinfer.config import registry
from jsinfer.config.registry import build_registry, technique
from jsinfer.config.run_config import ConfigError, RunConfiguration
from tests.integration.test_benchmarks import PERSON, configuration, lines, people

ENABLED = tuple(spec.id for spec in registry.TECHNIQUES.values() if spec.default_enabled)


def test_one_ablated_configuration_for_each_enabled_technique() -> None:
    default = RunConfiguration.resolve({"seed": 9, "workers": 2})
    found = ablation_configs(default)
    assert [one.technique for one in found] == list(ENABLED) and len(ENABLED) > 1
    for one in found:
        assert one.technique in one.disabled and one.identifier == f"without {one.technique}"
        assert one.config.techniques == {**default.techniques, **dict.fromkeys(one.disabled, False)}
        assert {name: value for name, value in one.config.settings().items() if not name.startswith("techniques.")} == {
            name: value for name, value in default.settings().items() if not name.startswith("techniques.")
        }
    # A Technique the default disables has no configuration, and one that is already off is not listed as disabled.
    off = default.with_flags({f"techniques.{ENABLED[0]}": False})
    assert [one.technique for one in ablation_configs(off)] == list(ENABLED[1:])
    assert all(ENABLED[0] not in one.disabled for one in ablation_configs(off))
    assert ablation_configs(RunConfiguration.all_off()) == ()


CHAIN = build_registry(
    [
        technique("values.a", "must", implemented=True),
        technique("values.b", "must", implemented=True, prerequisites=("values.a",)),
        technique("values.c", "must", implemented=True, prerequisites=("values.b",)),
        technique("values.d", "must", implemented=True),
        technique("values.e", "must", prerequisites=("values.a",)),
        technique("values.f", "must", implemented=True, prerequisites=("values.d", "values.c")),
    ]
)


def test_a_technique_that_loses_a_prerequisite_is_disabled_too_and_so_on() -> None:
    states = {id: spec.default_enabled for id, spec in CHAIN.items()}
    assert ablation_sets(states, CHAIN) == {
        "values.a": ("values.a", "values.b", "values.c", "values.f"),
        "values.b": ("values.b", "values.c", "values.f"),
        "values.c": ("values.c", "values.f"),
        "values.d": ("values.d", "values.f"),
        "values.f": ("values.f",),
    }
    # A dependent that is off loses nothing, and does not pass the loss on.
    assert disabled_set("values.a", {**states, "values.b": False}, CHAIN) == ("values.a",)
    assert ablation_sets({**states, "values.c": False}, CHAIN)["values.a"] == ("values.a", "values.b")
    assert ablation_sets({}, CHAIN) == {}


def test_the_ablated_configurations_of_a_chain_are_valid(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(registry, "TECHNIQUES", CHAIN)
    default = RunConfiguration.resolve()
    with pytest.raises(ConfigError, match="prerequisite values.a is disabled"):
        default.with_flags({"techniques.values.a": False})  # disabling the one Technique alone is no configuration
    found = ablation_configs(default, CHAIN)
    assert [(one.technique, one.disabled) for one in found][:2] == [("values.a", ("values.a", "values.b", "values.c", "values.f")), ("values.b", ("values.b", "values.c", "values.f"))]
    assert found[0].config.techniques == {"values.a": False, "values.b": False, "values.c": False, "values.d": True, "values.e": False, "values.f": False}


def test_every_ablated_configuration_is_accepted_by_resolve() -> None:
    for one in ablation_configs(RunConfiguration.resolve({"seed": 4})):
        again = RunConfiguration.resolve(file=tomllib.loads(one.config.to_toml()))
        assert again == one.config and again.techniques[one.technique] is False and again.seed == 4
        assert RunConfiguration.resolve({"seed": 4, **{f"techniques.{id}": False for id in one.disabled}}) == one.config


class Recorded:
    """The Inferrer of a study, which returns a schema without running anything."""

    name, label = "inferrer", "jsinfer"

    def __init__(self, config: RunConfiguration, ablated: Ablation | None, log: list[tuple[str, bytes, tuple[str, ...]]]) -> None:
        self.config, self.configuration = config, "default" if ablated is None else ablated.identifier
        self.label = "jsinfer" if ablated is None else f"jsinfer without {ablated.technique}"
        self.log = log

    def available(self) -> Availability:
        return AVAILABLE

    def run(self, docs_jsonl: Path, out: Path, timeout_s: float, exclude_ids: tuple[str, ...] = ()) -> RunOutcome:
        self.log.append((self.configuration, docs_jsonl.read_bytes(), exclude_ids))
        return Schema({}, {}, Translation("2020-12", False), Measurement(0.5, 9.0))

    def describe(self) -> BaselineInfo:
        return BaselineInfo("0", (), dict(self.config.settings()), "none")


def test_the_ablation_runs_every_configuration_on_the_same_collections(tmp_path: Path) -> None:
    (tmp_path / "person.json").write_text('{"type": "object"}', encoding="utf-8")
    (tmp_path / "four.jsonl").write_text(lines(*people(4)), encoding="utf-8")
    (tmp_path / "real.json").write_text('{"datasets": [{"id": "four", "documents": "four.jsonl", "schema": "person.json"}]}', encoding="utf-8")
    config = configuration(tmp_path, ("person.json",), training_sizes=[6], heldout_documents=20, real_datasets="real.json", folds=2)
    log: list[tuple[str, bytes, tuple[str, ...]]] = []
    made: list[BaselineAdapter] = []

    def inferrer(run_configuration: RunConfiguration, ablated: Ablation | None) -> BaselineAdapter:
        made.append(Recorded(run_configuration, ablated, log))
        return made[-1]

    study = Harness(inferrer=inferrer).ablation(config)
    names = ["default", *(f"without {id}" for id in ENABLED)]
    assert [one.technique for one in study.configurations] == list(ENABLED) and [adapter.configuration for adapter in made] == names
    assert made[0].config.seed == 5 == made[1].config.seed and made[0].config.model_bundle == str(tmp_path / "bundle") and made[0].config.workers == 1
    assert [adapter.config for adapter in made[1:]] == [one.config for one in study.configurations]
    # Three schemas at one size and one dataset of two folds, each under every configuration, with the benchmark's seed.
    assert [(one.combination.dataset, one.configuration) for one in study.synthetic.results] == [(schema, name) for schema in ("order", "order-2", "point") for name in names]
    assert [(one.combination.dataset, one.configuration) for one in study.real.results] == [("four", name) for name in names]
    assert {one.combination.seed for one in (*study.synthetic.results, *study.real.results, *study.real.runs)} == {5} and len(study.real.runs) == 2 * len(names)
    assert len({one.key for one in (*study.synthetic.results, *study.real.runs)}) == 5 * len(names)
    by_configuration = {name: [(content, excluded) for configuration, content, excluded in log if configuration == name] for name in names}
    assert all(by_configuration[name] == by_configuration["default"] for name in names) and len(by_configuration["default"]) == 5
    assert {one.label for one in study.synthetic.results if one.configuration == f"without {ENABLED[0]}"} == {f"jsinfer without {ENABLED[0]}"}
    assert PERSON  # the fixtures of the integration tests are those of this one


def test_a_run_of_an_ablation_returns_its_schema_without_a_certification(tmp_path: Path) -> None:
    (tmp_path / "docs.jsonl").write_text(lines(*people(4)), encoding="utf-8")

    def never(*arguments: object, **options: object) -> None:
        raise AssertionError("an ablation run is not certified")

    adapter = InferrerAdapter(RunConfiguration.resolve({"workers": 1}), certify=None)
    adapter._certify = never  # type: ignore[assignment]
    outcome = adapter.run(tmp_path / "docs.jsonl", tmp_path / "run", 300.0)
    assert isinstance(outcome, Schema) and outcome.certification is None and outcome.schema["type"] == "object"


def test_the_inferrer_of_an_ablation_is_not_certified() -> None:
    config = RunConfiguration.resolve()
    (ablated,) = ablation_configs(config)[:1]
    default, other = ablated_inferrer(config, None), ablated_inferrer(ablated.config, ablated)
    assert isinstance(default, InferrerAdapter) and isinstance(other, InferrerAdapter)
    assert (default.name, default.label, default.configuration, default.certifies) == ("inferrer", "jsinfer", "default", False)
    assert (other.name, other.label, other.configuration, other.certifies) == ("inferrer", f"jsinfer without {ablated.technique}", ablated.identifier, False)
    assert other.config == ablated.config and InferrerAdapter(config).certifies
