"""The Labeling_Functions of weak supervision (Requirement 23 criterion 1).

A Labeling_Function is an existing heuristic for one Judgment_Call kind, written as a vote: a class of the kind, or
an abstention. Class 0 is the first outcome of the kind (Record, Closed, Tuple, Closed, Merge), as in
``learn.labels.JUDGMENT_CLASSES``.

What a function reads
    The feature vector ``learn.features.featurize`` gives at the Judgment_Call, by the names of ``feature_spec()``,
    and nothing else. The statistics of a heuristic (the entropy of the keys, Chao1, the similarity of key sets, the
    difference of the description lengths) are therefore the ones the Decision_Models see, computed once.

Cut-offs
    A function compares a statistic with a Learned_Threshold ``lf.<id>.<name>``, registered in
    ``config.thresholds`` and fitted by the Trainer on validation-split synthetic examples. No number is written
    here to compare with. A function votes only when it is given a value for each of its Learned_Thresholds; the
    function of an omitted one abstains at every Path. An MDL function has no Learned_Threshold: it votes the
    outcome whose description length is shorter, by the sign of ``mdl_difference``, and abstains when the two are
    equal.

The functions
    record_or_map
        ``jxplain_key_entropy``: many keys of even frequency are the keys of a Map (JXPlain's key-space entropy).
        ``key_pattern``: keys that are integers, UUIDs, dates or hexadecimal strings are data, so a Map; other keys
        say nothing. ``jsonoid_dynamic_object``: many keys whose values are of one type are a Map (JSONoid's
        dynamic-object rule), anything else a Record.
    closed_or_open_record
        ``key_set_stability``: two halves of the objects with the same keys are a Closed Record.
        ``good_turing_keys``: a large Good-Turing mass of unseen keys is an Open Record.
    tuple_or_list
        ``jxplain_fixed_length``: arrays of one length with elements of several types are a Tuple (JXPlain).
        ``positional_type_entropy``: types that the position explains are a Tuple.
    closed_or_open_enum
        ``distinct_ratio``: many distinct values among the values are an Open Enum. ``chao1_ratio``: an estimate of
        the values far above those seen is an Open Enum. ``jsonoid_enum``: few distinct values are a Closed Enum
        (JSONoid's enum rule).
    merge_or_split
        ``key_set_jaccard``: groups with similar key sets merge. ``discriminator_presence``: a field whose value
        tells the groups apart splits them; without one the function abstains.
    Each kind also has its MDL function, ``mdl_<kind>``.
"""

from __future__ import annotations

from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, field
from typing import Final

import numpy as np

from jsinfer.config import thresholds as registry
from jsinfer.config.thresholds import LABELING_PREFIX
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES, JudgmentKind

ABSTAIN: Final = -1

Read = Callable[[str], float]
"""The value of a feature of the Judgment_Call, by its name."""
Statistic = Callable[[Read], float]
Rule = Callable[[Read, Mapping[str, float]], int]
"""``rule(read, cuts)``: the vote, from the features and the Learned_Thresholds of the function by name."""

_INDEX: Final = {kind: {name: at for at, name in enumerate(feature_spec()["entries"][kind]["features"])} for kind in JUDGMENT_CLASSES}
_SHORTER: Final = {-1.0: 0, 1.0: 1}  # by the sign of the description length of class 0 less that of class 1


def reader(kind: JudgmentKind, features: np.ndarray) -> Read:
    """The features of one Judgment_Call of the kind, by name."""
    index = _INDEX[kind]
    return lambda name: float(features[index[name]])


@dataclass(frozen=True)
class LabelingFunction:
    """One heuristic as a vote."""

    id: str
    kind: JudgmentKind
    source: str  # the heuristic it is
    thresholds: tuple[str, ...]  # the Learned_Thresholds it reads
    rule: Rule = field(repr=False, compare=False)
    statistics: Mapping[str, Statistic] = field(default_factory=dict, repr=False, compare=False)  # by Learned_Threshold: what it is compared with

    def vote(self, features: np.ndarray, thresholds: Mapping[str, float]) -> int:
        """A class index of the kind, or ``ABSTAIN``; ``ABSTAIN`` when a Learned_Threshold of the function has no value."""
        if any(thresholds.get(name) is None for name in self.thresholds):
            return ABSTAIN
        found = self.rule(reader(self.kind, features), thresholds)
        if found != ABSTAIN and found not in range(len(JUDGMENT_CLASSES[self.kind])):
            raise ValueError(f"Labeling_Function {self.id!r} votes {found!r}, which is no class of {self.kind}")
        return found


def _feature(name: str) -> Statistic:
    return lambda read: read(name)


def _cut(identifier: str, kind: JudgmentKind, source: str, name: str, statistic: Statistic, above: int, below: int) -> LabelingFunction:
    """A function that votes ``above`` where the statistic is larger than its one Learned_Threshold, else ``below``."""
    full = f"{LABELING_PREFIX}{identifier}.{name}"
    return LabelingFunction(identifier, kind, source, (full,), lambda read, cuts: above if statistic(read) > cuts[full] else below, {full: statistic})


def _mdl(kind: JudgmentKind) -> LabelingFunction:
    def rule(read: Read, cuts: Mapping[str, float]) -> int:
        return _SHORTER.get(float(np.sign(read("mdl_difference"))), ABSTAIN)

    return LabelingFunction(f"mdl_{kind}", kind, f"MDL comparison of {' and '.join(JUDGMENT_CLASSES[kind])}", (), rule)


def _data_keys(read: Read) -> float:
    return max(read(name) for name in ("integer_keys", "uuid_keys", "date_keys", "hex_keys"))


def _jsonoid_dynamic_object() -> LabelingFunction:
    identifier = "jsonoid_dynamic_object"
    most, least = f"{LABELING_PREFIX}{identifier}.max_type_entropy", f"{LABELING_PREFIX}{identifier}.min_keys"

    def rule(read: Read, cuts: Mapping[str, float]) -> int:
        return 1 if read("keys") > cuts[least] and read("value_type_entropy") <= cuts[most] else 0

    return LabelingFunction(
        identifier, "record_or_map", "JSONoid dynamic-object rule", (most, least), rule, {most: _feature("value_type_entropy"), least: _feature("keys")}
    )


def _jxplain_fixed_length() -> LabelingFunction:
    identifier = "jxplain_fixed_length"
    kinds, share = f"{LABELING_PREFIX}{identifier}.min_kinds", f"{LABELING_PREFIX}{identifier}.min_modal_share"

    def rule(read: Read, cuts: Mapping[str, float]) -> int:
        return 0 if read("modal_length") > cuts[share] and read("element_kinds") > cuts[kinds] else 1

    return LabelingFunction(
        identifier, "tuple_or_list", "JXPlain fixed-length heterogeneity rule", (kinds, share), rule,
        {kinds: _feature("element_kinds"), share: _feature("modal_length")},
    )  # fmt: skip


LABELING_FUNCTIONS: Final[tuple[LabelingFunction, ...]] = (
    _cut("jxplain_key_entropy", "record_or_map", "JXPlain key-entropy rule", "min_entropy", _feature("key_entropy"), above=1, below=0),
    _cut("key_pattern", "record_or_map", "key-pattern regularity", "min_share", _data_keys, above=1, below=ABSTAIN),
    _jsonoid_dynamic_object(),
    _mdl("record_or_map"),
    _cut("key_set_stability", "closed_or_open_record", "key-set stability", "min_stability", _feature("stability"), above=0, below=1),
    _cut("good_turing_keys", "closed_or_open_record", "Good-Turing unseen-key mass", "max_unseen_mass", _feature("good_turing"), above=1, below=0),
    _mdl("closed_or_open_record"),
    _jxplain_fixed_length(),
    _cut("positional_type_entropy", "tuple_or_list", "positional type entropy", "max_gain", _feature("position_type_gain"), above=1, below=0),
    _mdl("tuple_or_list"),
    _cut("distinct_ratio", "closed_or_open_enum", "distinct-value ratio", "max_ratio", _feature("distinct_ratio"), above=1, below=0),
    _cut("chao1_ratio", "closed_or_open_enum", "Chao1 over the distinct values seen", "max_ratio", _feature("chao1_ratio"), above=1, below=0),
    _cut("jsonoid_enum", "closed_or_open_enum", "JSONoid enum rule", "max_values", _feature("S_obs"), above=1, below=0),
    _mdl("closed_or_open_enum"),
    _cut("key_set_jaccard", "merge_or_split", "key-set Jaccard similarity", "min_jaccard", _feature("jaccard_mean"), above=0, below=1),
    _cut("discriminator_presence", "merge_or_split", "discriminator presence", "min_information", _feature("value_information"), above=1, below=ABSTAIN),
    _mdl("merge_or_split"),
)
"""Every Labeling_Function, those of a kind together and in the order of their columns in the vote matrix."""


def check_functions(functions: Sequence[LabelingFunction]) -> None:
    """``ValueError`` unless the identifiers are unique and each Learned_Threshold is one of its function, registered
    for the Trainer alone, with a statistic."""
    seen: set[str] = set()
    for function in functions:
        if function.id in seen:
            raise ValueError(f"the Labeling_Function {function.id!r} is defined twice")
        seen.add(function.id)
        for name in function.thresholds:
            held = registry.THRESHOLDS.get(name)
            if held is None or not held.trainer_only or held.group != LABELING_PREFIX + function.id or name not in function.statistics:
                raise ValueError(f"Labeling_Function {function.id!r}: {name!r} is not a Learned_Threshold registered for it")


check_functions(LABELING_FUNCTIONS)
_OWNERS: Final = {name: function for function in LABELING_FUNCTIONS for name in function.thresholds}


def functions_of(kind: JudgmentKind) -> tuple[LabelingFunction, ...]:
    """The Labeling_Functions of a kind, in the order of the columns of its vote matrix."""
    return tuple(function for function in LABELING_FUNCTIONS if function.kind == kind)


def function_of(threshold: str) -> LabelingFunction:
    """The Labeling_Function that reads a Learned_Threshold; ``KeyError`` when none does."""
    return _OWNERS[threshold]


def vote_matrix(functions: Sequence[LabelingFunction], features: np.ndarray, thresholds: Mapping[str, float]) -> np.ndarray:
    """The votes at each Judgment_Call (the rows of ``features``) of each function (the columns), ``ABSTAIN`` included."""
    held = np.full((len(features), len(functions)), ABSTAIN, dtype=np.int64)
    for column, function in enumerate(functions):
        if all(thresholds.get(name) is not None for name in function.thresholds):
            held[:, column] = [function.vote(row, thresholds) for row in features]
    return held
