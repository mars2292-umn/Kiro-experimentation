"""Property 44: configuration round trip and precedence (Requirements 27.3, 27.4).

Round trip: a Run_Configuration written as TOML and read back is an equal
configuration, and writing that one gives the same text.

Precedence: each setting is given, independently, by a flag, by the
configuration file, by both, or by neither. The resolved value is the
flag's, otherwise the file's, otherwise the default, and the recorded origin
says which.
"""

from __future__ import annotations

from typing import Any

from hypothesis import given
from hypothesis import strategies as st

from jsinfer.config import resources
from jsinfer.config.run_config import RunConfiguration, default_settings, setting_names
from tests.strategies import as_config_file, run_configs, setting_values


# Feature: json-schema-inference, Property 44: Configuration round trip and precedence
@given(config=run_configs(), from_flags=setting_values(), from_file=setting_values(), data=st.data())
def test_configuration_round_trip_and_precedence(
    config: RunConfiguration, from_flags: dict[str, Any], from_file: dict[str, Any], data: st.DataObject
) -> None:
    # Round trip.
    text = config.to_toml()
    again = RunConfiguration.from_toml(text)
    assert again == config and again.settings() == config.settings()
    assert again.to_toml() == text

    # Precedence. The settings a cross-setting check ties together (Technique states by their prerequisites, the LSH
    # bands and the MinHash permutations by divisibility) are taken from one draw, so that the flag and the file do
    # not disagree about them; every other setting is assigned to the flag, the file, both or neither on its own.
    def tied(name: str) -> bool:
        return name.startswith("techniques.") or name in (resources.MINHASH_PERM, resources.LSH_BANDS)

    toggles = {name: value for name, value in from_flags.items() if tied(name)}
    flags = {name: value for name, value in from_flags.items() if not tied(name)}
    file = {name: value for name, value in from_file.items() if not tied(name)}
    for name in sorted(toggles):
        where = data.draw(st.sampled_from(["flag", "file", "both"]), label=name)
        if where in ("flag", "both"):
            flags[name] = toggles[name]
        if where in ("file", "both"):
            file[name] = toggles[name]
    resolved = RunConfiguration.resolve(flags, as_config_file(file))
    defaults, settings = default_settings(), resolved.settings()
    assert sorted(settings) == setting_names() == sorted(resolved.provenance_of)
    for name in setting_names():
        expected = flags[name] if name in flags else file[name] if name in file else defaults[name]
        origin = "flag" if name in flags else "file" if name in file else "default"
        held = list(settings[name]) if isinstance(settings[name], tuple) else settings[name]
        wanted = list(expected) if isinstance(expected, tuple) else expected
        assert held == wanted and type(held) is type(wanted), name
        assert resolved.provenance_of[name] == origin, name
    # The same settings given only by flags, or only by the file, are the same configuration.
    merged = {**file, **flags}
    assert RunConfiguration.resolve(merged) == resolved == RunConfiguration.resolve({}, as_config_file(merged))
