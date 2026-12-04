//! The Terminal_Summary (task 19.1; Requirements 2.5, 2.7, 18.1 to 18.5).
//!
//! A pure function of the Coverage_Report written in the same run and the
//! report output path, so every value it prints is the report's own
//! (Requirement 18.2). Printing it, and printing nothing for the error
//! Exit_Statuses (Requirement 18.6), is the pipeline's job.

use std::fmt::Write as _;
use std::path::Path;
use verus_cov_model::obligation::{FailedObligation, ObligationCategory};
use verus_cov_model::report::{CoverageReport, ResultStatus};
use verus_cov_model::span::{SourceSpan, cmp_spans_nulls_last};
use verus_cov_model::status::StatusKind;

/// The most lines a Terminal_Summary has (Requirement 18.1).
pub const MAX_SUMMARY_LINES: usize = 20;

/// How many Failed_Obligation spans a verification_failed summary lists
/// (Requirement 2.5).
pub const FAILED_SPANS_SHOWN: usize = 10;

/// The order of Requirement 18.2.
const SUMMARY_STATUS_ORDER: [StatusKind; 6] = [
    StatusKind::Necessary,
    StatusKind::Redundant,
    StatusKind::AssumedNecessary,
    StatusKind::Unused,
    StatusKind::Trusted,
    StatusKind::NotVerified,
];

/// The statement of Requirement 2.7.
pub const NOT_COMPUTED_STATEMENT: &str =
    "Coverage was not computed because the Target_Crate does not verify.";

/// The Terminal_Summary of `report`, written to `report_path`, as lines that
/// each end with a newline; at most [`MAX_SUMMARY_LINES`] lines.
///
/// For Result_Status verified, `report` should hold its Rollups
/// ([`CoverageReport::sections_match_result_status`]); without them the
/// coverage lines say so instead of showing numbers.
pub fn terminal_summary(report: &CoverageReport, report_path: &Path) -> String {
    let lines = match report.result_status {
        ResultStatus::Verified => verified_lines(report, report_path),
        ResultStatus::VerificationFailed => failed_lines(report, report_path),
    };
    debug_assert!(lines.len() <= MAX_SUMMARY_LINES);
    let mut out = String::new();
    for line in lines {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Requirements 18.2 to 18.4.
fn verified_lines(report: &CoverageReport, report_path: &Path) -> Vec<String> {
    let mut lines = vec!["verus-cov: verified".to_owned()];
    let crate_counts = report.rollups.as_ref().map(|r| &r.target_crate.counts);
    for (label, category) in [
        ("Spec", ObligationCategory::Spec),
        ("Safety", ObligationCategory::Safety),
    ] {
        let line = match crate_counts.and_then(|c| c.per_category.get(&category)) {
            Some(counts) => {
                let ratio = match counts.coverage_ratio {
                    // Two decimals keep the shown value within 0.005
                    // percentage points of the report's (18.2 asks 0.05).
                    Some(r) => format!("{:.2}%", r * 100.0),
                    None => "undefined".to_owned(),
                };
                let mut line = format!("{label} coverage: {ratio} (");
                for (i, kind) in SUMMARY_STATUS_ORDER.into_iter().enumerate() {
                    let sep = if i == 0 { "" } else { ", " };
                    let _ = write!(
                        line,
                        "{sep}{} {}",
                        status_name(kind),
                        counts.statuses.get(kind)
                    );
                }
                line.push(')');
                line
            }
            None => format!("{label} coverage: not available (the report has no Rollups)"),
        };
        lines.push(line);
    }
    let tb = &report.trusted_base.crate_counts;
    lines.push(format!(
        "Trusted base functions: external_body {}, external {}, contains_assume {}",
        tb.external_body_functions, tb.external_functions, tb.contains_assume_functions
    ));
    let warnings = report.vacuity_warnings.as_ref().map_or(0, Vec::len);
    lines.push(format!("Vacuity warnings: {warnings}"));
    lines.push(format!("Diagnostics: {}", report.diagnostics.len()));
    lines.push(format!(
        "Time budget exhausted: {}",
        if report.run_metadata.time_budget_exhausted {
            "yes"
        } else {
            "no"
        }
    ));
    lines.push(format!(
        "Report: {}",
        one_line(&report_path.display().to_string())
    ));
    lines.push(format!(
        "Note: {}",
        one_line(&report.over_approximation_notes.covered)
    ));
    lines
}

/// Requirements 2.5 and 2.7: no Coverage_Ratio and no Element_Status count.
fn failed_lines(report: &CoverageReport, report_path: &Path) -> Vec<String> {
    let mut failed: Vec<&FailedObligation> = report.failed_obligations.iter().flatten().collect();
    // The report's own order (Requirement 2.6); sorting again is a no-op on
    // a well-formed report.
    failed.sort_by(|a, b| {
        cmp_spans_nulls_last(a.span.as_ref(), b.span.as_ref())
            .then(a.verus_order.cmp(&b.verus_order))
    });
    let mut lines = vec![
        "verus-cov: verification_failed".to_owned(),
        format!("Failed obligations: {}", failed.len()),
    ];
    for f in failed.iter().take(FAILED_SPANS_SHOWN) {
        lines.push(format!(
            "  {}",
            f.span.as_ref().map_or("unmapped".to_owned(), show_span)
        ));
    }
    if failed.len() > FAILED_SPANS_SHOWN {
        lines.push(format!(
            "  ... and {} more not listed",
            failed.len() - FAILED_SPANS_SHOWN
        ));
    }
    lines.push(format!(
        "Report: {}",
        one_line(&report_path.display().to_string())
    ));
    lines.push(NOT_COMPUTED_STATEMENT.to_owned());
    lines
}

fn status_name(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Necessary => "necessary",
        StatusKind::Redundant => "redundant",
        StatusKind::AssumedNecessary => "assumed_necessary",
        StatusKind::Unused => "unused",
        StatusKind::Trusted => "trusted",
        StatusKind::NotVerified => "not_verified",
    }
}

/// `file:line:col-line:col`.
fn show_span(s: &SourceSpan) -> String {
    format!(
        "{}:{}:{}-{}:{}",
        one_line(s.file()),
        s.start_line(),
        s.start_col(),
        s.end_line(),
        s.end_col()
    )
}

/// `s` with control characters escaped, so that a path cannot add lines.
fn one_line(s: &str) -> String {
    if !s.chars().any(char::is_control) {
        return s.to_owned();
    }
    s.chars()
        .map(|c| {
            if c.is_control() {
                c.escape_default().to_string()
            } else {
                c.to_string()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::fixtures;
    use verus_cov_model::report::COVERED_STATEMENT;

    fn path() -> &'static Path {
        Path::new("out/verus-cov-report.json")
    }

    #[test]
    fn verified_summary_shows_the_report_values() {
        let r = fixtures::verified();
        let s = terminal_summary(&r, path());
        let lines: Vec<&str> = s.lines().collect();
        assert!(lines.len() <= MAX_SUMMARY_LINES);
        assert_eq!(lines[0], "verus-cov: verified");
        // Spec: 1 necessary, 1 redundant, 1 unused, so 1/3.
        assert_eq!(
            lines[1],
            "Spec coverage: 33.33% (necessary 1, redundant 1, assumed_necessary 0, unused 1, \
             trusted 1, not_verified 0)"
        );
        // Safety: 3 unused, so 0/3.
        assert_eq!(
            lines[2],
            "Safety coverage: 0.00% (necessary 0, redundant 0, assumed_necessary 0, unused 3, \
             trusted 0, not_verified 1)"
        );
        assert!(
            s.contains("Trusted base functions: external_body 1, external 0, contains_assume 0")
        );
        assert!(s.contains("Vacuity warnings: 2\n"));
        assert!(s.contains("Diagnostics: 2\n"));
        assert!(s.contains("Time budget exhausted: no\n"));
        assert!(s.contains("Report: out/verus-cov-report.json\n"));
        assert!(s.contains(COVERED_STATEMENT));
        assert!(s.ends_with('\n'));
    }

    #[test]
    fn ratio_is_within_tolerance_and_undefined_when_the_denominator_is_zero() {
        let mut r = fixtures::verified();
        let counts = &mut r.rollups.as_mut().unwrap().target_crate.counts;
        counts
            .per_category
            .get_mut(&ObligationCategory::Spec)
            .unwrap()
            .coverage_ratio = Some(2.0 / 3.0);
        counts
            .per_category
            .get_mut(&ObligationCategory::Safety)
            .unwrap()
            .coverage_ratio = None;
        r.run_metadata.time_budget_exhausted = true;
        let s = terminal_summary(&r, path());
        let spec = s.lines().nth(1).unwrap();
        let shown: f64 = spec["Spec coverage: ".len()..spec.find('%').unwrap()]
            .parse()
            .unwrap();
        assert!((shown - 200.0 / 3.0).abs() <= 0.05, "{shown}");
        assert!(
            s.lines()
                .nth(2)
                .unwrap()
                .starts_with("Safety coverage: undefined (")
        );
        assert!(s.contains("Time budget exhausted: yes\n"));
    }

    #[test]
    fn failed_summary_lists_ten_spans_and_the_rest_as_a_count() {
        let r = fixtures::failed(25);
        let s = terminal_summary(&r, path());
        let lines: Vec<&str> = s.lines().collect();
        assert!(lines.len() <= MAX_SUMMARY_LINES, "{}", lines.len());
        assert_eq!(lines[0], "verus-cov: verification_failed");
        assert_eq!(lines[1], "Failed obligations: 25");
        // Mapped spans first, in span order; the fixture has 17 mapped.
        assert_eq!(lines[2], "  src/lib.rs:1:1-1:10");
        assert_eq!(lines[11], "  src/lib.rs:14:1-14:10");
        assert_eq!(lines[12], "  ... and 15 more not listed");
        assert_eq!(lines[13], "Report: out/verus-cov-report.json");
        assert_eq!(lines[14], NOT_COMPUTED_STATEMENT);
        assert_eq!(lines.len(), 15);
        assert!(!s.contains('%') && !s.contains("necessary"));
    }

    #[test]
    fn failed_summary_shows_null_spans_as_unmapped_last() {
        let r = fixtures::failed(3); // the third has a null span
        let s = terminal_summary(&r, path());
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines[1], "Failed obligations: 3");
        assert_eq!(lines[2], "  src/lib.rs:1:1-1:10");
        assert_eq!(lines[3], "  src/lib.rs:2:1-2:10");
        assert_eq!(lines[4], "  unmapped");
        assert_eq!(lines[5], "Report: out/verus-cov-report.json");
        assert!(!s.contains("more not listed"));
    }

    #[test]
    fn exactly_ten_failures_need_no_count_line() {
        let s = terminal_summary(&fixtures::failed(10), path());
        assert!(!s.contains("more not listed"));
        assert_eq!(s.lines().count(), 2 + 10 + 2);
    }

    #[test]
    fn control_characters_cannot_add_lines() {
        let r = fixtures::failed(1);
        let s = terminal_summary(&r, Path::new("a\nb.json"));
        assert!(s.contains("Report: a\\nb.json\n"));
        assert_eq!(s.lines().count(), 5);
    }
}
