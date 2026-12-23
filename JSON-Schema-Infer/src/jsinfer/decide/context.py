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
from dataclasses import dataclass, field
from functools import partial
from types import ModuleType
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import registry as technique_registry
from jsinfer.config import thresholds as learned
from jsinfer.config.resources import ResourceReader
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import ThresholdReader
from jsinfer.core.determinism import rng
from jsinfer.core.report import ReportBuilder
from jsinfer.core.views import FlagSet
from jsinfer.io.validator import Validator
from jsinfer.corpus.advisor import CorpusAdvisor, nearest_artifact, suggestion_artifact
from jsinfer.learn.bundle import CORPUS_INDEX, SEMANTIC_CLASSIFIER, SEMANTIC_MAPPING, ModelBundle, decision_model_artifact, record_substitution
from jsinfer.learn.features import feature_spec

if TYPE_CHECKING:
    from jsinfer.decide.engine import DecisionEngine
    from jsinfer.io.ingest import DocumentStore
    from jsinfer.mdl.scorer import MDLScorer
    from jsinfer.pipeline.infer import StageRunner

DISABLED: Final = "disabled"
MISSING_THRESHOLD: Final = "missing-threshold"
MISSING_MODEL: Final = "missing-model"

Answer = tuple[bool, str | None]
InEffect = Callable[[str, str], Answer]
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


def _corpus_index(bundle: ModelBundle, config: Any, kind: str) -> tuple[str, Any]:
    return CORPUS_INDEX, bundle.corpus_index()


def _sibling_index(bundle: ModelBundle, config: Any, kind: str) -> tuple[str, Any]:
    """The Corpus_Index with its sibling counts."""
    return suggestion_artifact(bundle, "corpus.cf_suggest")


def _semantic_classifier(bundle: ModelBundle, config: Any, kind: str) -> tuple[str, Any]:
    """The Semantic_Type_Classifier: its model, and the mapping of its classes when the model is there."""
    model = bundle.semantic_classifier()
    if hasattr(model, "cause"):
        return SEMANTIC_CLASSIFIER, model
    mapping = bundle.semantic_mapping()
    return (SEMANTIC_MAPPING, mapping) if hasattr(mapping, "cause") else (SEMANTIC_CLASSIFIER, model)


ARTIFACTS: dict[str, Artifact] = {
    "decide.dm_record_map": _decision_model,
    "decide.dm_closed_record": _decision_model,
    "decide.dm_tuple_list": _decision_model,
    "decide.dm_closed_enum": _decision_model,
    "decide.dm_merge_split": _decision_model,
    "values.semantic_type": _semantic_classifier,
    "corpus.name_suggest": _corpus_index,
    "corpus.cf_suggest": _sibling_index,
    "corpus.nearest_schema": lambda bundle, config, kind: nearest_artifact(bundle),
}
"""The artifact each Technique needs from the Model_Bundle. A Technique with no row needs none; the task that
builds a Technique which needs one adds its row."""


def _enabled(config: Any, registry: Any, technique: str, kind: str) -> bool:
    gate = registry.serving_gate(technique, kind)
    return bool(config.techniques[technique]) and (gate is None or bool(config.techniques[gate]))


def build_in_effect(config: Any, registry: Any, thresholds: ThresholdReader, bundle: ModelBundle, report: ReportBuilder) -> InEffect:
    """The callable ``in_effect(technique, kind)`` of a run. ``KeyError`` when the Technique does not serve the kind."""
    answers: dict[tuple[str, str], Answer] = {}

    def usable(technique: str, kind: str) -> bool:
        """Whether the Technique is in effect at the kind, found out without recording anything."""
        if not _enabled(config, registry, technique, kind) or any(thresholds.check(name) for name in learned.read_by(technique, kind)):
            return False
        accessor = ARTIFACTS.get(technique)
        return accessor is None or not hasattr(accessor(bundle, config, kind)[1], "cause")

    def instead(technique: str, kind: str) -> str:
        """What resolves the Decision_Point without the Technique: the other serving Techniques in effect, or the Fallback_Behavior."""
        others = [other for other in registry.decision_point(kind).serving if other != technique and usable(other, kind)]
        return ", ".join(others) if others else registry.decision_point(kind).fallback_doc

    def decide(technique: str, kind: str) -> Answer:
        if not _enabled(config, registry, technique, kind):
            return False, DISABLED
        if not thresholds.in_effect(technique, kind, instead(technique, kind)):  # records one substitution per threshold without a valid value
            return False, MISSING_THRESHOLD
        accessor = ARTIFACTS.get(technique)
        if accessor is not None:
            name, held = accessor(bundle, config, kind)
            if not held and hasattr(held, "cause"):
                record_substitution(report, name, technique, kind, held.cause, instead(technique, kind))
                return False, MISSING_MODEL
        return True, None

    def in_effect(technique: str, kind: str) -> Answer:
        registry.rank(technique, kind)  # KeyError unless the Technique serves the kind
        if (technique, kind) not in answers:
            answers[(technique, kind)] = decide(technique, kind)
        return answers[(technique, kind)]

    return in_effect


def every_answer(in_effect: InEffect, registry: Any) -> dict[tuple[str, str], Answer]:
    """Ask about every Technique at every kind it serves.

    Asking at the start of a run writes the substitution of each threshold and artifact the Model_Bundle lacks,
    also where no Decision_Point of the kind arises later.
    """
    return {(technique, kind): in_effect(technique, kind) for technique in registry.TECHNIQUES for kind in registry.serves(technique)}


def answered(answers: Mapping[tuple[str, str], Answer]) -> InEffect:
    """The callable over answers already given, for a worker process: it asks no source again."""

    def in_effect(technique: str, kind: str) -> Answer:
        return answers[(technique, kind)]

    return in_effect


def call_point(ctx: InferenceContext, kind: str) -> None:
    """The place of a step that is not built yet.

    Nothing happens while no Technique that serves the kind is in effect. A Technique registered as implemented
    without its step raises ``NotImplementedError`` here, so that it cannot be skipped in silence.
    """
    for technique in ctx.registry.decision_point(kind).serving:
        if ctx.in_effect(technique, kind)[0]:  # type: ignore[misc]
            raise NotImplementedError(f"Technique {technique} is registered as implemented and has no step at the {kind} Decision_Point")


@dataclass
class InferenceContext:
    """What a run's components share. Built by ``make_context``; the pipeline fills in the last fields, and defines no other context."""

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
    flags: FlagSet = field(default_factory=FlagSet)  # the Flagged_Items of the run
    docs: DocumentStore | None = None  # the documents, once ingested
    stages: StageRunner | None = None  # the stage runner of the pipeline; None outside a pipeline run
    exceptions_off: bool = False  # outlier exclusion was abandoned (17.9): no candidate that rejects rows is built
    advisor: CorpusAdvisor | None = None  # over the Corpus_Index of the Model_Bundle, without `corpus.exclude_ids`

    def enabled(self, technique: str) -> bool:
        """Whether the Run_Configuration enables the Technique, whatever Decision_Point it is asked at."""
        return bool(self.config.techniques[technique])


Ctx = InferenceContext


def make_context(
    config: RunConfiguration | None = None, bundle: ModelBundle | None = None, report: ReportBuilder | None = None,
    models: Mapping[str, Any] | None = None, *, engine_factory: Callable[[InferenceContext], DecisionEngine] | None = None,
    in_effect: InEffect | None = None,
) -> InferenceContext:  # fmt: skip
    """A context for a Run_Configuration (the defaults when none is given) and a Model_Bundle (the configured one).

    ``models`` is for tests: Decision_Models by artifact name
    (``dm.<kind>.synthetic``, ``dm.<kind>.weak``) that stand in for the
    bundle's, and likewise the model and the mapping of the
    Semantic_Type_Classifier (``semantic_type``, ``semantic_mapping``).
    ``engine_factory`` builds the engine (default: the
    ``DecisionEngine``). ``in_effect`` is given where the question was
    answered already: in the worker processes of a run.
    """
    from jsinfer.decide.engine import DecisionEngine  # noqa: PLC0415 - the engine imports this module
    from jsinfer.mdl.scorer import MDLScorer  # noqa: PLC0415

    config = config if config is not None else RunConfiguration()
    bundle = bundle if bundle is not None else ModelBundle.open(config.model_bundle, feature_spec())
    if models:
        bundle = _WithModels(bundle, dict(models))  # type: ignore[assignment]
    report = report if report is not None else ReportBuilder()
    thresholds = ThresholdReader(bundle, report, config)
    validator = Validator()
    ctx = InferenceContext(
        config, technique_registry, bundle, ResourceReader(config, report), thresholds, report, partial(rng, config.seed), validator,
    )  # fmt: skip
    ctx.in_effect = in_effect if in_effect is not None else build_in_effect(config, technique_registry, thresholds, bundle, report)
    ctx.scorer = MDLScorer(validator)
    ctx.advisor = CorpusAdvisor(bundle.corpus_index(), config.corpus.exclude_ids)
    ctx.engine = (engine_factory or DecisionEngine)(ctx)
    return ctx


class _WithModels:
    """A Model_Bundle whose Decision_Models, and whose Semantic_Type_Classifier, are the given objects. Everything else is the bundle's."""

    def __init__(self, bundle: ModelBundle, models: dict[str, Any]) -> None:
        self._bundle = bundle
        self._models = models

    def decision_model(self, kind: str, trained_with: str = "synthetic") -> Any:
        name = decision_model_artifact(kind, trained_with)
        return self._models[name] if name in self._models else self._bundle.decision_model(kind, trained_with)

    def semantic_classifier(self) -> Any:
        return self._models[SEMANTIC_CLASSIFIER] if SEMANTIC_CLASSIFIER in self._models else self._bundle.semantic_classifier()

    def semantic_mapping(self) -> Any:
        return self._models[SEMANTIC_MAPPING] if SEMANTIC_MAPPING in self._models else self._bundle.semantic_mapping()

    def __getattr__(self, name: str) -> Any:
        if name.startswith("_"):  # not the bundle's: unpickling asks before `_bundle` is set
            raise AttributeError(name)
        return getattr(self._bundle, name)
