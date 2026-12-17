"""Field-name normalization (Requirement 24.2) and the normalized Path set of a schema (25.1, 30.2).

A field name is split into tokens at every underscore, at every hyphen, and at
each transition from a lowercase letter or a digit to an uppercase letter;
every token is then case-folded. `emailAddress`, `email_address`,
`email-address`, and `EMAIL_ADDRESS` therefore share one normalized name.

This is the only place that splits field names. The Synthetic_Generator's
value index, the featurizers' name tokens, the semantic-type name mapping, the
Trainer's Corpus_Index stage, and the Corpus_Advisor all call `normalize_name`,
so a name is indexed and looked up under the same tokens.

`normalized_path_set` is likewise the only function that gives a schema's
Paths for a comparison of schemas: the near-duplicate groups of the
Schema_Split and the Corpus_Index both use it.
"""

from __future__ import annotations

from collections import deque
from collections.abc import Iterable
from typing import TYPE_CHECKING

from jsinfer.core.paths import KEY, ROOT, Path, key_step

if TYPE_CHECKING:
    from jsinfer.core.schema_model import SchemaModel, SchemaNode

_SEPARATORS = "_-"


def _is_upper(char: str) -> bool:
    """Whether `char` is an uppercase letter that case-folding changes.

    A few uppercase characters are their own case-folded form (the Cherokee
    capitals, which the small Cherokee letters fold to, are the ones that
    matter). Counting them as uppercase would split a token that an earlier
    normalization had already produced, so they are treated like any other
    non-splitting character.
    """
    return char.isupper() and char.casefold() != char


def _splits_before_upper(char: str) -> bool:
    """Whether an uppercase letter directly after `char` starts a new token."""
    return char.islower() or char.isdecimal()


def normalize_name(name: str) -> tuple[str, ...]:
    """Return the normalized form of a field name: its case-folded tokens.

    Underscores and hyphens separate tokens and are dropped; no other
    character splits a token or is removed. A run of uppercase letters stays
    in one token, because a new token starts only at an uppercase letter that
    follows a lowercase letter or a digit. Empty tokens are dropped, so the
    empty string and a name made only of separators give the empty tuple.
    """
    tokens: list[str] = []
    start = 0
    for i, char in enumerate(name):
        if char in _SEPARATORS:
            if i > start:
                tokens.append(name[start:i])
            start = i + 1
        elif i > start and _is_upper(char) and _splits_before_upper(name[i - 1]):
            tokens.append(name[start:i])
            start = i
    if len(name) > start:
        tokens.append(name[start:])
    return tuple(token.casefold() for token in tokens)


def render_normalized(tokens: Iterable[str]) -> str:
    """Join normalized tokens with `_`, for places that need a string key.

    For every tuple `t` that `normalize_name` returns,
    `normalize_name(render_normalized(t)) == t`.
    """
    return "_".join(tokens)


def normalized_path_set(model: SchemaModel, ref_depth: int, max_paths: int) -> frozenset[Path]:
    """The Paths of a schema across all its branches, every object key in its normalized form.

    The steps are those of `learn.labels.SchemaGraph`. A `$ref` is followed at
    a Path of at most `ref_depth` steps. Whether one is followed depends on the
    Path alone, so each subschema is visited once per Path, which changes no
    Path set and keeps a recursive schema from being expanded along every way
    to it. Shorter Paths come first, and the walk ends when a Path would be one
    more than `max_paths`. The root is a Path of every schema.
    """
    from jsinfer.learn.labels import SchemaGraph  # it imports `normalize_name`

    graph = SchemaGraph(model)
    names: dict[str, str] = {}
    found = {ROOT}
    visited: set[tuple[Path, int]] = set()
    waiting: deque[tuple[Path, SchemaNode]] = deque([(ROOT, model.root)])
    while waiting:
        path, node = waiting.popleft()
        if (path, node.nid) in visited:
            continue
        visited.add((path, node.nid))
        # The same value first, so that the Paths open in order of length.
        waiting.extendleft((path, child) for child in graph.same_value(node))
        target = graph.target(node) if len(path) <= ref_depth else None
        if target is not None:
            waiting.appendleft((path, target))
        for step, child in graph.below(node):
            if step.kind == KEY:
                if step.key not in names:
                    names[step.key] = render_normalized(normalize_name(step.key))
                step = key_step(names[step.key])  # noqa: PLW2901
            below = (*path, step)
            if below not in found:
                if len(found) >= max_paths:
                    return frozenset(found)
                found.add(below)
            waiting.append((below, child))
    return frozenset(found)
