// Feature: verus-cov, Property 39: Arrays are sorted by their documented sort key
//
// For all Coverage_Reports, each array is ordered by the sort key the schema
// states for it, and two items share a sort key only if they are identical.
// Identical items are allowed only in arrays that are multisets by nature
// (`MULTISETS`): the spans of a function's requires clauses, where two
// clauses without a span both give null. Elsewhere a repeated item is an
// error.
// Validates: Requirements 16.10
//
// The reports are built by the real Report_Writer from generated inputs of
// both Result_Status values (`gen_writer`). The oracle shares no code with
// the writer: `ARRAYS` gives, for each array the schema gives an
// `x-sort-key`, the schema location, the exact `x-sort-key` text, the
// position of the array in a report, and a key read from the JSON item. A
// test checks that the table matches the schema text for text, so a changed
// sort key fails until its comparator here is reviewed.
//
// How each sort-key form is read:
// - "id", "<x> identifier", "module_path", "rust_path": the string by byte
//   value.
// - "span (file path by byte value, then start line, start column, end line
//   and end column, with null spans last)": the tuple (null, file bytes,
//   start line, start column, end line, end column) with null after every
//   span.
// - "kind in the order A, B, ...": the position of the value in that list;
//   for Diagnostics "in the order of DiagnosticKind" is the order of the
//   schema's `DiagnosticKind` enum.
// - "then X for A and Y for B": X when the item is an A, Y when it is a B.
// - "null spans in the order Verus reported them (verus_order)": after the
//   span, `verus_order` for an item whose span is null only.
// - "position on the command line (not sorted)": the order of the input
//   arguments, unchanged.

mod common;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::sync::OnceLock;
use verus_cov_model::report::RecordedArgument;
use verus_cov_testkit::gen_writer::{WriterCase, writer_case};

const SCHEMA_TEXT: &str = include_str!("../schema/coverage-report-2.0.0.schema.json");

/// One component of a sort key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Bytes(Vec<u8>),
    Rank(usize),
    /// `(is_null, file, start line, start column, end line, end column)`:
    /// a null span sorts after every span.
    Span(bool, Vec<u8>, u64, u64, u64, u64),
    Number(u64),
    /// Absent where the key does not apply to the item.
    None,
}

type KeyFn = fn(&Value) -> Vec<Part>;

fn s(v: &Value, field: &str) -> Part {
    Part::Bytes(v[field].as_str().unwrap_or("").as_bytes().to_vec())
}

fn whole(v: &Value) -> Part {
    Part::Bytes(v.as_str().expect("an identifier").as_bytes().to_vec())
}

fn span(v: &Value) -> Part {
    if v.is_null() {
        return Part::Span(true, vec![], 0, 0, 0, 0);
    }
    let n = |k: &str| v[k].as_u64().expect("a span number");
    Part::Span(
        false,
        v["file"].as_str().expect("a file").as_bytes().to_vec(),
        n("start_line"),
        n("start_col"),
        n("end_line"),
        n("end_col"),
    )
}

fn rank(v: &Value, order: &[&str]) -> Part {
    let x = v.as_str().expect("an enum value");
    Part::Rank(
        order
            .iter()
            .position(|o| *o == x)
            .unwrap_or_else(|| panic!("{x} is not in {order:?}")),
    )
}

/// The order of the schema's `DiagnosticKind` enum.
fn diagnostic_kinds() -> &'static [&'static str] {
    static KINDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    KINDS.get_or_init(|| {
        let schema: Value = serde_json::from_str(SCHEMA_TEXT).unwrap();
        schema["$defs"]["DiagnosticKind"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| &*k.as_str().unwrap().to_owned().leak())
            .collect()
    })
}

fn diagnostic_key(v: &Value) -> Vec<Part> {
    vec![
        span(&v["span"]),
        rank(&v["kind"], diagnostic_kinds()),
        s(v, "message"),
    ]
}

fn failed_key(v: &Value) -> Vec<Part> {
    let order = if v["span"].is_null() {
        Part::Number(v["verus_order"].as_u64().unwrap())
    } else {
        Part::None
    };
    vec![span(&v["span"]), order]
}

fn warning_key(v: &Value) -> Vec<Part> {
    let kind = rank(
        &v["kind"],
        &[
            "unsatisfiable_preconditions",
            "body_independent_postcondition",
        ],
    );
    let by = match v["kind"].as_str() {
        Some("unsatisfiable_preconditions") => s(v, "function"),
        _ => s(v, "obligation"),
    };
    vec![kind, by]
}

fn reason_key(v: &Value) -> Vec<Part> {
    let kind = rank(
        &v["kind"],
        &[
            "external_body",
            "external",
            "contains_assume",
            "unsupported_feature",
        ],
    );
    if v["kind"] != "unsupported_feature" {
        return vec![kind];
    }
    let cause = &v["cause"];
    let text = if cause["kind"] == "unknown_attribute" {
        s(cause, "attribute_text")
    } else {
        s(cause, "description")
    };
    vec![
        kind,
        rank(
            &cause["kind"],
            &["unknown_attribute", "uninspected_construct"],
        ),
        span(&cause["span"]),
        text,
    ]
}

/// The arrays: schema location, `x-sort-key`, report position, key.
/// Arrays whose items may repeat (see the header).
const MULTISETS: &[&str] = &["/vacuity_warnings/[]/requires_spans"];

const ARRAYS: &[(&str, &str, &str, KeyFn)] = &[
    (
        "/properties/diagnostics",
        "span (file path by byte value, then start line, start column, end line and end column, with null spans last), then kind in the order of DiagnosticKind, then message by byte value",
        "/diagnostics",
        diagnostic_key,
    ),
    ("/properties/functions", "id", "/functions", |v| {
        vec![s(v, "id")]
    }),
    (
        "/properties/source_elements",
        "id",
        "/source_elements",
        |v| vec![s(v, "id")],
    ),
    ("/properties/obligations", "id", "/obligations", |v| {
        vec![s(v, "id")]
    }),
    (
        "/properties/instrumentation_divergences",
        "obligation identifier",
        "/instrumentation_divergences",
        |v| vec![s(v, "obligation")],
    ),
    ("/properties/check_records", "id", "/check_records", |v| {
        vec![s(v, "id")]
    }),
    (
        "/properties/element_statuses",
        "element identifier, then category in the order spec, safety, unclassified",
        "/element_statuses",
        |v| {
            vec![
                s(v, "element"),
                rank(&v["category"], &["spec", "safety", "unclassified"]),
            ]
        },
    ),
    (
        "/properties/obligation_statuses",
        "obligation identifier, then element identifier",
        "/obligation_statuses",
        |v| vec![s(v, "obligation"), s(v, "element")],
    ),
    (
        "/properties/vacuity_warnings",
        "kind in the order unsatisfiable_preconditions, body_independent_postcondition, then function identifier for unsatisfiable_preconditions and obligation identifier for body_independent_postcondition",
        "/vacuity_warnings",
        warning_key,
    ),
    (
        "/properties/precondition_satisfiability",
        "function identifier",
        "/precondition_satisfiability",
        |v| vec![s(v, "function")],
    ),
    (
        "/properties/failed_obligations",
        "file path by byte value, then start line, start column, end line and end column, with null spans last; null spans in the order Verus reported them (verus_order)",
        "/failed_obligations",
        failed_key,
    ),
    (
        "/$defs/TrustedBaseFunction/properties/reasons",
        "kind in the order external_body, external, contains_assume, unsupported_feature; unsupported_feature reasons by cause kind (unknown_attribute, uninspected_construct), then cause span (file path by byte value, then start line, start column, end line and end column, with null spans last), then attribute_text or description",
        "/trusted_base/functions/[]/reasons",
        reason_key,
    ),
    (
        "/$defs/TrustedBaseFunction/properties/assuming_attributes",
        "span (file path by byte value, then start line, start column, end line and end column, with null spans last), then attribute_text",
        "/trusted_base/functions/[]/assuming_attributes",
        |v| vec![span(&v["span"]), s(v, "attribute_text")],
    ),
    (
        "/$defs/TrustedElement/properties/covered_obligations",
        "obligation identifier",
        "/trusted_base/elements/[]/covered_obligations",
        |v| vec![s(v, "obligation")],
    ),
    (
        "/$defs/TrustedBaseSection/properties/functions",
        "function identifier",
        "/trusted_base/functions",
        |v| vec![s(v, "function")],
    ),
    (
        "/$defs/TrustedBaseSection/properties/items",
        "rust_path, then kind in the order constant, datatype, type_specification, then span (file path by byte value, then start line, start column, end line and end column, with null spans last)",
        "/trusted_base/items",
        |v| {
            vec![
                s(v, "rust_path"),
                rank(&v["kind"], &["constant", "datatype", "type_specification"]),
                span(&v["span"]),
            ]
        },
    ),
    (
        "/$defs/TrustedBaseSection/properties/elements",
        "element identifier",
        "/trusted_base/elements",
        |v| vec![s(v, "element")],
    ),
    (
        "/$defs/TrustedBaseSection/properties/modules",
        "module_path",
        "/trusted_base/modules",
        |v| vec![s(v, "module_path")],
    ),
    (
        "/$defs/ProofObligation/properties/initial_core",
        "element identifier",
        "/obligations/[]/initial_core",
        |v| vec![whole(v)],
    ),
    (
        "/$defs/ProofObligation/properties/final_core",
        "element identifier",
        "/obligations/[]/final_core",
        |v| vec![whole(v)],
    ),
    (
        "/$defs/CheckRecord/properties/enabled_labels",
        "element identifier",
        "/check_records/[]/enabled_labels",
        |v| vec![whole(v)],
    ),
    (
        "/$defs/Rollups/properties/functions",
        "function identifier",
        "/rollups/functions",
        |v| vec![s(v, "function")],
    ),
    (
        "/$defs/Rollups/properties/modules",
        "module_path",
        "/rollups/modules",
        |v| vec![s(v, "module_path")],
    ),
    (
        "/$defs/VacuityWarning/oneOf[0]/properties/requires_spans",
        "file path by byte value, then start line, start column, end line and end column, with null spans last",
        "/vacuity_warnings/[]/requires_spans",
        |v| vec![span(v)],
    ),
    (
        "/$defs/VacuityWarning/oneOf[1]/properties/requires_clauses",
        "element identifier",
        "/vacuity_warnings/[]/requires_clauses",
        |v| vec![s(v, "element")],
    ),
];

/// The arrays the schema marks as not sorted: their order is the input's.
const UNSORTED: [(&str, &str); 2] = [
    (
        "/$defs/RunMetadata/properties/verus_arguments",
        "position on the command line (not sorted)",
    ),
    (
        "/$defs/RunMetadata/properties/added_verus_arguments",
        "position on the Verus command line (not sorted)",
    ),
];

/// The arrays at `pattern` in `v` (`[]` stands for every array item).
fn arrays_at<'v>(v: &'v Value, pattern: &str) -> Vec<&'v Vec<Value>> {
    let mut nodes = vec![v];
    for part in pattern.split('/').filter(|p| !p.is_empty()) {
        nodes = nodes
            .into_iter()
            .flat_map(|n| -> Vec<&Value> {
                if part == "[]" {
                    n.as_array().map(|a| a.iter().collect()).unwrap_or_default()
                } else {
                    n.get(part).into_iter().collect()
                }
            })
            .collect();
    }
    nodes.into_iter().filter_map(Value::as_array).collect()
}

/// The order violations of `v`, and the patterns that held an array of at
/// least two items.
fn violations(v: &Value) -> (Vec<String>, BTreeSet<&'static str>) {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (_, _, pattern, key) in ARRAYS {
        for array in arrays_at(v, pattern) {
            if array.len() >= 2 {
                seen.insert(*pattern);
            }
            for pair in array.windows(2) {
                let (a, b) = (key(&pair[0]), key(&pair[1]));
                match a.cmp(&b) {
                    Ordering::Less => {}
                    Ordering::Greater => {
                        out.push(format!("{pattern}: {} before {}", pair[0], pair[1]))
                    }
                    Ordering::Equal if pair[0] != pair[1] => out.push(format!(
                        "{pattern}: {} and {} share a sort key",
                        pair[0], pair[1]
                    )),
                    Ordering::Equal if MULTISETS.contains(pattern) => {}
                    Ordering::Equal => out.push(format!("{pattern}: {} twice", pair[0])),
                }
            }
        }
    }
    (out, seen)
}

fn arguments(args: &[RecordedArgument]) -> Value {
    serde_json::to_value(args).unwrap()
}

fn unsorted_in_input_order(case: &WriterCase, v: &Value) -> Result<(), String> {
    let m = &v["run_metadata"];
    if m["verus_arguments"] != arguments(&case.metadata.verus_arguments) {
        return Err("verus_arguments are not in command-line order".into());
    }
    if m["added_verus_arguments"] != arguments(&case.metadata.added_verus_arguments) {
        return Err("added_verus_arguments are not in command-line order".into());
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn written_arrays_are_sorted_by_their_documented_keys(case in writer_case()) {
        let v = common::json(&common::build(&case));
        let (bad, _) = violations(&v);
        prop_assert!(bad.is_empty(), "{:#?}", bad);
        if let Err(e) = unsorted_in_input_order(&case, &v) {
            prop_assert!(false, "{}", e);
        }
    }
}

/// The table names exactly the arrays the schema gives a sort key, with the
/// schema's text.
#[test]
fn the_table_matches_the_schema_sort_keys() {
    fn walk(n: &Value, path: String, out: &mut Vec<(String, String)>) {
        match n {
            Value::Object(m) => {
                if let Some(Value::String(k)) = m.get("x-sort-key") {
                    out.push((path.clone(), k.clone()));
                }
                for (k, v) in m {
                    walk(v, format!("{path}/{k}"), out);
                }
            }
            Value::Array(items) => {
                for (i, v) in items.iter().enumerate() {
                    walk(v, format!("{path}[{i}]"), out);
                }
            }
            _ => {}
        }
    }
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).unwrap();
    let mut in_schema = Vec::new();
    walk(&schema, String::new(), &mut in_schema);
    in_schema.sort();
    let mut in_table: Vec<(String, String)> = ARRAYS
        .iter()
        .map(|(p, k, _, _)| (p.to_string(), k.to_string()))
        .chain(UNSORTED.iter().map(|(p, k)| (p.to_string(), k.to_string())))
        .collect();
    in_table.sort();
    assert_eq!(in_table, in_schema);
}

/// Every array of the table holds two or more items in some generated
/// report, so each comparator is exercised.
#[test]
fn generated_reports_exercise_every_array() {
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut seen = BTreeSet::new();
    for _ in 0..2000 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        seen.extend(violations(&common::json(&common::build(&case))).1);
    }
    let never: Vec<&str> = ARRAYS
        .iter()
        .map(|(_, _, p, _)| *p)
        .filter(|p| !seen.contains(p))
        .collect();
    assert!(never.is_empty(), "never two items: {never:?}");
}
