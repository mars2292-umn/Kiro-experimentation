"""Matching a string against the safe regex AST and its decomposition (Requirements 14.4, 19.1)."""

from __future__ import annotations

import dataclasses
import re

import pytest

from jsinfer.values.patterns import (
    MAX_REPEAT_COUNT,
    ALNUM,
    ALPHA,
    DIGIT,
    LOWER,
    UPPER,
    Alt,
    CharClass,
    Concat,
    Decomposition,
    Lit,
    Repeat,
    alternatives,
    literal,
    match,
    parse_pattern,
    print_pattern,
    repeat,
    tokens,
)

STRINGS = [
    "",
    "\n",
    "a",
    "ab",
    "abc",
    "abab",
    "ab7ab",
    "aaaa",
    "b",
    "7",
    "42",
    "123",
    "1234",
    "2024-01",
    "2024-01\n",
    "\n2024-01",
    "2024-1",
    "A-b2",
    "A-b2é",
    "$1.00",
    "$1x00",
    "id",
    "id😀😀",
    "😀",
    "😀😀",
    "😀😀😀",
    "é",
    "٢٠٢٤-٠١",
    "abc\n",
    "abc\r",
    "abc ",
    "a\nb",
    " -]^\\",
    "|",
    "xay",
    "xy",
    "abcabc",
    "aab",
]

PATTERNS = [
    Concat(()),
    Lit("a"),
    Lit("\n"),
    DIGIT,
    literal("abc"),
    Repeat(DIGIT, 1, None),
    Repeat(DIGIT, 0, None),
    Repeat(DIGIT, 2, 3),
    Repeat(DIGIT, 0, 0),
    Concat((Repeat(DIGIT, 4, 4), Lit("-"), Repeat(DIGIT, 2, 2))),
    Concat((UPPER, Lit("-"), Repeat(ALNUM, 2, 4), repeat(Lit("é"), 0, 1))),
    Concat((Lit("$"), Repeat(DIGIT, 1, None), Lit("."), Repeat(DIGIT, 2, 2))),
    Concat((literal("id"), repeat(Lit("😀"), 0, None))),
    repeat(Lit("😀"), 2, 2),
    Repeat(CharClass(" ", "-", "]", "^", "\\"), 0, None),
    Alt((literal("ab"), Repeat(DIGIT, 2, 2), Lit("|"))),
    Alt((Repeat(ALPHA, 1, None), Repeat(DIGIT, 1, 3))),
    Alt((Concat(()), Lit("a"))),
    Concat((Lit("x"), Alt((Lit("a"), Concat(()))), Lit("y"))),
    Repeat(Alt((literal("ab"), DIGIT)), 1, None),
    Repeat(literal("ab"), 0, 1),
    Repeat(literal("abc"), 2, 2),
    Concat((Repeat(LOWER, 0, None), Repeat(LOWER, 1, 2), Lit("b"))),
    Concat((Repeat(Alt((Lit("a"), literal("aa"))), 0, None), Lit("b"))),
    Repeat(Concat((Repeat(Concat((Repeat(Concat((Lit("a"),)), 0, None),)), 0, None),)), 0, None),
    Repeat(Concat((Repeat(LOWER, 0, 1), Repeat(DIGIT, 0, 1))), 3, 5),
    Repeat(Alt((Concat(()), Lit("a"))), 2, 3),
    Concat((Repeat(LOWER, 1, None), Lit("\n"), Repeat(LOWER, 0, None))),
]


@pytest.mark.parametrize("node", PATTERNS, ids=print_pattern)
def test_the_verdict_agrees_with_python_re_search_on_the_printed_pattern(node) -> None:
    printed = print_pattern(node)
    for string in STRINGS:
        expected = re.search(printed, string) is not None
        assert (match(node, string) is not None) == expected, (printed, string)


def test_every_pattern_of_the_comparison_both_accepts_and_refuses_some_string() -> None:
    for node in PATTERNS:
        verdicts = [match(node, string) is not None for string in STRINGS]
        assert True in verdicts and False in verdicts, print_pattern(node)


@pytest.mark.parametrize("node", PATTERNS, ids=print_pattern)
def test_the_runs_split_the_string_into_pieces_each_token_matches(node) -> None:
    for string in STRINGS:
        found = match(node, string)
        if found is None:
            continue
        parts = tokens(alternatives(node)[found.alternative])
        assert len(found.runs) == len(parts)
        assert sum(found.runs) == len(string)
        position = 0
        for part, run in zip(parts, found.runs, strict=True):
            piece = string[position : position + run]
            assert match(part, piece) is not None, (print_pattern(node), string, piece)
            assert re.search(print_pattern(part), piece), (print_pattern(node), string, piece)
            position += run


def test_a_trailing_newline_is_part_of_the_string() -> None:
    date = Concat((Repeat(DIGIT, 4, 4), Lit("-"), Repeat(DIGIT, 2, 2)))
    assert match(date, "2024-01") == Decomposition(0, (4, 1, 2))
    assert match(date, "2024-01\n") is None
    assert match(date, "\n2024-01") is None
    assert match(Repeat(LOWER, 1, None), "abc\n") is None
    assert match(Concat(()), "\n") is None
    assert match(Concat((Repeat(LOWER, 1, None), Lit("\n"))), "abc\n") == Decomposition(0, (3, 1))


def test_the_empty_string() -> None:
    assert match(Concat(()), "") == Decomposition(0, ())
    assert match(Concat(()), "a") is None
    assert match(Repeat(DIGIT, 0, None), "") == Decomposition(0, (0,))
    assert match(Repeat(DIGIT, 1, None), "") is None
    assert match(Lit("a"), "") is None
    assert match(Alt((Lit("a"), Concat(()))), "") == Decomposition(1, ())
    assert match(Concat((Repeat(DIGIT, 0, 1), repeat(Lit("x"), 0, 2))), "") == Decomposition(0, (0, 0))


def test_an_astral_character_is_one_code_point() -> None:
    assert match(Lit("😀"), "😀") == Decomposition(0, (1,))
    assert match(repeat(Lit("😀"), 2, 2), "😀😀") == Decomposition(0, (2,))
    assert match(repeat(Lit("😀"), 2, 2), "😀") is None
    assert match(repeat(Lit("😀"), 2, 2), "😀😀😀") is None
    assert match(Concat((literal("id"), repeat(Lit("😀"), 0, None))), "id😀😀😀") == Decomposition(0, (1, 1, 3))
    # Half of the character's UTF-16 form is not the character.
    assert match(Lit("😀"), "\ud83d") is None
    assert match(Repeat(ALNUM, 0, None), "é") is None


def test_the_first_matching_alternative_in_printed_order_is_reported() -> None:
    overlapping = Alt((Repeat(ALPHA, 1, None), Repeat(LOWER, 1, None), Repeat(ALNUM, 1, None), literal("abc")))
    assert match(overlapping, "abc") == Decomposition(0, (3,))
    assert match(overlapping, "ab1") == Decomposition(2, (3,))
    reordered = Alt((literal("abc"), Repeat(LOWER, 1, None), Repeat(ALPHA, 1, None)))
    assert match(reordered, "abc") == Decomposition(0, (1, 1, 1))
    assert match(reordered, "abd") == Decomposition(1, (3,))
    assert match(reordered, "abD") == Decomposition(2, (3,))
    assert match(reordered, "ab1") is None


def test_alternative_indices_count_the_printed_alternatives_of_a_nested_alternation() -> None:
    nested = Alt((Alt((Lit("a"), Lit("b"))), Lit("c")))
    assert print_pattern(nested) == "^(?:a|b|c)$(?!\\n)"
    assert alternatives(nested) == (Lit("a"), Lit("b"), Lit("c"))
    assert [match(nested, s) for s in "abc"] == [Decomposition(0, (1,)), Decomposition(1, (1,)), Decomposition(2, (1,))]
    # An alternation inside a concatenation is one token of one alternative.
    grouped = Concat((Lit("x"), Alt((literal("ab"), Lit("c")))))
    assert alternatives(grouped) == (grouped,)
    assert match(grouped, "xab") == Decomposition(0, (1, 2))


def test_tokens_are_the_printed_parts_with_nested_concatenations_flattened() -> None:
    node = Concat((Lit("a"), Concat((DIGIT, Concat((Repeat(LOWER, 1, 2),)))), Alt((Lit("x"), Lit("y")))))
    assert tokens(node) == (Lit("a"), DIGIT, Repeat(LOWER, 1, 2), Alt((Lit("x"), Lit("y"))))
    assert tokens(DIGIT) == (DIGIT,)
    assert tokens(Concat(())) == ()
    assert match(node, "a7bcy") == Decomposition(0, (1, 1, 2, 1))


def test_among_several_splits_each_token_takes_the_longest_run_that_lets_the_rest_match() -> None:
    two = Concat((Repeat(LOWER, 0, None), Repeat(LOWER, 0, None)))
    assert match(two, "abcd") == Decomposition(0, (4, 0))
    assert match(Concat((Repeat(LOWER, 0, None), Repeat(LOWER, 2, 3))), "abcde") == Decomposition(0, (3, 2))
    assert match(Concat((Repeat(LOWER, 1, 2), Repeat(LOWER, 1, None), Lit("z"))), "abcz") == Decomposition(0, (2, 1, 1))
    assert match(Concat((Repeat(ALNUM, 0, None), Repeat(DIGIT, 2, 2), Repeat(ALNUM, 0, None))), "a12b34") == Decomposition(
        0, (4, 2, 0)
    )
    # The order of the options inside a group does not change the split.
    for group in (Alt((Lit("a"), literal("aa"))), Alt((literal("aa"), Lit("a")))):
        assert match(Concat((Repeat(group, 0, 1), Repeat(LOWER, 0, None))), "aaa") == Decomposition(0, (2, 1))


def test_a_decomposition_is_a_small_immutable_value() -> None:
    found = match(Repeat(DIGIT, 1, None), "42")
    assert found == Decomposition(alternative=0, runs=(2,))
    assert [field.name for field in dataclasses.fields(Decomposition)] == ["alternative", "runs"]
    with pytest.raises(AttributeError):
        found.alternative = 1  # type: ignore[misc, union-attr]
    assert {found: "x"}[Decomposition(0, (2,))] == "x"


def test_repetition_bounds_are_enforced() -> None:
    bounded = Repeat(DIGIT, 2, 3)
    assert [match(bounded, "1" * k) is not None for k in range(5)] == [False, False, True, True, False]
    group = Repeat(literal("ab"), 2, 3)
    assert [match(group, "ab" * k) is not None for k in range(5)] == [False, False, True, True, False]
    assert match(group, "abab") == Decomposition(0, (4,))
    assert match(Repeat(literal("ab"), 0, 0), "") == Decomposition(0, (0,))
    assert match(Repeat(literal("ab"), 0, 0), "ab") is None
    # A minimum can be met with empty rounds only when the operand can be empty.
    assert match(Repeat(Alt((Concat(()), Lit("a"))), 3, 3), "a") == Decomposition(0, (1,))
    assert match(Repeat(Alt((Lit("b"), Lit("a"))), 3, 3), "a") is None


def test_nested_repetitions_with_zero_lower_bounds_terminate() -> None:
    star3 = Repeat(Concat((Repeat(Concat((Repeat(Concat((Lit("a"),)), 0, None),)), 0, None),)), 0, None)
    assert print_pattern(star3) == "^(?:(?:(?:(?:a)*)*)*)$(?!\\n)"
    assert match(star3, "") == Decomposition(0, (0,))
    assert match(star3, "a" * 200) == Decomposition(0, (200,))
    assert match(star3, "a" * 200 + "b") is None
    empty_rounds = Repeat(Concat((Repeat(Alt((Concat(()), Concat(()))), 0, None), Repeat(Alt((Concat(()), Lit("a"))), 0, None))), 1, None)
    assert match(empty_rounds, "aaa") == Decomposition(0, (3,))
    assert match(empty_rounds, "aab") is None


def test_the_largest_count_on_an_operand_that_can_be_empty_terminates() -> None:
    top = str(MAX_REPEAT_COUNT)
    node = parse_pattern("^(?:(?:(?:a|)*){0," + top + "}(?:|b){7," + top + "}[0-9]{0," + top + "})$(?!\\n)")
    assert node is not None
    assert match(node, "a" * 30 + "bbb" + "12") == Decomposition(0, (30, 3, 2))
    assert match(node, "a" * 30 + "bbb" + "12a") is None


def test_patterns_that_make_a_backtracking_matcher_exponential_are_decided() -> None:
    # (?:[a-z]+)+ followed by a character the string lacks: 2^n splits for a backtracker.
    nested = Concat((Repeat(Concat((Repeat(LOWER, 1, None),)), 1, None), Lit("!")))
    assert match(nested, "a" * 400) is None
    assert match(nested, "a" * 400 + "!") == Decomposition(0, (400, 1))
    # Bounded class repetitions next to each other, as induction writes before normalizing.
    chain = Concat(tuple(Repeat(ALNUM, 0, 40) for _ in range(30)) + (Lit("#"),))
    assert match(chain, "a1" * 300) is None
    assert match(chain, "a1" * 300 + "#") == Decomposition(0, (40,) * 15 + (0,) * 15 + (1,))
    doubled = Repeat(Alt((Lit("a"), literal("aa"))), 0, None)
    assert match(Concat((doubled, Lit("b"))), "a" * 300) is None


def test_the_same_node_object_used_twice_is_matched_at_both_places() -> None:
    word = Repeat(LOWER, 1, 3)
    pair = Concat((word, Lit("-"), word))
    assert match(pair, "ab-cde") == Decomposition(0, (2, 1, 3))
    assert match(pair, "ab-cdef") is None
    assert match(Repeat(Concat((word, DIGIT)), 2, 2), "a1bcd2") == Decomposition(0, (6,))


def test_parsed_text_and_the_built_ast_are_matched_alike() -> None:
    built = Alt((Concat((Repeat(UPPER, 1, 1), Lit("-"), Repeat(ALNUM, 2, 4))), Repeat(DIGIT, 1, None)))
    parsed = parse_pattern(print_pattern(built))
    assert parsed is not None
    for string in ["A-b2", "A-b", "77", "A-b2c3x", ""]:
        assert match(parsed, string) == match(built, string)
    assert match(built, "A-b2") == Decomposition(0, (1, 1, 2))
    assert match(built, "77") == Decomposition(1, (2,))
