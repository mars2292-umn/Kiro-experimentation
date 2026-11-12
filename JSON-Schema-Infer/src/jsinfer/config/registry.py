"""The single Technique registry (Requirement 28.1).

Every Technique of Table 1 of the requirements is registered here under its
own id, from the start, as unimplemented. The task that builds a Technique
changes its entry to ``implemented=True`` and lists the Learned_Thresholds it
reads; nothing else in the package declares a Technique.

An entry also declares whether the Technique's cost grows faster than
linearly in its Observations and, if so, which ``sample.*``
Resource_Parameter bounds its input (Requirement 29.8).

The Decision_Point table, from which a Technique's served kinds and its rank
in each kind's priority order are derived, belongs to this module as well; its
place is marked at the end of the file.
"""

from __future__ import annotations

import re
from collections.abc import Iterable, Mapping
from dataclasses import dataclass
from types import MappingProxyType
from typing import Literal

Tier = Literal["must", "should", "could"]

TIERS: tuple[Tier, ...] = ("must", "should", "could")
AREAS: tuple[str, ...] = ("variants", "groups", "structure", "rules", "values", "robust", "decide", "corpus")
SAMPLE_PREFIX = "sample."

# Ids and parameter names are written as keys in configuration files, so they stay plain ASCII words.
_NAME = r"[a-z][a-z0-9_]*"
_ID = re.compile(rf"({_NAME})\.({_NAME})")
_SAMPLE_PARAM = re.compile(rf"{re.escape(SAMPLE_PREFIX)}{_NAME}")


class RegistryError(ValueError):
    """A registry entry is malformed or clashes with another entry."""


@dataclass(frozen=True)
class TechniqueSpec:
    """One registered Technique.

    ``default_enabled`` is the state a Technique takes when the
    Run_Configuration does not set it. ``sample_param`` names the
    Resource_Parameter that bounds the input of a super-linear Technique and
    is ``None`` for every other. ``thresholds`` names the Learned_Thresholds
    the Technique reads.
    """

    id: str
    area: str
    tier: Tier
    default_enabled: bool
    implemented: bool
    prerequisites: tuple[str, ...]
    superlinear: bool
    sample_param: str | None
    thresholds: tuple[str, ...]

    def __post_init__(self) -> None:
        matched = _ID.fullmatch(self.id) if isinstance(self.id, str) else None
        if matched is None or matched.group(1) not in AREAS:
            raise RegistryError(f"Technique id {self.id!r} is not of the form <area>.<name> with a known area")
        area = matched.group(1)
        for flag in ("default_enabled", "implemented", "superlinear"):
            if not isinstance(getattr(self, flag), bool):
                raise RegistryError(f"Technique {self.id!r}: {flag} must be a bool")
        for listing in ("prerequisites", "thresholds"):
            names = getattr(self, listing)
            # A bare string here would be read character by character.
            if not isinstance(names, tuple) or not all(isinstance(name, str) and name for name in names):
                raise RegistryError(f"Technique {self.id!r}: {listing} must be a tuple of names")
            if len(set(names)) != len(names):
                raise RegistryError(f"Technique {self.id!r}: {listing} names an entry twice")
        if self.area != area:
            raise RegistryError(f"Technique {self.id!r} is registered under area {self.area!r}")
        if self.tier not in TIERS:
            raise RegistryError(f"Technique {self.id!r} has unknown tier {self.tier!r}")
        if self.default_enabled != self.implemented:
            raise RegistryError(f"Technique {self.id!r}: the default state is enabled exactly when it is implemented")
        if self.superlinear and (
            not isinstance(self.sample_param, str) or _SAMPLE_PARAM.fullmatch(self.sample_param) is None
        ):
            raise RegistryError(f"super-linear Technique {self.id!r} must name its sample.* Resource_Parameter")
        if not self.superlinear and self.sample_param is not None:
            raise RegistryError(f"Technique {self.id!r} names a sample parameter but is not declared super-linear")
        if self.id in self.prerequisites:
            raise RegistryError(f"Technique {self.id!r} lists itself as a prerequisite")


def technique(
    id: str,
    tier: Tier,
    *,
    implemented: bool = False,
    prerequisites: tuple[str, ...] = (),
    sample_param: str | None = None,
    thresholds: tuple[str, ...] = (),
) -> TechniqueSpec:
    """Build an entry: the area is the id's prefix, the default state follows
    ``implemented``, and naming a sample parameter declares the Technique super-linear."""
    return TechniqueSpec(
        id=id,
        area=id.partition(".")[0],
        tier=tier,
        default_enabled=implemented,
        implemented=implemented,
        prerequisites=prerequisites,
        superlinear=sample_param is not None,
        sample_param=sample_param,
        thresholds=thresholds,
    )


def build_registry(specs: Iterable[TechniqueSpec]) -> Mapping[str, TechniqueSpec]:
    """Index the entries by id, in the order given.

    Raises ``RegistryError`` when two entries share an id or a prerequisite
    names an id that is not among the entries.
    """
    registry: dict[str, TechniqueSpec] = {}
    for spec in specs:
        if spec.id in registry:
            raise RegistryError(f"Technique id {spec.id!r} is registered twice")
        registry[spec.id] = spec
    for spec in registry.values():
        for prerequisite in spec.prerequisites:
            if prerequisite not in registry:
                raise RegistryError(f"Technique {spec.id!r} requires unregistered Technique {prerequisite!r}")
    return MappingProxyType(registry)


# The 35 Techniques of Table 1, in the table's area order.
_ENTRIES: tuple[TechniqueSpec, ...] = (
    # Variant discovery
    technique("variants.minhash_lsh", "must"),
    technique("variants.dbscan", "must", sample_param="sample.dbscan"),
    technique("variants.hdbscan", "must", sample_param="sample.hdbscan"),
    technique("variants.bernoulli_mixture", "must"),
    # Field groups
    technique("groups.fpgrowth_slim", "should", sample_param="sample.fpgrowth"),
    technique("groups.bmf", "could", sample_param="sample.bmf"),
    # Structure
    # Hybrid partitioning is defined purely as an MDL comparison (4.5), hence the one prerequisite.
    technique("structure.hybrid_record_map", "should", prerequisites=("decide.mdl",)),
    technique("structure.shared_defs", "should"),
    technique("structure.recursion", "should"),
    technique("structure.array_grammar", "could"),
    # Inter-field rules
    technique("rules.cooccurrence", "must"),
    technique("rules.decision_trees", "should", sample_param="sample.trees"),
    technique("rules.exclusion", "should"),
    technique("rules.keys", "could"),
    technique("rules.fd_ind", "could", sample_param="sample.fd"),
    # Values
    technique("values.latent_type", "must"),
    technique("values.format", "must"),
    technique("values.semantic_type", "could"),
    technique("values.pattern", "should", sample_param="sample.patterns"),
    technique("values.enum_estimation", "must"),
    technique("values.bounds", "must"),
    # Robustness
    technique("robust.isolation_forest", "should"),
    technique("robust.lof", "should", sample_param="sample.lof"),
    technique("robust.mdl_exceptions", "should"),
    technique("robust.change_point", "could", sample_param="sample.changepoint"),
    # Decisions
    technique("decide.mdl", "must"),
    technique("decide.dm_record_map", "must"),
    technique("decide.dm_closed_record", "must"),
    technique("decide.dm_tuple_list", "must"),
    technique("decide.dm_closed_enum", "must"),
    technique("decide.dm_merge_split", "must"),
    technique("decide.weak_supervision", "should"),
    # Corpus
    technique("corpus.name_suggest", "should"),
    technique("corpus.cf_suggest", "could"),
    technique("corpus.nearest_schema", "should"),
)

TECHNIQUES: Mapping[str, TechniqueSpec] = build_registry(_ENTRIES)
"""Every registered Technique by id, in registration order. A duplicate id fails here, at import."""


def technique_ids() -> tuple[str, ...]:
    """The registered ids in registration order."""
    return tuple(TECHNIQUES)


def get(technique_id: str) -> TechniqueSpec:
    """The entry registered under ``technique_id``; ``KeyError`` when there is none."""
    return TECHNIQUES[technique_id]


def sample_params() -> tuple[str, ...]:
    """The sample-size Resource_Parameters the super-linear Techniques name, in registration order."""
    return tuple(spec.sample_param for spec in TECHNIQUES.values() if spec.sample_param is not None)


# --- Decision_Point table (sub-task 12.2) -----------------------------------
# DecisionPointSpec, the table of Decision_Point kinds with their serving
# Techniques and Fallback_Behaviors, serves(), rank(), and describe() go here.
# Nothing of it is written yet.
