"""Property 49: All Techniques off equals Naive_Merge (Requirements 28.5 and 34.4).

The schema of a run with every Technique off is compared with
``naive_merge`` of the same documents, as Schema_Models. Checks that share no
code with either follow: the Kernel's Widening check in both directions, the
Subschema_Checker, and, in about one example in eight, jsonsubschema.
"""

from __future__ import annotations

from typing import Any

from hypothesis import HealthCheck, given, settings
from hypothesis import strategies as st

from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration
from jsinfer.core.schema_model import node_to_document
from jsinfer.pipeline.naive_merge import naive_merge
from tests.pipeline_runs import run, run_collections, run_settings
from tests.strategies import cross_check_equal, document_collections

KEYWORDS = {"$schema", "type", "properties", "required", "items"}


# Feature: json-schema-inference, Property 49: All Techniques off equals Naive_Merge
@settings(suppress_health_check=[HealthCheck.too_slow, HealthCheck.data_too_large])
@given(documents=run_collections() | document_collections(max_size=12, max_leaves=15), values=run_settings(), compared=st.integers(0, 7))
def test_without_any_technique_the_schema_is_the_naive_merge(documents: list[Any], values: dict[str, Any], compared: int) -> None:
    others = {name: value for name, value in values.items() if not name.startswith(TECHNIQUES_PREFIX)}
    config = RunConfiguration.all_off({**others, "output.inline_provenance": False})
    result = run(documents, config.settings()).result
    merged = naive_merge(documents)
    assert not any(result.config.techniques.values()) and result.config == config
    assert result.schema == merged

    (counts,) = result.report["soundness"]  # the one entry: nothing was relaxed or removed
    assert (counts["relaxations"], counts["removals"], counts["flagged"], counts["failed_first_pass"]) == (0, 0, 0, 0)
    assert result.report["outliers"]["items"] == []
    assert result.schema is not None and all(not record.changes for record in result.schema.provenance.values())
    assert all(set(node.kw) <= KEYWORDS and node.boolean is None for _, node in result.schema.nodes())
    for _, node in merged.nodes():
        held = node.kw["type"]
        assert not {"integer", "number"} <= set(held if isinstance(held, list) else [held])
    cross_check_equal(result.document, node_to_document(merged.root), library=compared == 0)
