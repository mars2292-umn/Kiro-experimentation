"""Property 64: Disjointness is consulted before ``oneOf`` (Requirements 5.5, 10.7, 36.7).

Collections with planted Variants, Tagged_Unions and Exclusion_Rules, and
the collections of the other whole-run properties, go through the whole run
under random Run_Configurations and stub Decision_Models. The test then
walks the emitted schema, every ``$defs`` entry included, finds every
``oneOf``, and asks the Kernel through the adapter about each pair of its
branches, by their JSON Pointers in the emitted document: every pair is
accepted.

That is the statement the proof of K6 needs (``Disjoint.OneOfIsAnyOf``):
with it each ``oneOf`` of the schema accepts what the ``anyOf`` over the
same branches accepts, each value by exactly one branch. The last clause is
also checked on the documents: one that is no Flagged_Document matches
exactly one branch of a ``oneOf`` at the root.

A ``oneOf`` of an Exclusion_Rule is never left as an ``anyOf`` branch list:
no ``anyOf`` of the emitted schema carries the record of a rule in its
branch form.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, event, given, settings
from hypothesis import strategies as st

from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, run, run_collections, run_settings
from tests.strategies import exclusive_objects, schema_object_pointers, tagged_objects, variant_collections


@pytest.fixture(scope="module")
def bundle(tmp_path_factory: pytest.TempPathFactory) -> str:
    return str(write_bundle(Path(tmp_path_factory.mktemp("p64")) / "bundle", thresholds={name: {"value": value} for name, value in VALID_THRESHOLDS.items()}))


@st.composite
def one_member_each(draw: st.DrawFn) -> list[dict[str, Any]]:
    """Objects that hold exactly one of two or three alternatives, each seen many times: a rule for the branch form."""
    alternatives = draw(st.lists(st.sampled_from([("a",), ("b",), ("c", "d"), ("e",)]), min_size=2, max_size=3, unique=True))
    objects = [{"id": number, **dict.fromkeys(alternative, 1)} for alternative in alternatives for number in range(draw(st.integers(12, 24)))]
    return objects if draw(st.booleans()) else [{"of": value} for value in objects]


def collections() -> st.SearchStrategy[list[Any]]:
    first = lambda held: held[0]  # noqa: E731
    return st.one_of(
        variant_collections(max_objects=12).map(first), tagged_objects(max_per_value=6).map(first), exclusive_objects().map(first), one_member_each(),
        run_collections(),
    )  # fmt: skip


# Feature: json-schema-inference, Property 64: Disjointness is consulted before `oneOf`
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=collections(), values=run_settings(), models=MODELS, plain=st.booleans())
def test_every_emitted_one_of_has_pairwise_disjoint_branches(bundle: str, documents: list[Any], values: dict[str, Any], models: dict[str, Any], plain: bool) -> None:
    # Half of the runs are under the default Techniques, where the rules and unions that give a `oneOf` are selected most often.
    done = run(documents, {**({"workers": 1} if plain else values), "model_bundle": bundle}, {} if plain else models)
    document = done.result.document
    root = adapter.to_root(document)
    found = [(pointer, held["oneOf"]) for pointer, held in schema_object_pointers(document) if "oneOf" in held]
    event(f"`oneOf` in the schema: {min(len(found), 2)}")
    for pointer, branches in found:
        for second in range(len(branches)):
            for first in range(second):
                assert adapter.disjoint(root, f"{pointer}/oneOf/{first}", f"{pointer}/oneOf/{second}"), (pointer, first, second)

    # At the root, a document that is no Flagged_Document matches exactly one branch.
    if isinstance(document, dict) and "oneOf" in document:
        validator = Validator()
        shared = {name: document[name] for name in ("$schema", "$defs") if name in document}
        compiled = [validator.compile({**shared, **branch}) for branch in document["oneOf"]]
        flagged = set(done.emission.flagged)
        for index, value in enumerate(documents):
            if index not in flagged:
                assert sum(validator.is_valid(branch, value) for branch in compiled) == 1, value

    # A rule in its branch form stands under `oneOf` and nowhere else.
    records = json.loads(done.result.explanation_bytes)["records"]
    forms = {pointer.rsplit("/", 2)[-2] for pointer, record in records.items() if record.get("details", {}).get("form") == "oneOf" and "branch" in record["details"]}
    event(f"an Exclusion_Rule in the branch form: {bool(forms)}")
    assert forms <= {"oneOf"}
