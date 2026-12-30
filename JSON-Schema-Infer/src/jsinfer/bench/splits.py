"""The corpus manifest and the Schema_Split: which schemas there are, and which split each belongs to.

Both are JSON files.

    manifest   {"schemas": [{"id", "source", "path", "snapshot", "positives", "negatives", "catalog"}, ...],
                "omitted": [{"id", "reason"}, ...]}
    split      {"id", "seed", "schemas": [{"id", "group", "split"}, ...],
                "snapshots": [{"id", "version"}, ...],
                "cutoff": {"selected", "effective", "components", "bic", "pairs", "criterion"},
                "proportions": [{"id", "configured", "realized", "deviates"}, ...],
                "synthetic_exclusions": [{"id", "reason"}, ...],
                "omitted": [{"id", "reason"}, ...],
                "outside": [digest, ...]}

``path`` is relative to the manifest file, and so are the test files under
``positives`` and ``negatives``. ``snapshot`` is the version of the source,
and ``catalog`` names the SchemaStore catalog entries the schema is a version
of. ``omitted`` lists the files the corpus loader left out. ``group`` is the near-duplicate
group, ``split`` is ``train``, ``val`` or ``heldout``. ``snapshots`` has the
version of each source, ``proportions`` the share of the schemas each split
was to have and has, and ``synthetic_exclusions`` the schemas no documents are
generated from. ``outside`` names, by the SHA-256 of its file, each known
schema of a Real_Dataset that is no corpus file and that the split was made
with: the corpus schemas similar to it are held out when the split is made,
and a benchmark refuses a split that lacks one of its own. The identifier of
a split is a digest of its assignments.
Schemas are listed, not keyed by identifier, so that an identifier given twice
is seen and refused.

Reading is strict: a field the models below do not declare, a missing one, or
one of the wrong type raises ``SplitFileError`` with the file and the problem.
A field with a default may be absent from a file, so fields can be added to
these models without making the files written before invalid.

Near-duplicate groups (30.2)
    ``path_sets`` gives every schema its normalized Path set, as text. Schemas
    with equal sets form a class. ``similar_classes`` finds candidate pairs of
    classes with MinHash and LSH and computes the exact Jaccard similarity of
    each. ``select_cutoff`` picks the cut-off, and ``group_schemas`` puts two
    schemas in one group when their similarity reaches it or the SchemaStore
    catalog lists both as versions of one entry, and whatever follows from
    that: grouping is transitive. A schema that cannot be loaded has no Paths
    and is similar to none.

The cut-off
    Every candidate pair of schemas counts, the ones with equal Path sets
    (similarity 1) included. Mixtures of one, two and three Gaussians are
    fitted to the logits of the similarities, and the Bayesian information
    criterion chooses among them. The similarities are kept ``EPSILON`` away
    from 0 and 1, where the logit has no value. The cut-off selected is the
    similarity at which, coming down from the highest mean, the posterior of
    that component falls to one half. One component separates nothing: the
    cut-off selected is then 1. In effect is the smaller of the one selected
    and ``split.max_cutoff``.

The assignment (30.2 to 30.5, 30.10)
    ``build_split`` makes the Schema_Split and writes it. The near-duplicate
    group of each known schema of a Real_Dataset is held out. So is the group
    of each corpus schema whose similarity to a known schema from outside the
    corpus reaches the cut-off. The other groups are shuffled by the seed and
    taken from the largest to the smallest, and each goes to the split that is
    furthest below its proportion: the one with the smallest part of the
    schemas it is to have.
"""

from __future__ import annotations

import dataclasses
import hashlib
import json
import os
import tempfile
from collections import Counter
from collections.abc import Collection, Iterable, Mapping, Sequence
from dataclasses import dataclass, field
from fractions import Fraction
from functools import cached_property
from pathlib import Path, PurePosixPath
from typing import Any, Final, TypeVar

import numpy as np
from scipy.special import expit, logit, logsumexp

from jsinfer.config import resources
from jsinfer.core.determinism import canonical_dumps, code_point_sorted, digest, rng
from jsinfer.core.paths import render
from jsinfer.core.workers import run_chunks
from jsinfer.corpus.normalize import normalized_path_set
from jsinfer.io.load import SchemaLoader, SchemaLoadError
from jsinfer.io.validator import declared_draft
from jsinfer.structure.variants import components, lsh_pairs

TRAIN, VAL, HELDOUT = "train", "val", "heldout"
SPLITS: Final = (TRAIN, VAL, HELDOUT)
SOURCES: Final = ("schemastore", "jsonschemabench", "fixture")

# The field types of the models, by their annotation: whether a value has the type, and the type in words.
_TYPES: Final = {
    "str": (lambda value: type(value) is str, "a string"),
    "int": (lambda value: type(value) is int, "an integer"),
    "bool": (lambda value: type(value) is bool, "true or false"),
    "float": (lambda value: type(value) in (int, float), "a number"),
    "tuple[float, ...]": (lambda value: type(value) is list and all(type(one) in (int, float) for one in value), "a list of numbers"),
    "tuple[str, ...]": (lambda value: type(value) is list and all(type(one) is str for one in value), "a list of strings"),
}

_LISTED: Final = {"schemas": "schema", "omitted": "file"}  # what an entry of a list is called

T = TypeVar("T")


class SplitFileError(ValueError):
    """A corpus manifest or a Schema_Split file that cannot be used: the file and the problem."""

    def __init__(self, path: str | os.PathLike[str], problem: str) -> None:
        super().__init__(f"{os.fspath(path)}: {problem}")
        self.path = Path(path)
        self.problem = problem

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (self.path, self.problem)


def _read_object(path: Path) -> Any:
    try:
        return json.loads(path.read_bytes())
    except OSError as error:
        raise SplitFileError(path, f"cannot be read: {error.strerror or error}") from None
    except (ValueError, RecursionError) as error:
        raise SplitFileError(path, f"is not valid JSON: {error}") from None


def _build(cls: type[T], held: Any, path: Path, where: str, **given: Any) -> T:
    """An instance of a model from a JSON object; ``given`` holds the fields read by the caller."""
    if not isinstance(held, dict):
        raise SplitFileError(path, f"{where} is not an object")
    fields = {f.name: f for f in dataclasses.fields(cls) if f.init and f.name != "path_of_file"}  # type: ignore[arg-type]
    unknown = [name for name in held if name not in fields]
    if unknown:
        raise SplitFileError(path, f"{where} has an unknown field {unknown[0]!r}")
    values = dict(given)
    for name, declared in fields.items():
        if name in given:
            continue
        if name not in held:
            if declared.default is dataclasses.MISSING and declared.default_factory is dataclasses.MISSING:
                raise SplitFileError(path, f"{where} lacks the field {name!r}")
            continue
        wanted = _TYPES.get(str(declared.type))
        if wanted is not None and not wanted[0](held[name]):
            raise SplitFileError(path, f"{where}: {name!r} is {held[name]!r}, not {wanted[1]}")
        values[name] = tuple(held[name]) if isinstance(held[name], list) else held[name]
        if str(declared.type) == "float":
            values[name] = float(held[name])
    return cls(**values)


def _build_entries(cls: type[T], held: Any, path: Path, name: str = "schemas") -> tuple[T, ...]:
    """The models of the list under ``name``, in order of their identifiers."""
    listed = held.get(name) if isinstance(held, dict) else None
    if not isinstance(listed, list):
        raise SplitFileError(path, f"has no list {name!r}")
    entries = [_build(cls, entry, path, f"{name}[{i}]") for i, entry in enumerate(listed)]
    seen: set[str] = set()
    for entry in entries:
        identifier = entry.id  # type: ignore[attr-defined]
        if identifier in seen:
            raise SplitFileError(path, f"lists the {_LISTED.get(name, 'entry')} {identifier!r} twice")
        seen.add(identifier)
    return tuple(sorted(entries, key=lambda entry: entry.id))  # type: ignore[attr-defined]


def _one_of(value: str, allowed: Iterable[str], entry: str, what: str, path: Path) -> None:
    if value not in allowed:
        raise SplitFileError(path, f"schema {entry!r}: {value!r} is no {what}; it is one of {', '.join(allowed)}")


def _document(model: Any) -> dict[str, Any]:
    """The JSON object of a model. A field that has its default is left out."""
    held: dict[str, Any] = {}
    for declared in dataclasses.fields(model):
        value = getattr(model, declared.name)
        if declared.name == "path_of_file" or (declared.default is not dataclasses.MISSING and value == declared.default):
            continue
        if isinstance(value, tuple):
            held[declared.name] = [_document(entry) if dataclasses.is_dataclass(entry) else entry for entry in value]
        else:
            held[declared.name] = _document(value) if dataclasses.is_dataclass(value) else value
    return held


def _write(path: str | os.PathLike[str], model: Any) -> None:
    """Write the canonical JSON of a model into a temporary directory beside ``path``, then rename it."""
    target = Path(path)
    with tempfile.TemporaryDirectory(prefix=".jsinfer-", dir=target.parent) as held:
        written = Path(held) / target.name
        written.write_bytes(canonical_dumps(_document(model)))
        os.replace(written, target)


@dataclass(frozen=True)
class ManifestEntry:
    """One schema of the corpus."""

    id: str
    source: str
    path: str  # of the schema file, relative to the manifest file, with `/`
    snapshot: str = ""  # the version of the source
    positives: tuple[str, ...] = ()  # the test files the schema accepts, relative to the manifest file
    negatives: tuple[str, ...] = ()  # those it rejects
    catalog: tuple[str, ...] = ()  # the catalog entries that list the schema as one of their versions


@dataclass(frozen=True)
class Omitted:
    """A file the corpus loader left out, or a schema no documents are generated from, and why."""

    id: str
    reason: str


@dataclass(frozen=True)
class CorpusManifest:
    """The schemas of a corpus, in order of their identifiers."""

    schemas: tuple[ManifestEntry, ...]
    path_of_file: Path = field(compare=False)  # the manifest file; not a field of the file
    omitted: tuple[Omitted, ...] = ()

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> CorpusManifest:
        file = Path(path)
        held = _read_object(file)
        entries = _build_entries(ManifestEntry, held, file)
        for entry in entries:
            _one_of(entry.source, SOURCES, entry.id, "source", file)
            for named in (entry.path, *entry.positives, *entry.negatives):
                if PurePosixPath(named).is_absolute():
                    raise SplitFileError(file, f"schema {entry.id!r}: the path {named!r} is not relative to the manifest")
        omitted = _build_entries(Omitted, held, file, "omitted") if "omitted" in held else ()
        return _build(cls, held, file, "the manifest", schemas=entries, path_of_file=file, omitted=omitted)

    def write(self, path: str | os.PathLike[str]) -> None:
        _write(path, self)

    @cached_property
    def _by_id(self) -> dict[str, ManifestEntry]:
        return {entry.id: entry for entry in self.schemas}

    def ids(self) -> list[str]:
        """The identifiers, in code-point order."""
        return code_point_sorted(self._by_id)

    def entry(self, id: str) -> ManifestEntry | None:
        return self._by_id.get(id)

    def file(self, path: str) -> Path:
        """Where a path of the manifest leads."""
        return self.path_of_file.parent / path

    def schema_bytes(self, id: str) -> bytes:
        """The content of a schema's file. Raises ``SplitFileError`` for an unknown identifier or an unreadable file."""
        if id not in self._by_id:
            raise SplitFileError(self.path_of_file, f"lists no schema {id!r}")
        try:
            return self.file(self._by_id[id].path).read_bytes()
        except OSError as error:
            raise SplitFileError(self.path_of_file, f"schema {id!r}: {self._by_id[id].path} cannot be read: {error.strerror or error}") from None


@dataclass(frozen=True)
class SplitEntry:
    """The place of one schema in a Schema_Split."""

    id: str
    group: str
    split: str


@dataclass(frozen=True)
class CutoffChoice:
    """The near-duplicate cut-off and how it was selected."""

    selected: float
    effective: float  # what is selected or `split.max_cutoff`, whichever is smaller
    components: int
    bic: tuple[float, ...]  # for one component, two, and so on; empty without a candidate pair
    pairs: int  # the candidate pairs of schemas
    criterion: str  # what selected the number of components


@dataclass(frozen=True)
class Snapshot:
    """The version of one source of the corpus."""

    id: str  # the source
    version: str


@dataclass(frozen=True)
class Proportion:
    """How much of the corpus one split was to have, and how much it has."""

    id: str  # the split
    configured: float
    realized: float
    deviates: bool  # the two differ by more than 0.05


@dataclass(frozen=True)
class SchemaSplit:
    """An assignment of the corpus schemas to the three splits, in order of their identifiers.

    A split written by hand, such as the fixture's, may hold the first three fields alone.
    """

    id: str
    seed: int
    schemas: tuple[SplitEntry, ...]
    snapshots: tuple[Snapshot, ...] = ()
    cutoff: CutoffChoice | None = None
    proportions: tuple[Proportion, ...] = ()
    synthetic_exclusions: tuple[Omitted, ...] = ()
    omitted: tuple[Omitted, ...] = ()
    outside: tuple[str, ...] = ()  # `content_digest` of each known schema from outside the corpus the split was made with, sorted

    @classmethod
    def load(cls, path: str | os.PathLike[str]) -> SchemaSplit:
        file = Path(path)
        held = _read_object(file)
        entries = _build_entries(SplitEntry, held, file)
        for entry in entries:
            _one_of(entry.split, SPLITS, entry.id, "split", file)
        lists = {"snapshots": Snapshot, "proportions": Proportion, "synthetic_exclusions": Omitted, "omitted": Omitted}
        given: dict[str, Any] = {name: _build_entries(model, held, file, name) for name, model in lists.items() if name in held}
        if "cutoff" in held:
            given["cutoff"] = _build(CutoffChoice, held["cutoff"], file, "the cut-off")
        return _build(cls, held, file, "the split", schemas=entries, **given)

    def write(self, path: str | os.PathLike[str]) -> None:
        _write(path, self)

    @cached_property
    def _by_id(self) -> dict[str, SplitEntry]:
        return {entry.id: entry for entry in self.schemas}

    def split_of(self, id: str) -> str | None:
        """The split of a schema, or None for one the Schema_Split does not list."""
        entry = self._by_id.get(id)
        return None if entry is None else entry.split

    def ids(self, split: str) -> list[str]:
        """The identifiers of one split, in code-point order."""
        if split not in SPLITS:
            raise ValueError(f"{split!r} is no split; it is one of {', '.join(SPLITS)}")
        return code_point_sorted(entry.id for entry in self.schemas if entry.split == split)


# ---------------------------------------------------------------------------
# Near-duplicate groups
# ---------------------------------------------------------------------------

EPSILON: Final = 1e-6
"""How far from 0 and 1 a similarity is kept before its logit is taken."""

BIC: Final = "BIC"
_MAX_COMPONENTS: Final = 3
_EM_STEPS: Final = 500
_EM_TOLERANCE: Final = 1e-9  # the gain in log-likelihood per pair below which EM stops
_VARIANCE_FLOOR: Final = 1e-4  # of a component on the logit scale, which spans about 28: equal values have no variance
_GRID: Final = 4_096  # the points at which the posterior is looked at on the way down from the highest mean

PathSet = frozenset[str]


@dataclass(frozen=True)
class Examined:
    """What the split step takes from the content of one schema file."""

    paths: PathSet  # normalized; empty for a schema that cannot be loaded
    problem: str | None  # why no documents are generated from the schema


def _examine(unit: tuple[bytes, int, int]) -> Examined:
    content, ref_depth, max_paths = unit
    try:
        model = SchemaLoader().load(content)
        paths, problem = frozenset(render(path) for path in normalized_path_set(model, ref_depth, max_paths)), None
    except SchemaLoadError as error:
        model, paths, problem = None, frozenset(), f"is not a valid schema: {error}"
    # A schema of an unknown dialect is read as draft 2020-12, so what was found wrong with it may not be wrong.
    try:
        document = json.loads(content)
    except (ValueError, RecursionError):
        document = None
    if isinstance(document, dict) and "$schema" in document and declared_draft(document) is None:
        problem = f"declares the unsupported dialect {document['$schema']!r}"
    elif model is not None and not model.fully_supported:
        pointer, keyword = model.unsupported[0]
        problem = f"is supported in part only: {keyword} at {pointer}" + (f" and {len(model.unsupported) - 1} more" if len(model.unsupported) > 1 else "")
    return Examined(paths, problem)


def examine(contents: Iterable[bytes], ref_depth: int, max_paths: int, workers: int = 1) -> list[Examined]:
    """The Path set of each schema, given by the content of its file, and what keeps it from synthetic generation."""
    return run_chunks(_examine, [(content, ref_depth, max_paths) for content in contents], workers, "near-duplicate grouping")


def jaccard(a: PathSet, b: PathSet) -> float:
    """The similarity of two Path sets, 0 when either is empty."""
    shared = len(a & b)
    return shared / (len(a) + len(b) - shared) if shared else 0.0


@dataclass(frozen=True)
class SimilarClasses:
    """The schemas by equal Path set, and the similar pairs of classes that LSH retrieved."""

    members: tuple[tuple[int, ...], ...]  # the positions of the schemas of each class, the class of the first schema first
    pairs: tuple[tuple[int, int, float], ...]  # two classes and their exact similarity

    def similarities(self) -> tuple[np.ndarray, np.ndarray]:
        """The distinct similarities of the candidate pairs of schemas, ascending, and how many pairs have each."""
        sizes = [len(members) for members in self.members]
        values = np.array([similarity for _, _, similarity in self.pairs] + [1.0] * len(sizes), dtype=np.float64)
        counts = np.array([sizes[a] * sizes[b] for a, b, _ in self.pairs] + [size * (size - 1) // 2 for size in sizes], dtype=np.float64)
        distinct, of = np.unique(values[counts > 0], return_inverse=True)
        return distinct, np.bincount(of, weights=counts[counts > 0], minlength=len(distinct))


def similar_classes(sets: Sequence[PathSet], perm: int, bands: int, seed: int) -> SimilarClasses:
    """The candidate pairs of schemas with the exact similarity of each. A schema without Paths is in no class."""
    classes: dict[PathSet, list[int]] = {}
    for position, held in enumerate(sets):
        if held:
            classes.setdefault(held, []).append(position)
    distinct = list(classes)
    found = lsh_pairs(distinct, perm, bands, int(rng(seed, "split.minhash").integers(0, 2**32)))
    pairs = [(a, b, jaccard(distinct[a], distinct[b])) for a, b, _ in found]
    return SimilarClasses(tuple(map(tuple, classes.values())), tuple(pair for pair in pairs if pair[2] > 0))


@dataclass(frozen=True, eq=False)
class _Mixture:
    """Gaussians on a line, in order of their means."""

    log_weights: np.ndarray
    means: np.ndarray
    variances: np.ndarray
    log_likelihood: float

    def joint(self, x: np.ndarray) -> np.ndarray:
        """The log of the weighted density of each component at each point."""
        return self.log_weights - 0.5 * (np.log(2 * np.pi * self.variances) + (x[:, None] - self.means) ** 2 / self.variances)


def _fit(x: np.ndarray, counts: np.ndarray, means: np.ndarray) -> _Mixture:
    """A Gaussian mixture by EM from the given means. Each point ``x`` counts ``counts`` times.

    Plain sums and no matrix product: a threaded BLAS may round differently from run to run.
    """
    k, total = len(means), counts.sum()
    centre = (counts * x).sum() / total
    spread = max(float((counts * (x - centre) ** 2).sum() / total) / k**2, _VARIANCE_FLOOR)
    held = _Mixture(np.full(k, -np.log(k)), means, np.full(k, spread), -np.inf)
    for _ in range(_EM_STEPS):
        joint = held.joint(x)
        at = logsumexp(joint, axis=1)
        likelihood = float((counts * at).sum())
        if likelihood - held.log_likelihood <= _EM_TOLERANCE * total:
            return _Mixture(held.log_weights, held.means, held.variances, likelihood)
        share = np.exp(joint - at[:, None]) * counts[:, None]
        mass = np.maximum(share.sum(axis=0), np.finfo(np.float64).tiny)
        means = (x[:, None] * share).sum(axis=0) / mass
        variances = np.maximum(((x[:, None] - means) ** 2 * share).sum(axis=0) / mass, _VARIANCE_FLOOR)
        held = _Mixture(np.log(mass / total), means, variances, likelihood)
    return held


def _best_fit(x: np.ndarray, counts: np.ndarray, k: int) -> _Mixture:
    """The likelier of the mixtures fitted from means spread over the range and from means at quantiles of the distinct points."""
    places = (np.arange(k) + 0.5) / k
    starts = (x[0] + places * (x[-1] - x[0]), np.quantile(x, places))
    best = max((_fit(x, counts, start) for start in starts), key=lambda fitted: fitted.log_likelihood)
    order = np.argsort(best.means, kind="stable")
    return _Mixture(best.log_weights[order], best.means[order], best.variances[order], best.log_likelihood)


def _boundary(mixture: _Mixture, low: float) -> float:
    """Where, coming down from the highest mean, the posterior of its component falls to one half; ``low`` when it does not."""

    def leads(x: np.ndarray) -> np.ndarray:
        joint = mixture.joint(x)
        return joint[:, -1] - logsumexp(joint, axis=1) >= np.log(0.5)

    top = float(mixture.means[-1])
    grid = np.linspace(top, low, _GRID)
    below = np.flatnonzero(~leads(grid))
    if not len(below):
        return low
    if below[0] == 0:  # another component is denser even at the highest mean
        return top
    inside, outside = float(grid[below[0] - 1]), float(grid[below[0]])
    for _ in range(60):
        middle = (inside + outside) / 2
        inside, outside = (middle, outside) if leads(np.array([middle]))[0] else (inside, middle)
    return inside


def select_cutoff(values: np.ndarray, counts: np.ndarray, cap: float) -> CutoffChoice:
    """The cut-off for the candidate similarities ``values``, of which there are ``counts`` pairs each."""
    pairs = int(counts.sum())
    if not pairs:
        return CutoffChoice(1.0, min(1.0, cap), 1, (), 0, BIC)
    x = logit(np.clip(values, EPSILON, 1 - EPSILON))
    fitted = [_best_fit(x, counts, k) for k in range(1, min(_MAX_COMPONENTS, len(x)) + 1)]
    bic = tuple(float((3 * k - 1) * np.log(pairs) - 2 * mixture.log_likelihood) for k, mixture in enumerate(fitted, 1))
    chosen = bic.index(min(bic))
    selected = float(expit(_boundary(fitted[chosen], float(x[0])))) if chosen else 1.0
    return CutoffChoice(selected, min(selected, cap), chosen + 1, bic, pairs, BIC)


def group_schemas(manifest: CorpusManifest, similar: SimilarClasses, cutoff: float) -> dict[str, str]:
    """The near-duplicate group of every schema of the manifest; a group is named by its smallest identifier.

    ``similar`` speaks of the schemas in the order of the manifest.
    """
    links = [(members[0], other) for members in similar.members for other in members[1:]]
    links += [(similar.members[a][0], similar.members[b][0]) for a, b, similarity in similar.pairs if similarity >= cutoff]
    first: dict[str, int] = {}
    for position, entry in enumerate(manifest.schemas):
        links += [(first.setdefault(name, position), position) for name in entry.catalog]
    labels = components(len(manifest.schemas), links)
    names: dict[int, str] = {}
    for entry, label in zip(manifest.schemas, labels, strict=True):  # in order of the identifiers
        names.setdefault(label, entry.id)
    return {entry.id: names[label] for entry, label in zip(manifest.schemas, labels, strict=True)}


@dataclass(frozen=True)
class NearDuplicates:
    """The near-duplicate groups of a corpus, with what they were made from."""

    groups: dict[str, str]  # identifier of a schema -> its group
    cutoff: CutoffChoice
    examined: dict[str, Examined] = field(repr=False)  # by the identifier of the schema


def near_duplicates(manifest: CorpusManifest, parameters: Mapping[str, int | float], seed: int, workers: int = 1) -> NearDuplicates:
    """Group the schemas of a corpus. ``parameters`` are the Resource_Parameters by name."""
    contents = [manifest.schema_bytes(entry.id) for entry in manifest.schemas]
    examined = examine(contents, parameters[resources.NEAREST_REF_DEPTH], parameters[resources.NEAREST_MAX_PATHS], workers)
    similar = similar_classes([one.paths for one in examined], parameters[resources.MINHASH_PERM], parameters[resources.LSH_BANDS], seed)
    choice = select_cutoff(*similar.similarities(), parameters[resources.SPLIT_MAX_CUTOFF])
    held = {entry.id: one for entry, one in zip(manifest.schemas, examined, strict=True)}
    return NearDuplicates(group_schemas(manifest, similar, choice.effective), choice, held)


# ---------------------------------------------------------------------------
# The assignment
# ---------------------------------------------------------------------------

PROPORTIONS: Final = {TRAIN: resources.SPLIT_TRAIN, VAL: resources.SPLIT_VAL, HELDOUT: resources.SPLIT_HELDOUT}
_SUM_TOLERANCE: Final = Fraction(1, 1000)
_DEVIATION: Final = Fraction(5, 100)


def content_digest(content: bytes) -> str:
    """How a Schema_Split names a known schema from outside the corpus: the SHA-256 of the bytes of its file."""
    return hashlib.sha256(content).hexdigest()


class SplitError(ValueError):
    """No Schema_Split can be made: the proportions are not valid, or a split would have no schema."""


def _proportions(parameters: Mapping[str, int | float]) -> dict[str, Fraction]:
    """The configured proportions as the decimal numbers they were written as, so that a comparison at a limit is exact."""
    given = {split: parameters[name] for split, name in PROPORTIONS.items()}
    named = ", ".join(f"{PROPORTIONS[split]} = {value}" for split, value in given.items())
    wrong = [PROPORTIONS[split] for split, value in given.items() if not 0 < value < 1]
    if wrong:
        raise SplitError(f"a split proportion lies strictly between 0 and 1, and {', '.join(wrong)} does not: {named}")
    exact = {split: Fraction(repr(value)) for split, value in given.items()}
    if abs(sum(exact.values()) - 1) > _SUM_TOLERANCE:
        raise SplitError(f"the split proportions add up to {float(sum(exact.values()))}, not to 1 within 0.001: {named}")
    return exact


def assign_groups(sizes: Mapping[str, int], held_out: Collection[str], proportions: Mapping[str, Fraction], seed: int) -> dict[str, str]:
    """The split of each group. ``sizes`` is the number of schemas of each, ``held_out`` the groups that have no choice."""
    total = sum(sizes.values())
    assigned = {group: HELDOUT for group in code_point_sorted(held_out)}
    counts = dict.fromkeys(SPLITS, 0)
    counts[HELDOUT] = sum(sizes[group] for group in assigned)
    free = [group for group in code_point_sorted(sizes) if group not in assigned]
    shuffled = [free[at] for at in rng(seed, "split.assign").permutation(len(free))]
    for group in sorted(shuffled, key=lambda group: -sizes[group]):
        split = min(SPLITS, key=lambda name: counts[name] / (proportions[name] * total))  # the first of equals
        assigned[group] = split
        counts[split] += sizes[group]
    empty = [split for split in SPLITS if not counts[split]]
    if empty:
        raise SplitError(f"no schema is left for the split {' and the split '.join(empty)}: {total} schemas in {len(sizes)} groups, {len(held_out)} of them held out")
    return assigned


def build_split(
    target: str | os.PathLike[str], manifest: CorpusManifest, parameters: Mapping[str, int | float], seed: int,
    known: Iterable[str] = (), outside: Iterable[bytes] = (), workers: int = 1,
) -> SchemaSplit:  # fmt: skip
    """Make the Schema_Split of a corpus, write it to ``target``, and return it.

    ``known`` are the corpus schemas that are the known schema of a Real_Dataset, and ``outside`` the contents of the
    known schemas that are not in the corpus; the split names the latter by the digest of their contents, so that a
    benchmark can tell a known schema the split was not made with (``leakage.open_benchmark``). Raises ``SplitError``, and writes nothing, when the proportions are not
    valid or a split would have no schema.
    """
    proportions = _proportions(parameters)
    outside = list(outside)
    found = near_duplicates(manifest, parameters, seed, workers)
    forced = {found.groups[id] for id in known}
    for one in examine(outside, parameters[resources.NEAREST_REF_DEPTH], parameters[resources.NEAREST_MAX_PATHS], workers):
        forced.update(found.groups[id] for id, held in found.examined.items() if jaccard(one.paths, held.paths) >= found.cutoff.effective)
    sizes = Counter(found.groups.values())
    assigned = assign_groups(sizes, forced, proportions, seed)
    schemas = tuple(SplitEntry(id, found.groups[id], assigned[found.groups[id]]) for id in code_point_sorted(found.groups))
    counts = Counter(entry.split for entry in schemas)
    shares = {split: Fraction(counts[split], len(schemas)) for split in sorted(SPLITS)}
    versions: dict[str, set[str]] = {}
    for entry in manifest.schemas:
        versions.setdefault(entry.source, set()).add(entry.snapshot)
    split = SchemaSplit(
        id=digest([[entry.id, entry.group, entry.split] for entry in schemas]),
        seed=seed,
        schemas=schemas,
        snapshots=tuple(Snapshot(source, ", ".join(sorted(versions[source]))) for source in sorted(versions)),
        cutoff=found.cutoff,
        proportions=tuple(Proportion(id, float(proportions[id]), float(share), abs(share - proportions[id]) > _DEVIATION) for id, share in shares.items()),
        synthetic_exclusions=tuple(Omitted(id, found.examined[id].problem) for id in manifest.ids() if found.examined[id].problem is not None),
        omitted=manifest.omitted,
        outside=tuple(sorted({content_digest(content) for content in outside})),
    )
    split.write(target)
    return split
