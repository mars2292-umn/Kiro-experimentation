// Feature: verus-cov, Property 3: Exit_Status to exit-code mapping is injective and in range
//
// For all Exit_Status values, Success maps to code 0 and every other status
// maps to a distinct code in 1..=125; the mapping is injective.
// Validates: Requirements 1.7

use proptest::prelude::*;
use verus_cov_cli::exit::ExitStatus;

fn any_status() -> impl Strategy<Value = ExitStatus> {
    proptest::sample::select(ExitStatus::ALL.to_vec())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn success_is_zero_and_others_are_in_range(s in any_status()) {
        if s == ExitStatus::Success {
            prop_assert_eq!(s.code(), 0);
        } else {
            prop_assert!((1..=125).contains(&s.code()), "{:?} -> {}", s, s.code());
        }
    }

    #[test]
    fn distinct_statuses_have_distinct_codes(a in any_status(), b in any_status()) {
        prop_assert_eq!(a == b, a.code() == b.code());
    }

    #[test]
    fn code_round_trips(s in any_status()) {
        prop_assert_eq!(ExitStatus::from_code(s.code()), Some(s));
    }

    #[test]
    fn codes_outside_the_table_map_to_no_status(code in any::<i32>()) {
        let known = ExitStatus::ALL.iter().any(|s| s.code() == code);
        prop_assert_eq!(ExitStatus::from_code(code).is_some(), known);
    }
}

/// The strategy above draws from `ExitStatus::ALL`; this makes sure that list
/// names every variant, so the properties cover them all.
#[test]
fn all_lists_every_status_once() {
    let mut seen = std::collections::HashSet::new();
    for s in ExitStatus::ALL {
        // A match without a wildcard: adding a variant without listing it in
        // ALL fails to compile here or fails the length check below.
        match s {
            ExitStatus::Success
            | ExitStatus::VerificationFailure
            | ExitStatus::UsageError
            | ExitStatus::VerusError
            | ExitStatus::UnsupportedConfiguration
            | ExitStatus::ReportWriteFailure
            | ExitStatus::InternalError => {}
        }
        assert!(seen.insert(s), "{s:?} listed twice");
    }
    assert_eq!(seen.len(), 7);
}
