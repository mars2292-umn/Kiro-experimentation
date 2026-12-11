"""Property 45: invalid configurations stop before ingestion (Requirements 27.11, 28.9, 29.11).

A valid configuration is given one or more faults: an unknown setting, a
value of the wrong type, a value outside its range (a worker count or a
sample size below 1 among them), or a Technique id that is not registered,
each through a flag or through the configuration file.
``RunConfiguration.resolve`` must raise one ``ConfigError`` that names every
offending setting with its source, and lists the registered ids when an id
is unknown. For the library that raise is the property's "exits non-zero".
A spy on file opening shows that nothing was read on the way.

Unparseable configuration files, unloadable Model_Bundles, prerequisite
problems and unimplemented Techniques are covered by unit tests, and the exit
status of the command line by its integration tests.
"""

from __future__ import annotations

import sys
from typing import Any

import pytest
from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config import registry
from jsinfer.config.run_config import ConfigError, RunConfiguration
from tests.strategies import as_config_file, invalid_settings, setting_values

OPENED: list[str] = []
WATCHING = [False]


def _spy(event: str, arguments: tuple[Any, ...]) -> None:
    if WATCHING[0] and event == "open":
        OPENED.append(str(arguments[0]))


sys.addaudithook(_spy)  # an audit hook cannot be removed; it records only while a test is watching


# Feature: json-schema-inference, Property 45: Invalid configurations stop before ingestion
@given(
    valid=setting_values(),
    faults=st.lists(invalid_settings(), min_size=1, max_size=4, unique_by=lambda fault: fault[0]),
    data=st.data(),
)
def test_invalid_configurations_stop_before_ingestion(valid: dict[str, Any], faults: list[tuple[str, Any, str]], data: st.DataObject) -> None:
    flags = {name: value for name, value in valid.items() if data.draw(st.booleans(), label=f"flag {name}")}
    file = {name: value for name, value in valid.items() if name not in flags}
    source_of: dict[str, str] = {}
    for name, value, _ in faults:
        through_flag = data.draw(st.booleans(), label=f"fault {name} by flag")
        (flags if through_flag else file)[name] = value
        (file if through_flag else flags).pop(name, None)
        source_of[name] = "flag" if through_flag else "configuration file"

    OPENED.clear()
    WATCHING[0] = True
    try:
        with pytest.raises(ConfigError) as raised:
            RunConfiguration.resolve(flags, as_config_file(file))
    finally:
        WATCHING[0] = False
    assert OPENED == [], "a file was opened while an invalid configuration was being refused"

    error = raised.value
    named = {setting: source for problem in error.problems for setting, source in zip(problem.settings, problem.sources, strict=True)}
    text = str(error)
    for name, value, kind in faults:
        shown = name if name in named else f"resources.{name}" if f"resources.{name}" in named else f"run.{name}"
        assert shown in named, (name, text)
        assert {"flag": "flag", "file": "configuration file"}[named[shown]] == source_of[name]
        assert f"{shown} ({source_of[name]})" in text
        problem = next(problem for problem in error.problems if shown in problem.settings)
        if kind == "unknown":
            assert problem.message == "unknown setting"
        elif kind == "technique":
            assert "The registered ids are: " + ", ".join(sorted(registry.technique_ids())) in problem.message
            assert name.removeprefix("techniques.") in problem.message
        elif kind == "range":
            assert ">= " in problem.message and repr(value) in problem.message
        else:
            assert repr(value) in problem.message and ", not " in problem.message
    # Unregistered ids share one problem, however many there are.
    assert sum(1 for problem in error.problems if "not registered Technique ids" in problem.message) == (
        1 if any(kind == "technique" for _, _, kind in faults) else 0
    )
    # Nothing but the injected faults is reported.
    assert set(named) == {name if name in named else f"resources.{name}" if f"resources.{name}" in named else f"run.{name}" for name, _, _ in faults}
