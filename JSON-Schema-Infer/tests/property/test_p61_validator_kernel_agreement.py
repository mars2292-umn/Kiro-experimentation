"""Property 61: the Validator and the Kernel's checker agree (Requirements 29.3, 36.3, 38.4, 39.6).

A Guarded schema of the Kernel_Fragment is generated with values of three
kinds: built to fit the schema, arbitrary, and one step away from a value
built to fit. For each value the Validator, with ``format`` asserted, and the
Kernel's ``Check``, with the Validator as its oracles, must return the same
verdict, and a ``Reject`` must name a keyword the Validator reports.

Every generated ``pattern`` is decided by the pattern oracle, which is the
Validator, until the Kernel holds the reference matcher.

The corpus leg runs the same helper over every schema of
``corpus_schemas()`` (the fixtures, and under ``JSINFER_BENCH`` the fully
supported schemas of the pinned corpus: a fixed sample, or all of them under
the profile ``nightly``) with its positive and negative test documents and
values one step away from them. The schema is read by the Schema_Loader and
compared in the draft the Schema_Emitter writes. A schema the adapter does not convert is
skipped and counted; the count is printed at the end of the session.

The leg over schemas the Inferrer emits is made in every property test by
the wrapper of ``conftest.py``. The last test here makes runs of its own and
asserts what that wrapper did with them: one observer call per emitted
schema, every non-flagged document checked, values one step away from them
tried, and the count check of the session passing so far. ``certify`` with
the cross-check on must find no verdict difference on the same runs.
"""

from __future__ import annotations

import itertools
import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, reject, settings
from hypothesis import strategies as st

from jsinfer import certify
from jsinfer.core.schema_model import SchemaModel
from jsinfer.io.emit import SchemaEmitter
from jsinfer.io.ingest import documents_to_jsonl
from jsinfer.io.load import SchemaLoader, SchemaLoadError
from jsinfer.io.validator import CompileError, Validator
from tests.conformance import MUTATED_DOCUMENTS, RunLedger, assert_verdicts_agree, one_step_mutations, uncounted
from tests.conftest import write_bundle
from tests.pipeline_runs import KEEP_ALL, VALID_THRESHOLDS, run, run_collections, run_settings
from tests.strategies import json_values, kernel_models_with_values

VALIDATOR = Validator()
LOADER, EMITTER = SchemaLoader(VALIDATOR), SchemaEmitter()
NUMBERS = itertools.count()


# Feature: json-schema-inference, Property 61: The Validator and the Kernel's checker agree
@given(case=kernel_models_with_values(), more=st.lists(json_values(max_leaves=4, max_depth=3), max_size=3))
def test_the_validator_and_the_kernels_checker_agree(case: tuple[SchemaModel, Any, Any, str], more: list[Any]) -> None:
    _, document, value, _ = case
    try:
        VALIDATOR.compile(document)
    except CompileError:
        reject()  # a `pattern` jsonschema-rs cannot compile has no verdict (29.10); there is nothing to compare
    checked = assert_verdicts_agree(document, [value, *more, None, 0, "", [], {}], VALIDATOR)
    assert checked, "a generated Guarded Kernel_Fragment schema was refused by the adapter"


# Feature: json-schema-inference, Property 61: The Validator and the Kernel's checker agree
def test_the_validator_and_the_kernels_checker_agree_on_corpus_schemas(corpus_schema: tuple[str, Any, list[Any], list[Any]]) -> None:
    name, schema, positives, negatives = corpus_schema
    try:
        model = LOADER.load(schema)
    except SchemaLoadError as failure:
        pytest.skip(f"{name}: the Schema_Loader does not take the schema: {failure}")
    if not model.fully_supported:
        pytest.skip(f"{name}: the schema is not fully supported")
    document = EMITTER.layout(model)[0]  # the schema in the emitted draft, which both sides read
    values = [*positives, *negatives, *(changed for value in positives for changed in one_step_mutations(value))]
    if not assert_verdicts_agree(document, values, VALIDATOR):
        pytest.skip(f"{name}: the adapter does not convert the schema, or the Validator cannot compile it")


@pytest.fixture(scope="module")
def folder(tmp_path_factory: pytest.TempPathFactory) -> Path:
    held = Path(tmp_path_factory.mktemp("p61"))
    write_bundle(held / "bundle", thresholds={name: {"value": value} for name, value in VALID_THRESHOLDS.items()})
    return held


# Feature: json-schema-inference, Property 61: The Validator and the Kernel's checker agree
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large, HealthCheck.function_scoped_fixture])
@given(documents=run_collections(), values=run_settings())
def test_every_schema_a_run_emits_is_checked_and_certify_finds_no_difference(
    folder: Path, emitted_schemas_conform: RunLedger, conformance_ledger: dict[str, RunLedger], documents: list[Any], values: dict[str, Any]
) -> None:  # fmt: skip
    entry = emitted_schemas_conform
    before = (entry.emitted, entry.observed, entry.documents, entry.mutations)
    result = run(documents, {**values, **KEEP_ALL, "model_bundle": str(folder / "bundle"), "workers": 1}).result
    flagged = json.loads(result.certificate)["flagged"]
    kept = [document for index, document in enumerate(documents) if index not in flagged]
    # The wrapper handed the one emitted schema to the observer, with every document it covers that is not flagged ...
    assert (entry.emitted - before[0], entry.observed - before[1], entry.documents - before[2]) == (1, 1, len(kept))
    # ... and with values one step away from the documents the schema accepts.
    assert entry.mutations - before[3] == sum(len(one_step_mutations(document)) for document in kept[:MUTATED_DOCUMENTS]) > 0
    assert uncounted({"this test": entry}) == [] and uncounted(conformance_ledger) == []

    # `certify` with the cross-check on finds no difference on the same run.
    out = folder / str(next(NUMBERS))
    out.mkdir()
    (out / "in.jsonl").write_bytes(documents_to_jsonl(documents))
    for name, content in result.files().items():
        (out / name).write_bytes(content)
    checked = certify(out / "certificate.json", [out / "in.jsonl"], out, workers=1, cross_check=True)
    assert (checked.documents, checked.rejected, checked.verdict_differences) == (len(kept), 0, 0)
