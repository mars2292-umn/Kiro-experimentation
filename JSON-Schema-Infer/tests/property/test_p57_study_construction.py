"""Property 57: Study construction (Requirements 35.3, 35.10).

Registries of Techniques with random prerequisites and default states, and default Run_Configurations with some
Techniques turned off:

- the ablation set has one configuration per enabled Technique, in registry order;
- each disables its Technique and exactly the enabled Techniques that depend on it through enabled Techniques, which
  is the least set that leaves no enabled Technique without a prerequisite;
- the whole set is recorded with the configuration, the configuration is a valid Run_Configuration, and it differs
  from the default in those Techniques only.

The contamination clause of the property is added with the robustness study (task 53).
"""

from __future__ import annotations

from collections.abc import Mapping
from unittest import mock

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.studies import ablation_configs, ablation_sets
from jsinfer.config import registry
from jsinfer.config.registry import TechniqueSpec, build_registry, technique
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration


@st.composite
def registries(draw: st.DrawFn) -> Mapping[str, TechniqueSpec]:
    """Techniques in a random order; one that is on by default requires only Techniques that are, so the defaults are valid."""
    count = draw(st.integers(1, 9))
    order = draw(st.permutations(range(count)))
    implemented = draw(st.lists(st.booleans(), min_size=count, max_size=count))
    specs = {}
    for at in range(count):
        allowed = [other for other in range(at) if implemented[other] or not implemented[at]]
        needed = draw(st.lists(st.sampled_from(allowed), unique=True, max_size=3)) if allowed else []
        specs[at] = technique(f"values.t{at}", "must", implemented=implemented[at], prerequisites=tuple(f"values.t{other}" for other in needed))
    return build_registry(specs[at] for at in order)


def dependents(start: str, states: Mapping[str, bool], techniques: Mapping[str, TechniqueSpec]) -> set[str]:
    """The reference: what is reached from a Technique by going to the enabled Techniques that require one already reached."""
    reached, new = {start}, [start]
    while new:
        at = new.pop()
        for spec in techniques.values():
            if at in spec.prerequisites and states.get(spec.id, False) and spec.id not in reached:
                reached.add(spec.id)
                new.append(spec.id)
    return reached


def check(default: RunConfiguration, techniques: Mapping[str, TechniqueSpec]) -> None:
    found = ablation_configs(default, techniques)
    enabled = [id for id in techniques if default.techniques[id]]
    assert [one.technique for one in found] == enabled
    assert ablation_sets(default.techniques, techniques) == {one.technique: one.disabled for one in found}
    for one in found:
        assert set(one.disabled) == dependents(one.technique, default.techniques, techniques) and len(set(one.disabled)) == len(one.disabled)
        assert list(one.disabled) == [id for id in techniques if id in one.disabled]
        assert one.config.techniques == {id: state and id not in one.disabled for id, state in default.techniques.items()}
        # No enabled Technique is left without a prerequisite, and the configuration is one a run accepts.
        assert all(one.config.techniques[needed] for id, spec in techniques.items() if one.config.techniques[id] for needed in spec.prerequisites)
        assert RunConfiguration.resolve({**one.config.settings(), "corpus.exclude_ids": list(one.config.corpus.exclude_ids)}) == one.config
        others = {name: value for name, value in one.config.settings().items() if not name.startswith(TECHNIQUES_PREFIX)}
        assert others == {name: value for name, value in default.settings().items() if not name.startswith(TECHNIQUES_PREFIX)}


# Feature: json-schema-inference, Property 57: Study construction
@given(registries(), st.data())
def test_one_ablated_configuration_per_enabled_technique_with_its_dependents_disabled(techniques: Mapping[str, TechniqueSpec], data: st.DataObject) -> None:
    with mock.patch.object(registry, "TECHNIQUES", techniques):
        states = {id: spec.default_enabled for id, spec in techniques.items()}
        for id in data.draw(st.lists(st.sampled_from(sorted(techniques)), unique=True, max_size=3)):  # a default with some Techniques off
            states |= dict.fromkeys(dependents(id, states, techniques), False)
        check(RunConfiguration.resolve({TECHNIQUES_PREFIX + id: state for id, state in states.items()}), techniques)


# Feature: json-schema-inference, Property 57: Study construction
@given(st.lists(st.sampled_from(sorted(registry.TECHNIQUES)), unique=True, max_size=4), st.integers(0, 2**31))
def test_the_ablation_set_of_the_registered_techniques(off: list[str], seed: int) -> None:
    states = {id: spec.default_enabled for id, spec in registry.TECHNIQUES.items()}
    for id in off:
        states |= dict.fromkeys(dependents(id, states, registry.TECHNIQUES), False)
    check(RunConfiguration.resolve({"seed": seed, **{TECHNIQUES_PREFIX + id: False for id, state in states.items() if not state}}), registry.TECHNIQUES)
