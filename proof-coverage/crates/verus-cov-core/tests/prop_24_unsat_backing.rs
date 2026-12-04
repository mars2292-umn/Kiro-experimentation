// Feature: verus-cov, Property 24: Unsat-backing invariant for Not_Covered Obligation_Statuses
//
// For all Redundant and Unused Obligation_Statuses, the recorded supporting
// Check_Record belongs to the same Proof_Obligation, has result Unsat, and
// has enabled Labels that exclude the Label of that Source_Element.
// Validates: Requirements 10.7, 21.1
//
// Inputs come from G-status (see Property 23). Every Redundant and Unused
// status is looked up among all the Check_Records of the run, those of
// other obligations included. Redundant must name a Shrink_Check and Unused
// the Confirmation_Check (10.7). With a truthful, unforced script the
// supporting record's enabled set must also be unsat in the hidden model,
// so the claim holds of the query and not only of the record.
//
// The guard `check_status_invariants` is then given each Not_Covered entry
// broken one way at a time: no supporting Check_Record, one that is not
// recorded, one of another obligation (same identifier, other owner), the
// Initial_Check (which enabled the element), a record turned sat or unknown,
// a record whose enabled set gains the element. Each must be refused as an
// unsat-backing violation, and the unbroken input, with every record of the
// run, accepted.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use verus_cov_core::obligation_status::{
    StatusError, assign_obligation_statuses, check_status_invariants,
};
use verus_cov_core::solver_api::LabelSet;
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::ids::{CheckId, ObligationId};
use verus_cov_model::status::{ObligationStatus, ObligationStatusEntry};
use verus_cov_testkit::gen_oracle::OracleMode;
use verus_cov_testkit::gen_status::{
    StatusCase, StatusParams, StatusRun, run_status_case, status_case,
};

struct Analyzed {
    run: StatusRun,
    entries: Vec<ObligationStatusEntry>,
}

fn analyze(c: &StatusCase) -> Result<Vec<Analyzed>, TestCaseError> {
    run_status_case(c)
        .into_iter()
        .map(|run| {
            let entries = assign_obligation_statuses(&run.input())
                .map_err(|e| TestCaseError::fail(format!("{}: {e}", run.id.as_str())))?;
            Ok(Analyzed { run, entries })
        })
        .collect()
}

fn all_records(runs: &[Analyzed]) -> BTreeMap<CheckId, CheckRecord> {
    runs.iter()
        .flat_map(|a| a.run.records())
        .map(|r| (r.id.clone(), r.clone()))
        .collect()
}

fn unsat_backing(r: Result<(), StatusError>) -> bool {
    matches!(r, Err(StatusError::UnsatBacking { .. }))
}

#[derive(Default, Debug)]
struct Seen {
    redundant: usize,
    unused: usize,
    model_checked: usize,
    broken: usize,
    other_obligation: usize,
}

fn check(c: &StatusCase, seen: &mut Seen) -> Result<(), TestCaseError> {
    let runs = analyze(c)?;
    let records = all_records(&runs);
    for a in &runs {
        let id = &a.run.id;
        // The unbroken input passes, with every record of the run offered.
        prop_assert_eq!(
            check_status_invariants(id, &a.run.hypotheses, records.values(), &a.entries),
            Ok(())
        );
        for (i, entry) in a.entries.iter().enumerate() {
            if !entry.status.is_not_covered() {
                continue;
            }
            let check = entry
                .supporting_check
                .as_ref()
                .ok_or_else(|| TestCaseError::fail(format!("{entry:?} has no record")))?;
            let record = records
                .get(check)
                .ok_or_else(|| TestCaseError::fail(format!("{check:?} is not recorded")))?;
            prop_assert_eq!(record.obligation.as_ref(), Some(id));
            prop_assert_eq!(record.result, CheckResult::Unsat);
            prop_assert!(
                !record.enabled_labels.contains(&entry.element),
                "{:?}",
                entry
            );
            match entry.status {
                ObligationStatus::Redundant => {
                    prop_assert_eq!(record.kind, CheckKind::Shrink);
                    seen.redundant += 1;
                }
                _ => {
                    prop_assert_eq!(record.kind, CheckKind::Confirmation);
                    seen.unused += 1;
                }
            }
            if c.oracle.mode == OracleMode::Truthful && !c.forced {
                let model = c.oracle.model(id).expect("truthful");
                let enabled: LabelSet = record
                    .enabled_labels
                    .iter()
                    .map(|e| a.run.hypotheses.labels[e].clone())
                    .collect();
                prop_assert!(model.is_unsat(&enabled), "{:?} backs {:?}", record, entry);
                seen.model_checked += 1;
            }
            broken_entries_are_refused(&runs, a, i, record, &records, seen)?;
        }
    }
    Ok(())
}

/// Each way of breaking entry `i` of `a` is refused.
fn broken_entries_are_refused(
    runs: &[Analyzed],
    a: &Analyzed,
    i: usize,
    record: &CheckRecord,
    records: &BTreeMap<CheckId, CheckRecord>,
    seen: &mut Seen,
) -> Result<(), TestCaseError> {
    let id = &a.run.id;
    let h = &a.run.hypotheses;
    let with_check = |check: Option<CheckId>| {
        let mut entries = a.entries.clone();
        entries[i].supporting_check = check;
        entries
    };
    let with_record = |f: &dyn Fn(&mut CheckRecord)| {
        let mut rs = records.clone();
        f(rs.get_mut(&record.id).expect("present"));
        rs
    };

    // No supporting Check_Record.
    prop_assert!(unsat_backing(check_status_invariants(
        id,
        h,
        records.values(),
        &with_check(None)
    )));
    // A supporting Check_Record that is not recorded.
    let others = records.values().filter(|r| r.id != record.id);
    prop_assert!(unsat_backing(check_status_invariants(
        id, h, others, &a.entries
    )));
    // The Initial_Check, which enabled every Label of the query.
    let initial = a
        .run
        .initial
        .as_ref()
        .expect("checked")
        .initial_check
        .clone();
    prop_assert!(unsat_backing(check_status_invariants(
        id,
        h,
        records.values(),
        &with_check(Some(initial))
    )));
    // The record of another obligation under the same identifier.
    let other = runs
        .iter()
        .map(|o| o.run.id.clone())
        .find(|o| o != id)
        .unwrap_or_else(|| ObligationId::new("another-obligation"));
    let moved = with_record(&|r| r.obligation = Some(other.clone()));
    prop_assert!(unsat_backing(check_status_invariants(
        id,
        h,
        moved.values(),
        &a.entries
    )));
    // A real record of another obligation, when the run has a Not_Covered
    // one there.
    if let Some(foreign) = runs.iter().filter(|o| &o.run.id != id).find_map(|o| {
        o.entries
            .iter()
            .find(|e| e.status.is_not_covered())
            .and_then(|e| e.supporting_check.clone())
    }) {
        prop_assert!(unsat_backing(check_status_invariants(
            id,
            h,
            records.values(),
            &with_check(Some(foreign))
        )));
        seen.other_obligation += 1;
    }
    // A record whose result is not unsat.
    for result in [
        CheckResult::Sat,
        CheckResult::Incomplete,
        CheckResult::Unknown,
        CheckResult::ResourceLimitExceeded,
        CheckResult::SolverError,
    ] {
        let changed = with_record(&|r| r.result = result);
        prop_assert!(unsat_backing(check_status_invariants(
            id,
            h,
            changed.values(),
            &a.entries
        )));
    }
    // A record that enabled the element.
    let element = a.entries[i].element.clone();
    let enabled = with_record(&|r| {
        r.enabled_labels.push(element.clone());
        r.enabled_labels.sort();
    });
    prop_assert!(unsat_backing(check_status_invariants(
        id,
        h,
        enabled.values(),
        &a.entries
    )));
    seen.broken += 1;
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn not_covered_statuses_are_backed_by_an_unsat_record(
        c in status_case(StatusParams::default())
    ) {
        check(&c, &mut Seen::default())?;
    }
}

/// The property sees many Not_Covered statuses of both kinds, some checked
/// against a model, and the broken inputs are exercised.
#[test]
fn not_covered_statuses_are_common() {
    let mut runner = TestRunner::deterministic();
    let strategy = status_case(StatusParams::default());
    let mut seen = Seen::default();
    for _ in 0..256 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        check(&c, &mut seen).unwrap();
    }
    assert!(seen.redundant >= 30, "{seen:?}");
    assert!(seen.unused >= 50, "{seen:?}");
    assert!(seen.model_checked >= 20, "{seen:?}");
    assert!(seen.other_obligation >= 20, "{seen:?}");
    assert_eq!(seen.broken, seen.redundant + seen.unused);
    eprintln!("{seen:?}");
}
