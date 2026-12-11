"""Parsing printed Patterns back into the safe regex AST (Requirement 14.5)."""

from __future__ import annotations

import ast as python_ast
import re
from pathlib import Path

import pytest

from jsinfer.values import patterns
from jsinfer.values.patterns import (
    MAX_GROUP_DEPTH,
    ALNUM,
    ALPHA,
    DIGIT,
    LOWER,
    MAX_REPEAT_COUNT,
    SYNTAX_CHARACTERS,
    UPPER,
    Alt,
    CharClass,
    Concat,
    Lit,
    Repeat,
    in_fragment,
    literal,
    normalize,
    parse_pattern,
    print_pattern,
    repeat,
)


def anchored(body: str) -> str:
    return "^(?:" + body + ")$(?!\\n)"


NORMALIZED = [
    Lit("a"),
    Lit("😀"),
    Lit("\n"),
    Lit("/"),
    DIGIT,
    ALNUM,
    CharClass("[", "]", "\\", "^", "-"),
    CharClass("a", "b"),
    CharClass(("+", "-")),
    CharClass(" ", "&", "|", "~"),
    Concat(()),
    literal("a.b/c"),
    literal(SYNTAX_CHARACTERS),
    literal("-&~, é "),
    Repeat(DIGIT, 0, 1),
    Repeat(DIGIT, 0, None),
    Repeat(DIGIT, 1, None),
    Repeat(DIGIT, 3, 3),
    Repeat(DIGIT, 2, 5),
    repeat(Lit("😀"), 2, 2),
    repeat(Lit("."), 0, None),
    Repeat(literal("ab"), 0, 1),
    Repeat(Concat((Repeat(DIGIT, 1, 2),)), 2, 2),
    Repeat(Alt((literal("ab"), DIGIT)), 1, None),
    Repeat(Alt((Concat(()), Lit("a"))), 0, 3),
    Repeat(Concat((Alt((Lit("a"), Lit("b"))), Lit("c"))), 2, 4),
    Alt((Concat(()), Lit("a"))),
    Alt((Lit("a"), Concat(()))),
    Alt((literal("ab"), Repeat(DIGIT, 2, 2), Lit("|"))),
    Concat((Lit("x"), Alt((Lit("a"), Lit("b"))), Lit("y"))),
    Concat((Repeat(DIGIT, 4, 4), Lit("-"), Repeat(DIGIT, 2, 2))),
    Concat((Repeat(DIGIT, 3, 3), Repeat(DIGIT, 0, None))),
    Concat((UPPER, Lit("-"), Repeat(ALNUM, 2, 4), repeat(Lit("é"), 0, 1))),
    Alt((Concat((Repeat(ALPHA, 1, None), Lit("$"))), Repeat(Alt((Repeat(LOWER, 1, 3), Lit("{"))), 0, None))),
    Repeat(Concat((Repeat(Concat((Repeat(Concat((Lit("a"),)), 0, None),)), 0, None),)), 0, None),
]


@pytest.mark.parametrize("node", NORMALIZED, ids=print_pattern)
def test_parsing_a_printed_normalized_ast_gives_the_ast_back(node) -> None:
    assert normalize(node) == node
    assert parse_pattern(print_pattern(node)) == node
    assert in_fragment(print_pattern(node))


def test_printed_asts_that_are_not_normalized_but_keep_their_shape_in_print_also_round_trip() -> None:
    for node in [Repeat(DIGIT, 0, 0), Repeat(DIGIT, 1, 1), Repeat(Concat((DIGIT,)), 2, 3), Concat((DIGIT, DIGIT))]:
        assert normalize(node) != node
        assert parse_pattern(print_pattern(node)) == node


def test_the_structural_spellings_of_the_printer_parse_to_their_nodes() -> None:
    assert parse_pattern("^(?:)$(?!\\n)") == Concat(())
    assert parse_pattern("^(?:|a)$(?!\\n)") == Alt((Concat(()), Lit("a")))
    assert parse_pattern("^(?:(?:c){2,3})$(?!\\n)") == Repeat(Concat((Lit("c"),)), 2, 3)
    assert parse_pattern("^(?:(?:|)*)$(?!\\n)") == Repeat(Alt((Concat(()), Concat(()))), 0, None)
    # A quantifier on the empty group is outside the fragment: jsonschema-rs does not compile it.
    for body in ["(?:)*", "(?:)?", "(?:){2}", "(?:(?:))+", "a(?:(?:)(?:)){0,3}", "(?:(?:)*a)*"]:
        assert parse_pattern(f"^(?:{body})$(?!\\n)") is None, body
    assert parse_pattern("^(?:x(?:a|b)y)$(?!\\n)") == Concat((Lit("x"), Alt((Lit("a"), Lit("b"))), Lit("y")))
    assert parse_pattern("^(?:(?:a|b)+)$(?!\\n)") == Repeat(Alt((Lit("a"), Lit("b"))), 1, None)
    assert parse_pattern("^(?:(?:(?:a|b))+)$(?!\\n)") == Repeat(Concat((Alt((Lit("a"), Lit("b"))),)), 1, None)


@pytest.mark.parametrize(
    ("body", "expected"),
    [
        ("a/b", literal("a/b")),
        ("[ba]", CharClass("a", "b")),
        ("[a-b]", CharClass("a", "b")),
        ("[z0-9a-yA-Z]", ALNUM),
        ("[a-ac-c]", CharClass("a", "c")),
        ("[\\.\\$\\/\\(]", CharClass(".", "$", "/", "(")),
        ("[.$/(]", CharClass(".", "$", "/", "(")),
        ("[-a]", CharClass("-", "a")),
        ("[a-]", CharClass("-", "a")),
        ("[-]", CharClass("-")),
        ("[a^]", CharClass("a", "^")),
        ("[\\+-\\-]", CharClass(("+", "-"))),
        ("[0-9]{02,005}", Repeat(DIGIT, 2, 5)),
        ("[0-9]{3,3}", Repeat(DIGIT, 3, 3)),
        ("[0-9]{0,1}", Repeat(DIGIT, 0, 1)),
        ("(?:[0-9]){2}", Repeat(Concat((DIGIT,)), 2, 2)),
        ("a(?:bc)d", Concat((Lit("a"), literal("bc"), Lit("d")))),
        ("(?:a)", Lit("a")),
        ("(?:(?:a|b))", Alt((Lit("a"), Lit("b")))),
        ("a|(?:b|c)", Alt((Lit("a"), Alt((Lit("b"), Lit("c")))))),
        ("(?:)", Concat(())),
    ],
)
def test_another_spelling_of_a_fragment_pattern_parses_to_the_ast_it_denotes(body: str, expected) -> None:
    source = anchored(body)
    parsed = parse_pattern(source)
    assert parsed == expected
    # The text and the AST's own printed form accept the same strings.
    reprinted = print_pattern(parsed)
    for string in ["", "a", "b", "c", "a/b", "abcd", "-", "^", ".", "$", "/", "(", "+", ",", "7", "77", "777", "77777", "z", "Q"]:
        assert (re.search(source, string) is None) == (re.search(reprinted, string) is None), (source, string)


@pytest.mark.parametrize(
    ("source", "construct"),
    [
        ("", "no anchoring"),
        ("abc", "no anchoring"),
        ("^abc$", "anchors without the group and the lookahead"),
        ("^(?:abc)$", "no closing lookahead"),
        ("(?:abc)$(?!\\n)", "no start anchor"),
        ("^(?:abc)(?!\\n)", "no end anchor"),
        ("^(abc)$(?!\\n)", "anchoring with a capturing group"),
        ("\\A(?:abc)\\Z", "other anchors"),
        ("^(?:abc)$(?!\n)", "a raw newline in the lookahead"),
        ("^(?:abc)$(?!\\n) ", "text after the anchoring"),
        (" ^(?:abc)$(?!\\n)", "text before the anchoring"),
        ("^(?:$(?!\\n)", "body group never closed before the end anchor"),
        ("^(?:)$(?!\\n", "lookahead never closed"),
        (anchored("a)|(?:b"), "anchors that bind to one alternative only"),
        (anchored("(a)"), "capturing group"),
        (anchored("(?P<x>a)"), "named group"),
        (anchored("(?<x>a)"), "named group"),
        (anchored("a."), "dot"),
        (anchored("\\d"), "shorthand class"),
        (anchored("\\w+"), "shorthand class"),
        (anchored("\\s"), "shorthand class"),
        (anchored("[\\d]"), "shorthand class in a class"),
        (anchored("\\p{L}"), "Unicode property class"),
        (anchored("(?i)a"), "flag"),
        (anchored("(?i:a)"), "flag group"),
        (anchored("a(?=b)"), "lookahead"),
        (anchored("a(?!b)"), "negative lookahead"),
        (anchored("(?<=a)b"), "lookbehind"),
        (anchored("(?<!a)b"), "negative lookbehind"),
        (anchored("(?:a)\\1"), "backreference"),
        (anchored("[é]"), "non-ASCII class member"),
        (anchored("[a-é]"), "non-ASCII range end"),
        (anchored("[\u0080]"), "non-ASCII class member"),
        (anchored("a+"), "repetition on a bare literal"),
        (anchored("a?"), "repetition on a bare literal"),
        (anchored("ab*"), "repetition on a bare literal"),
        (anchored("a{2}"), "repetition on a bare literal"),
        (anchored("\\.{2,3}"), "repetition on an escaped literal"),
        (anchored("😀{2}"), "repetition on an astral literal"),
        (anchored("[0-9]{2,}"), "open repetition"),
        (anchored("[0-9]{,2}"), "repetition without a minimum"),
        (anchored("[0-9]{3,2}"), "repetition with m above n"),
        (anchored("[0-9]{}"), "empty repetition"),
        (anchored("[0-9]{ 2}"), "space in a repetition"),
        (anchored("[0-9]{2"), "unclosed repetition"),
        (anchored("[0-9]{٢}"), "non-ASCII digit in a repetition"),
        (anchored("[0-9]{1,2,3}"), "three counts"),
        (anchored("[0-9]{-1}"), "negative count"),
        (anchored("[0-9]{" + str(MAX_REPEAT_COUNT + 1) + "}"), "count above what Python re compiles"),
        (anchored("[0-9]{" + "9" * 5000 + "}"), "count too long to convert"),
        (anchored("[0-9]+?"), "lazy quantifier"),
        (anchored("[0-9]*+"), "possessive quantifier"),
        (anchored("[0-9]{2}{3}"), "quantifier on a quantifier"),
        (anchored("+"), "quantifier on nothing"),
        (anchored("(?:+)"), "quantifier on nothing in a group"),
        (anchored("a|*"), "quantifier on nothing after a bar"),
        (anchored("[^a]"), "negated class"),
        (anchored("[]"), "empty class"),
        (anchored("[a"), "unclosed class"),
        (anchored("[z-a]"), "reversed range"),
        (anchored("[a[b]"), "raw opening bracket in a class"),
        (anchored("[[:alpha:]]"), "POSIX class"),
        (anchored("[a&&b]"), "set intersection spelling"),
        (anchored("[a--b]"), "set difference spelling"),
        (anchored("[a-b-c]"), "hyphen after a range"),
        (anchored("[--a]"), "raw hyphen as a range start"),
        (anchored("[+--]"), "raw hyphen as a range end"),
        (anchored("[ --b]"), "raw hyphen as a range end before another member"),
        (anchored("[\\n]"), "control escape in a class"),
        (anchored("[\\a]"), "letter escape in a class"),
        (anchored("a]"), "raw closing bracket"),
        (anchored("a{"), "raw opening brace"),
        (anchored("a}"), "raw closing brace"),
        (anchored("a^b"), "inner start anchor"),
        (anchored("a$"), "inner end anchor"),
        (anchored("a\\b"), "word boundary"),
        (anchored("\\n"), "control escape"),
        (anchored("\\x41"), "hex escape"),
        (anchored("\\u0041"), "unicode escape"),
        (anchored("\\-"), "escape of a character that is not a syntax character"),
        (anchored("a\\"), "backslash that escapes the closing parenthesis"),
        (anchored("(?:a"), "unclosed group"),
        (anchored("a)"), "unopened group"),
        (anchored("(?#c)a"), "comment group"),
        (anchored("(?>a)"), "atomic group"),
        (anchored("\ud800"), "lone surrogate literal"),
        (anchored("\udfff"), "lone surrogate literal"),
    ],
)
def test_a_string_outside_the_fragment_is_refused(source: str, construct: str) -> None:
    assert parse_pattern(source) is None, construct
    assert in_fragment(source) is False


def test_a_count_above_the_fragment_limit_is_refused() -> None:
    assert MAX_REPEAT_COUNT == 1000
    top = anchored("[0-9]{" + str(MAX_REPEAT_COUNT) + "}")
    assert parse_pattern(top) == Repeat(DIGIT, MAX_REPEAT_COUNT, MAX_REPEAT_COUNT)
    assert parse_pattern(anchored("[0-9]{0," + str(MAX_REPEAT_COUNT) + "}")) == Repeat(DIGIT, 0, MAX_REPEAT_COUNT)
    # One more is a Pattern Python still compiles, but it is outside the fragment.
    over = anchored("[0-9]{" + str(MAX_REPEAT_COUNT + 1) + "}")
    re.compile(over)
    assert parse_pattern(over) is None and not in_fragment(over)
    assert parse_pattern(anchored("[0-9]{1," + str(MAX_REPEAT_COUNT + 1) + "}")) is None
    assert parse_pattern(anchored("[0-9]{" + "9" * 400 + "}")) is None


def test_every_accepted_non_printer_spelling_compiles_in_python_without_a_warning() -> None:
    # The test command turns FutureWarning into an error, so a class spelling
    # that Python reserves for set operations would fail here.
    for body in ["[-a]", "[a-]", "[&a&]", "[|~&]", "[a^]", "[\\[\\]]", "a/b", "[0-9]{007}"]:
        assert in_fragment(anchored(body)), body
        re.compile(anchored(body))


def test_parsing_never_raises_on_cuts_and_splices_of_printed_patterns() -> None:
    sources = [print_pattern(node) for node in NORMALIZED]
    extras = ["\\", "(", ")", "[", "]", "{", "}", "|", "?", "(?:", "{1,", "\ud800", "\x00", "é", "-", "^", "9" * 30]
    seen_none = seen_ast = 0
    for source in sources:
        for cut in range(len(source) + 1):
            for candidate in [source[:cut], source[cut:], *(source[:cut] + extra + source[cut:] for extra in extras)]:
                result = parse_pattern(candidate)
                assert result is None or parse_pattern(print_pattern(result)) is not None
                seen_none += result is None
                seen_ast += result is not None
    assert seen_none and seen_ast


@pytest.mark.parametrize("value", [None, 5, b"^(?:a)$(?!\\n)", ["^(?:a)$(?!\\n)"]])
def test_a_value_that_is_not_a_string_is_refused_without_raising(value) -> None:
    assert parse_pattern(value) is None  # type: ignore[arg-type]
    assert in_fragment(value) is False  # type: ignore[arg-type]


def test_groups_nested_deeper_than_the_fragment_limit_are_refused() -> None:
    assert MAX_GROUP_DEPTH == 32
    depth = MAX_GROUP_DEPTH
    assert parse_pattern(anchored("(?:" * depth + "a" + ")" * depth)) == Lit("a")
    repeated = parse_pattern(anchored("(?:" * depth + "a" + ")?" * depth))
    levels = 0
    while isinstance(repeated, Repeat):
        assert (repeated.min, repeated.max) == (0, 1)
        (repeated,) = repeated.inner.parts  # type: ignore[union-attr]
        levels += 1
    assert levels == depth and repeated == Lit("a")
    assert parse_pattern(anchored("(?:" * depth + "a" + ")" * (depth - 1))) is None
    # One level more is outside the fragment, and so is any depth far beyond it (without a deep stack).
    assert parse_pattern(anchored("(?:" * (depth + 1) + "a" + ")" * (depth + 1))) is None
    assert parse_pattern(anchored("(?:" * 20_000 + "a" + ")" * 20_000)) is None


def test_in_fragment_is_parse_pattern_is_not_none() -> None:
    assert in_fragment("^(?:[0-9]{4}-[0-9]{2})$(?!\\n)") is True
    assert in_fragment("^[0-9]{4}-[0-9]{2}$") is False
    assert in_fragment("^(?:\\d{4})$(?!\\n)") is False


def test_the_patterns_module_depends_on_no_other_jsinfer_module_and_on_no_regex_engine() -> None:
    tree = python_ast.parse(Path(patterns.__file__).read_text(encoding="utf-8"))
    imported: list[str] = []
    for node in python_ast.walk(tree):
        if isinstance(node, python_ast.Import):
            imported.extend(alias.name for alias in node.names)
        elif isinstance(node, python_ast.ImportFrom):
            imported.append("." * node.level + (node.module or ""))
    assert sorted(imported) == ["__future__", "dataclasses", "typing"]
