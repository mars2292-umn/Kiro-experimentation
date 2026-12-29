"""The Decision_Point table against sub-task 12.2 and the design's table (Requirements 28.1, 28.3)."""

from __future__ import annotations

import ast
import dataclasses
import json
import subprocess
import sys

import pytest

from jsinfer.config import registry
from tests.conftest import REPO_ROOT

# Each kind's serving Techniques in priority order, written out from the design's Decision_Point table.
SERVING = {
    "record_or_map": ("decide.dm_record_map", "decide.mdl"),
    "record_map_partition": ("structure.hybrid_record_map",),
    "closed_or_open_record": ("decide.dm_closed_record", "decide.mdl"),
    "variant_grouping": ("variants.minhash_lsh", "variants.dbscan", "variants.hdbscan", "variants.bernoulli_mixture"),
    "merge_or_split": ("decide.dm_merge_split", "decide.mdl"),
    "field_groups": ("groups.fpgrowth_slim", "groups.bmf"),
    "tuple_or_list": ("decide.dm_tuple_list", "decide.mdl"),
    "array_pattern": ("structure.array_grammar",),
    "shared_definition": ("structure.shared_defs", "structure.recursion"),
    "cooccurrence_rule": ("rules.cooccurrence",),
    "discriminator": ("rules.decision_trees",),
    "exclusion_rule": ("rules.exclusion",),
    "key": ("rules.keys",),
    "reference": ("rules.fd_ind",),
    "fd": ("rules.fd_ind",),
    "string_constraint": (
        "values.latent_type",
        "values.format",
        "values.semantic_type",
        "corpus.name_suggest",
        "corpus.cf_suggest",
        "values.pattern",
    ),
    "closed_or_open_enum": ("decide.dm_closed_enum", "values.enum_estimation"),
    "bound": ("values.bounds",),
    "document_outlier": ("robust.isolation_forest", "robust.lof"),
    "value_exception": ("robust.mdl_exceptions",),
    "version_split": ("robust.change_point",),
    "suggestion": ("corpus.name_suggest", "corpus.cf_suggest"),
    "relaxation": ("decide.mdl",),
    "judgment_model": ("decide.weak_supervision",),
}

# The constant each kind's Fallback_Behavior returns.
FALLBACK = {
    "record_or_map": "record",
    "record_map_partition": "no_partition",
    "closed_or_open_record": "open",
    "variant_grouping": "one_variant",
    "merge_or_split": "split",
    "field_groups": "none",
    "tuple_or_list": "list",
    "array_pattern": "plain_array",
    "shared_definition": "inline",
    "cooccurrence_rule": "none",
    "discriminator": "none",
    "exclusion_rule": "none",
    "key": "none",
    "reference": "none",
    "fd": "none",
    "string_constraint": "none",
    "closed_or_open_enum": "open",
    "bound": "omit",
    "document_outlier": "not_flagged",
    "value_exception": "widen",
    "version_split": "single_schema",
    "suggestion": "none",
    "relaxation": "candidate_order",
    "judgment_model": "synthetic_only",
}

# The kinds for which a requirement mandates a description-length tie rule; every other kind has none.
TIE_RULE = {
    "record_or_map": "record",
    "tuple_or_list": "list",
    "array_pattern": "plain_array",
    "string_constraint": "no_pattern_then_fewer_subpatterns",
    "closed_or_open_enum": "open",
    "bound": "nearest_observed_extreme",
    "value_exception": "widening",
    "discriminator": "smallest_name",
    "shared_definition": "inline",
}

SERVES_NOTHING = "corpus.nearest_schema"


def spec_with(**changes: object) -> registry.DecisionPointSpec:
    """A valid entry with the given fields replaced."""
    fields: dict[str, object] = {
        "kind": "bound",
        "serving": ("values.bounds",),
        "fallback_doc": "omit",
        "fallback": registry.constant("omit"),
    }
    fields.update(changes)
    return registry.DecisionPointSpec(**fields)  # type: ignore[arg-type]


def run_module_with(old: str, new: str, monkeypatch: pytest.MonkeyPatch) -> None:
    """Re-run the registry module with one piece of its source replaced, as an import would."""
    source = registry.__file__
    assert source is not None
    with open(source, encoding="utf-8") as handle:
        text = handle.read()
    assert text.count(old) == 1, old
    namespace = {"__name__": "jsinfer.config._registry_changed"}
    # dataclasses resolves the annotations of a class through sys.modules[cls.__module__].
    monkeypatch.setitem(sys.modules, namespace["__name__"], registry)
    exec(compile(text.replace(old, new), source, "exec"), namespace)


def test_the_registered_kinds_are_those_of_the_design_table_in_its_order() -> None:
    assert registry.decision_point_kinds() == tuple(SERVING)
    assert all(kind == spec.kind for kind, spec in registry.DECISION_POINTS.items())
    assert registry.decision_point("bound") is registry.DECISION_POINTS["bound"]


def test_every_kind_lists_its_serving_techniques_in_priority_order() -> None:
    assert {kind: spec.serving for kind, spec in registry.DECISION_POINTS.items()} == SERVING


def test_every_kind_has_exactly_one_fallback_behavior() -> None:
    assert sorted(FALLBACK) == sorted(registry.DECISION_POINTS)
    for kind, spec in registry.DECISION_POINTS.items():
        assert callable(spec.fallback), kind
        assert spec.fallback_doc.strip(), kind
    # One field holds the fallback, and a second entry for a kind is refused, so no kind can have two.
    with pytest.raises(registry.RegistryError, match="'bound' is registered twice"):
        registry.build_decision_points([spec_with(), spec_with(fallback_doc="keep")], registry.TECHNIQUES)


def test_every_fallback_returns_its_constant_outcome_whatever_the_view() -> None:
    for kind, spec in registry.DECISION_POINTS.items():
        assert spec.fallback() == FALLBACK[kind], kind
        assert spec.fallback(object()) == FALLBACK[kind], kind
        assert spec.fallback([1, 2, 3]) == FALLBACK[kind], kind


def test_the_fallback_descriptions_name_the_documented_behaviors() -> None:
    docs = {kind: spec.fallback_doc for kind, spec in registry.DECISION_POINTS.items()}
    assert docs["record_or_map"] == "Record"
    assert docs["record_map_partition"] == "no partition"
    assert docs["closed_or_open_record"] == docs["closed_or_open_enum"] == "open"
    assert docs["variant_grouping"] == "one Variant"
    assert docs["merge_or_split"].startswith("split")
    assert docs["tuple_or_list"] == "List"
    assert docs["array_pattern"] == "the plain List or Tuple schema"
    assert docs["shared_definition"] == "inline"
    for kind in ("field_groups", "cooccurrence_rule", "discriminator", "exclusion_rule", "key", "reference", "fd"):
        assert docs[kind].startswith("none"), kind
    assert docs["string_constraint"].startswith("none") and docs["suggestion"].startswith("none")
    assert docs["bound"] == "omit"
    assert docs["document_outlier"] == "not flagged"
    assert docs["value_exception"] == "widen"
    assert docs["version_split"] == "single schema"
    assert docs["relaxation"] == "the documented candidate order, least widening first"
    assert docs["judgment_model"] == "the Decision_Model trained on synthetic examples only"


def test_each_fallback_runs_without_importing_a_technique_module() -> None:
    """In a fresh interpreter, importing the registry and running every fallback loads no other jsinfer module."""
    script = (
        "import json, sys\n"
        "from jsinfer.config import registry\n"
        "before = sorted(sys.modules)\n"
        "outcomes = {kind: spec.fallback(None) for kind, spec in registry.DECISION_POINTS.items()}\n"
        "loaded = sorted(name for name in sys.modules if name == 'jsinfer' or name.startswith('jsinfer.'))\n"
        "print(json.dumps({'outcomes': outcomes, 'loaded': loaded, 'new': sorted(set(sys.modules) - set(before))}))\n"
    )
    done = subprocess.run(
        [sys.executable, "-c", script], capture_output=True, text=True, check=True, cwd=REPO_ROOT / "tests"
    )
    result = json.loads(done.stdout)
    assert result["outcomes"] == FALLBACK
    assert result["new"] == [], "running the fallbacks imported nothing"
    assert result["loaded"] == ["jsinfer", "jsinfer.config", "jsinfer.config.registry"]


def test_only_the_mandated_kinds_name_a_tie_rule() -> None:
    declared = {kind: spec.tie_rule for kind, spec in registry.DECISION_POINTS.items() if spec.tie_rule is not None}
    assert declared == TIE_RULE
    assert sorted(set(TIE_RULE.values())) == sorted(registry.TIE_RULES), "every declared name is used, and no other"


def test_the_enum_decision_model_is_the_only_gated_server() -> None:
    gated = {kind: spec.gates for kind, spec in registry.DECISION_POINTS.items() if spec.gates}
    assert gated == {"closed_or_open_enum": (("decide.dm_closed_enum", "values.enum_estimation"),)}
    assert registry.serving_gate("decide.dm_closed_enum", "closed_or_open_enum") == "values.enum_estimation"
    assert registry.serving_gate("values.enum_estimation", "closed_or_open_enum") is None
    with pytest.raises(KeyError):
        registry.serving_gate("values.bounds", "closed_or_open_enum")


def test_every_technique_but_nearest_schema_serves_at_least_one_kind() -> None:
    for technique_id in registry.technique_ids():
        served = registry.serves(technique_id)
        assert (served == ()) == (technique_id == SERVES_NOTHING), technique_id


def test_serves_is_the_inverse_of_the_serving_lists() -> None:
    for technique_id in registry.technique_ids():
        expected = tuple(kind for kind, serving in SERVING.items() if technique_id in serving)
        assert registry.serves(technique_id) == expected, technique_id
    assert registry.serves("decide.mdl") == (
        "record_or_map",
        "closed_or_open_record",
        "merge_or_split",
        "tuple_or_list",
        "relaxation",
    )
    assert registry.serves("rules.fd_ind") == ("reference", "fd")


def test_ranks_follow_the_priority_order_and_are_distinct_within_a_kind() -> None:
    for kind, serving in SERVING.items():
        ranks = [registry.rank(technique_id, kind) for technique_id in serving]
        assert ranks == list(range(1, len(serving) + 1)), kind
    assert registry.rank("decide.dm_record_map", "record_or_map") == 1
    assert registry.rank("decide.mdl", "record_or_map") == 2
    assert registry.rank("values.pattern", "string_constraint") == 6
    assert registry.rank("corpus.name_suggest", "string_constraint") == 4
    assert registry.rank("corpus.name_suggest", "suggestion") == 1


def test_rank_and_serves_refuse_what_is_not_registered_or_not_served() -> None:
    with pytest.raises(KeyError):
        registry.serves("decide.unknown")
    with pytest.raises(KeyError):
        registry.rank("decide.unknown", "bound")
    with pytest.raises(KeyError):
        registry.rank("values.bounds", "no_such_kind")
    with pytest.raises(KeyError, match="does not serve"):
        registry.rank("values.bounds", "record_or_map")
    with pytest.raises(KeyError):
        registry.decision_point("no_such_kind")


def test_describe_has_one_entry_per_registered_technique() -> None:
    described = registry.describe()
    assert tuple(entry.id for entry in described) == registry.technique_ids()
    assert len(described) == 35


def test_describe_reports_state_served_kinds_ranks_prerequisites_and_fallbacks() -> None:
    by_id = {entry.id: entry for entry in registry.describe()}
    for technique_id, entry in by_id.items():
        spec = registry.get(technique_id)
        assert entry.default_enabled == spec.default_enabled and entry.prerequisites == spec.prerequisites
        assert tuple(point.kind for point in entry.served) == registry.serves(technique_id)
        for point in entry.served:
            assert point.rank == SERVING[point.kind].index(technique_id) + 1
            assert point.fallback_doc == registry.DECISION_POINTS[point.kind].fallback_doc
    assert by_id["decide.mdl"].served[0] == registry.ServedPoint(kind="record_or_map", rank=2, fallback_doc="Record")
    assert by_id["structure.hybrid_record_map"].prerequisites == ("decide.mdl",)
    assert by_id["structure.hybrid_record_map"].served == (
        registry.ServedPoint(kind="record_map_partition", rank=1, fallback_doc="no partition"),
    )
    assert by_id[SERVES_NOTHING].served == ()


def test_describe_follows_the_default_state_of_an_entry(monkeypatch: pytest.MonkeyPatch) -> None:
    implemented = registry.technique("values.pattern", "should", implemented=True)
    changed = {**registry.TECHNIQUES, "values.pattern": implemented}
    monkeypatch.setattr(registry, "TECHNIQUES", changed)
    by_id = {entry.id: entry for entry in registry.describe()}
    assert by_id["values.pattern"].default_enabled is True
    assert by_id["decide.mdl"].default_enabled is True  # implemented since the DecisionEngine
    assert by_id["groups.bmf"].default_enabled is True  # implemented since the factorization
    assert by_id["robust.change_point"].default_enabled is False  # not implemented


def test_an_unregistered_serving_id_is_refused() -> None:
    with pytest.raises(registry.RegistryError, match="'bound'.*'values.bound_search' is not registered"):
        registry.build_decision_points([spec_with(serving=("values.bound_search",))], registry.TECHNIQUES)


def test_an_unregistered_serving_id_in_the_table_fails_at_import(monkeypatch: pytest.MonkeyPatch) -> None:
    # The re-run module defines its own RegistryError class, so match on the base class and the message.
    with pytest.raises(ValueError, match="'version_split'.*'robust.change_points' is not registered"):
        run_module_with('serving=("robust.change_point",),', 'serving=("robust.change_points",),', monkeypatch)


def test_a_kind_registered_twice_in_the_table_fails_at_import(monkeypatch: pytest.MonkeyPatch) -> None:
    with pytest.raises(ValueError, match="'version_split' is registered twice"):
        run_module_with('kind="relaxation",', 'kind="version_split",', monkeypatch)


def test_an_unknown_tie_rule_in_the_table_fails_at_import(monkeypatch: pytest.MonkeyPatch) -> None:
    with pytest.raises(ValueError, match="'bound' names unknown tie rule 'nearest'"):
        run_module_with('tie_rule="nearest_observed_extreme",', 'tie_rule="nearest",', monkeypatch)


def test_the_unchanged_module_source_runs_cleanly(monkeypatch: pytest.MonkeyPatch) -> None:
    """The three import-failure tests above fail because of their one replacement, not because of the re-run."""
    marker = "# The Decision_Point kinds, in the order of the design's table.\n"
    run_module_with(marker, marker, monkeypatch)


@pytest.mark.parametrize(
    ("changes", "message"),
    [
        ({"kind": "Bound"}, "not a lower-case name"),
        ({"kind": "values.bound"}, "not a lower-case name"),
        ({"serving": "values.bounds"}, "serving must be a tuple"),
        ({"serving": ()}, "served by no Technique"),
        ({"serving": ("values.bounds", "values.bounds")}, "names a Technique twice"),
        ({"fallback": None}, "no Fallback_Behavior function"),
        ({"fallback": "omit"}, "no Fallback_Behavior function"),
        ({"fallback_doc": " "}, "not described"),
        ({"tie_rule": "shortest"}, "unknown tie rule 'shortest'"),
        ({"gates": ("values.bounds", "decide.mdl")}, "gates must be a tuple of"),
        ({"gates": (("decide.mdl", "values.bounds"),)}, "'decide.mdl' does not serve it"),
        ({"gates": (("values.bounds", "values.bounds"),)}, "its own serving gate"),
        ({"gates": (("values.bounds", "decide.mdl"), ("values.bounds", "values.format"))}, "two serving gates"),
    ],
)
def test_a_malformed_entry_is_refused(changes: dict[str, object], message: str) -> None:
    with pytest.raises(registry.RegistryError, match=message):
        spec_with(**changes)


def test_an_unregistered_serving_gate_is_refused() -> None:
    entry = spec_with(gates=(("values.bounds", "values.unknown"),))
    with pytest.raises(registry.RegistryError, match="gate Technique 'values.unknown' is not registered"):
        registry.build_decision_points([entry], registry.TECHNIQUES)


def test_the_table_cannot_be_changed_after_import() -> None:
    with pytest.raises(TypeError):
        registry.DECISION_POINTS["extra"] = registry.decision_point("bound")  # type: ignore[index]
    with pytest.raises(dataclasses.FrozenInstanceError):
        registry.decision_point("bound").serving = ()  # type: ignore[misc]


def test_every_entry_of_the_table_is_built_with_keyword_arguments() -> None:
    """A field added to the spec later (``always_mdl`` in task 20) must change no entry."""
    source = registry.__file__
    assert source is not None
    with open(source, encoding="utf-8") as handle:
        tree = ast.parse(handle.read())
    calls = [
        node
        for node in ast.walk(tree)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "DecisionPointSpec"
    ]
    assert len(calls) == len(registry.DECISION_POINTS)
    assert all(not call.args and call.keywords for call in calls)
