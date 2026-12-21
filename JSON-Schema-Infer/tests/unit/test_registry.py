"""The Technique registry against Table 1 of the requirements (Requirements 28.1, 29.8)."""

from __future__ import annotations

import dataclasses
import importlib
import sys

import pytest

from jsinfer.config import registry
from tests.conftest import REPO_ROOT

REQUIREMENTS = REPO_ROOT / ".kiro" / "specs" / "json-schema-inference" / "requirements.md"
TABLE_TITLE = "**Table 1: Minimum Technique set**"

# The id each Table 1 entry is registered under, keyed by the entry's text in the requirements.
ID_OF_ENTRY = {
    "MinHash/LSH candidate grouping": "variants.minhash_lsh",
    "DBSCAN": "variants.dbscan",
    "HDBSCAN": "variants.hdbscan",
    "Bernoulli mixture with BIC": "variants.bernoulli_mixture",
    "FP-growth with SLIM/Krimp-style MDL selection": "groups.fpgrowth_slim",
    "Boolean matrix factorization": "groups.bmf",
    "Hybrid Record/Map partitioning": "structure.hybrid_record_map",
    "Shared_Definition extraction": "structure.shared_defs",
    "recursion detection": "structure.recursion",
    "array grammar inference": "structure.array_grammar",
    "Co-occurrence mining": "rules.cooccurrence",
    "per-field decision trees for Tagged_Unions": "rules.decision_trees",
    "exclusion mining": "rules.exclusion",
    "key discovery": "rules.keys",
    "functional and inclusion dependency discovery": "rules.fd_ind",
    "Latent-type detection": "values.latent_type",
    "Format detection": "values.format",
    "Semantic_Type_Classifier": "values.semantic_type",
    "FlashProfile-style pattern induction": "values.pattern",
    "Good–Turing/Chao1 enum estimation": "values.enum_estimation",
    "bound generalization": "values.bounds",
    "Isolation Forest": "robust.isolation_forest",
    "Local Outlier Factor": "robust.lof",
    "MDL exception encoding": "robust.mdl_exceptions",
    "change-point detection": "robust.change_point",
    "MDL selection": "decide.mdl",
    "Record-or-Map Decision_Model": "decide.dm_record_map",
    "Closed-or-Open-Record Decision_Model": "decide.dm_closed_record",
    "Tuple-or-List Decision_Model": "decide.dm_tuple_list",
    "Closed-or-Open-Enum Decision_Model": "decide.dm_closed_enum",
    "Merge-or-Split Decision_Model": "decide.dm_merge_split",
    "weak supervision": "decide.weak_supervision",
    "Name-based suggestions": "corpus.name_suggest",
    "collaborative-filtering suggestions": "corpus.cf_suggest",
    "nearest-known-schema lookup": "corpus.nearest_schema",
}

# The id prefix of each area row of Table 1.
PREFIX_OF_AREA = {
    "Variant discovery": "variants",
    "Field groups": "groups",
    "Structure": "structure",
    "Inter-field rules": "rules",
    "Values": "values",
    "Robustness": "robust",
    "Decisions": "decide",
    "Corpus": "corpus",
}

MUST = {
    "variants.minhash_lsh",
    "variants.dbscan",
    "variants.hdbscan",
    "variants.bernoulli_mixture",
    "rules.cooccurrence",
    "values.latent_type",
    "values.format",
    "values.enum_estimation",
    "values.bounds",
    "decide.mdl",
    "decide.dm_record_map",
    "decide.dm_closed_record",
    "decide.dm_tuple_list",
    "decide.dm_closed_enum",
    "decide.dm_merge_split",
}
COULD = {
    "groups.bmf",
    "structure.array_grammar",
    "rules.keys",
    "rules.fd_ind",
    "values.semantic_type",
    "robust.change_point",
    "corpus.cf_suggest",
}

SAMPLE_PARAM_OF = {
    "variants.dbscan": "sample.dbscan",
    "variants.hdbscan": "sample.hdbscan",
    "robust.lof": "sample.lof",
    "groups.fpgrowth_slim": "sample.fpgrowth",
    "groups.bmf": "sample.bmf",
    "rules.decision_trees": "sample.trees",
    "rules.fd_ind": "sample.fd",
    "values.pattern": "sample.patterns",
    "robust.change_point": "sample.changepoint",
}


def table_1() -> list[tuple[str, str]]:
    """The (area, entry) pairs of Table 1, parsed from the requirements document."""
    lines = REQUIREMENTS.read_text(encoding="utf-8").splitlines()
    titles = [number for number, line in enumerate(lines) if line.startswith(TABLE_TITLE)]
    assert len(titles) == 1, "the requirements hold exactly one Table 1"
    rows: list[list[str]] = []
    for line in lines[titles[0] + 1 :]:
        if line.startswith("|"):
            rows.append([cell.strip() for cell in line.strip().strip("|").split("|")])
        elif rows:
            break
        else:
            assert not line.strip(), "only blank lines separate the title from the table"
    assert rows[0] == ["Area", "Techniques"] and set(rows[1][0]) <= set("-: ")
    pairs = [(area, entry.strip()) for area, cell in rows[2:] for entry in cell.split(";")]
    assert all(entry for _, entry in pairs)
    return pairs


def test_table_1_has_thirty_five_distinct_entries() -> None:
    entries = [entry for _, entry in table_1()]
    assert len(entries) == 35 and len(set(entries)) == 35


def test_every_table_1_entry_maps_to_exactly_one_registered_id() -> None:
    entries = [entry for _, entry in table_1()]
    assert sorted(entries) == sorted(ID_OF_ENTRY), "the entry-to-id map covers Table 1 and nothing else"
    ids = [ID_OF_ENTRY[entry] for entry in entries]
    assert len(set(ids)) == len(ids), "no two entries share an id"
    assert sorted(ids) == sorted(registry.TECHNIQUES), "the registered ids are exactly those of Table 1"
    assert len(registry.TECHNIQUES) == 35


def test_every_entry_is_registered_under_the_area_of_its_table_row() -> None:
    for area, entry in table_1():
        spec = registry.get(ID_OF_ENTRY[entry])
        assert spec.area == PREFIX_OF_AREA[area] and spec.id.startswith(spec.area + "."), spec


def test_every_entry_is_keyed_by_its_own_id() -> None:
    assert all(key == spec.id for key, spec in registry.TECHNIQUES.items())
    assert registry.technique_ids() == tuple(registry.TECHNIQUES)


def test_registering_an_id_twice_fails() -> None:
    first = registry.technique("decide.mdl", "must")
    second = registry.technique("decide.mdl", "should")
    with pytest.raises(registry.RegistryError, match="decide.mdl.*registered twice"):
        registry.build_registry([first, second])


def test_a_duplicate_id_in_the_table_fails_at_import(monkeypatch: pytest.MonkeyPatch) -> None:
    """Re-run the module with one entry repeated in its table: the import itself raises."""
    source = registry.__file__
    assert source is not None
    with open(source, encoding="utf-8") as handle:
        text = handle.read()
    line = '    technique("structure.recursion", "should", implemented=True),\n'
    assert text.count(line) == 1
    namespace = {"__name__": "jsinfer.config._registry_with_duplicate"}
    # dataclasses resolves the annotations of a class through sys.modules[cls.__module__].
    monkeypatch.setitem(sys.modules, namespace["__name__"], registry)
    # The re-run module defines its own RegistryError class, so match on the base class and the message.
    with pytest.raises(ValueError, match="'structure.recursion' is registered twice"):
        exec(compile(text.replace(line, line + line), source, "exec"), namespace)


def test_the_registry_cannot_be_changed_after_import() -> None:
    with pytest.raises(TypeError):
        registry.TECHNIQUES["extra.one"] = registry.get("decide.mdl")  # type: ignore[index]
    with pytest.raises(dataclasses.FrozenInstanceError):
        registry.get("decide.mdl").implemented = True  # type: ignore[misc]


def test_the_tiers_follow_the_delivery_priority() -> None:
    for spec in registry.TECHNIQUES.values():
        expected = "must" if spec.id in MUST else "could" if spec.id in COULD else "should"
        assert spec.tier == expected, spec.id
    assert MUST | COULD <= set(registry.TECHNIQUES)


def test_the_default_state_is_enabled_exactly_when_implemented() -> None:
    assert all(spec.default_enabled == spec.implemented for spec in registry.TECHNIQUES.values())
    with pytest.raises(registry.RegistryError, match="default state"):
        dataclasses.replace(registry.get("decide.mdl"), default_enabled=not registry.get("decide.mdl").implemented)
    built = registry.technique("decide.mdl", "must", implemented=True)
    assert built.implemented and built.default_enabled


def test_the_only_prerequisite_is_hybrid_partitioning_on_mdl_selection() -> None:
    declared = {spec.id: spec.prerequisites for spec in registry.TECHNIQUES.values() if spec.prerequisites}
    assert declared == {"structure.hybrid_record_map": ("decide.mdl",)}


def test_a_prerequisite_must_be_registered() -> None:
    dependent = registry.technique("structure.hybrid_record_map", "should", prerequisites=("decide.mdl",))
    with pytest.raises(registry.RegistryError, match="unregistered Technique 'decide.mdl'"):
        registry.build_registry([dependent])


def test_every_superlinear_entry_names_a_sample_parameter_and_no_other_entry_does() -> None:
    for spec in registry.TECHNIQUES.values():
        if spec.superlinear:
            assert spec.sample_param is not None and spec.sample_param.startswith("sample."), spec.id
        else:
            assert spec.sample_param is None, spec.id


def test_the_superlinear_techniques_and_their_sample_parameters_are_the_declared_ones() -> None:
    declared = {spec.id: spec.sample_param for spec in registry.TECHNIQUES.values() if spec.superlinear}
    assert declared == SAMPLE_PARAM_OF
    assert sorted(registry.sample_params()) == sorted(SAMPLE_PARAM_OF.values())
    assert len(set(registry.sample_params())) == len(SAMPLE_PARAM_OF), "each Technique has its own sample parameter"


def test_a_malformed_entry_is_rejected() -> None:
    mdl = registry.get("decide.mdl")
    for change in (
        {"superlinear": True},
        {"sample_param": "sample.mdl"},
        {"superlinear": True, "sample_param": "mdl.sample"},
        {"superlinear": True, "sample_param": "sample."},
        {"superlinear": True, "sample_param": "sample.two words"},
        {"superlinear": 1, "sample_param": "sample.mdl"},
        {"tier": "maybe"},
        {"area": "values"},
        {"id": "mdl"},
        {"id": "decide."},
        {"id": "decide.a.b"},
        {"id": "decide. mdl"},
        {"id": "decide.Mdl"},
        {"id": "decide.md\u00fc"},
        {"id": "decide.\U0001d4b3"},
        {"id": "unknown.mdl", "area": "unknown"},
        {"prerequisites": ("decide.mdl",)},
        {"prerequisites": "decide.dm_record_map"},
        {"prerequisites": ["decide.dm_record_map"]},
        {"prerequisites": ("decide.dm_record_map", "decide.dm_record_map")},
        {"thresholds": "lsh.keyset_jaccard"},
        {"thresholds": ("",)},
    ):
        with pytest.raises(registry.RegistryError):
            dataclasses.replace(mdl, **change)


def test_a_well_formed_entry_with_thresholds_and_a_sample_parameter_is_accepted() -> None:
    """The shape a Technique task leaves its entry in: implemented, with its thresholds named."""
    spec = registry.technique(
        "variants.minhash_lsh", "must", implemented=True, sample_param="sample.x_2", thresholds=("lsh.keyset_jaccard",)
    )
    assert spec.default_enabled and spec.superlinear and spec.thresholds == ("lsh.keyset_jaccard",)
    assert registry.build_registry([spec])["variants.minhash_lsh"] is spec
    assert dict(registry.build_registry([])) == {}


def test_the_registry_keeps_the_order_of_table_1() -> None:
    """Registration order is the order listings are printed in, so it is fixed to the table's."""
    assert list(registry.technique_ids()) == [ID_OF_ENTRY[entry] for _, entry in table_1()]


def test_importing_the_registry_loads_no_technique_package() -> None:
    """The registry is a table: it can be read (for example to list Techniques) without loading any Technique."""
    technique_packages = ("structure", "deps", "values", "robust", "corpus", "learn", "pipeline")
    saved = {name: module for name, module in sys.modules.items() if name.startswith("jsinfer")}
    for name in saved:
        del sys.modules[name]
    try:
        importlib.import_module("jsinfer.config.registry")
        loaded = sorted(name for name in sys.modules if name.startswith("jsinfer."))
        assert "jsinfer.config.registry" in loaded
        assert [name for name in loaded if name.split(".")[1] in technique_packages] == []
    finally:
        for name in [name for name in sys.modules if name.startswith("jsinfer")]:
            del sys.modules[name]
        sys.modules.update(saved)


def test_the_techniques_that_require_another() -> None:
    # Whoever switches description-length selection off switches these off with it (28.8).
    assert registry.requiring("decide.mdl") == ("structure.hybrid_record_map",)
    assert registry.requiring("structure.hybrid_record_map") == () and registry.requiring("values.pattern") == ()
