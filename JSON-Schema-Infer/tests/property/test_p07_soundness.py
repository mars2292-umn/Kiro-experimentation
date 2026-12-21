"""Property 7: Soundness on non-flagged documents (Requirements 3.1, 3.2, 3.3, 3.7, 3.9, 8.3).

Whole runs on small collections, with random Technique toggles, stub
Decision_Models, samples smaller than the collection and one to three
validation passes. A schema inferred from the documents seldom rejects one,
so in half the runs over-tight Constraints are put into the Structure_Analyzer's
model: the run must then relax them, or remove them past the pass limit. Some
documents are flagged in place of the Outlier_Detector stage in part of the
runs. In the others the stage runs, and in all of them the walk may set
values and structural forms aside (Requirement 17): part of the collections
hold one or two documents that do not belong among many of one shape, the
three robustness Techniques are toggled with the others, and the share of
the values a candidate may set aside is drawn. A Flagged_Document, one that
is flagged or holds a flagged value, is left out of validation; every other
document is accepted, and the validated count is the parsed documents less
the Flagged_Documents.

Each document is validated here with a Validator of the test's own, with
``format`` asserted, against the emitted bytes.

Part of the collections hold one substructure at several Paths, near-duplicates
of it whose subschemas share property names, and recursive trees, and the
Techniques ``structure.shared_defs`` and ``structure.recursion`` are toggled
with the others: a subschema merged from several Paths, or from the levels
of a tree, accepts the objects of every one of them (8.3). The over-tight
Constraints are then put into the definitions as well.

The clauses on Schema_Versions and the combined schema wait for task 60.
"""

from __future__ import annotations

import copy
import json
from pathlib import Path
from typing import Any

import pytest
from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.core.report import InferenceError, ReportBuilder
from jsinfer.core.schema_model import SchemaNode
from jsinfer.io.emit import STAGE, emit_checked, model_digest
from jsinfer.io.validator import Validator
from tests.conftest import write_bundle
from tests.pipeline_runs import MODELS, VALID_THRESHOLDS, run, run_collections, run_settings
from tests.property.test_p09_soundness_bookkeeping import tighten


@pytest.fixture(scope="module")
def bundles(tmp_path_factory: pytest.TempPathFactory) -> dict[bool, str]:
    """A Model_Bundle with every Learned_Threshold, and one without any."""
    root = Path(tmp_path_factory.mktemp("p07"))
    full = {name: {"value": value} for name, value in VALID_THRESHOLDS.items()}
    return {True: str(write_bundle(root / "full", thresholds=full)), False: str(write_bundle(root / "empty"))}


def changed(node: SchemaNode, data: st.DataObject) -> SchemaNode:
    """The node with one Constraint more, one less, or another value of one."""
    node = copy.deepcopy(node)
    keywords = [keyword for keyword in node.kw if keyword not in ("$defs", "$schema") and not keyword.startswith("x-")]
    if node.boolean is not None:
        return SchemaNode(boolean=not node.boolean)
    way = data.draw(st.sampled_from(["add", "drop", "false"] if keywords else ["add", "false"]), label="change after the clean pass")
    if way == "false":
        return SchemaNode(boolean=False)
    if way == "add":
        node.kw["not"] = SchemaNode(kw={"const": "added after the last clean pass"})
    else:
        del node.kw[data.draw(st.sampled_from(sorted(keywords)), label="dropped")]
    return node


# Feature: json-schema-inference, Property 7: Soundness on non-flagged documents
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections(), values=run_settings(), models=MODELS, full=st.booleans(), tight=st.booleans(), data=st.data())
def test_every_document_that_is_not_flagged_is_accepted(
    bundles: dict[bool, str], documents: list[Any], values: dict[str, Any], models: dict[str, Any], full: bool, tight: bool, data: st.DataObject
) -> None:  # fmt: skip
    given = sorted(data.draw(st.sets(st.integers(0, len(documents) - 1), max_size=min(2, len(documents) - 1)), label="flagged"))
    done = run(
        documents, {**values, "model_bundle": bundles[full]}, models, flagged=given, change=(lambda model: tighten(model.root, data)) if tight else None,
    )  # fmt: skip
    result = done.result
    # The Flagged_Documents: those given, or those the Outlier_Detector flagged, and those that hold a value the walk set aside.
    flagged = list(done.emission.flagged)
    items = result.report["outliers"]["items"]
    abandoned = "abandoned" in result.report["outliers"]
    assert flagged == sorted({*([] if abandoned else given), *(entry["document"] for entry in items)}) and len(flagged) < len(documents)
    assert flagged == json.loads(result.certificate)["flagged"]
    assert not abandoned or (not items and flagged == [])
    kept = [index for index in range(len(documents)) if index not in flagged]

    # One document per value, in order, and the emitted schema accepts every one that is not flagged.
    assert list(done.emission.docs) == documents
    validator = Validator()
    compiled = validator.compile(json.loads(result.schema_bytes))
    assert all(validator.is_valid(compiled, documents[index]) for index in kept)

    # Every document that is not flagged was validated, sampled or not, and the pass limit led to removals only past it.
    (counts,) = (entry for entry in result.report["soundness"] if entry["kind"] == "counts")
    assert (counts["validated"], counts["flagged"]) == (len(kept), len(flagged))
    assert counts["passes"] <= values["soundness.max_passes"] or counts["limit_reached"]
    assert tight or counts["relaxations"] + counts["removals"] == 0 or counts["failed_first_pass"] > 0

    # The emitted model is the one the last clean pass saw; a model changed after it is refused.
    assert result.schema is not None and done.token.digest == model_digest(result.schema)
    inline = result.config.output.inline_provenance
    assert emit_checked(result.schema, done.token, ReportBuilder(), inline_provenance=inline) == result.schema_bytes
    later = copy.copy(result.schema)
    later.root = changed(result.schema.root, data)
    with pytest.raises(InferenceError) as caught:
        emit_checked(later, done.token, ReportBuilder())
    assert caught.value.stage == STAGE
