"""Mutation_Operators and Negative_Documents (Requirement 32).

A Negative_Document is a document the ground-truth schema rejects, made to
break one constraint and no other. A Mutation_Operator names one kind of
constraint. It finds its sites in a schema document, and at one site it
replaces the constraint with its violation form: a schema that accepts what
the constraint forbade. The Synthetic_Generator then writes documents of the
mutated schema, and those the ground truth rejects are kept, each labeled
with its operator, the ground-truth schema and the site.

The operators work on the schema document, not on its Schema_Model, so a
site is found in any schema the Validator can use. A site is a JSON Pointer
into the ground-truth document:

  operator                 site                                   owner of the site
  remove-required-field    an entry of ``required``                the object two tokens up
  add-undeclared-property  an object with ``additionalProperties: false``   the object itself
  break-co-occurrence      an entry of ``dependentRequired``       the object two tokens up
  every other operator     a keyword                              the object one token up

A mutated schema differs from the original inside the owner of its site and
nowhere else. Inside the owner, the keyword of the site is replaced and the
keywords of the violation form are added. A keyword of the form the owner
already has is not overwritten: those keywords are added as one more member
of the owner's ``allOf``, which says the same and leaves the sibling as it
was.

What is not a site, beyond what Requirement 32 criterion 1 lists:

- a ``minLength``, ``minItems`` or ``minProperties`` of 0: no value violates it;
- a closed object every name tried for the new property is declared in, by
  name or by a Pattern of ``patternProperties``;
- a ``type`` that leaves no type over (every type is listed);
- an ``enum`` or ``const`` none of whose members has another value of its
  type that is not a member (``null`` alone, both booleans);
- anything below a ``not`` or an ``if``: a constraint there is not asserted,
  and a document that breaks it need not break the schema;
- a Tagged_Union or a ``oneOf`` Exclusion_Rule one of whose branches is a
  reference: a branch is read where it is written;
- the ``dependencies`` keyword of the older drafts. The 2020-12 keywords are
  the ones looked for, whatever draft the document declares.

Everything here is a function of the ground-truth document, the
configuration and the seed (criterion 10). The streams are
``rng(seed, "mutation.sites", schema_id, operator)`` for the choice of sites
past the limit, ``rng(seed, "mutation.form", schema_id, operator, site)`` for
a choice a violation form leaves open, and the Synthetic_Generator's streams
under an identifier made of the schema identifier, the operator and the site.
"""

from __future__ import annotations

import json
from collections.abc import Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Final

import numpy as np

from jsinfer.config.resources import MUTATION_ATTEMPTS, MUTATION_SITE_LIMIT, MUTATION_TARGET, defaults
from jsinfer.core.determinism import code_point_sorted, rng, sorted_canonical_bytes
from jsinfer.core.jsonvalue import canonical_value
from jsinfer.core.schema_model import SUBSCHEMA_DICT_KEYWORDS, SUBSCHEMA_KEYWORDS, SUBSCHEMA_LIST_KEYWORDS, join_pointer, split_pointer
from jsinfer.io.load import SchemaLoadError, load_schema
from jsinfer.io.validator import CompileError, Validator
from jsinfer.learn.synth import SchemaExcluded, SyntheticGenerator

SITES_PURPOSE: Final = "mutation.sites"
FORM_PURPOSE: Final = "mutation.form"

# Where a subschema is written, in any of the drafts the Validator takes.
# ``not`` and ``if`` are left out: what is below them is not asserted, so breaking it there violates nothing.
_ONE: Final = (*(keyword for keyword in SUBSCHEMA_KEYWORDS if keyword not in ("not", "if")), "additionalItems", "unevaluatedItems", "unevaluatedProperties")
_MANY: Final = SUBSCHEMA_LIST_KEYWORDS
_NAMED: Final = (*SUBSCHEMA_DICT_KEYWORDS, "definitions", "dependentSchemas")

_TYPES: Final = ("null", "boolean", "integer", "number", "string", "array", "object")


# ---------------------------------------------------------------------------
# Reading and changing a schema document
# ---------------------------------------------------------------------------


def schema_objects(document: Any) -> list[tuple[str, dict[str, Any]]]:
    """Every schema object a schema document asserts, with its JSON Pointer, in code-point order of the pointers.

    The schemas below a ``not`` or an ``if`` are not among them.
    """
    found: dict[str, dict[str, Any]] = {}
    stack: list[tuple[str, Any]] = [("", document)]
    while stack:
        pointer, node = stack.pop()
        if not isinstance(node, dict):
            continue
        found[pointer] = node
        for keyword, value in node.items():
            here = join_pointer(pointer, keyword)
            if keyword in _ONE and isinstance(value, dict):
                stack.append((here, value))
            elif keyword in (*_MANY, "items") and isinstance(value, list):
                stack += [(join_pointer(here, index), member) for index, member in enumerate(value)]
            elif keyword in _NAMED and isinstance(value, dict):
                stack += [(join_pointer(here, name), member) for name, member in value.items()]
    return [(pointer, found[pointer]) for pointer in code_point_sorted(found)]


def _copy(value: Any) -> Any:
    """A copy that shares nothing with the value, and no part of it with another part: a change in one place stays there."""
    if isinstance(value, dict):
        return {name: _copy(member) for name, member in value.items()}
    if isinstance(value, list):
        return [_copy(member) for member in value]
    return value


def at(document: Any, pointer: str) -> Any:
    """What a JSON Pointer names in a document. ``KeyError`` when it names nothing."""
    here = document
    for token in split_pointer(pointer):
        try:
            here = here[int(token)] if isinstance(here, list) else here[token]
        except (KeyError, IndexError, ValueError, TypeError):
            raise KeyError(pointer) from None
    return here


def _parent(pointer: str, levels: int = 1) -> str:
    """The pointer ``levels`` tokens up."""
    tokens = split_pointer(pointer)
    return join_pointer("", *tokens[: len(tokens) - levels])


def _last(pointer: str) -> str:
    return split_pointer(pointer)[-1]


def _key(value: Any) -> bytes:
    """Equal for two values exactly when they are equal as JSON: ``1`` and ``1.0`` are, ``1`` and ``true`` are not."""
    return sorted_canonical_bytes(canonical_value(value))


def _same(a: Any, b: Any) -> bool:
    return _key(a) == _key(b)


def _is_number(value: Any) -> bool:
    return isinstance(value, int | float) and not isinstance(value, bool)


def _is_count(value: Any) -> bool:
    """A non-negative whole number, as a length or count bound is; ``2.0`` is one."""
    return _is_number(value) and value >= 0 and value == int(value)


def _names(value: Any) -> list[str] | None:
    """The value as a list of distinct property names, or ``None`` when it is not one."""
    if isinstance(value, list) and all(isinstance(name, str) for name in value) and len(set(value)) == len(value):
        return list(value)
    return None


def _add(owner: dict[str, Any], form: Mapping[str, Any]) -> None:
    """Add the keywords of a violation form to a schema object, as a member of ``allOf`` when one is there already."""
    if not any(keyword in owner for keyword in form):
        owner.update(_copy(dict(form)))
        return
    held = owner.get("allOf")
    owner["allOf"] = [*(held if isinstance(held, list) else []), _copy(dict(form))]


def _replace(owner: dict[str, Any], keyword: str, form: Mapping[str, Any]) -> None:
    """Replace one keyword of a schema object with a violation form."""
    del owner[keyword]
    _add(owner, form)


# ---------------------------------------------------------------------------
# The operators
# ---------------------------------------------------------------------------

Finder = Callable[[str, dict[str, Any]], list[str]]
Form = Callable[[dict[str, Any], str, np.random.Generator], None]


@dataclass(frozen=True)
class MutationOperator:
    """One kind of violation: where it applies in a schema document and what it puts there."""

    name: str
    _find: Finder
    """The sites in one schema object, given its pointer."""
    _form: Form
    """Changes the owner of a site, in a copy of the document, into its violation form."""
    _levels: int = 1
    """How many tokens above a site its owner is."""

    def sites(self, schema: Any) -> list[str]:
        """The JSON Pointers of the applicable sites of a schema document, in code-point order."""
        return code_point_sorted(site for pointer, owner in schema_objects(schema) for site in self._find(pointer, owner))

    def owner(self, site: str) -> str:
        """The pointer of the schema object a mutation at the site changes; nothing outside it changes."""
        return _parent(site, self._levels)

    def apply(self, schema: Any, site: str, stream: np.random.Generator | None = None) -> Any:
        """A copy of the schema document with the site in its violation form.

        ``stream`` settles what the form leaves open (which Tuple positions, which branch, which implied field);
        without one a fixed stream is used. ``ValueError`` when the pointer is not a site of the operator.
        """
        if site not in self.sites(schema):
            raise ValueError(f"{site!r} is not a site of {self.name}")
        mutated = _copy(schema)
        self._form(at(mutated, self.owner(site)), site, stream if stream is not None else rng(0, FORM_PURPOSE, self.name, site))
        return mutated


def _keyword_sites(keywords: Sequence[str], applies: Callable[[str, Any, dict[str, Any]], bool]) -> Finder:
    def find(pointer: str, owner: dict[str, Any]) -> list[str]:
        return [join_pointer(pointer, keyword) for keyword in keywords if keyword in owner and applies(keyword, owner[keyword], owner)]

    return find


# (a) remove a required field ------------------------------------------------


def _required_sites(pointer: str, owner: dict[str, Any]) -> list[str]:
    names = _names(owner.get("required"))
    if names is None or not isinstance(owner.get("properties", {}), dict):
        return []
    return [join_pointer(pointer, "required", index) for index in range(len(names))]


def _remove_required(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    name = owner["required"][int(_last(site))]
    owner["required"] = [other for other in owner["required"] if other != name]
    if not owner["required"]:
        del owner["required"]  # an empty list is not a schema in draft 4
    owner["properties"] = {**owner.get("properties", {}), name: False}


# (b) add an undeclared property --------------------------------------------


def _closed_sites(pointer: str, owner: dict[str, Any]) -> list[str]:
    shaped = isinstance(owner.get("properties", {}), dict) and _names(owner.get("required", [])) is not None
    return [pointer] if owner.get("additionalProperties") is False and shaped and _undeclared_name(owner) is not None else []


_NEW_NAMES: Final = ("undeclared", "undeclared_1", "undeclared_2", "Undeclared", "x-undeclared", "0", "_", "\u00e9")


def _undeclared_name(owner: dict[str, Any]) -> str | None:
    """A name the object declares neither by name nor by a Pattern: the first of a few, ``None`` when each is declared."""
    validator = Validator()
    patterns = owner.get("patternProperties")

    def declared(name: str) -> bool:
        if name in owner.get("properties", {}):
            return True
        for pattern in patterns if isinstance(patterns, dict) else ():
            try:
                if validator.matches_pattern(pattern, name):
                    return True
            except CompileError:
                continue
        return False

    return next((name for name in _NEW_NAMES if not declared(name)), None)


def _add_undeclared(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    name = _undeclared_name(owner)
    assert name is not None  # it is a site
    owner["properties"] = {**owner.get("properties", {}), name: True}
    owner["required"] = [*owner.get("required", []), name]


# (c) change the type --------------------------------------------------------


def _other_types(value: Any) -> list[str]:
    """The types no value of the declared ones has. An integer is a number, so neither is left when one is declared."""
    declared = [value] if isinstance(value, str) else value if isinstance(value, list) else None
    if declared is None or not all(isinstance(name, str) and name in _TYPES for name in declared):
        return []
    numeric = ("integer", "number") if "integer" in declared or "number" in declared else ()
    return [name for name in _TYPES if name not in declared and name not in numeric]


def _change_type(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    others = _other_types(owner["type"])
    owner["type"] = others[0] if len(others) == 1 else others


# (d) an enum value that is no member ----------------------------------------


def _members(owner: dict[str, Any], keyword: str) -> list[Any] | None:
    value = owner[keyword]
    if keyword == "const":
        return [value]
    return value if isinstance(value, list) and value else None


def _fresh(members: list[Any]) -> Any:
    """A value of the type of the first member that has one outside the members. ``KeyError`` when there is none."""
    keys = {_key(member) for member in members}
    for member in members:
        candidates: Iterator[Any]
        if member is None:
            continue
        if isinstance(member, bool):
            candidates = iter([not member])
        elif _is_number(member):
            top = max(other for other in members if _is_number(other))
            candidates = iter([int(top) + 1 if abs(top) < 2**53 else 0, *range(1, len(members) + 2)])
        elif isinstance(member, str):
            candidates = (member + "x" * count for count in range(1, len(members) + 2))
        elif isinstance(member, list):
            candidates = ([*member, *[None] * count] for count in range(1, len(members) + 2))
        else:
            candidates = ({**member, **{"x" * length: None for length in range(1, count + 1)}} for count in range(1, len(member) + len(members) + 2))
        for candidate in candidates:
            if _key(candidate) not in keys:
                return candidate
    raise KeyError("no value of a member's type is outside the members")


def _has_fresh(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    members = _members(owner, keyword)
    if members is None:
        return False
    try:
        _fresh(members)
    except (KeyError, TypeError, ValueError):
        return False
    return True


def _enum_non_member(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    keyword = _last(site)
    fresh = _fresh(_members(owner, keyword) or [])
    del owner[keyword]
    # The other of the two keywords stays as it is when the object has both.
    owner.update({"enum": [fresh]} if "const" in owner else {"const": fresh})


# (e), (f), (n) Pattern, Format, uniqueItems ---------------------------------


def _negate(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    keyword = _last(site)
    form: dict[str, Any] = {"not": {keyword: owner[keyword]}}
    _replace(owner, keyword, {"type": "string", **form} if keyword == "format" else form)


# (g) numeric bounds ---------------------------------------------------------

_OPPOSITE: Final = {"maximum": "exclusiveMinimum", "minimum": "exclusiveMaximum", "exclusiveMaximum": "minimum", "exclusiveMinimum": "maximum"}


def _numeric_site(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    return _is_number(value) and (keyword != "multipleOf" or value > 0)


def _numeric_bound(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    keyword = _last(site)
    if keyword == "multipleOf":
        _negate(owner, site, stream)
    else:
        _replace(owner, keyword, {_OPPOSITE[keyword]: owner[keyword]})


# (h), (i) length and count bounds -------------------------------------------


def _count_site(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    return _is_count(value) and (keyword.startswith("max") or value > 0)


def _count_bound(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    keyword = _last(site)
    bound = int(owner[keyword])
    _replace(owner, keyword, {"min" + keyword[3:]: bound + 1} if keyword.startswith("max") else {"max" + keyword[3:]: bound - 1})


# (j) Tuple positions --------------------------------------------------------


def _differing_pairs(positions: list[Any]) -> list[tuple[int, int]]:
    keys = [_key(position) for position in positions]
    return [(i, j) for i in range(len(keys)) for j in range(i + 1, len(keys)) if keys[i] != keys[j]]


def _tuple_site(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    return isinstance(value, list) and all(isinstance(position, dict | bool) for position in value) and bool(_differing_pairs(value))


def _reorder_tuple(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    positions = owner["prefixItems"]
    pairs = _differing_pairs(positions)
    i, j = pairs[int(stream.integers(len(pairs)))]
    positions[i], positions[j] = positions[j], positions[i]


# (k) Tagged_Union -----------------------------------------------------------


def _fixed(schema: Any) -> tuple[str, Any] | None:
    """The keyword that fixes a property to one value, and the value."""
    if isinstance(schema, dict) and "const" in schema:
        return "const", schema["const"]
    if isinstance(schema, dict) and isinstance(schema.get("enum"), list) and len(schema["enum"]) == 1:
        return "enum", schema["enum"][0]
    return None


def _discriminator(branches: Any) -> str | None:
    """The property every branch fixes to a value of its own: the first such name in code-point order."""
    if not isinstance(branches, list) or len(branches) < 2:
        return None
    if not all(isinstance(branch, dict) and isinstance(branch.get("properties"), dict) for branch in branches):
        return None
    for name in code_point_sorted(branches[0]["properties"]):
        fixed = [_fixed(branch["properties"].get(name)) for branch in branches]
        if all(entry is not None for entry in fixed) and len({_key(entry[1]) for entry in fixed if entry is not None}) == len(branches):
            return name
    return None


def _union_site(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    return _discriminator(value) is not None


def _pair_discriminator(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    branches = owner[_last(site)]
    name = _discriminator(branches)
    changed = int(stream.integers(len(branches)))
    other = int(stream.integers(len(branches) - 1))
    other += other >= changed
    value = _copy(_fixed(branches[other]["properties"][name])[1])  # type: ignore[index]
    tag = branches[changed]["properties"][name]
    tag.update({"const": value} if "const" in tag else {"enum": [value]})


# (l) Co_Occurrence_Rule -----------------------------------------------------


def _dependent_sites(pointer: str, owner: dict[str, Any]) -> list[str]:
    entries = owner.get("dependentRequired")
    if not isinstance(entries, dict):
        return []
    return [join_pointer(pointer, "dependentRequired", name) for name, implied in entries.items() if _names(implied)]


def _break_co_occurrence(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    name = _last(site)
    implied = owner["dependentRequired"].pop(name)
    if not owner["dependentRequired"]:
        del owner["dependentRequired"]
    _add(owner, {"required": [name], "not": {"required": [implied[int(stream.integers(len(implied)))]]}})


# (m) Exclusion_Rule ---------------------------------------------------------


def _groups(branches: Any) -> list[list[str]] | None:
    """The field groups of a ``oneOf`` Exclusion_Rule: each branch requires one, and may declare other fields ``false`` and name the type ``object``."""
    if not isinstance(branches, list) or len(branches) < 2:
        return None
    groups: list[list[str]] = []
    for branch in branches:
        names = _names(branch.get("required")) if isinstance(branch, dict) else None
        if not names or any(keyword not in ("required", "properties", "type") for keyword in branch) or branch.get("type", "object") not in ("object", ["object"]):
            return None
        declared = branch.get("properties", {})
        if not isinstance(declared, dict) or any(schema is not False for schema in declared.values()) or any(name in declared for name in names):
            return None
        groups.append(names)
    return groups if len({tuple(sorted(group)) for group in groups}) == len(groups) else None


def _exclusion_site(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    if keyword == "oneOf":
        return _groups(value) is not None
    names = _names(value.get("required")) if isinstance(value, dict) and list(value) == ["required"] else None
    return names is not None and len(names) >= 2


def _combine_exclusive(owner: dict[str, Any], site: str, stream: np.random.Generator) -> None:
    keyword = _last(site)
    if keyword == "not":
        _replace(owner, "not", {"required": list(owner["not"]["required"])})
        return
    groups = _groups(owner["oneOf"]) or []
    first = int(stream.integers(len(groups)))
    second = int(stream.integers(len(groups) - 1))
    second += second >= first
    low, high = sorted((first, second))
    owner["oneOf"] = [{"required": [*groups[low], *(name for name in groups[high] if name not in groups[low])]}]


def _is(expected: Any) -> Callable[[str, Any, dict[str, Any]], bool]:
    return lambda keyword, value, owner: isinstance(value, type(expected)) and value == expected


def _is_text(keyword: str, value: Any, owner: dict[str, Any]) -> bool:
    return isinstance(value, str)


OPERATORS: Final[tuple[MutationOperator, ...]] = (
    MutationOperator("remove-required-field", _required_sites, _remove_required, 2),
    MutationOperator("add-undeclared-property", _closed_sites, _add_undeclared, 0),
    MutationOperator("change-type", _keyword_sites(("type",), lambda keyword, value, owner: bool(_other_types(value))), _change_type),
    MutationOperator("enum-non-member", _keyword_sites(("const", "enum"), _has_fresh), _enum_non_member),
    MutationOperator("violate-pattern", _keyword_sites(("pattern",), _is_text), _negate),
    MutationOperator("violate-format", _keyword_sites(("format",), _is_text), _negate),
    MutationOperator(
        "violate-numeric-bound",
        _keyword_sites(("exclusiveMaximum", "exclusiveMinimum", "maximum", "minimum", "multipleOf"), _numeric_site),
        _numeric_bound,
    ),
    MutationOperator("violate-length-bound", _keyword_sites(("maxLength", "minLength"), _count_site), _count_bound),
    MutationOperator("violate-count-bound", _keyword_sites(("maxItems", "maxProperties", "minItems", "minProperties"), _count_site), _count_bound),
    MutationOperator("reorder-tuple-positions", _keyword_sites(("prefixItems",), _tuple_site), _reorder_tuple),
    MutationOperator("pair-discriminator", _keyword_sites(("anyOf", "oneOf"), _union_site), _pair_discriminator),
    MutationOperator("break-co-occurrence", _dependent_sites, _break_co_occurrence, 2),
    MutationOperator("combine-exclusive-fields", _keyword_sites(("not", "oneOf"), _exclusion_site), _combine_exclusive),
    MutationOperator("duplicate-element", _keyword_sites(("uniqueItems",), _is(True)), _negate),
)
"""The fourteen operators of Requirement 32 criterion 1, (a) to (n), in the order every result follows."""

OPERATOR_NAMES: Final = tuple(operator.name for operator in OPERATORS)


def operator(name: str) -> MutationOperator:
    """The operator of a name. ``KeyError`` for a name that is not registered."""
    return OPERATORS[OPERATOR_NAMES.index(name)] if name in OPERATOR_NAMES else _unknown(name)


def _unknown(name: str) -> MutationOperator:
    raise KeyError(f"{name!r} is not a Mutation_Operator; the operators are {', '.join(OPERATOR_NAMES)}")


# ---------------------------------------------------------------------------
# The mutated schemas of a ground-truth schema
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Skip:
    """An operator with no applicable site in a schema (criterion 6)."""

    schema_id: str
    operator: str


@dataclass(frozen=True)
class Mutated:
    """A ground-truth schema with one site in its violation form."""

    operator: str
    schema_id: str
    site: str
    schema: Any


def _resources(resources: Mapping[str, Any] | None) -> dict[str, Any]:
    return {**defaults(), **(resources or {})}


def select_sites(op: MutationOperator, schema: Any, schema_id: str, seed: int, limit: int) -> list[str]:
    """The sites an operator is applied at: every one, or a seeded subset of ``limit`` of them (criterion 9)."""
    sites = op.sites(schema)
    if len(sites) <= limit:
        return sites
    chosen = rng(seed, SITES_PURPOSE, schema_id, op.name).choice(len(sites), size=limit, replace=False)
    return [sites[index] for index in sorted(int(index) for index in chosen)]


def mutated_schemas(truth: Any, schema_id: str, seed: int, resources: Mapping[str, Any] | None = None) -> tuple[list[Mutated], list[Skip]]:
    """One mutated schema per selected site of each operator, in operator order and then site order, and the skips."""
    limit = int(_resources(resources)[MUTATION_SITE_LIMIT])
    mutated: list[Mutated] = []
    skips: list[Skip] = []
    for op in OPERATORS:
        sites = select_sites(op, truth, schema_id, seed, limit)
        if not sites:
            skips.append(Skip(schema_id, op.name))
        for site in sites:
            mutated.append(Mutated(op.name, schema_id, site, op.apply(truth, site, rng(seed, FORM_PURPOSE, schema_id, op.name, site))))
    return mutated, skips


# ---------------------------------------------------------------------------
# Negative_Documents
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Negative:
    """A document the ground-truth schema rejects, with its label (criterion 5)."""

    document: Any
    operator: str
    schema_id: str
    site: str


@dataclass(frozen=True)
class Unproductive:
    """An operator none of whose mutated schemas gave a Negative_Document for a schema (criterion 7)."""

    schema_id: str
    operator: str
    attempted: int
    """The candidate documents generated over all its mutated schemas."""


@dataclass(frozen=True)
class Negatives:
    """What the operators gave for one ground-truth schema."""

    schema_id: str
    negatives: tuple[Negative, ...]
    """In operator order, then site order, then the order they were generated in."""
    skips: tuple[Skip, ...]
    unproductive: tuple[Unproductive, ...]
    mutated: tuple[Mutated, ...]


def generation_id(schema_id: str, operator_name: str, site: str) -> str:
    """The identifier the Synthetic_Generator's streams of one mutated schema are keyed by."""
    return json.dumps([schema_id, operator_name, site], ensure_ascii=False, separators=(",", ":"))


def _candidates(one: Mutated, seed: int, budget: int, generator: SyntheticGenerator) -> Iterator[Any]:
    """Up to ``budget`` documents of a mutated schema; fewer, or none, when the generator gives it up."""
    try:
        # A partially supported schema is generated from what the Schema_Loader kept of it.
        model = load_schema(_copy(one.schema))
    except (SchemaLoadError, RecursionError):
        return
    documents = generator.documents(model, budget, (seed, generation_id(one.schema_id, one.operator, one.site), 0))
    while True:
        try:
            yield next(documents)
        except (StopIteration, SchemaExcluded, RecursionError):
            return


def negatives(
    truth: Any,
    schema_id: str,
    seed: int,
    resources: Mapping[str, Any] | None = None,
    generator: SyntheticGenerator | None = None,
    validator: Validator | None = None,
) -> Negatives:
    """The Negative_Documents of a ground-truth schema document (criteria 2 to 7, 9 and 10).

    Each mutated schema is generated from until ``mutation.target`` distinct documents the ground truth rejects
    are kept or ``mutation.attempts`` candidates were generated. ``resources`` gives the ``mutation.*`` and
    ``synth.*`` Resource_Parameters, the defaults where it is silent. Raises ``CompileError`` when the Validator
    cannot compile the ground truth: nothing can then be said to be rejected by it.
    """
    settings = _resources(resources)
    target, budget = int(settings[MUTATION_TARGET]), int(settings[MUTATION_ATTEMPTS])
    validator = validator or Validator()
    generator = generator or SyntheticGenerator(resources=settings)
    compiled = validator.compile(truth)
    mutated, skips = mutated_schemas(truth, schema_id, seed, settings)
    kept: list[Negative] = []
    unproductive: list[Unproductive] = []
    for op in OPERATORS:
        attempted, before = 0, len(kept)
        for one in (entry for entry in mutated if entry.operator == op.name):
            seen: set[bytes] = set()
            for candidate in _candidates(one, seed, budget, generator):
                attempted += 1
                key = _key(candidate)
                # Only the Validator's answer for the ground truth, with format asserted, makes a document a negative.
                if key not in seen and not validator.is_valid(compiled, candidate):
                    seen.add(key)
                    kept.append(Negative(candidate, op.name, schema_id, one.site))
                    if len(seen) == target:
                        break
        if len(kept) == before and any(entry.operator == op.name for entry in mutated):
            unproductive.append(Unproductive(schema_id, op.name, attempted))
    return Negatives(schema_id, tuple(kept), tuple(skips), tuple(unproductive), tuple(mutated))
