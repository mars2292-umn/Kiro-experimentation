"""Resource_Parameters: the one table of numeric settings that bound cost, and the reader that lists what a run used.

A Resource_Parameter bounds how much work a component does (a chunk size, a
sample size, an iteration cap). It is never learned and never decides what a
schema says beyond what its bound implies. Every such number is registered
here with its type, its range and its default, and a component gets a value
only through a ``ResourceReader``; reading a name that is not registered
raises ``KeyError``, so no component can use an unregistered numeric setting
(Requirement 29.11).

``ResourceReader.read`` also lists the read in the Inference_Report, with the
value and where it came from (the default, the configuration file, or a
flag), once per run however often it is read (20.5). A component calls
``read`` only when the Technique or stage that needs the parameter runs, so
the report lists what the run used.

A ``SettingSpec`` describes one parameter on its own. A rule that relates two
parameters is a cross-setting check of the Run_Configuration.
"""

from __future__ import annotations

import math
import os
from dataclasses import dataclass
from typing import Any, Final, Protocol

from jsinfer.config import registry

WORKERS: Final = "workers"
CHUNK_SIZE: Final = "ingest.chunk_size"
MINHASH_PERM: Final = "minhash.perm"
LSH_BANDS: Final = "lsh.bands"
MAX_COMPONENTS: Final = "variants.max_components"
EM_MAX_ITER: Final = "variants.em_max_iter"
EM_TOL: Final = "variants.em_tol"
MAX_PASSES: Final = "soundness.max_passes"
MAX_REJECTIONS: Final = "certify.max_rejections"
SUBSCHEMA_COMPARISONS: Final = "subschema.comparisons"
SUBSCHEMA_SAMPLES: Final = "subschema.samples"
OUTLIERS_HASH_DIMS: Final = "outliers.hash_dims"
IFOREST_N_ESTIMATORS: Final = "iforest.n_estimators"
EXCEPTIONS_MAX_FORMS: Final = "exceptions.max_forms"
EXCEPTIONS_MAX_SHARE: Final = "exceptions.max_share"
SYNTH_COLLECTIONS: Final = "synth.collections_per_schema"
SYNTH_DOC_ATTEMPTS: Final = "synth.doc_attempts"
SYNTH_MAX_DEPTH: Final = "synth.max_depth"
SYNTH_MAX_NODES: Final = "synth.max_nodes"
SYNTH_MAX_SCHEMA_NODES: Final = "synth.max_schema_nodes"
ECE_BINS: Final = "ece.bins"
DS_MAX_ITER: Final = "ds.max_iter"
DS_TOL: Final = "ds.tol"
TRAIN_MAX_SCHEMAS: Final = "train.max_schemas"
TRAIN_GRID_STEPS: Final = "train.grid_steps"
SPLIT_TRAIN: Final = "split.train"
SPLIT_VAL: Final = "split.val"
SPLIT_HELDOUT: Final = "split.heldout"
SPLIT_MAX_CUTOFF: Final = "split.max_cutoff"
NEAREST_MAX_PATHS: Final = "nearest.max_paths"
NEAREST_REF_DEPTH: Final = "nearest.ref_depth"
NEAREST_NEXT: Final = "nearest.next"
RUN_TIMEOUT_S: Final = "bench.run_timeout_s"
BOOTSTRAP_RESAMPLES: Final = "bootstrap.resamples"
BENCH_SYNTH_ATTEMPTS: Final = "bench.synth_attempts"
MUTATION_TARGET: Final = "mutation.target"
MUTATION_ATTEMPTS: Final = "mutation.attempts"
MUTATION_SITE_LIMIT: Final = "mutation.site_limit"
CERTIFY_MAX_DOCUMENTS: Final = "bench.certify_max_documents"
PATTERNS_MAX_ALTERNATIVES: Final = "patterns.max_alternatives"
PATTERNS_ATTEMPT_BUDGET: Final = "patterns.attempt_budget"
FPGROWTH_MIN_SUPPORT: Final = "fpgrowth.min_support"
FPGROWTH_MAX_ITEMSETS: Final = "fpgrowth.max_itemsets"
TREES_MAX_DEPTH: Final = "trees.max_depth"
TREES_MAX_VALUES: Final = "trees.max_values"
EXCLUSION_MAX_MEMBERS: Final = "exclusion.max_members"
EXCLUSION_MAX_CLIQUES: Final = "exclusion.max_cliques"
HYBRID_MAX_FIELDS: Final = "hybrid.max_fields"
SHARED_DEFS_MAX_SITES: Final = "shared_defs.max_sites"
SHARED_DEFS_MAX_ROUNDS: Final = "shared_defs.max_rounds"
SHARED_DEFS_MAX_MERGES: Final = "shared_defs.max_merges"


@dataclass(frozen=True)
class SettingSpec:
    """One numeric setting: its name, its type (``int`` or ``float``), its inclusive range, and its default.

    A bound of the range that is ``None`` is open.
    """

    name: str
    type: type
    range: tuple[float | None, float | None]
    default: int | float

    def __post_init__(self) -> None:
        if self.type not in (int, float):
            raise ValueError(f"Resource_Parameter {self.name!r}: the type is int or float")
        problem = self.problem(self.default)
        if problem is not None:
            raise ValueError(f"Resource_Parameter {self.name!r}: the default {problem}")

    def accepted(self) -> str:
        """The accepted values in words, for an error message."""
        kind = "an integer" if self.type is int else "a number"
        low, high = self.range
        if low is not None and high is not None:
            return f"{kind} from {low} to {high}"
        if low is not None:
            return f"{kind} >= {low}"
        return f"{kind} <= {high}" if high is not None else kind

    def problem(self, value: Any) -> str | None:
        """Why ``value`` is not a value of this setting, or None when it is one."""
        number = isinstance(value, int | float) and not isinstance(value, bool)
        if not number or (self.type is int and not isinstance(value, int)) or not math.isfinite(value):
            return f"is {value!r}, not {self.accepted()}"
        low, high = self.range
        if (low is not None and value < low) or (high is not None and value > high):
            return f"is {value!r}, outside the accepted range: {self.accepted()}"
        return None


RESOURCES: dict[str, SettingSpec] = {}
"""Every registered Resource_Parameter by name."""

# A setting name a Resource_Parameter may not take: these prefixes and names belong to the other settings.
_RESERVED_PREFIXES: Final = ("input.", "output.", "corpus.", "techniques.", "run.", "resources.")
_RESERVED_NAMES: Final = ("seed", "model_bundle")


def register(spec: SettingSpec) -> SettingSpec:
    """Add a Resource_Parameter to the table. A component's task registers the parameters the component reads."""
    if spec.name in RESOURCES:
        raise ValueError(f"Resource_Parameter {spec.name!r} is registered twice")
    if spec.name in _RESERVED_NAMES or spec.name.startswith(_RESERVED_PREFIXES):
        raise ValueError(f"{spec.name!r} is the name of another setting, not of a Resource_Parameter")
    RESOURCES[spec.name] = spec
    return spec


def _count(name: str, default: int) -> SettingSpec:
    return register(SettingSpec(name, int, (1, None), default))


_count(WORKERS, os.cpu_count() or 1)
_count(CHUNK_SIZE, 2_000)
# The sample sizes of the super-linear Techniques. The unit is the Technique's own: signatures for DBSCAN and
# HDBSCAN, documents for LOF, objects for FP-growth, distinct values for pattern induction.
_SAMPLE_DEFAULTS: Final = {
    "sample.dbscan": 5_000, "sample.hdbscan": 5_000, "sample.lof": 20_000, "sample.fpgrowth": 50_000, "sample.bmf": 20_000,
    "sample.trees": 50_000, "sample.fd": 100_000, "sample.patterns": 20_000, "sample.changepoint": 20_000,
}  # fmt: skip
for _name in registry.sample_params():
    _count(_name, _SAMPLE_DEFAULTS[_name])
# Variant grouping. The bands of the LSH index divide the MinHash permutations: a cross-setting check of the
# Run_Configuration. The Bernoulli mixture tries 1 to `variants.max_components` components, each fitted by at
# most `variants.em_max_iter` EM iterations, stopped when the log-likelihood gains less than `variants.em_tol`.
_count(MINHASH_PERM, 128)
_count(LSH_BANDS, 32)
_count(MAX_COMPONENTS, 10)
_count(EM_MAX_ITER, 100)
# A positive number: the range is inclusive, so its lower end is the smallest tolerance accepted.
register(SettingSpec(EM_TOL, float, (1e-12, None), 1e-6))
# Pattern induction: the most sub-patterns of an induced Pattern, and the candidate Patterns evaluated at one Path.
_count(PATTERNS_MAX_ALTERNATIVES, 4)
_count(PATTERNS_ATTEMPT_BUDGET, 200)
# Field_Groups: the objects of a Variant that hold a key set for it to be frequent, and the frequent key sets kept.
_count(FPGROWTH_MIN_SUPPORT, 2)
_count(FPGROWTH_MAX_ITEMSETS, 2_000)
# The decision trees of the Discriminator search: the splits on the way to a leaf, and the values of a feature that may be tested.
_count(TREES_MAX_DEPTH, 4)
_count(TREES_MAX_VALUES, 32)
# Exclusion mining: the members that take part (the most frequent ones) and the maximal sets that are reported. The maximal
# cliques of the never-co-occur graph are exponential in the members.
_count(EXCLUSION_MAX_MEMBERS, 64)
_count(EXCLUSION_MAX_CLIQUES, 2_000)
# Shared_Definitions: the sites of one candidate subschema that are replaced, the rounds of equivalence extraction (each
# indexes the model again, so that a subschema holding an extracted one can be extracted in turn), and the cross-Path
# merges made in one model.
_count(SHARED_DEFS_MAX_SITES, 64)
# The hybrid Record/Map partition: how many of the most frequent keys are tried as the Record fields (j = 1 … this many).
_count(HYBRID_MAX_FIELDS, 64)
_count(SHARED_DEFS_MAX_ROUNDS, 32)
_count(SHARED_DEFS_MAX_MERGES, 16)
# The soundness stage: how many validation passes may be made before failing Constraints are removed instead of relaxed.
_count(MAX_PASSES, 5)
# The Outlier_Detector (17): the buckets the key paths and types of a document are hashed into, the trees of the
# Isolation Forest, and the most structural forms of one Path that are judged as exceptions (the rarest ones). The
# last is the largest share of the values of a Path that one candidate may set aside: description length alone
# sets aside whatever is too rare to pay for its own schema, which in a small collection is a tenth of the values.
_count(OUTLIERS_HASH_DIMS, 256)
_count(IFOREST_N_ESTIMATORS, 200)
_count(EXCEPTIONS_MAX_FORMS, 16)
register(SettingSpec(EXCEPTIONS_MAX_SHARE, float, (1e-9, 0.5), 0.01))
# How many rejected documents the check of a Certificate reports.
_count(MAX_REJECTIONS, 20)
# One direction of the Subschema_Checker: the questions the Kernel's inclusion check asks, and the values proposed as
# counterexamples when it does not show the inclusion.
_count(SUBSCHEMA_COMPARISONS, 10_000)
_count(SUBSCHEMA_SAMPLES, 2_000)
# The Synthetic_Generator: the Document_Collections made of each schema; the candidates tried for one document; the
# recursive references followed on the way to a value; the values after which a document gets no optional ones; and
# the values, those of rejected candidates included, after which a schema is given up.
_count(SYNTH_COLLECTIONS, 3)
_count(SYNTH_DOC_ATTEMPTS, 50)
_count(SYNTH_MAX_DEPTH, 6)
_count(SYNTH_MAX_NODES, 2_000)
_count(SYNTH_MAX_SCHEMA_NODES, 200_000)
# The confidence bins of the expected calibration error the training manifest records.
_count(ECE_BINS, 15)
# The Dawid-Skene label model of weak supervision: the most EM iterations, and the change of the log-likelihood at or
# below which it stops. A tolerance is above 0.
_count(DS_MAX_ITER, 100)
register(SettingSpec(DS_TOL, float, (1e-15, None), 1e-6))
# The training-split and validation-split schemas one training run uses, together.
_count(TRAIN_MAX_SCHEMAS, 2_000)
# The steps between the quantiles tried when a Learned_Threshold is fitted: one value more, and both ends of its range.
_count(TRAIN_GRID_STEPS, 32)
# The shares of the Schema_Split. They have no range here: the step that assigns the splits checks them together and
# reports the offending values (30.10). The near-duplicate cut-off is at most `split.max_cutoff`, whatever is selected.
register(SettingSpec(SPLIT_TRAIN, float, (None, None), 0.70))
register(SettingSpec(SPLIT_VAL, float, (None, None), 0.10))
register(SettingSpec(SPLIT_HELDOUT, float, (None, None), 0.20))
register(SettingSpec(SPLIT_MAX_CUTOFF, float, (1e-6, 1.0), 0.9))
# The normalized Path set of a schema: the Paths after which no new one is opened, and the length of the longest Path
# at which a `$ref` is followed.
_count(NEAREST_MAX_PATHS, 20_000)
register(SettingSpec(NEAREST_REF_DEPTH, int, (0, None), 8))
# The schemas listed after the Nearest_Known_Schema (25.2).
register(SettingSpec(NEAREST_NEXT, int, (0, None), 5))
# The Evaluation_Harness: the seconds one system run may take; the bootstrap resamples; the documents generated for a
# Held_Out_Schema before it is excluded; the Negative_Documents kept and the candidates tried per mutated schema; the
# sites per operator and schema; and the largest collection whose run is certified, where 0 means no limit.
register(SettingSpec(RUN_TIMEOUT_S, float, (1e-3, None), 1_800))
_count(BOOTSTRAP_RESAMPLES, 2_000)
_count(BENCH_SYNTH_ATTEMPTS, 20_000)
_count(MUTATION_TARGET, 5)
_count(MUTATION_ATTEMPTS, 50)
_count(MUTATION_SITE_LIMIT, 20)
register(SettingSpec(CERTIFY_MAX_DOCUMENTS, int, (0, None), 0))


def spec(name: str) -> SettingSpec:
    """The registered Resource_Parameter ``name``; ``KeyError`` when there is none."""
    if name not in RESOURCES:
        raise KeyError(f"{name!r} is not a registered Resource_Parameter")
    return RESOURCES[name]


def defaults() -> dict[str, int | float]:
    """The default of every registered Resource_Parameter, by name in code-point order."""
    return {name: RESOURCES[name].default for name in sorted(RESOURCES)}


class _Config(Protocol):
    workers: int
    resources: Any
    provenance_of: Any


class _Report(Protocol):
    def resource_read(self, name: str, value: Any, origin: str) -> None: ...


class ResourceReader:
    """Gives a run's components their Resource_Parameters and lists the ones that were read."""

    def __init__(self, config: _Config, report: _Report) -> None:
        self._config = config
        self._report = report

    def value(self, name: str) -> int | float:
        """The value of a Resource_Parameter, without listing the read."""
        spec(name)
        return self._config.workers if name == WORKERS else self._config.resources[name]

    def origin(self, name: str) -> str:
        """Where the value came from: ``default``, ``file`` or ``flag``."""
        spec(name)
        return self._config.provenance_of.get(name, "default")

    def read(self, name: str) -> int | float:
        """The value of a Resource_Parameter; the read is listed in the Inference_Report, once per run."""
        value = self.value(name)
        self._report.resource_read(name, value, self.origin(name))
        return value
