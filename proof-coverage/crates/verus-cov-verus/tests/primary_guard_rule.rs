//! The patched Verus's guard rule against the core Labeler's (task 22.6).
//!
//! The patched Verus cannot depend on `verus-cov-core`, so it guards each
//! hypothesis with `verus_cov_model::sidecar::guard_set` of its owners'
//! Labels (`air/src/var_to_const.rs` in `primary-patch/verus.patch`). This
//! test checks, on shared fixtures and on generated owner sets, that the
//! rule gives the guard the core Labeler gives (`labeler::label_query`):
//! the same Labels, each once, in the same order; one Label is `(=> L h)`
//! and several are `(=> (and L1 .. Ln) h)` in both.

use proptest::prelude::*;
use std::collections::BTreeSet;
use verus_cov_core::labeler::{Assertion, AttributedQuery, HypothesisRepr, label_for, label_query};
use verus_cov_core::solver_api::Label;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::sidecar::guard_set;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Guard(Vec<Label>);

impl HypothesisRepr for Guard {
    fn guard(&self, labels: &[Label]) -> Result<Self, String> {
        Ok(Guard(labels.to_vec()))
    }
}

/// The Labeler's guard of one hypothesis owned by `owners`.
fn labeler_guard(owners: &[&str]) -> Vec<String> {
    let query = AttributedQuery {
        obligation: ObligationId::new("ob"),
        assertions: vec![Assertion::Hypothesis {
            owners: owners.iter().map(|o| ElementId::new(*o)).collect(),
            hypothesis: Guard(vec![]),
        }],
    };
    let labeled = label_query(&query, &|_| None);
    labeled.assertions[0]
        .guard
        .iter()
        .map(|l| l.as_str().to_owned())
        .collect()
}

/// The patch's guard: `guard_set` of the owners' Labels (as written in the
/// query, with repeats when two VIR elements share a SourceModel element).
fn patch_guard(owners: &[&str]) -> Vec<String> {
    guard_set(
        owners
            .iter()
            .map(|o| label_for(&ElementId::new(*o)).as_str().to_owned()),
    )
}

/// Owner sets seen in Spike 1's crate (OQ-4): one owner; the while header's
/// decreases snapshot {while, decreases}; `let d = { let t = c; t }`
/// {let d, let t, tail t}; a match tail {match, arm tails}; and a repeated
/// owner (a wrapper and the statement it wraps).
const FIXTURES: &[&[&str]] = &[
    &["crate::f@3.exec"],
    &["crate::g@7.exec", "crate::g@8.decreases"],
    &["crate::h@4.exec", "crate::h@5.exec", "crate::h@6.exec"],
    &[
        "crate::m@9.exec",
        "crate::m@10.exec",
        "crate::m@11.exec",
        "crate::m@12.exec",
    ],
    &["crate::p@2.proof", "crate::p@2.proof"],
    &["crate::Z@1.exec", "crate::a@1.exec"],
];

#[test]
fn shared_fixtures_get_the_same_guard() {
    for owners in FIXTURES {
        let want = labeler_guard(owners);
        assert_eq!(patch_guard(owners), want, "{owners:?}");
        let distinct: BTreeSet<&&str> = owners.iter().collect();
        assert_eq!(
            want.len(),
            distinct.len(),
            "one Label per owner: {owners:?}"
        );
    }
}

proptest! {
    #[test]
    fn generated_owner_sets_get_the_same_guard(
        owners in proptest::collection::vec("[a-zA-Z0-9:@._%]{1,12}", 1..6)
    ) {
        let owners: Vec<&str> = owners.iter().map(String::as_str).collect();
        prop_assert_eq!(patch_guard(&owners), labeler_guard(&owners));
    }
}
