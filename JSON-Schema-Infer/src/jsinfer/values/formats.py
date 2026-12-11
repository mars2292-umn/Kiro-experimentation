"""Format detection (Requirements 13.4 and 13.10).

A string satisfies a Format exactly when the Validator, asserting formats,
accepts it under ``{"format": f}``. Each distinct string is checked once
per Format, and its verdicts are one bit mask: bit i for ``FORMATS[i]``.

One more bit, ``DOTTED_HOSTNAME``, is set when the string satisfies
``hostname``, has two or more labels, and its last label holds a letter.
Every short word of letters, digits and hyphens is a single-label hostname,
and a top-level domain is never all digits, so words, decimal numbers
(``1.5``), version numbers and IPv4 addresses are no evidence of the
Format: ``hostname`` is a candidate only when some string has that bit. The
rule does not change which strings satisfy the Format.

The functions take any strings, so the keys of a Map Path are served by the
same code as string values.
"""

from __future__ import annotations

from collections.abc import Iterable
from typing import Final

from jsinfer.io.validator import Validator

TECHNIQUE: Final = "values.format"
FORMATS: Final = ("date-time", "date", "time", "duration", "email", "hostname", "ipv4", "ipv6", "uri", "uuid")
DOTTED_HOSTNAME: Final = 1 << len(FORMATS)
_HOSTNAME: Final = 1 << FORMATS.index("hostname")


def format_mask(text: str, validator: Validator) -> int:
    """The verdicts of one string: bit i is set when it satisfies ``FORMATS[i]``, and ``DOTTED_HOSTNAME`` as above."""
    mask = 0
    for index, name in enumerate(FORMATS):
        if validator.satisfies_format(name, text):
            mask |= 1 << index
    if mask & _HOSTNAME and names_a_host(text):
        mask |= DOTTED_HOSTNAME
    return mask


def names_a_host(text: str) -> bool:
    """Whether a hostname is evidence of the Format: two or more labels, the last of them holding a letter."""
    labels = text.rstrip(".").split(".")
    return len(labels) > 1 and any(char.isalpha() for char in labels[-1])


def format_masks(strings: Iterable[str], validator: Validator) -> dict[str, int]:
    """The verdict mask of each distinct string."""
    masks: dict[str, int] = {}
    for text in strings:
        if text not in masks:
            masks[text] = format_mask(text, validator)
    return masks


def satisfied_formats(masks: dict[str, int]) -> list[str]:
    """The Formats at least one of the strings satisfies, in the order of ``FORMATS``."""
    union = 0
    for mask in masks.values():
        union |= mask
    return [name for index, name in enumerate(FORMATS) if union & (1 << index)]


def format_candidates(masks: dict[str, int]) -> list[str]:
    """The Formats to offer as candidates: those some string satisfies, ``hostname`` only with a dotted one."""
    dotted = any(mask & DOTTED_HOSTNAME for mask in masks.values())
    return [name for name in satisfied_formats(masks) if name != "hostname" or dotted]
