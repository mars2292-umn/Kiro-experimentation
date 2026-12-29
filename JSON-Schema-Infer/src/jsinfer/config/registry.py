"""The single Technique registry (Requirement 28.1).

Every Technique of Table 1 of the requirements is registered here under its
own id, from the start, as unimplemented. The task that builds a Technique
changes its entry to ``implemented=True`` and lists the Learned_Thresholds it
reads; nothing else in the package declares a Technique.

An entry also declares whether the Technique's cost grows faster than
linearly in its Observations and, if so, which ``sample.*``
Resource_Parameter bounds its input (Requirement 29.8).

The Decision_Point table follows the Technique table (Requirement 28.3). It
is the one place that says which Techniques serve a Decision_Point kind, in
which priority order, and what the kind's Fallback_Behavior is; a Technique's
served kinds and its rank in each are derived from it, never declared twice.
"""

from __future__ import annotations

import re
from collections.abc import Callable, Iterable, Mapping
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
    technique("variants.minhash_lsh", "must", implemented=True, thresholds=("lsh.keyset_jaccard",)),
    technique("variants.dbscan", "must", implemented=True, sample_param="sample.dbscan", thresholds=("dbscan.eps", "dbscan.min_samples")),
    technique("variants.hdbscan", "must", implemented=True, sample_param="sample.hdbscan", thresholds=("hdbscan.min_cluster_size",)),
    technique("variants.bernoulli_mixture", "must", implemented=True),
    # Field groups
    technique("groups.fpgrowth_slim", "should", implemented=True, sample_param="sample.fpgrowth"),
    technique("groups.bmf", "could", implemented=True, sample_param="sample.bmf"),
    # Structure
    # Hybrid partitioning is defined purely as an MDL comparison (4.5), hence the one prerequisite.
    technique("structure.hybrid_record_map", "should", prerequisites=("decide.mdl",), implemented=True),
    technique("structure.shared_defs", "should", implemented=True),
    technique("structure.recursion", "should", implemented=True),
    technique("structure.array_grammar", "could", implemented=True),
    # Inter-field rules
    technique("rules.cooccurrence", "must", implemented=True, thresholds=("cooccur.min_confidence", "cooccur.min_support")),
    technique("rules.decision_trees", "should", implemented=True, sample_param="sample.trees", thresholds=("tagged.branch_support",)),
    technique("rules.exclusion", "should", implemented=True, thresholds=("exclusion.min_confidence",)),
    technique("rules.keys", "could", implemented=True, thresholds=("keys.min_confidence",)),
    technique("rules.fd_ind", "could", implemented=True, sample_param="sample.fd", thresholds=("fd.min_confidence", "ind.min_confidence")),
    # Values
    technique("values.latent_type", "must", implemented=True),
    technique("values.format", "must", implemented=True),
    technique("values.semantic_type", "could", implemented=True, thresholds=("semantic.min_probability",)),
    technique("values.pattern", "should", implemented=True, sample_param="sample.patterns"),
    technique("values.enum_estimation", "must", implemented=True),
    technique("values.bounds", "must", implemented=True),
    # Robustness
    technique("robust.isolation_forest", "should", implemented=True, thresholds=("iforest.score",)),
    technique("robust.lof", "should", sample_param="sample.lof", implemented=True, thresholds=("lof.n_neighbors", "lof.score")),
    technique("robust.mdl_exceptions", "should", implemented=True),
    technique("robust.change_point", "could", sample_param="sample.changepoint"),
    # Decisions
    technique("decide.mdl", "must", implemented=True),
    technique("decide.dm_record_map", "must", implemented=True),
    technique("decide.dm_closed_record", "must", implemented=True),
    technique("decide.dm_tuple_list", "must", implemented=True),
    technique("decide.dm_closed_enum", "must", implemented=True),
    technique("decide.dm_merge_split", "must", implemented=True),
    technique("decide.weak_supervision", "should", implemented=True),
    # Corpus
    technique("corpus.name_suggest", "should", implemented=True, thresholds=("corpus.suggest_min_confidence",)),
    technique("corpus.cf_suggest", "could", implemented=True, thresholds=("corpus.suggest_min_confidence",)),
    technique("corpus.nearest_schema", "should", implemented=True),
)

TECHNIQUES: Mapping[str, TechniqueSpec] = build_registry(_ENTRIES)
"""Every registered Technique by id, in registration order. A duplicate id fails here, at import."""


def technique_ids() -> tuple[str, ...]:
    """The registered ids in registration order."""
    return tuple(TECHNIQUES)


def requiring(technique_id: str) -> tuple[str, ...]:
    """The Techniques that cannot be enabled while ``technique_id`` is disabled, directly or through another, sorted (28.8)."""
    found: set[str] = set()
    waiting = [technique_id]
    while waiting:
        needed = waiting.pop()
        for spec in TECHNIQUES.values():
            if needed in spec.prerequisites and spec.id not in found:
                found.add(spec.id)
                waiting.append(spec.id)
    return tuple(sorted(found))


def get(technique_id: str) -> TechniqueSpec:
    """The entry registered under ``technique_id``; ``KeyError`` when there is none."""
    return TECHNIQUES[technique_id]


def sample_params() -> tuple[str, ...]:
    """The sample-size Resource_Parameters the super-linear Techniques name, in registration order."""
    return tuple(spec.sample_param for spec in TECHNIQUES.values() if spec.sample_param is not None)


# --- Decision_Point table (sub-task 12.2) -----------------------------------

Outcome = str
"""What a Fallback_Behavior returns: the name of the constant outcome it stands for."""

TIE_RULES: tuple[str, ...] = (
    "record",
    "list",
    "plain_array",
    "no_pattern_then_fewer_subpatterns",
    "open",
    "nearest_observed_extreme",
    "smallest_name",
    "widening",
    "inline",
)
"""The names of the description-length tie rules a requirement mandates.

This module holds the names only; the DecisionEngine implements the function
behind each one and applies it before its generic tie chain.
"""

_KIND = re.compile(_NAME)


@dataclass(frozen=True)
class DecisionPointSpec:
    """One Decision_Point kind.

    ``serving`` lists the Technique ids that serve the kind, in priority
    order. ``fallback`` is the kind's one Fallback_Behavior: it returns a
    constant outcome and invokes no Technique, and ``fallback_doc`` describes
    it in words. ``tie_rule`` names the description-length tie rule a
    requirement mandates for the kind, if any. ``gates`` holds pairs
    ``(technique, gate)``: the serving Technique serves the kind only while
    the gate Technique is enabled as well. ``always_mdl`` marks a kind whose
    requirement selects by description length whatever the state of
    ``decide.mdl``: the DecisionEngine's MDL step always runs for it.
    ``cutoff_selects`` marks a kind whose requirement selects a Technique's
    candidate when it lowers the description length *or* passes the
    Technique's own cut-off: where the MDL step selects an outcome of the
    analyzer's own, a Technique's candidate that carries a cut-off is
    selected by that cut-off. ``cutoff_only`` marks a kind whose requirement
    selects by the Technique's own cut-off and by nothing else (12.6): the
    MDL step never runs for it, and a candidate offered there has passed its
    cut-off.
    """

    kind: str
    serving: tuple[str, ...]
    fallback_doc: str
    fallback: Callable[..., Outcome]
    tie_rule: str | None = None
    gates: tuple[tuple[str, str], ...] = ()
    always_mdl: bool = False
    cutoff_selects: bool = False
    cutoff_only: bool = False

    def __post_init__(self) -> None:
        if not isinstance(self.always_mdl, bool):
            raise RegistryError(f"Decision_Point {self.kind!r}: always_mdl must be a bool")
        if self.cutoff_only and (self.always_mdl or self.cutoff_selects):
            raise RegistryError(f"Decision_Point {self.kind!r}: a kind selected by a cut-off alone compares no description lengths")
        if not isinstance(self.kind, str) or _KIND.fullmatch(self.kind) is None:
            raise RegistryError(f"Decision_Point kind {self.kind!r} is not a lower-case name")
        # A bare string here would be read character by character.
        if not isinstance(self.serving, tuple) or not all(isinstance(name, str) and name for name in self.serving):
            raise RegistryError(f"Decision_Point {self.kind!r}: serving must be a tuple of Technique ids")
        if not self.serving:
            raise RegistryError(f"Decision_Point {self.kind!r} is served by no Technique")
        if len(set(self.serving)) != len(self.serving):
            raise RegistryError(f"Decision_Point {self.kind!r}: serving names a Technique twice")
        if not callable(self.fallback):
            raise RegistryError(f"Decision_Point {self.kind!r} has no Fallback_Behavior function")
        if not isinstance(self.fallback_doc, str) or not self.fallback_doc.strip():
            raise RegistryError(f"Decision_Point {self.kind!r}: the Fallback_Behavior is not described")
        if self.tie_rule is not None and self.tie_rule not in TIE_RULES:
            raise RegistryError(f"Decision_Point {self.kind!r} names unknown tie rule {self.tie_rule!r}")
        if not isinstance(self.gates, tuple) or not all(
            isinstance(pair, tuple) and len(pair) == 2 and all(isinstance(name, str) for name in pair)
            for pair in self.gates
        ):
            raise RegistryError(f"Decision_Point {self.kind!r}: gates must be a tuple of (technique, gate) pairs")
        gated = [served for served, _ in self.gates]
        if len(set(gated)) != len(gated):
            raise RegistryError(f"Decision_Point {self.kind!r}: a Technique has two serving gates")
        for served, gate in self.gates:
            if served not in self.serving:
                raise RegistryError(f"Decision_Point {self.kind!r}: gated Technique {served!r} does not serve it")
            if served == gate:
                raise RegistryError(f"Decision_Point {self.kind!r}: Technique {served!r} is its own serving gate")


def constant(outcome: Outcome) -> Callable[..., Outcome]:
    """A Fallback_Behavior function: it returns ``outcome`` whatever view it is given."""

    def fallback(view: object = None) -> Outcome:
        return outcome

    fallback.__name__ = fallback.__qualname__ = f"fallback_{outcome}"
    return fallback


def build_decision_points(
    specs: Iterable[DecisionPointSpec], techniques: Mapping[str, TechniqueSpec]
) -> Mapping[str, DecisionPointSpec]:
    """Index the Decision_Point kinds by name, in the order given.

    Raises ``RegistryError`` when a kind is registered twice or an entry names
    a Technique, as server or as serving gate, that ``techniques`` does not hold.
    """
    table: dict[str, DecisionPointSpec] = {}
    for spec in specs:
        if spec.kind in table:
            raise RegistryError(f"Decision_Point kind {spec.kind!r} is registered twice")
        for technique_id in spec.serving:
            if technique_id not in techniques:
                raise RegistryError(
                    f"Decision_Point {spec.kind!r}: serving Technique {technique_id!r} is not registered"
                )
        for _, gate in spec.gates:
            if gate not in techniques:
                raise RegistryError(f"Decision_Point {spec.kind!r}: gate Technique {gate!r} is not registered")
        table[spec.kind] = spec
    return MappingProxyType(table)


# The Decision_Point kinds, in the order of the design's table.
_DECISION_POINTS: tuple[DecisionPointSpec, ...] = (
    DecisionPointSpec(
        kind="record_or_map",
        serving=("decide.dm_record_map", "decide.mdl"),
        fallback_doc="Record",
        fallback=constant("record"),
        tie_rule="record",
    ),
    DecisionPointSpec(
        kind="record_map_partition",
        serving=("structure.hybrid_record_map",),
        fallback_doc="no partition",
        fallback=constant("no_partition"),
    ),
    DecisionPointSpec(
        kind="closed_or_open_record",
        serving=("decide.dm_closed_record", "decide.mdl"),
        fallback_doc="open",
        fallback=constant("open"),
    ),
    DecisionPointSpec(
        kind="variant_grouping",
        serving=("variants.minhash_lsh", "variants.dbscan", "variants.hdbscan", "variants.bernoulli_mixture"),
        fallback_doc="one Variant",
        fallback=constant("one_variant"),
    ),
    DecisionPointSpec(
        kind="merge_or_split",
        serving=("decide.dm_merge_split", "decide.mdl"),
        fallback_doc="split (keep separate)",
        fallback=constant("split"),
    ),
    DecisionPointSpec(
        kind="field_groups",
        serving=("groups.fpgrowth_slim", "groups.bmf"),
        fallback_doc="none (no Field_Groups)",
        fallback=constant("none"),
    ),
    DecisionPointSpec(
        kind="tuple_or_list",
        serving=("decide.dm_tuple_list", "decide.mdl"),
        fallback_doc="List",
        fallback=constant("list"),
        tie_rule="list",
    ),
    DecisionPointSpec(
        kind="array_pattern",
        serving=("structure.array_grammar",),
        fallback_doc="the plain List or Tuple schema",
        fallback=constant("plain_array"),
        tie_rule="plain_array",
        always_mdl=True,  # 7.8 names no toggle: the two schemas are compared in bits whatever the state of `decide.mdl`
    ),
    DecisionPointSpec(
        kind="shared_definition",
        serving=("structure.shared_defs", "structure.recursion"),
        fallback_doc="inline",
        fallback=constant("inline"),
        # Extraction is defined by description length alone (8.1, 8.2), and equal lengths leave the subschema inline (8.6).
        tie_rule="inline",
        always_mdl=True,
    ),
    DecisionPointSpec(
        kind="cooccurrence_rule",
        serving=("rules.cooccurrence",),
        fallback_doc="none (no rules)",
        fallback=constant("none"),
    ),
    DecisionPointSpec(
        kind="discriminator",
        serving=("rules.decision_trees",),
        fallback_doc="none",
        fallback=constant("none"),
        tie_rule="smallest_name",
        always_mdl=True,
    ),
    DecisionPointSpec(
        kind="exclusion_rule",
        serving=("rules.exclusion",),
        fallback_doc="none",
        fallback=constant("none"),
        always_mdl=True,
        cutoff_selects=True,
    ),
    DecisionPointSpec(
        kind="key",
        serving=("rules.keys",),
        fallback_doc="none",
        fallback=constant("none"),
        cutoff_only=True,
    ),
    DecisionPointSpec(
        kind="reference",
        serving=("rules.fd_ind",),
        fallback_doc="none",
        fallback=constant("none"),
        cutoff_only=True,
    ),
    DecisionPointSpec(
        kind="fd",
        serving=("rules.fd_ind",),
        fallback_doc="none",
        fallback=constant("none"),
        cutoff_only=True,
    ),
    DecisionPointSpec(
        kind="string_constraint",
        serving=(
            "values.latent_type",
            "values.format",
            "values.semantic_type",
            "corpus.name_suggest",
            "corpus.cf_suggest",
            "values.pattern",
        ),
        fallback_doc="none (no Format or Pattern)",
        fallback=constant("none"),
        tie_rule="no_pattern_then_fewer_subpatterns",
        always_mdl=True,
    ),
    DecisionPointSpec(
        kind="closed_or_open_enum",
        serving=("decide.dm_closed_enum", "values.enum_estimation"),
        fallback_doc="open",
        fallback=constant("open"),
        tie_rule="open",
        always_mdl=True,
        # The Decision_Model judges the estimate's candidates, so it has nothing to judge without it (15.7).
        gates=(("decide.dm_closed_enum", "values.enum_estimation"),),
    ),
    DecisionPointSpec(
        kind="bound",
        serving=("values.bounds",),
        fallback_doc="omit",
        fallback=constant("omit"),
        tie_rule="nearest_observed_extreme",
        always_mdl=True,
    ),
    DecisionPointSpec(
        kind="document_outlier",
        serving=("robust.isolation_forest", "robust.lof"),
        fallback_doc="not flagged",
        fallback=constant("not_flagged"),
    ),
    DecisionPointSpec(
        kind="value_exception",
        serving=("robust.mdl_exceptions",),
        fallback_doc="widen",
        fallback=constant("widen"),
        tie_rule="widening",
    ),
    DecisionPointSpec(
        kind="version_split",
        serving=("robust.change_point",),
        fallback_doc="single schema",
        fallback=constant("single_schema"),
    ),
    DecisionPointSpec(
        kind="suggestion",
        serving=("corpus.name_suggest", "corpus.cf_suggest"),
        fallback_doc="none (no suggestion)",
        fallback=constant("none"),
    ),
    DecisionPointSpec(
        kind="relaxation",
        serving=("decide.mdl",),
        fallback_doc="the documented candidate order, least widening first",
        fallback=constant("candidate_order"),
    ),
    DecisionPointSpec(
        kind="judgment_model",
        serving=("decide.weak_supervision",),
        fallback_doc="the Decision_Model trained on synthetic examples only",
        fallback=constant("synthetic_only"),
    ),
)

DECISION_POINTS: Mapping[str, DecisionPointSpec] = build_decision_points(_DECISION_POINTS, TECHNIQUES)
"""Every Decision_Point kind by name, in table order. An unregistered serving id fails here, at import."""


def decision_point_kinds() -> tuple[str, ...]:
    """The Decision_Point kinds in table order."""
    return tuple(DECISION_POINTS)


def decision_point(kind: str) -> DecisionPointSpec:
    """The entry of ``kind``; ``KeyError`` when there is none."""
    return DECISION_POINTS[kind]


def serves(technique_id: str) -> tuple[str, ...]:
    """The Decision_Point kinds the Technique serves, in table order; ``KeyError`` for an unregistered id."""
    get(technique_id)
    return tuple(kind for kind, spec in DECISION_POINTS.items() if technique_id in spec.serving)


def rank(technique_id: str, kind: str) -> int:
    """The Technique's place in the priority order of ``kind``, 1 for the first.

    Raises ``KeyError`` when the id or the kind is not registered or the
    Technique does not serve the kind.
    """
    get(technique_id)
    serving = DECISION_POINTS[kind].serving
    if technique_id not in serving:
        raise KeyError(f"Technique {technique_id!r} does not serve Decision_Point {kind!r}")
    return serving.index(technique_id) + 1


def serving_gate(technique_id: str, kind: str) -> str | None:
    """The Technique that must also be enabled for ``technique_id`` to serve ``kind``, or ``None``."""
    rank(technique_id, kind)
    return dict(DECISION_POINTS[kind].gates).get(technique_id)


@dataclass(frozen=True)
class ServedPoint:
    """One Decision_Point kind as a Technique serves it: its rank there and the kind's Fallback_Behavior."""

    kind: str
    rank: int
    fallback_doc: str


@dataclass(frozen=True)
class TechniqueDescription:
    """What the registry records about one Technique (Requirement 28.1)."""

    id: str
    default_enabled: bool
    served: tuple[ServedPoint, ...]
    prerequisites: tuple[str, ...]


def describe() -> tuple[TechniqueDescription, ...]:
    """One description per registered Technique, in registration order."""
    return tuple(
        TechniqueDescription(
            id=spec.id,
            default_enabled=spec.default_enabled,
            served=tuple(
                ServedPoint(kind=kind, rank=rank(spec.id, kind), fallback_doc=DECISION_POINTS[kind].fallback_doc)
                for kind in serves(spec.id)
            ),
            prerequisites=spec.prerequisites,
        )
        for spec in TECHNIQUES.values()
    )
