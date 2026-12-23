"""The features a Decision_Model sees at a Judgment_Call (Requirement 22.10).

``featurize`` is called by the Inferrer, through the DecisionEngine, and by the Trainer's featurization pass.
There is no second computation of any feature. A vector depends on the multiset of the Observations of the view,
on the candidates and their scores, on the Path, and, where it samples, on the run's seed; never on the order of
the documents or the worker count. Every value is finite: each ratio has a value for a zero denominator, 0 unless
the text below says otherwise.

Entropies and mutual information are in bits. JSON types are told apart as in an Object_Signature: an integer is a
number. A standard deviation is that of the population.

Every kind
    ``mdl_difference``, the description length of the class 0 outcome less that of class 1, per Observation
    scored; ``name_<i>`` and ``parent_<i>``, how many tokens of the normalized name of the field, and of the field
    around it, BLAKE2b puts into bucket ``i``. The field of a Path is its last key step: elements of an array and
    members of a Map go by the field that holds them.

record_or_map (the objects)
    ``objects``, ``keys``; mean and deviation of the keys per object; ``key_entropy``, of the occurrences over the
    keys; ``single_keys``, the share of keys one object holds; ``chao1_ratio``, Chao1 over the number of keys;
    the share of keys that are an integer, a UUID, a date, or eight or more hexadecimal digits; mean and deviation
    of the key length; ``value_type_entropy``, of the type of a value drawn under a key drawn evenly;
    ``jaccard``, the mean similarity of the key sets of two objects, over all pairs or ``JACCARD_PAIRS`` drawn (1
    when there is no pair). Two empty key sets are alike, here and below.

closed_or_open_record (the objects)
    ``objects``, ``keys``; ``f1`` and ``f2``, the keys one and two objects hold; ``good_turing``, f1 over the
    occurrences; ``optional_presence``, the mean share of objects that hold a key, over the keys some lack;
    ``depth``, the steps of the Path; ``stability``, the Jaccard similarity of the keys of two halves of the
    objects. The canonical order behind the halves is that of the key sets with the even ranks before the odd
    ones, so that each half has its share of every key set.

tuple_or_list (the arrays)
    mean, deviation and maximum of the length; ``distinct_lengths``, over the number of arrays; ``modal_length``,
    the share of arrays of the most frequent length; ``position_type_gain``, the type entropy within the positions
    less that of all elements (0 when position says nothing, negative when it does); ``element_kinds``.

closed_or_open_enum (the scalars)
    ``n``, ``S_obs``, ``f1``, ``f2``, ``good_turing``, ``chao1`` of 15.1; S_obs over n; Chao1 over S_obs; the share
    of each scalar type; mean length of the strings; ``identifiers``, the share of values that are strings like an
    identifier: four or more letters, digits, ``_`` and ``-``, with a digit, and no date.

merge_or_split (the objects, with the candidate Variant of each)
    ``groups``; smallest, mean and largest Jaccard similarity of the key sets of two groups; ``type_agreement``,
    among the pairs of groups that share a key, over all keys, the share with the same types under it (1 when none
    does); ``group_entropy``, of the group sizes; ``value_information``, the largest mutual information of a
    field's scalar value and the group. The last counts the objects whose value another object has too, and weighs
    it by their share of all objects: a value seen once, such as an identifier, predicts nothing.

The Semantic_Type_Classifier has a featurizer of its own, ``semantic_features``, with its own version and its own
entry ``semantic`` in ``feature_spec()``. It sees the strings of a scalar Path, each with its count, and the names
of the field and of the field around it. When there are more than ``SEMANTIC_SAMPLE`` strings, counted with their
repeats, that many are drawn without replacement from the strings in code-point order, so the vector depends on
the multiset of the strings and the stream alone. Over the strings kept:

semantic
    ``char_<class>``, the share of the characters that are a lower-case ASCII letter, an upper-case one, an ASCII
    digit, white space, ASCII punctuation, or any other character; ``has_<mark>``, the share of strings that hold
    ``@ . : / - + # _``; mean, deviation, smallest and largest length in code points; ``distinct_ratio``, the
    distinct strings over the strings; ``parse_integer``, ``parse_decimal`` and ``parse_date``, the share that is
    a whole number, a number with a fraction, or ``YYYY-MM-DD`` in digits; ``format_<name>``, the share that
    satisfies each of the ten Formats under the Validator, and ``format_hostname_dotted``, the share that
    satisfies ``hostname`` and names a host; ``char_entropy``, of the characters; ``name_<i>`` and ``parent_<i>``
    as above.
"""

from __future__ import annotations

import hashlib
import math
import re
import string
from collections import Counter
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any, Final, TypeAlias

import numpy as np

from jsinfer.core.jsonvalue import JType
from jsinfer.core.paths import KEY, Path, render
from jsinfer.core.sampling import sample_indices
from jsinfer.core.stats import Histogram, chao1, enum_statistics, view_stats
from jsinfer.core.views import View, member_positions
from jsinfer.corpus.normalize import normalize_name
from jsinfer.io.validator import Validator
from jsinfer.learn.labels import JUDGMENT_CLASSES, NO_SEMANTIC_TYPE, SEMANTIC_TYPES, JudgmentKind
from jsinfer.values.formats import DOTTED_HOSTNAME, FORMATS, format_masks

if TYPE_CHECKING:
    from jsinfer.decide.context import InferenceContext
    from jsinfer.decide.engine import Candidate

FEATURE_VERSION: Final = "1"
"""Changes with any change to what a feature of a Judgment_Call means; a model trained under another is not used."""

NAME_BUCKETS: Final = 16
JACCARD_PAIRS: Final = 256  # part of the meaning of `jaccard`, so no Resource_Parameter
JACCARD_PURPOSE: Final = "features.jaccard"

ByClass: TypeAlias = "tuple[Candidate, Candidate]"
Featurizer: TypeAlias = "Callable[[View, ByClass, InferenceContext], Mapping[str, float]]"

# ---------------------------------------------------------------------------
# The registry behind `feature_spec`
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class FeatureEntry:
    """What ``feature_spec.json`` records of one featurizer."""

    version: str
    names: tuple[str, ...]
    classes: tuple[str, ...]


_ENTRIES: dict[str, FeatureEntry] = {}


def register_featurizer(name: str, version: str, names: Iterable[str], classes: Iterable[str]) -> FeatureEntry:
    """Add a featurizer to ``feature_spec()``; each has a name of its own."""
    entry = FeatureEntry(version, tuple(names), tuple(classes))
    if name in _ENTRIES:
        raise ValueError(f"the featurizer {name!r} is registered already")
    if len(set(entry.names)) != len(entry.names):
        raise ValueError(f"the featurizer {name!r} names a feature twice")
    _ENTRIES[name] = entry
    return entry


def feature_spec() -> dict[str, Any]:
    """The specification of the running featurizers: what a Model_Bundle records and is compared with when opened."""
    return {
        "version": FEATURE_VERSION,
        "entries": {
            name: {"version": entry.version, "dimension": len(entry.names), "features": list(entry.names), "classes": list(entry.classes)}
            for name, entry in sorted(_ENTRIES.items())
        },
    }


# ---------------------------------------------------------------------------
# Statistics
# ---------------------------------------------------------------------------

_TYPES: Final = len(JType)
# By JType: integers count as numbers.
_TYPE_OF: Final = np.array([int(JType.NUMBER) if kind is JType.INTEGER else int(kind) for kind in JType], dtype=np.int64)

_INTEGER: Final = re.compile(r"-?[0-9]+")
_UUID: Final = re.compile(r"[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}")
_DATE: Final = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")
_HEX: Final = re.compile(r"[0-9a-fA-F]{8,}")
_IDENTIFIER: Final = re.compile(r"(?=[A-Za-z_-]*[0-9])[A-Za-z0-9_-]{4,}")


def _ratio(part: float, whole: float, empty: float = 0.0) -> float:
    return part / whole if whole else empty


def _entropy(counts: Iterable[float]) -> float:
    """Of the distribution proportional to ``counts``."""
    held = [float(count) for count in counts if count > 0]
    total = math.fsum(held)
    return max(0.0, -math.fsum(count / total * math.log2(count / total) for count in held)) if held else 0.0


def _moments(histogram: Histogram) -> tuple[float, float]:
    """Mean and deviation of integers, from exact sums: a sum of floats would depend on their order."""
    values, counts = (array.tolist() for array in histogram)
    n = sum(counts)
    if n == 0:
        return 0.0, 0.0
    total = sum(value * count for value, count in zip(values, counts, strict=True))
    squares = sum(value * value * count for value, count in zip(values, counts, strict=True))
    return total / n, math.sqrt(n * squares - total * total) / n


def _histogram(values: Iterable[int]) -> Histogram:
    return np.unique(np.fromiter(values, dtype=np.int64), return_counts=True)


def _jaccard(first: frozenset[int], second: frozenset[int]) -> float:
    return _ratio(len(first & second), len(first | second), empty=1.0)


def _types(view: View) -> np.ndarray:
    return _TYPE_OF[view.array("jtype").astype(np.int64)]


def _key_sets(objects: View) -> list[tuple[int, ...]]:
    """The keys of each object, the objects in order of their key sets. Key ids are in order of the keys."""
    members = objects.child_map()
    positions, keys = member_positions(objects, members), members.array("key").astype(np.int64)
    order = np.lexsort((keys, positions))
    ends = np.searchsorted(positions[order], np.arange(len(objects) + 1))
    held = keys[order].tolist()
    return sorted(tuple(held[start:end]) for start, end in zip(ends[:-1].tolist(), ends[1:].tolist(), strict=True))


def _mean_jaccard(key_sets: Sequence[tuple[int, ...]], path: Path, ctx: InferenceContext) -> float:
    """Over all pairs of objects when there are few, else over pairs drawn with replacement."""
    n = len(key_sets)
    if n < 2:  # noqa: PLR2004
        return 1.0
    if n * (n - 1) // 2 <= JACCARD_PAIRS:
        pairs = [(i, j) for i in range(n) for j in range(i + 1, n)]
    else:
        stream = ctx.rng(JACCARD_PURPOSE, render(path))
        first, second = stream.integers(0, n, JACCARD_PAIRS), stream.integers(0, n - 1, JACCARD_PAIRS)
        pairs = list(zip(first.tolist(), (second + (second >= first)).tolist(), strict=True))
    return math.fsum(_jaccard(frozenset(key_sets[i]), frozenset(key_sets[j])) for i, j in pairs) / len(pairs)


# ---------------------------------------------------------------------------
# One function per kind
# ---------------------------------------------------------------------------

_FEATURIZERS: dict[JudgmentKind, Featurizer] = {}


def _buckets(prefix: str) -> list[str]:
    return [f"{prefix}_{bucket}" for bucket in range(NAME_BUCKETS)]


def _featurizer(kind: JudgmentKind, *names: str) -> Callable[[Featurizer], Featurizer]:
    register_featurizer(kind, FEATURE_VERSION, (*names, "mdl_difference", *_buckets("name"), *_buckets("parent")), JUDGMENT_CLASSES[kind])

    def register(compute: Featurizer) -> Featurizer:
        _FEATURIZERS[kind] = compute
        return compute

    return register


@_featurizer(
    "record_or_map", "objects", "keys", "keys_per_object_mean", "keys_per_object_std", "key_entropy", "single_keys", "chao1_ratio", "integer_keys",
    "uuid_keys", "date_keys", "hex_keys", "key_length_mean", "key_length_std", "value_type_entropy", "jaccard",
)  # fmt: skip
def _record_or_map(objects: View, candidates: ByClass, ctx: InferenceContext) -> Mapping[str, float]:
    stats, key_sets = view_stats(objects), _key_sets(objects)
    counts = list(stats.key_counts.values())
    names = [objects.store.keys[key] for key in stats.key_ids.tolist()]
    f1, f2 = counts.count(1), counts.count(2)
    per_object, length = _moments(_histogram(map(len, key_sets))), _moments(_histogram(map(len, names)))

    members = objects.child_map()
    under = np.zeros((len(names), _TYPES), dtype=np.int64)  # how many values of each type each key has
    np.add.at(under, (np.searchsorted(stats.key_ids, members.array("key")), _types(members)), 1)
    shares = under / np.maximum(under.sum(axis=1, keepdims=True), 1)

    def matching(pattern: re.Pattern[str]) -> float:
        return _ratio(sum(1 for name in names if pattern.fullmatch(name)), len(names))

    return {
        "objects": len(objects), "keys": len(names), "keys_per_object_mean": per_object[0], "keys_per_object_std": per_object[1],
        "key_entropy": _entropy(counts), "single_keys": _ratio(f1, len(names)), "chao1_ratio": _ratio(chao1(len(names), f1, f2), len(names)),
        "integer_keys": matching(_INTEGER), "uuid_keys": matching(_UUID), "date_keys": matching(_DATE), "hex_keys": matching(_HEX),
        "key_length_mean": length[0], "key_length_std": length[1],
        "value_type_entropy": _entropy(math.fsum(column) for column in shares.T.tolist()), "jaccard": _mean_jaccard(key_sets, objects.path, ctx),
    }  # fmt: skip


@_featurizer("closed_or_open_record", "objects", "keys", "f1", "f2", "good_turing", "optional_presence", "depth", "stability")
def _closed_or_open_record(objects: View, candidates: ByClass, ctx: InferenceContext) -> Mapping[str, float]:
    counts, n, key_sets = list(view_stats(objects).key_counts.values()), len(objects), _key_sets(objects)
    optional = [count for count in counts if count < n]
    halves = [frozenset(key for keys in half for key in keys) for half in (key_sets[::2], key_sets[1::2])]
    return {
        "objects": n, "keys": len(counts), "f1": counts.count(1), "f2": counts.count(2), "good_turing": _ratio(counts.count(1), sum(counts)),
        "optional_presence": _ratio(sum(optional), n * len(optional)), "depth": len(objects.path), "stability": _jaccard(*halves),
    }  # fmt: skip


@_featurizer(
    "tuple_or_list", "length_mean", "length_std", "distinct_lengths", "modal_length", "position_type_gain", "element_kinds", "maximum_length"
)  # fmt: skip
def _tuple_or_list(arrays: View, candidates: ByClass, ctx: InferenceContext) -> Mapping[str, float]:
    lengths = view_stats(arrays).array_sizes
    (mean, std), elements = _moments(lengths), arrays.elements()
    types = np.zeros((int(lengths[0].max(initial=0)), _TYPES), dtype=np.int64)  # the elements of each type at each position
    np.add.at(types, (elements.array("pos").astype(np.int64), _types(elements)), 1)
    pooled = types.sum(axis=0).tolist()
    within = math.fsum(sum(row) * _entropy(row) for row in types.tolist())
    return {
        "length_mean": mean, "length_std": std, "distinct_lengths": _ratio(len(lengths[0]), len(arrays)),
        "modal_length": _ratio(int(lengths[1].max(initial=0)), len(arrays)),
        "position_type_gain": _ratio(within, len(elements)) - _entropy(pooled), "element_kinds": sum(1 for count in pooled if count),
        "maximum_length": len(types),
    }  # fmt: skip


_SCALARS: Final = {"null": JType.NULL, "boolean": JType.BOOLEAN, "number": JType.NUMBER, "string": JType.STRING}


def _is_identifier(value: str) -> bool:
    return _IDENTIFIER.fullmatch(value) is not None and _DATE.fullmatch(value) is None


@_featurizer(
    "closed_or_open_enum", "n", "S_obs", "f1", "f2", "good_turing", "chao1", "distinct_ratio", "chao1_ratio", *(f"{name}_values" for name in _SCALARS),
    "string_length_mean", "identifiers",
)  # fmt: skip
def _closed_or_open_enum(view: View, candidates: ByClass, ctx: InferenceContext) -> Mapping[str, float]:
    statistics, stats = enum_statistics(view), view_stats(view)
    n, distinct, seen = (statistics.n, statistics.s_obs, statistics.as_details()) if statistics is not None else (0, 0, {})
    types = np.bincount(_types(view), minlength=_TYPES).tolist()
    ids, counts = stats.value_counts
    values = [(view.store.values[value_id], count) for value_id, count in zip(ids.tolist(), counts.tolist(), strict=True)]
    return {
        **{name: seen.get(name, 0) for name in ("n", "S_obs", "f1", "f2", "good_turing", "chao1")},
        "distinct_ratio": _ratio(distinct, n), "chao1_ratio": _ratio(seen.get("chao1", 0), distinct),
        **{f"{name}_values": _ratio(types[kind], n) for name, kind in _SCALARS.items()},
        "string_length_mean": _moments(stats.string_lengths)[0],
        "identifiers": _ratio(sum(count for value, count in values if isinstance(value, str) and _is_identifier(value)), n),
    }  # fmt: skip


def _same_pairs(counts: np.ndarray) -> int:
    return int((counts * (counts - 1) // 2).sum())


def _information(values: np.ndarray, groups: np.ndarray) -> float:
    """The mutual information of two columns of integers, each from 0 up."""
    return max(0.0, _entropy(np.bincount(values)) + _entropy(np.bincount(groups)) - _entropy(np.bincount(values * (int(groups.max()) + 1) + groups)))


@_featurizer(
    "merge_or_split", "groups", "jaccard_min", "jaccard_mean", "jaccard_max", "type_agreement", "group_entropy", "value_information"
)  # fmt: skip
def _merge_or_split(objects: View, candidates: ByClass, ctx: InferenceContext) -> Mapping[str, float]:
    groups = candidates[1].groups
    if groups is None or len(groups) != len(objects):
        raise ValueError("the outcome `split` of merge_or_split carries the candidate Variant of each object of the view")
    sizes = np.bincount(groups)
    members = objects.child_map()
    group = groups[member_positions(objects, members)]
    keys, key = np.unique(members.array("key"), return_inverse=True)

    types = np.zeros((len(sizes), len(keys)), dtype=np.int64)  # a bit for each type a group has under a key
    np.bitwise_or.at(types, (group, key), 1 << _types(members))
    held = (types > 0).astype(np.int64)
    shared = held @ held.T
    union = held.sum(axis=1)[:, None] + held.sum(axis=1)[None, :] - shared
    above = np.triu_indices(len(sizes), 1)
    similar = np.where(union > 0, shared / np.maximum(union, 1), 1.0)[above].tolist() or [1.0]
    agreeing = sum(_same_pairs(np.unique(column[column > 0], return_counts=True)[1]) for column in types.T)

    value, information = members.array("value").astype(np.int64), 0.0
    by_key = np.argsort(key, kind="stable")
    for of_key in np.split(by_key, np.searchsorted(key[by_key], np.arange(1, len(keys)))):
        rows = of_key[value[of_key] >= 0]
        again, counts = np.unique(value[rows], return_inverse=True, return_counts=True)[1:]
        rows, again = rows[counts[again] > 1], again[counts[again] > 1]
        if len(rows):
            information = max(information, _information(again, group[rows]) * len(rows) / len(objects))
    return {
        "groups": len(sizes), "jaccard_min": min(similar), "jaccard_mean": math.fsum(similar) / len(similar), "jaccard_max": max(similar),
        "type_agreement": _ratio(agreeing, _same_pairs(held.sum(axis=0)), empty=1.0), "group_entropy": _entropy(sizes.tolist()),
        "value_information": information,
    }  # fmt: skip


# ---------------------------------------------------------------------------
# The vector
# ---------------------------------------------------------------------------


def name_tokens(path: Path) -> tuple[tuple[str, ...], tuple[str, ...]]:
    """The normalized names of the field of a Path and of the field around it, empty where there is none."""
    names = [step.key for step in path if step.kind == KEY]
    return normalize_name(names[-1]) if names else (), normalize_name(names[-2]) if len(names) > 1 else ()


def name_bucket(token: str) -> int:
    return int.from_bytes(hashlib.blake2b(token.encode("utf-8", "surrogatepass"), digest_size=8).digest(), "big") % NAME_BUCKETS


def _by_class(kind: JudgmentKind, candidates: Sequence[Candidate]) -> ByClass:
    """The candidate of each class, in class order. One that bears exceptions is a variation of an outcome, not the outcome."""
    classes = JUDGMENT_CLASSES[kind]
    held = [[c for c in candidates if c.outcome == name and not c.bears_exceptions] for name in classes]
    if any(len(found) != 1 for found in held):
        raise ValueError(f"{kind} is featurized with one candidate for each of {classes}, not {sorted(c.label for c in candidates)}")
    return held[0][0], held[1][0]


def featurize(kind: JudgmentKind, view: View, candidates: Sequence[Candidate], ctx: InferenceContext) -> np.ndarray:
    """The feature vector of a Judgment_Call: as many finite floats as ``feature_spec()`` names for the kind, in its order.

    ``view`` is the view the Judgment_Call is resolved on and ``candidates`` the ones offered there, one for each
    class of the kind.
    """
    pair = _by_class(kind, candidates)
    values = dict(_FEATURIZERS[kind](view, pair, ctx))
    first, second = (c.score if c.score is not None else ctx.scorer.score(c.node, view) for c in pair)  # type: ignore[union-attr,arg-type]
    values["mdl_difference"] = _ratio(first.total - second.total, first.n_scored)
    for prefix, tokens in zip(("name", "parent"), name_tokens(view.path), strict=True):
        values.update(dict.fromkeys(_buckets(prefix), 0))
        for token in tokens:
            values[f"{prefix}_{name_bucket(token)}"] += 1
    names = _ENTRIES[kind].names
    if len(values) != len(names):
        raise ValueError(f"{kind} gives the features {sorted(values)}, not those it is registered with")
    return np.array([values[name] for name in names], dtype=np.float64)


# ---------------------------------------------------------------------------
# The features of the Semantic_Type_Classifier
# ---------------------------------------------------------------------------

SEMANTIC: Final = "semantic"
"""The name of the entry of ``semantic_features`` in ``feature_spec()``."""

SEMANTIC_VERSION: Final = "1"
"""Changes with any change to what a feature of the Semantic_Type_Classifier means, to the sample, or to its classes."""

SEMANTIC_SAMPLE: Final = 1000  # part of the meaning of every feature, so no Resource_Parameter
SEMANTIC_CLASSES: Final = (*SEMANTIC_TYPES, NO_SEMANTIC_TYPE)
"""The semantic types a field can be labeled with: the ten Formats, the types mapped to a Pattern, and ``none``."""

_CHARACTER_CLASSES: Final = ("lower", "upper", "digit", "space", "punctuation", "other")
_MARKS: Final = {"at": "@", "dot": ".", "colon": ":", "slash": "/", "hyphen": "-", "plus": "+", "hash": "#", "underscore": "_"}
_PUNCTUATION: Final = frozenset(string.punctuation)
_DECIMAL: Final = re.compile(r"-?[0-9]+\.[0-9]+(?:[eE][-+]?[0-9]+)?")

SEMANTIC_FEATURES: Final = (
    *(f"char_{name}" for name in _CHARACTER_CLASSES), *(f"has_{name}" for name in _MARKS),
    "length_mean", "length_std", "length_min", "length_max", "distinct_ratio", "parse_integer", "parse_decimal", "parse_date",
    *(f"format_{name}" for name in FORMATS), "format_hostname_dotted", "char_entropy", *_buckets("name"), *_buckets("parent"),
)  # fmt: skip
register_featurizer(SEMANTIC, SEMANTIC_VERSION, SEMANTIC_FEATURES, SEMANTIC_CLASSES)


def _character_class(char: str) -> str:
    if "a" <= char <= "z":
        return "lower"
    if "A" <= char <= "Z":
        return "upper"
    if "0" <= char <= "9":
        return "digit"
    if char.isspace():
        return "space"
    return "punctuation" if char in _PUNCTUATION else "other"


def semantic_sample(strings: Mapping[str, int], stream: Callable[[], np.random.Generator]) -> list[tuple[str, int]]:
    """The strings the features are computed over, each with its count, in code-point order.

    All of them when their counts sum to at most ``SEMANTIC_SAMPLE``, and ``stream`` is not called then; otherwise
    that many, drawn without replacement from the stream it gives.
    """
    held = sorted((text, int(count)) for text, count in strings.items() if count > 0)
    ends = np.cumsum([count for _, count in held], dtype=np.int64)
    total = int(ends[-1]) if held else 0
    if total <= SEMANTIC_SAMPLE:
        return held
    drawn, _ = sample_indices(total, SEMANTIC_SAMPLE, stream())
    kept = np.bincount(np.searchsorted(ends, drawn, side="right"), minlength=len(held)).tolist()
    return [(text, count) for (text, _), count in zip(held, kept, strict=True) if count]


def semantic_features(
    strings: Mapping[str, int], name: str | None, parent: str | None, validator: Validator, stream: Callable[[], np.random.Generator]
) -> np.ndarray:
    """The feature vector of the Semantic_Type_Classifier for the strings of a scalar Path: as many finite floats
    as ``feature_spec()`` names for ``semantic``, in its order.

    ``strings`` are the distinct strings with their counts, ``name`` the field and ``parent`` the field around it
    (``None`` or empty where there is none), and ``stream`` gives the random stream of the Path, which is asked
    for only when the strings are sampled. The Trainer and the Inferrer both call this, and nothing else computes
    a feature of the classifier. Raises ``ValueError`` without a string.
    """
    sample = semantic_sample(strings, stream)
    n = sum(count for _, count in sample)
    if n == 0:
        raise ValueError("the Semantic_Type_Classifier is asked about a Path with at least one string")
    characters: Counter[str] = Counter()
    lengths: Counter[int] = Counter()
    marks, parses = dict.fromkeys(_MARKS, 0), {"integer": 0, "decimal": 0, "date": 0}
    for text, count in sample:
        lengths[len(text)] += count
        for char, times in Counter(text).items():
            characters[char] += times * count
        for mark, char in _MARKS.items():
            marks[mark] += count if char in text else 0
        for kind, pattern in (("integer", _INTEGER), ("decimal", _DECIMAL), ("date", _DATE)):
            parses[kind] += count if pattern.fullmatch(text) else 0
    classes = dict.fromkeys(_CHARACTER_CLASSES, 0)
    for char, times in characters.items():
        classes[_character_class(char)] += times
    written = sum(characters.values())
    sizes = sorted(lengths)
    mean, deviation = _moments((np.array(sizes, dtype=np.int64), np.array([lengths[size] for size in sizes], dtype=np.int64)))
    masks = format_masks((text for text, _ in sample), validator)
    satisfied = {bit: sum(count for text, count in sample if masks[text] & bit) for bit in (*(1 << place for place in range(len(FORMATS))), DOTTED_HOSTNAME)}
    values: dict[str, float] = {
        **{f"char_{kind}": _ratio(classes[kind], written) for kind in _CHARACTER_CLASSES},
        **{f"has_{mark}": marks[mark] / n for mark in _MARKS},
        "length_mean": mean, "length_std": deviation, "length_min": sizes[0], "length_max": sizes[-1],
        "distinct_ratio": len(sample) / n,
        **{f"parse_{kind}": found / n for kind, found in parses.items()},
        **{f"format_{fmt}": satisfied[1 << place] / n for place, fmt in enumerate(FORMATS)},
        "format_hostname_dotted": satisfied[DOTTED_HOSTNAME] / n,
        "char_entropy": _entropy(characters.values()),
    }  # fmt: skip
    for prefix, held in (("name", name), ("parent", parent)):
        values.update(dict.fromkeys(_buckets(prefix), 0))
        for token in normalize_name(held or ""):
            values[f"{prefix}_{name_bucket(token)}"] += 1
    return np.array([values[feature] for feature in SEMANTIC_FEATURES], dtype=np.float64)
