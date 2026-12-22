"""Conformance check (a) on every schema the Inferrer emits in a property test (Requirement 39.6, task 52.6).

For the duration of each test under this directory, ``run_pipeline`` is
wrapped (``tests.conformance.observing``): every call gets one more observer
through its ``observers`` parameter, and when the call returns, the
Validator and the Kernel's checker are compared on each emitted schema with
the non-flagged documents it covers and values one step away from them. No
test hands anything over itself, and nothing in ``pipeline/infer.py`` knows
of it.

The wrapper replaces the name ``run_pipeline`` in the pipeline module, which
is what ``infer`` and ``infer_files`` call, and in every loaded module that
imported the function by name. A run made in another process (Properties 46
and 63 start some) is outside it, and is counted on neither side.

The ledger counts per test the schema documents emitted and the observer
calls. ``test_conformance.py`` holds the test that compares them; it is
moved to the end of the session here.
"""

from __future__ import annotations

import sys
from collections.abc import Iterator

import pytest

from jsinfer.io.validator import Validator
from jsinfer.pipeline import infer as pipeline
from tests.conformance import COUNT, LEDGER, RunLedger, observing

LAST = "test_every_emitted_schema_was_handed_to_the_observer"
VALIDATOR = Validator()


@pytest.fixture(scope="session")
def conformance_ledger() -> dict[str, RunLedger]:
    """Per property test: the schema documents its runs emitted and the observer calls made."""
    return LEDGER


@pytest.fixture(autouse=True)
def emitted_schemas_conform(request: pytest.FixtureRequest, conformance_ledger: dict[str, RunLedger]) -> Iterator[RunLedger]:
    entry = RunLedger()
    original = pipeline.run_pipeline
    wrapped = observing(original, entry, VALIDATOR)
    holders = [module for module in list(sys.modules.values()) if getattr(module, "run_pipeline", None) is original]
    for module in holders:
        module.run_pipeline = wrapped  # type: ignore[attr-defined]
    try:
        yield entry
    finally:
        for module in holders:
            module.run_pipeline = original  # type: ignore[attr-defined]
        if entry.emitted or entry.observed:
            conformance_ledger[request.node.nodeid] = entry


def pytest_collection_modifyitems(items: list[pytest.Item]) -> None:
    """The count check runs after every other test, whatever the order of the files."""
    last = [item for item in items if item.name == LAST]
    items[:] = [item for item in items if item.name != LAST] + last


def pytest_terminal_summary(terminalreporter: pytest.TerminalReporter) -> None:
    if COUNT.schemas or COUNT.skipped or COUNT.uncompilable:
        emitted = sum(entry.observed for entry in LEDGER.values())
        terminalreporter.write_line(f"conformance (a): {COUNT.report()}; {emitted} of the schemas were emitted by runs of {len(LEDGER)} property tests")
