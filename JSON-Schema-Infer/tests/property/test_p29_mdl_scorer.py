"""Property 29: the MDL_Scorer is well-formed and invariant (Requirements 19.1, 19.2, 19.6).

A generated schema node is scored on the root view of a generated
Document_Collection. The model bits, the data bits and their sum are finite
and not negative; the exception bits are part of the data bits; and each
rejected Observation costs at least its ``UNI(7)`` type tag, so a candidate
that rejects anything pays a positive, finite price for it.

The score is then computed again on the same documents in another order and
flattened with another chunk size, and must be equal bit for bit. The scores
with and without local scoring are both compared.

One more check ties the scorer's notion of rejection to the Validator's.
For a schema with no ``oneOf``, ``patternProperties`` or ``$ref`` (the
scorer scores ``oneOf`` like ``anyOf``, applies the first matching
``patternProperties`` entry, and does not check a ``$ref`` to ``#`` beside
other keywords), the scorer rejects no Observation exactly when the
Validator accepts every document.
"""

from __future__ import annotations

import json
import math
from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.core.observations import build_store
from jsinfer.core.schema_model import node_from_document
from jsinfer.core.views import FlagSet, View, root_view
from jsinfer.io.validator import CompileError, Validator
from jsinfer.mdl.codes import UNI
from jsinfer.mdl.scorer import MDLScorer
from tests.strategies import scorer_cases

VALIDATOR = Validator()
SCORER = MDLScorer(VALIDATOR)


def _view(documents: list[Any], chunk: int) -> View:
    return root_view(build_store(documents, chunk), FlagSet())


# Feature: json-schema-inference, Property 29: MDL_Scorer is well-formed and invariant
@given(case=scorer_cases(), other=st.data())
def test_the_mdl_scorer_is_well_formed_and_invariant(case: tuple[list[Any], Any], other: st.DataObject) -> None:
    documents, schema = case
    node = node_from_document(schema)
    view = _view(documents, 2000)
    score = SCORER.score(node, view)
    data_bits, exception_bits, rejected = SCORER.data_bits(node, view)

    # Finite and not negative, with the sum as stated.
    for bits in (score.model_bits, score.data_bits, score.exception_bits, score.total, data_bits, exception_bits, SCORER.model_bits(node)):
        assert math.isfinite(bits) and bits >= 0.0, (schema, documents, score)
    assert score.total == math.fsum((score.model_bits, score.data_bits))
    assert score.n_scored == len(documents) and score.n_rejected >= 0

    # Every rejected Observation is paid for, inside the data bits.
    for exceptions, total, count in ((score.exception_bits, score.data_bits, score.n_rejected), (exception_bits, data_bits, rejected)):
        assert exceptions <= total
        assert exceptions >= count * UNI(7)
        assert count == 0 or exceptions > 0.0

    # The same multiset of documents, in another order and another chunking: the same bits.
    shuffled = other.draw(st.permutations(documents))
    again = _view(shuffled, other.draw(st.integers(1, 5)))
    assert SCORER.score(node, again) == score, (schema, documents, shuffled)
    assert SCORER.data_bits(node, again) == (data_bits, exception_bits, rejected), (schema, documents, shuffled)

    # No rejected Observation exactly when the Validator accepts every document.
    text = json.dumps(schema)
    if not any(word in text for word in ('"oneOf"', '"patternProperties"', '"$ref"')):
        try:
            compiled = VALIDATOR.compile(schema, "2020-12")
        except CompileError:
            return
        valid = all(VALIDATOR.is_valid(compiled, document) for document in documents)
        assert (rejected == 0) == valid, (schema, documents, rejected)
