"""The fixture corpus holds what the training tests rely on (task 31.6)."""

from __future__ import annotations

import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, SchemaSplit
from jsinfer.core.schema_model import SchemaModel
from jsinfer.corpus.normalize import normalize_name
from jsinfer.io.load import load_schema
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.labels import JUDGMENT_CLASSES, UNKNOWN, derive_labels
from jsinfer.values.formats import FORMATS
from tests.conftest import REPO_ROOT

CORPUS = REPO_ROOT / "tests" / "fixtures" / "corpus"
MANIFEST, SPLIT = CorpusManifest.load(CORPUS / "manifest.json"), SchemaSplit.load(CORPUS / "split.json")
MODELS: dict[str, SchemaModel] = {id: load_schema(MANIFEST.schema_bytes(id)) for id in MANIFEST.ids()}


def keywords(split: str) -> set[str]:
    return {keyword for id in SPLIT.ids(split) for _, node in MODELS[id].nodes() for keyword in node.kw}


def test_the_manifest_the_split_and_the_directory_list_the_same_schemas() -> None:
    assert len(MODELS) == 30  # noqa: PLR2004
    assert MANIFEST.ids() == [entry.id for entry in SPLIT.schemas] == sorted(path.stem for path in (CORPUS / "schemas").iterdir())
    assert {entry.source for entry in MANIFEST.schemas} == {"fixture"} and SPLIT.ids(HELDOUT)
    groups = {(entry.group, entry.split) for entry in SPLIT.schemas}
    assert len(groups) == len({group for group, _ in groups}) < len(MODELS)  # a group is in one split, and one has two schemas


def test_every_schema_loads_without_a_finding() -> None:
    for id, model in MODELS.items():
        assert model.fully_supported and not model.ignored and not model.dialect_assumed, id


@pytest.mark.parametrize("split", [TRAIN, VAL])
def test_a_split_has_every_class_of_every_judgment_call(split: str) -> None:
    found = {(kind, label) for id in SPLIT.ids(split) for (_, kind), label in derive_labels(MODELS[id], 6).items() if label != UNKNOWN}
    assert found == {(kind, label) for kind, classes in JUDGMENT_CLASSES.items() for label in classes}


def test_the_constructs_the_generator_is_tried_on_are_there() -> None:
    assert {"format", "examples", "default", "enum", "pattern", "$ref", "anyOf", "oneOf", "dependentRequired", "patternProperties"} <= keywords(TRAIN)
    assert {"format", "examples", "enum", "pattern", "$ref", "anyOf"} <= keywords(VAL)
    used = [id for id in MODELS if SPLIT.split_of(id) != HELDOUT]
    assert {node.kw["format"] for id in used for _, node in MODELS[id].nodes() if "format" in node.kw} == set(FORMATS)
    recursive = [id for id in used if len(derive_labels(MODELS[id], 3)) > len(derive_labels(MODELS[id], 2))]
    assert recursive == ["file-tree", "org-chart"]


def test_two_fields_share_a_normalized_name_and_one_declares_examples() -> None:
    fields = [
        (id, name, "examples" in child.kw) for id in MODELS if SPLIT.split_of(id) != HELDOUT
        for _, node in MODELS[id].nodes() for name, child in node.kw.get("properties", {}).items() if normalize_name(name) == ("full", "name")
    ]  # fmt: skip
    assert sorted(fields) == [("address-book", "fullName", True), ("contact-card", "full-name", False), ("library-catalog", "full_name", False)]


def test_one_schema_does_not_compile_and_one_accepts_nothing() -> None:
    validator, refused = Validator(), []
    import json

    for id in MODELS:
        try:
            validator.compile(json.loads(MANIFEST.schema_bytes(id)))
        except CompileError:
            refused.append(id)
    assert refused == ["bad-pattern"] and SPLIT.split_of("bad-pattern") == TRAIN
    quantity = MODELS["impossible-order"].root.kw["properties"]["quantity"].kw
    assert quantity["minimum"] > quantity["maximum"] and MODELS["impossible-order"].root.kw["required"] == ["quantity"]
    assert SPLIT.split_of("impossible-order") == TRAIN
