// Feature: verus-cov, Property 43: Terminal_Summary values equal report values within tolerance and fit the line budget
//
// For all verified reports, every number, flag, and path in the
// Terminal_Summary equals the corresponding Coverage_Report value, each
// shown Coverage_Ratio is within 0.05 percentage points of the report's
// ratio (or shown undefined when the denominator is zero), and the summary
// is at most 20 lines.
// Validates: Requirements 18.1, 18.2, 18.4
//
// The oracle reads the summary text back into values and compares them with
// the report's fields, read directly: the Rollup's per-status fields, the
// functions list counted by Function_Class, the lengths of the Diagnostic
// and Vacuity_Warning lists. The line budget is also checked for
// verification_failed reports, whose spans are compared with the report's
// Failed_Obligations in the order of Requirement 2.6 (Requirement 2.5).

use proptest::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use verus_cov_model::obligation::{FailedObligation, ObligationCategory};
use verus_cov_model::report::{CoverageReport, StatusCounts};
use verus_cov_model::source::FunctionClass;
use verus_cov_model::span::{SourceSpan, SpanMark};
use verus_cov_report::summary::terminal_summary;
use verus_cov_testkit::gen_report::{REPORT_FILES, ReportParams, failed_report, verified_report};

/// The line of `summary` that starts with `prefix`, without the prefix.
fn line<'a>(summary: &'a str, prefix: &str) -> Result<&'a str, TestCaseError> {
    let found: Vec<&str> = summary
        .lines()
        .filter_map(|l| l.strip_prefix(prefix))
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        _ => Err(TestCaseError::fail(format!(
            "{} lines start with {prefix:?} in\n{summary}",
            found.len()
        ))),
    }
}

/// `name N, name N, ...` as a map.
fn pairs(s: &str) -> Result<BTreeMap<String, usize>, TestCaseError> {
    s.split(", ")
        .map(|p| {
            let (name, n) = p
                .rsplit_once(' ')
                .ok_or_else(|| TestCaseError::fail(format!("no count in {p:?}")))?;
            let n = n
                .parse()
                .map_err(|_| TestCaseError::fail(format!("bad count in {p:?}")))?;
            Ok((name.to_owned(), n))
        })
        .collect()
}

fn status_map(c: &StatusCounts) -> BTreeMap<String, usize> {
    [
        ("necessary", c.necessary),
        ("redundant", c.redundant),
        ("assumed_necessary", c.assumed_necessary),
        ("unused", c.unused),
        ("trusted", c.trusted),
        ("not_verified", c.not_verified),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect()
}

fn check_category(
    summary: &str,
    report: &CoverageReport,
    label: &str,
    category: ObligationCategory,
) -> Result<(), TestCaseError> {
    let counts = &report
        .rollups
        .as_ref()
        .expect("a verified report has Rollups")
        .target_crate
        .counts
        .per_category[&category];
    let rest = line(summary, &format!("{label} coverage: "))?;
    let (ratio, statuses) = rest
        .split_once(" (")
        .ok_or_else(|| TestCaseError::fail(format!("no counts in {rest:?}")))?;
    let statuses = statuses
        .strip_suffix(')')
        .ok_or_else(|| TestCaseError::fail(format!("unclosed counts in {rest:?}")))?;
    match counts.coverage_ratio {
        None => prop_assert_eq!(ratio, "undefined"),
        Some(r) => {
            let shown: f64 = ratio
                .strip_suffix('%')
                .and_then(|p| p.parse().ok())
                .ok_or_else(|| TestCaseError::fail(format!("bad ratio {ratio:?}")))?;
            prop_assert!(
                (shown - r * 100.0).abs() <= 0.05,
                "{label}: shown {shown}, report {r}"
            );
        }
    }
    prop_assert_eq!(pairs(statuses)?, status_map(&counts.statuses));
    Ok(())
}

/// Report paths without control characters, which the summary shows as
/// they are.
fn report_path() -> impl Strategy<Value = String> {
    "[a-z./ ]{0,8}\\PC{0,12}\\.json"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn verified_summary_equals_the_report(
        report in verified_report(ReportParams::default()),
        path in report_path(),
    ) {
        let summary = terminal_summary(&report, Path::new(&path));
        prop_assert!(summary.lines().count() <= 20, "{}", summary);
        prop_assert!(summary.lines().next().is_some_and(|l| l.contains("verified")));
        prop_assert!(!summary.contains("verification_failed"));

        check_category(&summary, &report, "Spec", ObligationCategory::Spec)?;
        check_category(&summary, &report, "Safety", ObligationCategory::Safety)?;

        let count = |c| report.functions.iter().filter(|f| f.class == c).count();
        let classes = pairs(line(&summary, "Trusted base functions: ")?)?;
        let want: BTreeMap<String, usize> = [
            ("external_body", count(FunctionClass::ExternalBody)),
            ("external", count(FunctionClass::External)),
            ("contains_assume", count(FunctionClass::ContainsAssume)),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        prop_assert_eq!(classes, want);

        let warnings = report.vacuity_warnings.as_ref().map_or(0, Vec::len);
        prop_assert_eq!(line(&summary, "Vacuity warnings: ")?, warnings.to_string());
        prop_assert_eq!(
            line(&summary, "Diagnostics: ")?,
            report.diagnostics.len().to_string()
        );
        let exhausted = if report.run_metadata.time_budget_exhausted { "yes" } else { "no" };
        prop_assert_eq!(line(&summary, "Time budget exhausted: ")?, exhausted);
        prop_assert_eq!(line(&summary, "Report: ")?, path.as_str());
        // The over-approximation statement (Requirement 18.3).
        prop_assert!(summary.contains(&report.over_approximation_notes.covered));
    }

    #[test]
    fn failed_summary_fits_the_budget_and_lists_the_first_ten(
        mut report in failed_report(ReportParams::default()),
        // More failures than the generator makes, so that lists past ten
        // are common.
        extra in prop::collection::vec(
            prop::option::weighted(0.7, (0..REPORT_FILES.len(), 1u32..5, 1u32..5)),
            0..25,
        ),
        path in report_path(),
    ) {
        let failed = report.failed_obligations.as_mut().expect("a failed report lists them");
        let first = failed.len() as u32;
        failed.extend(extra.iter().enumerate().map(|(k, s)| FailedObligation {
            span: s.map(|(f, l, c)| SourceSpan::new(REPORT_FILES[f], l, c, l, c + 1).unwrap()),
            span_mark: if s.is_some() { SpanMark::Direct } else { SpanMark::Unmapped },
            definition_span: None,
            message: format!("extra {k}"),
            verus_order: first + k as u32,
        }));
        let summary = terminal_summary(&report, Path::new(&path));
        prop_assert!(summary.lines().count() <= 20, "{}", summary);
        let failed = report.failed_obligations.as_ref().expect("a failed report lists them");
        prop_assert_eq!(
            line(&summary, "Failed obligations: ")?,
            failed.len().to_string()
        );
        // The order of Requirement 2.6, computed here: spans by path bytes
        // and numbers, null spans last in Verus order.
        let mut order: Vec<_> = failed.iter().collect();
        order.sort_by_key(|f| match &f.span {
            Some(s) => (
                false,
                s.file().as_bytes().to_vec(),
                [s.start_line(), s.start_col(), s.end_line(), s.end_col()],
                f.verus_order,
            ),
            None => (true, Vec::new(), [0; 4], f.verus_order),
        });
        let shown: Vec<&str> = summary
            .lines()
            .filter_map(|l| l.strip_prefix("  "))
            .filter(|l| !l.starts_with("..."))
            .collect();
        let want: Vec<String> = order
            .iter()
            .take(10)
            .map(|f| match &f.span {
                Some(s) => format!(
                    "{}:{}:{}-{}:{}",
                    s.file(),
                    s.start_line(),
                    s.start_col(),
                    s.end_line(),
                    s.end_col()
                ),
                None => "unmapped".to_owned(),
            })
            .collect();
        prop_assert_eq!(shown, want);
        let rest = failed.len().saturating_sub(10);
        prop_assert_eq!(
            summary.contains(&format!("... and {rest} more not listed")),
            rest > 0
        );
        prop_assert_eq!(line(&summary, "Report: ")?, path.as_str());
        // No Coverage_Ratio and no Element_Status count (Requirement 2.7).
        for l in summary.lines().filter(|l| !l.starts_with("Report: ")) {
            prop_assert!(!l.contains('%') && !l.contains("coverage:"), "{}", l);
            prop_assert!(!l.contains("necessary") && !l.contains("unused"), "{}", l);
        }
    }
}
