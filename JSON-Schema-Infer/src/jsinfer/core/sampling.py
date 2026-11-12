"""Seeded uniform sampling for the super-linear Techniques (Requirements 29.8, 26.4).

A Technique whose cost grows faster than linearly in its Observations is
declared super-linear in the Technique registry, which also names the
``sample.*`` Resource_Parameter that bounds its input. When such a Technique
is given more Observations than that parameter allows, it works on a sample
of exactly that many, drawn uniformly without replacement from a stream of
``core.determinism.rng``, so the run's seed fixes the sample.

``sample_size`` reads the bound, so a Technique never chooses its own sample
size. ``sample_indices`` draws the sample and returns, with the indices, the
``SampleInfo`` the Technique puts in the ``sample`` field of each
Provenance_Record it derives from the sample.

Two rules hold for every Technique that samples, and this module cannot
enforce either; each super-linear Technique relies on them and keeps them:

* A Constraint derived from a sample is still checked by its Technique
  against every non-flagged Observation, the ones left out of the sample
  included. The sample bounds the cost of finding a Constraint, never the
  evidence it must agree with.
* Support always counts every non-flagged Observation, never the sample
  alone. ``SampleInfo`` is recorded beside the Support and does not replace
  it.
"""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass

import numpy as np

from jsinfer.config import registry


class SampleSizeError(ValueError):
    """A sample size was asked for a Technique that has none, or the configured value is unusable."""


@dataclass(frozen=True)
class SampleInfo:
    """The sample a Constraint was derived from: how many Observations were
    sampled, out of how many non-flagged Observations in total (26.4)."""

    sampled: int
    total: int

    def __post_init__(self) -> None:
        for name in ("sampled", "total"):
            if not _is_int(getattr(self, name)):
                raise TypeError(f"SampleInfo.{name} is an int, not {type(getattr(self, name)).__name__}")
        # A sample exists only when it leaves something out; otherwise the record's field is None.
        if not 1 <= self.sampled < self.total:
            raise ValueError(
                f"a sample holds at least 1 and fewer than all Observations, not {self.sampled} of {self.total}"
            )


def _is_int(value: object) -> bool:
    # bool is an int to isinstance; True would otherwise pass as the size 1.
    return isinstance(value, int) and not isinstance(value, bool)


def _is_count(value: object) -> bool:
    # np.bool_ is not an np.integer, so neither kind of boolean passes.
    return _is_int(value) or isinstance(value, np.integer)


def sample_indices(n: int, k: int, rng: np.random.Generator) -> tuple[np.ndarray, SampleInfo | None]:
    """The rows a Technique works on, out of ``n``, under the sample size ``k``.

    When ``n > k``: exactly ``k`` distinct indices drawn uniformly without
    replacement from ``rng``, in increasing order, with ``SampleInfo(k, n)``.
    When ``n <= k``: all ``n`` indices and ``None``, and ``rng`` is not drawn from.
    """
    if not _is_count(n) or n < 0:
        raise ValueError(f"the number of rows is a non-negative integer, not {n!r}")
    if not _is_count(k) or k < 1:
        raise ValueError(f"the sample size is an integer of at least 1, not {k!r}")
    # A count taken from a numpy array is a numpy integer; SampleInfo holds plain ints,
    # which the canonical JSON encoder can write.
    n, k = int(n), int(k)
    if not isinstance(rng, np.random.Generator):
        raise TypeError(f"the stream is a numpy Generator from core.determinism.rng, not {type(rng).__name__}")
    if n <= k:
        return np.arange(n, dtype=np.intp), None
    drawn = rng.choice(n, size=k, replace=False)
    return np.sort(drawn).astype(np.intp, copy=False), SampleInfo(sampled=k, total=n)


def sample_size(technique_id: str, resources: Mapping[str, object]) -> int:
    """The sample size of a super-linear Technique: the value in ``resources``
    of the Resource_Parameter the Technique registry names for it.

    Raises ``SampleSizeError`` for an unregistered Technique, a Technique not
    declared super-linear, a parameter missing from ``resources``, and a
    value that is not an integer of at least 1.
    """
    spec = registry.TECHNIQUES.get(technique_id) if isinstance(technique_id, str) else None
    if spec is None:
        raise SampleSizeError(f"{technique_id!r} is not a registered Technique")
    if not spec.superlinear or spec.sample_param is None:
        raise SampleSizeError(
            f"Technique {technique_id!r} is not declared super-linear in the registry and has no sample size"
        )
    param = spec.sample_param
    if param not in resources:
        raise SampleSizeError(f"Resource_Parameter {param!r}, the sample size of {technique_id!r}, has no value")
    value = resources[param]
    if not _is_int(value) or value < 1:  # type: ignore[operator]
        raise SampleSizeError(
            f"Resource_Parameter {param!r}, the sample size of {technique_id!r}, "
            f"must be an integer of at least 1, not {value!r}"
        )
    return value  # type: ignore[return-value]
