// Feature: verus-cov, Property 38: Reports validate against their schema with unique ids and resolvable references
//
// For all data models, the serialized Coverage_Report validates against the
// JSON Schema document of its Schema_Version, every function/element/
// obligation/check-record identifier is unique within the report, and every
// reference resolves to an object present in the report.
// Validates: Requirements 16.4, 16.9
//
// The reports are built by the real Report_Writer from generated inputs of
// both Result_Status values (`gen_writer`). The oracle shares no code with
// the writer or `parser::check_integrity`: it compiles the schema file with
// `jsonschema` itself and walks the JSON value. Reference positions come
// from the table `REFERENCES`, written from the schema; a test checks that
// the table names every property the schema types as an identifier, and
// another that every table row occurs in generated reports.

mod common;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use verus_cov_testkit::gen_writer::writer_case;

const SCHEMA_TEXT: &str = include_str!("../schema/coverage-report-2.1.0.schema.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Function,
    Element,
    Obligation,
    Check,
}

/// Where each kind of object is defined: its array and the `id` field.
const DEFINITIONS: [(&str, Kind); 4] = [
    ("/functions/[]/id", Kind::Function),
    ("/source_elements/[]/id", Kind::Element),
    ("/obligations/[]/id", Kind::Obligation),
    ("/check_records/[]/id", Kind::Check),
];

/// Every position of a reference, with array positions written `[]`.
const REFERENCES: [(&str, Kind); 23] = [
    ("/source_elements/[]/owning_function", Kind::Function),
    ("/obligations/[]/owning_function", Kind::Function),
    ("/obligations/[]/initial_core/[]", Kind::Element),
    ("/obligations/[]/final_core/[]", Kind::Element),
    (
        "/instrumentation_divergences/[]/obligation",
        Kind::Obligation,
    ),
    ("/instrumentation_divergences/[]/initial_check", Kind::Check),
    ("/check_records/[]/obligation", Kind::Obligation),
    ("/check_records/[]/function", Kind::Function),
    ("/check_records/[]/enabled_labels/[]", Kind::Element),
    ("/element_statuses/[]/element", Kind::Element),
    ("/obligation_statuses/[]/element", Kind::Element),
    ("/obligation_statuses/[]/obligation", Kind::Obligation),
    ("/obligation_statuses/[]/supporting_check", Kind::Check),
    ("/vacuity_warnings/[]/function", Kind::Function),
    ("/vacuity_warnings/[]/obligation", Kind::Obligation),
    ("/vacuity_warnings/[]/check", Kind::Check),
    (
        "/vacuity_warnings/[]/requires_clauses/[]/element",
        Kind::Element,
    ),
    ("/precondition_satisfiability/[]/function", Kind::Function),
    ("/precondition_satisfiability/[]/check", Kind::Check),
    ("/trusted_base/functions/[]/function", Kind::Function),
    ("/trusted_base/elements/[]/element", Kind::Element),
    ("/trusted_base/elements/[]/owning_function", Kind::Function),
    (
        "/trusted_base/elements/[]/covered_obligations/[]/obligation",
        Kind::Obligation,
    ),
];

/// Positions of rollups' function references, which the schema types as
/// identifiers too.
const ROLLUP_REFERENCE: (&str, Kind) = ("/rollups/functions/[]/function", Kind::Function);

/// Every string leaf of `v` with its pattern (array indices as `[]`).
fn leaves<'v>(v: &'v Value, pattern: &str, out: &mut Vec<(String, &'v str)>) {
    match v {
        Value::String(s) => out.push((pattern.to_owned(), s)),
        Value::Array(items) => {
            for item in items {
                leaves(item, &format!("{pattern}/[]"), out);
            }
        }
        Value::Object(fields) => {
            for (k, item) in fields {
                leaves(item, &format!("{pattern}/{k}"), out);
            }
        }
        _ => {}
    }
}

fn reference_table() -> BTreeMap<&'static str, Kind> {
    REFERENCES
        .iter()
        .chain([&ROLLUP_REFERENCE])
        .map(|(p, k)| (*p, *k))
        .collect()
}

/// The schema-validation errors, the duplicate identifiers and the dangling
/// references of `v`, and the reference patterns that occur in it.
fn check(v: &Value) -> (Vec<String>, BTreeSet<&'static str>) {
    static VALIDATOR: OnceLock<jsonschema::Validator> = OnceLock::new();
    let validator = VALIDATOR.get_or_init(|| {
        let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("the schema file is JSON");
        jsonschema::validator_for(&schema).expect("the schema compiles")
    });
    let mut problems = Vec::new();
    problems.extend(
        validator
            .iter_errors(v)
            .map(|e| format!("schema: {e} at {}", e.instance_path())),
    );

    let mut all = Vec::new();
    leaves(v, "", &mut all);
    let mut ids: BTreeMap<Kind, BTreeSet<&str>> = BTreeMap::new();
    for (pattern, kind) in DEFINITIONS {
        for (_, id) in all.iter().filter(|(p, _)| p == pattern) {
            if !ids.entry(kind).or_default().insert(id) {
                problems.push(format!("duplicate {kind:?} identifier {id}"));
            }
        }
    }
    let table = reference_table();
    let mut seen = BTreeSet::new();
    for (pattern, value) in &all {
        if let Some((p, kind)) = table.get_key_value(pattern.as_str()) {
            seen.insert(*p);
            if !ids.get(kind).is_some_and(|s| s.contains(value)) {
                problems.push(format!("{pattern} = {value} names no {kind:?}"));
            }
        }
    }
    (problems, seen)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn written_reports_validate_and_their_references_resolve(case in writer_case()) {
        let r = common::build(&case);
        let v = common::json(&r);
        prop_assert_eq!(v["schema_version"].as_str(), Some("2.1.0"));
        let (problems, _) = check(&v);
        prop_assert!(problems.is_empty(), "{:#?}", problems);
    }
}

/// The schema document is the one of Schema_Version 2.1.0.
#[test]
fn the_schema_file_is_the_one_of_its_version() {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).unwrap();
    assert!(
        schema["$id"]
            .as_str()
            .is_some_and(|id| id.ends_with("coverage-report-2.1.0.schema.json"))
    );
}

/// Every property the schema types as an identifier other than `id` has a
/// row in the table, by property name and kind.
#[test]
fn the_table_covers_every_identifier_property_of_the_schema() {
    fn walk(n: &Value, name: Option<&str>, out: &mut BTreeSet<(String, String)>) {
        match n {
            Value::Object(m) => {
                if let (Some(name), Some(Value::String(r))) = (name, m.get("$ref")) {
                    let def = r.rsplit('/').next().unwrap_or("");
                    if ["FunctionId", "ElementId", "ObligationId", "CheckId"].contains(&def)
                        && name != "id"
                    {
                        out.insert((name.to_owned(), def.to_owned()));
                    }
                }
                for (k, v) in m {
                    if k == "properties" {
                        if let Value::Object(props) = v {
                            for (pk, pv) in props {
                                walk(pv, Some(pk), out);
                            }
                        }
                    } else {
                        walk(v, name, out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|i| walk(i, name, out)),
            _ => {}
        }
    }
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).unwrap();
    let mut in_schema = BTreeSet::new();
    walk(&schema, None, &mut in_schema);
    let def = |k: Kind| match k {
        Kind::Function => "FunctionId",
        Kind::Element => "ElementId",
        Kind::Obligation => "ObligationId",
        Kind::Check => "CheckId",
    };
    let in_table: BTreeSet<(String, String)> = reference_table()
        .into_iter()
        .map(|(p, k)| {
            let name = p.rsplit('/').find(|s| *s != "[]").unwrap();
            (name.to_owned(), def(k).to_owned())
        })
        .collect();
    let missing: Vec<_> = in_schema.difference(&in_table).collect();
    assert!(
        missing.is_empty(),
        "schema identifier properties not in the table: {missing:?}"
    );
}

/// Every row of the table occurs in some generated report, so the walk does
/// check each kind of reference.
#[test]
fn generated_reports_use_every_reference_position() {
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut seen = BTreeSet::new();
    for _ in 0..2000 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let (_, s) = check(&common::json(&common::build(&case)));
        seen.extend(s);
    }
    let never: Vec<_> = reference_table()
        .into_keys()
        .filter(|p| !seen.contains(p))
        .collect();
    assert!(never.is_empty(), "never generated: {never:?}");
}
