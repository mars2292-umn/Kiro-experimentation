"""Views and the FlagSet (task 11.4)."""

from __future__ import annotations

from typing import Any

import numpy as np
import pytest

from jsinfer.core.determinism import rng
from jsinfer.core.jsonvalue import JType
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, ROOT, key_step, parse
from jsinfer.core.sampling import SampleInfo
from jsinfer.core.views import FlagSet, View, ViewPart, root_view, sample_rows

DOCS: list[Any] = [
    {"user": {"name": "ada", "langs": ["en", "fr"]}, "scores": {"a": 1, "b": 2}, "rows": [[1, 2], [3]]},
    {"user": {"name": "bob", "langs": []}, "scores": {"c": 3}, "rows": []},
    {"user": {"name": "cy", "langs": ["de"]}, "scores": {}, "rows": [[4, 5, 6]]},
    {"user": None, "scores": {"a": 9}},
    [7, 8],
]


@pytest.fixture
def store():
    return build_store(DOCS, 2)


def values(view: View) -> list[Any]:
    """The scalar values of a view's rows, None for arrays and objects."""
    return [view.store.values[i] if i >= 0 else None for i in view.array("value").tolist()]


def test_the_root_view_holds_one_row_per_document(store) -> None:
    root = root_view(store, FlagSet())
    assert root.path == ROOT and len(root) == 5 and root.array("doc").tolist() == [0, 1, 2, 3, 4]
    assert [part.column for part in root.parts] == [ROOT]
    assert root.parts[0].rows.dtype == np.int64


def test_child_views_of_nested_records(store) -> None:
    root = root_view(store, FlagSet())
    user = root.child_key("user")
    assert user.path == parse("$.user") and user.array("doc").tolist() == [0, 1, 2, 3]
    assert user.array("jtype").tolist() == [JType.OBJECT] * 3 + [JType.NULL]
    name = user.child_key("name")
    assert name.path == parse("$.user.name") and values(name) == ["ada", "bob", "cy"]
    assert name.array("doc").tolist() == [0, 1, 2]
    assert len(root.child_key("absent")) == 0 and len(user.child_key("scores")) == 0
    assert len(root.child_key("user").child_key("name").child_key("x")) == 0


def test_a_key_is_looked_up_under_the_views_own_parents_only(store) -> None:
    # "a" is a key of `scores`; it is not a key of the root objects or of `user`.
    root = root_view(store, FlagSet())
    assert values(root.child_key("scores").child_key("a")) == [1, 9]
    assert len(root.child_key("a")) == 0 and len(root.child_key("user").child_key("a")) == 0


def test_child_views_of_maps(store) -> None:
    scores = root_view(store, FlagSet()).child_key("scores")
    members = scores.child_map()
    assert members.path == (key_step("scores"), MAPVAL_STEP)
    assert values(members) == [1, 2, 3, 9] and members.array("doc").tolist() == [0, 0, 1, 3]
    assert [store.keys[k] for k in members.array("key").tolist()] == ["a", "b", "c", "a"]
    assert len(root_view(store, FlagSet()).child_map()) == 3 + 3 + 3 + 2


def test_child_views_of_arrays(store) -> None:
    root = root_view(store, FlagSet())
    langs = root.child_key("user").child_key("langs").elements()
    assert langs.path == parse("$.user.langs[*]") and values(langs) == ["en", "fr", "de"]
    assert langs.array("pos").tolist() == [0, 1, 0]
    rows = root.child_key("rows").elements()
    assert rows.array("size").tolist() == [2, 1, 3]
    cells = rows.elements()
    assert cells.path == parse("$.rows[*][*]") and values(cells) == [1, 2, 3, 4, 5, 6]
    assert values(rows.elements(0)) == [1, 3, 4] and values(rows.elements(1)) == [2, 5] and values(rows.elements(2)) == [6]
    assert len(rows.elements(3)) == 0
    assert values(root.elements()) == [7, 8] and values(root.elements(1)) == [8]
    assert len(root.child_key("scores").elements()) == 0


def test_subset_and_of_type(store) -> None:
    user = root_view(store, FlagSet()).child_key("user")
    objects = user.of_type(JType.OBJECT)
    assert len(objects) == 3 and objects.path == user.path
    assert values(objects.child_key("name")) == ["ada", "bob", "cy"]
    picked = user.subset(np.array([False, True, False, True]))
    assert picked.array("doc").tolist() == [1, 3] and values(picked.child_key("name")) == ["bob"]
    for bad in (np.array([True]), np.array([1, 0, 1, 0]), [True] * 5):
        with pytest.raises(ValueError):
            user.subset(np.asarray(bad))


def test_a_union_of_paths_has_one_part_per_column(store) -> None:
    root = root_view(store, FlagSet())
    names = root.child_key("user").child_key("name")
    scores = root.child_key("scores").child_map()
    both = names.union(scores)
    assert both.path == names.path and len(both.parts) == 1 and len(both) == 7
    langs = root.child_key("user").child_key("langs").elements()
    mixed = names.union(langs)
    assert [part.column for part in mixed.parts] == sorted([(MAPVAL_STEP, MAPVAL_STEP), (MAPVAL_STEP, MAPVAL_STEP, ELEM_STEP)])
    assert len(mixed) == 6 and sorted(values(mixed)) == ["ada", "bob", "cy", "de", "en", "fr"]
    assert len(mixed.subset(np.array([True, False] * 3))) == 3
    assert len(names.union(names)) == 3
    with pytest.raises(ValueError):
        names.union(root_view(build_store(DOCS, 2), FlagSet()))


def test_flagging_a_document_removes_its_rows_everywhere(store) -> None:
    flags = FlagSet()
    assert flags.flag_document(0) is True and flags.flag_document(0) is False and flags.epoch == 1
    root = root_view(store, flags)
    assert root.array("doc").tolist() == [1, 2, 3, 4]
    assert values(root.child_key("user").child_key("name")) == ["bob", "cy"]
    assert values(root.child_key("scores").child_map()) == [3, 9]
    assert values(root.child_key("rows").elements().elements()) == [4, 5, 6]
    assert flags.documents().tolist() == [0] and flags.is_flagged_document(0) and not flags.is_flagged_document(1)


def test_flagging_a_row_removes_it_and_its_descendants(store) -> None:
    flags = FlagSet()
    user = root_view(store, flags).child_key("user")
    (part,) = user.parts
    flags.flag_item(part.column, int(part.rows[1]))  # the `user` object of document 1
    root = root_view(store, flags)
    assert root.child_key("user").array("doc").tolist() == [0, 2, 3]
    assert values(root.child_key("user").child_key("name")) == ["ada", "cy"]
    assert values(root.child_key("user").child_key("langs").elements()) == ["en", "fr", "de"]
    # The document itself and its other members stay.
    assert len(root) == 5 and values(root.child_key("scores").child_map()) == [1, 2, 3, 9]
    assert flags.items() == [(part.column, int(part.rows[1]))] and flags.rows(part.column).tolist() == [int(part.rows[1])]


def test_a_flagged_ancestor_removes_every_descendant(store) -> None:
    flags = FlagSet()
    rows = root_view(store, flags).child_key("rows")
    (part,) = rows.parts
    flags.flag_item(part.column, int(part.rows[0]))  # the `rows` array of document 0
    cells = root_view(store, flags).child_key("rows").elements().elements()
    assert values(cells) == [4, 5, 6]
    inner = root_view(store, flags).child_key("rows").elements()
    (inner_part,) = inner.parts
    assert flags.flag_items(inner_part.column, inner_part.rows.tolist()) == 1 and flags.epoch == 2
    assert len(root_view(store, flags).child_key("rows").elements().elements()) == 0


def test_a_view_is_a_snapshot_and_knows_when_it_is_stale(store) -> None:
    flags = FlagSet()
    before = root_view(store, flags)
    assert before.is_current()
    flags.flag_document(2)
    assert not before.is_current() and len(before) == 5
    after = root_view(store, flags)
    assert after.is_current() and len(after) == 4 and after.epoch == 1
    # A child is derived under the flags of the moment, whatever the parent's age.
    assert values(before.child_key("user").child_key("name")) == ["ada", "bob"]


def test_the_digest_identifies_a_view_by_its_parts(store) -> None:
    flags = FlagSet()
    root = root_view(store, flags)
    names = root.child_key("user").child_key("name")
    assert names.digest() == root_view(store, FlagSet()).child_key("user").child_key("name").digest()
    assert names.digest() != root.digest() != root.child_key("user").digest()
    assert names.digest() != names.subset(np.array([True, True, False])).digest()
    # The same rows in two columns are two views.
    rows = np.array([0, 1], dtype=np.int64)
    one = View(ROOT, (ViewPart(ROOT, rows),), store, flags)
    two = View(ROOT, (ViewPart((MAPVAL_STEP,), rows),), store, flags)
    assert one.digest() != two.digest() and len(one.digest()) == 64


def test_sample_rows_applies_the_sampler_to_the_views_rows(store) -> None:
    cells = root_view(store, FlagSet()).child_key("rows").elements().elements()
    whole, info = sample_rows(cells, 6, rng(0, "test"))
    assert whole is cells and info is None
    sampled, info = sample_rows(cells, 4, rng(0, "test"))
    assert info == SampleInfo(sampled=4, total=6) and len(sampled) == 4
    assert set(values(sampled)) <= {1, 2, 3, 4, 5, 6} and sampled.path == cells.path
    again, _ = sample_rows(cells, 4, rng(0, "test"))
    assert values(again) == values(sampled)
    assert np.all(np.diff(sampled.parts[0].rows) > 0)


def test_views_do_not_depend_on_the_chunking() -> None:
    for chunk_size in (1, 3, 100):
        store = build_store(DOCS, chunk_size)
        root = root_view(store, FlagSet())
        assert values(root.child_key("user").child_key("langs").elements()) == ["en", "fr", "de"]
        assert values(root.child_key("rows").elements().elements(0)) == [1, 3, 4]


def test_a_view_of_few_rows_finds_the_children_a_pass_over_the_column_finds(monkeypatch: pytest.MonkeyPatch) -> None:
    import random

    from jsinfer.core import views

    random_ = random.Random(4)

    def value(depth: int) -> Any:
        if depth == 0 or random_.random() < 0.2:  # noqa: PLR2004
            return random_.randrange(5)
        if random_.random() < 0.4:  # noqa: PLR2004
            return [value(depth - 1) for _ in range(random_.randrange(4))]
        return {key: value(depth - 1) for key in random_.sample("abcde", random_.randrange(4))}

    documents = [{"a": value(3), "b": value(3)} for _ in range(200)]
    flags = FlagSet()
    root = root_view(build_store(documents, 7), flags)
    flags.flag_document(3)
    flags.flag_document(50)
    flags.flag_items(root.child_key("a").parts[0].column, [5, 6, 90])

    def below(view: View, depth: int = 0) -> list[tuple[Any, list[int]]]:
        found = []
        steps = [view.child_map(), view.elements(), view.elements(1), *(view.child_key(key) for key in "abcz")]
        for child in steps:
            found += [(part.column, part.rows.tolist()) for part in child.parts]
            if len(child) and depth < 3:  # noqa: PLR2004
                found += below(child, depth + 1)
        return found

    root = root_view(build_store(documents, 7), flags)
    for _ in range(25):
        mask = np.zeros(len(root), dtype=bool)
        mask[random_.sample(range(len(root)), random_.choice([1, 2, 9]))] = True
        few = root.subset(mask)
        monkeypatch.setattr(views, "_FEW", 10**12)  # never by binary search
        expected = below(few)
        monkeypatch.setattr(views, "_FEW", 0)  # always
        assert below(few) == expected and expected
