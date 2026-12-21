"""The Labeling_Functions and their Learned_Thresholds (task 49.1)."""

from __future__ import annotations

import ast
import inspect
from pathlib import Path

import numpy as np
import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.thresholds import LABELING_PREFIX, LABELING_VOTES, list_thresholds
from jsinfer.learn import labeling_functions
from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labeling_functions import ABSTAIN, LABELING_FUNCTIONS, LabelingFunction, check_functions, function_of, functions_of, vote_matrix
from jsinfer.learn.labels import JUDGMENT_CLASSES

LABELING = {name: spec for name, spec in thresholds.THRESHOLDS.items() if spec.trainer_only}


def vector(kind: str, **values: float) -> np.ndarray:
    names = feature_spec()["entries"][kind]["features"]
    assert set(values) <= set(names)
    return np.array([values.get(name, 0.0) for name in names], dtype=np.float64)


def test_every_function_has_an_identifier_of_its_own_and_a_named_source() -> None:
    assert len({function.id for function in LABELING_FUNCTIONS}) == len(LABELING_FUNCTIONS)
    assert all(function.source and function.kind in JUDGMENT_CLASSES for function in LABELING_FUNCTIONS)
    with pytest.raises(ValueError, match="defined twice"):
        check_functions([LABELING_FUNCTIONS[0], LABELING_FUNCTIONS[0]])


def test_each_kind_has_three_or_more_and_one_of_them_compares_description_lengths() -> None:
    for kind in JUDGMENT_CLASSES:
        held = functions_of(kind)
        assert len(held) >= 3 and [function.id for function in held if not function.thresholds] == [f"mdl_{kind}"]  # noqa: PLR2004
    assert sum(len(functions_of(kind)) for kind in JUDGMENT_CLASSES) == len(LABELING_FUNCTIONS)
    assert {function.id for function in LABELING_FUNCTIONS} >= {
        "jxplain_key_entropy", "key_pattern", "jsonoid_dynamic_object", "key_set_stability", "good_turing_keys", "jxplain_fixed_length",
        "positional_type_entropy", "distinct_ratio", "chao1_ratio", "jsonoid_enum", "key_set_jaccard", "discriminator_presence",
    }  # fmt: skip


def test_the_thresholds_are_registered_for_the_trainer_alone() -> None:
    assert sorted(LABELING) == sorted(name for function in LABELING_FUNCTIONS for name in function.thresholds)
    for function in LABELING_FUNCTIONS:
        for name in function.thresholds:
            spec = LABELING[name]
            assert name.startswith(f"{LABELING_PREFIX}{function.id}.") and function_of(name) is function and spec.group == LABELING_PREFIX + function.id
            assert (spec.technique, spec.decision_point, spec.objective) == ("decide.weak_supervision", "judgment_model", LABELING_VOTES)
            assert spec.grid is not None and not spec.integer and spec.admissible[0] < spec.admissible[1]
    # No run reads one: the Technique is in effect without them, and the enumeration of a bundle leaves them out.
    assert thresholds.read_by("decide.weak_supervision", "judgment_model") == [] and registry.TECHNIQUES["decide.weak_supervision"].thresholds == ()
    assert all(not name.startswith(LABELING_PREFIX) for spec in registry.TECHNIQUES.values() for name in spec.thresholds)


def test_the_enumeration_of_a_bundle_leaves_them_out(empty_bundle: Path) -> None:
    assert not [listed.name for listed in list_thresholds(ModelBundle.open(empty_bundle)) if listed.name.startswith(LABELING_PREFIX)]


@pytest.mark.parametrize("function", LABELING_FUNCTIONS, ids=lambda function: function.id)
def test_a_vote_is_a_class_of_the_kind_or_an_abstention(function: LabelingFunction) -> None:
    stream = np.random.default_rng(7)
    dimension, classes = feature_spec()["entries"][function.kind]["dimension"], len(JUDGMENT_CLASSES[function.kind])
    seen = set()
    for _ in range(200):
        features = stream.normal(scale=stream.choice([0.01, 1.0, 100.0]), size=dimension)
        cuts = {name: float(stream.choice([*LABELING[name].admissible, features.mean()])) for name in function.thresholds}
        vote = function.vote(features, cuts)
        assert vote == ABSTAIN or vote in range(classes)
        seen.add(vote)
        # Without a value for one of its Learned_Thresholds it abstains, and it reads no other.
        assert all(function.vote(features, {other: value for other, value in cuts.items() if other != name}) == ABSTAIN for name in cuts)
        assert function.vote(features, {**cuts, "lf.another.cut": 1.0}) == vote
    assert seen - {ABSTAIN}


def test_an_mdl_function_votes_the_shorter_outcome_and_abstains_on_a_tie() -> None:
    for kind in JUDGMENT_CLASSES:
        (function,) = [function for function in functions_of(kind) if function.id == f"mdl_{kind}"]
        votes = [function.vote(vector(kind, mdl_difference=difference), {}) for difference in (-3.5, -1e-300, 0.0, 1e-300, 2.0)]
        assert votes == [0, 0, ABSTAIN, 1, 1]  # class 0 is shorter where the difference is below 0


def test_each_heuristic_votes_as_it_is_described() -> None:
    def vote(identifier: str, cuts: dict[str, float], **features: float) -> int:
        (function,) = [function for function in LABELING_FUNCTIONS if function.id == identifier]
        return function.vote(vector(function.kind, **features), {f"lf.{identifier}.{name}": value for name, value in cuts.items()})

    assert [vote("jxplain_key_entropy", {"min_entropy": 3.0}, key_entropy=held) for held in (3.0, 3.5)] == [0, 1]
    assert [vote("key_pattern", {"min_share": 0.5}, uuid_keys=held) for held in (0.5, 0.9)] == [ABSTAIN, 1]
    assert vote("key_pattern", {"min_share": 0.5}, integer_keys=0.2, hex_keys=0.6) == 1
    dynamic = {"max_type_entropy": 0.5, "min_keys": 10.0}
    assert [vote("jsonoid_dynamic_object", dynamic, keys=keys, value_type_entropy=entropy) for keys, entropy in ((11, 0.5), (10, 0.0), (50, 0.6))] == [1, 0, 0]
    assert [vote("key_set_stability", {"min_stability": 0.8}, stability=held) for held in (0.8, 1.0)] == [1, 0]
    assert [vote("good_turing_keys", {"max_unseen_mass": 0.1}, good_turing=held) for held in (0.1, 0.3)] == [0, 1]
    fixed = {"min_kinds": 1.0, "min_modal_share": 0.9}
    assert [vote("jxplain_fixed_length", fixed, modal_length=share, element_kinds=kinds) for share, kinds in ((1.0, 2), (1.0, 1), (0.9, 3))] == [0, 1, 1]
    assert [vote("positional_type_entropy", {"max_gain": -0.5}, position_type_gain=held) for held in (-1.0, 0.0)] == [0, 1]
    assert [vote("distinct_ratio", {"max_ratio": 0.5}, distinct_ratio=held) for held in (0.5, 0.75)] == [0, 1]
    assert [vote("chao1_ratio", {"max_ratio": 1.5}, chao1_ratio=held) for held in (1.0, 4.0)] == [0, 1]
    assert [vote("jsonoid_enum", {"max_values": 10.0}, S_obs=held) for held in (10, 11)] == [0, 1]
    assert [vote("key_set_jaccard", {"min_jaccard": 0.5}, jaccard_mean=held) for held in (0.5, 0.75)] == [1, 0]
    assert [vote("discriminator_presence", {"min_information": 0.5}, value_information=held) for held in (0.25, 1.0)] == [ABSTAIN, 1]


def test_the_vote_matrix_has_a_column_for_each_function_and_abstentions_without_a_threshold() -> None:
    kind = "closed_or_open_enum"
    features = np.stack([vector(kind, distinct_ratio=0.9, S_obs=30, mdl_difference=1.0), vector(kind, distinct_ratio=0.1, S_obs=3, mdl_difference=-1.0)])
    cuts = {"lf.distinct_ratio.max_ratio": 0.5, "lf.jsonoid_enum.max_values": 10.0}
    held = vote_matrix(functions_of(kind), features, cuts)
    assert [function.id for function in functions_of(kind)] == ["distinct_ratio", "chao1_ratio", "jsonoid_enum", f"mdl_{kind}"]
    assert held.tolist() == [[1, ABSTAIN, 1, 1], [0, ABSTAIN, 0, 0]] and held.dtype == np.int64
    assert vote_matrix(functions_of(kind), features[:0], cuts).shape == (0, 4)


def test_a_function_that_votes_no_class_of_its_kind_is_refused() -> None:
    wrong = LabelingFunction("wrong", "tuple_or_list", "none", (), lambda read, cuts: 2)
    with pytest.raises(ValueError, match="no class of tuple_or_list"):
        wrong.vote(vector("tuple_or_list"), {})
    with pytest.raises(ValueError, match="not a Learned_Threshold registered for it"):
        check_functions([LabelingFunction("wrong", "tuple_or_list", "none", ("lf.distinct_ratio.max_ratio",), lambda read, cuts: 0)])


def test_the_module_compares_with_no_number_of_its_own() -> None:
    """A source lint: no comparison in the module has a number written in it, so every cut-off is a Learned_Threshold."""
    tree = ast.parse(inspect.getsource(labeling_functions))
    written = [
        (node.lineno, ast.unparse(node))
        for node in ast.walk(tree)
        if isinstance(node, ast.Compare | ast.Match)
        for part in ast.walk(node)
        if isinstance(part, ast.Constant) and isinstance(part.value, int | float | complex) and not isinstance(part.value, bool)
    ]
    assert written == []
    # The lint sees one: a comparison with a literal is found.
    planted = ast.parse("def rule(read, cuts):\n    return 1 if read('keys') > 10 else 0\n")
    assert any(isinstance(part, ast.Constant) and part.value == 10 for node in ast.walk(planted) if isinstance(node, ast.Compare) for part in ast.walk(node))  # noqa: PLR2004
