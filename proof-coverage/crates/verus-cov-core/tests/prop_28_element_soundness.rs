// Feature: verus-cov, Property 28: Element-soundness invariant
//
// For all Checked Source_Elements and categories, an Element_Status of
// Redundant or Unused is assigned only when every Obligation_Status of that
// element for the category is Redundant or Unused and every obligation of
// the category is not subject to Requirement 11.7 and has zero
// Unattributed_Hypotheses. An Initial_Check result other than unsat is not
// among the conditions: it decides only the statuses of its own query.
// Validates: Requirements 11.10
//
// The category's condition is computed here from the obligations of the run
// (`category_states`, which counts the obligations of Requirement 11.9 as
// unattributed); nothing is read from `element_status.rs`. The guard
// `check_element_invariants` must refuse Element_Statuses broken by hand,
// and correct Element_Statuses once one obligation of a clean category is
// changed so that one condition of 11.10 fails, and must accept them when
// the change is only a diverging Initial_Check.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use verus_cov_core::element_status::{
    ElementStatusError, ElementStatusInput, assign_element_statuses, check_element_invariants,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::source::TrustClass;
use verus_cov_model::status::{ElementStatus, ElementStatusEntry, ObligationStatus};
use verus_cov_testkit::gen_element::{
    ElementParams, ElementRun, category_states, element_case, run_element_case,
};

const UNUSED: ElementStatus = ElementStatus::Unused { reason: None };

fn not_covered(s: ObligationStatus) -> bool {
    matches!(s, ObligationStatus::Redundant | ObligationStatus::Unused)
}

/// The ways of breaking 11.10 in the entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Break {
    /// Redundant for an element with a Necessary or Assumed_Necessary
    /// Obligation_Status in the category.
    CoveredToRedundant,
    /// Unused, likewise.
    CoveredToUnused,
    /// Unused for an element whose Obligation_Statuses are all Redundant or
    /// Unused, in a category that is not clean.
    UncleanToUnused,
    /// Redundant, likewise.
    UncleanToRedundant,
    /// Redundant for an element with only Unused Obligation_Statuses.
    UnusedToRedundant,
}

/// The ways of breaking 11.10 in the obligations of a clean category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Taint {
    /// An Unattributed_Hypothesis.
    Unattributed,
    /// The owning function made subject to 11.7.
    Unsupported,
    /// Listed under 11.9 (with its function made subject to 11.7).
    Undetermined,
    /// Listed under 11.9 as a query that could not be obtained (Initial_Check
    /// solver_error).
    Unobtainable,
}

/// Initial_Check results other than unsat.
const NOT_UNSAT: [CheckResult; 6] = [
    CheckResult::Sat,
    CheckResult::Incomplete,
    CheckResult::Unknown,
    CheckResult::ResourceLimitExceeded,
    CheckResult::SolverError,
    CheckResult::Stopped,
];

type Broken = (
    Break,
    Vec<ElementStatusEntry>,
    ElementId,
    ObligationCategory,
);

fn breaks(run: &ElementRun, entries: &[ElementStatusEntry]) -> Vec<Broken> {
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
        if own.iter().any(|s| !not_covered(*s)) {
            set(Break::CoveredToRedundant, ElementStatus::Redundant);
            set(Break::CoveredToUnused, UNUSED);
        } else if !own.is_empty() && !states[&e.category].clean() {
            set(Break::UncleanToUnused, UNUSED);
            set(Break::UncleanToRedundant, ElementStatus::Redundant);
        } else if !own.is_empty() && !own.contains(&ObligationStatus::Redundant) {
            set(Break::UnusedToRedundant, ElementStatus::Redundant);
        }
    }
    out
}

/// For the first Redundant or Unused Element_Status of a Checked element,
/// one copy of the run per [`Taint`], each with one obligation of its
/// category changed.
fn taints(run: &ElementRun, entries: &[ElementStatusEntry]) -> Vec<(Taint, ElementRun, ElementId)> {
    let Some((e, o)) = first_not_covered(run, entries) else {
        return Vec::new();
    };
    let id: ObligationId = run.obligations[o].id.clone();
    let owner = run.obligations[o].owning_function.clone();
    let mut out = Vec::new();

    let mut r = run.clone();
    r.obligations[o].unattributed_hypotheses += 1;
    out.push((Taint::Unattributed, r, e.element.clone()));
    let mut r = run.clone();
    r.obligations[o].initial_check = Some(CheckResult::SolverError);
    r.undetermined.insert(id.clone());
    out.push((Taint::Unobtainable, r, e.element.clone()));
    if let Some(f) = owner {
        let mut r = run.clone();
        r.unsupported_functions.insert(f.clone());
        out.push((Taint::Unsupported, r, e.element.clone()));
        let mut r = run.clone();
        r.unsupported_functions.insert(f);
        r.undetermined.insert(id);
        out.push((Taint::Undetermined, r, e.element.clone()));
    }
    out
}

/// The first Redundant or Unused Element_Status of a Checked element, and
/// the index of the first obligation of its category.
fn first_not_covered<'a>(
    run: &ElementRun,
    entries: &'a [ElementStatusEntry],
) -> Option<(&'a ElementStatusEntry, usize)> {
    let e = entries.iter().find(|e| {
        run.elements[&e.element].class == TrustClass::Checked && e.status.is_not_covered()
    })?;
    let o = run
        .obligations
        .iter()
        .position(|o| o.category == e.category)?;
    Some((e, o))
}

/// For the same element, one copy of the run per result other than unsat,
/// the same obligation's Initial_Check changed to it.
fn divergences(run: &ElementRun, entries: &[ElementStatusEntry]) -> Vec<(CheckResult, ElementRun)> {
    let Some((_, o)) = first_not_covered(run, entries) else {
        return Vec::new();
    };
    NOT_UNSAT
        .into_iter()
        .map(|result| {
            let mut r = run.clone();
            r.obligations[o].initial_check = Some(result);
            (result, r)
        })
        .collect()
}

fn refused_for(
    input: &ElementStatusInput<'_>,
    entries: &[ElementStatusEntry],
    element: &ElementId,
) -> Result<Option<ObligationCategory>, String> {
    match check_element_invariants(input, entries) {
        Err(ElementStatusError::Invariant {
            element: e,
            category,
            ..
        }) if &e == element => Ok(category),
        // Another element of the same category may be reported first.
        Err(ElementStatusError::Invariant { category, .. }) => Ok(category),
        other => Err(format!("{other:?}")),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn not_covered_only_with_not_covered_statuses_in_clean_categories(
        case in element_case(ElementParams::default())
    ) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input());
        prop_assert!(got.is_ok(), "{:?}", got);
        let got = got.unwrap();
        let states = category_states(&run);
        for e in &got {
            if run.elements[&e.element].class != TrustClass::Checked {
                continue;
            }
            if !matches!(e.status, ElementStatus::Redundant | ElementStatus::Unused { .. }) {
                continue;
            }
            let own = run.statuses_of(&e.element, e.category);
            prop_assert!(own.iter().all(|s| not_covered(*s)), "{:?} with {:?}", e, own);
            prop_assert!(states[&e.category].clean(), "{:?} in {:?}", e, states[&e.category]);
            if e.status == ElementStatus::Redundant {
                prop_assert!(own.contains(&ObligationStatus::Redundant), "{:?} with {:?}", e, own);
            }
        }
        prop_assert!(check_element_invariants(&run.input(), &got).is_ok());
    }

    #[test]
    fn the_guard_refuses_broken_statuses(case in element_case(ElementParams::default())) {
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
    fn the_guard_refuses_a_tainted_category(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        for (taint, tainted, element) in taints(&run, &got) {
            let category = got
                .iter()
                .find(|e| e.element == element && e.status.is_not_covered())
                .map(|e| e.category);
            let refused = refused_for(&tainted.input(), &got, &element);
            prop_assert!(refused.is_ok(), "{:?}: {:?}", taint, refused);
            prop_assert_eq!(refused.unwrap(), category, "{:?}", taint);
        }
    }

    #[test]
    fn the_guard_accepts_a_diverging_obligation(case in element_case(ElementParams::default())) {
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        for (result, diverged) in divergences(&run, &got) {
            let checked = check_element_invariants(&diverged.input(), &got);
            prop_assert!(checked.is_ok(), "{:?}: {:?}", result, checked);
        }
    }
}

/// Every break and taint is tried often. The two breaks of a category that
/// is not clean need an element whose statuses there are all Redundant or
/// Unused, the rarest case of the generator.
#[test]
fn every_break_is_tried() {
    let mut runner = TestRunner::deterministic();
    let strategy = element_case(ElementParams::default());
    let mut broken: BTreeMap<Break, usize> = BTreeMap::new();
    let mut tainted: BTreeMap<Taint, usize> = BTreeMap::new();
    let mut diverged = 0;
    for _ in 0..1024 {
        let case = strategy.new_tree(&mut runner).unwrap().current();
        let run = run_element_case(&case);
        let got = assign_element_statuses(&run.input()).unwrap();
        for (kind, ..) in breaks(&run, &got) {
            *broken.entry(kind).or_insert(0) += 1;
        }
        for (kind, ..) in taints(&run, &got) {
            *tainted.entry(kind).or_insert(0) += 1;
        }
        diverged += divergences(&run, &got).len();
    }
    assert!(diverged >= 15 * NOT_UNSAT.len(), "{diverged}");
    eprintln!("breaks {broken:?}; taints {tainted:?}");
    for kind in [
        Break::CoveredToRedundant,
        Break::CoveredToUnused,
        Break::UncleanToUnused,
        Break::UncleanToRedundant,
        Break::UnusedToRedundant,
    ] {
        let n = broken.get(&kind).copied().unwrap_or(0);
        assert!(n >= 15, "{kind:?} tried {n} times");
    }
    for kind in [
        Taint::Unattributed,
        Taint::Unsupported,
        Taint::Undetermined,
        Taint::Unobtainable,
    ] {
        let n = tainted.get(&kind).copied().unwrap_or(0);
        assert!(n >= 15, "{kind:?} tried {n} times");
    }
}
