//! Builds a Coverage_Report from a generated [`WriterCase`] with the real
//! Report_Writer, for Properties 36 to 40.

// Each test binary uses only some of these helpers.
#![allow(dead_code)]

use std::path::Path;
use verus_cov_model::defaults;
use verus_cov_model::report::{CoverageReport, ResultStatus};
use verus_cov_report::spans::SpanSelector;
use verus_cov_report::writer::{ReportInput, RunFacts, RunOutcome, VerifiedInput, build_report};
use verus_cov_testkit::gen_writer::{WRITER_ROOT, WriterCase, file_text};

/// The report the writer builds for `case`. Every Source_File reads as
/// [`file_text`]; any other file cannot be read.
pub fn build(case: &WriterCase) -> CoverageReport {
    let m = &case.metadata;
    let facts = RunFacts {
        verus_version: m.verus_version.clone(),
        z3_version: m.z3_version.clone(),
        z3_sha256: m.z3_sha256.clone(),
        platform_os: m.platform_os.clone(),
        platform_arch: m.platform_arch.clone(),
        verus_arguments: m.verus_arguments.clone(),
        added_verus_arguments: m.added_verus_arguments.clone(),
        solver_seed: m.solver_seed,
        cost_multiplier: m.cost_multiplier,
        shrinking_enabled: m.shrinking_enabled,
        time_budget_setting: m.time_budget_setting,
        time_budget_in_effect_seconds: m.time_budget_in_effect_seconds,
        verus_wall_ms: m.verus_wall_ms,
        total_run_ms: m.total_run_ms,
    };
    let outcome = match case.result_status {
        ResultStatus::Verified => RunOutcome::Verified(VerifiedInput {
            analysis: &case.analysis,
            vacuity_warnings: &case.vacuity_warnings,
            preconditions: &case.preconditions,
            precondition_checks: &case.precondition_checks,
        }),
        ResultStatus::VerificationFailed => RunOutcome::VerificationFailed {
            failed: &case.failed,
        },
    };
    let input = ReportInput {
        crate_name: &case.crate_name,
        target_crate_root: WRITER_ROOT,
        facts: &facts,
        source: &case.source,
        trust: &case.trust,
        diagnostics: &case.driver_diagnostics,
        outcome,
    };
    let files: Vec<&str> = case
        .source
        .source_files
        .iter()
        .map(String::as_str)
        .collect();
    let sources: Vec<String> = files.iter().map(|f| format!("{WRITER_ROOT}/{f}")).collect();
    let selector = SpanSelector::new(
        WRITER_ROOT,
        Path::new(WRITER_ROOT),
        files,
        defaults::COLUMN_UNIT,
        move |path: &str| sources.iter().any(|s| s == path).then(file_text),
    );
    build_report(&input, selector).unwrap_or_else(|e| panic!("build_report failed: {e}"))
}

/// The report as the JSON value it serializes to.
pub fn json(r: &CoverageReport) -> serde_json::Value {
    serde_json::to_value(r).expect("a report serializes")
}
