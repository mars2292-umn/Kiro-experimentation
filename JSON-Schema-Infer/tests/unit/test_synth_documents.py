"""The documents of the Synthetic_Generator: structure, caps, exclusions, ground truth (tasks 31.9 and 31.10)."""

from __future__ import annotations

import json
from collections import Counter
from pathlib import Path
from typing import Any

import pytest

from jsinfer.bench.splits import HELDOUT, TRAIN, VAL, CorpusManifest, ManifestEntry, SchemaSplit, SplitEntry
from jsinfer.config.resources import SYNTH_COLLECTIONS, SYNTH_DOC_ATTEMPTS, SYNTH_MAX_DEPTH, SYNTH_MAX_NODES, SYNTH_MAX_SCHEMA_NODES
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, key_step
from jsinfer.core.schema_model import SchemaModel, node_from_document, resolve_pointer
from jsinfer.io.validator import Validator
from jsinfer.learn.labels import derive_labels
from jsinfer.learn.synth import (
    NO_DOCUMENT, TOO_MANY_VALUES, UNCOMPILABLE, UNLOADABLE, BranchChoice, Distribution, GeneratedCollection, GeneratorConfig, SchemaExcluded,
    SyntheticGenerator, TrainingData, generate_training_data, sample_collection_params,
)  # fmt: skip
from jsinfer.learn.synth_values import SplitRefusal

INTEGER = {"type": "integer"}


def model(document: Any) -> SchemaModel:
    return SchemaModel(node_from_document(document))


def config(size: int = 40, presence: float | None = None, lengths: int | None = None) -> GeneratorConfig:
    given: dict[str, Any] = {"size": Distribution("constant", {"value": size})}
    if presence is not None:
        given["presence"] = Distribution("constant", {"value": presence})
    if lengths is not None:
        given["array_length"] = Distribution("constant", {"value": lengths})
    return GeneratorConfig(**given)


def generate(document: Any, cfg: GeneratorConfig | None = None, seed: int = 0, **resources: int) -> GeneratedCollection:
    """One collection, checked against the schema."""
    named = {"attempts": SYNTH_DOC_ATTEMPTS, "depth": SYNTH_MAX_DEPTH, "nodes": SYNTH_MAX_NODES, "total": SYNTH_MAX_SCHEMA_NODES}
    generator = SyntheticGenerator(resources={named[name]: value for name, value in resources.items()})
    collection = generator.collection(model(document), "s", 0, cfg or config(), seed)
    validator = Validator()
    compiled = validator.compile(document)
    assert all(validator.is_valid(compiled, value) for value in collection.values())
    assert len(collection.documents) == collection.params.size
    return collection


def count(value: Any) -> int:
    inner = value.values() if isinstance(value, dict) else value if isinstance(value, list) else ()
    return 1 + sum(map(count, inner))


def depth(value: Any, name: str) -> int:
    return 1 + max((depth(child, name) for child in value[name]), default=0) if name in value else 0


# --- structure ---------------------------------------------------------------------------------------


def test_required_fields_are_there_and_optional_ones_at_their_rate() -> None:
    schema = {"type": "object", "properties": {"a": INTEGER, "b": INTEGER, "c": False}, "required": ["b", "z"]}
    documents = generate(schema, config(400, 0.25)).values()
    assert all({"b", "z"} <= set(document) <= {"a", "b", "z"} for document in documents)
    assert 70 < sum("a" in document for document in documents) < 130  # noqa: PLR2004
    assert all(list(document) == sorted(document) for document in documents)  # in the order of the schema, the undeclared last
    assert all("a" in document for document in generate(schema, config(presence=1)).values())
    assert not any("a" in document for document in generate(schema, config(presence=0)).values())


def test_maps_tuples_and_lists() -> None:
    cfg = config(lengths=3)
    keyed = generate({"type": "object", "patternProperties": {"^k[0-9]+$": INTEGER}, "additionalProperties": False}, cfg).values()
    assert all(len(document) == 3 and all(name[0] == "k" for name in document) for document in keyed)  # noqa: PLR2004
    open_map = generate({"type": "object", "additionalProperties": INTEGER, "propertyNames": {"pattern": "^[A-Z]{3}$"}}, cfg).values()
    assert all(len(document) == 3 and all(name.isupper() for name in document) for document in open_map)  # noqa: PLR2004
    record = generate({"type": "object", "properties": {"a": INTEGER}, "required": ["a"], "additionalProperties": {"type": "null"}}, cfg).values()
    assert all(type(document.pop("a")) is int and list(document.values()) == [None] * 3 for document in record)
    pair = {"type": "array", "prefixItems": [INTEGER, {"type": "null"}]}
    assert all([type(value) for value in document] == [int, type(None)] for document in generate({**pair, "items": False}, cfg).values())
    longer = generate({**pair, "items": {"type": "boolean"}}, cfg).values()
    assert all([type(value) for value in document] == [int, type(None), bool, bool, bool] for document in longer)
    assert all(len(document) == 3 for document in generate({"type": "array", "items": INTEGER}, cfg).values())  # noqa: PLR2004


def test_an_open_record_gets_undeclared_members_at_a_rate_of_its_own() -> None:
    record = {"type": "object", "properties": {"a": INTEGER}, "required": ["a"]}
    open_record = {**record, "additionalProperties": True}
    collection = generate(open_record, config(400, 0.25))
    further = [len(document) - 1 for document in collection.values()]
    assert collection.params.presence == {"/additionalProperties": 0.25} and set(further) == {0, 1, 2, 3}
    assert 70 < sum(n > 0 for n in further) < 130  # noqa: PLR2004
    assert [field.name for field in collection.fields] == ["a"]
    # Their names are the few of the collection, and each comes back.
    assert set(collection.params.undeclared) == {"/additionalProperties"}
    names = collection.params.undeclared["/additionalProperties"]
    seen = [name for document in collection.values() for name in document if name != "a"]
    assert 3 <= len(names) <= 5 and set(seen) == set(names) and min(map(seen.count, names)) > 10  # noqa: PLR2004
    assert collection.params.to_json()["undeclared"] == {"/additionalProperties": list(names)}
    counts = {len(sample_collection_params(model(open_record), "s", k, config(), 0).undeclared["/additionalProperties"]) for k in range(60)}
    assert counts == {1, 2, 3, 4, 5}
    # With fewer names than members drawn, no other name is made up.
    generator = SyntheticGenerator()
    for k in range(12):
        one = generator.collection(model(open_record), "s", k, config(30, 1), 0)
        assert {name for document in one.values() for name in document} <= {"a", *one.params.undeclared["/additionalProperties"]}
    # Only a Record that says so gets them, and no other subschema may forbid them.
    for silent in (record, {**record, "additionalProperties": False}, {"type": "object", "additionalProperties": True}):
        assert generate(silent, config(5, 1)).params.presence == {} and all(set(document) <= {"a"} for document in generate(silent, config(5, 1)).values())
    assert all(set(document) == {"a"} for document in generate({"allOf": [open_record, {**record, "additionalProperties": False}]}, config(5, 1)).values())
    assert all(set(document) == {"a"} for document in generate({**open_record, "maxProperties": 1}, config(5, 1), attempts=1).values())


def test_undeclared_members_pass_by_the_names_that_are_taken() -> None:
    open_record = {"type": "object", "properties": {"a": INTEGER}, "additionalProperties": True, "minProperties": 4}
    names = sample_collection_params(model(open_record), "s", 0, config(30, 1), 0).undeclared["/additionalProperties"]
    taken = {**open_record, "properties": {"a": INTEGER, names[0]: INTEGER}}
    collection = generate(taken, config(30, 1))
    assert collection.params.undeclared["/additionalProperties"] == names
    assert all(len(document) >= 4 and isinstance(document[names[0]], int) for document in collection.values())  # noqa: PLR2004


def test_bounds_on_members_and_elements_hold() -> None:
    cfg = config(60, 0.5, 4)
    items = {"type": "array", "items": {"type": "integer", "minimum": 1, "maximum": 5}, "uniqueItems": True, "maxItems": 5, "minItems": 5}
    assert all(sorted(document) == [1, 2, 3, 4, 5] for document in generate(items, cfg).values())
    contains = generate({"type": "array", "items": {"type": ["integer", "null"]}, "contains": {"type": "null"}}, config(60, lengths=0)).values()
    assert all(None in document for document in contains)
    fields = {"type": "object", "properties": {name: INTEGER for name in "abcdef"}}
    assert {len(document) for document in generate({**fields, "minProperties": 2, "maxProperties": 3}, cfg).values()} == {2, 3}
    assert all(len(document) == 2 for document in generate({"type": "object", "minProperties": 2}, config(presence=0, lengths=0)).values())  # noqa: PLR2004
    dependent = generate({**fields, "dependentRequired": {"a": ["b"], "b": ["z"]}}, cfg).values()
    assert any("a" in document for document in dependent)  # and each has `b` and `z`, or the Validator had refused it


def test_combined_subschemas_are_met_together() -> None:
    both = {"type": "object", "allOf": [{"required": ["a"]}, {"properties": {"a": {"minimum": 3}}}, {"properties": {"a": {"type": "integer", "maximum": 4}}}]}
    assert {document["a"] for document in generate(both, attempts=1).values()} == {3, 4}
    one = {"oneOf": [{"type": "integer", "minimum": 0, "maximum": 9}, {"type": "integer", "minimum": 5, "maximum": 14}]}
    assert {value < 5 for value in generate(one).values()} == {True, False}  # noqa: PLR2004
    assert generate({"type": "string", "enum": ["a", "b"], "not": {"const": "a"}}).values() == ["b"] * 40
    switch = {
        "type": "object", "properties": {"kind": {"enum": ["x", "y"]}, "n": {}}, "required": ["kind", "n"],
        "if": {"properties": {"kind": {"const": "x"}}}, "then": {"properties": {"n": {"type": "null"}}}, "else": {"properties": {"n": INTEGER}},
    }  # fmt: skip
    assert {(document["kind"], type(document["n"])) for document in generate(switch).values()} == {("x", type(None)), ("y", int)}


def test_documents_are_written_to_fit_and_not_only_checked() -> None:
    # One attempt has to do, so what is written has to meet these keywords by itself.
    cfg = config(60, 0.5, 4)
    fields = {"type": "object", "properties": {name: INTEGER for name in "abcdef"}}
    bounded = generate({**fields, "minProperties": 2, "maxProperties": 3}, cfg, attempts=1).values()
    assert {len(document) for document in bounded} == {2, 3} and all(set(document) <= set("abcdef") for document in bounded)
    generate({"type": "array", "items": {"type": ["integer", "null"]}, "contains": {"type": "null"}}, config(60, lengths=1), attempts=1)
    kind = {"type": "object", "properties": {"kind": {"enum": ["x", "y"]}}, "required": ["kind"]}
    met = {**kind, "if": {"properties": {"kind": {"const": "x"}}}, "then": {"required": ["n"]}, "else": False}
    assert all(document["kind"] == "x" and "n" in document for document in generate(met, attempts=1).values())
    generate({"if": True, "then": {"type": "null"}, "else": {"type": "string"}}, attempts=1)


def test_a_further_member_takes_no_name_of_a_declared_field() -> None:
    schema = {"type": "object", "properties": {"a": INTEGER}, "patternProperties": {"^[ab]$": {}}}
    assert {tuple(document) for document in generate(schema, config(presence=0, lengths=3)).values()} == {("b",)}


def test_a_value_without_a_type_is_not_held_to_the_one_its_keywords_are_about() -> None:
    assert not any(isinstance(value, list) for value in generate({"contains": False}, config(5)).values())


def test_an_optional_value_that_cannot_be_is_left_out() -> None:
    never = {"type": "integer", "minimum": 2, "maximum": 1}
    schema = {"type": "object", "properties": {"a": never, "b": {"type": "array", "items": never}, "c": INTEGER,
                                               "d": {"type": "object", "properties": {"x": INTEGER, "y": never}, "required": ["x", "y"]}}, "required": ["b", "c"]}
    collection = generate(schema, config(presence=1, lengths=2), attempts=1)
    assert all(document["b"] == [] and set(document) == {"b", "c"} for document in collection.values())
    assert [field.name for field in collection.fields] == ["c"]


def test_the_later_attempts_look_for_a_smaller_document() -> None:
    # With every optional field there, no document is accepted.
    schema = {"type": "object", "properties": {"a": INTEGER, "b": INTEGER}, "not": {"required": ["a", "b"]}}
    assert generate(schema, config(3, 1)).values() == [{}] * 3
    with pytest.raises(SchemaExcluded):
        generate(schema, config(3, 1), attempts=1)


# --- caps --------------------------------------------------------------------------------------------

TREE = {"type": "object", "properties": {"kids": {"type": "array", "items": {"$ref": "#"}}}, "additionalProperties": False}


def test_a_recursive_schema_ends_within_the_depth_cap() -> None:
    cfg = config(10, 1, 2)
    for cap in (1, 2, 4):
        # Below `cap` references an object is written without its optional field.
        assert {depth(document, "kids") for document in generate(TREE, cfg, depth=cap).values()} == {cap}
    # A reference that does not lead back is not counted.
    plain = {"$ref": "#/$defs/a", "$defs": {"a": {"$ref": "#/$defs/b"}, "b": {"type": "object", "properties": {"x": INTEGER}}}}
    assert all("x" in document for document in generate(plain, cfg, depth=1).values())
    chain = {"anyOf": [{"type": "object", "properties": {"next": {"$ref": "#"}}, "required": ["next"]}, {"type": "null"}]}
    deepest = max(json.dumps(document).count("next") for document in generate(chain, config(300), depth=3).values())
    assert deepest == 3  # noqa: PLR2004 - then the branch that ends is the only one picked


def test_a_schema_no_finite_document_satisfies_is_given_up() -> None:
    with pytest.raises(SchemaExcluded, match=NO_DOCUMENT):
        generate({"type": "object", "properties": {"next": {"$ref": "#"}}, "required": ["next"]})
    # Each part alone ends in a `null` or an object, both together in neither.
    endless = {
        "allOf": [{"type": ["null", "object"], "properties": {"a": {"$ref": "#"}}, "required": ["a"]}, {"type": ["object", "integer"]}],
    }  # fmt: skip
    with pytest.raises(SchemaExcluded, match=NO_DOCUMENT):
        generate(endless)


def test_a_wide_schema_respects_the_node_cap() -> None:
    wide = {"type": "object", "properties": {f"f{i}": INTEGER for i in range(500)}, "required": ["f499"]}
    sizes = {count(document) for document in generate(wide, config(3, 1), nodes=50).values()}
    assert sizes == {50} or sizes == {51}
    recursive = {"type": "object", "properties": {f"f{i}": {"$ref": "#"} for i in range(20)}}
    assert all(count(document) == 2000 for document in generate(recursive, config(3, 1)).values())  # noqa: PLR2004 - the default cap
    lists = generate({"type": "array", "items": {"type": "array", "items": INTEGER, "minItems": 2}}, config(3, lengths=8), nodes=20).values()
    keyed = generate({"type": "object", "additionalProperties": INTEGER}, config(3, lengths=8), nodes=5).values()
    assert all(count(document) == 5 for document in keyed)  # noqa: PLR2004
    assert all(20 <= count(document) <= 22 for document in lists)  # noqa: PLR2004 - the least number of elements is kept


# --- exclusions and the training data ------------------------------------------------------------------


def corpus(directory: Path, schemas: dict[str, tuple[str, Any]]) -> tuple[SchemaSplit, CorpusManifest]:
    for schema_id, (_, document) in schemas.items():
        (directory / f"{schema_id}.json").write_bytes(document if isinstance(document, bytes) else json.dumps(document).encode())
    entries = tuple(ManifestEntry(schema_id, "fixture", f"{schema_id}.json") for schema_id in sorted(schemas))
    return (
        SchemaSplit("s", 0, tuple(SplitEntry(schema_id, schema_id, schemas[schema_id][0]) for schema_id in sorted(schemas))),
        CorpusManifest(entries, directory / "manifest.json"),
    )


def run(directory: Path, schemas: dict[str, tuple[str, Any]], ids: list[str] | None = None, **resources: int) -> TrainingData:
    split, manifest = corpus(directory, schemas)
    named = {"collections": SYNTH_COLLECTIONS, "total": SYNTH_MAX_SCHEMA_NODES}
    return generate_training_data(split, manifest, ids or list(schemas), config(5, 0.5, 2), 0, 1, {named[k]: v for k, v in resources.items()})


def test_each_unusable_schema_is_excluded_with_its_reason(tmp_path: Path) -> None:
    ten = {"type": "array", "items": {"type": "null"}, "minItems": 9, "maxItems": 9}
    found = run(tmp_path, {
        "a-good": (TRAIN, TREE), "bad-pattern": (TRAIN, {"type": "string", "pattern": "[z-a]"}), "big": (VAL, ten), "bad-type": (TRAIN, {"type": "text"}),
        "impossible": (VAL, {"allOf": [{"type": "null"}, {"type": "string"}]}), "z-good": (VAL, {"type": "null"}), "broken": (VAL, b"{"), "list": (VAL, []),
    }, total=149)  # fmt: skip
    # Three collections of five documents of ten values are 150 values.
    assert [(exclusion.schema_id, exclusion.reason) for exclusion in found.exclusions] == [
        ("bad-pattern", UNCOMPILABLE), ("bad-type", UNCOMPILABLE), ("big", TOO_MANY_VALUES), ("broken", UNCOMPILABLE), ("impossible", NO_DOCUMENT),
        ("list", UNCOMPILABLE),
    ]  # fmt: skip
    assert all(exclusion.detail for exclusion in found.exclusions)
    assert [(c.schema_id, c.k, c.split) for c in found.collections] == [(name, k, split) for name, split in (("a-good", TRAIN), ("z-good", VAL)) for k in range(3)]
    assert run(tmp_path, {"big": (VAL, ten)}, total=150).exclusions == ()


def test_rejected_attempts_count_towards_the_total() -> None:
    never = {"type": "array", "items": {"type": "null"}, "minItems": 9, "maxItems": 9, "not": {"type": "array"}}
    with pytest.raises(SchemaExcluded, match=NO_DOCUMENT):
        generate(never, config(1), attempts=10, total=100)
    with pytest.raises(SchemaExcluded, match=f"{TOO_MANY_VALUES}: more than 99"):
        generate(never, config(1), attempts=10, total=99)


def test_the_values_generated_are_counted_by_schema_with_those_of_rejected_attempts(tmp_path: Path) -> None:
    never = {"type": "array", "items": {"type": "null"}, "minItems": 9, "maxItems": 9, "not": {"type": "array"}}
    schemas = {"broken": (TRAIN, {"pattern": "[z-a]+"}), "never": (TRAIN, never), "pair": (VAL, {"type": "array", "prefixItems": [{"type": "null"}, {"type": "null"}]})}
    found = run(tmp_path, schemas)
    documents = sum(len(collection.documents) for collection in found.collections)
    # Ten values for each of the fifty attempts at the first document of `never`.
    assert found.written == {"broken": 0, "never": 500, "pair": 3 * documents} and documents


def test_a_schema_only_the_loader_refuses(tmp_path: Path) -> None:
    deep: Any = {}
    for _ in range(400):
        deep = {"not": deep}
    reasons = {exclusion.reason for exclusion in run(tmp_path, {"deep": (TRAIN, deep)}).exclusions}
    assert reasons <= {UNLOADABLE, UNCOMPILABLE} and reasons


def test_documents_are_checked_against_the_schema_as_it_is_written(tmp_path: Path) -> None:
    # The model has no `multipleOf`: the Schema_Loader drops it.
    found = run(tmp_path, {"even": (TRAIN, {"type": "integer", "multipleOf": 2})})
    assert found.collections and all(value % 2 == 0 for collection in found.collections for value in collection.values())


def test_only_training_and_validation_schemas_are_generated_from(tmp_path: Path) -> None:
    schemas = {"a": (TRAIN, TREE), "h": (HELDOUT, TREE)}
    with pytest.raises(SplitRefusal, match="'h' is a Held_Out_Schema"):
        run(tmp_path, schemas)
    with pytest.raises(SplitRefusal, match="'x' is not in the Schema_Split"):
        run(tmp_path, schemas, ["a", "x"])
    assert {c.schema_id for c in run(tmp_path, schemas, ["a", "a"], collections=2).collections} == {"a"}
    assert len(run(tmp_path, schemas, ["a", "a"], collections=2).collections) == 2  # noqa: PLR2004


def test_a_field_takes_the_examples_of_another_schema(tmp_path: Path) -> None:
    person = {"type": "object", "properties": {"full_name": {"type": "string"}}, "required": ["full_name"]}
    found = run(tmp_path, {"a": (TRAIN, {"properties": {"fullName": {"examples": ["Ada", "Ben"]}}}), "b": (VAL, person)})
    assert {document["full_name"] for c in found.collections if c.schema_id == "b" for document in c.values()} == {"Ada", "Ben"}


# --- ground truth ------------------------------------------------------------------------------------


def test_a_collection_holds_its_ground_truth() -> None:
    collection = generate(TREE, config(4, 1, 2), depth=2, nodes=7)
    assert collection.labels == derive_labels(model(TREE), 2, max_paths=7) and collection.split is None
    assert collection.documents == tuple(canonical_bytes(value) for value in collection.values())
    # The limit on Paths is `synth.max_nodes`.
    recursive = {"type": "object", "properties": {f"f{i}": {"$ref": "#"} for i in range(20)}}
    assert len({path for path, _ in generate(recursive, config(1)).labels}) == 2000  # noqa: PLR2004


def test_the_branch_of_every_object_is_recorded() -> None:
    dot, box = {"properties": {"r": INTEGER}}, {"type": "object", "properties": {"w": INTEGER}, "required": ["w"]}
    shape = {"oneOf": [{"type": "null"}, {"type": "object", "required": ["r"], **dot, "additionalProperties": False}, box]}
    schema = {
        "type": "object", "properties": {"list": {"type": "array", "items": shape}, "maybe": {"anyOf": [box, {"type": "null"}]}},
        "required": ["list", "maybe"], "additionalProperties": {"$ref": "#/$defs/s"}, "$defs": {"s": shape},
    }  # fmt: skip
    collection = generate(schema, config(20, lengths=4))
    documents = [node_from_document({"default": document}) for document in collection.values()]
    expected = []
    for number, document in enumerate(collection.values()):
        for i, value in enumerate(document["list"]):
            if value is not None:
                expected.append(BranchChoice(number, f"/list/{i}", (key_step("list"), ELEM_STEP), "/properties/list/items/oneOf", 1 if "r" in value else 2))
        for name, value in document.items():
            if name not in ("list", "maybe") and value is not None:
                expected.append(BranchChoice(number, f"/{name}", (MAPVAL_STEP,), "/$defs/s/oneOf", 1 if "r" in value else 2))
    assert list(collection.choices) == expected and {choice.branch for choice in expected} == {1, 2}
    assert all(isinstance(resolve_pointer(documents[c.document], "/default" + c.instance), dict) for c in collection.choices)
    root = generate({"anyOf": [dot, box]}, config(10)).choices
    assert [(choice.document, choice.instance, choice.path) for choice in root] == [(i, "", ROOT) for i in range(10)]


def test_the_scalar_values_of_each_field_are_recorded() -> None:
    schema = {
        "type": "object", "required": ["who", "n"], "additionalProperties": {"type": "null"},
        "properties": {
            "n": {"type": ["integer", "array"]},
            "who": {"type": "array", "items": {"type": "object", "properties": {"email": {"type": "string"}}, "required": ["email"]}}},
    }  # fmt: skip
    collection = generate(schema, config(30, lengths=2))
    email, number = sorted(collection.fields, key=lambda field: field.name)
    assert (email.pointer, email.name, email.parent, email.label) == ("/properties/who/items/properties/email", "email", "who", "email")
    assert list(email.values) == [person["email"] for document in collection.values() for person in document["who"]]
    assert (number.name, number.parent, number.label) == ("n", None, "none")
    assert list(number.values) == [document["n"] for document in collection.values() if type(document["n"]) is int]


def test_a_field_of_an_object_has_the_field_around_it_as_its_parent() -> None:
    schema = {
        "type": "object", "required": ["a"],
        "properties": {"a": {"type": "object", "required": ["b"], "properties": {"b": {"$ref": "#/$defs/day"}}}}, "$defs": {"day": {"type": "string", "format": "date"}},
    }  # fmt: skip
    (field,) = generate(schema, config(3)).fields
    assert (field.name, field.parent, field.label) == ("b", "a", "date")


def test_a_rejected_draw_leaves_no_record() -> None:
    box = {"type": "object", "properties": {"w": {"type": "boolean"}}, "required": ["w"], "additionalProperties": False}
    schema = {"type": "array", "items": {"anyOf": [box, {**box, "title": "t"}]}, "uniqueItems": True}
    collection = generate(schema, config(20, lengths=4))
    documents = collection.values()
    assert {len(document) for document in documents} <= {1, 2} and len(documents) == 20  # noqa: PLR2004
    assert Counter(choice.document for choice in collection.choices) == Counter(i for i, document in enumerate(documents) for _ in document)
    (both,) = [[value for field in sorted(collection.fields, key=lambda field: field.pointer) for value in field.values]]
    assert len(both) == sum(map(len, documents))


# --- streams -----------------------------------------------------------------------------------------


def test_a_document_depends_on_its_own_key_only() -> None:
    schema = model(TREE)
    whole = list(SyntheticGenerator().documents(schema, 12, (3, "s", 1)))
    assert list(SyntheticGenerator().documents(schema, 5, (3, "s", 1))) == whole[:5]
    collection = SyntheticGenerator().collection(schema, "s", 1, GeneratorConfig(), 3)
    n = min(12, len(collection.documents))
    assert collection.values()[:n] == whole[:n]
    others = [(4, "s", 1), (3, "t", 1), (3, "s", 2)]
    assert all(list(SyntheticGenerator().documents(schema, 12, key)) != whole for key in others)
    # Also when the parameters are the same.
    drawn = [SyntheticGenerator().collection(model(INTEGER), name, k, config(9, 1, 1), seed) for name, k, seed in (("s", 1, 3), ("t", 1, 3), ("s", 2, 3), ("s", 1, 4))]
    assert len({collection.documents for collection in drawn}) == len(drawn)
