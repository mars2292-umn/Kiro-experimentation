"""The soundness stage (tasks 24.1, 24.2 and 24.4 to 24.7): passes, the instance walk, selection, the removal loop, the report, the token."""

from __future__ import annotations

import itertools
from typing import Any

import pytest

from jsinfer.config.run_config import RunConfiguration
from jsinfer.core.determinism import canonical_bytes, canonical_dumps
from jsinfer.core.paths import ELEM_STEP, MAPVAL_STEP, parse, render
from jsinfer.core.provenance import ProvenanceRecord, Support
from jsinfer.core.report import InferenceError
from jsinfer.core.schema_model import ConstraintId, SchemaModel, SchemaNode, node_from_document, resolve_pointer
from jsinfer.core.views import FlagSet
from jsinfer.decide import relax
from jsinfer.io.emit import CleanPass, SchemaEmitter, emit_checked, model_digest
from jsinfer.io.ingest import DocumentStore
from jsinfer.kernel import adapter as kernel
from jsinfer.mdl.scorer import values_of
from tests.strategies import MDL_OFF
from jsinfer.pipeline.soundness import Sound, count_instances, instances_of, recompute_support, run_soundness, validate_pass

INTEGER, STRING = {"type": "integer"}, {"type": "string"}


def model_of(schema: Any, *, records: bool = False) -> SchemaModel:
    model = SchemaModel(node_from_document(schema))
    if records:
        model.provenance.update({constraint: ProvenanceRecord.baseline("type", Support(0, 0)) for constraint in model.constraints()})
    return model


def store_of(documents: list[Any]) -> DocumentStore:
    return DocumentStore.of([canonical_bytes(document) for document in documents])


def written(model: SchemaModel) -> Any:
    document = SchemaEmitter().layout(model)[0]
    return {key: value for key, value in document.items() if key != "$schema"} if isinstance(document, dict) else document


def configured(**settings: Any) -> RunConfiguration:
    values = {name.replace("__", "."): value for name, value in settings.items()}
    if values.get("techniques.decide.mdl") is False:
        values = {**MDL_OFF, **values}  # the Techniques that require description length go off with it
    return RunConfiguration.resolve({"workers": 1, **values}, None)


@pytest.fixture
def stage(make_ctx: Any) -> Any:
    """``stage(schema, documents, **settings)`` runs the stage and returns the schema, the report's entries and the result."""

    def run(schema: Any, documents: list[Any], flags: FlagSet | None = None, inducer: Any = None, **settings: Any) -> tuple[Any, list[dict[str, Any]], Sound]:
        ctx = make_ctx(configured(**settings))
        model = schema if isinstance(schema, SchemaModel) else model_of(schema)
        docs, flags = store_of(documents), flags or FlagSet()
        (sound,) = run_soundness(model, docs, flags, ctx, inducer=inducer)
        recompute_support(sound.model, docs, flags)  # as the pipeline does next, with the checks of `finalize_provenance`
        return written(sound.model), ctx.report.build()["soundness"], sound

    return run


def of_kind(entries: list[dict[str, Any]], kind: str) -> list[dict[str, Any]]:
    return [entry for entry in entries if entry["kind"] == kind]


# --- 24.1: one pass -------------------------------------------------------------------------------


def test_every_document_is_validated_whatever_is_sampled(make_ctx: Any) -> None:
    ctx = make_ctx(configured(sample__patterns=1, sample__trees=1, sample__lof=1))
    (result,) = validate_pass(model_of({"maximum": 8}), store_of(list(range(10))), FlagSet(), ctx)
    assert (result.validated, result.failed, result.flagged) == (10, (9,), 0)


def test_a_flagged_document_is_not_validated(make_ctx: Any) -> None:
    """A document that holds a Flagged_Item is a Flagged_Document too."""
    flags = FlagSet()
    flags.flag_document(1)
    flags.flag_item((MAPVAL_STEP, ELEM_STEP), 3)  # the elements in document order: 0, 1 | 2 | 3
    documents = [{"a": [0, 1]}, {"a": ["x"]}, {"a": ["y"]}, {"a": ["z"]}]
    (result,) = validate_pass(model_of({"properties": {"a": {"items": INTEGER}}}), store_of(documents), flags, make_ctx(configured()))
    assert (result.validated, result.flagged, result.failed) == (2, 2, (3,))
    assert [group.values for group in result.groups] == [["z"]]


def test_the_groups_do_not_depend_on_the_document_order_or_the_worker_count(make_ctx: Any) -> None:
    schema = {"required": ["b", "a"], "properties": {"z": INTEGER, "a/b": {"maximum": 0, "type": "integer"}, "a": {"items": False}}, "additionalProperties": False}
    documents = [{"z": "x"}, {"a/b": 1.5, "a": [1]}, {"b": 1, "a": [2, 3]}, {"a": 1, "b": 2, "a/b": 4}]
    wanted = None
    for order in itertools.permutations(range(4)):
        ctx = make_ctx(configured())
        (result,) = validate_pass(model_of(schema), store_of([documents[index] for index in order]), FlagSet(), ctx)
        seen = [(group.pointer, group.keyword, group.item, group.values) for group in result.groups]
        wanted = wanted or seen
        assert seen == wanted
    assert [entry[:3] for entry in wanted] == [
        ("", "additionalProperties", None), ("", "required", "a"), ("", "required", "b"), ("/properties/a", "items", None),
        ("/properties/a~1b", "maximum", None), ("/properties/a~1b", "type", None), ("/properties/z", "type", None),
    ]  # fmt: skip
    results = []
    for workers, chunk in ((1, 1), (4, 1), (4, 3)):
        model = model_of(schema)
        (result,) = validate_pass(model, store_of(documents), FlagSet(), make_ctx(configured(workers=workers, ingest__chunk_size=chunk)))
        results.append((result.failed, [(group.pointer, group.keyword, group.item, group.failures) for group in result.groups]))
    assert results[0] == results[1] == results[2]


def test_each_schema_is_validated_on_the_documents_it_covers(make_ctx: Any) -> None:
    ctx, docs = make_ctx(configured()), store_of([1, 2, "a", "b"])
    covers = [(model_of(INTEGER), [0, 1]), (model_of(INTEGER), [2, 3])]
    assert [(result.validated, result.failed) for result in validate_pass(covers, docs, FlagSet(), ctx)] == [(2, ()), (2, (2, 3))]
    sound = run_soundness([(model_of(INTEGER), [0, 1]), (model_of(STRING), [2, 3])], docs, FlagSet(), ctx)
    assert [written(held.model) for held in sound] == [INTEGER, STRING]
    assert [entry["version"] for entry in ctx.report.build()["soundness"]] == [0, 1]


# --- 24.2: the instance walk ------------------------------------------------------------------------


def values_at(model: SchemaModel, instances: Any, pointer: str) -> list[Any]:
    return [instance.value for instance in instances.get(resolve_pointer(model, pointer).nid, ())]


def test_a_node_sees_the_instances_it_is_evaluated_on() -> None:
    model = model_of({
        "properties": {
            "u": {"anyOf": [INTEGER, {"type": ["string", "integer"]}]}, "n": {"not": {"type": "null"}}, "x": {"$ref": "#/$defs/d"}, "y": {"items": {"$ref": "#/$defs/d"}},
            "c": {"contains": INTEGER}, "i": {"if": INTEGER, "then": {"minimum": 0}, "else": {"title": "e"}}, "t": {"prefixItems": [STRING], "items": INTEGER},
        },
        "patternProperties": {"^q": {"title": "q"}}, "additionalProperties": {"title": "rest"}, "propertyNames": {"maxLength": 3}, "$defs": {"d": INTEGER},
    })  # fmt: skip
    docs = store_of([{"u": 1, "n": 1, "x": 2, "y": [3, 4], "qa": 8, "other": 9}, {"u": "a", "c": ["p", 5], "i": -1, "t": ["s", 6, 7]}, {"i": "no"}])
    seen = count_instances(model, docs, FlagSet())
    at = lambda pointer: values_at(model, seen, pointer)  # noqa: E731
    assert at("/properties/u") == [1, "a"] and at("/properties/u/anyOf/0") == [1] and at("/properties/u/anyOf/1") == [1, "a"]
    assert at("/properties/n") == [1] and at("/properties/n/not") == []
    assert at("/$defs/d") == [2, 3, 4]
    assert at("/properties/c/contains") == [5]
    assert at("/properties/i/if") == [-1, "no"] and at("/properties/i/then") == [-1] and at("/properties/i/else") == ["no"]
    assert at("/properties/t/prefixItems/0") == ["s"] and at("/properties/t/items") == [6, 7]
    assert at("/patternProperties/^q") == [8] and at("/additionalProperties") == [9]
    assert at("/propertyNames") == ["u", "n", "x", "y", "qa", "other", "u", "c", "i", "t", "i"]
    accepted = [instance.accepted for instance in seen[resolve_pointer(model, "/properties/i/then").nid]]
    assert accepted == [False] and [instance.doc for instance in seen[model.root.nid]] == [0, 1, 2]


def test_the_walk_leaves_flagged_items_out() -> None:
    flags = FlagSet()
    flags.flag_document(2)
    flags.flag_items((MAPVAL_STEP,), [1, 2])  # members in document order: a, b | a | a
    flags.flag_item((MAPVAL_STEP, ELEM_STEP), 1)
    model = model_of({"propertyNames": {}, "properties": {"a": {"items": {}}, "b": {}}})
    seen = count_instances(model, store_of([{"a": [1, 2], "b": 3}, {"a": [4]}, {"a": [5]}]), flags)
    at = lambda pointer: values_at(model, seen, pointer)  # noqa: E731
    assert at("") == [{"a": [1]}, {}] and at("/properties/a") == [[1]] and at("/properties/a/items") == [1]
    assert at("/properties/b") == [] and at("/propertyNames") == ["a"]


def test_instances_of_gives_a_view_with_the_shortest_path() -> None:
    model = model_of({"properties": {"b": {"$ref": "#/$defs/d"}, "a": {"$ref": "#/$defs/d"}, "c": {"items": {"$ref": "#/$defs/d"}}}, "$defs": {"d": INTEGER}})
    seen = count_instances(model, store_of([{"c": [1, "x"], "b": 2}, {"a": 3}]), FlagSet())
    nid = resolve_pointer(model, "/$defs/d").nid
    view = instances_of(seen, nid)
    assert sorted(map(str, values_of(view))) == ["1", "2", "3", "x"] and render(view.path) == "$.a"
    # A failing value the walk met is not added again, and one it missed is.
    assert len(instances_of(seen, nid, [(0, "x")])) == 4 and len(instances_of(seen, nid, [(1, "x"), (0, "y")])) == 6
    assert values_of(instances_of(seen, -1, [(0, "y")])) == ["y"] and instances_of(seen, -1, [(0, "y")]).path == parse("$")


# --- 24.4: selection ---------------------------------------------------------------------------------


def test_a_candidate_the_widening_check_refuses_is_dropped_and_reported(stage: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    asked, real = [], kernel.widens

    def stub(old: Any, new: Any) -> bool:
        asked.append(written(kernel.model_from_root(new)))
        return len(asked) > 1 and real(old, new)

    monkeypatch.setattr(kernel, "widens", stub)
    document, entries, _ = stage({"maximum": 5}, [1, 137], techniques__decide__mdl=False)
    assert asked == [{"maximum": 137}, {}] and document == {}
    (rejected,) = of_kind(entries, "rejected_edit")
    assert rejected == {"kind": "rejected_edit", "path": "$", "version": 0, "constraint": "/maximum", "candidate": "loosen to 137", "documents": [1]}
    (relaxed,) = of_kind(entries, "relaxation")
    assert relaxed["change"] == "remove" and [candidate["outcome"] for candidate in relaxed["candidates"]] == ["remove"]


def test_a_check_that_refuses_the_removal_fails_the_run(stage: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(kernel, "widens", lambda old, new: False)
    for passes in (5, 1):
        with pytest.raises(InferenceError, match="refuses") as failed:
            stage({"maximum": 5}, [7], soundness__max_passes=passes)
        assert failed.value.stage == "Soundness"


def test_a_re_induced_pattern_is_recorded_as_kind_b(all_techniques: dict, stage: Any) -> None:
    def run(schema: Any, documents: list[Any]) -> tuple[Any, list[dict[str, Any]], Sound]:
        return stage(schema, documents, inducer=lambda strings: "^[a-z]$", techniques__decide__mdl=False, techniques__structure__hybrid_record_map=False)

    document, entries, _ = run(model_of({"pattern": "^a$"}, records=True), ["a", "b"])
    assert document == {"pattern": "^[a-z]$"} and not of_kind(entries, "rejected_edit")
    (change,) = of_kind(entries, "relaxation")
    assert (change["monotonicity"], change["before"], change["after"], change["documents"]) == ("next-pass", "^a$", "^[a-z]$", [1])
    # The edit inside a relaxed branch.
    document, entries, _ = run({"anyOf": [{"type": "string", "pattern": "^a$"}, {"type": "null"}]}, ["a", "b", None])
    assert document["anyOf"][0]["pattern"] == "^[a-z]$" and of_kind(entries, "relaxation")[0]["monotonicity"] == "next-pass"


@pytest.mark.parametrize("mdl", [True, False])
def test_the_relaxations_do_not_depend_on_the_document_order(stage: Any, mdl: bool) -> None:
    schema = {"properties": {"a": {"maxItems": 0, "minItems": 2}, "b": {"oneOf": [INTEGER, {"type": "string", "maxLength": 1}]}}, "additionalProperties": False}
    documents = [{"a": [1, 2, 3]}, {"a": [1]}, {"b": "abc", "c": 1}, {"b": None, "c": "x"}]
    seen = []
    for order in itertools.permutations(range(4)):
        document, entries, _ = stage(schema, [documents[index] for index in order], techniques__decide__mdl=mdl)
        seen.append((document, [{name: value for name, value in entry.items() if name != "documents"} for entry in entries]))
    assert all(entry == seen[0] for entry in seen)


def test_the_selection_goes_by_description_length_or_by_the_documented_order(stage: Any, make_ctx: Any) -> None:
    documents = list(range(50)) + [1000]
    for mdl in (True, False):
        ctx = make_ctx(configured(techniques__decide__mdl=mdl))
        run_soundness(model_of({"type": "integer", "maximum": 5, "minimum": 0}), store_of(documents), FlagSet(), ctx)
        (decision,) = [entry for entry in ctx.report.build()["decisions"] if entry["kind"] == "relaxation"]
        assert decision["method"] == ("mdl" if mdl else "fallback") and decision["details"]["constraint"] == "/maximum"
        assert (decision.get("cutoff", {}).get("source") == "MDL comparison") is mdl
        assert [candidate["outcome"] for candidate in decision["candidates"]][:2] == ["loosen to 1000", "remove"]
    assert stage({"type": "integer", "maximum": 5}, documents, techniques__decide__mdl=False)[0] == {"type": "integer", "maximum": 1000}


# --- 24.4 and 24.6: records ----------------------------------------------------------------------------


def test_a_relaxed_constraint_keeps_its_record_with_the_change_and_a_new_support(stage: Any) -> None:
    model = model_of({"additionalProperties": False, "properties": {"a": {"type": "integer", "const": 1}}}, records=True)
    _, entries, sound = stage(model, [{"a": 1}, {"a": 2, "b": ["x"]}, {}, 5], techniques__decide__mdl=False)
    a, records = resolve_pointer(sound.model, "/properties/a").nid, sound.model.provenance
    enum = records[ConstraintId(a, "enum")]
    assert enum.technique == "baseline:type" and enum.support == Support(2, 2)
    (change,) = enum.changes
    assert (change.before, change.after, change.documents, change.monotonicity) == (1, [1, 2], (1,), "widening-check")
    assert [candidate.outcome for candidate in change.candidates] == ["add values", "remove"]
    assert records[ConstraintId(sound.model.root.nid, "additionalProperties")].support == Support(3, 3)  # the objects
    # The Constraints of the subschemas the relaxation made take the record of its decision.
    made = records[ConstraintId(resolve_pointer(sound.model, "/properties/b/items").nid, "type")]
    assert made.technique == "fallback:relaxation" and made.support == Support(1, 1)
    assert sorted(records) == sound.model.constraints() and not model.provenance[ConstraintId(a, "const")].changes
    assert len(of_kind(entries, "relaxation")) == 2


def test_a_branch_supports_the_instances_it_accepts(stage: Any) -> None:
    model = model_of({"oneOf": [{"type": "integer"}, {"type": "number"}]}, records=True)
    document, _, sound = stage(model, [1, 2.5, 3], techniques__decide__mdl=False)
    assert document == {"anyOf": [INTEGER, {"type": "number"}]}
    supports = [sound.model.provenance[ConstraintId(sound.model.root.nid, "anyOf", index)].support for index in (0, 1)]
    assert supports == [Support(2, 3), Support(3, 3)]


def test_a_conversion_beside_an_any_of_gives_the_new_all_of_a_record(stage: Any) -> None:
    model = model_of({"anyOf": [True], "oneOf": [INTEGER, {"type": "number"}]}, records=True)
    document, _, sound = stage(model, [1], techniques__decide__mdl=False)
    assert document == {"anyOf": [True], "allOf": [{"anyOf": [INTEGER, {"type": "number"}]}]}
    made = sound.model.provenance[ConstraintId(sound.model.root.nid, "allOf")]
    assert made.technique == "fallback:relaxation" and len(made.changes) == 1 and sorted(sound.model.provenance) == sound.model.constraints()


def test_a_run_without_a_failure_reports_zeros(stage: Any) -> None:
    _, entries, _ = stage(INTEGER, [1, 2])
    assert entries == [{
        "kind": "counts", "version": 0, "flagged": 0, "validated": 2, "failed_first_pass": 0, "relaxations": 0, "removals": 0, "passes": 1, "limit_reached": False,
    }]  # fmt: skip


def test_a_removed_constraint_is_named_by_its_emitted_pointer(stage: Any) -> None:
    _, entries, _ = stage({"required": ["c", "b", "a"], "anyOf": [INTEGER], "properties": {"a": False}}, [{"a": 1, "b": 2}, {"a": 1, "c": 3}], soundness__max_passes=1)
    removed = sorted((entry["constraint"], canonical_dumps(entry["before"]).split(), entry["documents"]) for entry in of_kind(entries, "removed"))
    # `required` is written a, b, c: `b` goes from index 1, and then `c` is at index 1.
    assert [(pointer, documents) for pointer, _, documents in removed] == [("/anyOf", [0, 1]), ("/properties/a", [0, 1]), ("/required/1", [1]), ("/required/1", [0])]
    assert [before for pointer, before, _ in removed if pointer == "/required/1"] == [[b'"b"'], [b'"c"']]
    assert all(entry["removed"] and entry["monotonicity"] == "widening-check" for entry in of_kind(entries, "removed"))
    counts = of_kind(entries, "counts")[0]
    assert (counts["relaxations"], counts["removals"], counts["passes"], counts["limit_reached"], counts["failed_first_pass"]) == (0, 4, 2, True, 2)


# --- 24.5: the loops ----------------------------------------------------------------------------------


def test_one_pass_goes_straight_to_removal(stage: Any) -> None:
    document, entries, _ = stage({"type": "integer", "maximum": 5, "minimum": 0}, [7, 1], soundness__max_passes=1)
    assert document == {"type": "integer", "minimum": 0} and not of_kind(entries, "relaxation")
    document, entries, _ = stage({"dependentRequired": {"a": ["b", "c"], "d": ["e"]}}, [{"a": 1}], soundness__max_passes=1)
    assert document == {"dependentRequired": {"d": ["e"]}} and len(of_kind(entries, "removed")) == 1


def test_the_pass_limit_is_read_and_counts_validations(make_ctx: Any) -> None:
    ctx = make_ctx(configured(soundness__max_passes=2))
    schema = {"properties": {"a": {"if": {"type": "integer"}, "then": {"maximum": 1}}}, "required": ["b"]}
    run_soundness(model_of(schema), store_of([{"a": 4}]), FlagSet(), ctx)
    report = ctx.report.build()
    assert {"name": "soundness.max_passes", "value": 2, "origin": "flag"} in report["resources"]
    assert of_kind(report["soundness"], "counts")[0]["passes"] == 2 and not of_kind(report["soundness"], "counts")[0]["limit_reached"]


TIGHT_ENTRY = {"$defs": {"d": {"type": "string", "maxLength": 1}}, "required": ["q"], "properties": {"q": {"$ref": "#/$defs/d"}}}


def test_a_constraint_inside_a_one_of_branch_is_removed_after_the_conversion(stage: Any) -> None:
    schema = {**TIGHT_ENTRY, "properties": {"q": {"$ref": "#/$defs/d"}, "p": {"oneOf": [{"$ref": "#/$defs/d"}, {"type": "null"}]}}}
    document, entries, _ = stage(schema, [{"q": "abc"}], soundness__max_passes=1)
    assert document["properties"]["p"] == {"anyOf": [{"$ref": "#/$defs/d"}, {"type": "null"}]} and document["$defs"]["d"] == STRING
    assert [entry["constraint"] for entry in of_kind(entries, "relaxation")] == ["/properties/p/oneOf"]
    assert [entry["constraint"] for entry in of_kind(entries, "removed")] == ["/$defs/d/maxLength"]
    counts = of_kind(entries, "counts")[0]
    assert (counts["relaxations"], counts["removals"]) == (1, 1)


def test_a_one_of_beside_an_any_of_is_removed_whole(stage: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    counts, real = [], kernel.keyword_count
    monkeypatch.setattr(kernel, "keyword_count", lambda root: counts.append(real(root)) or counts[-1])
    schema = {**TIGHT_ENTRY, "properties": {"q": {"$ref": "#/$defs/d"}, "p": {"anyOf": [True], "oneOf": [{"$ref": "#/$defs/d"}, {"type": "null"}]}}}
    document, entries, _ = stage(schema, [{"q": "abc"}], soundness__max_passes=1)
    assert document["properties"]["p"] == {"anyOf": [True]} and document["$defs"]["d"] == STRING
    assert sorted(entry["constraint"] for entry in of_kind(entries, "removed")) == ["/$defs/d/maxLength", "/properties/p/oneOf"]
    assert len(counts) == 3 and counts[2] < counts[1] == counts[0]


def test_a_removal_takes_the_not_and_the_if_it_is_reached_through(stage: Any) -> None:
    schema = {**TIGHT_ENTRY, "not": {"properties": {"z": {"$ref": "#/$defs/d"}}, "required": ["z"]}, "if": {"$ref": "#/$defs/d"}, "then": True}
    document, entries, _ = stage(schema, [{"q": "abc"}], soundness__max_passes=1)
    assert "not" not in document and "if" not in document and "then" not in document
    assert sorted(entry["constraint"] for entry in of_kind(entries, "removed")) == ["/$defs/d/maxLength", "/if", "/not"]


def test_a_removal_loop_past_its_bound_is_an_internal_error(stage: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    for count, message in ((0, "more rounds than the 0"), (3, "left 3 of 3")):
        monkeypatch.setattr(kernel, "keyword_count", lambda root, count=count: count)
        with pytest.raises(InferenceError, match=message) as failed:
            stage({"maximum": 5}, [7], soundness__max_passes=1)
        assert failed.value.stage == "Soundness" and failed.value.partial_report["status"]["state"] == "failed"


@pytest.mark.parametrize(
    ("schema", "named"),
    [({"properties": {"a": {"multipleOf": 2}}}, "/properties/a"), ({"$defs": {"d": {"allOf": [{"$ref": "#/$defs/d"}]}}, "$ref": "#/$defs/d"}, "unguarded cycle at '/$defs/d'")],
)
def test_a_schema_outside_the_fragment_fails_although_no_document_does(stage: Any, schema: Any, named: str) -> None:
    with pytest.raises(InferenceError, match="outside the Kernel_Fragment") as failed:
        stage(schema, [{}])
    assert failed.value.stage == "Soundness" and named in str(failed.value)


# --- 24.7: the token -----------------------------------------------------------------------------------


def test_the_token_survives_records_and_annotations_and_nothing_else(stage: Any, make_ctx: Any) -> None:
    _, _, sound = stage({"maximum": 9, "properties": {"x-a": INTEGER}}, [1])
    report, root = make_ctx().report, sound.model.root
    sound.model.provenance[ConstraintId(root.nid, "maximum")] = ProvenanceRecord.baseline("type", Support(1, 1))
    root.kw["x-provenance"] = {"a": 1}
    resolve_pointer(sound.model, "/properties/x-a").kw["x-latent-type"] = "id"
    assert model_digest(sound.model) == sound.token.digest
    assert emit_checked(sound.model, sound.token, report) == SchemaEmitter().emit(sound.model)
    for change in ({"maximum": 8}, {"properties": {}}, {"title": "t"}):
        changed = SchemaModel(SchemaNode(kw={**root.kw, **change}))
        with pytest.raises(InferenceError, match="after the last validation pass") as refused:
            emit_checked(changed, sound.token, report)
        assert refused.value.stage == "Schema_Emitter" and refused.value.partial_report["status"]["stage"] == "Schema_Emitter"
    for token in (None, CleanPass("0" * 64)):
        with pytest.raises(InferenceError):
            emit_checked(sound.model, token, report)


def test_the_report_of_the_stage_is_json(stage: Any) -> None:
    _, entries, _ = stage({"anyOf": [False], "items": False}, [[1.5], {"é": None}])
    assert canonical_dumps(entries) and relax.FALSE == "false"
