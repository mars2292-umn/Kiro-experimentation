"""Fitting the Learned_Thresholds, and the objectives for the grouping and the co-occurrence ones (tasks 32.7 and 32.8)."""

from __future__ import annotations

import dataclasses
from typing import Any

import pytest
from threadpoolctl import threadpool_info

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL
from jsinfer.config import thresholds
from jsinfer.config.resources import TRAIN_GRID_STEPS
from jsinfer.config.run_config import RunConfiguration
from jsinfer.config.thresholds import DEPENDENT_REQUIRED_F1, VARIANT_ARI, ThresholdSpec, quantiles_of
from tests.strategies import MDL_OFF
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import ROOT, parse, render
from jsinfer.deps.cooccurrence import cooccurrence, mine
from jsinfer.io.load import load_schema
from jsinfer.learn import fitting
from jsinfer.learn.decision_models import Omission
from jsinfer.learn.fitting import (
    COMPANION_OMITTED, NO_EXAMPLE, NOTHING_RIGHT, OBJECTIVES, TECHNIQUE_OFF, ThresholdRecord, ValidationExample, ValidationExamples, candidate_values,
    dependent_required_f1, fit_threshold, fit_thresholds, grouping_ari, register_objective,
)  # fmt: skip
from jsinfer.learn.labels import derive_labels
from jsinfer.learn.synth import BranchChoice, Distribution, GeneratedCollection, GeneratorConfig, SampledParams, SyntheticGenerator
from jsinfer.learn.trainer import oracle_configuration

CONFIG = oracle_configuration(0)
GROUPING = ("dbscan.eps", "dbscan.min_samples", "hdbscan.min_cluster_size", "lsh.keyset_jaccard")
SUPPORT, CONFIDENCE = "cooccur.min_support", "cooccur.min_confidence"


def collection(schema: Any, documents: list[Any], choices: tuple[BranchChoice, ...] = (), split: str | None = VAL, schema_id: str = "s") -> GeneratedCollection:
    """A collection written by hand, with the labels of its schema."""
    content = canonical_bytes(schema)
    written = tuple(canonical_bytes(document) for document in documents)
    params = SampledParams(len(documents), {}, (0, 0), 0.0)
    return GeneratedCollection(schema_id, 0, split, params, written, derive_labels(load_schema(content), 3), choices, (), content)


# --- the fit ------------------------------------------------------------------------------------------


@pytest.fixture
def toy(monkeypatch: pytest.MonkeyPatch):  # noqa: ANN201
    """``toy(objective, name=..., **spec)`` registers a Learned_Threshold with an objective of its own."""
    monkeypatch.setattr(fitting, "OBJECTIVES", dict(OBJECTIVES))
    monkeypatch.setattr(thresholds, "THRESHOLDS", dict(thresholds.THRESHOLDS))

    def build(objective: Any, name: str = "toy.one", technique: str = "values.bounds", **given: Any) -> ThresholdSpec:
        spec = ThresholdSpec(name, technique, "variant_grouping", f"objective of {name}", **{"admissible": (0.0, 10.0), **given})
        thresholds.register(spec)
        register_objective(spec.objective, objective, lambda held, config, data: examples(*held, training_data=data, config=config))
        return spec

    return build


def examples(*held: GeneratedCollection, training_data: str = "data", config: RunConfiguration = CONFIG) -> ValidationExamples:
    return ValidationExamples(tuple(ValidationExample(one, ROOT, None) for one in held), config, training_data, {"toy.one": [3.0, 1.0, 2.0]})


ONE = collection({}, [1])


def test_the_value_with_the_highest_objective_is_taken(toy) -> None:
    spec = toy(lambda val, spec, value, companions: -abs(value - 4.0), grid=lambda val: [6.0, 3.5, 1.0])
    assert fit_threshold(spec, examples(ONE, ONE)) == ThresholdRecord(
        "toy.one", "values.bounds", "variant_grouping", "objective of toy.one", (0.0, 10.0), 3.5, -0.5, 2, "data"
    )


def test_the_fit_uses_one_thread(toy) -> None:
    seen: set[int] = set()
    fit_threshold(toy(lambda *given: float(seen.update(pool["num_threads"] for pool in threadpool_info()) or 0)), examples(ONE))
    assert seen == {1}


def test_a_tie_goes_to_the_smallest_value(toy) -> None:
    spec = toy(lambda val, spec, value, companions: float(2 <= value <= 7), grid=lambda val: [7, 5, 3, 1])
    found = fit_threshold(spec, examples(ONE))
    assert isinstance(found, ThresholdRecord) and (found.value, found.objective_value) == (3.0, 1.0)


def test_an_f1_of_zero_at_every_value_fits_nothing(toy) -> None:
    # Nothing was decided right at any value, and the tie rule stored the smallest one, which accepts the most.
    zero = toy(lambda val, spec, value, companions: 0.0, grid=lambda val: [7, 5, 3, 1])
    spec = dataclasses.replace(zero, objective="F1 of a toy rule against the source schema")
    register_objective(spec.objective, lambda val, spec, value, companions: 0.0, lambda held, config, data: examples(*held))
    assert fit_threshold(spec, examples(ONE)) == Omission(spec.name, NOTHING_RIGHT)
    # An objective that is no F1 may be 0 where the fit is good (the votes of a Labeling_Function): it is fitted as before.
    found = fit_threshold(zero, examples(ONE))
    assert isinstance(found, ThresholdRecord) and (found.value, found.objective_value) == (0.0, 0.0)
    # And an F1 above 0 at one value is fitted.
    register_objective("F1 of another toy rule", lambda val, spec, value, companions: float(value == 5), lambda held, config, data: examples(*held))  # noqa: PLR2004
    found = fit_threshold(dataclasses.replace(zero, objective="F1 of another toy rule"), examples(ONE))
    assert isinstance(found, ThresholdRecord) and (found.value, found.objective_value) == (5.0, 1.0)
    assert all(name.startswith("F1 ") for name in OBJECTIVES if "F1" in name)  # the rule reads the name of the objective


def test_the_values_tried(toy) -> None:
    """The grid and both ends, in order, each once, and none outside the range."""
    val = examples(ONE)
    spec = ThresholdSpec("x", "values.bounds", "variant_grouping", "o", (1, 9), integer=True, grid=lambda val: [2.4, 2.6, 3, 0.2, 9.7, 8.9])
    tried = candidate_values(spec, val)
    assert tried == [1, 2, 3, 9] and all(type(value) is int for value in tried)
    assert candidate_values(dataclasses.replace(spec, integer=False), val) == [1.0, 2.4, 2.6, 3.0, 8.9, 9.0]
    assert candidate_values(dataclasses.replace(spec, grid=None), val) == [1, 9]

    def objective(val: Any, spec: Any, value: Any, companions: Any) -> float:
        assert type(value) is int
        return float(value == 3)

    found = fit_threshold(toy(objective, integer=True, admissible=(1, 9), grid=spec.grid), val)
    assert isinstance(found, ThresholdRecord) and found.value == 3 and type(found.value) is int


def test_the_grid_has_the_quantiles_of_the_statistic() -> None:
    assert quantiles_of("toy.one")(examples(ONE)) == [1.0] + [2.0] * 16 + [3.0] * 16
    assert quantiles_of("other")(examples(ONE)) == []
    many = dataclasses.replace(examples(ONE), statistics={"x": list(range(1000, -1, -1))})
    found = quantiles_of("x")(many)
    assert len(found) == 33 and found[0] == 0 and found[16] == 500 and found[-1] == 1000 and found == sorted(found)  # noqa: PLR2004
    fewer = dataclasses.replace(many, config=CONFIG.with_flags({TRAIN_GRID_STEPS: 4}))
    assert quantiles_of("x")(fewer) == [0, 250, 500, 750, 1000]
    assert all(spec.grid is not None for spec in thresholds.THRESHOLDS.values())


@pytest.mark.parametrize("split", [TRAIN, HELDOUT, None])
def test_an_example_of_another_split_is_refused(toy, split: str | None) -> None:
    spec = toy(lambda *given: 0.0)
    with pytest.raises(ValueError, match="fitted on the validation split, not on schema other"):
        fit_threshold(spec, examples(ONE, collection({}, [1], split=split, schema_id="other")))


def test_without_an_example_the_threshold_is_omitted(toy) -> None:
    def never(*given: Any) -> float:
        raise AssertionError

    assert fit_threshold(toy(never), examples()) == Omission("toy.one", NO_EXAMPLE)


def test_the_companions_are_fitted_in_order_of_name(toy) -> None:
    seen: dict[str, set[tuple[tuple[str, float], ...]]] = {"toy.a": set(), "toy.b": set(), "toy.c": set()}

    def best(at: float) -> Any:
        def objective(val: Any, spec: ThresholdSpec, value: float, companions: dict[str, float]) -> float:
            seen[spec.name].add(tuple(sorted(companions.items())))
            return -abs(value - at)

        return objective

    for name, at in (("toy.c", 1.0), ("toy.a", 5.0), ("toy.b", 2.0)):
        toy(best(at), name, admissible=(0.5, 9.0), grid=lambda val: [1.0, 2.0, 5.0])
    toy(best(1.0), "toy.other", "values.format")
    seen["toy.other"] = set()
    found = fit_thresholds([ONE], CONFIG, "data", ["toy.c", "toy.other", "toy.b", "toy.a"])
    assert {name: record.value for name, record in found.items()} == {"toy.a": 5.0, "toy.b": 2.0, "toy.c": 1.0, "toy.other": 0.0}  # type: ignore[union-attr]
    assert seen == {
        "toy.a": {(("toy.b", 0.5), ("toy.c", 0.5))}, "toy.b": {(("toy.a", 5.0), ("toy.c", 0.5))}, "toy.c": {(("toy.a", 5.0), ("toy.b", 2.0))},
        "toy.other": {()},
    }  # fmt: skip


def test_an_omission_omits_the_later_ones_of_the_technique(toy, monkeypatch) -> None:
    for name in ("toy.a", "toy.b"):
        toy(lambda *given: 0.0, name)
    toy(lambda *given: 0.0, "toy.c", "values.format")
    # `toy.a` has no example, the others have one.
    monkeypatch.setitem(fitting.OBJECTIVES, "objective of toy.a", (lambda *given: 0.0, lambda held, config, data: examples()))
    found = fit_thresholds([ONE], CONFIG, "data", ["toy.a", "toy.b", "toy.c"])
    assert found["toy.a"] == Omission("toy.a", NO_EXAMPLE) and found["toy.b"] == Omission("toy.b", COMPANION_OMITTED)
    assert isinstance(found["toy.c"], ThresholdRecord)
    off = fit_thresholds([ONE], CONFIG.with_flags({"techniques.values.bounds": False}), "data", ["toy.a", "toy.b", "toy.c"])
    assert off["toy.a"] == Omission("toy.a", TECHNIQUE_OFF) and off["toy.b"] == Omission("toy.b", TECHNIQUE_OFF)
    assert isinstance(off["toy.c"], ThresholdRecord)


def test_an_objective_has_one_registration(toy) -> None:
    spec = toy(lambda *given: 0.0)
    with pytest.raises(ValueError, match="registered twice"):
        register_objective(spec.objective, lambda *given: 1.0, fitting.OBJECTIVES[spec.objective][1])
    fitted: list[str] = []
    toy(lambda *given: fitted.append("a") or 0.0, "toy.a")
    thresholds.register(dataclasses.replace(spec, name="toy.z", objective="nobody's"))
    for attempt in (lambda: fit_thresholds([ONE], CONFIG, "d", ["toy.a", "toy.z"]), lambda: fit_threshold(thresholds.spec("toy.z"), examples(ONE))):
        with pytest.raises(ValueError, match="'toy.z': no objective is registered as \"nobody's\""):
            attempt()
    assert fitted == []


def test_the_record_in_the_bundle() -> None:
    record = ThresholdRecord("n", "t", "k", "o", (0, 4), 3, 0.5, 7, "data")
    assert record.to_json() == {
        "technique": "t", "decision_point": "k", "objective": "o", "admissible": [0, 4], "value": 3, "objective_value": 0.5, "n_examples": 7,
        "training_data": "data",
    }  # fmt: skip


# --- Variant grouping ---------------------------------------------------------------------------------

SHARED = [f"shared{i}" for i in range(6)]
LEFT, RIGHT = ["left1", "left2", "left3"], ["right1", "right2", "right3"]


def record_of(own: list[str]) -> dict[str, Any]:
    names = [*SHARED, *own]
    return {"type": "object", "properties": {name: {"type": "integer"} for name in names}, "required": names[:-1], "additionalProperties": False}


TWO = {"oneOf": [record_of(LEFT), record_of(RIGHT)]}


def planted(split: str = VAL, *, under: str | None = None) -> GeneratedCollection:
    """Two Variants that share six of twelve fields, each with and without its last field, in 400 documents."""
    documents, choices = [], []
    for number in range(400):
        branch = number % 2
        own = (LEFT, RIGHT)[branch][: 3 if number % 4 < 2 else 2]  # noqa: PLR2004
        value = dict.fromkeys([*SHARED, *own], 1)
        documents.append(value if under is None else {under: value})
        choices.append(BranchChoice(number, "" if under is None else f"/{under}", ROOT if under is None else parse(f"$.{under}"), "/oneOf", branch))
    return collection(TWO if under is None else {"properties": {under: TWO}}, documents, tuple(choices), split)


def test_the_fitted_jaccard_threshold_separates_two_variants() -> None:
    """The Variants are 1/2 alike at most and the signatures of one 8/9, so a low threshold links them all."""
    held = planted()
    spec = thresholds.spec("lsh.keyset_jaccard")
    val = OBJECTIVES[VARIANT_ARI][1]([held], CONFIG, "data")
    assert [(example.path, len(example.truth.signatures)) for example in val] == [(ROOT, 4)]
    assert grouping_ari(val, spec, 0.0, {}) == 0.0
    found = fit_thresholds([held], CONFIG, "data", ["lsh.keyset_jaccard"])["lsh.keyset_jaccard"]
    assert isinstance(found, ThresholdRecord) and 0.5 <= found.value <= 8 / 9 and found.objective_value == 1.0 and found.n_examples == 1


def test_the_four_grouping_thresholds_are_fitted_at_their_path() -> None:
    held = [planted(under="at"), planted(TRAIN, under="at")]
    found = fit_thresholds(held, CONFIG, "data", GROUPING)
    assert list(found) == sorted(GROUPING)
    for name, record in found.items():
        assert isinstance(record, ThresholdRecord) and record.n_examples == 1  # the collection of the training split gives none
        assert record.objective_value == 1.0, name
        assert thresholds.spec(name).problem(record.value) is None and record.training_data == "data"
    assert found == fit_thresholds(held, CONFIG, "data", GROUPING)


def test_the_truth_is_the_branch_of_each_object() -> None:
    """An object under two nested choices has a class of its own; one without a choice is no part of the example."""
    documents = [{"a": 1}, {"b": 1}, {"c": 1}, {"d": 1}, {"x": {"a": 1}}]
    nested = (
        BranchChoice(2, "", ROOT, "/oneOf", 1), BranchChoice(0, "", ROOT, "/oneOf", 0), BranchChoice(1, "", ROOT, "/oneOf", 0),
        BranchChoice(1, "", ROOT, "/oneOf/0/anyOf", 1), BranchChoice(0, "", ROOT, "/oneOf/0/anyOf", 0), BranchChoice(4, "/x", parse("$.x"), "/oneOf", 1),
    )  # fmt: skip
    val = OBJECTIVES[VARIANT_ARI][1]([collection({}, documents, nested)], CONFIG, "data")
    assert [render(example.path) for example in val] == ["$", "$.x"]
    assert val[0].truth.of_object == (0, 1, 2) and val[0].truth.signatures.entries == ((("a", "number"),), (("b", "number"),), (("c", "number"),))
    assert val[1].truth.of_object == (0,) and val[1].truth.signatures.objects.path == parse("$.x")
    # One object to a signature and a branch, and no two signatures alike.
    assert val.statistics == {
        "lsh.keyset_jaccard": [0.0] * 3, "dbscan.eps": [1.0] * 3, "dbscan.min_samples": [1, 1, 1, 1, 1, 1, 1, 1], "hdbscan.min_cluster_size": [1] * 4,
    }  # fmt: skip


def test_the_statistics_of_the_planted_variants() -> None:
    val = OBJECTIVES[VARIANT_ARI][1]([planted()], CONFIG, "data")
    assert sorted(val.statistics["lsh.keyset_jaccard"]) == pytest.approx(sorted([8 / 9, 8 / 9, 6 / 12, 6 / 11, 6 / 11, 6 / 10]))
    assert sorted(val.statistics["dbscan.eps"]) == pytest.approx(sorted([1 / 9, 1 / 9, 6 / 12, 5 / 11, 5 / 11, 4 / 10]))
    assert val.statistics["dbscan.min_samples"] == [100, 100, 100, 100, 200, 200] and val.statistics["hdbscan.min_cluster_size"] == [2, 2]


def test_the_objective_is_the_mean_over_the_paths() -> None:
    spec, one = thresholds.spec("lsh.keyset_jaccard"), planted()
    alike = collection({}, [{"a": 1}, {"a": 2}], (BranchChoice(0, "", ROOT, "/oneOf", 0), BranchChoice(1, "", ROOT, "/oneOf", 1)))  # nothing tells them apart
    val = OBJECTIVES[VARIANT_ARI][1]([one, alike], CONFIG, "data")
    assert len(val) == 2 and grouping_ari(val, spec, 0.8, {}) == 0.5  # noqa: PLR2004


def test_the_companion_takes_part() -> None:
    val = OBJECTIVES[VARIANT_ARI][1]([planted()], CONFIG, "data")
    spec = thresholds.spec("dbscan.eps")
    assert grouping_ari(val, spec, 0.2, {"dbscan.min_samples": 2}) == 1.0
    seen = []
    original = fitting.make_context

    def watched(config: Any, bundle: Any) -> Any:
        seen.append({name: bundle.threshold(name) for name in ("dbscan.eps", "dbscan.min_samples")})
        return original(config, bundle)

    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(fitting, "make_context", watched)
        grouping_ari(val, spec, 0.2, {"dbscan.min_samples": 7})
    assert seen == [{"dbscan.eps": 0.2, "dbscan.min_samples": 7}]


def test_without_branches_the_grouping_thresholds_are_omitted() -> None:
    plain = collection(record_of(LEFT), [{"shared0": 1}])
    found = fit_thresholds([plain], CONFIG, "data", GROUPING)
    assert found["dbscan.eps"] == Omission("dbscan.eps", NO_EXAMPLE) and found["dbscan.min_samples"] == Omission("dbscan.min_samples", COMPANION_OMITTED)
    assert found["lsh.keyset_jaccard"] == Omission("lsh.keyset_jaccard", NO_EXAMPLE)
    assert found["hdbscan.min_cluster_size"] == Omission("hdbscan.min_cluster_size", NO_EXAMPLE)


# --- co-occurrence ------------------------------------------------------------------------------------


def record(rules: dict[str, list[str]], required: tuple[str, ...] = (), names: str = "abcdef") -> dict[str, Any]:
    properties = {name: {"type": "integer"} for name in names}
    return {"type": "object", "properties": properties, "required": list(required), "dependentRequired": rules, "additionalProperties": False}


def held_by(*key_sets: str) -> list[Any]:
    """One object per string, holding its letters as keys."""
    return [{key: at for key in keys} for at, keys in enumerate(key_sets)]


PLANTED = held_by(*["ab"] * 25, *["b"] * 3, *["f"] * 20, *["cd"] * 12, "d", "d", "ef")
"""``a`` needs ``b``, seen 25 times; that ``c`` needs ``d`` and ``e`` needs ``f`` is chance, seen 12 times and once."""


def fitted(schema: Any, documents: list[Any], **others: Any) -> dict[str, Any]:
    return fit_thresholds([collection(schema, documents, **others)], CONFIG, "data", [SUPPORT, CONFIDENCE])


def test_the_fitted_support_admits_the_planted_rule() -> None:
    found = fitted(record({"a": ["b"]}), PLANTED)
    assert all(isinstance(held, ThresholdRecord) for held in found.values())
    # Both statistics of the planted rule, the only values tried between those of the rules of chance and the upper end.
    assert found[SUPPORT].value == 25 and found[SUPPORT].objective_value == 1.0  # noqa: PLR2004
    assert found[CONFIDENCE].value == 26 / 27 and found[CONFIDENCE].objective_value == 1.0
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(record({"a": ["b"]}), PLANTED)], CONFIG, "data")
    assert dependent_required_f1(val, thresholds.spec(SUPPORT), 26, {CONFIDENCE: 0.0}) == 0.0
    assert dependent_required_f1(val, thresholds.spec(SUPPORT), 12, {CONFIDENCE: 0.0}) == pytest.approx(2 / 3)  # description length takes `c` too
    assert sorted(val.statistics[SUPPORT]) == [1, 12, 25] and max(val.statistics[CONFIDENCE]) == 26 / 27


def test_the_objective_is_that_of_the_rules_the_technique_writes() -> None:
    """The judgments kept for every Support value are those `cooccurrence` makes at that value."""
    documents = held_by(*["abc"] * 9, *["bc"] * 4, *["f"] * 9, *["cd"] * 6, *["de"] * 5, "abcde", "c", "", "def", "def")
    for schema in (record({"a": ["b"]}), record({"a": ["c"], "b": ["c"]}), record({"d": ["e"], "a": ["b"]}, ("c",))):
        spec = thresholds.spec(SUPPORT)
        kept = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(schema, documents)], CONFIG, "data")
        for value in range(1, 12):
            ctx = fitting._trial(kept, {SUPPORT: value, CONFIDENCE: 0.0}, {"decide.mdl": True})
            truth = kept[0].truth
            assert fitting._emitted(kept, 0, spec, ctx) == [rule.pair for rule in cooccurrence(truth.objects, truth.held, (), ctx)], value


def test_rules_in_another_form_score_the_same() -> None:
    """Three fields that imply one another: the schema lists all six rules, the Technique writes a cycle of three."""
    six = record({"a": ["b", "c"], "b": ["a", "c"], "c": ["a", "b"]})
    documents = held_by(*["abc"] * 15, *["d"] * 10, *["f"] * 10)
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(six, documents)], CONFIG, "data")
    assert len(val[0].truth.rules) == 6 and len(fitting._emitted(val, 0, thresholds.spec(SUPPORT), fitting._trial(val, {SUPPORT: 1, CONFIDENCE: 0.0}, {}))) == 3  # noqa: PLR2004
    assert val.statistics[SUPPORT] == [15] * 6  # one for each candidate
    # The cycle the other way round holds none of the three rules that are written, and implies each.
    other = record({"a": ["c"], "c": ["b"], "b": ["a"]})
    for schema in (six, other):
        assert all(held.objective_value == 1.0 for held in fitted(schema, documents).values())


def test_the_required_lists_count_as_written() -> None:
    """``b`` is in every object: the rule ``a`` needs ``b`` is found in the emitted ``required`` list."""
    documents = held_by(*["abcd"] * 12, *["b"] * 12)
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(record({"a": ["b", "c"], "c": ["d"], "d": ["a"]}), documents)], CONFIG, "data")
    assert dependent_required_f1(val, thresholds.spec(SUPPORT), 1, {CONFIDENCE: 0.0}) == 1.0
    # A value under which no rule is written scores 0, also when the `required` list alone gives some of the declared ones.
    assert dependent_required_f1(val, thresholds.spec(SUPPORT), 100, {CONFIDENCE: 0.0}) == 0.0
    # A rule the declared `required` list implies by itself is no reason for an example.
    assert fitting._cooccurrence_examples([collection(record({"a": ["b"]}, ("b",)), documents)], CONFIG, "data").examples == ()


def test_the_shares_are_pooled_over_the_examples() -> None:
    first = collection(record({"a": ["b"], "c": ["d"]}), held_by(*["ab"] * 12, *["b"] * 4, *["f"] * 12))  # finds one of two
    second = collection(record({}), held_by(*["ab"] * 12, *["b"] * 4, *["f"] * 12))  # emits one that is not declared
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([first, second], CONFIG, "data")
    assert len(val) == 2 and dependent_required_f1(val, thresholds.spec(CONFIDENCE), 0.5, {SUPPORT: 1}) == pytest.approx(0.5)  # noqa: PLR2004
    alone = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([first], CONFIG, "data")
    assert dependent_required_f1(alone, thresholds.spec(CONFIDENCE), 0.5, {SUPPORT: 1}) == pytest.approx(2 / 3)


def test_the_confidence_is_fitted_without_description_length_and_the_support_with_it(monkeypatch) -> None:
    seen = []
    original = fitting.make_context

    def watched(config: Any, bundle: Any) -> Any:
        seen.append((config.techniques["decide.mdl"], bundle.threshold(SUPPORT), bundle.threshold(CONFIDENCE)))
        return original(config, bundle)

    monkeypatch.setattr(fitting, "make_context", watched)
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(record({"a": ["b"]}), PLANTED)], CONFIG, "data")
    dependent_required_f1(val, thresholds.spec(CONFIDENCE), 0.5, {SUPPORT: 1})
    dependent_required_f1(val, thresholds.spec(SUPPORT), 4, {CONFIDENCE: 0.25})
    without = dataclasses.replace(val, config=CONFIG.with_flags(MDL_OFF), cache={})
    dependent_required_f1(without, thresholds.spec(SUPPORT), 4, {CONFIDENCE: 0.25})
    assert seen == [(False, 1, 0.5), (True, 4, 0.25), (True, 4, 0.25)]


def test_where_an_example_of_the_rules_is() -> None:
    """At Paths with one Record subschema and an object: no Map, no Path with Variants, none without an object."""
    rule = record({"a": ["b"]})
    schema = {
        "type": "object", "required": ["one"], "properties": {
            "one": {"anyOf": [rule, {"type": "null"}]}, "list": {"items": {"$ref": "#/$defs/rule"}}, "none": rule, "two": {"anyOf": [rule, record({"c": ["d"]})]},
            "map": {"type": "object", "additionalProperties": rule},
        }, "$defs": {"rule": rule},
    }  # fmt: skip
    documents = [{"one": {"a": 1, "b": 1}, "list": [{"b": 1}, 3], "two": {"a": 1, "b": 1}, "map": {"k": {"a": 1, "b": 1}}}, {"one": None, "none": 4}]
    val = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(schema, documents), collection(schema, documents, split=TRAIN)], CONFIG, "data")
    assert [render(example.path) for example in val] == ["$", "$.list[*]", "$.map{*}", "$.one"]
    assert [example.truth.rules for example in val] == [(), (("a", "b"),), (("a", "b"),), (("a", "b"),)] and val[0].truth.required == ("one",)
    assert [len(example.truth.objects) for example in val] == [2, 1, 1, 1] and val[1].truth.objects.path == parse("$.list[*]")


def test_a_rule_that_holds_on_one_branch_only_is_not_declared() -> None:
    schema = {
        "allOf": [record({"a": ["b"]}, ("f",)), {"dependentRequired": {"b": ["c", "b"]}, "required": ["e"]}],
        "if": {"required": ["a"]}, "then": {"dependentRequired": {"c": ["d"]}, "required": ["d"]}, "else": {"required": ["c"]},
        "anyOf": [{"required": ["a"]}, {"dependentRequired": {"d": ["a"]}}],
    }  # fmt: skip
    (example,) = OBJECTIVES[DEPENDENT_REQUIRED_F1][1]([collection(schema, held_by("abcdef"))], CONFIG, "data")
    assert example.truth.rules == (("a", "b"), ("b", "c")) and example.truth.required == ("e", "f")


def test_without_a_declared_rule_the_thresholds_are_omitted() -> None:
    assert fitted(record({}), PLANTED) == {CONFIDENCE: Omission(CONFIDENCE, NO_EXAMPLE), SUPPORT: Omission(SUPPORT, COMPANION_OMITTED)}
    assert fitted(record({"a": ["b"]}), PLANTED, split=TRAIN)[CONFIDENCE] == Omission(CONFIDENCE, NO_EXAMPLE)


# --- from the generator -------------------------------------------------------------------------------


def test_generated_collections_have_what_the_objectives_need() -> None:
    schema = {"oneOf": [record_of(LEFT), record_of(RIGHT)]}
    rules = {"type": "object", "properties": {"in": record({"a": ["b"]})}, "required": ["in"]}
    tagged = {"oneOf": [
        {"type": "object", "properties": {"kind": {"const": kind}, own: {"type": "integer"}}, "required": ["kind", own], "additionalProperties": False}
        for kind, own in (("circle", "radius"), ("square", "side"))
    ]}  # fmt: skip
    exclusive = {"type": "object", "properties": {name: {"type": "integer"} for name in "abc"}, "required": ["c"], "not": {"required": ["a", "b"]}}
    cfg = GeneratorConfig(size=Distribution("constant", {"value": 400}), presence=Distribution("constant", {"value": 0.4}))
    generator = SyntheticGenerator()
    held = [
        dataclasses.replace(generator.collection(load_schema(canonical_bytes(given)), name, 0, cfg, 0), split=VAL)
        for name, given in (("v", schema), ("r", rules), ("t", tagged), ("x", exclusive))
    ]
    assert load_schema(held[1].schema).root.kw["required"] == ["in"]
    found = fit_thresholds(held, CONFIG, "data")
    assert set(found) == set(thresholds.THRESHOLDS)
    # Those of the Labeling_Functions are fitted for the Trainer alone, or omitted for want of examples; with their Technique off, for that.
    labeling = sorted(name for name, spec in thresholds.THRESHOLDS.items() if spec.trainer_only)
    assert all(isinstance(held_, ThresholdRecord) or held_.reason != TECHNIQUE_OFF for held_ in (found.pop(name) for name in labeling))
    off = fit_thresholds(held, CONFIG.with_flags({"techniques.decide.weak_supervision": False}), "data", labeling)
    assert off == {name: Omission(name, TECHNIQUE_OFF) for name in labeling}
    # The suggestions are judged against a Corpus_Index, which the Trainer hands over: without one there is no example.
    assert found.pop("corpus.suggest_min_confidence") == Omission("corpus.suggest_min_confidence", NO_EXAMPLE)
    # So is what the Semantic_Type_Classifier predicts: without a classifier there is no example either.
    assert found.pop("semantic.min_probability") == Omission("semantic.min_probability", NO_EXAMPLE)
    # No schema declares a key, a reference or a dependency: what the halves of these collections show is fitted, or there is no candidate.
    for name in ("keys.min_confidence", "ind.min_confidence", "fd.min_confidence"):
        halves = found.pop(name)
        assert thresholds.spec(name).objective == thresholds.SPLIT_HALF_F1
        assert halves == Omission(name, NO_EXAMPLE) or (isinstance(halves, ThresholdRecord) and 0.0 <= halves.value <= 1.0 and halves.n_examples > 0)
    for name, record_ in found.items():
        # The corrupt documents of a schema are not all far from its own: the three outlier Learned_Thresholds are fitted, at what F1 there is.
        least = 0.0 if thresholds.spec(name).objective == thresholds.OUTLIER_FLAG_F1 else 0.9
        assert isinstance(record_, ThresholdRecord) and record_.objective_value > least, name
    ruled = [example for example in OBJECTIVES[DEPENDENT_REQUIRED_F1][1](held, CONFIG, "data") if example.collection.schema_id == "r"]
    assert mine(ruled[-1].truth.held)


# --- the suggestions' threshold (tasks 50 and 58) ------------------------------------------------------

FIVE_DIGITS = "^(?:[0-9]{5})$(?!\\n)"
# Beside `street`: `zip`, `city`, `postcode`; two declare the Pattern, one the `maxLength`. Beside `city`: `street`
# and `zip`, with the Pattern, the `maxLength` and the `minLength` once each. `street` has two definitions, one with the `minLength`.
PLACES = {"properties": {"street": {"minLength": 1}, "zip": {"pattern": FIVE_DIGITS, "maxLength": 5}, "city": {"type": "string"}}}
DEPOTS = {"properties": {"street": {"type": "string"}, "postcode": {"pattern": FIVE_DIGITS}}}
ADDRESSES = {"type": "object", "properties": {"street": {"type": "string"}, "plz": {"type": "string", "pattern": FIVE_DIGITS}, "city": {"type": "string"}}}
PATTERN, MAX_LENGTH, MIN_LENGTH = ("pattern", canonical_bytes(FIVE_DIGITS).decode()), ("maxLength", "5"), ("minLength", "1")


def test_the_suggestion_threshold_is_fitted_on_the_suggestions_of_both_techniques(tmp_path) -> None:  # noqa: ANN001
    from jsinfer.corpus.index import CorpusIndex, index_bytes, indexed_schema
    from jsinfer.learn.fitting import suggestion_f1, suggestion_validation

    name = "corpus.suggest_min_confidence"
    spec = thresholds.spec(name)
    assert spec.readers == ("corpus.name_suggest", "corpus.cf_suggest") and thresholds.read_by("corpus.cf_suggest", "suggestion") == [name]
    (tmp_path / "index.sqlite").write_bytes(index_bytes([indexed_schema(schema_id, "hand", load_schema(schema), 8, 1000) for schema_id, schema in (("places", PLACES), ("depots", DEPOTS))]))
    index = CorpusIndex(tmp_path / "index.sqlite")
    held = collection(ADDRESSES, [{"street": f"{at} Main St", "plz": f"{10000 + 7 * at}", "city": "Bonn"} for at in range(12)])
    val = suggestion_validation(index, [held, dataclasses.replace(held, split=TRAIN)], CONFIG, "data")
    truths = {render(example.path): example.truth for example in val}
    # No schema defines `plz`: its three candidates are scored from `street` and `city`, and the values accept each.
    assert sorted(truths) == ["$.city", "$.plz", "$.street"] and truths["$.plz"].declared == {PATTERN}
    assert truths["$.plz"].candidates == ((5 / 6, PATTERN), (2 / 3, MAX_LENGTH), (0.5, MIN_LENGTH))
    # `city` by `street` alone, without the Pattern its value fails; `street` by its name, the siblings' `minLength` being no higher.
    assert truths["$.city"].candidates == ((1 / 3, MAX_LENGTH),) and truths["$.street"].candidates == ((0.5, MIN_LENGTH),)
    assert sorted(val.statistics[name]) == [1 / 3, 0.5, 0.5, 2 / 3, 5 / 6]
    # One Constraint is declared. Everything accepted: one right of five. Above 2/3: the Pattern alone.
    assert [suggestion_f1(val, spec, value, {}) for value in (0.0, 0.5, 0.7, 5 / 6, 0.9)] == [pytest.approx(1 / 3), pytest.approx(0.4), 1.0, 1.0, 0.0]
    record = fit_threshold(spec, val)
    assert isinstance(record, ThresholdRecord) and (record.value, record.objective_value, record.n_examples) == (5 / 6, 1.0, 3)

    # With the Technique of the siblings off, the examples hold the suggestions by name alone, and `city` is no example.
    by_name = suggestion_validation(index, [held], CONFIG.with_flags({"techniques.corpus.cf_suggest": False}), "data")
    assert {render(example.path): example.truth.candidates for example in by_name} == {"$.plz": (), "$.street": ((0.5, MIN_LENGTH),)}
    alone = suggestion_validation(index, [held], CONFIG.with_flags({"techniques.corpus.name_suggest": False}), "data")
    assert {render(example.path): len(example.truth.candidates) for example in alone} == {"$.plz": 3, "$.city": 1, "$.street": 1}
    # The threshold is left out when both Techniques that read it are off, and fitted while one is on.
    off = {"techniques.corpus.name_suggest": False, "techniques.corpus.cf_suggest": False}
    assert fit_thresholds([held], CONFIG.with_flags(off), "data", [name], built={thresholds.SUGGESTION_F1: val}) == {name: Omission(name, TECHNIQUE_OFF)}
    for one in off:
        assert fit_thresholds([held], CONFIG.with_flags({one: False}), "data", [name], built={thresholds.SUGGESTION_F1: val}) == {name: record}
    index.close()
