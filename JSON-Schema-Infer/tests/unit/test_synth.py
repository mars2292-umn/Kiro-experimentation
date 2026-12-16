"""The generator configuration and the parameters of a Document_Collection (task 31.7)."""

from __future__ import annotations

import json
import pickle
from typing import Any

import pytest

from jsinfer.config.run_config import ConfigError
from jsinfer.core.determinism import canonical_bytes
from jsinfer.core.schema_model import SchemaModel, node_from_document
from jsinfer.learn.synth import Distribution, GeneratorConfig, SampledParams, optional_fields, sample_collection_params

SCHEMA = SchemaModel(node_from_document({
    "properties": {"id": {}, "a/b": {"type": "string"}, "never": False, "to": {"$ref": "#/$defs/person"}, "by": {"$ref": "#/$defs/person"}},
    "required": ["id"],
    "items": {"properties": {"z": True}},
    "$defs": {"person": {"properties": {"name": {}, "born": {}}, "required": ["name"]}},
}))  # fmt: skip
FIELDS = ["/$defs/person/properties/born", "/items/properties/z", "/properties/a~1b", "/properties/by", "/properties/to"]


def dist(name: str, **params: Any) -> Distribution:
    return Distribution(name, params)


def sample(k: int = 0, cfg: GeneratorConfig | None = None, *, seed: int = 3, schema_id: str = "s", schema: SchemaModel = SCHEMA) -> SampledParams:
    return sample_collection_params(schema, schema_id, k, cfg or GeneratorConfig(), seed)


def test_the_optional_fields_are_named_by_their_place_in_the_schema() -> None:
    assert optional_fields(SCHEMA) == FIELDS


def test_sampled_values_lie_in_their_ranges_and_reach_the_ends() -> None:
    cfg = GeneratorConfig(size=dist("uniform", low=1, high=3), array_length=dist("uniform", low=0, high=2))
    drawn = [sample(k, cfg) for k in range(200)]
    assert {params.size for params in drawn} == {1, 2, 3}
    assert {params.array_length for params in drawn} == {(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)}
    assert all(type(params.size) is int and type(end) is int for params in drawn for end in params.array_length)
    assert all(list(params.presence) == FIELDS and 0 <= rate <= 1 for params in drawn for rate in params.presence.values())
    assert all(0 <= params.enum_skew <= 2 for params in drawn) and max(params.enum_skew for params in drawn) > 1.5  # noqa: PLR2004
    defaults = [sample(k) for k in range(300)]
    assert (min(p.size for p in defaults), max(p.size for p in defaults)) == (1, 40)
    assert max(p.array_length[1] for p in defaults) == 8  # noqa: PLR2004


def test_each_distribution_gives_its_values() -> None:
    cfg = GeneratorConfig(
        size=dist("constant", value=5), presence=dist("beta", a=50, b=1), array_length=dist("constant", value=0), enum_skew=dist("constant", value=1.5)
    )
    params = sample(cfg=cfg)
    assert (params.size, params.array_length, params.enum_skew) == (5, (0, 0), 1.5)
    rates = [rate for k in range(40) for rate in sample(k, cfg).presence.values()]
    assert 0.95 < sum(rates) / len(rates) < 1 and len(set(rates)) == len(rates)  # noqa: PLR2004


def test_the_key_of_a_collection_decides_its_parameters_and_nothing_else_does() -> None:
    assert sample(1) == sample(1)
    others = [sample(2), sample(1, seed=4), sample(1, schema_id="t")]
    assert all(other.presence != sample(1).presence for other in others)
    # Each draw has its own stream: changing one distribution, or the schema, leaves the other draws as they were.
    narrow = sample(1, GeneratorConfig(size=dist("constant", value=2)))
    assert narrow == SampledParams(2, sample(1).presence, sample(1).array_length, sample(1).enum_skew)
    smaller = sample(1, schema=SchemaModel(node_from_document({"properties": {"to": {}}})))
    assert smaller.presence == {"/properties/to": sample(1).presence["/properties/to"]} and smaller.size == sample(1).size


def test_the_parameters_have_one_json_form() -> None:
    params = sample(1)
    held = json.loads(canonical_bytes(params.to_json()))
    assert held == {"size": params.size, "presence": dict(params.presence), "array_length": list(params.array_length), "enum_skew": params.enum_skew, "undeclared": {}}
    shuffled = SampledParams(params.size, dict(reversed(params.presence.items())), params.array_length, params.enum_skew)
    assert canonical_bytes(shuffled.to_json()) == canonical_bytes(params.to_json())


def test_the_configuration_and_the_parameters_reach_a_worker_process() -> None:
    for held in (GeneratorConfig(), sample()):
        assert pickle.loads(pickle.dumps(held)) == held


def test_an_invalid_configuration_names_every_offending_field() -> None:
    with pytest.raises(ConfigError) as raised:
        GeneratorConfig(dist("uniform", low=0, high=5), dist("uniform", low=0.5, high=1.5), dist("uniform", low=-1, high=3), dist("constant", value=-0.1))
    assert [problem.message for problem in raised.value.problems] == [
        "the generator's size: its values reach outside the range: at least 1",
        "the generator's presence: its values reach outside the range: 0 to 1",
        "the generator's array_length: its values reach outside the range: at least 0",
        "the generator's enum_skew: its values reach outside the range: at least 0",
    ]


@pytest.mark.parametrize(("field", "given", "problem"), [
    ("size", dist("normal", mean=3), "'normal' is no distribution"),
    ("size", dist("uniform", low=1), "takes the parameters low, high, not low"),
    ("size", dist("constant"), "takes the parameters value, not none"),
    ("size", dist("constant", value=3, low=1), "takes the parameters value, not low, value"),
    ("size", dist("uniform", low=4, high=3), "low is 4, above high, 3"),
    ("size", dist("uniform", low=1, high=2.0), "high is 2.0, not an integer"),
    ("size", dist("constant", value=2**63), "not an integer below"),
    ("size", dist("beta", a=1, b=1), "beta gives no integers"),
    ("enum_skew", dist("constant", value=True), "value is True, not a number"),
    ("enum_skew", dist("uniform", low=0, high=float("inf")), "high is inf, not a number"),
    ("presence", dist("beta", a=1, b=0), "b is 0, not a number above 0"),
])  # fmt: skip
def test_each_malformed_distribution_says_why(field: str, given: Distribution, problem: str) -> None:
    with pytest.raises(ConfigError, match=f"the generator's {field}: .*{problem}"):
        GeneratorConfig(**{field: given})
