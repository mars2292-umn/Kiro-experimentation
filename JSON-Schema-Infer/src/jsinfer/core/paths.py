"""Paths: locations in the document tree, their text form, and their order.

A Path is a tuple of steps from the root. A step is an object key, the one
wildcard ``[*]`` that all elements of an array share, or the one wildcard
``{*}`` that all values of a Map share. Tuple positions are not steps: the
subschema of position i is inferred from the ``[*]`` view filtered to that
position, so no Path ever names an index.

Paths are plain tuples of ordered dataclasses, so ``sorted(paths)`` is the
canonical order used wherever Paths are listed: it depends on the step values
only, never on the order documents arrived in (Requirement 27.6), on the
locale, or on ``hash()``.

The text form (``$.users[*].tags{*}``) is one-to-one with Paths: ``parse``
accepts exactly the strings ``render`` produces.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass
from typing import Final, Literal, TypeAlias

KEY: Final = 0
ELEM: Final = 1
MAPVAL: Final = 2

_KINDS: Final = (KEY, ELEM, MAPVAL)


@dataclass(frozen=True, order=True)
class Step:
    """One step of a Path.

    The field order gives the sort order: by kind first, so Key < Elem <
    MapVal, then by key. Keys compare with plain ``str`` comparison, which in
    Python is code-point order and does not consult the locale.
    """

    kind: Literal[0, 1, 2]
    key: str = ""

    def __post_init__(self) -> None:
        # bool is an int; a Step(True) would render as [*] but compare unequal in type checks.
        if type(self.kind) is not int or self.kind not in _KINDS:
            raise ValueError(f"step kind must be 0 (Key), 1 (Elem) or 2 (MapVal), got {self.kind!r}")
        if type(self.key) is not str:
            raise ValueError(f"step key must be a str, got {self.key!r}")
        # A wildcard carrying a key would be a second, unequal spelling of the same step.
        if self.kind != KEY and self.key != "":
            raise ValueError(f"only a Key step carries a key, got {self.key!r} on kind {self.kind}")


Path: TypeAlias = tuple[Step, ...]
"""A logical Path; ``()`` is the root."""

ShapePath: TypeAlias = tuple[Step, ...]
"""The column key of the ObservationStore: ``{*}`` and ``[*]`` steps only."""

ROOT: Final[Path] = ()
ELEM_STEP: Final = Step(ELEM)
MAPVAL_STEP: Final = Step(MAPVAL)


def key_step(name: str) -> Step:
    """The step into the value of object key ``name``."""
    return Step(KEY, name)


def shape_path(path: Path) -> ShapePath:
    """The ObservationStore column a Path reads from.

    The store keeps one column per shape, where every object step is the
    wildcard ``{*}`` whatever the key, so a Key step and a MapVal step map to
    the same column step.
    """
    return tuple(ELEM_STEP if step.kind == ELEM else MAPVAL_STEP for step in path)


def is_shape_path(path: Path) -> bool:
    """Whether ``path`` holds wildcard steps only."""
    return all(step.kind != KEY for step in path)


# Names written as ``.name``. The class is ASCII on purpose: ``str.isidentifier``
# follows the Unicode tables of the running interpreter, and the text of a Path
# must not change with the Python version.
_IDENTIFIER: Final = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


def _render_step(step: Step) -> str:
    if step.kind == ELEM:
        return "[*]"
    if step.kind == MAPVAL:
        return "{*}"
    if _IDENTIFIER.fullmatch(step.key):
        return "." + step.key
    # A JSON string literal: quotes, backslashes and control characters are
    # escaped, every other character (non-ASCII included) is written as it is.
    return "[" + json.dumps(step.key, ensure_ascii=False) + "]"


def render(path: Path) -> str:
    """The text form of a Path, for example ``$.users[*].tags{*}``."""
    return "$" + "".join(_render_step(step) for step in path)


def _closing_quote(text: str, start: int) -> int:
    """Index of the quote that closes the string literal opened just before ``start``."""
    i = start
    while i < len(text):
        if text[i] == "\\":
            i += 2
        elif text[i] == '"':
            return i
        else:
            i += 1
    raise ValueError(f"malformed path {text!r}: unterminated quoted name at offset {start - 1}")


def parse(text: str) -> Path:
    """The Path that ``render`` writes as ``text``.

    Raises ``ValueError`` for any other text, including a second spelling of a
    renderable Path (a quoted identifier, an unnecessary escape), so that a
    Path has exactly one text form.
    """
    if not isinstance(text, str):
        raise ValueError(f"a path is parsed from a str, got {type(text).__name__}")
    if not text.startswith("$"):
        raise ValueError(f"malformed path {text!r}: it must start with '$'")
    steps: list[Step] = []
    i = 1
    while i < len(text):
        if text.startswith("[*]", i):
            steps.append(ELEM_STEP)
            i += 3
        elif text.startswith("{*}", i):
            steps.append(MAPVAL_STEP)
            i += 3
        elif text[i] == ".":
            match = _IDENTIFIER.match(text, i + 1)
            if match is None:
                raise ValueError(f"malformed path {text!r}: no name after '.' at offset {i}")
            steps.append(Step(KEY, match.group()))
            i = match.end()
        elif text.startswith('["', i):
            end = _closing_quote(text, i + 2)
            try:
                name = json.loads(text[i + 1 : end + 1])
            except ValueError as error:
                raise ValueError(f"malformed path {text!r}: bad quoted name at offset {i}") from error
            if not text.startswith("]", end + 1):
                raise ValueError(f"malformed path {text!r}: missing ']' at offset {end + 1}")
            steps.append(Step(KEY, name))
            i = end + 2
        else:
            raise ValueError(f"malformed path {text!r}: unexpected text at offset {i}")
    path = tuple(steps)
    if render(path) != text:
        raise ValueError(f"malformed path {text!r}: the canonical form is {render(path)!r}")
    return path
