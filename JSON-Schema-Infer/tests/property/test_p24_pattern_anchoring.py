"""Property 24: pattern anchoring and dialect agreement (Requirements 14.4, 14.5, 39.6).

A safe regex AST is printed, and the printed Pattern is given, with one
string, to the three engines a Pattern meets: Python ``re.search``, the
ECMA-262 engine ``regress``, and the Validator's ``matches_pattern``
(jsonschema-rs). Each must return what ``match`` returns on the AST itself.
``match`` uses no regex engine and decides whether the whole string is in the
language of the AST, so its verdict is the meaning of "the unanchored body
matches the entire string". The comparison with the Kernel's reference
matcher is added with the Kernel's ``Regex`` module (task 61).

The printed Pattern is also read back. It lies in the Pattern_Fragment; a
normalized AST comes back as itself, and any other AST comes back as an AST
that gives the same verdict on the string.

Three limits on the generated ASTs:

* No bounded repetition around a group that can match the empty string, such
  as ``(?:(?:a*){2}){1,2}``. ``regress`` does not finish in reasonable time
  on such Patterns, and pattern induction never produces one.
* Repetition counts and group nesting stay inside the fragment's limits
  (1,000 and 32).
* A case is kept only when a plain backtracking search of the AST on the
  string, tried to exhaustion, takes at most 50,000 steps
  (``backtracking_steps`` in ``tests/strategies.py``). Python ``re`` and
  ``regress`` backtrack, and on a repetition nested in a repetition their
  time grows exponentially with the string: Python ``re`` does not finish
  on ``(?:(?:[a-r]{0,2})*)+[A-Z]{17,300}`` with a string of 17 letters. The
  engines agree there in principle; the test cannot wait for them. To keep
  most cases under the budget, every count under a repeated group is at
  most 4, and a count up to 1,000 sits on a class at the top of the AST.
"""

from __future__ import annotations

import re

import regress
from hypothesis import given

from jsinfer.io.validator import Validator
from jsinfer.values.patterns import Ast, in_fragment, match, normalize, parse_pattern, print_pattern
from tests.strategies import pattern_cases

VALIDATOR = Validator()


# Feature: json-schema-inference, Property 24: Pattern anchoring and dialect agreement
@given(case=pattern_cases())
def test_pattern_anchoring_and_dialect_agreement(case: tuple[Ast, str]) -> None:
    ast, string = case
    printed = print_pattern(ast)
    expected = match(ast, string) is not None

    # The three engines search; the anchoring makes a search a whole-string match.
    verdicts = {
        "re.search": re.search(printed, string) is not None,
        "regress": regress.Regex(printed).find(string) is not None,
        "Validator": VALIDATOR.matches_pattern(printed, string),
    }
    assert verdicts == dict.fromkeys(verdicts, expected), (printed, string, expected, verdicts)

    # The printed Pattern is in the fragment and denotes the same language.
    assert in_fragment(printed)
    parsed = parse_pattern(printed)
    assert parsed is not None
    if normalize(ast) == ast:
        assert parsed == ast, printed
    else:
        assert (match(parsed, string) is not None) == expected, (printed, string)
