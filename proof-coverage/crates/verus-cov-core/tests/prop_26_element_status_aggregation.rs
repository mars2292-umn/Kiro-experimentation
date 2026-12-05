// Feature: verus-cov, Property 26: Each element gets exactly three Element_Statuses aggregated by the status precedence
//
// For all source models, the Core_Analyzer assigns each Source_Element
// exactly three Element_Statuses (one per category); for a Checked element
// with obligation statuses in a category the Element_Status is the first of
// Necessary, Assumed_Necessary, Redundant, Unused present, with the
// Assumed_Necessary Status_Reason chosen by the documented reason
// precedence, subject to the unattributed, unsupported, and divergence
// promotions.
// Validates: Requirements 11.1, 11.2, 11.4, 11.8, 11.11
//
// The inputs are real: G-element runs the Checks of every obligation on the
// mock solver and assigns the Obligation_Statuses with
// `assign_obligation_statuses`. The oracle, `reference_element_statuses`, is
// written from the text of Requirement 11 and shares no code with
// `element_status.rs`. The self-test below shows every criterion is reached.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use verus_cov_core::element_status::assign_element_statuses;
use verus_cov_model::ids::ElementId;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::status::ElementStatusEntry;
use verus_cov_testkit::gen_element::{
    ElementBranch, ElementParams, REASON_ORDER_11_8, category_states, element_case,
    reference_element_statuses, run_element_case,
};

fn category_rank(c: ObligationCategory) -> usize {
    ObligationCategory::ALL
        .iter()
        .position(|x| *x == c)
        .expect("a category")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn three_statuses_by_the_precedence(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input());
        prop_assert!(got.is_ok(), "{:?}", got);
        let got = got.unwrap();
        let want = reference_element_statuses(&run);

        // 11.1: exactly three per element, one per category, no others.
        prop_assert_eq!(got.len(), 3 * run.elements.len());
        let mut seen: BTreeMap<(ElementId, ObligationCategory), &ElementStatusEntry> =
            BTreeMap::new();
        for e in &got {
            prop_assert!(run.elements.contains_key(&e.element), "{:?}", e);
            prop_assert!(
                seen.insert((e.element.clone(), e.category), e).is_none(),
                "two statuses for {:?}", e
            );
        }
        // Sorted by element, then category in the order Spec, Safety,
        // Unclassified, as the function documents.
        let keys: Vec<(ElementId, usize)> = got
            .iter()
            .map(|e| (e.element.clone(), category_rank(e.category)))
            .collect();
        prop_assert!(keys.windows(2).all(|w| w[0] < w[1]));

        // 11.2, 11.4, 11.8, 11.11: each status is the oracle's.
        for ((element, category), expected) in &want {
            let entry = seen.get(&(element.clone(), *category));
            prop_assert!(entry.is_some(), "{} {:?} missing", element, category);
            let entry = entry.unwrap();
            prop_assert_eq!(
                entry.status, expected.status,
                "{} {:?} ({:?}); its statuses {:?}",
                element, category, expected.branch, run.statuses_of(element, *category)
            );
            prop_assert!(entry.status.is_well_formed());
        }
    }
}

/// Every criterion of Requirement 11, and every reason of 11.8, is reached
/// by the generator: counted over a fixed sequence of cases.
#[test]
fn every_branch_is_reached() {
    let mut runner = TestRunner::deterministic();
    let strategy = element_case(ElementParams::default());
    let mut hits: BTreeMap<ElementBranch, usize> = BTreeMap::new();
    // Redundant or Unused beside a diverging obligation of the category.
    let mut beside_divergence = 0;
    for _ in 0..1024 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let run = run_element_case(&case);
        let states = category_states(&run);
        for ((_, category), e) in reference_element_statuses(&run) {
            *hits.entry(e.branch).or_insert(0) += 1;
            if states[&category].divergent && e.status.is_not_covered() {
                beside_divergence += 1;
            }
        }
    }
    assert!(beside_divergence >= 10, "{beside_divergence}");
    let mut wanted = vec![
        ElementBranch::Trusted,
        ElementBranch::NotVerifiedExcluded,
        ElementBranch::NotVerifiedPlain,
        ElementBranch::Necessary,
        ElementBranch::Unattributed(true),
        ElementBranch::Unattributed(false),
        ElementBranch::Unsupported(true),
        ElementBranch::Unsupported(false),
        ElementBranch::Redundant,
        ElementBranch::Unused,
        ElementBranch::NoOccurrence,
    ];
    wanted.extend(REASON_ORDER_11_8.map(ElementBranch::Assumed));
    eprintln!("branch hits: {hits:?}");
    for b in wanted {
        let n = hits.get(&b).copied().unwrap_or(0);
        assert!(n >= 10, "{b:?} reached {n} times: {hits:?}");
    }
}
