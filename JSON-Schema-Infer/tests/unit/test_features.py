"""The features of each Judgment_Call kind (task 32.1)."""

from __future__ import annotations

import json
import math
import random
from typing import Any

import numpy as np
import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_dumps
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, key_step
from jsinfer.core.schema_model import SchemaNode
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.engine import Candidate
from jsinfer.learn import features
from jsinfer.learn.features import FEATURE_VERSION, NAME_BUCKETS, feature_spec, featurize, name_bucket, name_tokens, register_featurizer
from jsinfer.learn.labels import JUDGMENT_CLASSES
from jsinfer.mdl.scorer import Score

COMMON = ("mdl_difference", *(f"name_{i}" for i in range(NAME_BUCKETS)), *(f"parent_{i}" for i in range(NAME_BUCKETS)))


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 3), FlagSet())


def under(key: str, values: list[Any], kind: JType | None = None) -> View:
    """The values under one key of as many documents."""
    found = view([{key: value} for value in values]).child_key(key)
    return found if kind is None else found.of_type(kind)


def pair(kind: str, n: int, first: float = 0.0, second: float = 0.0, groups: list[int] | None = None) -> list[Candidate]:
    """One candidate per class, with the description lengths given; class 1 first, since the order must not matter."""
    a, b = JUDGMENT_CLASSES[kind]
    held = None if groups is None else np.array(groups, dtype=np.int64)
    return [Candidate(None, (0,), None, b, score=Score(second, 0, 0, 0, n), groups=held), Candidate(None, (1,), None, a, score=Score(first, 0, 0, 0, n))]


def named(kind: str, vector: np.ndarray) -> dict[str, float]:
    names = feature_spec()["entries"][kind]["features"]
    assert vector.shape == (len(names),) and vector.dtype == np.float64
    return dict(zip(names, vector.tolist(), strict=True))


def own(kind: str, vector: np.ndarray) -> dict[str, float]:
    """The features that only this kind has."""
    return {name: value for name, value in named(kind, vector).items() if name not in COMMON}


def entropy(*shares: float) -> float:
    return -sum(share * math.log2(share) for share in shares)


# --- a hand-computed vector per kind ---------------------------------------------------------------

OBJECTS = [{"12": 1, "2024-01-05": "x"}, {"12": 2.5}, {"deadbeef": None, "12": 3}]


def test_the_features_of_record_or_map(make_ctx) -> None:
    vector = featurize("record_or_map", under("m", OBJECTS), pair("record_or_map", 3), make_ctx())
    assert own("record_or_map", vector) == pytest.approx({
        "objects": 3, "keys": 3, "keys_per_object_mean": 5 / 3, "keys_per_object_std": math.sqrt(2) / 3, "key_entropy": entropy(3 / 5, 1 / 5, 1 / 5),
        "single_keys": 2 / 3, "chao1_ratio": 4 / 3, "integer_keys": 1 / 3, "uuid_keys": 0, "date_keys": 1 / 3, "hex_keys": 1 / 3,
        "key_length_mean": 20 / 3, "key_length_std": math.sqrt(104) / 3, "value_type_entropy": math.log2(3), "jaccard": (1 / 2 + 1 / 3 + 1 / 2) / 3,
    })  # fmt: skip


def test_each_key_weighs_the_same_in_the_value_type_entropy(make_ctx) -> None:
    objects = under("m", [{"a": 1, "b": "x"}, {"a": 2}, {"a": 3}, {"a": "y"}])
    held = own("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 4), make_ctx()))
    assert held["value_type_entropy"] == pytest.approx(entropy(3 / 8, 5 / 8))  # a: ¾ numbers, ¼ strings; b: strings


def test_key_patterns(make_ctx) -> None:
    keys = ["-7", "0012", "1.5", "6F9619FF-8B86-D011-B42D-00CF4FC964FF", "6F9619FF8B86D011", "abcdef0", "2024-1-5", "2024-01-05T00:00:00Z", "²"]
    held = own("record_or_map", featurize("record_or_map", under("m", [dict.fromkeys(keys, 1)]), pair("record_or_map", 1), make_ctx()))
    assert [held[name] * len(keys) for name in ("integer_keys", "uuid_keys", "date_keys", "hex_keys")] == pytest.approx([2, 1, 0, 1])


def test_objects_without_keys_are_alike(make_ctx) -> None:
    for rows, similar in (([{}, {}], 1), ([{"a": 1}], 1), ([{}, {"a": 1}], 0)):
        assert own("record_or_map", featurize("record_or_map", under("m", rows), pair("record_or_map", 1), make_ctx()))["jaccard"] == similar
    held = own("closed_or_open_record", featurize("closed_or_open_record", under("m", [{}, {}]), pair("closed_or_open_record", 2), make_ctx()))
    assert held["stability"] == 1


def test_keys_two_objects_hold_lower_the_number_of_unseen_ones(make_ctx) -> None:
    objects = under("m", [{"a": 1, "b": 1, "c": 1}, {"a": 1}])  # f1 = 2, f2 = 1
    assert own("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 2), make_ctx()))["chao1_ratio"] == (3 + 4 / 2) / 3


def test_the_features_of_closed_or_open_record(make_ctx) -> None:
    vector = featurize("closed_or_open_record", under("m", OBJECTS), pair("closed_or_open_record", 3), make_ctx())
    # In order: {12}, {12, 2024-01-05}, {12, deadbeef}. The halves are the first and third, and the second.
    assert own("closed_or_open_record", vector) == pytest.approx(
        {"objects": 3, "keys": 3, "f1": 2, "f2": 0, "good_turing": 2 / 5, "optional_presence": 1 / 3, "depth": 1, "stability": 1 / 3}
    )


def test_the_halves_share_the_key_sets(make_ctx) -> None:
    objects = under("m", [{"a": 1}] * 10 + [{"b": 1}] * 10)
    held = own("closed_or_open_record", featurize("closed_or_open_record", objects, pair("closed_or_open_record", 20), make_ctx()))
    assert (held["stability"], held["f2"], held["optional_presence"]) == (1.0, 0.0, 0.5)


def test_the_features_of_tuple_or_list(make_ctx) -> None:
    arrays = under("m", [[1, "a"], [2.5, "b", True], [3, "c"], []])
    vector = featurize("tuple_or_list", arrays, pair("tuple_or_list", 4), make_ctx())
    assert own("tuple_or_list", vector) == pytest.approx({
        "length_mean": 7 / 4, "length_std": math.sqrt(19) / 4, "distinct_lengths": 3 / 4, "modal_length": 1 / 2,
        "position_type_gain": -entropy(3 / 7, 3 / 7, 1 / 7), "element_kinds": 3, "maximum_length": 3,
    })  # fmt: skip


def test_position_says_nothing_where_every_position_has_the_same_types(make_ctx) -> None:
    arrays = under("m", [[1, "a"], ["b", 2]])
    assert own("tuple_or_list", featurize("tuple_or_list", arrays, pair("tuple_or_list", 2), make_ctx()))["position_type_gain"] == pytest.approx(0)
    mixed = under("m", [[1, "a", 1], ["b", "a"]])  # positions: 1 bit on two elements, 0 on three; pooled: 2 numbers of 5
    gain = own("tuple_or_list", featurize("tuple_or_list", mixed, pair("tuple_or_list", 2), make_ctx()))["position_type_gain"]
    assert gain == pytest.approx(2 / 5 - entropy(2 / 5, 3 / 5))


def test_the_features_of_closed_or_open_enum(make_ctx) -> None:
    values = under("m", ["ab-12", "ab-12", "ok", 3, None, "ok", "2024-01-05"])
    vector = featurize("closed_or_open_enum", values, pair("closed_or_open_enum", 7), make_ctx())
    assert own("closed_or_open_enum", vector) == pytest.approx({
        "n": 7, "S_obs": 5, "f1": 3, "f2": 2, "good_turing": 3 / 7, "chao1": 7.25, "distinct_ratio": 5 / 7, "chao1_ratio": 7.25 / 5,
        "null_values": 1 / 7, "boolean_values": 0, "number_values": 1 / 7, "string_values": 5 / 7, "string_length_mean": 24 / 5, "identifiers": 2 / 7,
    })  # fmt: skip


def test_what_looks_like_an_identifier(make_ctx) -> None:
    values = ["user_123", "4711", "6F9619FF-8B86-D011-B42D-00CF4FC964FF", "active", "a1", "room 12", "2024-01-05", "v1.2.3"]
    held = own("closed_or_open_enum", featurize("closed_or_open_enum", under("m", values), pair("closed_or_open_enum", 8), make_ctx()))
    assert held["identifiers"] == 3 / 8


GROUPED = [{"t": "a", "x": 1}, {"t": "a", "x": 2}, {"t": "b", "y": 1}, {"t": "b"}, {"t": 1, "x": "s"}]


def test_the_features_of_merge_or_split(make_ctx) -> None:
    vector = featurize("merge_or_split", under("m", GROUPED), pair("merge_or_split", 5, groups=[0, 0, 1, 1, 2]), make_ctx())
    assert own("merge_or_split", vector) == pytest.approx({
        "groups": 3, "jaccard_min": 1 / 3, "jaccard_mean": 5 / 9, "jaccard_max": 1,
        "type_agreement": 1 / 4,  # `t` is a string in two of three groups; `x` is never the same in the two that have it
        "group_entropy": entropy(2 / 5, 2 / 5, 1 / 5),
        "value_information": 4 / 5,  # `t` tells the first two groups apart, on four of five objects
    })  # fmt: skip


def test_a_value_seen_once_predicts_no_group(make_ctx) -> None:
    objects = under("m", [{"id": i, "k": i % 2} for i in range(8)])
    for groups, bits in (([0, 1] * 4, 1.0), ([0, 0, 1, 1] * 2, 0.0)):
        vector = featurize("merge_or_split", objects, pair("merge_or_split", 8, groups=groups), make_ctx())
        assert own("merge_or_split", vector)["value_information"] == pytest.approx(bits)


def test_only_scalars_predict_a_group(make_ctx) -> None:
    objects = under("m", [{"x": [1]}, {"x": [2]}, {"x": 1}, {"x": 1}])
    vector = featurize("merge_or_split", objects, pair("merge_or_split", 4, groups=[0, 0, 1, 1]), make_ctx())
    assert own("merge_or_split", vector)["value_information"] == 0


def test_groups_that_share_no_key_do_not_disagree(make_ctx) -> None:
    vector = featurize("merge_or_split", under("m", [{"x": 1}, {"y": "a"}]), pair("merge_or_split", 2, groups=[0, 1]), make_ctx())
    assert own("merge_or_split", vector)["type_agreement"] == 1 and own("merge_or_split", vector)["jaccard_max"] == 0


def test_an_integer_and_a_number_are_one_type_of_a_key(make_ctx) -> None:
    vector = featurize("merge_or_split", under("m", [{"x": 1}, {"x": 1.5}]), pair("merge_or_split", 2, groups=[0, 1]), make_ctx())
    assert own("merge_or_split", vector)["type_agreement"] == 1


def test_a_split_without_its_groups_is_refused(make_ctx) -> None:
    for groups in (None, [0, 1]):
        with pytest.raises(ValueError, match="candidate Variant of each object"):
            featurize("merge_or_split", under("m", GROUPED), pair("merge_or_split", 5, groups=groups), make_ctx())


# --- what every kind has -----------------------------------------------------------------------------


def test_the_description_lengths_are_compared_per_observation(make_ctx) -> None:
    ctx, objects = make_ctx(), under("m", OBJECTS)
    assert named("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 4, 10, 16), ctx))["mdl_difference"] == -1.5
    assert named("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 0, 10, 16), ctx))["mdl_difference"] == 0
    # A candidate without a score is scored on the view.
    nodes = [SchemaNode(kw={"type": "object"}), SchemaNode(kw={"type": ["object", "null"], "maxProperties": 9})]
    candidates = [Candidate(None, (i,), node, outcome) for i, (node, outcome) in enumerate(zip(nodes, ("record", "map"), strict=True))]
    expected = (ctx.scorer.score(nodes[0], objects).total - ctx.scorer.score(nodes[1], objects).total) / 3
    assert named("record_or_map", featurize("record_or_map", objects, candidates, ctx))["mdl_difference"] == expected != 0


def test_one_candidate_per_class_is_taken(make_ctx) -> None:
    ctx, objects, both = make_ctx(), under("m", OBJECTS), pair("record_or_map", 3, 10, 16)
    bearing = Candidate(None, (2,), None, "record", rejects=(0,), score=Score(1, 1, 1, 1, 3))
    assert featurize("record_or_map", objects, [*both, bearing], ctx).tolist() == featurize("record_or_map", objects, both, ctx).tolist()
    for candidates in (both[:1], [*both, both[0]], pair("tuple_or_list", 3)):
        with pytest.raises(ValueError, match="one candidate for each of"):
            featurize("record_or_map", objects, candidates, ctx)


def test_name_tokens_are_hashed_into_buckets(make_ctx) -> None:
    objects = view([{"shopData": [{"unit_price_unit": {"a": 1}}]}]).child_key("shopData").elements().child_key("unit_price_unit")
    held = named("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 1), make_ctx()))
    for prefix, tokens in (("name", ["unit", "price", "unit"]), ("parent", ["shop", "data"])):
        assert [held[f"{prefix}_{i}"] for i in range(NAME_BUCKETS)] == [sum(name_bucket(token) == i for token in tokens) for i in range(NAME_BUCKETS)]
    assert [name_bucket(token) for token in ("unit", "price", "shop", "id", "é", "\ud800")] == [14, 1, 6, 9, 15, 8]  # changes only with FEATURE_VERSION


def test_the_field_of_a_path_is_its_last_key() -> None:
    a, b = key_step("itemList"), key_step("subItem")
    assert name_tokens(()) == ((), ()) and name_tokens((ELEM_STEP, MAPVAL_STEP)) == ((), ())
    assert name_tokens((a, ELEM_STEP)) == (("item", "list"), ())
    assert name_tokens((a, ELEM_STEP, b, MAPVAL_STEP)) == (("sub", "item"), ("item", "list"))
    assert name_tokens((key_step("x"), a, b)) == (("sub", "item"), ("item", "list"))


# --- values that are always there ---------------------------------------------------------------------


@pytest.mark.parametrize("kind", JUDGMENT_CLASSES)
def test_empty_and_single_row_views_give_finite_values(make_ctx, kind: str) -> None:
    held = {
        "record_or_map": [{}, {"a": 1}], "closed_or_open_record": [{}, {"a": 1}], "tuple_or_list": [[], [1]], "closed_or_open_enum": ["", 1, None, True],
        "merge_or_split": [{}, {"a": 1}, {"a": []}],
    }[kind]  # fmt: skip
    for rows in ([], *([value] for value in held), held):
        chosen = under("m", rows) if rows else under("m", held[:1]).subset(np.zeros(1, dtype=bool))
        vector = featurize(kind, chosen, pair(kind, len(rows), groups=[0] * len(rows)), make_ctx())
        assert np.isfinite(vector).all(), (kind, rows)


def judged(kind: str, rows: list[Any]) -> list[int] | None:
    """A grouping that goes by the rows themselves, so that it moves with them."""
    return [len(row) % 3 for row in rows] if kind == "merge_or_split" else None


@pytest.mark.parametrize("kind", JUDGMENT_CLASSES)
def test_the_order_of_the_rows_does_not_matter(make_ctx, kind: str) -> None:
    draw = random.Random(7)
    scalars = [0.1, 0.2, 0.3, 1, 2, "a", "b-17", None, True, "2024-01-05"]
    for _ in range(4):
        if kind == "tuple_or_list":
            rows: list[Any] = [[draw.choice(scalars) for _ in range(draw.randint(0, 4))] for _ in range(60)]
        elif kind == "closed_or_open_enum":
            rows = [draw.choice(scalars) for _ in range(60)]
        else:
            rows = [{key: draw.choice(scalars) for key in "abcdef" if draw.random() < 0.6} for _ in range(60)]
        ctx, vectors = make_ctx(), []
        for _ in range(3):
            vectors.append(featurize(kind, under("m", rows), pair(kind, 60, groups=judged(kind, rows)), ctx).tolist())
            draw.shuffle(rows)
            rows = [dict(draw.sample(sorted(row.items()), len(row))) if isinstance(row, dict) else row for row in rows]  # the keys too
        assert vectors[0] == vectors[1] == vectors[2]


def test_the_key_sets_are_compared_on_a_seeded_sample(make_ctx, monkeypatch) -> None:
    objects = under("m", [{key: 1 for key in "abcdef" if (i * 7 + ord(key)) % 5} for i in range(60)])

    def jaccard(seed: int) -> float:
        ctx = make_ctx(RunConfiguration.resolve({"seed": seed}))
        return named("record_or_map", featurize("record_or_map", objects, pair("record_or_map", 60), ctx))["jaccard"]

    drawn = [jaccard(seed) for seed in (0, 0, 1, 2)]
    assert drawn[0] == drawn[1] and len(set(drawn)) == 3
    monkeypatch.setattr(features, "JACCARD_PAIRS", 60 * 59 // 2)
    exact = jaccard(0)  # every pair
    assert jaccard(1) == exact and all(abs(value - exact) < 0.05 for value in drawn)


def test_no_object_is_compared_with_itself(make_ctx) -> None:
    ctx, apart = make_ctx(), [{f"k{i}": 1} for i in range(40)]
    assert own("record_or_map", featurize("record_or_map", under("m", apart), pair("record_or_map", 40), ctx))["jaccard"] == 0


def test_each_path_has_a_sample_of_its_own(make_ctx) -> None:
    ctx, rows = make_ctx(), [{key: 1 for key in "abcdef" if (i * 7 + ord(key)) % 5} for i in range(60)]
    first, second = (own("record_or_map", featurize("record_or_map", under(key, rows), pair("record_or_map", 60), ctx))["jaccard"] for key in "mn")
    assert first != second


# --- the specification ----------------------------------------------------------------------------------


def test_the_specification_has_an_entry_per_kind() -> None:
    spec = feature_spec()
    # One entry for each Judgment_Call kind, and the one of the Semantic_Type_Classifier, which has a version of its own.
    assert spec["version"] == FEATURE_VERSION and sorted(spec["entries"]) == sorted([*JUDGMENT_CLASSES, "semantic"])
    for kind, entry in spec["entries"].items():
        if kind == "semantic":
            continue
        assert entry["version"] == FEATURE_VERSION and entry["classes"] == list(JUDGMENT_CLASSES[kind])
        assert entry["dimension"] == len(entry["features"]) == len(set(entry["features"])) and tuple(entry["features"][-len(COMMON) :]) == COMMON
    assert json.loads(canonical_dumps(spec)) == spec


def test_another_featurizer_registers_its_own_entry(monkeypatch) -> None:
    before = feature_spec()
    monkeypatch.setattr(features, "_ENTRIES", dict(features._ENTRIES))
    register_featurizer("another", "7", ["a", "b"], ["none", "email"])
    spec = feature_spec()
    assert spec["entries"].pop("another") == {"version": "7", "dimension": 2, "features": ["a", "b"], "classes": ["none", "email"]}
    assert spec == before
    with pytest.raises(ValueError, match="registered already"):
        register_featurizer("another", "8", ["a"], ["none"])
    with pytest.raises(ValueError, match="registered already"):
        register_featurizer("semantic", "8", ["a"], ["none"])
    with pytest.raises(ValueError, match="names a feature twice"):
        register_featurizer("other", "1", ["a", "a"], ["none"])
