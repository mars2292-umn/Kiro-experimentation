"""The `type` Baseline_Rule on scalar views (task 21.1)."""

from __future__ import annotations

from jsinfer.config import registry
from jsinfer.core.observations import build_store
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.io.ingest import parse_document
from jsinfer.values.types import scalars_of, type_constraint


def view(text: str) -> View:
    """The root view of the documents written as JSON, so that `1.0` and `1e3` are parsed as the Ingestor parses them."""
    return root_view(build_store([parse_document(part.encode())[0] for part in text.split()], 3), FlagSet())


def types(text: str) -> list[str]:
    found = type_constraint(scalars_of(view(text)))
    assert found is not None
    return found[0]


def test_integers_written_with_a_point_or_an_exponent_are_integers() -> None:
    assert types("1.0 2 1e3 -0.0 12.50e1") == ["integer"]


def test_one_non_integral_number_makes_the_type_number_and_never_both() -> None:
    assert types("1 2.5 3.0") == ["number"]
    assert types("0.1") == ["number"]


def test_null_with_strings_and_every_scalar_type() -> None:
    assert types('null "a" "b"') == ["null", "string"]
    assert types('true null 3 "x" false') == ["null", "boolean", "integer", "string"]
    assert types('true null 3 "x" 2.5') == ["null", "boolean", "number", "string"]


def test_a_view_of_one_value() -> None:
    names, record = type_constraint(scalars_of(view('"only"')))  # type: ignore[misc]
    assert names == ["string"]
    assert record == ProvenanceRecord("baseline:type", Support(1, 1), 2 / 3)
    assert record.fallback is None and record.resolution is None and record.cutoff is None


def test_arrays_and_objects_are_not_listed_and_do_not_count() -> None:
    mixed = view('[1] {"a":1} 3 4 "x"')
    names, record = type_constraint(scalars_of(mixed))  # type: ignore[misc]
    assert names == ["integer", "string"] and record.support == Support(3, 3) and record.confidence == 4 / 5
    assert len(scalars_of(mixed)) == 3
    assert type_constraint(scalars_of(view('[1] {"a":1}'))) is None


def test_the_rule_has_no_registry_entry() -> None:
    assert not any("type" == id.split(".")[-1] for id in registry.TECHNIQUES)
