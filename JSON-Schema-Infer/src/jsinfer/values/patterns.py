"""The safe regex AST: the Pattern_Fragment as data, its printer, parser, matcher, and normal form.

Every Pattern the Value_Inferrer induces is built as one of these nodes and
written by ``print_pattern``, never assembled as text. The node constructors
refuse what lies outside the Pattern_Fragment, so a printed Pattern has the
form ``^(?:alt1|…|altk)$(?!\\n)`` and means the same under ECMA-262, under
Python ``re`` search semantics, and in the Validator (Requirement 14
criteria 4 and 5).

Nodes
    ``Lit``        one literal character (any Unicode scalar value)
    ``CharClass``  a non-empty set of ASCII characters, held as ranges
    ``Concat``     a sequence of nodes; the empty sequence is the empty string
    ``Alt``        a choice between one or more nodes
    ``Repeat``     ``?``, ``*``, ``+``, ``{m}``, or ``{m,n}`` on a class or a group

A group is a ``Concat`` or an ``Alt`` under a ``Repeat``; it prints as
``(?:…)``. A repeated literal is therefore ``Repeat(Concat((Lit(c),)), m, n)``,
which ``repeat`` builds. A repeated group holds something: ``(?:)*`` is not in
the fragment, because jsonschema-rs does not compile it.

``parse_pattern`` reads a Pattern back into these nodes and so decides what
lies in the Pattern_Fragment; ``match`` decides membership of a string on
the AST itself, with no regex engine, and reports how the string splits
among the tokens of the matching alternative.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import TypeAlias

# The ECMA-262 syntax characters and the solidus: the only literals written
# with a backslash.
SYNTAX_CHARACTERS = "^$\\.*+?()[]{}|/"

# The characters written with a backslash inside a class.
CLASS_ESCAPED = "[]\\^-"

_ASCII_LIMIT = 0x7F
_SURROGATE_FIRST = 0xD800
_SURROGATE_LAST = 0xDFFF


@dataclass(frozen=True, slots=True)
class Lit:
    """One literal character: a Unicode scalar value, so never a lone surrogate."""

    char: str

    def __post_init__(self) -> None:
        if not isinstance(self.char, str) or len(self.char) != 1:
            raise ValueError(f"a literal is exactly one character, got {self.char!r}")
        # A lone surrogate has no UTF-8 encoding, so a Pattern holding one could
        # not be written into a schema, and the Kernel's strings have none.
        if _SURROGATE_FIRST <= ord(self.char) <= _SURROGATE_LAST:
            raise ValueError(f"a literal is a Unicode scalar value, not the surrogate {self.char!r}")


@dataclass(frozen=True, slots=True)
class CharClass:
    """A non-empty set of ASCII characters.

    Built from single characters and inclusive ``(low, high)`` pairs. The
    members are stored as sorted, disjoint, non-adjacent ranges, so two
    classes with the same members are equal however they were written.
    """

    ranges: tuple[tuple[str, str], ...]

    def __init__(self, *members: str | tuple[str, str]) -> None:
        spans: list[tuple[int, int]] = []
        for member in members:
            pair = (member, member) if isinstance(member, str) else member
            if not isinstance(pair, tuple) or len(pair) != 2:
                raise ValueError(f"a class member is one character or a pair of characters, got {member!r}")
            low, high = pair
            for end in (low, high):
                if not isinstance(end, str) or len(end) != 1:
                    raise ValueError(f"a class member is one character or a pair of characters, got {member!r}")
                if ord(end) > _ASCII_LIMIT:
                    raise ValueError(f"a class holds ASCII characters only, got {end!r}")
            if low > high:
                raise ValueError(f"class range {low!r}-{high!r} is reversed")
            spans.append((ord(low), ord(high)))
        if not spans:
            raise ValueError("a class has at least one member")
        spans.sort()
        merged = [spans[0]]
        for low_code, high_code in spans[1:]:
            last_low, last_high = merged[-1]
            if low_code <= last_high + 1:
                merged[-1] = (last_low, max(last_high, high_code))
            else:
                merged.append((low_code, high_code))
        object.__setattr__(self, "ranges", tuple((chr(a), chr(b)) for a, b in merged))

    def contains(self, char: str) -> bool:
        """Whether ``char`` is a member."""
        return any(low <= char <= high for low, high in self.ranges)

    def overlaps(self, other: CharClass) -> bool:
        """Whether the two classes share a member."""
        return any(a_low <= b_high and b_low <= a_high for a_low, a_high in self.ranges for b_low, b_high in other.ranges)

    def union(self, other: CharClass) -> CharClass:
        """The class holding the members of both."""
        return CharClass(*self.ranges, *other.ranges)


@dataclass(frozen=True, slots=True)
class Concat:
    """The parts one after another; no parts is the empty string."""

    parts: tuple[Ast, ...]

    def __post_init__(self) -> None:
        object.__setattr__(self, "parts", _nodes(self.parts, "concatenation"))


@dataclass(frozen=True, slots=True)
class Alt:
    """A choice between the options, in printed order."""

    options: tuple[Ast, ...]

    def __post_init__(self) -> None:
        object.__setattr__(self, "options", _nodes(self.options, "alternation"))
        if not self.options:
            raise ValueError("an alternation has at least one option")


@dataclass(frozen=True, slots=True)
class Repeat:
    """``inner`` repeated between ``min`` and ``max`` times; ``max=None`` is unbounded.

    The Pattern_Fragment has ``?``, ``*``, ``+``, ``{m}``, and ``{m,n}`` but no
    ``{m,}``, so an unbounded repetition has ``min`` 0 or 1.
    """

    inner: Ast
    min: int
    max: int | None

    def __post_init__(self) -> None:
        if not isinstance(self.inner, CharClass | Concat | Alt):
            raise ValueError(
                f"a repetition applies to a class or a group, not to a {type(self.inner).__name__}; "
                "wrap the operand in a Concat"
            )
        # jsonschema-rs does not compile a quantifier on a group that holds
        # nothing, ``(?:)*`` or ``(?:(?:))*``, so the engines would not agree.
        if holds_nothing(self.inner):
            raise ValueError("a repetition applies to a group that holds something, not to the empty group")
        if not _is_count(self.min) or not (self.max is None or _is_count(self.max)):
            raise ValueError(f"repetition bounds are non-negative integers, got {self.min!r} and {self.max!r}")
        if self.max is None:
            if self.min > 1:
                raise ValueError(f"the Pattern_Fragment has no {{m,}}: an unbounded repetition starts at 0 or 1, got {self.min}")
        elif self.min > self.max:
            raise ValueError(f"repetition {{{self.min},{self.max}}} has m > n")


Ast: TypeAlias = Lit | CharClass | Concat | Alt | Repeat


def holds_nothing(node: Ast) -> bool:
    """Whether ``node`` is built from empty concatenations alone, with no choice anywhere.

    Such a node prints as nothing or as nested empty groups. An alternation
    of two or more options holds something even when each option is empty:
    every engine takes a quantifier on ``(?:|)``.
    """
    if isinstance(node, Concat):
        return all(holds_nothing(part) for part in node.parts)
    return isinstance(node, Alt) and len(node.options) == 1 and holds_nothing(node.options[0])

# The five named classes that producers of Patterns use.
DIGIT = CharClass(("0", "9"))
LOWER = CharClass(("a", "z"))
UPPER = CharClass(("A", "Z"))
ALPHA = CharClass(("A", "Z"), ("a", "z"))
ALNUM = CharClass(("0", "9"), ("A", "Z"), ("a", "z"))
NAMED_CLASSES: tuple[CharClass, ...] = (DIGIT, LOWER, UPPER, ALPHA, ALNUM)


def _is_count(value: object) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _nodes(children: object, owner: str) -> tuple[Ast, ...]:
    if isinstance(children, str):
        raise ValueError(f"a {owner} takes nodes, not a string")
    try:
        result = tuple(children)  # type: ignore[arg-type]
    except TypeError:
        raise ValueError(f"a {owner} takes a sequence of nodes, got {children!r}") from None
    for child in result:
        if not isinstance(child, Lit | CharClass | Concat | Alt | Repeat):
            raise ValueError(f"a {owner} takes nodes, got {child!r}")
    return result


def literal(text: str) -> Concat:
    """The concatenation of the characters of ``text`` as literals."""
    return Concat(tuple(Lit(char) for char in text))


def repeat(operand: Ast, min: int, max: int | None) -> Repeat:
    """A repetition of ``operand``, with a literal or a repetition wrapped in a group first."""
    if isinstance(operand, Lit | Repeat):
        operand = Concat((operand,))
    return Repeat(operand, min, max)


# --- printing ---------------------------------------------------------------


def print_pattern(ast: Ast) -> str:
    """Write ``ast`` as an anchored Pattern, ``^(?:alt1|…|altk)$(?!\\n)``.

    The body sits in one non-capturing group, so the anchors bind to every
    alternative. Python's ``$`` also matches before a final newline; the
    closing lookahead rules that out, and it is the only lookaround.
    """
    return f"^(?:{_print_alternatives(ast)})$(?!\\n)"


def _print_alternatives(node: Ast) -> str:
    if isinstance(node, Alt):
        return "|".join(_print_alternatives(option) for option in node.options)
    return _print_sequence(node)


def _print_sequence(node: Ast) -> str:
    if isinstance(node, Concat):
        return "".join(_print_sequence(part) for part in node.parts)
    if isinstance(node, Alt):
        return f"(?:{_print_alternatives(node)})"
    if isinstance(node, Lit):
        return _print_literal(node.char)
    if isinstance(node, CharClass):
        return _print_class(node)
    operand = _print_class(node.inner) if isinstance(node.inner, CharClass) else f"(?:{_print_alternatives(node.inner)})"
    return operand + _print_quantifier(node.min, node.max)


def _print_literal(char: str) -> str:
    return "\\" + char if char in SYNTAX_CHARACTERS else char


def _print_class_member(char: str) -> str:
    return "\\" + char if char in CLASS_ESCAPED else char


def _print_class(node: CharClass) -> str:
    out = ["["]
    for low, high in node.ranges:
        out.append(_print_class_member(low))
        if low != high:
            # Two neighbouring characters are listed; a longer run is a range.
            if ord(high) - ord(low) > 1:
                out.append("-")
            out.append(_print_class_member(high))
    out.append("]")
    return "".join(out)


def _print_quantifier(low: int, high: int | None) -> str:
    if high is None:
        return "*" if low == 0 else "+"
    if (low, high) == (0, 1):
        return "?"
    return f"{{{low}}}" if low == high else f"{{{low},{high}}}"


# --- normal form ------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class _Atom:
    """A run of one class, or of one repeated literal, inside a concatenation."""

    unit: CharClass | str
    min: int
    max: int | None


def normalize(ast: Ast) -> Ast:
    """The normal form of ``ast``.

    Nested concatenations and alternations are flattened, a repeated
    alternative is listed once, ``{1}`` and one-element groups are unwrapped,
    and adjacent atoms of a concatenation whose classes overlap are merged
    into one atom over the union of the classes with the bounds added. An
    atom is a class or a repetition of a class or of one literal; a plain
    literal is not an atom and is never merged.

    Merging atoms of the same class keeps the language. Merging atoms of
    different overlapping classes widens it to the union class, and never
    removes a string. An unbounded merged atom with a minimum above 1 is
    written ``C{m}C*``, the one adjacent pair that is left: its first token
    always takes exactly ``m`` characters. In a normalized concatenation no
    two neighbouring atoms can therefore share a character in more than one
    way, which is what gives a string at most one decomposition.
    """
    if isinstance(ast, Lit | CharClass):
        return ast
    if isinstance(ast, Alt):
        options: list[Ast] = []
        for option in ast.options:
            normal = normalize(option)
            for flat in normal.options if isinstance(normal, Alt) else (normal,):
                if flat not in options:
                    options.append(flat)
        return options[0] if len(options) == 1 else Alt(tuple(options))
    if isinstance(ast, Concat):
        parts: list[Ast] = []
        for part in ast.parts:
            normal = normalize(part)
            parts.extend(normal.parts if isinstance(normal, Concat) else (normal,))
        parts = _merge_atoms(parts)
        return parts[0] if len(parts) == 1 else Concat(tuple(parts))
    return _normalize_repeat(ast)


def _normalize_repeat(node: Repeat) -> Ast:
    if node.max == 0:
        return Concat(())
    inner = normalize(node.inner)
    if (node.min, node.max) == (1, 1):
        return inner
    if inner == Concat(()):
        return inner
    return repeat(inner, node.min, node.max)


def _as_atom(node: Ast) -> _Atom | None:
    if isinstance(node, CharClass):
        return _Atom(node, 1, 1)
    if isinstance(node, Repeat):
        if isinstance(node.inner, CharClass):
            return _Atom(node.inner, node.min, node.max)
        if isinstance(node.inner, Concat) and len(node.inner.parts) == 1 and isinstance(node.inner.parts[0], Lit):
            return _Atom(node.inner.parts[0].char, node.min, node.max)
    return None


def _atoms_overlap(a: _Atom, b: _Atom) -> bool:
    if isinstance(a.unit, str) and isinstance(b.unit, str):
        return a.unit == b.unit
    if isinstance(a.unit, str):
        return b.unit.contains(a.unit)  # type: ignore[union-attr]
    if isinstance(b.unit, str):
        return a.unit.contains(b.unit)
    return a.unit.overlaps(b.unit)


def _merge_pair(a: _Atom, b: _Atom) -> _Atom:
    unit: CharClass | str
    if isinstance(a.unit, str) and isinstance(b.unit, str):
        unit = a.unit
    else:
        # A literal only overlaps a class that contains it, so it is ASCII here.
        left = CharClass(a.unit) if isinstance(a.unit, str) else a.unit
        right = CharClass(b.unit) if isinstance(b.unit, str) else b.unit
        unit = left.union(right)
    high = None if a.max is None or b.max is None else a.max + b.max
    return _Atom(unit, a.min + b.min, high)


def _atom_nodes(atom: _Atom) -> list[Ast]:
    base: Ast = Lit(atom.unit) if isinstance(atom.unit, str) else atom.unit
    if atom.max == 0:
        return []
    if (atom.min, atom.max) == (1, 1):
        return [base]
    if atom.max is None and atom.min > 1:
        return [repeat(base, atom.min, atom.min), repeat(base, 0, None)]
    return [repeat(base, atom.min, atom.max)]


def _merge_atoms(parts: list[Ast]) -> list[Ast]:
    """Merge neighbouring atoms that overlap, until no two neighbours do."""
    stack: list[Ast | _Atom] = []
    for part in parts:
        atom = _as_atom(part)
        if atom is None:
            stack.append(part)
            continue
        # A merge can widen the class so that it now overlaps the atom before it.
        while stack and isinstance(stack[-1], _Atom) and _atoms_overlap(stack[-1], atom):
            atom = _merge_pair(stack.pop(), atom)  # type: ignore[arg-type]
        stack.append(atom)
    out: list[Ast] = []
    for entry in stack:
        if isinstance(entry, _Atom):
            out.extend(_atom_nodes(entry))
        else:
            out.append(entry)
    return out


# --- parsing ----------------------------------------------------------------

_PREFIX = "^(?:"
_SUFFIX = ")$(?!\\n)"

# Outside a class these are never a raw literal. The solidus is not among
# them: ECMA-262 and Python both read a raw ``/`` as itself.
_RAW_REFUSED = "^$\\.*+?()[]{}|"

# What a backslash may precede inside a class: the escapes both dialects read
# as the character itself.
_CLASS_ESCAPABLE = SYNTAX_CHARACTERS + "-"

# Raw, doubled, these are reserved in a class for set operations (Python warns).
_CLASS_SET_OPERATORS = "&~|"

_DIGITS = "0123456789"

# The two size limits of the Pattern_Fragment (glossary). A repetition count
# above the first, or groups nested deeper than the second, puts a Pattern
# outside the fragment: the engines disagree on what they accept there (the
# Validator refuses large counts that Python compiles), so no dialect agreement
# is claimed for it. Induced Patterns are far below both.
MAX_REPEAT_COUNT = 1000
MAX_GROUP_DEPTH = 32


def parse_pattern(source: str) -> Ast | None:
    """The AST that ``source`` denotes, or ``None`` when it is outside the Pattern_Fragment.

    Accepted are exactly the strings ``^(?:`` body ``)$(?!\\n)`` whose body is
    built from:

    - literals: a raw character other than ``^ $ \\ . * + ? ( ) [ ] { } |``
      (and not a lone surrogate), or a backslash before an ECMA syntax
      character or ``/``; no other escape (``\\d``, ``\\n``, ``\\x41``, ``\\1``)
      is in the fragment;
    - classes ``[…]`` of ASCII characters and ranges ``a-z``, not negated and
      not empty. Inside a class ``[``, ``]`` and ``\\`` are written escaped, a
      syntax character or ``-`` may be escaped, a raw ``^`` may not come
      first, a raw ``-`` is a member only when it comes first or last and is
      otherwise the range operator between two other members, and a raw
      ``&&``, ``~~`` or ``||`` is refused;
    - non-capturing groups ``(?:…)`` and alternation ``|``;
    - ``?``, ``*``, ``+``, ``{m}`` and ``{m,n}`` (ASCII digits, ``m <= n``,
      counts up to ``MAX_REPEAT_COUNT``) directly after a class or a group,
      with groups nested at most ``MAX_GROUP_DEPTH`` deep.

    The printer's canonical spelling is not required: ``\\/`` and ``/``,
    ``[ba]`` and ``[ab]``, ``{02}`` and ``{2}`` are read alike, and the result
    is the AST the text denotes. On the printer's own output the parser is its
    inverse for a normalized AST, ``parse_pattern(print_pattern(a)) == a``:

    - a sequence of exactly one item is that item, any other is a ``Concat``;
    - two or more alternatives are an ``Alt``;
    - a group under a quantifier is the ``Repeat``'s operand: an ``Alt`` when
      it holds two or more alternatives, otherwise the ``Concat`` of its
      items, also when there is one item or none;
    - a group without a quantifier is what its content parses to.

    The function is pure, never raises, and reads the source once from left
    to right with an explicit stack, so deep nesting cannot exhaust the
    interpreter's stack.
    """
    if not isinstance(source, str) or len(source) < len(_PREFIX) + len(_SUFFIX):
        return None
    if not (source.startswith(_PREFIX) and source.endswith(_SUFFIX)):
        return None
    return _parse_body(source[len(_PREFIX) : len(source) - len(_SUFFIX)])


def in_fragment(source: str) -> bool:
    """Whether ``source`` is a Pattern of the Pattern_Fragment."""
    return parse_pattern(source) is not None


def _sequence(items: list[Ast]) -> Ast:
    return items[0] if len(items) == 1 else Concat(tuple(items))


def _parse_body(body: str) -> Ast | None:
    # The groups that are still open, outermost first: for each, the finished
    # alternatives and the items of the alternative being read.
    enclosing: list[tuple[list[Ast], list[Ast]]] = []
    options: list[Ast] = []
    items: list[Ast] = []
    pos = 0
    while pos < len(body):
        char = body[pos]
        if char == "|":
            options.append(_sequence(items))
            items = []
            pos += 1
        elif char == "(":
            # Only the non-capturing group; a capturing group, a lookaround,
            # a flag group, and a named group all fail here.
            if not body.startswith("(?:", pos):
                return None
            if len(enclosing) == MAX_GROUP_DEPTH:
                return None
            enclosing.append((options, items))
            options, items = [], []
            pos += 3
        elif char == ")":
            if not enclosing:
                return None
            pos += 1
            quantifier = _parse_quantifier(body, pos)
            node: Ast
            if quantifier is not None:
                low, high, pos = quantifier
                inner = Alt((*options, _sequence(items))) if options else Concat(tuple(items))
                if holds_nothing(inner):
                    return None  # a quantifier on the empty group, which the Validator's engine refuses
                node = Repeat(inner, low, high)
            elif options:
                node = Alt((*options, _sequence(items)))
            else:
                node = _sequence(items)
            options, items = enclosing.pop()
            items.append(node)
        elif char == "[":
            parsed = _parse_class(body, pos)
            if parsed is None:
                return None
            node, pos = parsed
            quantifier = _parse_quantifier(body, pos)
            if quantifier is not None:
                low, high, pos = quantifier
                node = Repeat(node, low, high)
            items.append(node)
        elif char == "\\":
            if pos + 1 >= len(body) or body[pos + 1] not in SYNTAX_CHARACTERS:
                return None
            items.append(Lit(body[pos + 1]))
            pos += 2
        elif char in _RAW_REFUSED or _SURROGATE_FIRST <= ord(char) <= _SURROGATE_LAST:
            # This is also where a quantifier after a bare literal, a second
            # quantifier, a malformed ``{…}``, and ``.`` end up.
            return None
        else:
            items.append(Lit(char))
            pos += 1
    if enclosing:
        return None
    return Alt((*options, _sequence(items))) if options else _sequence(items)


def _parse_class(body: str, start: int) -> tuple[CharClass, int] | None:
    """The class whose ``[`` is at ``start``, and the position after its ``]``."""
    atoms: list[tuple[str, bool]] = []  # the character, and whether it was escaped
    pos = start + 1
    while True:
        if pos >= len(body):
            return None
        char = body[pos]
        if char == "]":
            pos += 1
            break
        if char == "\\":
            if pos + 1 >= len(body) or body[pos + 1] not in _CLASS_ESCAPABLE:
                return None
            atoms.append((body[pos + 1], True))
            pos += 2
            continue
        if char == "[" or ord(char) > _ASCII_LIMIT:
            return None
        if char in _CLASS_SET_OPERATORS and atoms and atoms[-1] == (char, False):
            return None
        atoms.append((char, False))
        pos += 1
    if not atoms or atoms[0] == ("^", False):
        return None
    hyphen = ("-", False)
    last = len(atoms) - 1
    members: list[str | tuple[str, str]] = []
    index = 0
    while index <= last:
        atom = atoms[index]
        if atom == hyphen:
            if index not in (0, last):
                return None
            members.append("-")
            index += 1
        elif index + 1 < last and atoms[index + 1] == hyphen:
            low, high = atom[0], atoms[index + 2]
            if high == hyphen or ord(high[0]) > _ASCII_LIMIT or ord(low) > _ASCII_LIMIT or low > high[0]:
                return None
            members.append((low, high[0]))
            index += 3
        else:
            if ord(atom[0]) > _ASCII_LIMIT:
                return None
            members.append(atom[0])
            index += 1
    return CharClass(*members), pos


def _parse_quantifier(body: str, pos: int) -> tuple[int, int | None, int] | None:
    """The quantifier at ``pos`` as (min, max, position after it); ``None`` when there is none.

    A ``{`` that does not open a well-formed ``{m}`` or ``{m,n}`` is not a
    quantifier; the caller then meets it as a raw ``{`` and refuses the Pattern.
    """
    if pos >= len(body):
        return None
    char = body[pos]
    if char == "?":
        return 0, 1, pos + 1
    if char == "*":
        return 0, None, pos + 1
    if char == "+":
        return 1, None, pos + 1
    if char != "{":
        return None
    end = body.find("}", pos)
    if end < 0:
        return None
    low_text, comma, high_text = body[pos + 1 : end].partition(",")
    low = _parse_count(low_text)
    high = _parse_count(high_text) if comma else low
    if low is None or high is None or low > high:
        return None
    return low, high, end + 1


def _parse_count(text: str) -> int | None:
    if not text or any(char not in _DIGITS for char in text):
        return None
    significant = text.lstrip("0")
    # Checked on the text first: converting an arbitrarily long run of digits can fail.
    if len(significant) > len(str(MAX_REPEAT_COUNT)):
        return None
    value = int(significant or "0")
    return value if value <= MAX_REPEAT_COUNT else None


# --- matching ---------------------------------------------------------------


@dataclass(frozen=True, slots=True)
class Decomposition:
    """How a string matches a Pattern.

    ``alternative`` is the index, in printed order, of the first alternative
    that matches the whole string (an index into ``alternatives(ast)``).
    ``runs`` has one entry per token of that alternative (``tokens``), the
    number of code points the token matched; the entries sum to the length of
    the string. For a class or literal the run is 1, and for a repetition of
    a class or of one literal it is the repetition count.
    """

    alternative: int
    runs: tuple[int, ...]


def alternatives(ast: Ast) -> tuple[Ast, ...]:
    """The alternatives of ``ast`` as the printer lists them between the anchors."""
    if isinstance(ast, Alt):
        return tuple(flat for option in ast.options for flat in alternatives(option))
    return (ast,)


def tokens(alternative: Ast) -> tuple[Ast, ...]:
    """The tokens of one alternative: its parts in printed order, nested concatenations flattened.

    A token is a literal, a class, a repetition, or an alternation group.
    """
    if isinstance(alternative, Concat):
        return tuple(flat for part in alternative.parts for flat in tokens(part))
    return (alternative,)


def match(ast: Ast, s: str) -> Decomposition | None:
    """Decide whether the whole of ``s`` is in the language of ``ast``, and how.

    ``s`` is read as a sequence of code points; nothing is ignored, so a
    trailing line terminator must be matched like any other character. The
    answer is the meaning of "the unanchored body matches the entire string".

    On a match the result names the first alternative, in printed order, that
    matches. When that alternative can split the string among its tokens in
    several ways, the split is the leftmost-greedy one: each token, from left
    to right, takes the longest run that still lets the remaining tokens
    match the rest. Under a normalized Pattern there is only one split.

    The matcher walks the AST and uses no regex engine. For each node and
    start position it computes once the set of positions where a match of
    the node can end, so it does not backtrack: the work is polynomial in the
    length of ``s`` and the size of the AST. A repetition stops as soon as
    another round reaches no new set of positions, which bounds it by the
    length of ``s`` whatever its count and even when its operand can match
    the empty string. Recursion goes only as deep as the AST is nested.
    """
    matcher = _Matcher(s)
    whole = 1 << len(s)
    for index, alternative in enumerate(alternatives(ast)):
        parts = tokens(alternative)
        # reach[j]: where token j can start, having matched tokens 0..j-1 from position 0.
        reach = [1]
        for part in parts:
            reach.append(matcher.step(part, reach[-1]))
        if not reach[-1] & whole:
            continue
        # viable[j]: the positions of reach[j] from which tokens j.. match up to the end.
        viable = [0] * len(parts) + [whole]
        for j in range(len(parts) - 1, -1, -1):
            pending = reach[j]
            while pending:
                bit = pending & -pending
                pending ^= bit
                if matcher.ends(parts[j], bit.bit_length() - 1) & viable[j + 1]:
                    viable[j] |= bit
        runs: list[int] = []
        position = 0
        for j, part in enumerate(parts):
            longest = (matcher.ends(part, position) & viable[j + 1]).bit_length() - 1
            runs.append(longest - position)
            position = longest
        return Decomposition(index, tuple(runs))
    return None


class _Matcher:
    """End-position sets for the nodes of one AST over one string.

    A set of positions is an integer with bit ``p`` set for position ``p``,
    which keeps unions cheap and every traversal in ascending order.
    """

    def __init__(self, s: str) -> None:
        self._s = s
        # Keyed by node identity: the caller's AST keeps the nodes alive, and
        # hashing a node would walk its whole subtree on every lookup.
        self._memo: dict[tuple[int, int], int] = {}

    def step(self, node: Ast, starts: int) -> int:
        """The positions where ``node`` can end when it starts at any of ``starts``."""
        out = 0
        while starts:
            bit = starts & -starts
            starts ^= bit
            out |= self.ends(node, bit.bit_length() - 1)
        return out

    def ends(self, node: Ast, start: int) -> int:
        """The positions where a match of ``node`` starting at ``start`` can end."""
        s = self._s
        if isinstance(node, Lit):
            return 1 << (start + 1) if start < len(s) and s[start] == node.char else 0
        if isinstance(node, CharClass):
            return 1 << (start + 1) if start < len(s) and node.contains(s[start]) else 0
        key = (id(node), start)
        known = self._memo.get(key)
        if known is not None:
            return known
        if isinstance(node, Concat):
            result = 1 << start
            for part in node.parts:
                result = self.step(part, result)
                if not result:
                    break
        elif isinstance(node, Alt):
            result = 0
            for option in node.options:
                result |= self.ends(option, start)
        elif isinstance(node.inner, CharClass):
            result = self._class_run(node.inner, node.min, node.max, start)
        else:
            result = self._rounds(node, start)
        self._memo[key] = result
        return result

    def _class_run(self, members: CharClass, low: int, high: int | None, start: int) -> int:
        s = self._s
        limit = len(s) - start if high is None else min(high, len(s) - start)
        run = 0
        while run < limit and members.contains(s[start + run]):
            run += 1
        if run < low:
            return 0
        return ((1 << (run - low + 1)) - 1) << (start + low)

    def _rounds(self, node: Repeat, start: int) -> int:
        current = 1 << start
        result = current if node.min == 0 else 0
        done = 0
        while current and (node.max is None or done < node.max):
            following = self.step(node.inner, current)
            done += 1
            if following == current:
                # Every later round ends at these same positions, and min <= max,
                # so a round that counts is among them.
                result |= following
                break
            if done >= node.min:
                result |= following
            current = following
        return result
