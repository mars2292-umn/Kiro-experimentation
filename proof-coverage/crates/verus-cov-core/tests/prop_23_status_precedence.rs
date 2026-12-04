// Feature: verus-cov, Property 23: Obligation_Status precedence selects the first matching condition
//
// For all (obligation, element) pairs, when several of the conditions
// (a)–(h) hold, the assigned Obligation_Status is the one for the earliest
// condition in the documented order, after which an Unattributed_Hypothesis
// in the obligation replaces a Redundant or Unused status with
// Assumed_Necessary(unattributed_hypothesis) and leaves Necessary and
// Assumed_Necessary unchanged.
// Validates: Requirements 10.2, 10.5, 10.10
//
// Inputs come from G-status: obligations run on the mock solver through the
// Initial_Check, the Confirmation_Check and the Shrinking_Pass (disabled,
// or under a Time_Budget that stops or prevents Shrink_Checks), with
// unsupported owners, unlabelable elements (some also labeled),
// Unattributed_Hypotheses, and every Check result. The reference reading
// (`gen_status::reference_statuses`) decides each status from the
// Check_Records, the attribution and the shrinking mode alone; it shares no
// code with `obligation_status.rs`. The supporting Check_Record is compared
// too (Requirements 10.7 to 10.9, by which criterion 5 keeps the record).
//
// Requirement 10.10 needs no case of its own: the assignment takes no
// Trust_Class, so Trusted, Not_Verified and Checked elements cannot be told
// apart by it.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use verus_cov_core::obligation_status::assign_obligation_statuses;
use verus_cov_model::check::CheckResult;
use verus_cov_model::status::ObligationStatus;
use verus_cov_testkit::gen_status::{
    Branch, StatusCase, StatusParams, reference_statuses, run_status_case, status_case,
};

#[derive(Default, Debug)]
struct Hits {
    branches: BTreeMap<Branch, usize>,
    replaced_redundant: usize,
    replaced_unused: usize,
    /// Necessary or Assumed_Necessary kept although the query has an
    /// Unattributed_Hypothesis.
    kept_under_unattributed: usize,
}

fn check(c: &StatusCase, hits: &mut Hits) -> Result<(), TestCaseError> {
    for run in run_status_case(c) {
        let got = assign_obligation_statuses(&run.input())
            .map_err(|e| TestCaseError::fail(format!("{}: {e}", run.id.as_str())))?;
        let want = reference_statuses(c.mode, &run);
        prop_assert_eq!(got.len(), want.len(), "{}", run.id.as_str());
        for entry in &got {
            let w = want
                .get(&entry.element)
                .ok_or_else(|| TestCaseError::fail(format!("extra {:?}", entry.element)))?;
            prop_assert_eq!(
                (entry.status, &entry.supporting_check),
                (w.status, &w.supporting_check),
                "{} {} by {:?}{}",
                run.id.as_str(),
                entry.element.as_str(),
                w.branch,
                if w.replaced { ", replaced" } else { "" }
            );
            *hits.branches.entry(w.branch).or_insert(0) += 1;
            if w.replaced {
                match w.branch {
                    Branch::E => hits.replaced_unused += 1,
                    _ => hits.replaced_redundant += 1,
                }
            } else if run.hypotheses.unattributed_hypotheses > 0 {
                prop_assert!(!entry.status.is_not_covered());
                hits.kept_under_unattributed += 1;
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_earliest_condition_decides_then_unattributed_replaces(
        c in status_case(StatusParams::default())
    ) {
        check(&c, &mut Hits::default())?;
    }
}

/// Every condition, every Shrink_Check result and both replacements are
/// reached often enough for the property to mean something.
#[test]
fn every_branch_is_reached() {
    let mut runner = TestRunner::deterministic();
    let strategy = status_case(StatusParams::default());
    let mut hits = Hits::default();
    for _ in 0..256 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        check(&c, &mut hits).unwrap();
    }
    let mut want = vec![
        Branch::A,
        Branch::B,
        Branch::BOverlap,
        Branch::C,
        Branch::D,
        Branch::E,
        Branch::F,
        Branch::HNotStarted,
        Branch::HStopped,
    ];
    want.extend(
        [
            CheckResult::Unsat,
            CheckResult::Sat,
            CheckResult::Incomplete,
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
        ]
        .map(Branch::G),
    );
    for b in want {
        let n = hits.branches.get(&b).copied().unwrap_or(0);
        assert!(n >= 10, "{b:?} reached {n} times: {hits:?}");
    }
    assert!(hits.replaced_redundant >= 10, "{hits:?}");
    assert!(hits.replaced_unused >= 10, "{hits:?}");
    assert!(hits.kept_under_unattributed >= 10, "{hits:?}");
    // A stopped Shrink_Check never shows up as (g).
    assert!(!hits.branches.contains_key(&Branch::G(CheckResult::Stopped)));
    eprintln!("{hits:?}");
}

/// Necessary is reached only through (g) with sat or incomplete; a status the reference
/// gives as Necessary is never replaced.
#[test]
fn necessary_comes_only_from_a_sat_shrink_check() {
    let mut runner = TestRunner::deterministic();
    let strategy = status_case(StatusParams::default());
    for _ in 0..64 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        for run in run_status_case(&c) {
            for (e, w) in reference_statuses(c.mode, &run) {
                if w.status == ObligationStatus::Necessary {
                    assert!(
                        matches!(
                            w.branch,
                            Branch::G(CheckResult::Sat | CheckResult::Incomplete)
                        ),
                        "{e:?}"
                    );
                    assert!(!w.replaced);
                }
            }
        }
    }
}
