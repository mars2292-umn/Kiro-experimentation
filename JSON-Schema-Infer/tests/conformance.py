"""The conformance checks between the pipeline, the Validator and the Kernel (Requirement 39.6).

Three checks, each a helper the property tests call. A difference in any of
them fails the test with the schema, the document or collection, and both
results. It is a defect, and is never resolved in favor of either side.

(a) ``assert_verdicts_agree``: the Validator, ``format`` asserted, against the
    Kernel's ``Check`` with the adapter's oracles.
(b) ``assert_naive_merge_agrees``: the pipeline's Naive_Merge of a collection
    against the Kernel's fold of ``Join`` over ``NaiveOf``.
(c) ``assert_canonical_forms_agree``: ``Canon`` of the Schema_Emitter's
    output, loaded back, against ``Canon`` of the Schema_Model.

Check (a) is also made on every schema the Inferrer emits in a property
test, without the test asking: ``observing`` wraps ``run_pipeline`` so that
each call gets one more observer, and ``tests/property/conftest.py`` puts
the wrapper in place for each test. ``LEDGER`` counts, per test, the schema
documents the runs emitted and the observer calls made; the two must be
equal.

``assert_verdicts_agree`` runs one schema against values twice: through the
Kernel's proven ``Check``, with the Validator as its Format_Oracle and
pattern oracle, and through the Validator itself with ``format`` asserted. The
two must give the same verdict for every value. A difference is a defect in
the Kernel, the Validator or the adapter, and is never resolved in favor of
either: the test that found it fails and prints both verdicts.

On a ``Reject`` the keyword the Kernel names must be one the Validator
reports. The two name the same keyword in the same place, with two exceptions
that are written into the comparison: for a failing ``propertyNames`` the
Kernel names the ``propertyNames`` keyword and the Validator the keyword
inside its subschema that the name fails, and for a failing
``dependentRequired`` the Kernel names the keyword and the Validator a place
under it. In both a Validator location under the Kernel's counts.

A schema jsonschema-rs cannot compile has no verdict (Requirement 29.10), so
there is nothing to compare: it is counted and skipped like a schema the
adapter refuses, unless the Inferrer emitted it.

A schema the adapter refuses is counted and skipped when it was generated or
comes from a corpus. A schema the Inferrer emitted is never skipped
(``emitted=True``): a refusal fails the test, as the pipeline treats it as an
internal error.

Every property test that makes the Inferrer emit a schema calls this helper
on that schema and the documents it was inferred from.
"""

from __future__ import annotations

import functools
import json
import sys
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, field
from functools import reduce
from typing import Any

from jsinfer.io.validator import CompileError, Validator
from jsinfer.kernel import adapter
from jsinfer.kernel.certify import CHECK_FRAMES


@dataclass
class ConformanceCount:
    """What a run of conformance checks covered."""

    schemas: int = 0
    skipped: int = 0  # schemas the adapter refused
    uncompilable: int = 0  # schemas jsonschema-rs could not compile: no verdict to compare
    values: int = 0
    accepted: int = 0
    rejected: int = 0
    skipped_constructs: dict[str, int] = field(default_factory=dict)

    def report(self) -> str:
        constructs = ", ".join(f"{name} x{count}" for name, count in sorted(self.skipped_constructs.items()))
        return (
            f"{self.schemas} schemas checked on {self.values} values ({self.accepted} accepted, {self.rejected} rejected); "
            f"{self.skipped} schemas outside what the Kernel holds were skipped" + (f" ({constructs})" if constructs else "")
            + f"; {self.uncompilable} schemas the Validator could not compile were skipped"
        )


COUNT = ConformanceCount()
"""The checks made in this process so far."""


def _shown(value: Any) -> str:
    return json.dumps(value, ensure_ascii=True, sort_keys=True, default=repr)


def _names_a_reported_keyword(keyword: str, reported: list[str]) -> bool:
    if keyword in reported:
        return True
    return keyword.rsplit("/", 1)[-1] in ("propertyNames", "dependentRequired") and any(location.startswith(keyword + "/") for location in reported)


def assert_verdicts_agree(schema: Any, values: Iterable[Any], validator: Validator, *, emitted: bool = False, count: ConformanceCount = COUNT) -> bool:
    """Check that the Kernel's ``Check`` and the Validator agree on every value. Returns False when the schema was
    skipped because the adapter refuses it or the Validator cannot compile it; raises ``AssertionError`` on a difference."""
    try:
        root = adapter.to_root(schema)
    except adapter.KernelUnsupported as refusal:
        if emitted:
            raise AssertionError(f"an emitted schema is outside what the Kernel holds: {refusal}\nschema: {_shown(schema)}") from None
        count.skipped += 1
        count.skipped_constructs[refusal.construct] = count.skipped_constructs.get(refusal.construct, 0) + 1
        return False
    try:
        compiled = validator.compile(schema)
    except CompileError as failure:
        if emitted:
            raise AssertionError(f"an emitted schema cannot be compiled: {failure}\nschema: {_shown(schema)}") from None
        count.uncompilable += 1
        return False
    oracle = adapter.oracles(validator)
    count.schemas += 1
    for value in values:
        verdict = adapter.check(root, adapter.to_json(value), oracle)
        accepted = validator.is_valid(compiled, value)
        count.values += 1
        count.accepted += accepted
        count.rejected += not accepted
        if (verdict is None) != accepted:
            raise AssertionError(
                "the Kernel and the Validator disagree\n"
                f"schema:    {_shown(schema)}\nvalue:     {_shown(value)}\n"
                f"Kernel:    {'accept' if verdict is None else f'reject at keyword {verdict[0]!r}, value {verdict[1]!r}'}\n"
                f"Validator: {'accept' if accepted else 'reject'}"
            )
        if verdict is not None:
            reported = [error.keyword_location for error in validator.errors(compiled, value)]
            if not _names_a_reported_keyword(verdict[0], reported):
                raise AssertionError(
                    "the Kernel rejects at a keyword the Validator does not report\n"
                    f"schema:    {_shown(schema)}\nvalue:     {_shown(value)}\n"
                    f"Kernel:    {verdict[0]!r}\nValidator: {reported}"
                )
    return True


# ---------------------------------------------------------------------------
# (a) on every schema a run emits
# ---------------------------------------------------------------------------

MUTATED_DOCUMENTS = 20
"""Of the documents a schema covers, how many are also tried one step away. All of them are tried as they are."""


def one_step_mutations(value: Any) -> list[Any]:
    """The value changed in one place, in a few fixed ways: a member removed or added or changed, an element
    appended or changed, a scalar replaced by one of another type."""
    if isinstance(value, dict):
        added = {**value, "unexpected": None}
        if not value:
            return [added]
        key = sorted(value)[0]
        return [{k: v for k, v in value.items() if k != key}, added, {**value, key: one_step_mutations(value[key])[0]}]
    if isinstance(value, list):
        return [[*value, None], *([[one_step_mutations(value[0])[0], *value[1:]], value[:-1]] if value else [])]
    if value is None or isinstance(value, str):
        return [0]
    return ["zz"]


@dataclass
class RunLedger:
    """What the runs of one property test emitted, and what the observer was handed."""

    emitted: int = 0  # schema documents, counted from the results of the runs
    observed: int = 0  # observer calls
    documents: int = 0  # non-flagged covered documents checked as they are
    mutations: int = 0  # values one step away from one of them that were checked


LEDGER: dict[str, RunLedger] = {}
"""By the node id of each property test of this session that made a run."""


def observing(run_pipeline: Callable[..., Any], entry: RunLedger, validator: Validator) -> Callable[..., Any]:
    """``run_pipeline`` with one more observer on every call, and check (a) made on what the observer was handed.

    For each emitted schema document the check takes the documents it covers
    that are not flagged, and values one step away from the first
    ``MUTATED_DOCUMENTS`` of them. The run's result is returned unchanged;
    a difference raises ``AssertionError`` out of the call.
    """

    @functools.wraps(run_pipeline)
    def wrapped(source: Any, config: Any = None, *, observers: Sequence[Any] = (), **given: Any) -> Any:
        seen: list[Any] = []
        result = run_pipeline(source, config, observers=(*observers, seen.append), **given)
        entry.emitted += (len(result.versions) or 1) + (result.combined is not None)
        frames = sys.getrecursionlimit()
        sys.setrecursionlimit(max(frames, CHECK_FRAMES))
        try:
            for emission in seen:
                entry.observed += 1
                flagged = set(emission.flagged)
                documents = [emission.docs[index] for index in emission.indices if index not in flagged]
                mutations = [changed for document in documents[:MUTATED_DOCUMENTS] for changed in one_step_mutations(document)]
                assert_verdicts_agree(emission.document, [*documents, *mutations], validator, emitted=True)
                entry.documents += len(documents)
                entry.mutations += len(mutations)
        finally:
            sys.setrecursionlimit(frames)
        return result

    return wrapped


def uncounted(ledger: dict[str, RunLedger]) -> list[str]:
    """One line per property test whose runs emitted another number of schema documents than the observer was handed."""
    return [
        f"{test}: {entry.emitted} schema documents emitted, {entry.observed} observer calls"
        for test, entry in sorted(ledger.items()) if entry.emitted != entry.observed
    ]  # fmt: skip


# ---------------------------------------------------------------------------
# (b) Naive_Merge
# ---------------------------------------------------------------------------


def kernel_naive_merge(collection: Sequence[Any]) -> Any:
    """The Kernel's fold of ``Join`` over ``NaiveOf`` of the documents, as a ``Root``."""
    return reduce(adapter.join, [adapter.naive_of(adapter.to_json(document)) for document in collection])


def assert_naive_merge_agrees(collection: Sequence[Any], orders: Iterable[Sequence[Any]] = (), chunk_sizes: Iterable[int] = (1,)) -> Any:
    """Check that the pipeline's Naive_Merge of the collection is the Kernel's, in each order and for each chunk size
    given (the collection's own order is always tried). Returns the Kernel's ``Root``."""
    from jsinfer.pipeline.naive_merge import naive_merge

    kernel = kernel_naive_merge(collection)
    sizes = sorted({max(1, int(size)) for size in chunk_sizes})
    for order in (collection, *orders):
        for size in sizes:
            ours = adapter.strip(adapter.to_root(naive_merge(list(order), size)))  # `strip` takes off the `$schema` the model names
            if ours != kernel:
                raise AssertionError(
                    "the pipeline's Naive_Merge is not the Kernel's fold of Join over NaiveOf\n"
                    f"collection: {_shown(list(order))}\nchunk size: {size}\n"
                    f"pipeline:   {_shown(adapter.from_root(ours))}\nKernel:     {_shown(adapter.from_root(kernel))}"
                )
    return kernel


# ---------------------------------------------------------------------------
# (c) canonical form
# ---------------------------------------------------------------------------


def canonical_root(model: Any) -> Any:
    """The Kernel ``Root`` of the canonical form of a Schema_Model or schema document: ``Canon``, through the adapter."""
    return adapter.to_root(adapter.canon(model))


def assert_canonical_forms_agree(model: Any, emitter: Any, loader: Any) -> Any:
    """Check that the Schema_Emitter's output for the model, loaded back, has the canonical form ``Canon`` computes
    for the model. Returns that form, as a schema document."""
    written = emitter.emit(model)
    ours, kernel = adapter.canon(loader.load(written)), adapter.canon(model)
    if adapter.to_root(ours) != adapter.to_root(kernel):
        raise AssertionError(
            "the emitted schema, loaded back, has another canonical form than the Schema_Model\n"
            f"emitted:        {written.decode('utf-8')}\nits Canon:      {_shown(ours)}\nCanon of model: {_shown(kernel)}"
        )
    return kernel
