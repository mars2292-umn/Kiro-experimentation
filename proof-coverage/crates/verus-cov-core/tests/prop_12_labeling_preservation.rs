// Feature: verus-cov, Property 12: Labeling preserves meaning and disabling a Label removes that element's hypotheses
//
// For all propositional queries and all Label subsets, the labeled query with
// every Label enabled is logically equivalent to the unlabeled query, and the
// labeled query with a subset disabled is equisatisfiable with the query that
// has those elements' hypotheses removed.
// Validates: Requirements 5.3, 5.5
//
// The queries are labeled by the real Labeler over the test kit's
// propositional representation; the oracle decides every claim by truth
// tables (`verus_cov_testkit::sat`) and shares no code with `labeler.rs`.
// "Removed" means: every Hypothesis that has a disabled element among its
// owners is dropped (a Hypothesis guarded by several Labels goes as soon as
// any one of them is disabled). A disabled Label is checked both ways a
// solver may treat it: asserted false, and left free (the Z3 session sends
// only the enabled Labels as assumptions).

use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::labeler::{Assertion, AttributedQuery, LabeledQuery, label_query};
use verus_cov_model::ids::ElementId;
use verus_cov_model::span::SourceSpan;
use verus_cov_testkit::gen_propquery::{PropQueryParams, prop_query};
use verus_cov_testkit::sat::{Formula, equivalent, satisfiable};

fn no_span(_: &ElementId) -> Option<SourceSpan> {
    None
}

/// The unlabeled query with the Hypotheses of `disabled` elements removed.
fn removed(q: &AttributedQuery<Formula>, disabled: &BTreeSet<ElementId>) -> Vec<Formula> {
    q.assertions
        .iter()
        .filter_map(|a| match a {
            Assertion::Prelude(h) | Assertion::Uncertain(h) | Assertion::NegatedGoal(h) => {
                Some(h.clone())
            }
            Assertion::Hypothesis { owners, hypothesis } => {
                owners.is_disjoint(disabled).then(|| hypothesis.clone())
            }
        })
        .collect()
}

fn formulas(l: &LabeledQuery<Formula>) -> Vec<Formula> {
    l.assertions.iter().map(|a| a.assertion.clone()).collect()
}

/// The Label variable of each labeled element.
fn label_vars(l: &LabeledQuery<Formula>) -> BTreeMap<ElementId, String> {
    l.map
        .labels
        .iter()
        .map(|(e, label)| (e.clone(), label.as_str().to_owned()))
        .collect()
}

fn check(q: &AttributedQuery<Formula>) -> Result<(), TestCaseError> {
    let l = label_query(q, &no_span);
    let labels = label_vars(&l);
    let labeled = formulas(&l);

    // Every assertion kept, in order; only owned Hypotheses may change, and
    // only by a guard made of their own owners' Labels (5.3, 5.4).
    prop_assert_eq!(l.assertions.len(), q.assertions.len());
    for (a, out) in q.assertions.iter().zip(&l.assertions) {
        match a {
            Assertion::Prelude(h) | Assertion::Uncertain(h) | Assertion::NegatedGoal(h) => {
                prop_assert_eq!(&out.assertion, h);
                prop_assert!(out.guard.is_empty());
            }
            Assertion::Hypothesis { owners, hypothesis } => {
                if out.guard.is_empty() {
                    prop_assert_eq!(&out.assertion, hypothesis);
                }
                let own: BTreeSet<&str> = owners
                    .iter()
                    .filter_map(|o| labels.get(o).map(String::as_str))
                    .collect();
                prop_assert!(
                    out.guard.iter().all(|g| own.contains(g.as_str())),
                    "guard {:?} of owners {:?}",
                    out.guard,
                    owners
                );
                if owners.is_empty() {
                    prop_assert!(
                        out.guard.is_empty(),
                        "an unattributed Hypothesis is guarded"
                    );
                }
            }
        }
    }
    // The Labels are declared and no two elements share one.
    let declared: BTreeSet<&str> = l.declarations.iter().map(|d| d.as_str()).collect();
    let named: BTreeSet<&str> = labels.values().map(String::as_str).collect();
    prop_assert_eq!(&declared, &named);
    prop_assert_eq!(named.len(), labels.len());
    // Without unguardable constructs, every owner of a Hypothesis is labeled.
    if !q
        .assertions
        .iter()
        .any(|a| matches!(a, Assertion::Hypothesis { hypothesis, .. } if hypothesis.is_opaque()))
    {
        for a in &q.assertions {
            if let Assertion::Hypothesis { owners, .. } = a {
                prop_assert!(owners.iter().all(|o| labels.contains_key(o)));
            }
        }
    }

    // Every Label enabled: equivalent to the unlabeled query (5.5).
    let all_on: BTreeMap<String, bool> = labels.values().map(|v| (v.clone(), true)).collect();
    prop_assert!(
        equivalent(&labeled, &removed(q, &BTreeSet::new()), &all_on),
        "with every Label enabled the labeled query differs from the unlabeled one"
    );

    // Each subset of Labels disabled (5.3).
    let elements: Vec<&ElementId> = labels.keys().collect();
    for mask in 0u32..1 << elements.len() {
        let disabled: BTreeSet<ElementId> = elements
            .iter()
            .enumerate()
            .filter(|(i, _)| mask >> i & 1 == 1)
            .map(|(_, e)| (*e).clone())
            .collect();
        let expected = removed(q, &disabled);
        let enabled: BTreeMap<String, bool> = labels
            .iter()
            .filter(|(e, _)| !disabled.contains(*e))
            .map(|(_, v)| (v.clone(), true))
            .collect();
        // Disabled Labels asserted false: the same formula over the rest.
        let mut asserted = enabled.clone();
        for e in &disabled {
            asserted.insert(labels[e].clone(), false);
        }
        prop_assert!(
            equivalent(&labeled, &expected, &asserted),
            "disabling {:?} (asserted false) does not remove exactly their Hypotheses",
            disabled
        );
        // Disabled Labels left free: equisatisfiable.
        prop_assert_eq!(
            satisfiable(&labeled, &enabled),
            satisfiable(&expected, &BTreeMap::new()),
            "disabling {:?} (left free) changes satisfiability",
            disabled
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn labeling_preserves_meaning_and_disabling_removes(
        q in prop_query(PropQueryParams::default())
    ) {
        check(&q)?;
    }

    #[test]
    fn the_same_holds_with_unlabelable_elements(
        q in prop_query(PropQueryParams { opaque: true, ..PropQueryParams::default() })
    ) {
        check(&q)?;
    }
}
