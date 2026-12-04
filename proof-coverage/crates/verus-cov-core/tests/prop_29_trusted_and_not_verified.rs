// Feature: verus-cov, Property 29: Trusted and Not_Verified element statuses
//
// For all Source_Elements, Trust_Class Trusted yields Element_Status Trusted
// for all three categories (retaining obligation statuses), and Trust_Class
// Not_Verified yields Not_Verified for all three (with excluded_by_arguments
// exactly when the Trust_Mapper set it).
// Validates: Requirements 11.5, 11.6
//
// The Obligation_Statuses of Trusted and Not_Verified elements are kept in
// the input (G-element gives them Labels like any other element), so the
// test also checks they do not change those elements' Element_Statuses, and
// that aggregation leaves its input untouched: keeping them in the
// Coverage_Report is the analyzer's and Report_Writer's part of 11.5. The
// guard must refuse statuses that do not follow the Trust_Class, and
// aggregation must refuse excluded_by_arguments on another class.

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
use verus_cov_testkit::gen_element::{ElementParams, ElementRun, element_case, run_element_case};

fn expected(run: &ElementRun, element: &ElementId) -> Option<ElementStatus> {
    let t = run.elements[element];
    match t.class {
        TrustClass::Trusted => Some(ElementStatus::Trusted),
        TrustClass::NotVerified => Some(ElementStatus::NotVerified {
            reason: t
                .excluded_by_arguments
                .then_some(StatusReason::ExcludedByArguments),
        }),
        TrustClass::Checked => None,
    }
}

/// The ways of breaking 11.5 and 11.6 by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Break {
    TrustedToNecessary,
    TrustedToNotVerified,
    ExcludedReasonDropped,
    PlainReasonAdded,
    NotVerifiedToTrusted,
    CheckedToTrusted,
    CheckedToNotVerified,
}

fn breaks(
    run: &ElementRun,
    entries: &[ElementStatusEntry],
) -> Vec<(
    Break,
    Vec<ElementStatusEntry>,
    ElementId,
    ObligationCategory,
)> {
    let mut out = Vec::new();
    let mut done = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        let t = run.elements[&e.element];
        let mut set = |kind: Break, status: ElementStatus| {
            if done.insert(kind, ()).is_none() {
                let mut broken = entries.to_vec();
                broken[i].status = status;
                out.push((kind, broken, e.element.clone(), e.category));
            }
        };
        let excluded = ElementStatus::NotVerified {
            reason: Some(StatusReason::ExcludedByArguments),
        };
        let plain = ElementStatus::NotVerified { reason: None };
        match (t.class, t.excluded_by_arguments) {
            (TrustClass::Trusted, _) => {
                set(Break::TrustedToNecessary, ElementStatus::Necessary);
                set(Break::TrustedToNotVerified, plain);
            }
            (TrustClass::NotVerified, true) => {
                set(Break::ExcludedReasonDropped, plain);
                set(Break::NotVerifiedToTrusted, ElementStatus::Trusted);
            }
            (TrustClass::NotVerified, false) => set(Break::PlainReasonAdded, excluded),
            (TrustClass::Checked, _) => {
                set(Break::CheckedToTrusted, ElementStatus::Trusted);
                set(Break::CheckedToNotVerified, plain);
            }
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn trust_classes_decide_every_category(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let before = run.clone();
        let got = assign_element_statuses(&run.input());
        prop_assert!(got.is_ok(), "{:?}", got);
        let got = got.unwrap();
        // The Obligation_Statuses, kept in the input, are not changed.
        prop_assert_eq!(&run.obligation_statuses, &before.obligation_statuses);

        let mut per_element: BTreeMap<&ElementId, usize> = BTreeMap::new();
        for e in &got {
            match expected(&run, &e.element) {
                Some(want) => {
                    prop_assert_eq!(e.status, want, "{:?}", e);
                    *per_element.entry(&e.element).or_insert(0) += 1;
                }
                // A Checked element never gets a trust status.
                None => prop_assert!(
                    !matches!(e.status, ElementStatus::Trusted | ElementStatus::NotVerified { .. }),
                    "{:?}", e
                ),
            }
        }
        // All three categories, for every Trusted and Not_Verified element.
        for element in run.elements.keys().filter(|e| expected(&run, e).is_some()) {
            prop_assert_eq!(per_element.get(element).copied(), Some(3), "{}", element);
        }

        // Their Obligation_Statuses do not decide their Element_Statuses:
        // without them, the same statuses.
        let mut stripped = run.clone();
        stripped
            .obligation_statuses
            .retain(|s| expected(&run, &s.element).is_none());
        let again = assign_element_statuses(&stripped.input()).unwrap();
        prop_assert_eq!(&again, &got);
    }

    #[test]
    fn the_guard_refuses_statuses_against_the_trust_class(
        case in element_case(ElementParams::default())
    ) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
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

    #[test]
    fn excluded_by_arguments_only_on_not_verified(
        case in element_case(ElementParams::default()),
        pick in any::<prop::sample::Index>(),
    ) {
        let run = run_element_case(&case);
        let others: Vec<&ElementId> = run
            .elements
            .iter()
            .filter(|(_, t)| t.class != TrustClass::NotVerified)
            .map(|(e, _)| e)
            .collect();
        prop_assume!(!others.is_empty());
        let element = others[pick.index(others.len())].clone();
        let mut bad = run.clone();
        bad.elements.get_mut(&element).unwrap().excluded_by_arguments = true;
        prop_assert_eq!(
            assign_element_statuses(&bad.input()),
            Err(ElementStatusError::MalformedTrust { element })
        );
    }
}

/// Every break is tried, and Trusted and Not_Verified elements often have
/// Obligation_Statuses.
#[test]
fn every_break_is_tried() {
    let mut runner = TestRunner::deterministic();
    let strategy = element_case(ElementParams::default());
    let mut hits: BTreeMap<Break, usize> = BTreeMap::new();
    let mut with_statuses: BTreeMap<(TrustClass, bool), usize> = BTreeMap::new();
    for _ in 0..256 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        for (kind, ..) in breaks(&run, &got) {
            *hits.entry(kind).or_insert(0) += 1;
        }
        for (e, t) in &run.elements {
            if run.obligation_statuses.iter().any(|s| &s.element == e) {
                *with_statuses
                    .entry((t.class, t.excluded_by_arguments))
                    .or_insert(0) += 1;
            }
        }
    }
    eprintln!("breaks {hits:?}; elements with Obligation_Statuses {with_statuses:?}");
    for kind in [
        Break::TrustedToNecessary,
        Break::TrustedToNotVerified,
        Break::ExcludedReasonDropped,
        Break::PlainReasonAdded,
        Break::NotVerifiedToTrusted,
        Break::CheckedToTrusted,
        Break::CheckedToNotVerified,
    ] {
        let n = hits.get(&kind).copied().unwrap_or(0);
        assert!(n >= 20, "{kind:?} tried {n} times");
    }
    for key in [
        (TrustClass::Trusted, false),
        (TrustClass::NotVerified, false),
        (TrustClass::NotVerified, true),
    ] {
        let n = with_statuses.get(&key).copied().unwrap_or(0);
        assert!(n >= 20, "{key:?} with Obligation_Statuses {n} times");
    }
}
