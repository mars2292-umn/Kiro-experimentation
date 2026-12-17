"""The Subschema_Checker: how the values two schemas accept relate (Requirements 31.7 and 31.8).

``SubschemaChecker.relation(inferred, truth)`` asks two questions, whether
the truth accepts every value the inferred schema accepts and the reverse, and
maps the two answers to a relation. A question gets one of three answers.

``yes``        The Kernel's ``Includes`` shows it, for every value and
               whatever the Formats and Patterns mean (Kernel theorem K11).
``no``         There is a counterexample: a value the Kernel's ``Check``
               accepts for the one schema and rejects for the other (K1).
``undecided``  Neither was found within the limits. This says nothing about
               the schemas.

The limits count comparisons and proposed values, not seconds, so an answer
does not depend on the machine. ``Includes`` also stops at a depth of
``DEPTH`` questions about one another, which keeps the compiled code within
Python's recursion limit.

A schema outside the Kernel_Fragment, or one that is not Guarded, makes the
result ``Unsupported`` with the keyword or reference and its pointer. The
relation of a shortened schema would be that of another schema.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from enum import StrEnum
from typing import Any, Final

from jsinfer.config import resources
from jsinfer.io.counterexample import Counterexample, find_counterexample
from jsinfer.io.validator import Validator
from jsinfer.kernel import adapter

FRAGMENT, ERROR = "fragment", "error"
CAUSES: Final = (FRAGMENT, ERROR)
DEPTH: Final = 100
"""The longest chain of questions ``Includes`` follows. One level of nesting in a schema takes about two."""

Schema = dict[str, Any] | bool
Includes = Callable[[Any, Any, tuple[int, int]], bool]
"""``includes(a, b, (depth, comparisons))`` over two Kernel documents."""
Search = Callable[[Any, Any, Validator, int], Counterexample | None]
"""``search(a, b, oracle, samples)`` over two schema documents."""


class Answer(StrEnum):
    """Whether every value the one schema accepts, the other accepts."""

    YES = "yes"
    NO = "no"
    UNDECIDED = "undecided"


class RelationName(StrEnum):
    """How the values the inferred schema accepts relate to those the truth accepts."""

    EQUIVALENT = "equivalent"
    SUBSET = "subset"  # only inferred in truth
    SUPERSET = "superset"  # only truth in inferred
    INCOMPARABLE = "incomparable"


@dataclass(frozen=True)
class Direction:
    """The answer for one direction, with the value that refutes it when the answer is ``no``."""

    answer: Answer
    counterexample: Counterexample | None = None


@dataclass(frozen=True)
class Relation:
    """Both directions are settled."""

    name: RelationName
    inferred_in_truth: Direction
    truth_in_inferred: Direction


@dataclass(frozen=True)
class Undecided:
    """At least one direction is not settled. The other keeps its answer."""

    inferred_in_truth: Direction
    truth_in_inferred: Direction


@dataclass(frozen=True)
class Unsupported:
    """No answer, and why: one construct outside the Kernel_Fragment (``fragment``), or an internal error (``error``)."""

    cause: str
    document: str = ""  # "inferred" or "truth", for `fragment`
    construct: str = ""  # the keyword, or the reference on an unguarded cycle
    pointer: str = ""  # the JSON Pointer of the construct
    detail: str = ""  # the message of an error


_NAMES: Final = {
    (Answer.YES, Answer.YES): RelationName.EQUIVALENT, (Answer.YES, Answer.NO): RelationName.SUBSET,
    (Answer.NO, Answer.YES): RelationName.SUPERSET, (Answer.NO, Answer.NO): RelationName.INCOMPARABLE,
}  # fmt: skip


def _limit(name: str, value: int | None) -> int:
    spec = resources.spec(name)
    value = int(spec.default) if value is None else value
    problem = spec.problem(value)
    if problem is not None:
        raise ValueError(f"{name} {problem}")
    return value


class SubschemaChecker:
    """Compares two schemas. ``includes`` and ``search`` are the two steps, replaced in tests."""

    def __init__(self, includes: Includes = adapter.includes, search: Search = find_counterexample, validator: Validator | None = None) -> None:
        self._includes, self._search = includes, search
        self._validator = validator if validator is not None else Validator()

    def relation(
        self, inferred: Schema, truth: Schema, comparisons: int | None = None, samples: int | None = None
    ) -> Relation | Undecided | Unsupported:
        """The relation of two draft 2020-12 schema documents, or what keeps it from being decided.

        ``comparisons`` and ``samples`` limit each direction, by default with the Resource_Parameters
        ``subschema.comparisons`` and ``subschema.samples``; ``ValueError`` for a value they refuse.
        """
        limits = _limit(resources.SUBSCHEMA_COMPARISONS, comparisons), _limit(resources.SUBSCHEMA_SAMPLES, samples)
        try:
            roots = []
            for name, document in (("inferred", inferred), ("truth", truth)):
                try:
                    roots.append(adapter.to_root(document))
                except adapter.KernelUnsupported as found:
                    return Unsupported(FRAGMENT, name, found.construct, found.pointer)
            ours, theirs = (inferred, roots[0]), (truth, roots[1])
            first, second = self._direction(ours, theirs, *limits), self._direction(theirs, ours, *limits)
        except Exception as error:  # noqa: BLE001 - 31.8: an internal error is a result, and the benchmark goes on
            return Unsupported(ERROR, detail=f"{type(error).__name__}: {error}"[:500])
        if Answer.UNDECIDED in (first.answer, second.answer):
            return Undecided(first, second)
        return Relation(_NAMES[first.answer, second.answer], first, second)

    def _direction(self, left: tuple[Schema, Any], right: tuple[Schema, Any], comparisons: int, samples: int) -> Direction:
        if self._includes(left[1], right[1], (DEPTH, comparisons)):
            return Direction(Answer.YES)
        found = self._search(left[0], right[0], self._validator, samples)
        return Direction(Answer.UNDECIDED) if found is None else Direction(Answer.NO, found)
