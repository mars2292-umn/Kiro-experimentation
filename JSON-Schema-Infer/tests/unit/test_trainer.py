"""The featurization pass, the alignment of Paths, and the labeled examples of a training run (tasks 32.2 and 32.4)."""

from __future__ import annotations

from dataclasses import replace
from typing import Any

import numpy as np
import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, SchemaSplit, SplitEntry
from jsinfer.config import registry
from jsinfer.config.resources import defaults
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ROOT, parse, render
from jsinfer.core.views import FlagSet, root_view
from jsinfer.core.workers import StageError
from jsinfer.decide.engine import Candidate, DecisionEngine, DecisionPoint
from jsinfer.io.load import load_schema
from jsinfer.learn import trainer
from jsinfer.learn.bundle import ModelBundle
from jsinfer.learn.features import feature_spec
from jsinfer.learn.labels import JUDGMENT_CLASSES, derive_labels
from jsinfer.learn.synth import Distribution, GeneratedCollection, GeneratorConfig, SampledParams
from jsinfer.learn.synth_values import SplitRefusal
from jsinfer.learn.trainer import (
    CROSS_PATH_TECHNIQUES,
    EMPTY_BUNDLE,
    FeaturizationError,
    RecordingEngine,
    align,
    build_examples,
    featurize_collection,
    observed_paths,
    oracle_configuration,
    schema_paths,
    training_data_id,
)
from jsinfer.mdl.scorer import Score
from jsinfer.pipeline.infer import ValueSource, run_pipeline

ORACLE = oracle_configuration(0)
NUMBER, STRING = {"type": "number"}, {"type": "string"}


def labels_of(schema: Any) -> dict[Any, str]:
    return derive_labels(load_schema(canonical_bytes(schema)), 3)


def collection(schema: Any, documents: list[Any], schema_id: str = "s", k: int = 0, split: str | None = TRAIN) -> GeneratedCollection:
    """A collection written by hand, with the labels of its schema."""
    written = tuple(canonical_bytes(document) for document in documents)
    return GeneratedCollection(schema_id, k, split, SampledParams(len(documents), {}, (0, 0), 0.0), written, labels_of(schema), (), ())


def recorded(schema: Any, documents: list[Any]) -> list[tuple[str, str, str]]:
    held = collection(schema, documents)
    return [(example.kind, render(example.path), example.label) for example in featurize_collection(held, held.labels, ORACLE)]


# --- aligning Paths -----------------------------------------------------------------------------------


def test_an_inferred_path_stands_for_a_schema_path() -> None:
    schema = {
        "properties": {"a": {"additionalProperties": {"items": {"properties": {"x": NUMBER}}}}, "both": {"properties": {"x": NUMBER}}},
        "patternProperties": {"^b": {"properties": {"y": NUMBER}}},
    }  # fmt: skip
    paths = schema_paths(labels_of(schema))
    for inferred, expected in {
        "$": "$", "$.a": "$.a", "$.a{*}": "$.a{*}", "$.a.k[*].x": "$.a{*}[*].x", "$.a{*}[*].x": "$.a{*}[*].x",
        "$.both.x": "$.both.x", "$.both.y": None,  # the field, not the pattern beside it
        "$.b1": "$[*]", "$.b1.y": "$[*].y", "$.a[*]": None, "$[*]": None, "$.a.k[*].z": None, "$.a.k[*].x.y": None, "$.both{*}": None,
    }.items():  # fmt: skip
        wanted = parse(expected.replace("$[*]", "${*}")) if expected is not None else None
        assert align(paths, parse(inferred)) == wanted, inferred


def test_the_schema_paths_the_documents_reach() -> None:
    schema = {
        "properties": {"a": {"additionalProperties": {"items": NUMBER}}, "b": {"properties": {"x": NUMBER}}, "c": NUMBER, "l": {"items": NUMBER}},
    }  # fmt: skip
    paths = schema_paths(labels_of(schema))
    found = observed_paths(paths, [{"a": {"k": [], "m": 3}, "c": None}, {"a": {"k": [1]}, "b": 4, "z": {"x": 1}, "l": []}, {"c": [1]}])
    assert sorted(map(render, found)) == ["$", "$.a", "$.a{*}", "$.a{*}[*]", "$.b", "$.c", "$.l"]
    assert observed_paths(paths, []) == set()


# --- one collection -----------------------------------------------------------------------------------

SHOP = {
    "type": "object", "required": ["id", "prices"], "additionalProperties": False,
    "properties": {"id": STRING, "prices": {"type": "object", "additionalProperties": {"type": "object", "properties": {"net": NUMBER}}}},
}  # fmt: skip
SHOP_DOCUMENTS = [{"id": "ab"[i % 2], "prices": {"eur": {"net": i % 3}, "usd": {"net": i % 2}}} for i in range(12)]


def test_one_example_per_judgment_call_with_its_path_and_label() -> None:
    assert recorded(SHOP, SHOP_DOCUMENTS) == [
        ("record_or_map", "$", "record"), ("closed_or_open_record", "$", "closed"),
        ("closed_or_open_enum", "$.id", "open"),
        ("record_or_map", "$.prices", "map"),
        ("record_or_map", "$.prices{*}", "record"), ("closed_or_open_record", "$.prices{*}", "unknown"),
        ("closed_or_open_enum", "$.prices{*}.net", "open"),
    ]  # fmt: skip


def test_the_label_decides_what_the_paths_below_are() -> None:
    record = {"type": "object", "properties": {"id": STRING, "prices": {"type": "object", "properties": {"eur": {}, "usd": {}}}}}
    below = [(kind, path) for kind, path, _ in recorded(record, SHOP_DOCUMENTS) if path.startswith("$.prices")]
    assert ("record_or_map", "$.prices.eur") in below and ("record_or_map", "$.prices.usd") in below and not any("{*}" in path for _, path in below)
    # Without any label the description lengths decide; here they take the two fixed keys for a Record.
    free = featurize_collection(collection(True, SHOP_DOCUMENTS), {}, ORACLE)
    assert [(example.kind, render(example.path)) for example in free if render(example.path).startswith("$.prices")] == below
    assert {example.label for example in free} == {"unknown"}


def test_every_kind_takes_its_label() -> None:
    """The emitted schema follows the labels where description length alone would not."""
    schema = {
        "type": "object", "additionalProperties": True,
        "properties": {"t": {"type": "array", "prefixItems": [NUMBER, NUMBER]}, "e": {"enum": ["a", "b"]}, "l": {"type": "array", "items": NUMBER}},
    }  # fmt: skip
    documents = [{"t": [1, 2], "e": "ab"[i % 2], "l": [1, 2]} for i in range(8)]
    for given, wanted in ((schema, "prefixItems"), ({"properties": {"t": {"items": NUMBER}, "e": STRING}, "additionalProperties": False}, "items")):
        held = labels_of(given)
        document = run_pipeline(ValueSource(documents), ORACLE, engine_factory=lambda ctx, held=held: RecordingEngine(ctx, held)).document
        assert wanted in document["properties"]["t"] and ("enum" in document["properties"]["e"]) == (wanted == "prefixItems")
        assert (document.get("additionalProperties") is False) == (wanted == "items")


def test_a_path_the_schema_does_not_have_is_unknown() -> None:
    documents = [{**document, "extra": {"a": i % 2}} for i, document in enumerate(SHOP_DOCUMENTS)]
    found = recorded(SHOP, documents)
    assert {label for _, path, label in found if path.startswith("$.extra")} == {"unknown"}
    assert [entry for entry in found if not entry[1].startswith("$.extra")] == recorded(SHOP, SHOP_DOCUMENTS)


def test_a_withheld_candidate_gives_no_example() -> None:
    schema = {"type": "object", "properties": {"t": {"type": "array", "prefixItems": [NUMBER, STRING]}}, "additionalProperties": False}
    assert [kind for kind, _, _ in recorded(schema, [{"t": [1, "a"]}])] == ["record_or_map"]  # one document supports no closure and no Tuple
    assert [kind for kind, _, _ in recorded(schema, [{"t": [1, "a"]}, {"t": [2, "a"]}])][:3] == ["record_or_map", "closed_or_open_record", "tuple_or_list"]


def test_an_example_takes_an_open_choice_between_the_two_classes(make_ctx) -> None:
    """A candidate that is withheld or rejects rows is not one of the two, and is not taken for its label."""
    rows, kind = root_view(build_store([{"a": 1}, {"a": 2}], 3), FlagSet()), "closed_or_open_record"
    high, low = Score(9, 0, 0, 0, 2), Score(1, 0, 0, 0, 2)
    closed, free = Candidate(None, (0,), None, "closed", score=high), Candidate(None, (1,), None, "open", score=low)
    withheld, other = replace(closed, withheld={"documents": 1}), Candidate(None, (2,), None, "other", withheld={"documents": 1}, score=low)
    for candidates, outcome, method, kept in (
        ([closed, free], "closed", "mdl", 1), ([withheld, free], "open", "mdl", 0), ([closed, free, other], "closed", "mdl", 0),
        ([replace(closed, rejects=(0,)), free], "open", "mdl", 0),
    ):  # fmt: skip
        engine = RecordingEngine(make_ctx(), {(ROOT, kind): "closed"})
        decision = engine.resolve(DecisionPoint(kind, ROOT), candidates, rows, lambda: np.zeros(3))
        assert (decision.outcome, decision.method, len(engine.examples)) == (outcome, method, kept)


def test_without_labels_the_recording_changes_nothing() -> None:
    documents = [{"k": i % 3, "v": {"a": [i]}} if i % 4 else {"other": "x", "v": {"b": []}} for i in range(16)]
    engines: list[RecordingEngine] = []

    def recording(ctx: Any) -> DecisionEngine:
        engines.append(RecordingEngine(ctx))
        return engines[0]

    plain, watched = (run_pipeline(ValueSource(documents), ORACLE, engine_factory=factory) for factory in (DecisionEngine, recording))
    assert (plain.schema_bytes, plain.explanation_bytes) == (watched.schema_bytes, watched.explanation_bytes) and engines[0].examples


def test_the_vectors_are_those_of_the_featurizers() -> None:
    held = collection(SHOP, SHOP_DOCUMENTS)
    for example in featurize_collection(held, held.labels, ORACLE):
        entry = feature_spec()["entries"][example.kind]
        assert example.features.shape == (entry["dimension"],) and np.isfinite(example.features).all()
    root = featurize_collection(held, held.labels, ORACLE)[0]
    assert root.features[:3].tolist() == [12, 2, 2]


def test_a_failed_run_names_the_schema_and_the_collection(monkeypatch) -> None:
    good, bad = collection(SHOP, SHOP_DOCUMENTS, "good"), collection(SHOP, [{"id": "boom"}], "bad", 4)
    make_sound = trainer.run_pipeline.__globals__["_make_sound"]

    def broken(covers: Any, docs: Any, ctx: Any) -> Any:
        if b"boom" in docs.raw(0):
            raise KeyError("no conversion")
        return make_sound(covers, docs, ctx)

    monkeypatch.setitem(trainer.run_pipeline.__globals__, "_make_sound", broken)
    with pytest.raises(FeaturizationError, match="schema bad, collection 4: .*no conversion") as raised:
        featurize_collection(bad, bad.labels, ORACLE)
    assert (raised.value.schema_id, raised.value.k) == ("bad", 4) and raised.value.__cause__ is not None
    with pytest.raises(StageError, match="featurization: .*schema bad, collection 4") as stage:
        build_examples([good, bad], 1, ORACLE)
    assert isinstance(stage.value.cause, FeaturizationError)


def test_a_run_that_fails_in_a_worker_is_named_too() -> None:
    held = [collection(SHOP, SHOP_DOCUMENTS, "good"), collection(SHOP, [], "none", 2)]
    with pytest.raises(StageError, match="schema none, collection 2") as stage:
        build_examples(held, 2, ORACLE)
    assert (stage.value.cause.schema_id, stage.value.cause.k) == ("none", 2)


def test_the_oracle_configuration(all_techniques) -> None:
    config = oracle_configuration(17)
    off = sorted(technique for technique, on in config.techniques.items() if not on)
    models = ["decide.dm_closed_enum", "decide.dm_closed_record", "decide.dm_merge_split", "decide.dm_record_map", "decide.dm_tuple_list"]
    # The Decision_Models, and the two Techniques that work across Paths: a label is the answer at one Path.
    assert off == [*models, "structure.recursion", "structure.shared_defs"] and tuple(off[-2:]) == tuple(sorted(CROSS_PATH_TECHNIQUES))
    assert (config.seed, config.workers, config.model_bundle) == (17, 1, EMPTY_BUNDLE) and len(registry.TECHNIQUES) > len(off)
    bundle = ModelBundle.open(EMPTY_BUNDLE)
    assert (bundle.bundle_id, bundle.artifact_names(), bundle.threshold_names()) == ("empty", [], [])


# --- the examples of a training run --------------------------------------------------------------------


def test_the_examples_and_what_is_left_out_by_cause() -> None:
    sparse = {"type": "object", "properties": {"a": STRING, "never": {"type": "object", "properties": {"x": NUMBER}}, "free": {}}, "additionalProperties": True}
    data = [
        collection(SHOP, SHOP_DOCUMENTS, "shop", 1), collection(sparse, [{"a": "xy"[i % 2], "free": i % 2} for i in range(6)], "sparse", 0, VAL),
        collection(SHOP, SHOP_DOCUMENTS[:6], "shop", 2),
    ]  # fmt: skip
    found = build_examples(data, 1, ORACLE)
    rows = {kind: list(zip(held.labels, held.splits, held.schema_ids, held.collections, strict=True)) for kind, held in found.kinds.items()}
    first, second, other = (TRAIN, "shop", 1), (TRAIN, "shop", 2), (VAL, "sparse", 0)
    assert rows == {
        "record_or_map": [(label, *of) for of in (first, second) for label in ("record", "map", "record")][:3]
        + [("record", *other)] + [(label, *second) for label in ("record", "map", "record")],
        "closed_or_open_record": [("closed", *first), ("open", *other), ("closed", *second)],
        "tuple_or_list": [], "closed_or_open_enum": [("open", *of) for of in (first, first, other, second, second)], "merge_or_split": [],
    }  # fmt: skip
    nothing = {"unknown-label": 0, "no-observation": 0}
    assert found.excluded == {
        # `never` and its field are in no document: a record_or_map, an enum and a merge_or_split label. `free` has no label.
        "record_or_map": {**nothing, "no-observation": 1}, "closed_or_open_record": {**nothing, "unknown-label": 2}, "tuple_or_list": nothing,
        "closed_or_open_enum": {"unknown-label": 1, "no-observation": 1}, "merge_or_split": {**nothing, "no-observation": 1},
    }  # fmt: skip


def test_the_splits_do_not_mix() -> None:
    data = [collection(SHOP, SHOP_DOCUMENTS, "a", 0, VAL), collection(SHOP, SHOP_DOCUMENTS, "b", 0, TRAIN), collection(SHOP, SHOP_DOCUMENTS[:7], "c", 0, VAL)]
    held = build_examples(data, 1, ORACLE).kinds["record_or_map"]
    train, val = held.part(TRAIN), held.part(VAL)
    assert (set(train.schema_ids), set(val.schema_ids), len(train) + len(val)) == ({"b"}, {"a", "c"}, len(held))
    assert train.features.tolist() == held.features[3:6].tolist() and val.features.shape == (6, held.features.shape[1])
    assert (held.targets.tolist()[:3], val.class_counts()) == ([0, 1, 0], {"record": 4, "map": 2})
    assert len(held.part(HELDOUT)) == 0 and held.part(HELDOUT).features.shape == (0, held.features.shape[1])


def test_a_collection_of_another_split_is_refused() -> None:
    for split in (HELDOUT, None):
        with pytest.raises(ValueError, match="schema x is of the split"):
            build_examples([collection(SHOP, [], "x", 0, split)], 1, ORACLE)


def test_the_examples_do_not_depend_on_the_workers() -> None:
    data = [collection(SHOP, SHOP_DOCUMENTS[:n], f"s{n}", 0, (TRAIN, VAL)[n % 2]) for n in (2, 5, 9, 12)]
    one, three = build_examples(data, 1, ORACLE), build_examples(data, 3, ORACLE)
    assert one.excluded == three.excluded
    for kind in JUDGMENT_CLASSES:
        first, second = one.kinds[kind], three.kinds[kind]
        assert first.features.tobytes() == second.features.tobytes()
        assert (first.labels, first.splits, first.schema_ids, first.collections) == (second.labels, second.splits, second.schema_ids, second.collections)


def test_no_collection_gives_empty_matrices() -> None:
    found = build_examples([], 1, ORACLE)
    assert {kind: held.features.shape for kind, held in found.kinds.items()} == {
        kind: (0, feature_spec()["entries"][kind]["dimension"]) for kind in JUDGMENT_CLASSES
    }


def test_the_identifier_of_the_training_data(monkeypatch) -> None:
    split = SchemaSplit("v1", 0, (SplitEntry("a", "a", TRAIN), SplitEntry("b", "b", VAL), SplitEntry("c", "c", HELDOUT), SplitEntry("d", "d", TRAIN)))
    moved = SchemaSplit("v1", 0, (SplitEntry("a", "a", VAL), *split.schemas[1:]))
    first = training_data_id(split, ["b", "a"], GeneratorConfig(), 0)
    assert first == training_data_id(split, ["a", "b", "a"], GeneratorConfig(), 0, {"synth.max_depth": defaults()["synth.max_depth"], "variants.em_tol": 1}) and len(first) == 64
    assert training_data_id(split, ["a", "d"], GeneratorConfig(), 0) == training_data_id(split, ["d", "a"], GeneratorConfig(), 0)
    others = [
        training_data_id(split, ["a", "b"], GeneratorConfig(), 1), training_data_id(split, ["a", "b", "d"], GeneratorConfig(), 0),
        training_data_id(SchemaSplit("v2", 0, split.schemas), ["a", "b"], GeneratorConfig(), 0), training_data_id(moved, ["a", "b"], GeneratorConfig(), 0),
        training_data_id(split, ["a", "b"], GeneratorConfig(size=Distribution("constant", {"value": 3})), 0),
        training_data_id(split, ["a", "b"], GeneratorConfig(), 0, {"synth.max_depth": defaults()["synth.max_depth"] + 1}),
    ]  # fmt: skip
    monkeypatch.setattr(trainer, "FEATURE_VERSION", "other")
    assert len({first, *others, training_data_id(split, ["a", "b"], GeneratorConfig(), 0)}) == len(others) + 2
    with pytest.raises(SplitRefusal):
        training_data_id(split, ["a", "c"], GeneratorConfig(), 0)
