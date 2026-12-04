//! Task 25.3 on `tests/fixtures/failing` (Requirements 2.1, 2.2, 2.3, 2.5,
//! 2.7): a crate that does not verify gives Verification_Failure, a
//! verification_failed report listing each Failed_Obligation once with its
//! span and Verus's message, no Check at all, and the Terminal_Summary of
//! Requirement 2.5.
//!
//! The failing goals are found by the marker comment on their source line
//! (`// FAILS`); their spans are worked out from the fixture source, not
//! taken from the writer.

use crate::harness::{Fixture, require_tools};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::report::ResultStatus;
use verus_cov_model::span::SpanMark;
use verus_cov_report::summary::terminal_summary;

const ROOT_FILE: &str = "src/lib.rs";
/// Spans are relative to the Target_Crate_Root, the directory of the crate
/// root file.
const SPAN_FILE: &str = "lib.rs";

/// One goal the fixture expects to fail: the text of the goal expression on
/// its marked line, and the message Verus reports for it.
struct Expected {
    expression: &'static str,
    message: &'static str,
}

/// In source order, which is the order of Requirement 2.6 here (one file).
const EXPECTED: [Expected; 2] = [
    Expected {
        expression: "r < x",
        message: "postcondition not satisfied",
    },
    Expected {
        expression: "x < 50",
        message: "assertion failed",
    },
];

/// (line, start column, end column) of each expected goal: 1-based, the end
/// column exclusive (Requirement 17.1), columns in characters of this ASCII
/// file.
fn expected_spans(fixture: &Fixture) -> Vec<(u32, u32, u32)> {
    let text = std::fs::read_to_string(fixture.join(ROOT_FILE)).expect("the fixture source");
    let marked: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim_end().ends_with("// FAILS"))
        .collect();
    assert_eq!(marked.len(), EXPECTED.len(), "one `// FAILS` line per goal");
    marked
        .iter()
        .zip(EXPECTED.iter())
        .map(|((i, line), e)| {
            let at = line
                .find(e.expression)
                .unwrap_or_else(|| panic!("`{}` is not on line {}", e.expression, i + 1));
            let n = |x: usize| u32::try_from(x).expect("a short file");
            (n(i + 1), n(at + 1), n(at + 1 + e.expression.len()))
        })
        .collect()
}

/// Verification_Failure after the summary; the report lists both failures
/// once, in span order, with the span of each goal (marked direct) and
/// Verus's message unchanged; every coverage section is absent; no Check
/// ran (no Check_Record, and no Z3 session of Verus_Cov's own); the summary
/// has the lines of Requirements 2.5 and 2.7; no source file changed.
#[test]
fn a_failing_crate_is_reported_without_any_check() {
    let tools = require_tools!();
    let fixture = Fixture::copy("failing");
    let before = fixture.snapshot();
    let spans = expected_spans(&fixture);

    let out = fixture.run(&tools).log_z3().output();

    // 2.1: the Verification_Failure Exit_Status.
    out.assert_exit(ExitStatus::VerificationFailure);
    let json = out.report_json();
    let report = out.report();
    assert_eq!(report.result_status, ResultStatus::VerificationFailed);

    // 2.3: each Failed_Obligation once, with its span and message.
    let failed = report
        .failed_obligations
        .as_ref()
        .expect("failed_obligations");
    assert_eq!(failed.len(), EXPECTED.len(), "{failed:#?}");
    for ((f, e), (line, start, end)) in failed.iter().zip(&EXPECTED).zip(&spans) {
        let s = f.span.as_ref().expect("a span for each failing goal");
        assert_eq!(
            (
                s.file(),
                s.start_line(),
                s.start_col(),
                s.end_line(),
                s.end_col()
            ),
            (SPAN_FILE, *line, *start, *line, *end),
            "the span of `{}`",
            e.expression
        );
        assert_eq!(f.span_mark, SpanMark::Direct);
        assert_eq!(f.message, e.message, "Verus's message, unchanged");
    }

    // 2.2 and 2.4: no Check ran, and no coverage section is reported.
    assert!(report.obligations.is_none());
    assert!(report.check_records.is_none());
    assert!(report.obligation_statuses.is_none());
    assert!(report.element_statuses.is_none());
    assert!(report.rollups.is_none());
    assert!(report.vacuity_warnings.is_none());
    assert!(report.precondition_satisfiability.is_none());
    assert!(report.instrumentation_divergences.is_none());
    for key in [
        "obligations",
        "check_records",
        "obligation_statuses",
        "element_statuses",
        "rollups",
        "vacuity_warnings",
        "precondition_satisfiability",
    ] {
        assert!(
            json.get(key).is_none(),
            "`{key}` in a verification_failed report"
        );
    }
    assert!(
        out.z3_sessions.is_empty(),
        "Verus_Cov started {} Z3 session(s) after a verification failure",
        out.z3_sessions.len()
    );

    // 2.5 and 2.7: the summary, line by line.
    let mut want = vec![
        "verus-cov: verification_failed".to_owned(),
        format!("Failed obligations: {}", EXPECTED.len()),
    ];
    want.extend(
        spans
            .iter()
            .map(|(line, start, end)| format!("  {SPAN_FILE}:{line}:{start}-{line}:{end}")),
    );
    want.push(format!("Report: {REPORT_OUTPUT_PATH}"));
    want.push("Coverage was not computed because the Target_Crate does not verify.".to_owned());
    assert_eq!(out.stdout.lines().collect::<Vec<_>>(), want);
    assert_eq!(
        out.stdout,
        terminal_summary(&report, Path::new(REPORT_OUTPUT_PATH))
    );
    for absent in ["coverage:", "necessary", "%"] {
        assert!(
            !out.stdout.contains(absent),
            "2.7: no Coverage_Ratio or status count in the summary, found `{absent}`"
        );
    }

    // Only the report was added (Requirement 1.8).
    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}
