"""Pattern induction (Requirement 14): FlashProfile-style candidates for the strings of a Path.

``tokenize`` splits a string into atoms and ``profiles`` groups the distinct
strings of a Path by their atom-class sequence. A rung says how general the
sub-pattern of each profile is: the class level, how the run lengths are
written, and the most sub-patterns. ``induce_at`` gives the Pattern of one
rung for a set of strings, as a safe regex AST of ``values.patterns``, so
every induced Pattern lies in the Pattern_Fragment. ``induce`` runs the
rungs for a Path, checks each candidate with the Validator, and keeps to the
attempt budget; ``reinduce`` gives the soundness stage a Pattern for the
strings of a failed one.

The AST module itself stays free of other modules and of any regex engine;
the tokenizer here uses ``re`` for the three ASCII runs only.
"""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Collection, Iterable, Sequence
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Final, TypeAlias

from jsinfer.config.resources import PATTERNS_ATTEMPT_BUDGET, PATTERNS_MAX_ALTERNATIVES
from jsinfer.core.determinism import code_point_sorted
from jsinfer.core.paths import Path, render
from jsinfer.core.sampling import SampleInfo, sample_indices
from jsinfer.io.validator import CompileError
from jsinfer.values.patterns import MAX_REPEAT_COUNT, NAMED_CLASSES, Alt, Ast, CharClass, Concat, Lit, Repeat, alternatives, print_pattern, tokens

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext
    from jsinfer.mdl.scorer import MDLScorer

# --- atoms and profiles ----------------------------------------------------------------

TECHNIQUE: Final = "values.pattern"
REJECTS_STRINGS: Final = "rejects non-flagged strings"

# The three class levels of a rung: the atom classes as tokenized, the letters as one class, and
# letters and digits as one class. Each row maps the codes of [0-9], [a-z], [A-Z] to an index of NAMED_CLASSES.
OBSERVED, LETTERS, LETTERS_AND_DIGITS = range(3)
LEVELS: Final = (OBSERVED, LETTERS, LETTERS_AND_DIGITS)
_WIDENED: Final = ((0, 1, 2), (0, 3, 3), (4, 4, 4))
# How a rung writes the length of a run.
EXACT: Final = "exact"
RANGE: Final = "range"
PLUS: Final = "plus"

_ATOMS: Final = re.compile(r"[0-9]+|[a-z]+|[A-Z]+|[\s\S]")
_SURROGATE: Final = re.compile("[\ud800-\udfff]")

# The exact rung starts from one group per vector of run lengths and merges pairs: the cost of every pair once,
# quadratic in the groups, and a scan of the pairs in each round. With more groups than this the rung gives no
# Pattern; the range rung covers the strings.
MERGE_LIMIT: Final = 64


@dataclass(frozen=True, slots=True)
class Atom:
    """One atom of a string: a maximal run of one of ``[0-9]``, ``[a-z]``, ``[A-Z]``, or one other character."""

    cls: CharClass | None  # None: a literal
    text: str


def _code(char: str) -> int:
    return 0 if "0" <= char <= "9" else 1 if "a" <= char <= "z" else 2 if "A" <= char <= "Z" else -1


def tokenize(s: str) -> tuple[Atom, ...]:
    """The atoms of ``s`` in order: maximal runs of digits, of lower-case and of upper-case ASCII letters,
    and every other character, non-ASCII and astral ones included, as a literal of its own."""
    return tuple(Atom(NAMED_CLASSES[code] if (code := _code(text[0])) >= 0 else None, text) for text in _ATOMS.findall(s))


Skeleton: TypeAlias = tuple[int | str, ...]
"""An atom-class sequence at one level: an index of ``NAMED_CLASSES`` for a run, the character for a literal."""


def _shape(s: str, level: int) -> tuple[Skeleton, tuple[int, ...]]:
    """The skeleton of ``s`` at a level and the length of each of its runs; neighbouring runs of one class are one run."""
    widened = _WIDENED[level]
    skeleton: list[int | str] = []
    lengths: list[int] = []
    for text in _ATOMS.findall(s):
        code = _code(text[0])
        if code < 0:
            skeleton.append(text)
            continue
        cls = widened[code]
        if skeleton and not isinstance(skeleton[-1], str) and skeleton[-1] == cls:
            lengths[-1] += len(text)
        else:
            skeleton.append(cls)
            lengths.append(len(text))
    return tuple(skeleton), tuple(lengths)


def _skeleton_key(skeleton: Skeleton) -> tuple[tuple[int, int | str], ...]:
    return tuple((1, item) if isinstance(item, str) else (0, item) for item in skeleton)


@dataclass
class _Group:
    """Strings of one skeleton: how many, and the multiset of lengths of each run."""

    skeleton: Skeleton
    runs: list[Counter[int]]
    count: int = 0

    def add(self, lengths: Sequence[int]) -> None:
        self.count += 1
        for held, length in zip(self.runs, lengths, strict=True):
            held[length] += 1

    def union(self, other: _Group) -> _Group:
        return _Group(self.skeleton, [a + b for a, b in zip(self.runs, other.runs, strict=True)], self.count + other.count)

    @property
    def key(self) -> tuple[Any, ...]:
        return (_skeleton_key(self.skeleton), tuple(tuple(sorted(held.items())) for held in self.runs))


@dataclass(frozen=True)
class Profile:
    """The distinct strings of one atom-class sequence.

    ``classes`` holds a class for a run and the character for a literal;
    ``runs`` holds, for each run in order, its lengths with their counts in
    increasing order of the length; ``count`` is the number of strings.
    """

    classes: tuple[CharClass | str, ...]
    runs: tuple[tuple[tuple[int, int], ...], ...]
    count: int


def _groups(strings: Iterable[str], level: int, *, by_lengths: bool = False) -> list[_Group]:
    found: dict[Any, _Group] = {}
    for text in strings:
        skeleton, lengths = _shape(text, level)
        key = (skeleton, lengths) if by_lengths else skeleton
        group = found.get(key)
        if group is None:
            group = found[key] = _Group(skeleton, [Counter() for _ in lengths])
        group.add(lengths)
    return sorted(found.values(), key=lambda group: group.key)


def profiles(values: Iterable[str], level: int = OBSERVED) -> list[Profile]:
    """The profiles of the distinct strings among ``values``, in a canonical order that does not depend on theirs."""
    return [
        Profile(
            tuple(item if isinstance(item, str) else NAMED_CLASSES[item] for item in group.skeleton),
            tuple(tuple(sorted(held.items())) for held in group.runs),
            group.count,
        )
        for group in _groups(set(values), level)
    ]  # fmt: skip


def _sub_pattern(group: _Group, plus: bool) -> Ast:
    """The sub-pattern of a group: its literals, and each run as its class with the lengths seen, or with ``+``."""
    parts: list[Ast] = []
    runs = iter(group.runs)
    for item in group.skeleton:
        if isinstance(item, str):
            parts.append(Lit(item))
            continue
        cls, held = NAMED_CLASSES[item], next(runs)
        low, high = min(held), max(held)
        if plus or high > MAX_REPEAT_COUNT:
            parts.append(Repeat(cls, 1, None))
        elif low == high == 1:
            parts.append(cls)
        else:
            parts.append(Repeat(cls, low, high))
    return parts[0] if len(parts) == 1 else Concat(tuple(parts))


# --- rungs -----------------------------------------------------------------------------


@dataclass(frozen=True)
class Rung:
    """How general a candidate is: the class level, how run lengths are written, and the most sub-patterns."""

    level: int
    mode: str
    limit: int

    def to_json(self) -> dict[str, Any]:
        return {"classes": ("as observed", "letters widened", "letters and digits widened")[self.level], "lengths": self.mode, "limit": self.limit}


def rungs(max_alternatives: int) -> list[Rung]:
    """The rungs in order of increasing generality.

    Exact run lengths first, one sub-pattern per vector of lengths, merged
    down to at most ``max_alternatives`` sub-patterns and then to fewer;
    then ``{min,max}`` ranges at the three class levels; then ``+`` at the
    three class levels.
    """
    return [
        *(Rung(OBSERVED, EXACT, limit) for limit in range(max_alternatives, 0, -1)),
        *(Rung(level, RANGE, max_alternatives) for level in LEVELS),
        *(Rung(level, PLUS, max_alternatives) for level in LEVELS),
    ]


def _cost(group: _Group, scorer: MDLScorer) -> float:
    """The bits of a group as one sub-pattern: its part of ``M_re``, and its strings under the character code."""
    ast = _sub_pattern(group, False)
    runs = iter(group.runs)
    bits = scorer.regex_bits(ast)
    for token in tokens(ast):
        if not isinstance(token, Lit):
            bits += sum(count * scorer.run_bits(token, length) for length, count in next(runs).items())
    return bits


class Merger:
    """The greedy merge of the exact rungs for one set of strings, kept from one limit to the next.

    Pairs of one skeleton are merged, the smallest increase in description length first, until at most
    ``limit`` groups are left. The merge down to a smaller limit goes on from where the one to a larger limit
    ended, so the groups at every count are kept as they are reached; and the union and the cost of a pair are
    computed once, when one of the two groups is new, and not again in every round. Both give the groups a
    merge started afresh for each limit gives, at a fraction of the cost calls.
    """

    def __init__(self, groups: list[_Group], scorer: MDLScorer) -> None:
        self._groups, self._scorer = groups, scorer
        self._skeletons = len({group.skeleton for group in groups})
        self._held: list[tuple[_Group, float, int]] | None = None  # a group, its cost, its number
        self._pairs: dict[tuple[int, int], tuple[_Group, float]] = {}  # by the numbers of two groups: their union and its cost
        self._reached: dict[int, list[_Group]] = {}  # by the number of groups left
        self._numbers = 0

    def _numbered(self, group: _Group, cost: float) -> tuple[_Group, float, int]:
        self._numbers += 1
        return group, cost, self._numbers

    def _pair(self, a: tuple[_Group, float, int], b: tuple[_Group, float, int]) -> tuple[_Group, float]:
        found = self._pairs.get((a[2], b[2]))
        if found is None:
            union = a[0].union(b[0])
            found = self._pairs[a[2], b[2]] = (union, _cost(union, self._scorer))
        return found

    def at(self, limit: int) -> list[_Group] | None:
        """The groups merged down to at most ``limit``; ``None`` when they have more skeletons than that, or are more than ``MERGE_LIMIT``."""
        if len(self._groups) <= limit:
            return self._groups
        if self._skeletons > limit or len(self._groups) > MERGE_LIMIT:
            return None
        if self._held is None:
            self._held = [self._numbered(group, _cost(group, self._scorer)) for group in self._groups]
        held = self._held
        while len(held) > limit:
            best: tuple[float, int, int, _Group, float] | None = None
            for i, a in enumerate(held):
                for j in range(i + 1, len(held)):
                    b = held[j]
                    if a[0].skeleton != b[0].skeleton:
                        continue
                    union, cost = self._pair(a, b)
                    if best is None or cost - a[1] - b[1] < best[0]:
                        best = (cost - a[1] - b[1], i, j, union, cost)
            assert best is not None  # as many skeletons as the limit at most, so two groups share one
            _, i, j, union, cost = best
            gone = (held[i][2], held[j][2])
            self._pairs = {pair: found for pair, found in self._pairs.items() if pair[0] not in gone and pair[1] not in gone}
            held = [entry for index, entry in enumerate(held) if index not in (i, j)]
            held.append(self._numbered(union, cost))
            held.sort(key=lambda entry: entry[0].key)
            self._held = held
            self._reached[len(held)] = [group for group, _, _ in held]
        return self._reached[limit]


def _merged(groups: list[_Group], limit: int, scorer: MDLScorer) -> list[_Group] | None:
    """Merge pairs of one skeleton, the smallest increase in description length first, until at most ``limit`` are left."""
    return Merger(groups, scorer).at(limit)


def induce_at(strings: Iterable[str], rung: Rung, scorer: MDLScorer, mergers: dict[int, Merger] | None = None) -> Ast | None:
    """The Pattern of a rung for the strings, as an AST, or ``None`` when the rung has none.

    A rung has no Pattern for no strings, for a string holding a lone
    surrogate, when the strings have more atom-class sequences at its level
    than its limit, and, at the exact rung, for more than ``MERGE_LIMIT``
    vectors of run lengths. The result depends on the set of strings only.

    ``mergers`` is a dict the caller keeps for one set of strings and one
    scorer: the exact rungs of that set then share one merge (``Merger``)
    in place of one for each limit. It changes no result.
    """
    distinct = sorted(set(strings))
    if not distinct or any(_SURROGATE.search(text) for text in distinct):
        return None
    if rung.mode == EXACT:
        merger = mergers.get(rung.level) if mergers is not None else None
        if merger is None:
            merger = Merger(_groups(distinct, rung.level, by_lengths=True), scorer)
            if mergers is not None:
                mergers[rung.level] = merger
        groups = merger.at(rung.limit)
    else:
        groups = _groups(distinct, rung.level)
        if len(groups) > rung.limit:
            return None
    if groups is None:
        return None
    options = [_sub_pattern(group, rung.mode == PLUS) for group in sorted(groups, key=lambda group: group.key)]
    unique = [option for index, option in enumerate(options) if option not in options[:index]]
    return unique[0] if len(unique) == 1 else Alt(tuple(unique))


# --- the candidates of a Path ----------------------------------------------------------


@dataclass(frozen=True)
class Induced:
    """A candidate Pattern every string of the Path matches under the Validator."""

    pattern: str
    rung: Rung
    alternatives: int


@dataclass
class Induction:
    """What ``induce`` found: the retained candidates in rung order, and the facts for the report."""

    candidates: list[Induced] = field(default_factory=list)
    discarded: list[tuple[str, int]] = field(default_factory=list)  # a candidate, and the strings it does not match
    evaluated: int = 0
    exhausted: bool = False  # whether the attempt budget ended the induction
    sample: SampleInfo | None = None

    def details(self, budget: int) -> dict[str, Any]:
        found: dict[str, Any] = {"candidates_evaluated": self.evaluated}
        if self.exhausted:
            found["attempt_budget_exhausted"] = {"budget": budget, "evaluated": self.evaluated}
        if self.sample is not None:
            found["sample"] = {"sampled": self.sample.sampled, "total": self.sample.total}
        return found


def _unmatched(source: str, strings: Collection[str], ctx: InferenceContext) -> int:
    """How many of the strings the Validator does not match; all of them for a Pattern it cannot compile."""
    try:
        return sum(1 for text in strings if not ctx.validator.matches_pattern(source, text))
    except CompileError:
        return len(strings)


def induce(strings: Collection[str], ctx: InferenceContext, path: Path, *, record: bool = True) -> Induction:
    """The candidate Patterns for the distinct non-flagged strings of a Path (or the keys of a Map Path).

    Candidates are induced rung by rung from the strings, or from a seeded
    uniform sample of ``sample.patterns`` of them when there are more. Each
    is checked against every distinct string with the Validator; one that
    does not match a string is discarded and, with ``record``, written to
    the report with the number of strings it does not match. Induction ends
    when ``patterns.attempt_budget`` candidates have been evaluated.
    """
    found = Induction()
    distinct = code_point_sorted(set(strings))
    if not distinct:
        return found
    size = int(ctx.resources.read(ctx.registry.get(TECHNIQUE).sample_param))
    budget, limit = int(ctx.resources.read(PATTERNS_ATTEMPT_BUDGET)), int(ctx.resources.read(PATTERNS_MAX_ALTERNATIVES))
    chosen, found.sample = sample_indices(len(distinct), size, ctx.rng(TECHNIQUE, render(path)))
    sampled = distinct if found.sample is None else {distinct[index] for index in chosen.tolist()}
    seen: set[str] = set()
    mergers: dict[int, Merger] = {}  # of the sampled strings
    for rung in rungs(limit):
        ast = induce_at(sampled, rung, ctx.scorer, mergers)  # type: ignore[arg-type]
        if ast is None:
            continue
        source = print_pattern(ast)
        if source in seen:
            continue
        if found.evaluated >= budget:
            found.exhausted = True
            break
        seen.add(source)
        found.evaluated += 1
        unmatched = _unmatched(source, distinct, ctx)
        if unmatched:
            found.discarded.append((source, unmatched))
            if record:
                ctx.report.rejected("pattern", path, source, REJECTS_STRINGS, details={"technique": TECHNIQUE, "rejected_strings": unmatched, "rung": rung.to_json()})
        else:
            found.candidates.append(Induced(source, rung, len(alternatives(ast))))
    return found


def reinduce(strings: Collection[str], ctx: InferenceContext, path: Path = ()) -> str | None:
    """A Pattern for the strings of a Pattern that failed, the failing ones included, or ``None``.

    It is the candidate of ``induce`` with the lowest description length
    over the strings, the one of fewer sub-patterns and then the earlier
    rung on a tie. Nothing is written to the report: the relaxation that
    offers the Pattern records it.
    """
    distinct = dict.fromkeys(code_point_sorted(set(strings)), 1)
    candidates = induce(distinct, ctx, path, record=False).candidates
    if not candidates:
        return None
    scorer = ctx.scorer
    assert scorer is not None
    best = min(enumerate(candidates), key=lambda held: (scorer.pattern_bits(held[1].pattern, distinct), held[1].alternatives, held[0]))
    return best[1].pattern
