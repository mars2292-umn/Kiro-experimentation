"""Learned_Thresholds: the one registry of fitted cut-offs, and the reader that takes them from a Model_Bundle.

A Learned_Threshold is a number a Technique compares a statistic with, fitted
by the Trainer on validation data and stored in the Model_Bundle. No
Technique holds such a number in its code: each one is registered here with
the Technique and Decision_Point kind that use it, the objective it is fitted
to, and its admissible range, and a Technique gets the value only through a
``ThresholdReader`` (Requirement 20.2).

The registry starts empty. Each Technique's task registers the
Learned_Thresholds the Technique reads and names them in its
``TechniqueSpec.thresholds``.

A value is valid when the bundle holds it and it is a finite number inside
the admissible range, and integral for an integer threshold. A Technique that
reads a threshold with no valid value is not in effect: the Decision_Point's
Fallback_Behavior applies, one ``Substitution`` is recorded, and the run
completes (20.5, 20.6).
"""

from __future__ import annotations

import math
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any, Final, Protocol

from jsinfer.config import registry
from jsinfer.config.resources import TRAIN_GRID_STEPS
from jsinfer.core.report import Substitution

MISSING, INVALID = "missing", "invalid"


@dataclass(frozen=True)
class ThresholdSpec:
    """One Learned_Threshold."""

    name: str
    technique: str  # the Technique that reads it
    decision_point: str  # the Decision_Point kind it is read at
    objective: str  # the name of the validation objective it is fitted to
    admissible: tuple[float, float]  # inclusive range of valid values
    integer: bool = False
    grid: Callable[[Any], Any] | None = None  # candidate values for the fit, from the validation examples; the ends of the range are always tried
    trainer_only: bool = False  # read by the Trainer alone: no run reads it, and a Model_Bundle without it is complete
    shared_with: tuple[str, ...] = ()  # the other Techniques that read it, at the same Decision_Point kind

    def __post_init__(self) -> None:
        for reader in self.readers:
            if reader not in registry.TECHNIQUES:
                raise ValueError(f"Learned_Threshold {self.name!r}: {reader!r} is not a registered Technique")
        if len(set(self.readers)) != len(self.readers):
            raise ValueError(f"Learned_Threshold {self.name!r} names a Technique twice")
        if self.decision_point not in registry.decision_point_kinds():
            raise ValueError(f"Learned_Threshold {self.name!r}: {self.decision_point!r} is not a Decision_Point kind")
        low, high = self.admissible
        if not (math.isfinite(low) and math.isfinite(high) and low <= high):
            raise ValueError(f"Learned_Threshold {self.name!r}: the admissible range is two finite numbers, low <= high")

    @property
    def readers(self) -> tuple[str, ...]:
        """The Techniques that read it: the one it is registered for, then those it is shared with."""
        return (self.technique, *self.shared_with)

    @property
    def group(self) -> str:
        """What the Learned_Thresholds fitted together share: the Technique, or the Labeling_Function ``lf.<id>``."""
        return self.name.rpartition(".")[0] if self.trainer_only else self.technique

    def problem(self, value: Any) -> str | None:
        """``missing`` or ``invalid`` when ``value`` is not a valid value of this threshold, else None."""
        if value is None or (hasattr(value, "cause") and not value):
            return MISSING
        number = isinstance(value, int | float) and not isinstance(value, bool)
        if not number or not math.isfinite(value) or not self.admissible[0] <= value <= self.admissible[1]:
            return INVALID
        if self.integer and float(value) != math.floor(value):
            return INVALID
        return None


THRESHOLDS: dict[str, ThresholdSpec] = {}
"""Every registered Learned_Threshold by name: the only place one is read from."""


def register(spec: ThresholdSpec) -> ThresholdSpec:
    """Add a Learned_Threshold to the registry."""
    if spec.name in THRESHOLDS:
        raise ValueError(f"Learned_Threshold {spec.name!r} is registered twice")
    THRESHOLDS[spec.name] = spec
    return spec


def quantiles_of(name: str) -> Callable[[Any], Any]:
    """The grid of a Learned_Threshold: the quantiles, in ``train.grid_steps`` equal steps, of the statistic it is compared with.

    The validation examples hold the statistic under the name of the Learned_Threshold. Each quantile is a value of
    the statistic, and so a value at which the comparison changes.
    """

    def grid(val: Any) -> list[float]:
        values = sorted(val.statistics.get(name, ()))
        steps = int(val.config.resources[TRAIN_GRID_STEPS])
        return [values[-(-step * (len(values) - 1) // steps)] for step in range(steps + 1)] if values else []

    return grid


# --- the registered Learned_Thresholds ------------------------------------------------------------
# Registered here, where the reader is, so that what a Technique reads does not depend on which modules a run
# has imported.

VARIANT_ARI: Final = "adjusted Rand index of the grouping against the ground-truth branches"

# Variant grouping (Requirement 5 criteria 7 and 8).
register(ThresholdSpec("lsh.keyset_jaccard", "variants.minhash_lsh", "variant_grouping", VARIANT_ARI, (0.0, 1.0), grid=quantiles_of("lsh.keyset_jaccard")))
# scikit-learn takes a radius above 0; a Jaccard distance is at most 1.
register(ThresholdSpec("dbscan.eps", "variants.dbscan", "variant_grouping", VARIANT_ARI, (1e-9, 1.0), grid=quantiles_of("dbscan.eps")))
register(ThresholdSpec("dbscan.min_samples", "variants.dbscan", "variant_grouping", VARIANT_ARI, (1, 1_000_000), integer=True, grid=quantiles_of("dbscan.min_samples")))
# scikit-learn takes a cluster size of at least 2.
register(ThresholdSpec("hdbscan.min_cluster_size", "variants.hdbscan", "variant_grouping", VARIANT_ARI, (2, 1_000_000), integer=True, grid=quantiles_of("hdbscan.min_cluster_size")))

# Co_Occurrence_Rules (Requirement 9 criteria 6 and 8). Both are read at the one kind, so the Technique needs both
# also while MDL selects.
DEPENDENT_REQUIRED_F1: Final = "F1 of emitted `dependentRequired` against the source schema"
register(ThresholdSpec("cooccur.min_support", "rules.cooccurrence", "cooccurrence_rule", DEPENDENT_REQUIRED_F1, (1, 1_000_000), integer=True, grid=quantiles_of("cooccur.min_support")))
register(ThresholdSpec("cooccur.min_confidence", "rules.cooccurrence", "cooccurrence_rule", DEPENDENT_REQUIRED_F1, (0.0, 1.0), grid=quantiles_of("cooccur.min_confidence")))

# Tagged_Unions (Requirement 10 criteria 3 to 5): the share of a Path's objects a value group of the Discriminator needs
# for a branch of its own. A share is above 0.
TAGGED_UNION_F1: Final = "F1 of emitted Discriminator branches against the source schema"
register(ThresholdSpec("tagged.branch_support", "rules.decision_trees", "discriminator", TAGGED_UNION_F1, (1e-9, 1.0), grid=quantiles_of("tagged.branch_support")))

# The Confidence of an Exclusion_Rule (11.2) at or above which a rule is selected that description length does not select.
EXCLUSION_RULE_F1: Final = "F1 of emitted Exclusion_Rules against the source schema"
register(ThresholdSpec("exclusion.min_confidence", "rules.exclusion", "exclusion_rule", EXCLUSION_RULE_F1, (0.0, 1.0), grid=quantiles_of("exclusion.min_confidence")))

# Keys, references and Functional_Dependencies (Requirement 12 criterion 6): the Confidence below which a candidate of
# the kind is discarded. No source schema declares such a candidate, so what is true of one is read off the documents.
SPLIT_HALF_F1: Final = "F1 where a true candidate is one found on one half of a validation collection that still holds on the other half"
register(ThresholdSpec("keys.min_confidence", "rules.keys", "key", SPLIT_HALF_F1, (0.0, 1.0), grid=quantiles_of("keys.min_confidence")))
register(ThresholdSpec("ind.min_confidence", "rules.fd_ind", "reference", SPLIT_HALF_F1, (0.0, 1.0), grid=quantiles_of("ind.min_confidence")))
register(ThresholdSpec("fd.min_confidence", "rules.fd_ind", "fd", SPLIT_HALF_F1, (0.0, 1.0), grid=quantiles_of("fd.min_confidence")))

# The Outlier_Detector (Requirement 17 criterion 1): the anomaly score above which a document is flagged, for each of
# the two Techniques, and the neighbourhood of the Local Outlier Factor. An Isolation Forest score lies in (0, 1].
OUTLIER_FLAG_F1: Final = "F1 of flagging the corrupt documents"
LOF_NEIGHBORS_GRID: Final = (5, 10, 20, 35, 50)
register(ThresholdSpec("iforest.score", "robust.isolation_forest", "document_outlier", OUTLIER_FLAG_F1, (0.0, 1.0), grid=quantiles_of("iforest.score")))
register(ThresholdSpec("lof.score", "robust.lof", "document_outlier", OUTLIER_FLAG_F1, (0.0, 1e9), grid=quantiles_of("lof.score")))
register(ThresholdSpec("lof.n_neighbors", "robust.lof", "document_outlier", OUTLIER_FLAG_F1, (1, 1_000), integer=True, grid=lambda val: list(LOF_NEIGHBORS_GRID)))

# The Corpus_Advisor (Requirement 24 criterion 5): the Confidence at or above which a suggested Constraint is accepted.
# It is read where a suggestion is accepted, before the suggestion is a candidate of any Decision_Point, and it is the
# one cut-off of both suggesting Techniques.
SUGGESTION_F1: Final = "F1 of accepted suggestions versus the source schema's Constraints"
register(
    ThresholdSpec(
        "corpus.suggest_min_confidence", "corpus.name_suggest", "suggestion", SUGGESTION_F1, (0.0, 1.0),
        grid=quantiles_of("corpus.suggest_min_confidence"), shared_with=("corpus.cf_suggest",),
    )
)  # fmt: skip

# The Semantic_Type_Classifier (13.7): the least calibrated probability at which its prediction gives a candidate.
SEMANTIC_F1: Final = "F1 of the emitted Format or Pattern versus the declared Format"
register(ThresholdSpec("semantic.min_probability", "values.semantic_type", "string_constraint", SEMANTIC_F1, (0.0, 1.0), grid=quantiles_of("semantic.min_probability")))


# The cut-offs of the Labeling_Functions (Requirement 23 criterion 1), `lf.<id>.<name>` for the function `<id>` of
# `learn/labeling_functions.py`, each with the range of the statistic it is compared with. The Trainer fits them and
# votes with them; the weak supervision Technique reads none of them in a run.
LABELING_PREFIX: Final = "lf."
LABELING_VOTES: Final = "correct minus wrong votes of the Labeling_Function on the validation-split synthetic examples"
_BITS: Final = 64.0  # no entropy of a view is larger
_COUNT: Final = 1e12
_LABELING: Final = {
    "lf.jxplain_key_entropy.min_entropy": (0.0, _BITS),
    "lf.key_pattern.min_share": (0.0, 1.0),
    "lf.jsonoid_dynamic_object.max_type_entropy": (0.0, _BITS),
    "lf.jsonoid_dynamic_object.min_keys": (0.0, _COUNT),
    "lf.key_set_stability.min_stability": (0.0, 1.0),
    "lf.good_turing_keys.max_unseen_mass": (0.0, 1.0),
    "lf.jxplain_fixed_length.min_kinds": (0.0, _BITS),
    "lf.jxplain_fixed_length.min_modal_share": (0.0, 1.0),
    "lf.positional_type_entropy.max_gain": (-_BITS, _BITS),
    "lf.distinct_ratio.max_ratio": (0.0, 1.0),
    "lf.chao1_ratio.max_ratio": (0.0, _COUNT),
    "lf.jsonoid_enum.max_values": (0.0, _COUNT),
    "lf.key_set_jaccard.min_jaccard": (0.0, 1.0),
    "lf.discriminator_presence.min_information": (0.0, _BITS),
}
for _name, _admissible in _LABELING.items():
    register(ThresholdSpec(_name, "decide.weak_supervision", "judgment_model", LABELING_VOTES, _admissible, grid=quantiles_of(_name), trainer_only=True))


def spec(name: str) -> ThresholdSpec:
    """The registered Learned_Threshold ``name``; ``KeyError`` when there is none."""
    if name not in THRESHOLDS:
        raise KeyError(f"{name!r} is not a registered Learned_Threshold")
    return THRESHOLDS[name]


def read_by(technique_id: str, kind: str) -> list[str]:
    """The Learned_Thresholds a Technique reads at a Decision_Point kind, in code-point order."""
    return sorted(name for name, held in THRESHOLDS.items() if technique_id in held.readers and held.decision_point == kind and not held.trainer_only)


class _Bundle(Protocol):
    bundle_id: str

    def threshold(self, name: str) -> Any: ...


class _Report(Protocol):
    def threshold_read(self, name: str, value: Any, bundle_id: str) -> None: ...

    def substitution(self, substitution: Substitution) -> bool: ...


class _Config(Protocol):
    techniques: Any


class ThresholdReader:
    """Gives a run's Techniques their Learned_Thresholds from the Model_Bundle and lists the ones that were read."""

    def __init__(self, bundle: _Bundle, report: _Report, config: _Config) -> None:
        self._bundle = bundle
        self._report = report
        self._config = config

    def check(self, name: str) -> str | None:
        """None when the bundle holds a valid value, else ``missing`` or ``invalid``. Nothing is listed."""
        return spec(name).problem(self._bundle.threshold(name))

    def read(self, name: str) -> int | float:
        """The value of a Learned_Threshold; the read is listed in the Inference_Report, once per run.

        ``ValueError`` when the bundle holds no valid value: a Technique reads
        a threshold only while it is in effect.
        """
        problem = self.check(name)
        if problem is not None:
            raise ValueError(f"Learned_Threshold {name!r} has no valid value in Model_Bundle {self._bundle.bundle_id} ({problem})")
        value = self._bundle.threshold(name)
        value = int(value) if spec(name).integer else value
        self._report.threshold_read(name, value, self._bundle.bundle_id)
        return value

    def in_effect(self, technique_id: str, kind: str, instead: str | None = None) -> bool:
        """Whether the Technique is enabled and every Learned_Threshold it reads at ``kind`` has a valid value.

        For an enabled Technique that a threshold keeps out of effect, one
        ``Substitution`` per such threshold is recorded, naming the threshold,
        the Technique, whether the value is missing or invalid, and what
        resolves the Decision_Point instead: ``instead``, or the kind's
        Fallback_Behavior when the caller names nothing.
        """
        registry.rank(technique_id, kind)  # KeyError unless the Technique serves the kind
        if not self._config.techniques[technique_id]:
            return False
        usable = True
        for name in read_by(technique_id, kind):
            problem = self.check(name)
            if problem is not None:
                usable = False
                fallback = instead if instead is not None else registry.decision_point(kind).fallback_doc
                self._report.substitution(Substitution(name, technique_id, kind, problem, fallback))
        return usable


@dataclass(frozen=True)
class ThresholdListing:
    """One line of the enumeration of Learned_Thresholds."""

    name: str
    technique: str
    decision_point: str
    value: int | float | None  # None: the bundle holds no valid value
    state: str  # "valid", "missing" or "invalid"


VALID: Final = "valid"


def list_thresholds(bundle: _Bundle) -> list[ThresholdListing]:
    """Every registered Learned_Threshold a run reads, with the Technique and Decision_Point kind that use it and its
    value in the bundle, in code-point order of the names. Those the Trainer alone reads are not listed."""
    listed = []
    for name in sorted(THRESHOLDS):
        held = THRESHOLDS[name]
        if held.trainer_only:
            continue
        value = bundle.threshold(name)
        problem = held.problem(value)
        listed.append(ThresholdListing(name, held.technique, held.decision_point, value if problem is None else None, problem or VALID))
    return listed
