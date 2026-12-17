"""Normalized Path sets, the near-duplicate cut-off, and the groups (task 35.4)."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from jsinfer.bench import splits
from jsinfer.bench.splits import CorpusManifest, ManifestEntry, SimilarClasses, examine, group_schemas, jaccard, near_duplicates, select_cutoff, similar_classes
from jsinfer.config import resources
from jsinfer.core.paths import render
from jsinfer.corpus.normalize import normalized_path_set
from jsinfer.io.load import load_schema


def paths(schema: Any, ref_depth: int = 8, max_paths: int = 1_000) -> set[str]:
    return {render(path) for path in normalized_path_set(load_schema(schema), ref_depth, max_paths)}


def fields(*names: str) -> dict[str, Any]:
    return {"properties": dict.fromkeys(names, True)}


# --- Path sets -------------------------------------------------------------------------------


def test_the_paths_of_every_branch_with_normalized_names() -> None:
    schema = {
        "properties": {"userName": {"items": fields("ZIP-code")}, "user_name": fields("b")},
        "anyOf": [fields("c"), {"oneOf": [fields("d")]}],
        "allOf": [fields("e")], "if": fields("f"), "then": fields("g"), "else": fields("h"),
        "additionalProperties": fields("v"), "$defs": {"unused": fields("never")},
    }  # fmt: skip
    found = paths(schema)
    assert found >= {"$", "$.user_name", "$.user_name[*]", "$.user_name[*].zip_code", "$.user_name.b", "$.c", "$.d", "$.e"}
    assert not any("never" in one or "userName" in one for one in found)
    assert paths(True) == paths({"type": "string"}) == {"$"}


def test_a_reference_is_followed_up_to_the_depth_of_its_path() -> None:
    tree = {"$ref": "#/$defs/n", "$defs": {"n": {"properties": {"next": {"$ref": "#/$defs/n"}}}}}
    for depth in range(4):
        assert paths(tree, ref_depth=depth) == {"$" + ".next" * i for i in range(depth + 2)}
    assert paths({"$ref": "#"}) == {"$"}  # a reference to itself ends


def test_a_path_reached_twice_is_opened_by_each_subschema_there() -> None:
    both = {"allOf": [{"properties": {"a": fields("x")}}, {"properties": {"a": fields("y")}}]}
    assert paths(both) == {"$", "$.a", "$.a.x", "$.a.y"}


def test_no_path_is_opened_past_the_limit_and_short_ones_come_first() -> None:
    deep = {"properties": {"a": {"properties": {"deep": fields("deeper")}}, "b": {"properties": {"deep": fields("deeper")}}}}
    assert paths(deep, max_paths=5) == {"$", "$.a", "$.b", "$.a.deep", "$.b.deep"}
    assert [len(paths(deep, max_paths=most)) for most in (1, 4, 6, 7, 8)] == [1, 4, 6, 7, 7]
    many = {"$ref": "#/$defs/n", "$defs": {"n": {"properties": {f"k{i}": {"$ref": "#/$defs/n"} for i in range(10)}}}}
    assert len(paths(many, max_paths=300)) == 300


def test_a_schema_that_cannot_be_loaded_has_no_paths() -> None:
    contents = [b"{", json.dumps(fields("a")).encode(), b'{"type": 5}']
    held = examine(contents, 8, 100)
    assert [one.paths for one in held] == [frozenset(), {"$", "$.a"}, frozenset()] and examine(contents, 8, 100, workers=2) == held


# --- similarity ------------------------------------------------------------------------------


def sets_of(*sizes: int) -> list[frozenset[str]]:
    return [frozenset(str(i) for i in range(size)) for size in sizes]


def test_equal_sets_form_a_class_and_candidates_get_their_exact_similarity() -> None:
    held = [*sets_of(20, 18, 20), frozenset(), frozenset("xyz"), frozenset()]
    similar = similar_classes(held, 128, 32, 0)
    assert similar.members == ((0, 2), (1,), (4,)) and similar.pairs == ((0, 1, 18 / 20),)
    values, counts = similar.similarities()
    assert values.tolist() == [0.9, 1.0] and counts.tolist() == [2.0, 1.0]  # two pairs of schemas between the classes, one within
    assert jaccard(held[0], held[3]) == jaccard(held[3], held[3]) == 0.0


# --- the cut-off -----------------------------------------------------------------------------


def spread(centre: float, width: float, count: int) -> np.ndarray:
    """Similarities whose logits are normal around ``centre``."""
    return 1 / (1 + np.exp(-(centre + width * np.random.Generator(np.random.PCG64(5)).standard_normal(count))))


def chosen(*parts: np.ndarray, cap: float = 1.0) -> splits.CutoffChoice:
    values, counts = np.unique(np.concatenate(parts), return_counts=True)
    return select_cutoff(values, counts.astype(float), cap)


def test_two_clusters_are_cut_between_them() -> None:
    choice = chosen(spread(-1, 0.4, 500), spread(3, 0.4, 500))
    assert choice.components == 2 and len(choice.bic) == 3 and min(choice.bic) == choice.bic[1] and choice.pairs == 1000
    # Equal weights and widths: halfway on the logit scale, at 1.
    assert abs(np.log(choice.selected / (1 - choice.selected)) - 1) < 0.15 and choice.effective == choice.selected
    assert choice.criterion == "BIC"


def test_one_cluster_separates_nothing() -> None:
    choice = chosen(spread(0, 0.5, 800), cap=0.9)
    assert (choice.components, choice.selected, choice.effective) == (1, 1.0, 0.9)
    assert (chosen(np.array([0.5])).components, chosen(np.array([0.5])).selected) == (1, 1.0)
    empty = select_cutoff(np.array([]), np.array([]), 0.9)
    assert (empty.selected, empty.effective, empty.components, empty.bic, empty.pairs) == (1.0, 0.9, 1, (), 0)


def test_the_cut_lies_where_the_posterior_is_one_half() -> None:
    lower, upper = (np.sort(np.log(part / (1 - part))) for part in (spread(-1, 0.4, 500), spread(3, 0.4, 500)))
    fitted = splits._best_fit(np.concatenate([lower, upper]), np.repeat([1.0, 99.0], 500), 2)
    assert np.exp(fitted.log_weights) == pytest.approx([0.01, 0.99], abs=1e-3)
    # With 99 pairs in the upper cluster for one in the lower, the point is nearer the lower: 1 - 0.16 ln(99) / 4.
    assert splits._boundary(fitted, lower[0]) == pytest.approx(1 - 0.16 * np.log(99) / 4, abs=0.05)


def test_three_clusters_and_the_cap() -> None:
    choice = chosen(spread(-4, 0.3, 300), spread(0, 0.3, 300), spread(5, 0.3, 300), cap=0.9)
    assert choice.components == 3 and 0.9 < choice.selected < 0.97 and choice.effective == 0.9


def test_a_count_stands_for_that_many_equal_pairs() -> None:
    values = np.sort(np.concatenate([spread(-1, 0.4, 60), spread(3, 0.4, 60)]))
    weighted, repeated = select_cutoff(values, np.full(120, 3.0), 1.0), chosen(*[values] * 3)
    assert weighted == repeated and weighted.pairs == 360


def test_similarities_of_zero_and_one_have_a_logit() -> None:
    choice = select_cutoff(np.array([0.2, 0.3, 1.0]), np.array([40.0, 40.0, 200.0]), 1.0)
    assert all(np.isfinite(choice.bic)) and 0.3 < choice.selected < 1.0


# --- groups ----------------------------------------------------------------------------------


def manifest_of(*catalogs: tuple[str, ...]) -> CorpusManifest:
    return CorpusManifest(tuple(ManifestEntry(chr(97 + i), "fixture", "x", catalog=held) for i, held in enumerate(catalogs)), Path("m.json"))


def test_grouping_is_transitive_and_takes_pairs_at_the_cut_off() -> None:
    similar = SimilarClasses(((0,), (1,), (2,), (3, 4), (5,)), ((0, 1, 0.9), (1, 2, 0.95), (2, 3, 0.89), (3, 4, 0.9)))
    assert group_schemas(manifest_of(*[()] * 7), similar, 0.9) == {"a": "a", "b": "a", "c": "a", "d": "d", "e": "d", "f": "d", "g": "g"}


def test_the_versions_of_a_catalog_entry_are_one_group_however_different() -> None:
    held = manifest_of(("t",), (), ("u", "t"), ("u",), ())
    assert group_schemas(held, SimilarClasses((), ()), 0.9) == {"a": "a", "b": "b", "c": "a", "d": "a", "e": "e"}


def corpus_of(directory: Path, schemas: dict[str, Any], catalog: dict[str, tuple[str, ...]] | None = None) -> CorpusManifest:
    entries = []
    for name, schema in sorted(schemas.items()):
        (directory / f"{name}.json").write_text(schema if isinstance(schema, str) else json.dumps(schema))
        entries.append(ManifestEntry(name, "fixture", f"{name}.json", catalog=(catalog or {}).get(name, ())))
    return CorpusManifest(tuple(entries), directory / "manifest.json")


def test_the_groups_of_a_corpus(tmp_path: Path) -> None:
    names = [f"f{i}" for i in range(30)]
    schemas = {
        "b-all": fields(*names), "a-most": fields(*names[:-1]), "c-half": fields(*names[:15]), "d-other": fields("x", "y", "z"),
        "e-broken": "{", "f-broken": "[", "g-broken": "]",
    }  # fmt: skip
    corpus = corpus_of(tmp_path, schemas, {"d-other": ("t",), "f-broken": ("t",)})
    held = near_duplicates(corpus, resources.defaults(), seed=0)
    assert held.cutoff.selected > held.cutoff.effective == 0.9
    assert held.groups == {
        "a-most": "a-most", "b-all": "a-most", "c-half": "c-half", "d-other": "d-other", "e-broken": "e-broken", "f-broken": "d-other", "g-broken": "g-broken",
    }  # fmt: skip
    assert held.examined["e-broken"].paths == frozenset() and len(held.examined["c-half"].paths) == 16
    assert near_duplicates(corpus, resources.defaults(), seed=0, workers=2) == held
    loose = near_duplicates(corpus, {**resources.defaults(), "split.max_cutoff": 0.4}, seed=0)
    assert loose.groups["c-half"] == "a-most"


def test_the_cap_groups_a_pair_below_the_value_selected(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    names = [f"f{i}" for i in range(30)]
    corpus = corpus_of(tmp_path, {"a": fields(*names), "b": fields(*names[:-1])})
    monkeypatch.setattr(splits, "select_cutoff", lambda values, counts, cap: select_cutoff(np.array([0.2, 0.3, 1.0]), np.array([40.0, 40.0, 200.0]), cap))
    tight = near_duplicates(corpus, {**resources.defaults(), "split.max_cutoff": 0.99}, seed=0)
    assert tight.cutoff.components > 1 and tight.cutoff.selected > 0.97
    capped = near_duplicates(corpus, resources.defaults(), seed=0)
    assert capped.cutoff.selected == tight.cutoff.selected and capped.cutoff.effective == 0.9 and capped.groups == {"a": "a", "b": "a"}
