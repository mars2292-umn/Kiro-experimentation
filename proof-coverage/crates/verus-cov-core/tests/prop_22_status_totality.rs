// Feature: verus-cov, Property 22: Obligation_Status totality and one reason per Assumed
//
// For all obligations, the Core_Analyzer assigns exactly one
// Obligation_Status to each (obligation, element) pair where the element has
// a Label or is unlabelable, and none to any other pair; every
// Assumed_Necessary status carries exactly one Status_Reason and no other
// status carries one.
// Validates: Requirements 10.1, 10.6
//
// Inputs come from G-status (see Property 23). The pairs are read from the
// obligation's HypothesisMap, and the reasons from each entry's serialized
// form, the shape the Coverage_Report carries: `reason` non-null exactly
// for `assumed_necessary`, and one of the ten reasons Requirement 10.6
// lists. Elements of the universe outside the query, and elements of other
// obligations' queries, get no status for this obligation. The guard
// `check_status_invariants` must refuse the entries with one pair dropped,
// one doubled, or one added for an element outside the query.

use proptest::prelude::*;
use std::collections::BTreeSet;
use verus_cov_core::obligation_status::{
    StatusError, assign_obligation_statuses, check_status_invariants,
};
use verus_cov_model::ids::ElementId;
use verus_cov_model::status::{ObligationStatus, ObligationStatusEntry};
use verus_cov_testkit::gen_status::{StatusParams, run_status_case, status_case};

/// The ten Status_Reasons of Requirement 10.6, as the report spells them.
const OBLIGATION_REASONS: [&str; 10] = [
    "unsupported_feature",
    "unlabelable",
    "instrumentation_divergence",
    "core_not_confirmed",
    "shrinking_disabled",
    "unknown",
    "resource_limit_exceeded",
    "solver_error",
    "budget_exhausted",
    "unattributed_hypothesis",
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn one_status_per_pair_and_one_reason_per_assumed(c in status_case(StatusParams::default())) {
        for run in run_status_case(&c) {
            let entries = assign_obligation_statuses(&run.input())
                .map_err(|e| TestCaseError::fail(format!("{}: {e}", run.id.as_str())))?;
            let pairs: BTreeSet<&ElementId> = run
                .hypotheses
                .labels
                .keys()
                .chain(run.hypotheses.unlabelable.keys())
                .collect();

            // Exactly one status per pair, none for any other pair.
            let mut seen = BTreeSet::new();
            for e in &entries {
                prop_assert_eq!(&e.obligation, &run.id);
                prop_assert!(pairs.contains(&e.element), "status for {:?} outside the query", e.element);
                prop_assert!(seen.insert(&e.element), "two statuses for {:?}", e.element);
            }
            prop_assert_eq!(seen, pairs.clone());
            for other in &c.set.elements {
                if !pairs.contains(&other.id) {
                    prop_assert!(entries.iter().all(|e| e.element != other.id));
                }
            }

            // The guard refuses a missing, a doubled and a foreign pair.
            let records: Vec<_> = run.records().into_iter().cloned().collect();
            let pair_error = |entries: &[ObligationStatusEntry]| {
                matches!(
                    check_status_invariants(&run.id, &run.hypotheses, &records, entries),
                    Err(StatusError::PairInvariant { .. })
                )
            };
            for i in 0..entries.len() {
                let mut missing = entries.clone();
                missing.remove(i);
                prop_assert!(pair_error(&missing));
                let mut doubled = entries.clone();
                doubled.push(entries[i].clone());
                prop_assert!(pair_error(&doubled));
            }
            if let Some(outside) = c.set.elements.iter().find(|e| !pairs.contains(&e.id)) {
                let mut foreign = entries.clone();
                foreign.push(ObligationStatusEntry {
                    element: outside.id.clone(),
                    obligation: run.id.clone(),
                    status: ObligationStatus::Necessary,
                    supporting_check: None,
                });
                prop_assert!(pair_error(&foreign));
            }

            // One Status_Reason per Assumed_Necessary, none otherwise.
            for e in &entries {
                let wire = serde_json::to_value(e).expect("serializable");
                let status = wire["status"].as_str().expect("a status");
                let reason = &wire["reason"];
                if status == "assumed_necessary" {
                    let r = reason.as_str();
                    prop_assert!(
                        r.is_some_and(|r| OBLIGATION_REASONS.contains(&r)),
                        "{:?} has reason {:?}", e.element, reason
                    );
                } else {
                    prop_assert!(
                        ["necessary", "redundant", "unused"].contains(&status),
                        "status {}", status
                    );
                    prop_assert!(reason.is_null(), "{} with reason {:?}", status, reason);
                }
            }
        }
    }
}
