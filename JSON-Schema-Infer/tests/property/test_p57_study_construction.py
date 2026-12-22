"""Property 57: Study construction (Requirements 35.3, 35.4, 35.10).

Registries of Techniques with random prerequisites and default states, and default Run_Configurations with some
Techniques turned off:

- the ablation set has one configuration per enabled Technique, in registry order;
- each disables its Technique and exactly the enabled Techniques that depend on it through enabled Techniques, which
  is the least set that leaves no enabled Technique without a prerequisite;
- the whole set is recorded with the configuration, the configuration is a valid Run_Configuration, and it differs
  from the default in those Techniques only.

The contamination clause, for any rate strictly between 0 and 1, training collection, pool of candidate documents
and measurement Negative_Documents:

- the corrupted documents added are r·n/(1 − r) to the nearest integer and at least 1, so no other count gives a
  fraction of the contaminated collection nearer to the rate, unless the count is the least one;
- they are documents of the pool, each JSON value at most once, and none is equal as a JSON value to a measurement
  Negative_Document; the documents of the collection are all there, in their order;
- the same seed, dataset and rate give the same collection, and a pool with fewer documents than are needed gives none.
"""

from __future__ import annotations

from collections.abc import Mapping
from unittest import mock

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.bench.studies import ablation_configs, ablation_sets, contaminate, contamination_pool, corrupted_count
from jsinfer.bench.synthetic import value_key
from jsinfer.core.determinism import canonical_bytes
from jsinfer.io.ingest import parse_document
from jsinfer.config import registry
from jsinfer.config.registry import TechniqueSpec, build_registry, technique
from jsinfer.config.run_config import TECHNIQUES_PREFIX, RunConfiguration


@st.composite
def registries(draw: st.DrawFn) -> Mapping[str, TechniqueSpec]:
    """Techniques in a random order; one that is on by default requires only Techniques that are, so the defaults are valid."""
    count = draw(st.integers(1, 9))
    order = draw(st.permutations(range(count)))
    implemented = draw(st.lists(st.booleans(), min_size=count, max_size=count))
    specs = {}
    for at in range(count):
        allowed = [other for other in range(at) if implemented[other] or not implemented[at]]
        needed = draw(st.lists(st.sampled_from(allowed), unique=True, max_size=3)) if allowed else []
        specs[at] = technique(f"values.t{at}", "must", implemented=implemented[at], prerequisites=tuple(f"values.t{other}" for other in needed))
    return build_registry(specs[at] for at in order)


def dependents(start: str, states: Mapping[str, bool], techniques: Mapping[str, TechniqueSpec]) -> set[str]:
    """The reference: what is reached from a Technique by going to the enabled Techniques that require one already reached."""
    reached, new = {start}, [start]
    while new:
        at = new.pop()
        for spec in techniques.values():
            if at in spec.prerequisites and states.get(spec.id, False) and spec.id not in reached:
                reached.add(spec.id)
                new.append(spec.id)
    return reached


def check(default: RunConfiguration, techniques: Mapping[str, TechniqueSpec]) -> None:
    found = ablation_configs(default, techniques)
    enabled = [id for id in techniques if default.techniques[id]]
    assert [one.technique for one in found] == enabled
    assert ablation_sets(default.techniques, techniques) == {one.technique: one.disabled for one in found}
    for one in found:
        assert set(one.disabled) == dependents(one.technique, default.techniques, techniques) and len(set(one.disabled)) == len(one.disabled)
        assert list(one.disabled) == [id for id in techniques if id in one.disabled]
        assert one.config.techniques == {id: state and id not in one.disabled for id, state in default.techniques.items()}
        # No enabled Technique is left without a prerequisite, and the configuration is one a run accepts.
        assert all(one.config.techniques[needed] for id, spec in techniques.items() if one.config.techniques[id] for needed in spec.prerequisites)
        assert RunConfiguration.resolve({**one.config.settings(), "corpus.exclude_ids": list(one.config.corpus.exclude_ids)}) == one.config
        others = {name: value for name, value in one.config.settings().items() if not name.startswith(TECHNIQUES_PREFIX)}
        assert others == {name: value for name, value in default.settings().items() if not name.startswith(TECHNIQUES_PREFIX)}


# Feature: json-schema-inference, Property 57: Study construction
@given(registries(), st.data())
def test_one_ablated_configuration_per_enabled_technique_with_its_dependents_disabled(techniques: Mapping[str, TechniqueSpec], data: st.DataObject) -> None:
    with mock.patch.object(registry, "TECHNIQUES", techniques):
        states = {id: spec.default_enabled for id, spec in techniques.items()}
        for id in data.draw(st.lists(st.sampled_from(sorted(techniques)), unique=True, max_size=3)):  # a default with some Techniques off
            states |= dict.fromkeys(dependents(id, states, techniques), False)
        check(RunConfiguration.resolve({TECHNIQUES_PREFIX + id: state for id, state in states.items()}), techniques)


# Feature: json-schema-inference, Property 57: Study construction
@given(st.lists(st.sampled_from(sorted(registry.TECHNIQUES)), unique=True, max_size=4), st.integers(0, 2**31))
def test_the_ablation_set_of_the_registered_techniques(off: list[str], seed: int) -> None:
    states = {id: spec.default_enabled for id, spec in registry.TECHNIQUES.items()}
    for id in off:
        states |= dict.fromkeys(dependents(id, states, registry.TECHNIQUES), False)
    check(RunConfiguration.resolve({"seed": seed, **{TECHNIQUES_PREFIX + id: False for id, state in states.items() if not state}}), registry.TECHNIQUES)


VALUES = st.recursive(
    st.none() | st.booleans() | st.integers(-5, 5) | st.sampled_from([0.5, 1.0, -2.5]) | st.sampled_from(["", "a", "b"]),
    lambda inner: st.lists(inner, max_size=2) | st.dictionaries(st.sampled_from(["a", "b", "c"]), inner, max_size=2), max_leaves=5,
)  # fmt: skip
RATES = st.floats(0.0, 1.0, exclude_min=True, exclude_max=True).filter(lambda rate: rate <= 0.9) | st.sampled_from([0.01, 0.05, 0.1, 0.25, 0.5])


# Feature: json-schema-inference, Property 57: Study construction
@given(RATES, st.integers(1, 2_000))
def test_the_corrupted_documents_are_the_configured_fraction_under_the_rounding_rule(rate: float, n: int) -> None:
    count = corrupted_count(rate, n)
    exact = rate * n / (1 - rate)
    assert count >= 1 and (count == 1 or abs(count - exact) <= 0.5 + 1e-9)
    # No other count is nearer to the rate, as a fraction of the result, than the one below and the one above the exact number allow.
    if exact >= 1:
        assert abs(count / (n + count) - rate) <= max(abs(other / (n + other) - rate) for other in (count - 1, count + 1)) + 1e-12


# Feature: json-schema-inference, Property 57: Study construction
@given(RATES.filter(lambda rate: rate <= 0.6), st.lists(VALUES, min_size=1, max_size=12), st.lists(VALUES, max_size=40), st.lists(VALUES, max_size=6), st.integers(0, 2**31), st.sampled_from(["d", "schemastore:order"]))
def test_a_contaminated_collection_holds_the_fraction_and_no_measurement_negative(rate: float, training: list[object], candidates: list[object], measurement: list[object], seed: int, dataset: str) -> None:
    collection = [canonical_bytes(document) for document in training]
    pool = contamination_pool(candidates, measurement)
    keys = [value_key(document) for document in pool]
    assert len(set(keys)) == len(keys) and set(keys) == set(map(value_key, candidates)) - set(map(value_key, measurement))
    count = corrupted_count(rate, len(collection))
    made = contaminate(collection, pool, rate, dataset, seed)
    if len(pool) < count:
        assert made is None
        return
    assert made is not None and made.added == count == len(made.corrupted) and len(made.documents) == len(collection) + count
    assert made.realized == count / (len(collection) + count) and made.rate == rate
    assert list(made.positions) == sorted(set(made.positions)) and all(0 <= at < len(made.documents) for at in made.positions)
    # The collection is all there, in its order; what was added is of the pool, no value twice, and no measurement Negative_Document.
    assert [document for at, document in enumerate(made.documents) if at not in made.positions] == collection
    added = [value_key(parse_document(made.documents[at])[0]) for at in made.positions]
    assert added == [value_key(document) for document in made.corrupted] and len(set(added)) == count and set(added) <= set(keys)
    assert set(added).isdisjoint(map(value_key, measurement))
    assert contaminate(collection, pool, rate, dataset, seed) == made
