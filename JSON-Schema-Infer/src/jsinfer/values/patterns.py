"""The safe regex AST: the Pattern_Fragment as data, its printer, and its normal form.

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
which ``repeat`` builds.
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
        if not _is_count(self.min) or not (self.max is None or _is_count(self.max)):
            raise ValueError(f"repetition bounds are non-negative integers, got {self.min!r} and {self.max!r}")
        if self.max is None:
            if self.min > 1:
                raise ValueError(f"the Pattern_Fragment has no {{m,}}: an unbounded repetition starts at 0 or 1, got {self.min}")
        elif self.min > self.max:
            raise ValueError(f"repetition {{{self.min},{self.max}}} has m > n")


Ast: TypeAlias = Lit | CharClass | Concat | Alt | Repeat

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
