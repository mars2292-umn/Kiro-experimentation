//! Task 25.10: two runs that differ only in the report output path give
//! reports equal as JSON once every Timing_Field is removed (Requirements
//! 19.3, 19.5, 19.8).
//!
//! The Timing_Fields are taken from the requirements, not from the writer:
//!
//! - 19.8: the Time_Budget in effect, `run_metadata.time_budget_in_effect_seconds`;
//! - 22.2: the Verus invocations' wall-clock time and the whole run's,
//!   `run_metadata.verus_wall_ms` and `run_metadata.total_run_ms`;
//! - 22.3: the sums of Check durations per kind, `run_metadata.sum_initial_ms`,
//!   `sum_confirmation_ms`, `sum_shrink_ms` and `sum_precondition_ms`;
//! - the glossary's Check_Record ("wall-clock duration"),
//!   `check_records[*].duration_ms`.
//!
//! Removing a field that is missing fails the test, so a renamed field cannot
//! slip out of the comparison. Requirement 19.5 holds only when neither run
//! exhausted its Time_Budget; both pairs assert that it was not.

use crate::harness::{Fixture, require_tools};
use serde_json::Value;
use verus_cov_cli::exit::ExitStatus;

/// The Timing_Fields of `run_metadata` (19.8, 22.2, 22.3).
const RUN_METADATA_TIMING: [&str; 7] = [
    "time_budget_in_effect_seconds",
    "verus_wall_ms",
    "total_run_ms",
    "sum_initial_ms",
    "sum_confirmation_ms",
    "sum_shrink_ms",
    "sum_precondition_ms",
];

/// The report without its Timing_Fields; panics if one is missing.
fn without_timing(mut report: Value) -> Value {
    let meta = report
        .get_mut("run_metadata")
        .and_then(Value::as_object_mut)
        .expect("run_metadata");
    for f in RUN_METADATA_TIMING {
        assert!(meta.remove(f).is_some(), "run_metadata.{f} is missing");
    }
    let records = report
        .get_mut("check_records")
        .and_then(Value::as_array_mut)
        .expect("check_records");
    assert!(!records.is_empty(), "no Check_Record");
    for r in records {
        let r = r.as_object_mut().expect("a Check_Record object");
        assert!(
            r.remove("duration_ms").is_some(),
            "a Check_Record without duration_ms"
        );
    }
    report
}

/// The first path at which two JSON values differ, for the failure message.
fn first_difference(a: &Value, b: &Value, at: String) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => {
                        if let Some(d) = first_difference(p, q, format!("{at}.{k}")) {
                            return Some(d);
                        }
                    }
                    _ => return Some(format!("{at}.{k}: present in one report only")),
                }
            }
            None
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(i, (p, q))| first_difference(p, q, format!("{at}[{i}]"))),
        _ if a == b => None,
        _ => Some(format!("{at}: {a} vs {b}")),
    }
}

/// Runs `verified_basic` twice in one copy with `options`, once per output
/// path, and returns both reports' JSON.
fn pair(options: &[&str]) -> (Value, Value) {
    let tools = crate::harness::tools().expect("checked by the caller");
    let fixture = Fixture::copy("verified_basic");
    std::fs::create_dir(fixture.join("reports")).expect("a report directory");
    let run = |output: &str| {
        let out = fixture
            .run(&tools)
            .options(
                options
                    .iter()
                    .map(|o| o.to_string())
                    .chain([format!("--verus-cov-output={output}")]),
            )
            .output();
        out.assert_exit(ExitStatus::Success);
        out.report_json()
    };
    (run("a.json"), run("reports/b.json"))
}

fn assert_equal_without_timing(a: Value, b: Value) {
    for r in [&a, &b] {
        assert_eq!(
            r["run_metadata"]["time_budget_exhausted"],
            Value::Bool(false),
            "a run exhausted its Time_Budget, so 19.5 does not apply"
        );
    }
    let (a, b) = (without_timing(a), without_timing(b));
    if let Some(d) = first_difference(&a, &b, String::new()) {
        panic!("the reports differ beyond the Timing_Fields at {d}");
    }
    assert_eq!(a, b);
}

/// An explicit Time_Budget: the setting is that duration in both reports and
/// the Time_Budget in effect equals it (19.3, 19.8).
#[test]
fn an_explicit_time_budget_gives_equal_reports() {
    let _ = require_tools!();
    let (a, b) = pair(&["--verus-cov-time-budget=10m"]);
    for r in [&a, &b] {
        let meta = &r["run_metadata"];
        assert_eq!(
            meta["time_budget_in_effect_seconds"].as_f64(),
            Some(600.0),
            "the Time_Budget in effect: {meta}"
        );
        assert_ne!(
            meta["time_budget_setting"]["kind"], "derived_from_verus_time",
            "an explicit budget recorded as the default rule: {meta}"
        );
    }
    assert_eq!(
        a["run_metadata"]["time_budget_setting"],
        b["run_metadata"]["time_budget_setting"]
    );
    assert_equal_without_timing(a, b);
}

/// The default Time_Budget: the report records the Default_Settings rule as
/// the setting, the same in both runs, apart from the seconds it yields in
/// each run, which is a Timing_Field and may differ (19.3, 19.8).
#[test]
fn the_default_time_budget_gives_equal_reports() {
    let _ = require_tools!();
    let (a, b) = pair(&[]);
    for r in [&a, &b] {
        let meta = &r["run_metadata"];
        assert_eq!(
            meta["time_budget_setting"]["kind"], "derived_from_verus_time",
            "the default rule is not the recorded setting: {meta}"
        );
        let in_effect = meta["time_budget_in_effect_seconds"]
            .as_f64()
            .expect("the Time_Budget in effect");
        assert!(in_effect > 0.0, "the Time_Budget in effect: {meta}");
        // The budget is spent only by Shrink_Checks (9.2); the margin makes
        // an exhausted budget, which 19.5 excludes, unlikely here.
        let shrink_s = meta["sum_shrink_ms"].as_f64().expect("sum_shrink_ms") / 1000.0;
        assert!(shrink_s < in_effect, "{meta}");
    }
    assert_eq!(
        a["run_metadata"]["time_budget_setting"],
        b["run_metadata"]["time_budget_setting"]
    );
    assert_equal_without_timing(a, b);
}
