"""Field-name normalization (Requirement 24.2).

A field name is split into tokens at every underscore, at every hyphen, and at
each transition from a lowercase letter or a digit to an uppercase letter;
every token is then case-folded. `emailAddress`, `email_address`,
`email-address`, and `EMAIL_ADDRESS` therefore share one normalized name.

This is the only place that splits field names. The Synthetic_Generator's
value index, the featurizers' name tokens, the semantic-type name mapping, the
Trainer's Corpus_Index stage, and the Corpus_Advisor all call `normalize_name`,
so a name is indexed and looked up under the same tokens.
"""

from __future__ import annotations

from collections.abc import Iterable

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
