"""Document_Support (task 20.6): the closed-form leave-one-document-out checks."""

from __future__ import annotations

from fractions import Fraction
from typing import Any

import pytest

from jsinfer.config import registry
from jsinfer.core.observations import build_store
from jsinfer.core.paths import ELEM_STEP
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.decide.support import MAXIMUM, MINIMUM, bound_support, enum_support, record_support, tuple_support


def view(documents: list[Any]) -> View:
    return root_view(build_store(documents, 2), FlagSet())


# --- Closed_Enum ---------------------------------------------------------------------------------


def test_an_enum_whose_values_each_occur_in_two_documents_is_supported() -> None:
    assert enum_support(view(["a", "b", "a", "b", "b"])) is None
    assert enum_support(view([{"k": "a"}, {"k": "a"}, {"k": 1}, {"k": 1.0}]).child_key("k")) is None  # 1 and 1.0 are one value


def test_an_enum_value_of_one_document_withholds_it() -> None:
    assert enum_support(view(["a", "b", "a", 3, None, None])) == {"documents": 6, "single_document_values": [3, "b"]}


def test_occurrences_within_one_document_are_one_document() -> None:
    elements = view([["x", "x", "x"], ["y"], ["y", "x"]]).elements()
    assert enum_support(elements) is None
    assert enum_support(view([["x", "x", "x"], ["y"], ["y"]]).elements()) == {"documents": 3, "single_document_values": ["x"]}


def test_container_values_count_by_their_canonical_form() -> None:
    assert enum_support(view([{"a": 1, "b": [2]}, {"b": [2], "a": 1.0}, [], []])) is None
    assert enum_support(view([{"a": 1}, {"a": 2}, [1], [1]])) == {"documents": 4, "single_document_values": [{"a": 1}, {"a": 2}]}


def test_with_one_document_every_enum_is_withheld() -> None:
    assert enum_support(view([["x", "x"]]).elements()) == {"documents": 1, "single_document_values": ["x"]}
    assert enum_support(view(["x"])) == {"documents": 1, "single_document_values": ["x"]}


# --- closed Record -------------------------------------------------------------------------------


def test_a_closed_record_whose_keys_are_each_held_by_two_documents_is_supported() -> None:
    documents = [{"a": 1, "b": 2}, {"a": 1}, {"b": 2}, "not an object"]
    assert record_support(view(documents), ["a", "b"]) is None
    assert record_support(view(documents), []) is None


def test_a_key_of_one_document_withholds_the_closed_record() -> None:
    documents = [{"a": 1, "b": 2, "z": 0}, {"a": 1}, {"b": 2}]
    assert record_support(view(documents), ["z", "b", "a"]) == {"documents": 3, "single_document_keys": ["z"]}
    assert record_support(view(documents), ["a", "b", "never"]) == {"documents": 3, "single_document_keys": ["never"]}
    nested = view([[{"k": 1}, {"k": 2}], [{"j": 1}], [{"j": 2}]]).elements()
    assert record_support(nested, ["j", "k"]) == {"documents": 3, "single_document_keys": ["k"]}


def test_with_one_document_every_closed_record_is_withheld() -> None:
    assert record_support(view([{"a": 1}]), ["a"]) == {"documents": 1, "single_document_keys": ["a"]}
    assert record_support(view([[{"a": 1}, {"a": 2}]]).elements(), ["a"]) == {"documents": 1, "single_document_keys": ["a"]}
    assert record_support(view([{}]), []) == {"documents": 1, "single_document_keys": []}


# --- Tuple ---------------------------------------------------------------------------------------


def test_a_tuple_reached_to_its_end_by_two_documents_is_supported() -> None:
    assert tuple_support(view([[1, "a"], [2, "b"], [3]]), 2) is None


def test_a_last_position_of_one_document_withholds_the_tuple() -> None:
    assert tuple_support(view([[1, "a", True], [2, "b"], [3]]), 3) == {"documents": 3, "single_document_positions": [2]}
    arrays = view([{"p": [1, 2]}, {"p": [1]}, {"p": [1, 2]}, {"p": 0}]).child_key("p")
    assert tuple_support(arrays, 2) is None and tuple_support(arrays, 3) == {"documents": 3, "single_document_positions": [2]}
    inner = view([[[1, 2], [3, 4]], [[5]]]).elements()
    assert tuple_support(inner, 2) == {"documents": 2, "single_document_positions": [1]}


def test_a_flagged_element_still_counts_for_how_far_an_array_reaches() -> None:
    flags = FlagSet()
    flags.flag_items((ELEM_STEP,), [1, 3, 5])  # the second element of each array
    arrays = root_view(build_store([[1, "a"], [2, "b"], [3, "c"]], 2), flags)
    assert len(arrays.elements(1)) == 0 and tuple_support(arrays, 2) is None


def test_with_one_document_every_tuple_is_withheld() -> None:
    assert tuple_support(view([[1, 2]]), 2) == {"documents": 1, "single_document_positions": [0, 1]}


# --- bounds --------------------------------------------------------------------------------------


def rounded_down(extreme: Fraction) -> int:
    return int(extreme // 10 * 10)


def rounded_up(extreme: Fraction) -> int:
    return int(-(-extreme // 10) * 10)


def test_an_extreme_attained_by_two_documents_supports_the_bound() -> None:
    assert bound_support([3, 7, 3, 9], [0, 1, 2, 3], MINIMUM, lambda extreme: extreme) is None
    assert bound_support([3, 9, 9.0, 4], [0, 1, 2, 3], MAXIMUM, lambda extreme: extreme) is None


def test_an_extreme_of_one_document_supports_only_a_bound_the_others_still_give() -> None:
    quantities, docs = [12, 17, 25, 3], [0, 1, 2, 3]
    assert bound_support(quantities, docs, MINIMUM, lambda extreme: extreme) == {"documents": 4, "leave_one_out_value": Fraction(12)}
    assert bound_support(quantities, docs, MINIMUM, rounded_down) == {"documents": 4, "leave_one_out_value": 10}
    assert bound_support(quantities, docs, MINIMUM, lambda extreme: 0) is None  # a limit that does not depend on the extreme
    assert bound_support(quantities, docs, MAXIMUM, lambda extreme: extreme) == {"documents": 4, "leave_one_out_value": Fraction(17)}
    assert bound_support(quantities, docs, MAXIMUM, rounded_up) == {"documents": 4, "leave_one_out_value": 20}
    assert bound_support([12, 17, 25, 21], docs, MAXIMUM, rounded_up) is None  # 30 either way


def test_several_occurrences_in_one_document_are_one_document() -> None:
    assert bound_support([3, 3, 8, 9], [0, 0, 1, 2], MINIMUM, lambda extreme: extreme) == {"documents": 3, "leave_one_out_value": Fraction(8)}
    assert bound_support([3, 3, 8, 9], [0, 1, 1, 2], MINIMUM, lambda extreme: extreme) is None


def test_with_one_document_every_bound_is_withheld() -> None:
    assert bound_support([3, 4, 5], [0, 0, 0], MINIMUM, lambda extreme: 0) == {"documents": 1, "leave_one_out_value": None}
    assert bound_support([], [], MAXIMUM, lambda extreme: 0) == {"documents": 0, "leave_one_out_value": None}


def test_a_recomputation_that_gives_no_bound_withholds() -> None:
    assert bound_support([3, 4, 5], [0, 1, 2], MINIMUM, lambda extreme: None) == {"documents": 3, "leave_one_out_value": None}


def test_the_bound_check_refuses_malformed_arguments() -> None:
    with pytest.raises(ValueError, match="minimum or the maximum"):
        bound_support([1], [0], "least", lambda extreme: extreme)
    with pytest.raises(ValueError, match="comes with its document"):
        bound_support([1, 2], [0], MINIMUM, lambda extreme: extreme)


def test_document_support_is_not_a_technique() -> None:
    assert not any("support" in id for id in registry.TECHNIQUES)
