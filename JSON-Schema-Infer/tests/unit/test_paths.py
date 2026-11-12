"""Paths: steps, the text form and its inverse, and the sort order (task 11.1)."""

from __future__ import annotations

import dataclasses
import itertools

import pytest

from jsinfer.core.paths import (
    ELEM,
    ELEM_STEP,
    KEY,
    MAPVAL,
    MAPVAL_STEP,
    ROOT,
    Step,
    is_shape_path,
    key_step,
    parse,
    render,
    shape_path,
)

# Keys that stress the text form: identifiers, non-identifiers, the characters
# the syntax itself uses, escapes, and non-ASCII text in and out of the BMP.
KEYS = [
    "users",
    "_private",
    "a1",
    "",
    "1a",
    "a.b",
    ".",
    "a b",
    'say "hi"',
    '"',
    "back\\slash",
    "\\",
    '\\"',
    "tab\there",
    "line\nbreak",
    "\x00",
    "\x7f",
    "[*]",
    "{*}",
    "*",
    "$",
    '"]',
    '["x"]',
    "a]b",
    "é",
    "naïve",
    "日本語",
    "ключ",
    "😀",
    "é",
    " ",
    "\ud800",
]


def test_step_kinds_are_key_elem_mapval() -> None:
    assert (KEY, ELEM, MAPVAL) == (0, 1, 2)
    assert key_step("a") == Step(0, "a")
    assert ELEM_STEP == Step(1) and MAPVAL_STEP == Step(2)
    assert ELEM_STEP.key == "" and MAPVAL_STEP.key == ""


def test_step_is_frozen_and_usable_as_a_dict_key() -> None:
    step = key_step("a")
    with pytest.raises(dataclasses.FrozenInstanceError):
        step.key = "b"  # type: ignore[misc]
    assert {(step,): 1}[(Step(KEY, "a"),)] == 1


@pytest.mark.parametrize(
    ("kind", "key"),
    [(3, ""), (-1, ""), (True, ""), ("0", ""), (ELEM, "a"), (MAPVAL, "a"), (KEY, None), (KEY, 1)],
)
def test_step_rejects_values_outside_the_model(kind: object, key: object) -> None:
    with pytest.raises(ValueError):
        Step(kind, key)  # type: ignore[arg-type]


def test_root_is_the_empty_tuple_and_renders_as_dollar() -> None:
    assert ROOT == ()
    assert render(()) == "$"
    assert parse("$") == ()


def test_render_writes_the_design_example() -> None:
    path = (key_step("users"), ELEM_STEP, key_step("tags"), MAPVAL_STEP)
    assert render(path) == "$.users[*].tags{*}"
    assert parse("$.users[*].tags{*}") == path


@pytest.mark.parametrize(
    ("key", "text"),
    [
        ("name", "$.name"),
        ("_x9", "$._x9"),
        ("", '$[""]'),
        ("1a", '$["1a"]'),
        ("a.b", '$["a.b"]'),
        ("a b", '$["a b"]'),
        ('say "hi"', '$["say \\"hi\\""]'),
        ("back\\slash", '$["back\\\\slash"]'),
        ("line\nbreak", '$["line\\nbreak"]'),
        ("\x00", '$["\\u0000"]'),
        ("[*]", '$["[*]"]'),
        ("{*}", '$["{*}"]'),
        ("日本語", '$["日本語"]'),
        ("é", '$["é"]'),
        ("😀", '$["😀"]'),
    ],
)
def test_render_quotes_a_name_that_is_not_an_identifier(key: str, text: str) -> None:
    assert render((key_step(key),)) == text
    assert parse(text) == (key_step(key),)


def test_a_key_that_looks_like_a_wildcard_is_not_the_wildcard() -> None:
    assert parse('$["[*]"]') == (key_step("[*]"),) != parse("$[*]")
    assert parse('$["{*}"]') == (key_step("{*}"),) != parse("${*}")
    assert render((key_step("*"),)) == '$["*"]'


@pytest.mark.parametrize("key", KEYS)
def test_parse_inverts_render_for_a_single_key(key: str) -> None:
    for path in [
        (key_step(key),),
        (key_step(key), ELEM_STEP),
        (MAPVAL_STEP, key_step(key), key_step(key)),
        (key_step("a"), key_step(key), MAPVAL_STEP, key_step("z")),
    ]:
        assert parse(render(path)) == path


def test_parse_inverts_render_for_every_short_path() -> None:
    steps = [ELEM_STEP, MAPVAL_STEP] + [key_step(k) for k in ("a", "", "a.b", 'q"', "é", "[*]", "\\")]
    seen: dict[str, tuple[Step, ...]] = {}
    for length in range(4):
        for path in itertools.product(steps, repeat=length):
            text = render(path)
            assert parse(text) == path
            # Distinct Paths never share a text form.
            assert seen.setdefault(text, path) == path


@pytest.mark.parametrize(
    "text",
    [
        "",
        "users",
        ".users",
        "$$",
        " $",
        "$ ",
        "$.",
        "$..a",
        "$.a.",
        "$.1a",
        "$.a b",
        "$.é",
        "$a",
        "$[",
        "$[]",
        "$[0]",
        "$[*",
        "$[**]",
        "$[ * ]",
        "${",
        "${*",
        "${}",
        "${a}",
        "$*",
        '$["a"',
        '$["a',
        '$["a]',
        '$["a\\"]',
        '$["a\\q"]',
        '$["a\\u12"]',
        '$["a\nb"]',
        "$['a b']",
        '$[ "a b" ]',
        '$["a b"]x',
        "$.a[*]}",
    ],
)
def test_parse_rejects_malformed_text(text: str) -> None:
    with pytest.raises(ValueError):
        parse(text)


@pytest.mark.parametrize(
    "text",
    ['$["name"]', '$["\\u0061 b"]', '$["a\\/b"]', '$["\\u00e9"]', '$["\\ud83d\\ude00"]'],
)
def test_parse_rejects_a_second_spelling_of_a_path(text: str) -> None:
    with pytest.raises(ValueError, match="canonical form"):
        parse(text)


def test_identifier_is_ascii_only_and_whole_name() -> None:
    # Digits and letters outside ASCII, and a name ending in a line break (which
    # a `$`-anchored pattern would let through), are written quoted.
    for key in ("٣", "a٣", "ａ", "ſ", "a\n", "a\x00"):
        text = render((key_step(key),))
        assert text.startswith('$["')
        assert parse(text) == (key_step(key),)
    for text in ("$.a\n", "$\n", "$.a٣", "$.ａ", '$["a b"]\n'):
        with pytest.raises(ValueError):
            parse(text)


def test_two_lone_surrogates_stay_two_characters() -> None:
    # Written as they are, a high and a low surrogate must not be joined into
    # one astral character on the way back.
    pair = chr(0xD83D) + chr(0xDE00)
    assert len(pair) == 2
    path = (key_step(pair),)
    assert parse(render(path)) == path != (key_step(chr(0x1F600)),)


def test_parse_rejects_a_value_that_is_not_text() -> None:
    with pytest.raises(ValueError):
        parse(b"$")  # type: ignore[arg-type]


def test_steps_order_key_before_elem_before_mapval() -> None:
    assert key_step("\U0010ffff") < ELEM_STEP < MAPVAL_STEP
    assert sorted([MAPVAL_STEP, ELEM_STEP, key_step("z"), key_step("")]) == [
        key_step(""),
        key_step("z"),
        ELEM_STEP,
        MAPVAL_STEP,
    ]


def test_keys_order_by_code_point() -> None:
    # Upper case before lower case, ASCII before accented letters, and a
    # character outside the BMP after U+FFFF (UTF-16 order would put it before).
    keys = ["", "B", "Z", "a", "ab", "b", "z", "é", "日", "￿", "😀"]
    assert keys == sorted(keys, key=lambda k: [ord(c) for c in k])
    steps = [key_step(k) for k in keys]
    for permutation in (steps[::-1], steps[3:] + steps[:3], steps[::2] + steps[1::2]):
        assert sorted(permutation) == steps


def test_paths_order_by_their_step_tuples() -> None:
    ordered = [
        (),
        (key_step("a"),),
        (key_step("a"), key_step("b")),
        (key_step("a"), ELEM_STEP),
        (key_step("a"), ELEM_STEP, key_step("x")),
        (key_step("a"), MAPVAL_STEP),
        (key_step("b"),),
        (key_step("é"),),
        (ELEM_STEP,),
        (ELEM_STEP, key_step("a")),
        (ELEM_STEP, ELEM_STEP),
        (MAPVAL_STEP,),
    ]
    for permutation in (ordered[::-1], ordered[5:] + ordered[:5], ordered[1::2] + ordered[::2]):
        assert sorted(permutation) == ordered


def test_sorted_paths_do_not_depend_on_the_order_they_were_seen_in() -> None:
    paths = [parse(t) for t in ("$.b", "$", "$[*]", '$["a.b"]', "$.a{*}", "$.a[*]", "$.a.c", "${*}")]
    expected = sorted(paths)
    for permutation in itertools.islice(itertools.permutations(paths), 0, 40320, 97):
        assert sorted(permutation) == expected


def test_array_elements_share_one_step_with_no_position() -> None:
    # No step kind carries an index, and the text form has no way to write one.
    assert [f.name for f in dataclasses.fields(Step)] == ["kind", "key"]
    assert ELEM_STEP == Step(ELEM)
    for text in ("$[0]", "$[1]", "$.a[2].b"):
        with pytest.raises(ValueError):
            parse(text)


def test_shape_path_turns_every_object_step_into_the_wildcard() -> None:
    path = parse("$.users[*].tags{*}")
    assert shape_path(path) == (MAPVAL_STEP, ELEM_STEP, MAPVAL_STEP, MAPVAL_STEP)
    assert render(shape_path(path)) == "${*}[*]{*}{*}"
    assert shape_path(()) == ()
    # A Record field and a Map value at the same depth read the same column.
    assert shape_path(parse("$.a.b")) == shape_path(parse("$.a{*}")) == shape_path(parse("${*}{*}"))


def test_is_shape_path_accepts_wildcard_steps_only() -> None:
    assert is_shape_path(())
    assert is_shape_path((MAPVAL_STEP, ELEM_STEP))
    assert is_shape_path(shape_path(parse('$.a["b c"][*]')))
    assert not is_shape_path((MAPVAL_STEP, key_step("a")))
