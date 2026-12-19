"""The studies of the Evaluation_Harness: the ablation study (Requirements 35.3, 35.10).

An ablation study runs the Inferrer under the default Run_Configuration and under one ablated Run_Configuration per
Technique the default enables. An ablated configuration disables its Technique and, so that it is a valid
configuration, every enabled Technique that would be left without a prerequisite, and so on until none is: the
whole set is recorded with the configuration and with every result of it.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

from jsinfer.bench.runner import ResultSet
from jsinfer.config import registry as technique_registry
from jsinfer.config.registry import TechniqueSpec
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration


def disabled_set(technique: str, states: Mapping[str, bool], registry: Mapping[str, TechniqueSpec]) -> tuple[str, ...]:
    """What disabling one Technique disables: itself, and every enabled Technique that loses a prerequisite, to a fixed point.

    ``states`` says which Techniques are enabled. The result is in registry order.
    """
    disabled = {technique}
    changed = True
    while changed:
        changed = False
        for spec in registry.values():
            if states.get(spec.id, False) and spec.id not in disabled and not disabled.isdisjoint(spec.prerequisites):
                disabled.add(spec.id)
                changed = True
    return tuple(id for id in registry if id in disabled)


def ablation_sets(states: Mapping[str, bool], registry: Mapping[str, TechniqueSpec]) -> dict[str, tuple[str, ...]]:
    """For each enabled Technique, in registry order, the Techniques its ablated configuration disables."""
    return {id: disabled_set(id, states, registry) for id in registry if states.get(id, False)}


@dataclass(frozen=True)
class Ablation:
    """One ablated Run_Configuration."""

    technique: str
    """The Technique it ablates."""
    disabled: tuple[str, ...]
    """Every Technique it disables that the default enables, the ablated one among them."""
    config: RunConfiguration

    @property
    def identifier(self) -> str:
        """The identifier of the configuration in results."""
        return f"without {self.technique}"


def ablation_configs(default: RunConfiguration, registry: Mapping[str, TechniqueSpec] | None = None) -> tuple[Ablation, ...]:
    """One ablated Run_Configuration for each Technique ``default`` enables, in registry order.

    ``registry`` is the registry of the Techniques, which is also the one a Run_Configuration is checked against.
    """
    registry = technique_registry.TECHNIQUES if registry is None else registry
    found = ablation_sets(default.techniques, registry)
    return tuple(Ablation(id, off, default.with_flags({TECHNIQUES_PREFIX + other: False for other in off})) for id, off in found.items())


@dataclass(frozen=True)
class AblationRun:
    """What an ablation study gives: the configurations, and the results of both benchmarks under each."""

    configurations: tuple[Ablation, ...]
    synthetic: ResultSet
    real: ResultSet
