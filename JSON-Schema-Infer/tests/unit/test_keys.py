"""Keys, references and Functional_Dependencies (task 56; Requirement 12)."""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.config import registry, thresholds
from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.observations import build_store
from jsinfer.core.paths import parse, render
from jsinfer.core.provenance import KIND_SPECIFIC_CONFIDENCE
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.deps import keys
from jsinfer.deps.keys import (
    ARRAY, COLLECTION, FdCandidate, KeyCandidate, ReferenceCandidate, fd_candidates, fd_confidence, holds, index_paths, key_candidates, key_confidence,
    mine_documents, reference_candidates, reference_confidence,
)  # fmt: skip
from jsinfer.io.load import load_schema
from jsinfer.io.emit import SchemaEmitter
from jsinfer.learn import fitting
from jsinfer.learn.synth import GeneratedCollection
from jsinfer.pipeline.infer import ValueSource, run_pipeline
from jsinfer.pipeline.naive_merge import naive_merge
from tests.conftest import write_bundle


def indexed(documents: list[Any]) -> keys.PathIndex:
    return index_paths(naive_merge(documents), root_view(build_store(documents, 3), FlagSet()))


def found_keys(documents: list[Any]) -> dict[str, tuple[str, int, int]]:
    return {render(key.path): (key.scope, key.n, key.distinct) for key in key_candidates(indexed(documents).scalars())}


# --- 56.1 key candidates --------------------------------------------------------------------------


def test_values_are_compared_as_json_schema_instances() -> None:
    # `1` equals `1.0`, so the Path holds a value twice; `1`, `"1"`, `true` and `null` are four values.
    assert found_keys([{"a": 1}, {"a": 1.0}, {"a": 2}]) == {}
    assert found_keys([{"a": 1}, {"a": "1"}, {"a": True}, {"a": None}]) == {"$.a": (COLLECTION, 4, 4)}
    # `null` counts as a value, and twice it is a repeat.
    assert found_keys([{"a": None}, {"a": 3}, {"a": None}]) == {}


def test_an_absent_field_gives_no_value_and_one_value_no_candidate() -> None:
    assert found_keys([{"a": 1}, {}, {"a": 2}, {"b": 0}]) == {"$.a": (COLLECTION, 2, 2)}  # `b` holds one value
    assert found_keys([{"a": 1}]) == {} and found_keys([{"a": [5]}, {}]) == {}
    # A Path that holds an array or an object is no scalar Path.
    assert found_keys([{"a": 1}, {"a": [2, 4]}, {"a": 3}]) == {"$.a[*]": (COLLECTION, 2, 2)}


def test_a_path_unique_in_every_array_and_repeated_across_documents() -> None:
    documents = [{"rows": [{"n": 1, "v": "x"}, {"n": 2, "v": "x"}]}, {"rows": [{"n": 1, "v": "y"}]}, {"rows": []}]
    assert found_keys(documents) == {"$.rows[*].n": (ARRAY, 3, 2)}
    # Distinct across the collection is the collection scope; no array with two values is no array scope.
    assert found_keys([{"rows": [{"n": 1}, {"n": 2}]}, {"rows": [{"n": 3}]}]) == {"$.rows[*].n": (COLLECTION, 3, 3)}
    assert found_keys([{"rows": [{"n": 1}]}, {"rows": [{"n": 1}]}]) == {}
    # The nearest enclosing array: the inner one.
    nested = [{"m": [[1, 2], [1, 3]]}, {"m": [[2]]}]
    assert found_keys(nested) == {"$.m[*][*]": (ARRAY, 5, 3)}
    assert found_keys([{"m": [[1, 1]]}, {"m": [[2]]}]) == {}


def test_flagged_values_do_not_count() -> None:
    documents = [{"a": 1}, {"a": 1}, {"a": 2}]
    flags = FlagSet()
    root = root_view(build_store(documents, 3), flags)
    flags.flag_document(1)
    index = index_paths(naive_merge(documents), root_view(root.store, flags))
    assert [(render(key.path), key.scope, key.n) for key in key_candidates(index.scalars())] == [("$.a", COLLECTION, 2)]


# --- 56.2 references and dependencies ----------------------------------------------------------------


def test_a_recursive_definition_of_several_branches_is_walked_once_per_level() -> None:
    # An expression tree: each of the four kinds holds `arg`. Every branch reached `arg` with the same rows, and
    # the definition was walked again for each: four to the power of the depth (58 s at depth 9).
    def tree(depth: int, kind: int) -> dict[str, Any]:
        return {"kind": f"k{kind}", "arg": tree(depth - 1, (kind + 1) % 4)} if depth else {"kind": f"k{kind}"}

    documents = [tree(24, number % 4) for number in range(8)]
    branches = [{"type": "object", "properties": {"kind": {"const": f"k{kind}"}, "arg": {"$ref": "#/$defs/e"}}, "required": ["kind"]} for kind in range(4)]
    model = SchemaModel(node_from_document({"$ref": "#/$defs/e", "$defs": {"e": {"oneOf": branches}}}))
    visits = []
    digest = View.digest
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(View, "digest", lambda self: (visits.append(1), digest(self))[1])
        index = index_paths(model, root_view(build_store(documents, 3), FlagSet()))
    deepest = parse("$" + ".arg" * 24 + ".kind")
    assert len(index.views[deepest]) == 8 and len(index.views) == 50 and len(visits) < 1000  # noqa: PLR2004
    # Each Path holds the definition, its four branches and the four nodes that refer to it, each once.
    below = parse("$.arg.arg")
    assert len(index.nodes[below]) == 9 and len(index.sites[below]) == 4 and index.reached[branches_of(model)[0].nid] >= {below}  # noqa: PLR2004


def branches_of(model: SchemaModel) -> list[Any]:
    return model.root.kw["$defs"]["e"].kw["oneOf"]


def references(documents: list[Any], targets: list[str]) -> list[tuple[str, str, int, int]]:
    found = reference_candidates(indexed(documents).scalars(), [parse(target) for target in targets])
    return [(render(one.path), render(one.target), one.n, one.distinct) for one in found]


def test_an_inclusion_that_holds_and_one_a_single_value_breaks() -> None:
    documents = [{"id": i, "parent": i // 2, "other": 9 if i == 5 else i} for i in range(6)]
    assert references(documents, ["$.id"]) == [("$.parent", "$.id", 6, 3)]  # `other` holds 9, which no `id` is
    assert references(documents, ["$.id", "$.other"]) == [("$.parent", "$.id", 6, 3), ("$.parent", "$.other", 6, 3)]
    # A key Path refers to no key but another, and a Path that is no selected key is no target.
    assert references([{"id": i, "twin": 5 - i} for i in range(6)], ["$.id", "$.twin"]) == [("$.id", "$.twin", 6, 6), ("$.twin", "$.id", 6, 6)]
    assert references(documents, []) == [] and references([{"id": 1, "p": 1.0}, {"id": 2}], ["$.id"]) == [("$.p", "$.id", 1, 1)]


def dependencies(documents: list[Any]) -> list[tuple[str, str, str, int, int]]:
    index = indexed(documents)
    found, refuted = fd_candidates(index.views, index.scalars())
    assert refuted == []
    return [(render(one.object), render(one.determinant), render(one.dependent), one.n, one.distinct) for one in found]


def test_a_dependency_needs_a_repeated_determinant() -> None:
    documents = [{"zip": z, "city": c, "n": i} for i, (z, c) in enumerate([("1", "A"), ("1", "A"), ("2", "B"), ("3", "B")])]
    assert dependencies(documents) == [("$", "$.zip", "$.city", 4, 3)]  # city -> zip is broken by B; `n` never repeats
    assert dependencies([{"zip": str(i), "city": "A"} for i in range(4)]) == []  # one city does not determine four zips, and no zip repeats
    assert dependencies([{"a": i, "b": i} for i in range(4)]) == []  # no determinant value occurs twice


def test_a_dependency_over_the_objects_that_hold_both() -> None:
    documents = [{"a": 1, "b": "x"}, {"a": 1, "b": "x"}, {"a": 1}, {"b": "z"}, {"a": 2, "b": None}, {"a": 2, "b": None}]
    assert dependencies(documents) == [("$", "$.a", "$.b", 4, 2), ("$", "$.b", "$.a", 4, 2)]
    # The nearest enclosing object of a pair is where it belongs: an inner pair is counted over the inner objects.
    inner = [{"o": {"a": 1, "b": 2}, "k": 0}, {"o": {"a": 1, "b": 2}, "k": 0}]
    assert dependencies(inner) == [
        ("$", "$.k", "$.o.a", 2, 1), ("$", "$.k", "$.o.b", 2, 1), ("$", "$.o.a", "$.k", 2, 1), ("$", "$.o.b", "$.k", 2, 1),
        ("$.o", "$.o.a", "$.o.b", 2, 1), ("$.o", "$.o.b", "$.o.a", 2, 1),
    ]  # fmt: skip


def test_no_dependency_across_an_array_step() -> None:
    documents = [{"k": "x", "rows": [{"a": 1, "b": 2}, {"a": 1, "b": 2}]}, {"k": "x", "rows": [{"a": 1, "b": 2}]}]
    found = dependencies(documents)
    assert [(one[0], one[1], one[2]) for one in found] == [("$.rows[*]", "$.rows[*].a", "$.rows[*].b"), ("$.rows[*]", "$.rows[*].b", "$.rows[*].a")]
    assert found[0][3:] == (3, 1)  # over the three elements, and `k` with a field of the elements is no pair


def test_a_dependency_found_on_a_sample_is_checked_on_all_objects() -> None:
    # `a` determines `b` but for the last object.
    documents = [{"a": i % 5, "b": i % 5} for i in range(200)] + [{"a": 0, "b": 9}]
    index = indexed(documents)
    drawn: list[Any] = []

    def stream(path: Any) -> Any:
        from jsinfer.core.determinism import rng

        drawn.append(path)
        return rng(0, "rules.fd_ind", render(path))

    found, refuted = fd_candidates(index.views, index.scalars(), None, 40, stream)
    assert drawn == [()] and [render(one.dependent) for one in found] == ["$.a"]  # `b` still determines `a`
    (one,) = refuted
    assert (render(one.determinant), render(one.dependent), one.n) == ("$.a", "$.b", 201) and (one.sample.sampled, one.sample.total) == (40, 201)
    assert found[0].sample == one.sample and found[0].n == 201
    # Without a sample the pair is no candidate, and nothing is refuted.
    assert [render(one.dependent) for one in fd_candidates(index.views, index.scalars(), None, 500, stream)[0]] == ["$.a"] and len(drawn) == 1


# --- 56.3 Confidence, thresholds and the objective -----------------------------------------------------


def test_the_confidences() -> None:
    assert key_confidence(2) == pytest.approx(0.5) and key_confidence(1) == 0.0 and key_confidence(3) == pytest.approx(1 - 6 / 27) and key_confidence(10**6) == 1.0
    assert key_confidence(50) == pytest.approx(1 - math.factorial(50) / 50**50)
    assert reference_confidence(1) == 0.5 and reference_confidence(3) == 0.875 and reference_confidence(5000) == 1.0
    assert fd_confidence(4, 3) == 0.5 and fd_confidence(4, 4) == 0.0 and fd_confidence(10**6, 2) == 1.0
    assert KeyCandidate((), COLLECTION, 2, 2).confidence == key_confidence(2) and ReferenceCandidate((), (), 9, 3).confidence == 0.875
    assert FdCandidate((), (), (), 4, 3).confidence == 0.5


def test_the_registry_entries() -> None:
    for name, technique, kind in (("keys.min_confidence", "rules.keys", "key"), ("ind.min_confidence", "rules.fd_ind", "reference"), ("fd.min_confidence", "rules.fd_ind", "fd")):
        spec = thresholds.spec(name)
        assert (spec.technique, spec.decision_point, spec.objective, spec.admissible) == (technique, kind, thresholds.SPLIT_HALF_F1, (0.0, 1.0))
        assert name in registry.get(technique).thresholds and registry.decision_point(kind).cutoff_only
        assert fitting.OBJECTIVES[spec.objective] == (fitting.split_half_f1, fitting._split_half_examples)
    assert registry.get("rules.keys").implemented and registry.get("rules.keys").default_enabled and not registry.get("rules.keys").superlinear
    fd = registry.get("rules.fd_ind")
    assert fd.implemented and fd.default_enabled and fd.superlinear and fd.sample_param == "sample.fd"
    assert {"rules.keys", "rules.fd_ind"} <= set(KIND_SPECIFIC_CONFIDENCE)


def collection(number: int, documents: list[Any], split: str = "val") -> GeneratedCollection:
    import json

    return GeneratedCollection("s", number, split, None, tuple(json.dumps(document).encode() for document in documents), {}, (), ())  # type: ignore[arg-type]


def test_the_split_half_objective() -> None:
    config = RunConfiguration.resolve({"workers": 1})
    # `id` is a key of every half; `n` is distinct in a half of four only by chance; `kind` determines `label`.
    documents = [{"id": i, "n": i % 5, "kind": i % 2, "label": "ab"[i % 2], "ref": i % 3} for i in range(40)]
    val = fitting._split_half_examples([collection(0, documents), collection(1, documents, "train"), collection(2, documents[:3])], config, "data")
    assert len(val) == 0 and sorted(val.parts) == ["fd.min_confidence", "ind.min_confidence", "keys.min_confidence"]
    held = val.parts["keys.min_confidence"]
    assert [(render(example.path), example.truth.holds) for example in held] == [("$.id", True)] and all(example.collection.k == 0 for example in held)
    assert held.statistics == {"keys.min_confidence": [key_confidence(20)]}
    fds = {(render(example.path), example.truth.holds) for example in val.parts["fd.min_confidence"]}
    assert fds == {("$", True)} and len(val.parts["fd.min_confidence"]) >= 2
    assert len(val.parts["ind.min_confidence"]) >= 1 and all(isinstance(example.truth.holds, bool) for example in val.parts["ind.min_confidence"])
    # The same seed cuts the same halves.
    again = fitting._split_half_examples([collection(0, documents)], config, "data")
    assert [example.truth for example in again.parts["fd.min_confidence"]] == [example.truth for example in val.parts["fd.min_confidence"]]

    spec = thresholds.spec("keys.min_confidence")
    truths = [(0.2, False), (0.6, True), (0.9, True), (0.95, False)]
    made = fitting.ValidationExamples(
        tuple(fitting.ValidationExample(collection(0, []), (), fitting._Held(confidence, right)) for confidence, right in truths), config, "data",
        {"keys.min_confidence": [confidence for confidence, _ in truths]},
    )  # fmt: skip
    scores = {value: fitting.split_half_f1(made, spec, value, {}) for value in (0.0, 0.6, 0.9, 0.95, 1.0)}
    assert scores == {0.0: pytest.approx(2 / 3), 0.6: pytest.approx(0.8), 0.9: pytest.approx(0.5), 0.95: 0.0, 1.0: 0.0}
    fitted = fitting.fit_threshold(spec, made)
    assert fitted.value == 0.6 and fitted.objective_value == pytest.approx(0.8) and fitted.n_examples == 4  # type: ignore[union-attr]


def test_what_holds_on_other_documents() -> None:
    mined = mine_documents([{"id": i, "p": i // 2, "k": i % 2, "l": "ab"[i % 2], "rows": [{"n": 1}, {"n": 2}]} for i in range(6)])
    by_text = {
        **{f"key {render(one.path)}": one for one in mined.keys},
        **{f"ref {render(one.path)} {render(one.target)}": one for one in mined.references},
        **{f"fd {render(one.determinant)} {render(one.dependent)}": one for one in mined.dependencies},
    }
    assert {"key $.id", "key $.rows[*].n", "ref $.p $.id", "fd $.k $.l", "fd $.l $.k"} <= set(by_text)

    def on(documents: list[Any], name: str) -> bool | None:
        return holds(by_text[name], root_view(build_store(documents, 3), FlagSet()))

    assert on([{"id": 1}, {"id": 2}, {}], "key $.id") is True and on([{"id": 1}, {"id": 1.0}], "key $.id") is False
    assert on([{"rows": [{"n": 1}]}, {"rows": [{"n": 1}, {"n": 2}]}], "key $.rows[*].n") is True and on([{"rows": [{"n": 1}, {"n": 1}]}], "key $.rows[*].n") is False
    assert on([{"id": 3, "p": 3}], "ref $.p $.id") is True and on([{"id": 3, "p": 4}], "ref $.p $.id") is False and on([{"p": 4}], "ref $.p $.id") is False
    assert on([{"k": 0, "l": "a"}, {"k": 0, "l": "a"}, {"k": 1}], "fd $.k $.l") is True and on([{"k": 0, "l": "a"}, {"k": 0, "l": "b"}], "fd $.k $.l") is False
    assert on([{"k": 0, "l": "a"}, {"k": 0, "l": "b"}], "fd $.l $.k") is True
    # Documents that hold no value of a candidate cannot test it: it is neither right nor wrong.
    assert on([{"x": 1}], "key $.id") is None and on([{"rows": []}], "key $.rows[*].n") is None and on([{"id": 3}], "ref $.p $.id") is None
    assert on([{"z": 1}], "fd $.k $.l") is None and on([{"k": 0}, {"l": "a"}], "fd $.k $.l") is None
    # A reference is looked for among the keys of the collection its documents are a part of.
    whole = root_view(build_store([{"id": 3}, {"id": 5, "p": 3}, {"p": 9}], 3), FlagSet())
    second = whole.subset(np.array([False, True, False]))
    assert holds(by_text["ref $.p $.id"], second) is False and holds(by_text["ref $.p $.id"], second, whole) is True
    assert holds(by_text["ref $.p $.id"], whole.subset(np.array([False, False, True])), whole) is False


def test_a_candidate_the_second_half_cannot_test_is_no_example() -> None:
    config = RunConfiguration.resolve({"workers": 1})
    # Every document holds `same`, its own `id`; one in twenty holds `rare`, which a half may not hold at all.
    documents = [{"id": i, "same": i} | ({"rare": i} if i % 20 == 0 else {}) for i in range(40)]
    val = fitting._split_half_examples([collection(number, documents) for number in range(12)], config, "data")
    references = val.parts["ind.min_confidence"]
    by_path: dict[str, list[bool]] = {}
    for example in references:
        by_path.setdefault(render(example.path), []).append(example.truth.holds)
    assert by_path["$.same"] == [True] * 12
    # `rare` is in two documents: a candidate where the first half holds one, an example where the second holds the other.
    # Counted as holding, as before, it was an example of every collection whose first half holds one.
    tested = {example.collection.k for example in references if render(example.path) == "$.rare"}
    assert 0 < len(tested) < 12 and all(by_path["$.rare"])  # noqa: PLR2004
    assert references.statistics["ind.min_confidence"] == [example.truth.confidence for example in references]


# --- 56.3 and 56.4 selection and emission in a run ------------------------------------------------------

ORDERS: list[Any] = [
    {
        "id": i, "code": f"c{i}", "owner": (i * 7) % 60, "kind": ["a", "b", "c"][i % 3], "label": ["A", "B", "C"][i % 3], "tags": [f"t{j}" for j in range(i % 4)],
        "items": [{"sku": f"s{j}", "qty": (i + j) % 5} for j in range(i % 3 + 1)],
    }
    for i in range(60)
]  # fmt: skip


def run(tmp_path: Path, documents: list[Any], cuts: dict[str, float] | None = None, **flags: Any) -> Any:
    cuts = {"keys.min_confidence": 0.9, "ind.min_confidence": 0.9, "fd.min_confidence": 0.9} if cuts is None else cuts
    bundle = write_bundle(tmp_path / f"bundle{len(list(tmp_path.iterdir()))}", thresholds={name: {"value": value} for name, value in cuts.items()})
    config = RunConfiguration.resolve({"model_bundle": str(bundle), "workers": 1, **{name.replace("__", "."): value for name, value in flags.items()}})
    return run_pipeline(ValueSource(documents), config)


def entries(result: Any, kind: str) -> list[dict[str, Any]]:
    return [entry for entry in result.report["decisions"] if entry["kind"] == kind]


def test_selected_candidates_are_written_with_their_records(tmp_path: Path) -> None:
    result = run(tmp_path, ORDERS)
    properties = result.document["properties"]
    assert properties["code"]["x-key"] == "collection" and properties["id"]["x-key"] == "collection" and properties["id"]["x-references"] == "$.owner"
    assert properties["owner"]["x-references"] == "$.id" and "x-key" not in properties["kind"]
    # A List of unique scalars has `uniqueItems`; a key at a field of object elements is an annotation only.
    assert properties["tags"]["uniqueItems"] is True and properties["tags"]["items"]["x-key"] == "array"
    rows = properties["items"]
    assert rows["items"]["properties"]["sku"]["x-key"] == "array" and "uniqueItems" not in rows and "x-key" not in rows["items"]
    assert result.document["x-functional-dependency"] == [{"determinant": "$.kind", "dependent": "$.label"}, {"determinant": "$.label", "dependent": "$.kind"}]
    # The emitted `uniqueItems` passes the soundness check with no relaxation.
    (counts,) = result.report["soundness"]
    assert (counts["relaxations"], counts["removals"], counts["failed_first_pass"]) == (0, 0, 0) and result.report["status"] == {"state": "ok"}

    import json

    records = json.loads(result.explanation_bytes)["records"]
    assert sorted(records) == sorted(result.pointers.values())
    key = records["/properties/code/x-key"]
    assert (key["technique"], key["confidence"], key["cutoff"]) == ("rules.keys", key_confidence(60), {"source": "keys.min_confidence", "value": 0.9})
    assert key["support"] == {"consistent": 60, "total": 60, "ratio": 1.0} and key["details"] == {"scope": "collection", "path": "$.code", "observations": 60, "distinct": 60}
    unique = records["/properties/tags/uniqueItems"]
    assert (unique["technique"], unique["details"], unique["support"]["total"]) == ("rules.keys", {"key": "array", "elements": "$.tags[*]"}, 60)
    reference = records["/properties/owner/x-references"]
    assert (reference["technique"], reference["cutoff"]["source"], reference["confidence"]) == ("rules.fd_ind", "ind.min_confidence", 1.0)
    assert reference["details"]["references"] == "$.id" and reference["details"]["distinct"] == 60
    dependency = records["/x-functional-dependency"]
    assert (dependency["technique"], dependency["cutoff"]["source"], dependency["support"]["total"]) == ("rules.fd_ind", "fd.min_confidence", 60)
    assert [(one["determinant"], one["dependent"], one["observations"], one["distinct"]) for one in dependency["details"]["dependencies"]] == [
        ("$.kind", "$.label", 60, 3), ("$.label", "$.kind", 60, 3),
    ]  # fmt: skip
    assert "sample" not in dependency

    # The Schema_Loader returns the annotations unchanged.
    again = load_schema(result.document)
    assert again.fully_supported and SchemaEmitter().layout(again)[0] == result.document


def test_a_candidate_below_its_threshold_is_recorded_and_not_written(tmp_path: Path) -> None:
    documents = [{"a": i, "b": i % 2, "c": "xy"[i % 2]} for i in range(3)]
    result = run(tmp_path, documents, {"keys.min_confidence": 0.9, "ind.min_confidence": 0.9, "fd.min_confidence": 0.9})
    assert "x-key" not in str(result.document) and "x-functional-dependency" not in result.document
    (entry,) = entries(result, "key")
    assert (entry["path"], entry["method"], entry["selected"], entry["candidates"]) == ("$.a", "fallback", "none", [{"outcome": "none"}])
    assert entry["details"] == {
        "scope": "collection", "path": "$.a", "observations": 3, "distinct": 3, "confidence": key_confidence(3),
        "threshold": {"name": "keys.min_confidence", "value": 0.9},
    }  # fmt: skip
    dependencies = entries(result, "fd")
    assert sorted((one["details"]["determinant"], one["details"]["dependent"], one["details"]["confidence"], one["selected"]) for one in dependencies) == [
        ("$.b", "$.c", 0.5, "none"), ("$.c", "$.b", 0.5, "none"),
    ]  # fmt: skip
    assert all(one["details"]["threshold"] == {"name": "fd.min_confidence", "value": 0.9} and one["details"]["object"] == "$" for one in dependencies)
    assert entries(result, "reference") == []  # no key was selected
    # At a lower threshold the same candidates are selected.
    lower = run(tmp_path, documents, {"keys.min_confidence": 0.5, "ind.min_confidence": 0.5, "fd.min_confidence": 0.5})
    assert lower.document["properties"]["a"]["x-key"] == "collection" and len(lower.document["x-functional-dependency"]) == 2
    assert {entry["selected"] for entry in entries(lower, "key")} == {"collection"} and entries(lower, "key")[0]["method"] == "priority"
    assert [(one["path"], one["selected"], one["details"]["confidence"]) for one in entries(lower, "reference")] == [("$.b", "$.a", 0.75)]
    assert lower.document["properties"]["b"]["x-references"] == "$.a"


def test_the_fallbacks(tmp_path: Path) -> None:
    def annotations(result: Any) -> set[str]:
        import json

        return {keyword for keyword in ("x-key", "x-references", "x-functional-dependency", "uniqueItems") if f'"{keyword}"' in json.dumps(result.document)}

    assert annotations(run(tmp_path, ORDERS)) == {"x-key", "x-references", "x-functional-dependency", "uniqueItems"}
    # Without key discovery: no key, no `uniqueItems`, no reference; the dependencies stay.
    without_keys = run(tmp_path, ORDERS, techniques__rules__keys=False)
    assert annotations(without_keys) == {"x-functional-dependency"} and entries(without_keys, "key") == entries(without_keys, "reference") == []
    # Without the other Technique: keys alone.
    without_fd = run(tmp_path, ORDERS, techniques__rules__fd_ind=False)
    assert annotations(without_fd) == {"x-key", "uniqueItems"} and entries(without_fd, "fd") == entries(without_fd, "reference") == []
    # A Model_Bundle without a threshold: the Fallback_Behavior of the kind, and the substitution in the report.
    partly = run(tmp_path, ORDERS, {"keys.min_confidence": 0.9, "fd.min_confidence": 7.0})
    assert annotations(partly) == {"x-key", "uniqueItems"}
    missing = {(one["name"], one["technique"], one["kind"], one["reason"], one["fallback"]) for one in partly.report["substitutions"]}
    assert {("ind.min_confidence", "rules.fd_ind", "reference", "missing", "none"), ("fd.min_confidence", "rules.fd_ind", "fd", "invalid", "none")} <= missing
    nothing = run(tmp_path, ORDERS, {})
    assert annotations(nothing) == set() and [entry for kind in ("key", "reference", "fd") for entry in entries(nothing, kind)] == []
    assert {"keys.min_confidence", "ind.min_confidence", "fd.min_confidence"} <= {one["name"] for one in nothing.report["substitutions"]}


def test_a_dependency_refuted_on_all_objects_is_dropped_with_its_counts(tmp_path: Path) -> None:
    # `a` and `c` determine one another; `b` goes with them but for the last object, which a sample of 40 misses.
    documents = [{"a": i % 5, "b": f"v{i % 5}", "c": f"w{i % 5}"} for i in range(200)] + [{"a": 0, "b": "v1", "c": "w0"}]
    result = run(tmp_path, documents, None, **{"sample.fd": 40})
    assert result.document["x-functional-dependency"] == [{"determinant": "$.a", "dependent": "$.c"}, {"determinant": "$.c", "dependent": "$.a"}]
    dropped = [entry for entry in result.report["rejected"] if entry["kind"] == "fd"]
    assert sorted((one["candidate"]["determinant"], one["candidate"]["dependent"]) for one in dropped) == [("$.a", "$.b"), ("$.b", "$.a"), ("$.b", "$.c"), ("$.c", "$.b")]
    assert all(one["reason"] == keys.REFUTED and one["details"] == {"sampled": 40, "total": 201} and one["candidate"]["object"] == "$" for one in dropped)
    assert len(entries(result, "fd")) == 2 and all(entry["details"]["sample"] == {"sampled": 40, "total": 201} for entry in entries(result, "fd"))
    import json

    assert json.loads(result.explanation_bytes)["records"]["/x-functional-dependency"]["sample"] == {"sampled": 40, "total": 201}
    # With every object searched the pairs with `b` are no candidates, and nothing is dropped.
    whole = run(tmp_path, documents)
    assert whole.document["x-functional-dependency"] == result.document["x-functional-dependency"] and not [entry for entry in whole.report["rejected"] if entry["kind"] == "fd"]


def test_a_path_of_a_shared_subschema_is_not_mined(tmp_path: Path) -> None:
    def address(i: int) -> dict[str, Any]:
        return {"street": f"{i % 9 + 1} Main St", "city": ["Oslo", "Lima", "Pune"][i % 3], "zip": f"{10000 + i}", "geo": {"lat": i % 5 * 1.5, "lon": i % 4 * 2.5}}

    documents = [{"id": i, "billing": address(i), "shipping": address(i + 100)} for i in range(40)]
    result = run(tmp_path, documents)
    billing, shipping = result.document["properties"]["billing"], result.document["properties"]["shipping"]
    assert billing["$ref"] == shipping["$ref"] == "#/$defs/billing"
    # `zip` is distinct under each of the two Paths, and its one subschema would speak of both.
    assert "x-key" not in str(result.document["$defs"]) and "x-functional" not in str(result.document["$defs"]) and {entry["path"] for entry in entries(result, "key")} == {"$.id"}
    # What is said of the objects of one of the two Paths stands beside its `$ref`.
    assert billing["x-functional-dependency"] == [{"determinant": "$.billing.street", "dependent": "$.billing.city"}]
    assert shipping["x-functional-dependency"] == [{"determinant": "$.shipping.street", "dependent": "$.shipping.city"}]
    assert result.document["properties"]["id"]["x-key"] == "collection" and result.report["status"] == {"state": "ok"}
