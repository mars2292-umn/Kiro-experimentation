"""The Synthetic_Generator: its configuration and the parameters drawn for each Document_Collection (Requirement 22.2).

A ``GeneratorConfig`` gives a distribution for each of four things. For one
Document_Collection of one schema, ``sample_collection_params`` draws from
them:

- the number of documents;
- one presence rate for each optional field, named by the JSON Pointer of its
  subschema in the source schema, so a field of a shared definition has one
  rate wherever the definition is used;
- the shortest and the longest array: two draws from the length
  distribution, in order;
- the skew of the enum values: the value of rank r gets a weight of
  ``r ** -skew``, so 0 makes them equally frequent.

Every draw has a stream of its own, named by the seed, the schema, the number
of the collection and what is drawn. No draw depends on another, on another
collection, or on the worker that makes it.
"""

from __future__ import annotations

import math
from collections.abc import Mapping
from dataclasses import dataclass, field
from typing import Any, Final

import numpy as np

from jsinfer.config.run_config import ConfigError, Problem
from jsinfer.core.determinism import rng, sorted_items
from jsinfer.core.schema_model import SchemaModel, join_pointer

PARAMS_PURPOSE: Final = "synth.params"

# The parameters of each distribution.
DISTRIBUTIONS: Final[dict[str, tuple[str, ...]]] = {"constant": ("value",), "uniform": ("low", "high"), "beta": ("a", "b")}
_INT_LIMIT: Final = 2**63  # numpy draws 64-bit integers


def _is_number(value: Any) -> bool:
    return isinstance(value, int | float) and not isinstance(value, bool) and math.isfinite(value)


@dataclass(frozen=True)
class Distribution:
    """A named distribution with its parameters: ``constant``, ``uniform`` (both ends included) or ``beta`` on [0, 1]."""

    name: str
    params: Mapping[str, float]

    def problem(self, low: float, high: float | None, *, integral: bool) -> str | None:
        """Why this gives no values in the range ``low`` to ``high``, or None when it does."""
        if self.name not in DISTRIBUTIONS:
            return f"{self.name!r} is no distribution; it is one of {', '.join(DISTRIBUTIONS)}"
        wanted = DISTRIBUTIONS[self.name]
        if sorted(self.params) != sorted(wanted):
            return f"{self.name} takes the parameters {', '.join(wanted)}, not {', '.join(sorted(self.params)) or 'none'}"
        for name in wanted:
            if not _is_number(self.params[name]):
                return f"{name} is {self.params[name]!r}, not a number"
        if self.name == "beta":
            if integral:
                return "beta gives no integers"
            for name in wanted:
                if self.params[name] <= 0:
                    return f"{name} is {self.params[name]!r}, not a number above 0"
            return None  # every value range here holds [0, 1]
        if integral:
            for name in wanted:
                if not isinstance(self.params[name], int) or self.params[name] >= _INT_LIMIT:
                    return f"{name} is {self.params[name]!r}, not an integer below 2**63"
        first, last = self.params[wanted[0]], self.params[wanted[-1]]
        if first > last:
            return f"low is {first!r}, above high, {last!r}"
        if first < low or (high is not None and last > high):
            return f"its values reach outside the range: {f'at least {low}' if high is None else f'{low} to {high}'}"
        return None

    def draw(self, stream: np.random.Generator, *, integral: bool) -> int | float:
        if self.name == "constant":
            return self.params["value"]
        if self.name == "beta":
            return float(stream.beta(self.params["a"], self.params["b"]))
        low, high = self.params["low"], self.params["high"]
        return int(stream.integers(low, high, endpoint=True)) if integral else float(stream.uniform(low, high))


def _uniform(low: float, high: float) -> Any:
    return field(default=Distribution("uniform", {"low": low, "high": high}))


# The range of each field of the configuration, and whether its values are integers.
_RANGES: Final[dict[str, tuple[float, float | None, bool]]] = {
    "size": (1, None, True), "presence": (0, 1, False), "array_length": (0, None, True), "enum_skew": (0, None, False),
}  # fmt: skip


@dataclass(frozen=True)
class GeneratorConfig:
    """The distributions the parameters of a Document_Collection are drawn from.

    Raises ``ConfigError`` naming every field whose distribution is malformed or reaches outside its range.
    """

    size: Distribution = _uniform(1, 40)  # the documents of a collection, at least 1
    presence: Distribution = _uniform(0, 1)  # how often an optional field is there, 0 to 1
    array_length: Distribution = _uniform(0, 8)  # the elements of an array, at least 0
    enum_skew: Distribution = _uniform(0, 2)  # the exponent of the enum value frequencies, at least 0

    def __post_init__(self) -> None:
        problems = []
        for name, (low, high, integral) in _RANGES.items():
            problem = getattr(self, name).problem(low, high, integral=integral)
            if problem is not None:
                problems.append(Problem((), (), f"the generator's {name}: {problem}"))
        if problems:
            raise ConfigError(problems)

    def draw(self, name: str, stream: np.random.Generator) -> int | float:
        """One value of the field ``name``."""
        return getattr(self, name).draw(stream, integral=_RANGES[name][2])


@dataclass(frozen=True)
class SampledParams:
    """What was drawn for one Document_Collection."""

    size: int
    presence: Mapping[str, float]  # by the JSON Pointer of the optional field's subschema in the source schema
    array_length: tuple[int, int]  # the shortest and the longest
    enum_skew: float

    def to_json(self) -> dict[str, Any]:
        """The JSON object the training manifest records."""
        return {
            "size": self.size, "presence": dict(sorted_items(self.presence)),
            "array_length": list(self.array_length), "enum_skew": self.enum_skew,
        }  # fmt: skip


def optional_fields(schema: SchemaModel) -> list[str]:
    """The JSON Pointer of each field a schema object lists under ``properties`` and not under ``required``, in order."""
    found = []
    for pointer, node in schema.nodes():
        required = node.kw.get("required", ())
        for name, child in node.kw.get("properties", {}).items():
            if name not in required and child.boolean is not False:
                found.append(join_pointer(pointer, "properties", name))
    return sorted(found)


def sample_collection_params(schema: SchemaModel, schema_id: str, k: int, cfg: GeneratorConfig, seed: int) -> SampledParams:
    """The parameters of Document_Collection ``k`` of a schema."""

    def draw(name: str, *keys: str | int) -> int | float:
        return cfg.draw(name, rng(seed, PARAMS_PURPOSE, schema_id, k, name, *keys))

    lengths = sorted(int(draw("array_length", end)) for end in (0, 1))
    return SampledParams(
        size=int(draw("size")),
        presence={pointer: float(draw("presence", pointer)) for pointer in optional_fields(schema)},
        array_length=(lengths[0], lengths[1]),
        enum_skew=float(draw("enum_skew")),
    )
