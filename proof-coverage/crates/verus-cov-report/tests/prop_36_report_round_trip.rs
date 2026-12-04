// Feature: verus-cov, Property 36: Report round-trip
//
// For all valid coverage data models of either Result_Status, parsing the
// Report_Writer's output produces a value equal to the original.
// Validates: Requirements 16.11, 16.12
//
// Two sources of reports: the generator of whole reports (`gen_report`) and
// the real Report_Writer over generated inputs (`gen_writer`, built in
// `common`). For each report the test checks, on the bytes the writer writes
// (`report_bytes`, pretty-printed) and on compact JSON:
// - `parse_report` returns a value equal to the original;
// - serializing the parsed value gives the same bytes again, so every field,
//   floating-point values included, survives the trip exactly.

mod common;

use proptest::prelude::*;
use verus_cov_model::report::{CoverageReport, ResultStatus};
use verus_cov_report::atomic::report_bytes;
use verus_cov_report::parser::parse_report;
use verus_cov_testkit::gen_report::any_coverage_report;
use verus_cov_testkit::gen_writer::writer_case;

fn round_trips(r: &CoverageReport) -> Result<(), TestCaseError> {
    let pretty = report_bytes(r).expect("a report serializes");
    let compact = serde_json::to_vec(r).expect("a report serializes");
    for (form, bytes) in [("pretty", &pretty), ("compact", &compact)] {
        let parsed = match parse_report(bytes) {
            Ok(p) => p,
            Err(e) => return Err(TestCaseError::fail(format!("{form}: refused: {e}"))),
        };
        prop_assert_eq!(&parsed, r, "{}: the parsed value differs", form);
        let again = if form == "pretty" {
            report_bytes(&parsed).expect("a report serializes")
        } else {
            serde_json::to_vec(&parsed).expect("a report serializes")
        };
        prop_assert!(
            &again == bytes,
            "{}: serializing the parsed value changed the bytes",
            form
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn generated_reports_round_trip(r in any_coverage_report()) {
        round_trips(&r)?;
    }

    #[test]
    fn written_reports_round_trip(case in writer_case()) {
        let r = common::build(&case);
        prop_assert_eq!(r.result_status, case.result_status);
        round_trips(&r)?;
    }
}

/// Both Result_Status values reach the round trip from both sources.
#[test]
fn both_statuses_are_generated() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let (mut generated, mut written) = (Vec::new(), Vec::new());
    for _ in 0..200 {
        generated.push(
            any_coverage_report()
                .new_tree(&mut runner)
                .unwrap()
                .current()
                .result_status,
        );
        written.push(
            writer_case()
                .new_tree(&mut runner)
                .unwrap()
                .current()
                .result_status,
        );
    }
    for statuses in [generated, written] {
        assert!(statuses.contains(&ResultStatus::Verified));
        assert!(statuses.contains(&ResultStatus::VerificationFailed));
    }
}
