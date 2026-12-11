"""The inference context, and the one implementation of "in effect".

``InferenceContext`` (``Ctx``) is what every component function takes as its
``ctx`` argument: the effective Run_Configuration, the Technique registry,
the Model_Bundle, the readers of Resource_Parameters and Learned_Thresholds,
the report being built, the random-stream factory, the Validator, the
MDL_Scorer and the DecisionEngine.

``build_in_effect`` returns the callable ``in_effect(technique, kind)`` the
context carries. A Technique is in effect at a Decision_Point kind when

* it is enabled in the Run_Configuration, and so is its serving gate if the
  kind gives it one (reason ``disabled`` otherwise);
* the Model_Bundle holds a valid value of every Learned_Threshold it reads at
  the kind (``missing-threshold``);
* the Model_Bundle supplies the artifact it needs (``missing-model``).

A missing threshold or artifact is recorded as a substitution by the source
that was asked (the ``ThresholdReader``, or ``record_substitution`` of the
Model_Bundle reader), and each source is asked at most once per (Technique,
kind): the callable keeps its answers. Checking is not reading, so nothing
is listed among the thresholds the run read.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass
from functools import partial
from types import ModuleType
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import registry as technique_registry
from jsinfer.config.resources import ResourceReader
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import ThresholdReader
from jsinfer.core.determinism import rng
from jsinfer.core.report import ReportBuilder
from jsinfer.io.validator import Validator
from jsinfer.learn.bundle import ModelBundle, decision_model_artifact, record_substitution

if TYPE_CHECKING:
    from jsinfer.decide.engine import DecisionEngine
    from jsinfer.mdl.scorer import MDLScorer

DISABLED: Final = "disabled"
MISSING_THRESHOLD: Final = "missing-threshold"
MISSING_MODEL: Final = "missing-model"

InEffect = Callable[[str, str], tuple[bool, str | None]]
"""``in_effect(technique, kind) -> (whether, reason)``; the reason is ``None`` when the Technique is in effect."""

Artifact = Callable[[ModelBundle, Any, str], tuple[str, Any]]
"""Given the bundle, the configuration and the kind: the name of the artifact a Technique needs, and what the bundle holds."""

WEAK_SUPERVISION: Final = "decide.weak_supervision"
JUDGMENT_MODEL: Final = "judgment_model"


def weak_supervision_on(config: Any) -> bool:
    """Whether the Run_Configuration enables the weakly supervised Decision_Models."""
    return bool(config.techniques[WEAK_SUPERVISION])


def _decision_model(bundle: ModelBundle, config: Any, kind: str) -> tuple[str, Any]:
    """The Decision_Model of the kind: the weakly supervised one when it is enabled and held, else the synthetic-only one."""
    if weak_supervision_on(config):
        weak = bundle.decision_model(kind, "weak")
        if weak:
            return decision_model_artifact(kind, "weak"), weak
    return decision_model_artifact(kind, "synthetic"), bundle.decision_model(kind, "synthetic")


ARTIFACTS: dict[str, Artifact] = {
    "decide.dm_record_map": _decision_model,
    "decide.dm_closed_record": _decision_model,
    "decide.dm_tuple_list": _decision_model,
    "decide.dm_closed_enum": _decision_model,
    "decide.dm_merge_split": _decision_model,
}
"""The artifact each Technique needs from the Model_Bundle. A Technique with no row needs none; the task that
builds a Technique which needs one adds its row."""


def _enabled(config: Any, registry: Any, technique: str, kind: str) -> bool:
    gate = registry.serving_gate(technique, kind)
    return bool(config.techniques[technique]) and (gate is None or bool(config.techniques[gate]))


def build_in_effect(config: Any, registry: Any, thresholds: ThresholdReader, bundle: ModelBundle, report: ReportBuilder) -> InEffect:
    """The callable ``in_effect(technique, kind)`` of a run. ``KeyError`` when the Technique does not serve the kind."""
    answers: dict[tuple[str, str], tuple[bool, str | None]] = {}

    def instead(technique: str, kind: str) -> str:
        """What resolves the Decision_Point without the Technique: the other serving Techniques that are enabled, or the Fallback_Behavior."""
        others = [other for other in registry.decision_point(kind).serving if other != technique and _enabled(config, registry, other, kind)]
        return ", ".join(others) if others else registry.decision_point(kind).fallback_doc

    def decide(technique: str, kind: str) -> tuple[bool, str | None]:
        if not _enabled(config, registry, technique, kind):
            return False, DISABLED
        if not thresholds.in_effect(technique, kind):  # records one substitution per threshold without a valid value
            return False, MISSING_THRESHOLD
        accessor = ARTIFACTS.get(technique)
        if accessor is not None:
            name, held = accessor(bundle, config, kind)
            if not held and hasattr(held, "cause"):
                record_substitution(report, name, technique, kind, held.cause, instead(technique, kind))
                return False, MISSING_MODEL
        return True, None

    def in_effect(technique: str, kind: str) -> tuple[bool, str | None]:
        registry.rank(technique, kind)  # KeyError unless the Technique serves the kind
        if (technique, kind) not in answers:
            answers[(technique, kind)] = decide(technique, kind)
        return answers[(technique, kind)]

    return in_effect


@dataclass
class InferenceContext:
    """What a run's components share. Built by ``make_context``; the pipeline extends it, and defines no other."""

    config: RunConfiguration
    registry: ModuleType
    bundle: ModelBundle
    resources: ResourceReader
    thresholds: ThresholdReader
    report: ReportBuilder
    rng: Callable[..., np.random.Generator]  # rng(purpose, *keys): the stream of one use, under the run's seed
    validator: Validator
    in_effect: InEffect | None = None
    scorer: MDLScorer | None = None
    engine: DecisionEngine | None = None

    def enabled(self, technique: str) -> bool:
        """Whether the Run_Configuration enables the Technique, whatever Decision_Point it is asked at."""
        return bool(self.config.techniques[technique])


Ctx = InferenceContext


def make_context(
    config: RunConfiguration | None = None, bundle: ModelBundle | None = None, report: ReportBuilder | None = None,
    models: Mapping[str, Any] | None = None,
) -> InferenceContext:  # fmt: skip
    """A context for a Run_Configuration (the defaults when none is given) and a Model_Bundle (the configured one).

    ``models`` is for tests: Decision_Models by artifact name
    (``dm.<kind>.synthetic``, ``dm.<kind>.weak``) that stand in for the
    bundle's.
    """
    from jsinfer.decide.engine import DecisionEngine  # noqa: PLC0415 - the engine imports this module
    from jsinfer.mdl.scorer import MDLScorer  # noqa: PLC0415

    config = config if config is not None else RunConfiguration()
    bundle = bundle if bundle is not None else ModelBundle.open(config.model_bundle)
    if models:
        bundle = _WithModels(bundle, dict(models))  # type: ignore[assignment]
    report = report if report is not None else ReportBuilder()
    thresholds = ThresholdReader(bundle, report, config)
    validator = Validator()
    ctx = InferenceContext(
        config, technique_registry, bundle, ResourceReader(config, report), thresholds, report, partial(rng, config.seed), validator,
    )  # fmt: skip
    ctx.in_effect = build_in_effect(config, technique_registry, thresholds, bundle, report)
    ctx.scorer = MDLScorer(validator)
    ctx.engine = DecisionEngine(ctx)
    return ctx


class _WithModels:
    """A Model_Bundle whose Decision_Models are the given objects. Everything else is the bundle's."""

    def __init__(self, bundle: ModelBundle, models: dict[str, Any]) -> None:
        self._bundle = bundle
        self._models = models

    def decision_model(self, kind: str, trained_with: str = "synthetic") -> Any:
        name = decision_model_artifact(kind, trained_with)
        return self._models[name] if name in self._models else self._bundle.decision_model(kind, trained_with)

    def __getattr__(self, name: str) -> Any:
        return getattr(self._bundle, name)
