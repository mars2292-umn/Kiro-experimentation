// Feature: verus-cov, Property 25: Complete-disabling invariant
//
// For all Redundant and Unused Obligation_Statuses, the Proof_Obligation has
// zero Unattributed_Hypotheses and the Source_Element is not unlabelable in
// that obligation's query; and the result Stopped is never the basis for a
// Redundant or Unused status.
// Validates: Requirements 21.3, 21.6
//
// Inputs come from G-status (see Property 23): Unattributed_Hypotheses in
// about 30% of queries, unlabelable elements (some also labeled, the case
// Requirement 10.4 covers), and Shrink_Checks stopped by the Time_Budget or
// by the solver. Besides the statement itself, every element whose own
// Shrink_Check (the first Shrink_Check record that disabled it) was stopped
// must have a covered status.
//
// The guard `check_status_invariants` is then given broken inputs: a
// Not_Covered status in a query given an Unattributed_Hypothesis, or for an
// element made unlabelable, must be refused as a complete-disabling
// violation; an element whose Shrink_Check was stopped, given Redundant with
// that stopped record, and a Not_Covered status whose record is turned
// stopped, must be refused as stopped evidence.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use verus_cov_core::obligation_status::{
    StatusError, assign_obligation_statuses, check_status_invariants,
};
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::status::{ObligationStatus, ObligationStatusEntry, StatusReason};
use verus_cov_testkit::gen_status::{StatusCase, StatusParams, run_status_case, status_case};

#[derive(Default, Debug)]
struct Seen {
    not_covered: usize,
    /// Not_Covered statuses that a query with Unattributed_Hypotheses would
    /// have had, replaced.
    blocked_by_unattributed: usize,
    stopped_labels: usize,
    broken_unattributed: usize,
    broken_unlabelable: usize,
    broken_stopped: usize,
}

fn complete_disabling(r: Result<(), StatusError>) -> bool {
    matches!(r, Err(StatusError::CompleteDisabling { .. }))
}

fn stopped_evidence(r: Result<(), StatusError>) -> bool {
    matches!(r, Err(StatusError::StoppedEvidence { .. }))
}

fn check(c: &StatusCase, seen: &mut Seen) -> Result<(), TestCaseError> {
    for run in run_status_case(c) {
        let entries = assign_obligation_statuses(&run.input())
            .map_err(|e| TestCaseError::fail(format!("{}: {e}", run.id.as_str())))?;
        let records: Vec<CheckRecord> = run.records().into_iter().cloned().collect();
        let shrinks: Vec<&CheckRecord> = records
            .iter()
            .filter(|r| r.kind == CheckKind::Shrink)
            .collect();
        let id = &run.id;
        let h = &run.hypotheses;

        for (i, entry) in entries.iter().enumerate() {
            let e = &entry.element;
            // The element's own Shrink_Check, if it ran: only an
            // Initial_Core element (enabled in the Confirmation_Check) has
            // one; any other element is disabled in every Shrink_Check.
            let in_initial_core = records
                .iter()
                .any(|r| r.kind == CheckKind::Confirmation && r.enabled_labels.contains(e));
            let own = shrinks
                .iter()
                .find(|r| !r.enabled_labels.contains(e))
                .filter(|_| in_initial_core);
            if entry.status.is_not_covered() {
                seen.not_covered += 1;
                prop_assert_eq!(h.unattributed_hypotheses, 0, "{:?}", entry);
                prop_assert!(!h.unlabelable.contains_key(e), "{:?}", entry);
                let check = entry
                    .supporting_check
                    .as_ref()
                    .expect("Not_Covered has a record");
                let record = records.iter().find(|r| &r.id == check).expect("recorded");
                prop_assert_ne!(record.result, CheckResult::Stopped);

                // Broken: the query gains an Unattributed_Hypothesis.
                let mut more = h.clone();
                more.unattributed_hypotheses = 1;
                prop_assert!(complete_disabling(check_status_invariants(
                    id, &more, &records, &entries
                )));
                seen.broken_unattributed += 1;
                // Broken: the element is unlabelable too.
                let mut unl = h.clone();
                unl.unlabelable.insert(e.clone(), "broken".into());
                prop_assert!(complete_disabling(check_status_invariants(
                    id, &unl, &records, &entries
                )));
                seen.broken_unlabelable += 1;
                // Broken: the supporting record was stopped.
                let mut stopped = records.clone();
                for r in stopped.iter_mut().filter(|r| &r.id == check) {
                    r.result = CheckResult::Stopped;
                }
                prop_assert!(stopped_evidence(check_status_invariants(
                    id, h, &stopped, &entries
                )));
                seen.broken_stopped += 1;
            } else if h.unattributed_hypotheses > 0
                && entry.status.reason() == Some(StatusReason::UnattributedHypothesis)
            {
                seen.blocked_by_unattributed += 1;
            }

            if let Some(r) = own.filter(|r| r.result == CheckResult::Stopped) {
                // Only an Initial_Core element of a confirmed obligation has
                // a Shrink_Check of its own.
                if !h.unlabelable.contains_key(e) && h.labels.contains_key(e) {
                    seen.stopped_labels += 1;
                    prop_assert!(
                        !entry.status.is_not_covered(),
                        "stopped {:?} gave {:?}",
                        r.id,
                        entry
                    );
                    // Broken: Redundant on the stopped record.
                    let mut broken: Vec<ObligationStatusEntry> = entries.clone();
                    broken[i] = ObligationStatusEntry {
                        element: e.clone(),
                        obligation: id.clone(),
                        status: ObligationStatus::Redundant,
                        supporting_check: Some(r.id.clone()),
                    };
                    if h.unattributed_hypotheses == 0 {
                        prop_assert!(stopped_evidence(check_status_invariants(
                            id, h, &records, &broken
                        )));
                        seen.broken_stopped += 1;
                    } else {
                        prop_assert!(complete_disabling(check_status_invariants(
                            id, h, &records, &broken
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn not_covered_needs_complete_disabling_and_no_stopped_check(
        c in status_case(StatusParams::default())
    ) {
        check(&c, &mut Seen::default())?;
    }
}

/// Not_Covered statuses, replacements, stopped Shrink_Checks and every
/// broken input are reached often.
#[test]
fn the_cases_are_reached() {
    let mut runner = TestRunner::deterministic();
    let strategy = status_case(StatusParams::default());
    let mut seen = Seen::default();
    for _ in 0..256 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        check(&c, &mut seen).unwrap();
    }
    assert!(seen.not_covered >= 100, "{seen:?}");
    assert!(seen.blocked_by_unattributed >= 20, "{seen:?}");
    assert!(seen.stopped_labels >= 20, "{seen:?}");
    assert!(seen.broken_stopped > seen.not_covered, "{seen:?}");
    eprintln!("{seen:?}");
}
