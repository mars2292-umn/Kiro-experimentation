// Feature: verus-cov, Property 27: no_hypothesis_occurrence and the per-category no-occurrence invariant
//
// For all Checked Source_Elements with no Obligation_Status for a category,
// the Element_Status is Unused(no_hypothesis_occurrence) exactly when every
// obligation of that category had an Unsat Initial_Check, has zero
// Unattributed_Hypotheses, and none is subject to Requirement 11.7.
// Validates: Requirements 11.3, 21.2
//
// The category's condition is computed here from the obligations of the run
// (`category_states`, which counts the obligations of Requirement 11.9 as
// unattributed); nothing is read from `element_status.rs`. The guard
// `check_element_invariants` must also refuse Element_Statuses broken by
// hand so that they violate 21.2.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use verus_cov_core::element_status::{
    ElementStatusError, assign_element_statuses, check_element_invariants,
};
use verus_cov_model::ids::ElementId;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::source::TrustClass;
use verus_cov_model::status::{ElementStatus, ElementStatusEntry, StatusReason};
use verus_cov_testkit::gen_element::{
    ElementParams, ElementRun, category_states, element_case, run_element_case,
};

const NO_OCCURRENCE: ElementStatus = ElementStatus::Unused {
    reason: Some(StatusReason::NoHypothesisOccurrence),
};

/// The ways of breaking 21.2 by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Break {
    /// no_hypothesis_occurrence for an element with an Obligation_Status in
    /// the category.
    OccurringElement,
    /// no_hypothesis_occurrence in a category that is not clean.
    UncleanCategory,
    /// Unused without a reason for an element with no Obligation_Status.
    ReasonDropped,
    /// Redundant for an element with no Obligation_Status.
    RedundantWithoutStatus,
}

/// One broken copy of `entries` per kind of break that `run` allows, with
/// the entry that was changed.
fn breaks(
    run: &ElementRun,
    entries: &[ElementStatusEntry],
) -> Vec<(
    Break,
    Vec<ElementStatusEntry>,
    ElementId,
    ObligationCategory,
)> {
    let states = category_states(run);
    let mut out = Vec::new();
    let mut done = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        if run.elements[&e.element].class != TrustClass::Checked {
            continue;
        }
        let own = run.statuses_of(&e.element, e.category);
        let mut set = |kind: Break, status: ElementStatus| {
            if done.insert(kind, ()).is_none() {
                let mut broken = entries.to_vec();
                broken[i].status = status;
                out.push((kind, broken, e.element.clone(), e.category));
            }
        };
        if !own.is_empty() {
            set(Break::OccurringElement, NO_OCCURRENCE);
        } else if !states[&e.category].clean() {
            set(Break::UncleanCategory, NO_OCCURRENCE);
        } else if e.status == NO_OCCURRENCE {
            set(Break::ReasonDropped, ElementStatus::Unused { reason: None });
            set(Break::RedundantWithoutStatus, ElementStatus::Redundant);
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn no_occurrence_exactly_in_clean_categories(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input());
        prop_assert!(got.is_ok(), "{:?}", got);
        let got = got.unwrap();
        let states = category_states(&run);
        for e in &got {
            let checked = run.elements[&e.element].class == TrustClass::Checked;
            let own = run.statuses_of(&e.element, e.category);
            let clean = states[&e.category].clean();
            // 21.2: no_hypothesis_occurrence only for a Checked element with
            // no Obligation_Status in a clean category.
            if e.status.reason() == Some(StatusReason::NoHypothesisOccurrence) {
                prop_assert!(checked, "{:?}", e);
                prop_assert!(own.is_empty(), "{:?} has {:?}", e, own);
                prop_assert!(clean, "{:?} in {:?}", e, states[&e.category]);
            }
            if !checked || !own.is_empty() {
                continue;
            }
            // 11.3: exactly when the category is clean.
            if clean {
                prop_assert_eq!(e.status, NO_OCCURRENCE, "{:?}", e);
            } else {
                // Otherwise one of the promotions of 11.4 and 11.11.
                prop_assert!(
                    matches!(
                        e.status.reason(),
                        Some(
                            StatusReason::UnattributedHypothesis
                                | StatusReason::UnsupportedFeature
                                | StatusReason::InstrumentationDivergence
                        )
                    ),
                    "{:?} in {:?}", e, states[&e.category]
                );
            }
        }
    }

    #[test]
    fn the_guard_refuses_broken_no_occurrence(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        prop_assert!(check_element_invariants(&run.input(), &got).is_ok());
        for (kind, broken, element, category) in breaks(&run, &got) {
            match check_element_invariants(&run.input(), &broken) {
                Err(ElementStatusError::Invariant { element: e, category: c, .. }) => {
                    prop_assert_eq!(&e, &element, "{:?}", kind);
                    prop_assert_eq!(c, Some(category), "{:?}", kind);
                }
                other => prop_assert!(false, "{:?} on {} {:?}: {:?}", kind, element, category, other),
            }
        }
    }
}

/// Every break is tried, and categories are clean and unclean often enough.
#[test]
fn every_break_is_tried() {
    let mut runner = TestRunner::deterministic();
    let strategy = element_case(ElementParams::default());
    let mut hits: BTreeMap<Break, usize> = BTreeMap::new();
    let (mut clean, mut unclean, mut via_11_9_only) = (0, 0, 0);
    for _ in 0..256 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        for (kind, ..) in breaks(&run, &got) {
            *hits.entry(kind).or_insert(0) += 1;
        }
        for c in ObligationCategory::ALL {
            let in_c: Vec<_> = run.obligations.iter().filter(|o| o.category == c).collect();
            if in_c.is_empty() {
                continue;
            }
            if category_states(&run)[&c].clean() {
                clean += 1;
            } else {
                unclean += 1;
            }
            // Unattributed only through Requirement 11.9.
            if in_c.iter().all(|o| o.unattributed_hypotheses == 0)
                && in_c.iter().any(|o| run.undetermined.contains(&o.id))
            {
                via_11_9_only += 1;
            }
        }
    }
    eprintln!("breaks {hits:?}; clean {clean}, unclean {unclean}, via 11.9 only {via_11_9_only}");
    for kind in [
        Break::OccurringElement,
        Break::UncleanCategory,
        Break::ReasonDropped,
        Break::RedundantWithoutStatus,
    ] {
        let n = hits.get(&kind).copied().unwrap_or(0);
        assert!(n >= 20, "{kind:?} tried {n} times");
    }
    assert!(clean >= 50 && unclean >= 50 && via_11_9_only >= 10);
}
