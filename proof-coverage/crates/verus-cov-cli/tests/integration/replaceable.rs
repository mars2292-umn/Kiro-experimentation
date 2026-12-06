//! Requirement 28 on `tests/fixtures/replaceable`: with
//! `--verus-cov-replaceable=enabled` a Replacement file is written beside
//! the report, a Necessary element another can replace is `replaceable`
//! there and one nothing can replace is `needed`; the Coverage_Report is
//! the one a run without the option writes; without the option no file is
//! written.

use crate::harness::{Fixture, require_tools};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::replace::{
    REPLACEMENT_VERSION, Replacement, ReplacementFile, replacement_path,
};
use verus_cov_model::status::ElementStatus;

/// The 1-based lines of the fixture's source that end with `marker`.
fn marker_lines(fixture: &Fixture, marker: &str) -> Vec<u32> {
    let text = std::fs::read_to_string(fixture.join("src/lib.rs")).expect("the fixture source");
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.trim_end().ends_with(marker))
        .map(|(i, _)| u32::try_from(i + 1).expect("a short file"))
        .collect()
}

#[test]
fn a_necessary_element_another_can_replace_is_told_apart() {
    let tools = require_tools!();
    let fixture = Fixture::copy("replaceable");
    let file_path = replacement_path(Path::new(REPORT_OUTPUT_PATH));

    let before = fixture.snapshot();

    // Without the option: no file.
    let plain = fixture.run(&tools).output();
    plain.assert_exit(ExitStatus::Success);
    assert!(!fixture.join(&file_path).exists());
    let plain_report = plain.report();

    let out = fixture
        .run(&tools)
        .options(["--verus-cov-replaceable=enabled"])
        .output();
    out.assert_exit(ExitStatus::Success);
    before.assert_unchanged(
        &fixture.snapshot(),
        &[Path::new(REPORT_OUTPUT_PATH), &file_path],
    );
    let report = out.report();
    // The statuses and the Checks of the report are those of the plain run.
    assert_eq!(report.element_statuses, plain_report.element_statuses);
    assert_eq!(report.obligation_statuses, plain_report.obligation_statuses);
    assert_eq!(
        report.check_records.as_ref().map(Vec::len),
        plain_report.check_records.as_ref().map(Vec::len)
    );

    let file: ReplacementFile =
        serde_json::from_slice(&std::fs::read(fixture.join(&file_path)).expect("the file"))
            .expect("the Replacement file parses");
    assert_eq!(file.schema_version, REPLACEMENT_VERSION);
    assert_eq!(
        file.report_sha256,
        verus_cov_verus::preflight::sha256_file(&out.report_path).expect("the report's hash")
    );

    // The Necessary elements of the report on a marked line, with their
    // result in the file.
    let result_on = |line: u32| -> Vec<Replacement> {
        report
            .source_elements
            .iter()
            .filter(|e| e.span.as_ref().is_some_and(|s| s.start_line() == line))
            .filter(|e| {
                report.element_statuses.iter().flatten().any(|s| {
                    s.element == e.id
                        && s.category == ObligationCategory::Spec
                        && s.status == ElementStatus::Necessary
                })
            })
            .map(|e| {
                file.element_results
                    .iter()
                    .find(|r| r.element == e.id && r.category == ObligationCategory::Spec)
                    .unwrap_or_else(|| panic!("no result for {}", e.id))
                    .result
            })
            .collect()
    };
    // One of the two clauses is kept, and it is replaceable.
    let either: Vec<Replacement> = marker_lines(&fixture, "// EITHER")
        .into_iter()
        .flat_map(&result_on)
        .collect();
    assert_eq!(either, [Replacement::Replaceable]);
    let only: Vec<Replacement> = marker_lines(&fixture, "// ONLY")
        .into_iter()
        .flat_map(&result_on)
        .collect();
    assert_eq!(only, [Replacement::Needed]);

    // Each result is backed by a Check of the file with the answer that
    // gives it.
    for r in &file.obligation_results {
        let id = r.check.as_ref().expect("a Check");
        let record = file
            .check_records
            .iter()
            .find(|c| &c.id == id)
            .expect("the Check is in the file");
        assert_eq!(record.disabled, r.element);
        assert_eq!(
            record.result == CheckResult::Unsat,
            r.result == Replacement::Replaceable
        );
    }
    let counts = file.per_category[&ObligationCategory::Spec];
    assert_eq!(
        (counts.needed, counts.replaceable, counts.undecided),
        (1, 1, 0)
    );
    assert!(out.stdout.contains("spec: 1 / 1 / 0"), "{}", out.stdout);
}
