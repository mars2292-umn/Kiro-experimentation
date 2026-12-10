"""Field-name normalization (Requirement 24.2)."""

from __future__ import annotations

import sys

import pytest

from jsinfer.corpus.normalize import normalize_name, render_normalized


@pytest.mark.parametrize("name", ["emailAddress", "email_address", "email-address", "EMAIL_ADDRESS"])
def test_the_four_spellings_share_one_normalized_name(name: str) -> None:
    assert normalize_name(name) == ("email", "address")


def test_pascal_case_splits_like_camel_case() -> None:
    assert normalize_name("EmailAddress") == ("email", "address")


@pytest.mark.parametrize("name", ["email__address", "email--address", "email_-_address", "_email_address_", "--email-address"])
def test_consecutive_and_outer_separators_leave_no_empty_token(name: str) -> None:
    assert normalize_name(name) == ("email", "address")


def test_a_digit_before_an_uppercase_letter_ends_a_token() -> None:
    assert normalize_name("address2Line") == ("address2", "line")


def test_a_digit_before_a_lowercase_letter_does_not_split() -> None:
    assert normalize_name("address2line") == ("address2line",)
    assert normalize_name("line_2") == ("line", "2")


def test_an_all_uppercase_name_is_one_token() -> None:
    assert normalize_name("URL") == ("url",)


def test_a_run_of_uppercase_letters_is_not_split_from_the_word_after_it() -> None:
    assert normalize_name("HTTPServer") == ("httpserver",)
    assert normalize_name("parseHTTPServer") == ("parse", "httpserver")


def test_other_punctuation_neither_splits_nor_is_removed() -> None:
    assert normalize_name("$schema") == ("$schema",)
    assert normalize_name("@Type") == ("@type",)
    assert normalize_name("user.firstName") == ("user.first", "name")
    assert normalize_name("content type/sub:x") == ("content type/sub:x",)


@pytest.mark.parametrize("name", ["", "_", "-", "__--_-"])
def test_the_empty_string_and_separator_only_names_give_the_empty_tuple(name: str) -> None:
    assert normalize_name(name) == ()


def test_tokens_are_case_folded_not_merely_lowercased() -> None:
    assert normalize_name("STRASSE") == normalize_name("straße") == ("strasse",)


def test_non_ascii_letters_split_on_case_like_ascii_ones() -> None:
    assert normalize_name("étéÉcole") == ("été", "école")


def test_render_joins_tokens_with_underscores() -> None:
    assert render_normalized(("email", "address")) == "email_address"
    assert render_normalized(()) == ""


@pytest.mark.parametrize(
    "name",
    ["emailAddress", "EMAIL_ADDRESS", "address2Line", "HTTPServer", "$schema", "user.firstName", "--a__b-", "", "straßeName"],
)
def test_normalizing_the_rendered_tokens_gives_the_tokens_back(name: str) -> None:
    tokens = normalize_name(name)
    assert normalize_name(render_normalized(tokens)) == tokens


def test_rendering_round_trips_for_every_character_that_case_folding_changes() -> None:
    # Case-folding can turn a lowercase letter into a character that Python
    # calls uppercase (small Cherokee letters fold to the capitals); such a
    # token must not split when it is normalized a second time.
    for code in range(sys.maxunicode + 1):
        char = chr(code)
        if char.casefold() == char and not char.isupper():
            continue
        for name in ("a" + char, "1" + char + "a", char + "A"):
            tokens = normalize_name(name)
            assert normalize_name(render_normalized(tokens)) == tokens, hex(code)


@pytest.mark.parametrize(
    "name",
    ["emailAddress", "EMAIL_ADDRESS", "--a__b-", "$schema", "user.firstName", "a b\tC", "İstanbulŞehir", "x\U00010400y", "9Lives_2Go"],
)
def test_only_separators_are_removed_and_tokens_are_non_empty_and_folded(name: str) -> None:
    tokens = normalize_name(name)
    assert "".join(tokens) == name.replace("_", "").replace("-", "").casefold()
    assert all(token and token == token.casefold() for token in tokens)


def test_a_leading_digit_splits_only_before_an_uppercase_letter() -> None:
    assert normalize_name("2Go") == ("2", "go")
    assert normalize_name("2go") == ("2go",)


def test_astral_letters_split_on_case_like_ascii_ones() -> None:
    # Deseret: U+10400 is the capital of U+10428.
    assert normalize_name("a\U00010400b") == ("a", "\U00010428b")


def test_an_uppercase_character_that_case_folding_leaves_unchanged_does_not_split() -> None:
    # A Cherokee capital and a mathematical bold capital are their own
    # case-folded forms; splitting before them would not survive a second
    # normalization of the folded token.
    assert normalize_name("aᎠ") == ("aᎠ",)
    assert normalize_name("aꭰ") == ("aᎠ",)
    assert normalize_name("a\U0001d400") == ("a\U0001d400",)
