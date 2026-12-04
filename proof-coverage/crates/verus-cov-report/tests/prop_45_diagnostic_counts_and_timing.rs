// Feature: verus-cov, Property 45: Diagnostic kind counts and timing sums are faithful aggregates
//
// For all runs, the per-kind Diagnostic counts in the Target_Crate Rollup sum
// to the number of Diagnostics in the report, and each recorded timing sum
// (Initial, Confirmation, Shrink, Precondition) equals the sum of the
// corresponding Check_Record durations, reported as 0 when no Check of that
// group ran.
// Validates: Requirements 20.4, 22.2, 22.3, 22.4
//
// The reports are built by the real Report_Writer from generated inputs of
// both Result_Status values (`gen_writer`). The oracle shares no code with
// the writer or `rollup.rs`: it reads the serialized report, counts the
// `diagnostics` array per kind itself, takes the list of kinds from the
// schema's `DiagnosticKind` enum, and adds up `check_records[*].duration_ms`
// per `kind` in 128-bit arithmetic. A verification_failed report has no
// Rollups and no Check_Records (Requirements 16.6, 16.7), so its Diagnostic
// counts have nowhere to be and every sum must be 0 (22.4).

mod common;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::report::ResultStatus;
use verus_cov_testkit::gen_writer::{WriterCase, writer_case};

const SCHEMA_TEXT: &str = include_str!("../schema/coverage-report-2.0.0.schema.json");

/// The Check groups of Requirement 22.3: the `kind` of a Check_Record and the
/// run-metadata field holding the sum of its durations.
const GROUPS: [(&str, &str); 4] = [
    ("initial", "sum_initial_ms"),
    ("confirmation", "sum_confirmation_ms"),
    ("shrink", "sum_shrink_ms"),
    ("precondition", "sum_precondition_ms"),
];

/// The documented Diagnostic kinds, from the schema document.
fn documented_kinds() -> Vec<String> {
    let schema: Value = serde_json::from_str(SCHEMA_TEXT).expect("the schema is JSON");
    schema["$defs"]["DiagnosticKind"]["enum"]
        .as_array()
        .expect("DiagnosticKind lists its values")
        .iter()
        .map(|k| k.as_str().expect("kinds are strings").to_owned())
        .collect()
}

fn report(case: &WriterCase) -> Value {
    common::json(&common::build(case))
}

/// Every violation of the property in one report, empty when it holds.
fn violations(case: &WriterCase, r: &Value, kinds: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let diagnostics = r["diagnostics"].as_array().expect("diagnostics is present");

    // Diagnostic kind counts (20.4).
    let mut counted: BTreeMap<&str, u64> = kinds.iter().map(|k| (k.as_str(), 0)).collect();
    for d in diagnostics {
        let kind = d["kind"].as_str().unwrap_or("<no kind>");
        match counted.get_mut(kind) {
            Some(n) => *n += 1,
            None => out.push(format!("diagnostic of undocumented kind {kind}")),
        }
    }
    match (case.result_status, r.get("rollups")) {
        (ResultStatus::Verified, Some(rollups)) => {
            let reported = &rollups["target_crate"]["diagnostic_kind_counts"];
            match reported.as_object() {
                None => out.push("diagnostic_kind_counts is not an object".into()),
                Some(map) => {
                    let keys: BTreeSet<&str> = map.keys().map(String::as_str).collect();
                    let want: BTreeSet<&str> = kinds.iter().map(String::as_str).collect();
                    if keys != want {
                        out.push(format!("kinds {keys:?}, documented {want:?}"));
                    }
                    let mut total: u64 = 0;
                    for (kind, n) in &counted {
                        let got = map.get(*kind).and_then(Value::as_u64);
                        total += got.unwrap_or(0);
                        if got != Some(*n) {
                            out.push(format!("{kind}: reported {got:?}, counted {n}"));
                        }
                    }
                    if total != diagnostics.len() as u64 {
                        out.push(format!(
                            "counts sum to {total}, the report has {} Diagnostics",
                            diagnostics.len()
                        ));
                    }
                }
            }
        }
        (ResultStatus::Verified, None) => out.push("a verified report without Rollups".into()),
        (ResultStatus::VerificationFailed, Some(_)) => {
            out.push("a verification_failed report with Rollups".into())
        }
        (ResultStatus::VerificationFailed, None) => {}
    }

    // Timing sums (22.3, 22.4).
    let records: &[Value] = r
        .get("check_records")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    if case.result_status == ResultStatus::VerificationFailed && !records.is_empty() {
        out.push("a verification_failed report with Check_Records".into());
    }
    let meta = &r["run_metadata"];
    for (kind, field) in GROUPS {
        let sum: u128 = records
            .iter()
            .filter(|c| c["kind"] == kind)
            .map(|c| u128::from(c["duration_ms"].as_u64().expect("duration_ms is a count")))
            .sum();
        let got = meta[field].as_u64().map(u128::from);
        if got != Some(sum) {
            out.push(format!(
                "{field}: reported {got:?}, Check_Records sum to {sum}"
            ));
        }
    }
    let kinds_seen: BTreeSet<&str> = records.iter().filter_map(|c| c["kind"].as_str()).collect();
    for k in kinds_seen {
        if !GROUPS.iter().any(|(g, _)| *g == k) {
            out.push(format!("Check_Record of unknown kind {k}"));
        }
    }

    // The two other Timing_Fields of 22.2 are the measured values the run
    // passed in, unchanged.
    for (field, want) in [
        ("verus_wall_ms", case.metadata.verus_wall_ms),
        ("total_run_ms", case.metadata.total_run_ms),
    ] {
        if meta[field].as_u64() != Some(want) {
            out.push(format!(
                "{field}: reported {}, measured {want}",
                meta[field]
            ));
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn diagnostic_counts_and_timing_sums_are_faithful(case in writer_case()) {
        let kinds = documented_kinds();
        let r = report(&case);
        let v = violations(&case, &r, &kinds);
        prop_assert!(v.is_empty(), "{:?}", v);
    }
}

/// The generator reaches the cases the property is about: several
/// Diagnostics of one kind, kinds with no Diagnostic, a report with none,
/// and each Check group both run and not run.
#[test]
fn generated_reports_exercise_counts_and_sums() {
    let kinds = documented_kinds();
    let mut runner = TestRunner::deterministic();
    let strategy = writer_case();
    let mut seen = BTreeSet::new();
    for _ in 0..1500 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let r = report(&case);
        assert!(violations(&case, &r, &kinds).is_empty());
        let diagnostics = r["diagnostics"].as_array().unwrap();
        if diagnostics.is_empty() {
            seen.insert("no diagnostics".to_owned());
        }
        let mut per_kind: BTreeMap<&str, usize> = BTreeMap::new();
        for d in diagnostics {
            *per_kind.entry(d["kind"].as_str().unwrap()).or_insert(0) += 1;
        }
        if per_kind.values().any(|n| *n >= 2) {
            seen.insert("two diagnostics of one kind".to_owned());
        }
        if case.result_status == ResultStatus::Verified && per_kind.len() < kinds.len() {
            seen.insert("a kind with count 0".to_owned());
        }
        if case.result_status == ResultStatus::VerificationFailed {
            seen.insert("verification_failed".to_owned());
        }
        let records = r.get("check_records").and_then(Value::as_array);
        for (kind, field) in GROUPS {
            let ran = records.is_some_and(|rs| rs.iter().any(|c| c["kind"] == kind));
            let sum = r["run_metadata"][field].as_u64().unwrap();
            seen.insert(format!("{kind} {}", if ran { "ran" } else { "not run" }));
            if ran && sum > 0 {
                seen.insert(format!("{kind} positive sum"));
            }
        }
    }
    let mut want: Vec<String> = [
        "no diagnostics",
        "two diagnostics of one kind",
        "a kind with count 0",
        "verification_failed",
    ]
    .map(str::to_owned)
    .into();
    for (kind, _) in GROUPS {
        want.push(format!("{kind} ran"));
        want.push(format!("{kind} not run"));
        want.push(format!("{kind} positive sum"));
    }
    for w in want {
        assert!(seen.contains(&w), "never generated: {w}");
    }
}
