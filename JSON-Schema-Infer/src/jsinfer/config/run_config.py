"""The Run_Configuration: every setting of a run, resolved, validated, and written as TOML.

A setting is named by one key: ``seed``, ``model_bundle``, ``workers``,
``input.unwrap_arrays``, ``input.ordering_key``, ``output.inline_provenance``,
``output.certify``, ``corpus.exclude_ids``, ``techniques.<id>`` for each
registered Technique, and the name of each registered Resource_Parameter
(``ingest.chunk_size``, ``sample.fd``, ...). A flag gives a value under that
key. A configuration file gives it in a TOML table: ``[run]`` holds ``seed``,
``model_bundle`` and ``workers``; ``[input]``, ``[output]`` and ``[corpus]``
hold their options; ``[techniques]`` holds one boolean per id; ``[resources]``
holds the other Resource_Parameters.

``RunConfiguration.resolve`` gives each setting the flag's value if there is
one, otherwise the file's, otherwise the default, and records which
(Requirement 27.3). Setting one Technique changes the state of no other.

A configuration is validated whenever one is built, so no code can hold an
invalid one. Validation collects every problem and raises one ``ConfigError``
before anything is read (27.11): each problem names the setting and where its
value came from.
"""

from __future__ import annotations

import os
import tomllib
from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Final

import tomli_w

from jsinfer.config import registry, resources
from jsinfer.core import paths

DEFAULT, FILE, FLAG = "default", "file", "flag"
ORIGINS: Final = (DEFAULT, FILE, FLAG)
TECHNIQUES_PREFIX: Final = "techniques."
DEFAULT_BUNDLE: Final = "bundles/default"

_SOURCE_WORDS: Final = {DEFAULT: "default", FILE: "configuration file", FLAG: "flag"}


@dataclass(frozen=True)
class Problem:
    """One thing wrong with a configuration: the settings involved, where each value came from, and what is wrong."""

    settings: tuple[str, ...]
    sources: tuple[str, ...]
    message: str

    def __str__(self) -> str:
        named = ", ".join(f"{setting} ({_SOURCE_WORDS.get(source, source)})" for setting, source in zip(self.settings, self.sources, strict=True))
        return f"{named}: {self.message}" if named else self.message


class ConfigError(ValueError):
    """A configuration, a configuration file, or a Model_Bundle that cannot be used. It lists every problem found."""

    def __init__(self, problems: list[Problem] | str) -> None:
        self.problems: tuple[Problem, ...] = (Problem((), (), problems),) if isinstance(problems, str) else tuple(problems)
        super().__init__("\n".join(str(problem) for problem in self.problems))

    def __reduce__(self) -> tuple[Any, ...]:
        """Its own arguments, so the error comes back from a worker process as it was raised (pickle calls the class with them)."""
        return type(self), (list(self.problems),)


@dataclass(frozen=True)
class InputOptions:
    unwrap_arrays: bool = False  # treat a top-level array as one document per element
    ordering_key: str = ""  # the Path that orders documents for version detection; "" chooses one


@dataclass(frozen=True)
class OutputOptions:
    inline_provenance: bool = False  # write `x-provenance` into the schema
    certify: bool = False  # run the Kernel's check before the outputs are kept


@dataclass(frozen=True)
class CorpusOptions:
    exclude_ids: tuple[str, ...] = ()  # Schema_Corpus schemas the Corpus_Advisor must not use


def _is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _is_bool(value: Any) -> bool:
    return isinstance(value, bool)


def _ordering_key_ok(value: Any) -> bool:
    if not isinstance(value, str):
        return False
    try:
        paths.parse(value) if value else None
    except ValueError:
        return False
    return True


# The settings that are neither a Technique nor a Resource_Parameter: default, check, accepted values in words.
_PLAIN: Final[dict[str, tuple[Any, Callable[[Any], bool], str]]] = {
    "seed": (0, lambda v: _is_int(v) and v >= 0, "an integer >= 0"),
    "model_bundle": (DEFAULT_BUNDLE, lambda v: isinstance(v, str) and v != "", "a non-empty string"),
    "input.unwrap_arrays": (False, _is_bool, "true or false"),
    "input.ordering_key": ("", _ordering_key_ok, 'a Path such as "$.created", or ""'),
    "output.inline_provenance": (False, _is_bool, "true or false"),
    "output.certify": (False, _is_bool, "true or false"),
    "corpus.exclude_ids": ((), lambda v: isinstance(v, list | tuple) and all(isinstance(i, str) for i in v), "a list of strings"),
}
# Where a configuration file holds each of them, as (table, key).
_RUN_KEYS: Final = ("seed", "model_bundle", resources.WORKERS)
_TABLES: Final = ("run", "input", "output", "corpus", "techniques", "resources")


def setting_names() -> list[str]:
    """Every setting of a Run_Configuration, in code-point order."""
    return sorted([*_PLAIN, *resources.RESOURCES, *(TECHNIQUES_PREFIX + technique for technique in registry.TECHNIQUES)])


def default_settings() -> dict[str, Any]:
    """The default of every setting."""
    out: dict[str, Any] = {name: default for name, (default, _, _) in _PLAIN.items()}
    out.update(resources.defaults())
    out.update({TECHNIQUES_PREFIX + spec.id: spec.default_enabled for spec in registry.TECHNIQUES.values()})
    return out


def flatten_file(file: Mapping[str, Any]) -> tuple[dict[str, Any], list[Problem]]:
    """The settings a parsed configuration file gives, by setting name, and a problem for what is not a table or a section."""
    settings: dict[str, Any] = {}
    problems: list[Problem] = []
    for table in sorted(file):
        content = file[table]
        if table not in _TABLES:
            problems.append(Problem((table,), (FILE,), f"unknown section; the sections are {', '.join(_TABLES)}"))
        elif not isinstance(content, Mapping):
            problems.append(Problem((table,), (FILE,), "is not a table"))
        else:
            for key in sorted(content):
                if table == "run":
                    name = key if key in _RUN_KEYS else f"run.{key}"
                elif table == "resources":
                    name = key if key in resources.RESOURCES and key != resources.WORKERS else f"resources.{key}"
                else:
                    name = f"{table}.{key}"
                settings[name] = content[key]
    return settings, problems


def _unknown(name: str, source: str) -> Problem:
    return Problem((name,), (source,), "unknown setting")


def _setting_problems(settings: Mapping[str, Any], sources: Mapping[str, str]) -> list[Problem]:
    """The problems of each setting on its own. ``settings`` may hold unknown names."""
    problems: list[Problem] = []
    unregistered: list[str] = []
    for name in sorted(settings):
        value, source = settings[name], sources.get(name, DEFAULT)
        if name in _PLAIN:
            _, accepts, accepted = _PLAIN[name]
            if not accepts(value):
                problems.append(Problem((name,), (source,), f"is {value!r}, not {accepted}"))
        elif name in resources.RESOURCES:
            problem = resources.RESOURCES[name].problem(value)
            if problem is not None:
                problems.append(Problem((name,), (source,), problem))
        elif name.startswith(TECHNIQUES_PREFIX):
            technique = name[len(TECHNIQUES_PREFIX) :]
            if technique not in registry.TECHNIQUES:
                unregistered.append(name)
            elif not _is_bool(value):
                problems.append(Problem((name,), (source,), f"is {value!r}, not true or false"))
            elif value and not registry.TECHNIQUES[technique].implemented:
                problems.append(Problem((name,), (source,), f"Technique {technique} is registered but not implemented; it cannot be enabled"))
        else:
            problems.append(_unknown(name, source))
    if unregistered:
        ids = ", ".join(name[len(TECHNIQUES_PREFIX) :] for name in unregistered)
        listed = ", ".join(sorted(registry.TECHNIQUES))
        problems.append(
            Problem(tuple(unregistered), tuple(sources.get(name, DEFAULT) for name in unregistered),
                    f"not registered Technique ids: {ids}. The registered ids are: {listed}")
        )  # fmt: skip
    return problems


def check_prerequisites(settings: Mapping[str, Any], sources: Mapping[str, str]) -> list[Problem]:
    """Every pair of an enabled Technique and a prerequisite of it that is disabled, default states included (28.8)."""
    problems = []
    for technique in sorted(registry.TECHNIQUES):
        name = TECHNIQUES_PREFIX + technique
        if settings.get(name) is not True:
            continue
        for needed in registry.TECHNIQUES[technique].prerequisites:
            other = TECHNIQUES_PREFIX + needed
            if settings.get(other) is False:
                problems.append(
                    Problem((name, other), (sources.get(name, DEFAULT), sources.get(other, DEFAULT)),
                            f"Technique {technique} is enabled and its prerequisite {needed} is disabled")
                )  # fmt: skip
    return problems


def check_lsh_bands(settings: Mapping[str, Any], sources: Mapping[str, str]) -> list[Problem]:
    """The LSH bands divide the MinHash permutations: each band holds the same whole number of them (5.7)."""
    perm, bands = settings.get(resources.MINHASH_PERM), settings.get(resources.LSH_BANDS)
    if not (_is_int(perm) and _is_int(bands)) or perm < 1 or bands < 1 or perm % bands == 0:
        return []  # a value that is no count is reported on its own
    names = (resources.LSH_BANDS, resources.MINHASH_PERM)
    return [Problem(names, tuple(sources.get(name, DEFAULT) for name in names), f"{bands} bands do not divide {perm} permutations")]


CROSS_CHECKS: list[Callable[[Mapping[str, Any], Mapping[str, str]], list[Problem]]] = [check_prerequisites, check_lsh_bands]
"""Checks that relate settings to each other. Each takes the resolved settings and their sources and returns
problems. A task whose parameters constrain each other appends its check here."""


def problems_of(settings: Mapping[str, Any], sources: Mapping[str, str]) -> list[Problem]:
    """Every problem of a set of resolved settings: each setting on its own, then the cross-setting checks."""
    problems = _setting_problems(settings, sources)
    for check in CROSS_CHECKS:
        problems += check(settings, sources)
    return problems


def flag_problems(flags: Mapping[str, Any]) -> list[Problem]:
    """The problems of flags whose configuration file cannot be read.

    Each setting is checked on its own. Of the checks that relate settings, only what the flags alone decide is
    kept, and no prerequisite: which Techniques are enabled depends on the file.
    """
    settings, sources = {**default_settings(), **flags}, dict.fromkeys(flags, FLAG)
    problems = _setting_problems(settings, sources)
    for check in CROSS_CHECKS:
        if check is not check_prerequisites:
            problems += [problem for problem in check(settings, sources) if all(source == FLAG for source in problem.sources)]
    return problems


@dataclass(frozen=True)
class RunConfiguration:
    """Every setting of a run, fully resolved. Building one validates it."""

    seed: int = 0
    model_bundle: str = DEFAULT_BUNDLE
    workers: int = field(default_factory=lambda: os.cpu_count() or 1)
    input: InputOptions = field(default_factory=InputOptions)
    output: OutputOptions = field(default_factory=OutputOptions)
    corpus: CorpusOptions = field(default_factory=CorpusOptions)
    techniques: Mapping[str, bool] = field(default_factory=dict)  # one entry per registered id
    resources: Mapping[str, int | float] = field(default_factory=dict)  # one entry per Resource_Parameter but `workers`
    # Where each value came from. Not part of equality: a configuration read back from a file has every origin "file".
    provenance_of: Mapping[str, str] = field(default_factory=dict, compare=False)

    def __post_init__(self) -> None:
        given_techniques, given_resources = dict(self.techniques), dict(self.resources)
        techniques = {spec.id: spec.default_enabled for spec in registry.TECHNIQUES.values()} | given_techniques
        held = {name: value for name, value in resources.defaults().items() if name != resources.WORKERS} | given_resources
        if isinstance(self.corpus, CorpusOptions) and isinstance(self.corpus.exclude_ids, list):
            object.__setattr__(self, "corpus", CorpusOptions(tuple(self.corpus.exclude_ids)))
        object.__setattr__(self, "techniques", {name: techniques[name] for name in sorted(techniques)})
        object.__setattr__(self, "resources", {name: held[name] for name in sorted(held)})
        origins = {name: self.provenance_of.get(name, DEFAULT) for name in setting_names()}
        object.__setattr__(self, "provenance_of", origins)
        problems = problems_of(self.settings(), self.provenance_of)
        problems += [Problem((name,), (origin,), "unknown origin") for name, origin in origins.items() if origin not in ORIGINS]
        if problems:
            raise ConfigError(problems)

    def settings(self) -> dict[str, Any]:
        """Every setting by name, in code-point order."""
        out: dict[str, Any] = {
            "seed": self.seed,
            "model_bundle": self.model_bundle,
            resources.WORKERS: self.workers,
            "input.unwrap_arrays": self.input.unwrap_arrays,
            "input.ordering_key": self.input.ordering_key,
            "output.inline_provenance": self.output.inline_provenance,
            "output.certify": self.output.certify,
            "corpus.exclude_ids": self.corpus.exclude_ids,
        }
        out.update({TECHNIQUES_PREFIX + technique: state for technique, state in self.techniques.items()})
        out.update(self.resources)
        return {name: out[name] for name in sorted(out)}

    @classmethod
    def _of(cls, settings: Mapping[str, Any], origins: Mapping[str, str]) -> RunConfiguration:
        known = len(TECHNIQUES_PREFIX)
        return cls(
            seed=settings["seed"],
            model_bundle=settings["model_bundle"],
            workers=settings[resources.WORKERS],
            input=InputOptions(settings["input.unwrap_arrays"], settings["input.ordering_key"]),
            output=OutputOptions(settings["output.inline_provenance"], settings["output.certify"]),
            corpus=CorpusOptions(tuple(settings["corpus.exclude_ids"])),
            techniques={name[known:]: value for name, value in settings.items() if name.startswith(TECHNIQUES_PREFIX)},
            resources={name: settings[name] for name in resources.RESOURCES if name != resources.WORKERS},
            provenance_of=dict(origins),
        )

    @classmethod
    def resolve(cls, flags: Mapping[str, Any] | None = None, file: Mapping[str, Any] | None = None) -> RunConfiguration:
        """The configuration of a run: for each setting the flag's value, otherwise the file's, otherwise the default.

        ``flags`` maps setting names to values. ``file`` is a parsed
        configuration file (``load_config_file``). Raises one ``ConfigError``
        that lists every problem.
        """
        from_file, problems = flatten_file(file or {})
        settings, origins = default_settings(), dict.fromkeys(default_settings(), DEFAULT)
        for source, given in ((FILE, from_file), (FLAG, dict(flags or {}))):
            for name in sorted(given):
                settings[name], origins[name] = given[name], source
        problems += problems_of(settings, origins)
        if problems:
            raise ConfigError(problems)
        return cls._of(settings, origins)

    @classmethod
    def all_off(cls, flags: Mapping[str, Any] | None = None) -> RunConfiguration:
        """The configuration that disables every registered Technique, with the other settings ``flags`` gives.

        Every Decision_Point then takes its Fallback_Behavior, and the schema is the Naive_Merge of the documents
        (28.5). ``ConfigError`` for a flag that enables a Technique, and for an invalid setting.
        """
        off = {TECHNIQUES_PREFIX + technique: False for technique in registry.TECHNIQUES}
        given = dict(flags or {})
        enabled = sorted(name for name in given if name in off and given[name] is not False)
        if enabled:
            raise ConfigError([Problem((name,), (FLAG,), "every Technique is off in this configuration") for name in enabled])
        return cls.resolve({**given, **off})

    def with_flags(self, flags: Mapping[str, Any]) -> RunConfiguration:
        """This configuration with the settings ``flags`` names replaced, each recorded as coming from a flag."""
        settings, origins = self.settings(), dict(self.provenance_of)
        for name in sorted(flags):
            settings[name], origins[name] = flags[name], FLAG
        problems = problems_of(settings, origins)
        if problems:
            raise ConfigError(problems)
        return self._of(settings, origins)

    def to_toml(self) -> str:
        """The text of ``effective-config.toml``: every setting, in its section, keys in code-point order."""
        document = {
            "run": {"model_bundle": self.model_bundle, "seed": self.seed, resources.WORKERS: self.workers},
            "input": {"ordering_key": self.input.ordering_key, "unwrap_arrays": self.input.unwrap_arrays},
            "output": {"certify": self.output.certify, "inline_provenance": self.output.inline_provenance},
            "corpus": {"exclude_ids": list(self.corpus.exclude_ids)},
            "techniques": {name: self.techniques[name] for name in sorted(self.techniques)},
            "resources": {name: self.resources[name] for name in sorted(self.resources)},
        }
        return tomli_w.dumps(document)

    @classmethod
    def from_toml(cls, text: str) -> RunConfiguration:
        """The configuration a TOML text holds; settings it does not give take their defaults."""
        try:
            file = tomllib.loads(text)
        except tomllib.TOMLDecodeError as error:
            raise ConfigError(f"the configuration is not valid TOML: {error}") from None
        return cls.resolve({}, file)


def load_config_file(path: str | os.PathLike[str]) -> dict[str, Any]:
    """A configuration file, parsed. ``ConfigError`` naming the file when it cannot be read or is not valid TOML."""
    try:
        with Path(path).open("rb") as handle:
            return tomllib.load(handle)
    except OSError as error:
        raise ConfigError(f"configuration file {os.fspath(path)}: cannot be read ({error.strerror or error})") from None
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
        raise ConfigError(f"configuration file {os.fspath(path)}: not valid TOML ({error})") from None
