"""The conformance checks themselves, and the count over the session (Requirement 39.6, task 52.6).

The three helpers of ``tests.conformance`` are tried here on a case that
agrees and on one made to differ, which must fail with the schema, the
document or collection, and both results. One run is made to show that the
wrapper of ``tests/property/conftest.py`` hands every emitted schema to the
observer.

The last test of the session, whatever is selected, compares for every
property test that made a run the number of schema documents emitted with
the number of observer calls.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest

from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.load import SchemaLoader
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from jsinfer.pipeline import infer as pipeline
from jsinfer.pipeline import naive_merge as naive
from tests import conformance
from tests.conformance import (
    RunLedger,
    assert_canonical_forms_agree,
    assert_naive_merge_agrees,
    assert_verdicts_agree,
    canonical_root,
    observing,
    one_step_mutations,
    uncounted,
)
from tests.pipeline_runs import run

DOCUMENTS: list[Any] = [{"id": i, "name": f"n{i}", "tags": ["a", "b"][: i % 3]} for i in range(30)]
VALIDATOR, EMITTER = Validator(), SchemaEmitter()
LOADER = SchemaLoader(VALIDATOR)


class Lenient(Validator):
    """A Validator that accepts every value."""

    def is_valid(self, compiled: Any, instance: Any) -> bool:
        return True


def test_the_values_one_step_away() -> None:
    assert one_step_mutations({"b": 1, "a": [2]}) == [{"b": 1}, {"b": 1, "a": [2], "unexpected": None}, {"b": 1, "a": [2, None]}]
    assert one_step_mutations({}) == [{"unexpected": None}] and one_step_mutations([]) == [[None]]
    assert one_step_mutations([1, "x"]) == [[1, "x", None], ["zz", "x"], [1]]
    assert [one_step_mutations(value) for value in (None, "s", 3, 2.5, True)] == [[0], [0], ["zz"], ["zz"], ["zz"]]
    assert all(changed != value for value in (DOCUMENTS[0], [1], "s", None, 0) for changed in one_step_mutations(value))


def test_a_difference_of_verdicts_names_the_schema_the_value_and_both_verdicts() -> None:
    schema = {"type": "object", "required": ["id"]}
    assert assert_verdicts_agree(schema, [{"id": 1}, {}, 3], VALIDATOR, count=conformance.ConformanceCount()) is True
    with pytest.raises(AssertionError) as caught:
        assert_verdicts_agree(schema, [{"id": 1}, {}], Lenient(), count=conformance.ConformanceCount())
    text = str(caught.value)
    assert 'schema:    {"required": ["id"], "type": "object"}' in text and "value:     {}" in text
    assert "Kernel:    reject at keyword '/required'" in text and "Validator: accept" in text


def test_a_run_in_a_property_test_is_observed_and_checked(emitted_schemas_conform: RunLedger, empty_bundle: Path) -> None:
    assert pipeline.run_pipeline is not pipeline.run_pipeline.__wrapped__  # the wrapper is in place for this test
    made = run(DOCUMENTS, {"model_bundle": str(empty_bundle), "workers": 1})
    entry = emitted_schemas_conform
    assert (entry.emitted, entry.observed, entry.documents) == (1, 1, 30) and entry.mutations == 60  # 20 documents, three ways each
    # The test's own observer was called as before, and the run's result is what it was.
    assert made.emission.document == made.result.document
    import jsinfer

    jsinfer.infer(DOCUMENTS)
    assert (entry.emitted, entry.observed) == (2, 2)


def test_a_difference_on_an_emitted_schema_fails_the_run_that_emitted_it(empty_bundle: Path) -> None:
    entry = RunLedger()
    checked = observing(pipeline.run_pipeline.__wrapped__, entry, Lenient())
    with pytest.raises(AssertionError, match="the Kernel and the Validator disagree"):
        checked(pipeline.ValueSource(DOCUMENTS), None)
    assert (entry.emitted, entry.observed, entry.documents) == (1, 1, 0)


def test_a_difference_of_the_counts_names_the_test() -> None:
    ledger = {"b::two": RunLedger(emitted=2, observed=2), "a::one": RunLedger(emitted=3, observed=2), "c::three": RunLedger(observed=1)}
    assert uncounted(ledger) == ["a::one: 3 schema documents emitted, 2 observer calls", "c::three: 0 schema documents emitted, 1 observer calls"]


def test_naive_merge_agreement_and_a_difference(monkeypatch: pytest.MonkeyPatch) -> None:
    collection = [{"a": 1}, {"a": "x", "b": [1.5]}, [None], 3]
    kernel = assert_naive_merge_agrees(collection, [collection[::-1]], chunk_sizes=(1, 2, 4))
    assert adapter.check(kernel, adapter.to_json({"a": 1}), adapter.oracles(VALIDATOR)) is None
    merge = naive.naive_merge
    monkeypatch.setattr(naive, "naive_merge", lambda documents, chunk_size: merge(documents[:-1], chunk_size))
    with pytest.raises(AssertionError) as caught:
        assert_naive_merge_agrees(collection)
    text = str(caught.value)
    assert 'collection: [{"a": 1}, {"a": "x", "b": [1.5]}, [null], 3]' in text and "chunk size: 1" in text and "pipeline:   {" in text and "Kernel:     {" in text


def test_canonical_form_agreement_and_a_difference() -> None:
    document = {"type": ["string", "null"], "enum": ["b", None, "a", "b"], "$defs": {"d": {"required": ["z", "a"]}}, "anyOf": [{"$ref": "#/$defs/d"}]}
    model = SchemaModel(node_from_document(document))
    form = assert_canonical_forms_agree(model, EMITTER, LOADER)
    assert form["$defs"]["d"]["required"] == ["a", "z"] and "$schema" not in form
    assert canonical_root(model) == canonical_root({**document, "$schema": "https://json-schema.org/draft/2020-12/schema", "x-provenance": {"k": 1}})
    assert canonical_root(model) != canonical_root({**document, "minLength": 1})

    class Dropping(SchemaEmitter):
        def emit(self, model: Any, **given: Any) -> bytes:
            return super().emit(SchemaModel(node_from_document({**document, "enum": ["a", "b"]})), **given)

    with pytest.raises(AssertionError) as caught:
        assert_canonical_forms_agree(model, Dropping(), LOADER)
    assert "emitted:" in str(caught.value) and "its Canon:" in str(caught.value) and "Canon of model:" in str(caught.value)


def test_every_emitted_schema_was_handed_to_the_observer(conformance_ledger: dict[str, RunLedger]) -> None:
    """Runs last (see ``conftest.py``): every property test of the session that made a run is in the ledger."""
    assert uncounted(conformance_ledger) == []
