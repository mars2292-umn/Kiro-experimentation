"""Property 38: field-name normalization (Requirement 24.2).

A sequence of tokens is rendered in the five naming styles; every rendering
must normalize to that same sequence, and normalizing the rendered normalized
form must change nothing.

Each generated token is one or more lowercase ASCII letters followed by zero
or more digits. A digit followed by a letter inside a token is never
generated: SCREAMING_SNAKE_CASE would turn it into a digit-to-uppercase
transition, which the normalization splits, so the styles would legitimately
disagree.

A token that is a single letter with no digit is generated only in the last
position. Capitalized and followed by another capitalized token it forms a
run of uppercase letters (`a`, `b` gives `AB` in PascalCase), and the
normalization keeps such a run in one token, so there too the styles would
legitimately disagree.
"""

from __future__ import annotations

import re
import string
from collections.abc import Callable, Sequence

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.corpus.normalize import normalize_name, render_normalized

_TOKEN_SHAPE = re.compile(r"[a-z]+[0-9]*", re.ASCII)

_letters = st.text(alphabet=string.ascii_lowercase, min_size=1, max_size=6)
_digits = st.text(alphabet=string.digits, max_size=3)

tokens = st.builds(lambda letters, digits: letters + digits, _letters, _digits)
"""One token: lowercase ASCII letters, then optionally digits."""

inner_tokens = tokens.filter(lambda token: len(token) > 1)
"""A token that another token may follow: not a single bare letter."""

token_sequences = st.builds(
    lambda inner, last: [*inner, last],
    st.lists(inner_tokens, max_size=5),
    tokens,
)
"""One to six tokens; only the last may be a single bare letter."""


def _capitalize(token: str) -> str:
    """Uppercase the first letter only (`str.capitalize` would also lowercase the rest)."""
    return token[0].upper() + token[1:]


def _camel(sequence: Sequence[str]) -> str:
    return sequence[0] + "".join(_capitalize(token) for token in sequence[1:])


def _pascal(sequence: Sequence[str]) -> str:
    return "".join(_capitalize(token) for token in sequence)


def _snake(sequence: Sequence[str]) -> str:
    return "_".join(sequence)


def _kebab(sequence: Sequence[str]) -> str:
    return "-".join(sequence)


def _screaming_snake(sequence: Sequence[str]) -> str:
    return "_".join(token.upper() for token in sequence)


STYLES: tuple[tuple[str, Callable[[Sequence[str]], str]], ...] = (
    ("camelCase", _camel),
    ("PascalCase", _pascal),
    ("snake_case", _snake),
    ("kebab-case", _kebab),
    ("SCREAMING_SNAKE_CASE", _screaming_snake),
)


# Feature: json-schema-inference, Property 38: Field-name normalization
@given(token_sequences)
def test_every_naming_style_normalizes_to_the_same_tokens_and_normalization_is_idempotent(
    sequence: list[str],
) -> None:
    # The generator restriction: a broken strategy would make the styles disagree
    # for a reason that is not a normalization defect.
    for token in sequence:
        assert _TOKEN_SHAPE.fullmatch(token), f"generated token {token!r} breaks the restriction"
    for token in sequence[:-1]:
        assert len(token) > 1, f"single-letter token {token!r} is followed by another token"

    expected = tuple(sequence)
    normalized = {style: normalize_name(render(sequence)) for style, render in STYLES}

    for style, result in normalized.items():
        assert result == expected, f"{style} rendering normalized to {result!r}"
    # Implied by the loop above; stated because it is the property's own wording.
    assert len(set(normalized.values())) == 1

    for style, result in normalized.items():
        again = normalize_name(render_normalized(result))
        assert again == result, f"normalization is not idempotent on the {style} result"
