//! The smoke test of task 25.1 on `tests/fixtures/verified_basic`
//! (Requirements 1.6, 16.4, 16.11).

use crate::harness::{Fixture, require_tools};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::{REPORT_OUTPUT_PATH, SOLVER_SEED};
use verus_cov_model::report::ResultStatus;
use verus_cov_report::summary::terminal_summary;

/// A verifying crate with the Default_Settings: Success, a schema-valid
/// verified report the Report_Parser reads, its Terminal_Summary on standard
/// output, and no file of the crate changed.
#[test]
fn verified_basic_succeeds_with_a_valid_report() {
    let tools = require_tools!();
    let fixture = Fixture::copy("verified_basic");
    let before = fixture.snapshot();

    let out = fixture.run(&tools).output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    assert_eq!(report.result_status, ResultStatus::Verified);
    let obligations = report.obligations.as_ref().expect("obligations");
    assert!(!obligations.is_empty(), "no Proof_Obligation");
    let checks = report.check_records.as_ref().expect("check_records");
    assert!(!checks.is_empty(), "no Check_Record");
    assert_eq!(report.run_metadata.solver_seed, SOLVER_SEED);
    assert!(report.failed_obligations.is_none());
    // The Terminal_Summary is the one of this report (Requirement 18).
    assert_eq!(out.report_given, REPORT_OUTPUT_PATH);
    assert_eq!(
        out.stdout,
        terminal_summary(&report, Path::new(REPORT_OUTPUT_PATH))
    );
    // Only the report was added (Requirements 1.8, 1.9).
    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}

/// The given Solver_Seed reaches every Check (Requirement 19.1): every check
/// command Verus_Cov sends to Z3 follows a reset and both seed options with
/// that seed, and there is one such command per Check_Record.
#[test]
fn every_check_gets_the_given_seed() {
    let tools = require_tools!();
    let fixture = Fixture::copy("verified_basic");
    let seed = 12_345u32;

    // A Time_Budget no Check reaches, so that no Check is interrupted.
    let out = fixture
        .run(&tools)
        .options([
            format!("--verus-cov-seed={seed}"),
            "--verus-cov-time-budget=10m".to_owned(),
        ])
        .log_z3()
        .output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    assert_eq!(report.run_metadata.solver_seed, seed);
    let records = report.check_records.as_ref().expect("check_records").len();
    assert!(!out.z3_sessions.is_empty(), "no Z3 session was logged");

    let mut checks = 0;
    for session in &out.z3_sessions {
        // The text from one `(reset)` to the next: one Check's commands.
        for segment in session.split("(reset)\n").filter(|s| !s.is_empty()) {
            let n = segment
                .lines()
                .filter(|l| *l == "(check-sat)" || l.starts_with("(check-sat-assuming "))
                .count();
            assert_eq!(n, 1, "one check per reset:\n{segment}");
            checks += 1;
            let seeds: Vec<&str> = segment
                .lines()
                .filter(|l| l.contains("random_seed"))
                .collect();
            assert_eq!(
                seeds,
                [
                    format!("(set-option :smt.random_seed {seed})"),
                    format!("(set-option :sat.random_seed {seed})"),
                ],
                "the seed options of a Check"
            );
        }
    }
    assert_eq!(checks, records, "one logged check per Check_Record");
}
