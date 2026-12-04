//! Terminal_Summary unit tests (task 19.3; Requirements 2.5, 2.7, 18.3,
//! 18.5): more than ten Failed_Obligations, null spans, the not-computed
//! statement, and the over-approximation statement. Reports come from the
//! test kit's generator with the fields under test set by hand.

use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;
use std::path::Path;
use verus_cov_model::obligation::{FailedObligation, ObligationCategory};
use verus_cov_model::report::{COVERED_STATEMENT, CoverageReport};
use verus_cov_model::span::{SourceSpan, SpanMark};
use verus_cov_report::summary::{MAX_SUMMARY_LINES, NOT_COMPUTED_STATEMENT, terminal_summary};
use verus_cov_testkit::gen_report::{ReportParams, failed_report, verified_report};

fn sample(s: impl Strategy<Value = CoverageReport>) -> CoverageReport {
    s.new_tree(&mut TestRunner::deterministic())
        .unwrap()
        .current()
}

fn path() -> &'static Path {
    Path::new("target/verus-cov.json")
}

/// A failed report whose Failed_Obligations are `spans` in this Verus order
/// (`None`: a null span).
fn failed_with(spans: &[Option<u32>]) -> CoverageReport {
    let mut r = sample(failed_report(ReportParams::default()));
    r.failed_obligations = Some(
        spans
            .iter()
            .enumerate()
            .map(|(k, line)| FailedObligation {
                span: line.map(|l| SourceSpan::new("src/lib.rs", l, 1, l, 4).unwrap()),
                span_mark: if line.is_some() {
                    SpanMark::Direct
                } else {
                    SpanMark::Unmapped
                },
                definition_span: None,
                message: format!("failure {k}"),
                verus_order: k as u32,
            })
            .collect(),
    );
    r
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().collect()
}

#[test]
fn more_than_ten_failures_list_ten_and_count_the_rest() {
    // 14 failures, 3 of them with null spans; Verus order not span order.
    let spans: Vec<Option<u32>> = (0..14).map(|k| (k % 5 != 2).then_some(20 - k)).collect();
    let r = failed_with(&spans);
    let s = terminal_summary(&r, path());
    let l = lines(&s);
    assert!(l.len() <= MAX_SUMMARY_LINES, "{s}");
    assert_eq!(l[0], "verus-cov: verification_failed");
    assert_eq!(l[1], "Failed obligations: 14");
    // The 11 mapped spans by line: 7..=20 without 18, 13, 8; the first ten
    // are listed, the eleventh and the three null spans are counted.
    let listed: Vec<&str> = l[2..12].iter().map(|x| x.trim()).collect();
    assert_eq!(
        listed,
        [
            "src/lib.rs:7:1-7:4",
            "src/lib.rs:9:1-9:4",
            "src/lib.rs:10:1-10:4",
            "src/lib.rs:11:1-11:4",
            "src/lib.rs:12:1-12:4",
            "src/lib.rs:14:1-14:4",
            "src/lib.rs:15:1-15:4",
            "src/lib.rs:16:1-16:4",
            "src/lib.rs:17:1-17:4",
            "src/lib.rs:19:1-19:4",
        ]
    );
    assert!(l[12].contains("4 more"), "{}", l[12]);
    assert_eq!(l[13], "Report: target/verus-cov.json");
    assert_eq!(l[14], NOT_COMPUTED_STATEMENT);
    assert_eq!(l.len(), 15);
}

#[test]
fn eleven_failures_show_a_count_of_one() {
    let r = failed_with(&(1..=11).map(Some).collect::<Vec<_>>());
    let s = terminal_summary(&r, path());
    assert!(s.contains("... and 1 more not listed"), "{s}");
    assert!(!s.contains("src/lib.rs:11:"), "the eleventh is not listed");
}

#[test]
fn ten_failures_need_no_count() {
    let r = failed_with(&(1..=10).map(Some).collect::<Vec<_>>());
    let s = terminal_summary(&r, path());
    assert!(!s.contains("more not listed"));
    assert!(s.contains("src/lib.rs:10:1-10:4"));
}

#[test]
fn null_spans_are_shown_as_unmapped_last_in_verus_order() {
    let r = failed_with(&[None, Some(3), None, Some(1)]);
    let s = terminal_summary(&r, path());
    let shown: Vec<&str> = s.lines().filter_map(|l| l.strip_prefix("  ")).collect();
    assert_eq!(
        shown,
        [
            "src/lib.rs:1:1-1:4",
            "src/lib.rs:3:1-3:4",
            "unmapped",
            "unmapped"
        ]
    );
}

#[test]
fn only_null_spans() {
    let r = failed_with(&[None; 12]);
    let s = terminal_summary(&r, path());
    let unmapped = s.lines().filter(|l| l.trim() == "unmapped").count();
    assert_eq!(unmapped, 10);
    assert!(s.contains("... and 2 more not listed"));
}

#[test]
fn failed_summary_has_the_not_computed_statement_and_no_coverage() {
    let r = failed_with(&[Some(1)]);
    let s = terminal_summary(&r, path());
    assert!(s.lines().any(|l| l == NOT_COMPUTED_STATEMENT));
    let lower = NOT_COMPUTED_STATEMENT.to_lowercase();
    assert!(lower.contains("not computed") && lower.contains("does not verify"));
    // Requirement 2.7: no Coverage_Ratio and no Element_Status count.
    assert!(!s.contains('%'));
    for status in [
        "necessary",
        "redundant",
        "unused",
        "trusted",
        "not_verified",
    ] {
        assert!(!s.contains(status), "{status} in\n{s}");
    }
    assert!(!s.contains(COVERED_STATEMENT));
}

#[test]
fn verified_summary_has_the_over_approximation_statement() {
    let r = sample(verified_report(ReportParams::default()));
    assert_eq!(r.over_approximation_notes.covered, COVERED_STATEMENT);
    let s = terminal_summary(&r, path());
    assert!(s.contains(COVERED_STATEMENT), "{s}");
    assert!(!s.contains(NOT_COMPUTED_STATEMENT));
    assert!(s.lines().count() <= MAX_SUMMARY_LINES);
}

#[test]
fn a_zero_denominator_shows_undefined() {
    let mut r = sample(verified_report(ReportParams::default()));
    let counts = &mut r.rollups.as_mut().unwrap().target_crate.counts;
    for c in [ObligationCategory::Spec, ObligationCategory::Safety] {
        counts.per_category.get_mut(&c).unwrap().coverage_ratio = None;
    }
    let s = terminal_summary(&r, path());
    assert!(s.contains("Spec coverage: undefined"), "{s}");
    assert!(s.contains("Safety coverage: undefined"), "{s}");
    assert!(!s.contains('%'));
}

#[test]
fn a_report_path_cannot_add_lines() {
    let r = failed_with(&[Some(1)]);
    let one = terminal_summary(&r, path()).lines().count();
    let s = terminal_summary(&r, Path::new("out\ndir/r\r.json"));
    assert_eq!(s.lines().count(), one);
    let v = sample(verified_report(ReportParams::default()));
    let one = terminal_summary(&v, path()).lines().count();
    assert_eq!(
        terminal_summary(&v, Path::new("a\n\nb.json"))
            .lines()
            .count(),
        one
    );
}
