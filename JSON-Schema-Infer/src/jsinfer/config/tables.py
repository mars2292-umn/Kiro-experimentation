"""Configuration files made of TOML tables: ``train.toml`` and ``bench.toml``.

A setting is named ``<table>.<key>`` and described by a ``Setting``. The tables ``techniques`` and ``resources`` hold
what the registries of the Techniques and of the Resource_Parameters describe, so one registered later needs no
change here. ``workers`` is a setting of the table ``run`` and not of ``resources``.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping
from dataclasses import dataclass
from typing import Any, Final

from jsinfer.config import registry, resources
from jsinfer.config.run_config import FILE, TECHNIQUES_PREFIX, ConfigError, Problem, default_settings, problems_of

TECHNIQUES_TABLE: Final = TECHNIQUES_PREFIX[:-1]
RESOURCES_TABLE: Final = "resources"
REQUIRED: Final = object()
"""The default of a setting a file must give."""


@dataclass(frozen=True)
class Setting:
    """One setting of a configuration file."""

    name: str  # `<table>.<key>`
    default: Any  # as it would stand in the file; None for a setting that is absent
    problem: Callable[[Any], str | None]  # why a value given is not one of the setting


def accepts(accepted: str, test: Callable[[Any], bool]) -> Callable[[Any], str | None]:
    """The ``problem`` of a setting whose accepted values the words describe."""
    return lambda value: None if test(value) else f"is {value!r}, not {accepted}"


def is_names(value: Any) -> bool:
    """Whether a value is a list of one or more non-empty strings."""
    return isinstance(value, list) and value != [] and all(isinstance(name, str) and name for name in value)


def flatten(tables: Mapping[str, Any]) -> dict[str, Any]:
    """The settings of a parsed file by name. A top-level key that is no table stays, to be reported as unknown."""
    settings: dict[str, Any] = {}
    for table, content in tables.items():
        settings |= {f"{table}.{key}": value for key, value in content.items()} if isinstance(content, dict) else {table: content}
    return settings


def table_of(settings: Mapping[str, Any], table: str) -> dict[str, Any]:
    """The settings of one table, by key."""
    return {name[len(table) + 1 :]: value for name, value in settings.items() if name.startswith(f"{table}.")}


def _registry_problems(given: Mapping[str, Any]) -> list[Problem]:
    """What is wrong with the Techniques and Resource_Parameters given, by the checks a Run_Configuration makes."""
    prefix, problems, held = f"{RESOURCES_TABLE}.", [], {}
    for name, value in given.items():
        bare = name.removeprefix(prefix)
        if not name.startswith(prefix):
            held[name] = value
        elif bare in resources.RESOURCES and bare != resources.WORKERS:
            held[bare] = value
        else:
            problems.append(Problem((name,), (FILE,), "unknown setting"))
    return problems + problems_of({**default_settings(), **held}, dict.fromkeys(held, FILE))


def resolve(given: Mapping[str, Any], specs: Mapping[str, Setting], registries: Collection[str]) -> dict[str, Any]:
    """Every setting by name, the ones not given at their defaults. One ``ConfigError`` names every offending setting.

    ``registries`` names which of the tables ``techniques`` and ``resources`` the file has.
    """
    tables = {*registries, *(name.partition(".")[0] for name in specs)}
    in_registries, problems = {}, []
    for name in sorted(given):
        table = name.partition(".")[0]
        if table not in tables:
            problems.append(Problem((name,), (FILE,), f"unknown table; the tables are {', '.join(sorted(tables))}"))
        elif table in registries:
            in_registries[name] = given[name]
        elif name not in specs:
            problems.append(Problem((name,), (FILE,), "unknown setting"))
        elif (problem := specs[name].problem(given[name])) is not None:
            problems.append(Problem((name,), (FILE,), problem))
    problems += [Problem((name,), (FILE,), "is missing") for name, one in sorted(specs.items()) if one.default is REQUIRED and name not in given]
    problems += _registry_problems(in_registries)
    if problems:
        raise ConfigError(problems)
    held = {name: one.default for name, one in specs.items()}
    if TECHNIQUES_TABLE in registries:
        held |= {TECHNIQUES_PREFIX + name: spec.default_enabled for name, spec in registry.TECHNIQUES.items()}
    if RESOURCES_TABLE in registries:
        held |= {f"{RESOURCES_TABLE}.{name}": default for name, default in resources.defaults().items() if name != resources.WORKERS}
    held |= given
    return {name: held[name] for name in sorted(held)}
