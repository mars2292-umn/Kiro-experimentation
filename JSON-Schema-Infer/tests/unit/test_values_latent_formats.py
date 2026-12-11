"""Latent_Types and Format detection (tasks 21.5 and 21.6)."""

from __future__ import annotations

import pytest

from jsinfer.io.validator import Validator
from jsinfer.values import formats, latent
from jsinfer.values.patterns import in_fragment

V = Validator()

EXAMPLES = {
    latent.INTEGER: ["0", "12", "-7", "-0", "123456789012345678901234567890"],
    latent.DECIMAL: ["0.5", "-12.250", "3.0"],
    latent.BOOLEAN: ["true", "false"],
    latent.DATE: ["2024-02-29", "1999-12-31"],
    latent.DATE_TIME: ["2024-02-29T23:59:59Z", "1999-12-31T00:00:00.5+01:00"],
    latent.TIME: ["23:59:59Z", "00:00:00.25-08:00"],
}


# --- 21.5 Latent_Types ---------------------------------------------------------------------------


@pytest.mark.parametrize("name", latent.LATENT_TYPES)
def test_each_latent_type_is_recognized_and_has_its_candidate(name: str) -> None:
    strings = EXAMPLES[name]
    assert [latent.classify(text, V) for text in strings] == [name] * len(strings)
    assert latent.latent_type(strings, V) == name
    keyword, value = latent.constraint_of(name)
    if name in (latent.DATE, latent.DATE_TIME, latent.TIME):
        assert (keyword, value) == ("format", name) and all(V.satisfies_format(value, text) for text in strings)
    else:
        assert keyword == "pattern" and in_fragment(value) and all(V.matches_pattern(value, text) for text in strings)


@pytest.mark.parametrize("text", ["", "007", "+1", "1.", ".5", "1e3", "1,000", "True", "TRUE", "yes", " 1", "1\n", "٣", "2024-13-01", "24:00:00", "x"])
def test_strings_that_encode_nothing(text: str) -> None:
    assert latent.classify(text, V) is None


def test_a_mix_of_integers_and_decimals_is_decimal() -> None:
    assert latent.latent_type(["1", "2.5", "-3"], V) == latent.DECIMAL
    pattern = latent.constraint_of(latent.DECIMAL)[1]
    assert all(V.matches_pattern(pattern, text) for text in ["1", "2.5", "-3", "0.0"])
    assert not any(V.matches_pattern(pattern, text) for text in ["1.", "01", "1.5\n", "", "-", "1.5.5"])
    assert not V.matches_pattern(latent.constraint_of(latent.INTEGER)[1], "2.5")
    assert [text for text in ["true", "false", "True", "truefalse", ""] if V.matches_pattern(latent.PATTERNS[latent.BOOLEAN], text)] == ["true", "false"]


def test_one_stray_string_leaves_no_latent_type() -> None:
    assert latent.latent_type(["1", "2", "three"], V) is None
    assert latent.latent_type(["1", "true"], V) is None
    assert latent.latent_type(["2024-02-29", "2024-02-29T00:00:00Z"], V) is None
    assert latent.latent_type([], V) is None


# --- 21.6 Formats --------------------------------------------------------------------------------

SATISFYING = {
    "date-time": "2024-02-29T23:59:59Z", "date": "2024-02-29", "time": "23:59:59Z", "duration": "P3DT4H", "email": "ada@example.org",
    "hostname": "example.org", "ipv4": "192.168.0.1", "ipv6": "2001:db8::1", "uri": "https://example.org/a?b=c", "uuid": "123e4567-e89b-12d3-a456-426614174000",
}  # fmt: skip


def test_the_ten_formats() -> None:
    assert formats.FORMATS == ("date-time", "date", "time", "duration", "email", "hostname", "ipv4", "ipv6", "uri", "uuid")
    assert set(SATISFYING) == set(formats.FORMATS)


@pytest.mark.parametrize("name", formats.FORMATS)
def test_each_format_with_one_satisfying_string(name: str) -> None:
    masks = formats.format_masks(["not one of them!", SATISFYING[name]], V)
    assert name in formats.format_candidates(masks)
    assert masks["not one of them!"] == 0
    for index, other in enumerate(formats.FORMATS):
        assert bool(masks[SATISFYING[name]] >> index & 1) == V.satisfies_format(other, SATISFYING[name])


def test_single_label_words_are_no_evidence_of_hostname() -> None:
    words = ["alpha", "beta-2", "x", "12"]
    masks = formats.format_masks(words, V)
    assert all(V.satisfies_format("hostname", word) for word in words)
    assert formats.satisfied_formats(masks) == ["hostname"] and formats.format_candidates(masks) == []
    assert not any(mask & formats.DOTTED_HOSTNAME for mask in masks.values())


def test_one_dotted_hostname_among_the_words_gives_the_candidate() -> None:
    masks = formats.format_masks(["alpha", "beta-2", "www.example.org"], V)
    assert formats.format_candidates(masks) == ["hostname"]
    assert masks["www.example.org"] & formats.DOTTED_HOSTNAME and not masks["alpha"] & formats.DOTTED_HOSTNAME
    # A dot in a string that is no hostname does not count.
    assert formats.format_candidates(formats.format_masks(["alpha", "not a host. at all"], V)) == []


@pytest.mark.parametrize("text", ["1.5", "12.250", "1.2.3", "192.168.0.1", "v1.2", "a.1", "rc.3-14"])
def test_a_dotted_name_whose_last_label_has_no_letter_is_no_evidence_of_hostname(text: str) -> None:
    masks = formats.format_masks([text, "alpha"], V)
    assert V.satisfies_format("hostname", text) == bool(masks[text] & 1 << formats.FORMATS.index("hostname"))  # the verdict is unchanged
    assert not masks[text] & formats.DOTTED_HOSTNAME and "hostname" not in formats.format_candidates(masks)


@pytest.mark.parametrize("text", ["example.org", "a.b", "1.2.x3", "x.y-1"])
def test_a_dotted_name_whose_last_label_has_a_letter_is_evidence(text: str) -> None:
    assert formats.names_a_host(text) and formats.format_candidates(formats.format_masks([text, "1.5"], V)) == ["hostname"]


def test_each_distinct_string_is_checked_once(monkeypatch: pytest.MonkeyPatch) -> None:
    validator, asked = Validator(), []
    real = validator.satisfies_format
    monkeypatch.setattr(validator, "satisfies_format", lambda name, text: asked.append((name, text)) or real(name, text))
    masks = formats.format_masks(["a.b", "a.b", "c", "a.b"], validator)
    assert list(masks) == ["a.b", "c"] and len(asked) == 2 * len(formats.FORMATS) and len(set(asked)) == len(asked)


def test_no_string_gives_no_candidate() -> None:
    assert formats.format_candidates(formats.format_masks([], V)) == []
