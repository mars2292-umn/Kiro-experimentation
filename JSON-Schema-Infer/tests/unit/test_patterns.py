"""The safe regex AST, its printer, and its normal form (Requirement 14.4, 14.5)."""

from __future__ import annotations

import re

import pytest
import regress

from jsinfer.values.patterns import (
    ALNUM,
    ALPHA,
    DIGIT,
    LOWER,
    NAMED_CLASSES,
    SYNTAX_CHARACTERS,
    UPPER,
    Alt,
    CharClass,
    Concat,
    Lit,
    Repeat,
    literal,
    normalize,
    print_pattern,
    repeat,
)

PREFIX = "^(?:"
SUFFIX = ")$(?!\\n)"


def body(ast) -> str:
    """The printed Pattern without its anchoring."""
    printed = print_pattern(ast)
    assert printed.startswith(PREFIX) and printed.endswith(SUFFIX)
    return printed[len(PREFIX) : -len(SUFFIX)]


def engines(pattern: str, string: str) -> tuple[bool, bool]:
    """The verdicts of Python ``re.search`` and of the ECMA-262 engine."""
    return re.search(pattern, string) is not None, regress.Regex(pattern).find(string) is not None


def assert_both(ast, string: str, expected: bool) -> None:
    assert engines(print_pattern(ast), string) == (expected, expected), (print_pattern(ast), string)


# --- literals ---------------------------------------------------------------


@pytest.mark.parametrize("char", list(SYNTAX_CHARACTERS))
def test_each_syntax_character_is_escaped_and_matches_only_itself(char: str) -> None:
    assert body(Lit(char)) == "\\" + char
    assert_both(Lit(char), char, True)
    assert_both(Lit(char), char + char, False)
    assert_both(Lit(char), "x", False)


def test_the_syntax_characters_are_the_ecma_ones_and_the_solidus() -> None:
    assert sorted(SYNTAX_CHARACTERS) == sorted("^$\\.*+?()[]{}|/")


@pytest.mark.parametrize("char", ["a", "-", " ", "#", "&", "~", "\n", "\t", "é", "\u2028", "😀"])
def test_other_characters_are_written_raw(char: str) -> None:
    assert body(Lit(char)) == char
    assert_both(Lit(char), char, True)


def test_literal_builds_a_concatenation_of_escaped_characters() -> None:
    assert body(literal("a.b/c")) == "a\\.b\\/c"
    assert_both(literal("a.b/c"), "a.b/c", True)
    assert_both(literal("a.b/c"), "axb/c", False)


# --- classes ----------------------------------------------------------------


def test_named_classes_print_as_the_five_ascii_classes() -> None:
    assert [body(c) for c in NAMED_CLASSES] == ["[0-9]", "[a-z]", "[A-Z]", "[A-Za-z]", "[0-9A-Za-z]"]
    assert NAMED_CLASSES == (DIGIT, LOWER, UPPER, ALPHA, ALNUM)


def test_class_members_are_sorted_and_merged_into_ranges() -> None:
    assert body(CharClass("c", "a", "b", "x")) == "[a-cx]"
    assert body(CharClass("b", "a")) == "[ab]"
    assert CharClass(("a", "m"), ("k", "z")) == LOWER
    assert CharClass(("a", "z"), ("A", "Z")) == ALPHA


def test_class_escapes_bracket_backslash_caret_and_hyphen_only() -> None:
    assert body(CharClass("]")) == "[\\]]"
    assert body(CharClass("\\")) == "[\\\\]"
    assert body(CharClass("^")) == "[\\^]"
    assert body(CharClass("-")) == "[\\-]"
    assert body(CharClass(".", "$", "*", "(")) == "[$(*.]"
    assert body(CharClass(("+", "-"))) == "[+-\\-]"


@pytest.mark.parametrize("char", ["]", "\\", "^", "-", ".", "$", "{", "|", "/"])
def test_a_class_of_one_punctuation_character_matches_only_it(char: str) -> None:
    cls = CharClass(char)
    assert_both(cls, char, True)
    assert_both(cls, "a", False)
    assert_both(cls, char + "\n", False)


def test_class_membership_overlap_and_union() -> None:
    assert DIGIT.contains("5") and not DIGIT.contains("a")
    assert LOWER.overlaps(ALPHA) and not LOWER.overlaps(UPPER)
    assert DIGIT.union(ALPHA) == ALNUM


# --- repetition -------------------------------------------------------------


def test_each_quantifier_form_is_printed() -> None:
    assert body(Repeat(DIGIT, 0, 1)) == "[0-9]?"
    assert body(Repeat(DIGIT, 0, None)) == "[0-9]*"
    assert body(Repeat(DIGIT, 1, None)) == "[0-9]+"
    assert body(Repeat(DIGIT, 3, 3)) == "[0-9]{3}"
    assert body(Repeat(DIGIT, 2, 5)) == "[0-9]{2,5}"


def test_a_repeated_astral_character_is_wrapped_in_a_group() -> None:
    ast = repeat(Lit("😀"), 2, 2)
    assert ast == Repeat(Concat((Lit("😀"),)), 2, 2)
    assert print_pattern(ast) == "^(?:(?:😀){2})$(?!\\n)"
    assert_both(ast, "😀😀", True)
    assert_both(ast, "😀", False)
    assert_both(ast, "😀😀😀", False)


def test_a_repeated_group_prints_its_alternatives_inside_the_group() -> None:
    ast = Repeat(Alt((literal("ab"), DIGIT)), 1, None)
    assert body(ast) == "(?:ab|[0-9])+"
    assert_both(ast, "ab7ab", True)
    assert_both(ast, "a7", False)


# --- anchoring --------------------------------------------------------------


def test_one_alternative_is_anchored_in_one_group() -> None:
    assert print_pattern(Repeat(DIGIT, 1, None)) == "^(?:[0-9]+)$(?!\\n)"


def test_several_alternatives_share_one_anchoring_group() -> None:
    ast = Alt((literal("ab"), Repeat(DIGIT, 2, 2), Lit("|")))
    assert print_pattern(ast) == "^(?:ab|[0-9]{2}|\\|)$(?!\\n)"
    for string, expected in [("ab", True), ("12", True), ("|", True), ("xab", False), ("123", False), ("ab12", False)]:
        assert_both(ast, string, expected)


def test_an_alternation_inside_a_concatenation_gets_its_own_group() -> None:
    ast = Concat((Lit("x"), Alt((Lit("a"), Lit("b"))), Lit("y")))
    assert body(ast) == "x(?:a|b)y"
    assert_both(ast, "xby", True)
    assert_both(ast, "xa", False)


def test_the_empty_concatenation_matches_only_the_empty_string() -> None:
    assert print_pattern(Concat(())) == "^(?:)$(?!\\n)"
    assert_both(Concat(()), "", True)
    assert_both(Concat(()), "\n", False)
    assert_both(Concat(()), "a", False)


@pytest.mark.parametrize(
    "ast",
    [
        Repeat(DIGIT, 1, None),
        Alt((literal("ab"), Repeat(LOWER, 0, None))),
        Concat((Repeat(UPPER, 1, 1), Lit("-"), Repeat(ALNUM, 2, 4))),
        repeat(Lit("é"), 0, 1),
        Concat(()),
    ],
)
@pytest.mark.parametrize("terminator", ["\n", "\r", "\u2028", "\r\n"])
def test_a_trailing_line_terminator_is_not_ignored(ast, terminator: str) -> None:
    string = next(s for s in ("7", "ab", "A-b2", "é", "") if re.fullmatch(body(ast), s))
    assert_both(ast, string, True)
    assert_both(ast, string + terminator, False)
    assert_both(ast, terminator + string, False)


@pytest.mark.parametrize(
    ("ast", "strings"),
    [
        (Concat((Repeat(DIGIT, 4, 4), Lit("-"), Repeat(DIGIT, 2, 2))), ["2024-01", "2024-01\n", "2024-1", "x2024-01", "٢٠٢٤-٠١"]),
        (Alt((Repeat(ALPHA, 1, None), Repeat(DIGIT, 1, 3))), ["abc", "12", "1234", "ab1", "abc\n", "é", ""]),
        (Concat((Lit("$"), Repeat(DIGIT, 1, None), Lit("."), Repeat(DIGIT, 2, 2))), ["$1.00", "$1x00", "$1.00\n", "1.00"]),
        (Concat((literal("id"), repeat(Lit("😀"), 0, None))), ["id", "id😀😀", "id\n", "ID"]),
        (Repeat(CharClass(" ", "-", "]", "^", "\\"), 0, None), ["", " -]^\\", "a", "\n", " \n"]),
    ],
)
def test_python_re_and_the_ecma_engine_agree_on_printed_patterns(ast, strings: list[str]) -> None:
    pattern = print_pattern(ast)
    verdicts = []
    for string in strings:
        python, ecma = engines(pattern, string)
        assert python == ecma, (pattern, string)
        assert python == (re.fullmatch(body(ast), string) is not None), (pattern, string)
        verdicts.append(python)
    assert True in verdicts and False in verdicts


def test_printed_patterns_hold_no_construct_outside_the_fragment() -> None:
    ast = Alt((Concat((literal("a.b"), Repeat(ALNUM, 1, None))), repeat(Lit("😀"), 2, 3), Repeat(Alt((DIGIT, Lit("d"))), 0, 1)))
    printed = print_pattern(ast)
    assert printed.count("(?!") == 1 and "(?=" not in printed and "(?<" not in printed
    assert re.compile(printed).groups == 0
    inside = printed[len(PREFIX) : -len(SUFFIX)]
    for shorthand in ("\\d", "\\w", "\\s", "\\p", "\\1", "(?i"):
        assert shorthand not in inside
    assert "." not in inside.replace("\\.", "")


# --- constructor refusals ---------------------------------------------------


@pytest.mark.parametrize("operand", [Lit("a"), Lit("😀"), Repeat(DIGIT, 1, 2)])
def test_repetition_of_anything_but_a_class_or_a_group_is_refused(operand) -> None:
    with pytest.raises(ValueError, match="class or a group"):
        Repeat(operand, 1, 2)


def test_repetition_with_m_above_n_is_refused() -> None:
    with pytest.raises(ValueError, match="m > n"):
        Repeat(DIGIT, 3, 2)


@pytest.mark.parametrize(("low", "high"), [(-1, 2), (0, -1), (1.0, 2), (True, 2)])
def test_repetition_bounds_must_be_non_negative_integers(low, high) -> None:
    with pytest.raises(ValueError, match="non-negative integers"):
        Repeat(DIGIT, low, high)


def test_unbounded_repetition_above_one_is_refused_because_the_fragment_has_no_open_brace_form() -> None:
    with pytest.raises(ValueError, match="unbounded"):
        Repeat(DIGIT, 2, None)


@pytest.mark.parametrize("member", ["é", "\u0080", ("a", "é"), "😀"])
def test_a_non_ascii_class_member_is_refused(member) -> None:
    with pytest.raises(ValueError, match="ASCII"):
        CharClass(member)


@pytest.mark.parametrize("members", [(), ("ab",), (("z", "a"),), (("a",),), (1,)])
def test_an_empty_or_malformed_class_is_refused(members) -> None:
    with pytest.raises(ValueError):
        CharClass(*members)


@pytest.mark.parametrize("char", ["", "ab"])
def test_a_literal_of_other_than_one_character_is_refused(char: str) -> None:
    with pytest.raises(ValueError):
        Lit(char)


def test_an_empty_alternation_and_non_node_children_are_refused() -> None:
    with pytest.raises(ValueError):
        Alt(())
    with pytest.raises(ValueError):
        Concat(("a",))  # type: ignore[arg-type]
    with pytest.raises(ValueError):
        Concat("ab")  # type: ignore[arg-type]


@pytest.mark.parametrize("children", [None, 5, Lit("a")])
@pytest.mark.parametrize("node_type", [Concat, Alt])
def test_children_that_are_not_a_sequence_are_refused_with_a_value_error(node_type, children) -> None:
    with pytest.raises(ValueError, match="sequence of nodes"):
        node_type(children)


@pytest.mark.parametrize("char", ["\ud800", "\udbff", "\udc00", "\udfff"])
def test_a_lone_surrogate_literal_is_refused(char: str) -> None:
    with pytest.raises(ValueError, match="surrogate"):
        Lit(char)


@pytest.mark.parametrize("char", ["\ud7ff", "\ue000", "\U0010ffff", "\x00"])
def test_the_scalar_values_next_to_the_surrogates_are_accepted_and_agree(char: str) -> None:
    assert body(Lit(char)) == char
    assert_both(Lit(char), char, True)
    assert_both(Lit(char), char + "\n", False)


def test_nodes_are_immutable_and_usable_as_keys() -> None:
    node = Repeat(DIGIT, 1, 2)
    with pytest.raises(AttributeError):
        node.min = 0  # type: ignore[misc]
    with pytest.raises(AttributeError):
        DIGIT.ranges = ()  # type: ignore[misc]
    assert {node: 1}[Repeat(CharClass(("0", "9")), 1, 2)] == 1
    assert Concat([Lit("a")]).parts == (Lit("a"),)  # type: ignore[arg-type]


# --- normalize --------------------------------------------------------------


def test_normalize_flattens_nested_concatenations_and_alternations() -> None:
    nested = Concat((Lit("a"), Concat((Lit("b"), Concat((Lit("c"),)))), Concat(())))
    assert normalize(nested) == literal("abc")
    alts = Alt((Lit("a"), Alt((Lit("b"), Alt((Lit("c"), Lit("a")))))))
    assert normalize(alts) == Alt((Lit("a"), Lit("b"), Lit("c")))
    assert normalize(Alt((Concat((Lit("a"),)),))) == Lit("a")


def test_normalize_adds_the_bounds_of_adjacent_atoms_of_one_class() -> None:
    assert normalize(Concat((DIGIT, DIGIT, DIGIT))) == Repeat(DIGIT, 3, 3)
    assert normalize(Concat((Repeat(DIGIT, 1, 2), Repeat(DIGIT, 0, 3)))) == Repeat(DIGIT, 1, 5)
    assert normalize(Concat((Repeat(DIGIT, 0, 1), Repeat(DIGIT, 1, None)))) == Repeat(DIGIT, 1, None)
    assert normalize(Concat((Repeat(DIGIT, 0, 1), Repeat(DIGIT, 0, 0)))) == Repeat(DIGIT, 0, 1)


def test_normalize_merges_overlapping_classes_into_their_union() -> None:
    assert normalize(Concat((Repeat(LOWER, 1, None), Repeat(ALPHA, 0, 2)))) == Repeat(ALPHA, 1, None)
    assert normalize(Concat((Repeat(DIGIT, 2, 2), Repeat(LOWER, 1, 1)))) == Concat((Repeat(DIGIT, 2, 2), LOWER))


def test_normalize_keeps_merging_when_a_union_reaches_back_to_an_earlier_atom() -> None:
    ast = Concat((CharClass("a"), CharClass("b"), CharClass("a", "b")))
    assert normalize(ast) == Repeat(CharClass("a", "b"), 3, 3)


def test_normalize_does_not_merge_across_a_literal_or_merge_plain_literals() -> None:
    ast = Concat((Repeat(DIGIT, 1, None), Lit("-"), Repeat(DIGIT, 1, None)))
    assert normalize(ast) == ast
    assert normalize(Concat((Lit("a"), Repeat(LOWER, 1, None)))) == Concat((Lit("a"), Repeat(LOWER, 1, None)))
    assert normalize(literal("aa")) == literal("aa")


def test_normalize_merges_repeated_literals_with_themselves_and_with_a_class_holding_them() -> None:
    smile = repeat(Lit("😀"), 1, 2)
    assert normalize(Concat((smile, smile))) == repeat(Lit("😀"), 2, 4)
    assert normalize(Concat((repeat(Lit("a"), 0, 1), Repeat(LOWER, 1, None)))) == Repeat(LOWER, 1, None)
    assert normalize(Concat((repeat(Lit("a"), 0, 1), Repeat(DIGIT, 1, None)))) == Concat(
        (repeat(Lit("a"), 0, 1), Repeat(DIGIT, 1, None))
    )


def test_normalize_writes_an_unbounded_run_above_one_as_exact_count_then_star() -> None:
    merged = normalize(Concat((Repeat(DIGIT, 2, 2), Repeat(DIGIT, 1, None))))
    assert merged == Concat((Repeat(DIGIT, 3, 3), Repeat(DIGIT, 0, None)))
    assert body(merged) == "[0-9]{3}[0-9]*"
    assert normalize(merged) == merged


@pytest.mark.parametrize("empty", [Concat(()), Concat((Concat(()),)), Alt((Concat(()),)), Concat((Alt((Concat((Concat(()),)),)),))], ids=repr)
def test_a_repetition_of_the_empty_group_is_refused(empty) -> None:
    # jsonschema-rs does not compile ``(?:)*``, so it is not in the Pattern_Fragment.
    for low, high in [(0, None), (1, None), (0, 1), (2, 2), (0, 3)]:
        with pytest.raises(ValueError, match="empty group"):
            Repeat(empty, low, high)
    # A group with an empty alternative holds something: every engine takes ``(?:|)*``.
    assert_both(Repeat(Alt((Concat(()), Concat(()))), 0, None), "", True)
    assert_both(Repeat(Alt((Concat(()), Lit("a"))), 0, 2), "aa", True)


def test_normalize_unwraps_trivial_repetitions_and_groups() -> None:
    assert normalize(Repeat(DIGIT, 1, 1)) == DIGIT
    assert normalize(Repeat(DIGIT, 0, 0)) == Concat(())
    assert normalize(Repeat(Concat((DIGIT,)), 2, 3)) == Repeat(DIGIT, 2, 3)
    assert normalize(Repeat(Concat((Lit("a"),)), 2, 3)) == Repeat(Concat((Lit("a"),)), 2, 3)
    assert normalize(Repeat(Concat((Lit("a"), Concat((Lit("b"),)))), 0, 1)) == Repeat(literal("ab"), 0, 1)
    assert normalize(Repeat(Alt((Concat(()), Concat(()))), 0, None)) == Concat(())
    assert normalize(Repeat(Concat((Repeat(DIGIT, 1, 2),)), 2, 2)) == Repeat(Concat((Repeat(DIGIT, 1, 2),)), 2, 2)


@pytest.mark.parametrize(
    "ast",
    [
        Concat((Lit("a"), Concat((DIGIT, Repeat(ALNUM, 0, 2), Alt((Lit("x"), Alt((Lit("y"), Lit("x"))))))))),
        Alt((Concat((Repeat(LOWER, 2, 2), Repeat(LOWER, 1, None))), Repeat(Alt((DIGIT,)), 1, 1))),
        Repeat(Concat((CharClass("a"), CharClass("b"), CharClass("a", "b"))), 0, None),
    ],
)
def test_normalize_is_idempotent_and_never_removes_a_string(ast) -> None:
    assert normalize(ast) != ast
    normal = normalize(ast)
    assert normalize(normal) == normal
    for string in ["", "a", "a1", "a1x", "a12y", "abc", "abcd", "7", "aba", "abbbab", "ab"]:
        if re.fullmatch(body(ast), string):
            assert re.fullmatch(body(normal), string), (body(ast), body(normal), string)


def test_an_opening_bracket_inside_a_class_is_escaped() -> None:
    # Unescaped it is valid but makes Python's `re` warn about a possible nested set.
    printed = print_pattern(CharClass("[", "a"))
    assert "[\\[a]" in printed
    assert re.search(printed, "[") and re.search(printed, "a") and not re.search(printed, "b")
