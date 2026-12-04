// Feature: verus-cov, Property 11: Labels are assigned one-per-eligible-element and are distinct within a query
//
// For all Obligation_Queries, the Labeler assigns exactly one Label to each
// Source_Element that has an attributed hypothesis and is not unlabelable,
// using distinct Labels within the query, and guards exactly those
// elements' hypotheses, leaving the Prelude, negated goal, and unattributed
// hypotheses unguarded.
// Validates: Requirements 5.2, 5.4
//
// The queries are generated here and labeled by the real `label_query`. The
// assertion representation records the guard it was given, so the test sees
// exactly which Labels guard each assertion. The oracle shares no code with
// `labeler.rs`: it computes the unlabelable elements (every owner of a
// Hypothesis the representation cannot guard, Requirement 5.6), the eligible
// elements (every other owner of a Hypothesis), and the Label name of an
// element from the documented encoding (`cov%`, then the identifier with
// every byte outside [A-Za-z0-9] written as `_` and two lower-case hex
// digits).

use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::labeler::{Assertion, AttributedQuery, HypothesisRepr, label_query};
use verus_cov_core::solver_api::Label;
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::span::SourceSpan;

/// An assertion that remembers its guards. `Opaque` cannot be guarded.
#[derive(Debug, Clone, PartialEq, Eq)]
enum H {
    Plain(u32),
    Opaque(u32),
    Guarded(Vec<String>, Box<H>),
}

impl HypothesisRepr for H {
    fn guard(&self, labels: &[Label]) -> Result<Self, String> {
        match self {
            H::Opaque(_) => Err("opaque construct".into()),
            _ => Ok(H::Guarded(
                labels.iter().map(|l| l.as_str().to_owned()).collect(),
                Box::new(self.clone()),
            )),
        }
    }
}

/// The documented Label name of an element.
fn expected_label(id: &str) -> String {
    let mut s = String::from("cov%");
    for b in id.bytes() {
        if b.is_ascii_alphanumeric() {
            s.push(b as char);
        } else {
            s.push('_');
            s.push_str(&format!("{b:02x}"));
        }
    }
    s
}

// ---------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------

/// Element identifiers that stress the encoding: bytes that are escaped,
/// identifiers that look like each other's escapes, and multi-byte text.
fn element_pool() -> Vec<ElementId> {
    [
        "e1",
        "e2",
        "f@0001.requires",
        "f@0001_2erequires",
        "a_2e",
        "a.",
        "a%",
        "A",
        "a",
        "_",
        "x y",
        "数",
        "crate::m::f@0002.exec",
    ]
    .iter()
    .map(|s| ElementId::new(*s))
    .collect()
}

#[derive(Debug, Clone)]
enum Seed {
    Prelude,
    Uncertain,
    Goal,
    Hyp { owners: Vec<usize>, opaque: bool },
}

fn seed(pool: usize) -> impl Strategy<Value = Seed> {
    prop_oneof![
        1 => Just(Seed::Prelude),
        1 => Just(Seed::Uncertain),
        6 => (prop::collection::vec(0..pool, 0..4), prop::bool::weighted(0.2))
            .prop_map(|(owners, opaque)| Seed::Hyp { owners, opaque }),
    ]
}

fn query() -> impl Strategy<Value = AttributedQuery<H>> {
    let pool = element_pool();
    let n = pool.len();
    (prop::collection::vec(seed(n), 0..12), any::<bool>()).prop_map(move |(seeds, goal)| {
        let mut assertions: Vec<Assertion<H>> = seeds
            .into_iter()
            .chain(goal.then_some(Seed::Goal))
            .enumerate()
            .map(|(i, s)| {
                let i = i as u32;
                match s {
                    Seed::Prelude => Assertion::Prelude(H::Plain(i)),
                    Seed::Uncertain => Assertion::Uncertain(H::Plain(i)),
                    Seed::Goal => Assertion::NegatedGoal(H::Plain(i)),
                    Seed::Hyp { owners, opaque } => Assertion::Hypothesis {
                        owners: owners.iter().map(|o| pool[*o].clone()).collect(),
                        hypothesis: if opaque { H::Opaque(i) } else { H::Plain(i) },
                    },
                }
            })
            .collect();
        // Keep the negated goal last, as a query has it.
        assertions.sort_by_key(|a| matches!(a, Assertion::NegatedGoal(_)));
        AttributedQuery {
            obligation: ObligationId::new("o%1"),
            assertions,
        }
    })
}

fn span_of(e: &ElementId) -> Option<SourceSpan> {
    e.as_str()
        .len()
        .is_multiple_of(2)
        .then(|| SourceSpan::new("src/lib.rs", 3, 1, 3, 9).unwrap())
}

// ---------------------------------------------------------------------------
// Oracle
// ---------------------------------------------------------------------------

struct Expected {
    eligible: BTreeSet<ElementId>,
    unlabelable: BTreeSet<ElementId>,
    unattributed: usize,
}

fn expected(q: &AttributedQuery<H>) -> Expected {
    let mut owners_all = BTreeSet::new();
    let mut unlabelable = BTreeSet::new();
    let mut unattributed = 0;
    for a in &q.assertions {
        match a {
            Assertion::Hypothesis { owners, hypothesis } => {
                owners_all.extend(owners.iter().cloned());
                if matches!(hypothesis, H::Opaque(_)) {
                    unlabelable.extend(owners.iter().cloned());
                }
                if owners.is_empty() {
                    unattributed += 1;
                }
            }
            Assertion::Uncertain(_) => unattributed += 1,
            Assertion::Prelude(_) | Assertion::NegatedGoal(_) => {}
        }
    }
    Expected {
        eligible: owners_all.difference(&unlabelable).cloned().collect(),
        unlabelable,
        unattributed,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn labels_are_one_per_eligible_element_and_guard_exactly_their_hypotheses(q in query()) {
        let out = label_query(&q, &span_of);
        let want = expected(&q);

        // One Label per eligible element, none for any other (5.2).
        let labeled: BTreeSet<ElementId> = out.map.labels.keys().cloned().collect();
        prop_assert_eq!(&labeled, &want.eligible);
        for (e, l) in &out.map.labels {
            prop_assert_eq!(l.as_str(), expected_label(e.as_str()));
        }
        // Distinct within the query, and exactly the declared Labels.
        let names: BTreeSet<&str> = out.map.labels.values().map(|l| l.as_str()).collect();
        prop_assert_eq!(names.len(), out.map.labels.len(), "Labels are distinct");
        let declared: BTreeSet<&str> = out.declarations.iter().map(|l| l.as_str()).collect();
        prop_assert_eq!(&declared, &names);

        // Unlabelable elements: exactly the owners of unguardable Hypotheses,
        // each with one Unsupported_Feature Diagnostic naming it (5.6).
        let unlabelable: BTreeSet<ElementId> = out.map.unlabelable.keys().cloned().collect();
        prop_assert_eq!(&unlabelable, &want.unlabelable);
        prop_assert_eq!(out.diagnostics.len(), want.unlabelable.len());
        for (d, e) in out.diagnostics.iter().zip(&want.unlabelable) {
            prop_assert_eq!(d.kind(), DiagnosticKind::UnsupportedFeature);
            prop_assert!(d.message().contains(e.as_str()), "{} names {:?}", d.message(), e);
            prop_assert!(d.message().contains("o%1"));
            prop_assert_eq!(d.span().cloned(), span_of(e));
        }
        prop_assert_eq!(out.map.unattributed_hypotheses, want.unattributed);

        // Guards (5.3, 5.4): every assertion kept in order; a Hypothesis with
        // at least one labeled owner is guarded by exactly its labeled
        // owners' Labels, in Label order; everything else is unguarded and
        // unchanged.
        prop_assert_eq!(out.assertions.len(), q.assertions.len());
        for (a, l) in q.assertions.iter().zip(&out.assertions) {
            let (original, guard): (&H, Vec<String>) = match a {
                Assertion::Prelude(h) | Assertion::Uncertain(h) | Assertion::NegatedGoal(h) => {
                    (h, vec![])
                }
                Assertion::Hypothesis { owners, hypothesis } => {
                    let g: BTreeSet<String> = owners
                        .iter()
                        .filter(|o| want.eligible.contains(*o))
                        .map(|o| expected_label(o.as_str()))
                        .collect();
                    (hypothesis, g.into_iter().collect())
                }
            };
            let got: Vec<&str> = l.guard.iter().map(|x| x.as_str()).collect();
            prop_assert_eq!(&got, &guard.iter().map(String::as_str).collect::<Vec<_>>());
            if guard.is_empty() {
                prop_assert_eq!(&l.assertion, original);
            } else {
                prop_assert_eq!(&l.assertion, &H::Guarded(guard, Box::new(original.clone())));
            }
        }
        prop_assert!(out.map.is_well_formed());
    }
}

#[test]
fn the_pool_has_identifiers_whose_naive_encodings_would_collide() {
    // "a." and "a_2e" would collide if `_` were not escaped itself.
    let names: BTreeMap<String, &str> = ["a.", "a_2e", "f@0001.requires", "f@0001_2erequires"]
        .iter()
        .map(|s| (expected_label(s), *s))
        .collect();
    assert_eq!(names.len(), 4);
}
