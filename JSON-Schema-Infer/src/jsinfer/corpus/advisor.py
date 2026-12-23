"""The Corpus_Advisor (Requirement 24): Constraints the Schema_Corpus suggests for a field, by its name and by
the fields beside it.

Suggesting
    ``CorpusAdvisor.suggest`` works at a Path that ends in an object-key step. Two Techniques suggest there, each
    while it is in effect at the ``suggestion`` Decision_Point: enabled, the Model_Bundle with the part of the
    Corpus_Index it reads, and a valid ``corpus.suggest_min_confidence``. Neither uses the schemas of
    ``corpus.exclude_ids``.

    ``corpus.name_suggest`` (24.3) normalizes the key with ``normalize_name``, as the Trainer normalized the names
    it indexed; the parent-key context is the nearest object-key step before it. Its suggestions are those of
    ``CorpusIndex.lookup``.

    ``corpus.cf_suggest`` (24.4) takes the *siblings* of the field: the other members of the non-flagged objects
    that hold a value of the view, which are objects at the Path's parent object Path. Their keys are normalized,
    and the suggestions are those of ``CorpusIndex.cf_scores`` for the distinct names, the score as the Confidence.
    The field's own name takes no part, so a field no schema defines can be given a suggestion; a sibling whose
    key normalizes to the field's name is a sibling like any other. It needs the sibling tables of the
    Corpus_Index: an index written before them is missing for this Technique alone.

    A Constraint both suggest is kept once, with the higher Confidence; at equal Confidence it is the suggestion of
    the Technique that comes first in the order of the ``suggestion`` Decision_Point. The suggestions that are
    left come ranked by descending Confidence.

Accepting (24.5, 24.6)
    A suggestion is accepted when all five conditions hold. They are checked in this order, and the first that
    fails is recorded with the suggestion in the report's ``rejected`` section:

    ``confidence``  its Confidence is at least the Learned_Threshold ``corpus.suggest_min_confidence``;
    ``values``      the Path has a non-flagged value;
    ``type``        every non-flagged value has a JSON type the keyword applies to (``format``, ``pattern``,
                    ``minLength``, ``maxLength``: string; ``minimum``, ``maximum``: integer or number; ``enum``: any);
    ``validator``   the Validator, with ``format`` asserted, accepts every non-flagged value against the Constraint;
                    the entry counts the values it rejects;
    ``keyword``     the keyword belongs to the Kernel_Fragment.

    The values of a view are its rows. An array or an object at the Path is a value no suggested ``enum`` is
    compared with: it counts as rejected.

Resolving (24.7)
    An accepted ``format`` or ``pattern`` is one more candidate of the ``string_constraint`` Decision_Point: the
    Value_Inferrer takes it from ``string_candidates``. Any other accepted suggestion is resolved by ``resolve``
    at the ``suggestion`` Decision_Point once the other Constraints of the Path are decided: the suggestions of one
    keyword are alternatives, and so is the Constraint of that keyword the Path has already (for a suggested
    ``enum`` also its ``const``, which the selected ``enum`` then replaces). Without another the
    suggestion is the one candidate. What is not selected is listed as rejected with the reason ``not selected``.

    The record of an emitted suggestion names the suggesting Technique, counts its Support over the non-flagged
    values, and has the suggestion's Confidence.

The nearest known schema (Requirement 25)
    ``nearest_known`` runs once per emitted schema, after emission. It takes the normalized Path set of the finished
    model, asks the Path-set index of the Corpus_Index for the nearest schemas that are not excluded, and writes one
    entry to the ``nearest`` section of the report. The entry has one of these statuses:

    ``found``          with the Nearest_Known_Schema (identifier, source, exact Jaccard similarity, and the shared
                       Paths, those only in the inferred schema and those only in it, each in order) and at most
                       ``nearest.next`` schemas after it;
    ``not_found``      no retrieved schema shares a Path with the inferred one; none is listed;
    ``disabled``       ``corpus.nearest_schema`` is off: nothing is indexed or looked up;
    ``empty_index``    the Corpus_Index holds no schema once ``corpus.exclude_ids`` are left out;
    ``missing_index``  the Model_Bundle has no usable Corpus_Index or no file of Path sets: the substitution is
                       recorded as for any missing artifact, under the kind ``nearest``, and nothing is looked up.

    It reads the model and writes to the report only: no Constraint, record or annotation is added.
"""

from __future__ import annotations

import hashlib
import weakref
from collections.abc import Collection, Iterable, Sequence
from dataclasses import dataclass, replace
from typing import TYPE_CHECKING, Any, Final

import numpy as np

from jsinfer.config import resources
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.jsonvalue import JType, canonical_value
from jsinfer.core.paths import KEY, MAPVAL_STEP, Path, render
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.report import NEAREST_KIND
from jsinfer.core.schema_model import SchemaNode
from jsinfer.corpus.index import CorpusIndex, Suggestion, constraint_text, rank_key
from jsinfer.corpus.normalize import normalize_name, normalized_path_set
from jsinfer.io.validator import CompileError

if TYPE_CHECKING:
    from jsinfer.core.schema_model import SchemaModel
    from jsinfer.core.views import View
    from jsinfer.decide.context import InferenceContext
    from jsinfer.io.validator import Validator

NAME_SUGGEST: Final = "corpus.name_suggest"
CF_SUGGEST: Final = "corpus.cf_suggest"
KIND: Final = "suggestion"
MIN_CONFIDENCE: Final = "corpus.suggest_min_confidence"

CONFIDENCE, VALUES, TYPE, VALIDATOR, KEYWORD = "confidence", "values", "type", "validator", "keyword"
CONDITIONS: Final = (CONFIDENCE, VALUES, TYPE, VALIDATOR, KEYWORD)
NOT_SELECTED: Final = "not selected"

NEAREST: Final = "corpus.nearest_schema"
FOUND, NOT_FOUND, DISABLED, EMPTY_INDEX, MISSING_INDEX = "found", "not_found", "disabled", "empty_index", "missing_index"
NEAREST_STATUSES: Final = (FOUND, NOT_FOUND, DISABLED, EMPTY_INDEX, MISSING_INDEX)
NO_LOOKUP: Final = "no nearest known schema is looked up"

_STRING: Final = frozenset({int(JType.STRING)})
_NUMBER: Final = frozenset({int(JType.INTEGER), int(JType.NUMBER)})
APPLIES_TO: Final = {"format": _STRING, "pattern": _STRING, "minLength": _STRING, "maxLength": _STRING, "minimum": _NUMBER, "maximum": _NUMBER}
"""The JSON types each keyword applies to; a keyword without an entry applies to every type."""
STRING_KEYWORDS: Final = ("format", "pattern")


def in_kernel_fragment(keyword: str) -> bool:
    """Whether a keyword that constrains values is one of the Kernel_Fragment."""
    from jsinfer.io.load import VALUE_KEYWORDS  # noqa: PLC0415 - the loader imports the corpus package's users

    return keyword in VALUE_KEYWORDS


@dataclass(frozen=True)
class Offer:
    """A suggestion at a Path and the Technique that made it."""

    technique: str
    suggestion: Suggestion

    @property
    def keyword(self) -> str:
        return self.suggestion.keyword

    @property
    def value(self) -> Any:
        return self.suggestion.value

    @property
    def confidence(self) -> float:
        return self.suggestion.confidence

    @property
    def label(self) -> str:
        return constraint_label(self.keyword, self.value)


def constraint_label(keyword: str, value: Any) -> str:
    """A Constraint as the records name it: ``format: email``, ``maxLength: 255``."""
    return f"{keyword}: {value if isinstance(value, str) else canonical_bytes(canonical_value(value)).decode('utf-8')}"


def field_of(path: Path) -> tuple[tuple[str, ...], tuple[str, ...] | None] | None:
    """The normalized name of the field a Path ends in and its parent-key context, or None for a Path that ends in
    no object-key step."""
    if not path or path[-1].kind != KEY:
        return None
    before = next((step for step in reversed(path[:-1]) if step.kind == KEY), None)
    return normalize_name(path[-1].key), None if before is None else normalize_name(before.key)


class MemberKeys:
    """How many members of each key some objects have, found once per set of objects.

    The fields that every object of a Path holds have one set of parents, so the members are read once for them
    all. What is kept is held by the column, and goes when its store does.
    """

    def __init__(self) -> None:
        self._held: weakref.WeakKeyDictionary[Any, dict[bytes, dict[int, int]]] = weakref.WeakKeyDictionary()

    def counts(self, column: Any, parents: np.ndarray) -> dict[int, int]:
        """By key id, the members of the objects at the rows ``parents`` of the parent column; ``column`` holds the members."""
        by_set = self._held.setdefault(column, {})
        key = hashlib.blake2b(np.ascontiguousarray(parents, dtype=np.int64).tobytes(), digest_size=16).digest()
        if key not in by_set:
            # The members of one object are consecutive rows: `parent` never decreases.
            first, after = np.searchsorted(column.parent, parents, side="left"), np.searchsorted(column.parent, parents, side="right")
            sizes = after - first
            members = np.repeat(first - (np.cumsum(sizes) - sizes), sizes) + np.arange(int(sizes.sum()), dtype=np.int64)
            keys, counts = np.unique(column.key[members], return_counts=True)
            by_set[key] = dict(zip(keys.tolist(), counts.tolist(), strict=True))
        return by_set[key]


def sibling_keys(view: View, members: MemberKeys | None = None) -> list[str]:
    """The keys of the siblings of the values of a view, in order: of the other members of the objects that hold them.

    A part whose values are no members of objects has none. ``members`` keeps what is read of the objects.
    """
    members = MemberKeys() if members is None else members
    found: set[int] = set()
    for part in view.parts:
        if not part.column or part.column[-1] != MAPVAL_STEP or not len(part.rows):
            continue
        column = view.store.column(part.column)
        every = members.counts(column, np.unique(column.parent[part.rows]))
        keys, counts = np.unique(column.key[part.rows], return_counts=True)
        own = dict(zip(keys.tolist(), counts.tolist(), strict=True))
        # A key with more members than the view has values of it is the key of a member that is no value of the view.
        found.update(key for key, count in every.items() if count > own.get(key, 0))
    return [view.store.keys[key] for key in sorted(found) if key >= 0]  # key ids are in the order of the keys


def merged(offers: Sequence[Offer], order: Sequence[str]) -> list[Offer]:
    """The offers with each Constraint once, ranked: of two that suggest one Constraint the higher Confidence is
    kept, and at equal Confidence the one whose Technique comes first in ``order``."""
    kept: dict[tuple[str, str], Offer] = {}
    for offer in sorted(offers, key=lambda offer: (-offer.confidence, order.index(offer.technique))):
        kept.setdefault((offer.keyword, constraint_text(offer.keyword, offer.value) or offer.label), offer)
    return sorted(kept.values(), key=lambda offer: rank_key(offer.suggestion))


def suggestion_artifact(bundle: Any, technique: str) -> tuple[str, Any]:
    """What a suggestion Technique needs of a Model_Bundle: the name of the artifact and the opened Corpus_Index,
    or the bundle's ``Missing``. For the collaborative-filtering Technique an index without the sibling tables is
    missing."""
    from jsinfer.learn.bundle import CORPUS_INDEX, MISSING, Missing  # noqa: PLC0415 - the bundle opens the index of this package

    index = bundle.corpus_index()
    if technique == CF_SUGGEST and isinstance(index, CorpusIndex) and not index.has_siblings():
        return CORPUS_INDEX, Missing(MISSING)
    return CORPUS_INDEX, index


def rejected_values(suggestion: Suggestion, view: View, validator: Validator) -> int:
    """How many of the values of the view the Validator rejects against the Constraint, formats asserted.

    A Constraint the Validator cannot compile has no verdict and counts as rejecting every value.
    """
    kinds, ids = view.array("jtype"), view.array("value")
    scalar = kinds < int(JType.ARRAY)
    found, counts = np.unique(ids[scalar], return_counts=True)
    rejected = int(len(kinds) - scalar.sum()) if suggestion.keyword == "enum" else 0
    try:
        compiled = validator.compile({suggestion.keyword: suggestion.value})
        for value_id, count in zip(found.tolist(), counts.tolist(), strict=True):
            value = view.store.values[value_id]
            if suggestion.keyword in STRING_KEYWORDS and isinstance(value, str):
                check = validator.satisfies_format if suggestion.keyword == "format" else validator.matches_pattern
                accepted = check(suggestion.value, value)
            else:
                accepted = validator.is_valid(compiled, value)
            rejected += 0 if accepted else count
    except CompileError:
        return len(kinds)
    return rejected


def failed_condition(suggestion: Suggestion, view: View, validator: Validator, cut: float | None) -> tuple[str, int] | None:
    """The first of the five conditions the suggestion fails at the view, with the number of values the Validator
    rejected (0 for another condition), or None when it is accepted. With ``cut`` None the Confidence is not asked."""
    if cut is not None and suggestion.confidence < cut:
        return CONFIDENCE, 0
    if len(view) == 0:
        return VALUES, 0
    applies = APPLIES_TO.get(suggestion.keyword)
    if applies is not None and not set(np.unique(view.array("jtype")).tolist()) <= applies:
        return TYPE, 0
    rejected = rejected_values(suggestion, view, validator)
    if rejected:
        return VALIDATOR, rejected
    if not in_kernel_fragment(suggestion.keyword):
        return KEYWORD, 0
    return None


def nearest_artifact(bundle: Any) -> tuple[str, Any]:
    """What the nearest-schema lookup needs of a Model_Bundle: the name of an artifact and the opened Corpus_Index,
    or the first of the Corpus_Index and its Path sets that is missing, as the bundle's ``Missing``."""
    from jsinfer.learn.bundle import CORPUS_INDEX, CORPUS_PATHS  # noqa: PLC0415 - the bundle opens the index of this package

    index = bundle.corpus_index()
    if hasattr(index, "cause"):
        return CORPUS_INDEX, index
    paths = bundle.corpus_paths()
    return (CORPUS_PATHS, paths) if hasattr(paths, "cause") else (CORPUS_INDEX, index)


class CorpusAdvisor:
    """Suggests Constraints for the fields of a run from the Corpus_Index of its Model_Bundle, and finds the nearest known schema."""

    def __init__(self, index: Any, exclude: Collection[str] = ()) -> None:
        self.index = index if isinstance(index, CorpusIndex) else None  # None: the Model_Bundle has none
        self.exclude = frozenset(exclude)
        self._members = MemberKeys()

    def __getstate__(self) -> dict[str, Any]:
        return {"index": self.index, "exclude": self.exclude}

    def __setstate__(self, state: dict[str, Any]) -> None:
        self.__init__(state["index"], state["exclude"])  # type: ignore[misc]

    # --- suggesting ------------------------------------------------------------------------------

    def lookup(self, path: Path) -> list[Offer]:
        """The name-based suggestions of a Path, ranked, whatever the state of the Technique."""
        field = field_of(path)
        if field is None or self.index is None:
            return []
        return [Offer(NAME_SUGGEST, suggestion) for suggestion in self.index.lookup(field[0], field[1], self.exclude)]

    def beside(self, keys: Iterable[str]) -> list[Offer]:
        """The collaborative-filtering suggestions of a field whose siblings have the keys, ranked, whatever the
        state of the Technique."""
        if self.index is None:
            return []
        return [Offer(CF_SUGGEST, suggestion) for suggestion in self.index.cf_scores({normalize_name(key) for key in keys}, self.exclude)]

    def offers(self, path: Path, siblings: Iterable[str], techniques: Collection[str], order: Sequence[str]) -> list[Offer]:
        """The suggestions of the Techniques named at a Path whose field has siblings of those keys, each Constraint
        once, ranked; none at a Path that ends in no object-key step."""
        if self.index is None or field_of(path) is None:
            return []
        found = self.lookup(path) if NAME_SUGGEST in techniques else []
        if CF_SUGGEST in techniques:
            found += self.beside(siblings)
        return merged(found, order)

    def suggest(self, view: View, ctx: InferenceContext) -> list[Offer]:
        """The suggestions at the Path of the view, by descending Confidence; none while no suggestion Technique is in effect."""
        if self.index is None or field_of(view.path) is None:
            return []
        order = ctx.registry.decision_point(KIND).serving
        techniques = [technique for technique in order if ctx.in_effect(technique, KIND)[0]]  # type: ignore[misc]
        if not techniques:
            return []
        return self.offers(view.path, sibling_keys(view, self._members) if CF_SUGGEST in techniques else (), techniques, order)

    # --- accepting -------------------------------------------------------------------------------

    def accepted(self, view: View, ctx: InferenceContext) -> list[Offer]:
        """The suggestions that meet the five conditions at the view, in rank order. Each of the others is listed in
        the report with the condition it failed."""
        offers = self.suggest(view, ctx)
        if not offers:
            return []
        cut = float(ctx.thresholds.read(MIN_CONFIDENCE))
        kept = []
        for offer in offers:
            failed = failed_condition(offer.suggestion, view, ctx.validator, cut)
            if failed is None:
                kept.append(offer)
                continue
            details: dict[str, Any] = {"technique": offer.technique, "confidence": offer.confidence, "condition": failed[0]}
            if failed[0] == VALIDATOR:
                details["rejected_values"] = failed[1]
            ctx.report.rejected(KIND, view.path, offer.suggestion.constraint, failed[0], details=details)
        return kept

    # --- resolving -------------------------------------------------------------------------------

    @staticmethod
    def not_selected(path: Path, keyword: str, value: Any, technique: str | None, confidence: float | None, ctx: InferenceContext) -> None:
        """List a candidate that was an alternative to a suggestion and was not selected."""
        details: dict[str, Any] = {} if technique is None else {"technique": technique}
        if confidence is not None:
            details["confidence"] = confidence
        ctx.report.rejected(KIND, path, {keyword: value}, NOT_SELECTED, details=details)

    def resolve(self, offers: Sequence[Offer], kw: dict[str, Any], records: dict[str, ProvenanceRecord], view: View, ctx: InferenceContext) -> None:
        """Resolve the accepted suggestions that are no Format and no Pattern, and put those selected into ``kw``
        and ``records``, the keywords and records of the Path. ``view`` holds the non-flagged values of the Path."""
        from jsinfer.decide.engine import Candidate, DecisionPoint  # noqa: PLC0415 - the engine's context builds the advisor

        engine = ctx.engine
        assert engine is not None
        keywords = list(dict.fromkeys(offer.keyword for offer in offers if offer.keyword not in STRING_KEYWORDS))
        for keyword in keywords:
            # The Constraint the Path has already that says the same kind of thing: of the keyword, or the `const` beside a suggested `enum`.
            rival = keyword if keyword in kw else "const" if keyword == "enum" and "const" in kw else None
            held = None if rival is None else kw[rival]
            same = None if rival is None else constraint_label(rival, held)
            # A suggestion of the Constraint the Path has already is that Constraint: there is nothing to choose.
            alternatives = [offer for offer in offers if offer.keyword == keyword and offer.label != same]
            if not alternatives:
                continue
            others = {name: value for name, value in kw.items() if name != rival}
            candidates = [Candidate(offer.technique, (at,), SchemaNode(kw={**others, keyword: offer.value}), offer.label) for at, offer in enumerate(alternatives)]
            if rival is not None:
                candidates.append(Candidate(None, (len(alternatives),), SchemaNode(kw=dict(kw)), same))
            decision = engine.resolve(DecisionPoint(KIND, view.path, {"keyword": keyword}), candidates, view)
            selected = next((offer for offer in alternatives if offer.label == decision.outcome), None)
            for offer in alternatives:
                if offer is not selected:
                    self.not_selected(view.path, keyword, offer.value, offer.technique, offer.confidence, ctx)
            if selected is None:
                continue
            if rival is not None:
                self.not_selected(view.path, rival, held, records[rival].technique if rival in records else None, None, ctx)
                if rival != keyword:
                    del kw[rival]
                    records.pop(rival, None)
            n = len(view)
            kw[keyword] = selected.value
            records[keyword] = replace(decision.template.record(Support(n, n)), confidence=selected.confidence)

    # --- the nearest known schema ----------------------------------------------------------------

    def nearest_known(self, model: SchemaModel, ctx: InferenceContext, version: int | None = None) -> dict[str, Any]:
        """Record the nearest known schema of an emitted schema in the report, and return the entry's body.

        ``version`` is the position of the Schema_Version when the run produced several.
        """
        from jsinfer.learn.bundle import record_substitution  # noqa: PLC0415 - the bundle opens the index of this package

        body: dict[str, Any] = {} if version is None else {"version": version}
        if not ctx.enabled(NEAREST):
            body["status"] = DISABLED
        else:
            name, held = nearest_artifact(ctx.bundle)
            if hasattr(held, "cause"):
                record_substitution(ctx.report, name, NEAREST, NEAREST_KIND, held.cause, NO_LOOKUP)
                body |= {"status": MISSING_INDEX, "artifact": name, "reason": held.cause}
            elif not held.schema_ids(self.exclude):
                body["status"] = EMPTY_INDEX
            else:
                body |= self._nearest(held, model, ctx)
        ctx.report.nearest("schema", None, body)
        return body

    def _nearest(self, index: CorpusIndex, model: SchemaModel, ctx: InferenceContext) -> dict[str, Any]:
        read = ctx.resources.read
        depth, most, k_next = int(read(resources.NEAREST_REF_DEPTH)), int(read(resources.NEAREST_MAX_PATHS)), int(read(resources.NEAREST_NEXT))
        perm, bands = int(read(resources.MINHASH_PERM)), int(read(resources.LSH_BANDS))
        seed = int(ctx.rng(NEAREST).integers(0, 2**32))
        paths = frozenset(render(path) for path in normalized_path_set(model, depth, most))
        found = index.nearest(paths, k_next, self.exclude, perm=perm, bands=bands, seed=seed)
        indexed = len(index.path_index(perm, bands, seed, self.exclude))
        if not found:
            return {"status": NOT_FOUND, "indexed": indexed, "paths": len(paths)}
        first = found[0]
        nearest = {
            "id": first.id, "source": first.source, "similarity": first.similarity,
            "shared": sorted(paths & first.paths), "only_inferred": sorted(paths - first.paths), "only_nearest": sorted(first.paths - paths),
        }  # fmt: skip
        after = [{"id": one.id, "source": one.source, "similarity": one.similarity} for one in found[1:]]
        return {"status": FOUND, "indexed": indexed, "paths": len(paths), "nearest": nearest, "next": after}

