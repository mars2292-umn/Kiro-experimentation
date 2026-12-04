//! G-propquery: small propositional Obligation_Queries for the labeling
//! property tests (task 6.3, Property 12).
//!
//! A generated query has Prelude assertions, Hypotheses attributed to zero
//! (unattributed), one or several Source_Elements, assertions of uncertain
//! Prelude membership, and one negated goal, last. Formulas range over a few
//! variables, so [`crate::sat`] can decide them by truth tables. With
//! `opaque` set, some Hypotheses contain a construct the representation
//! cannot guard, which makes their owners unlabelable (Requirement 5.6).

use crate::sat::Formula;
use proptest::prelude::*;
use std::collections::BTreeSet;
use verus_cov_core::labeler::{Assertion, AttributedQuery};
use verus_cov_model::ids::{ElementId, ObligationId};

/// Element identifiers. Some contain bytes that `label_for` escapes, so the
/// Labels' injectivity is exercised too.
pub const ELEMENTS: [&str; 5] = ["e0", "e.1", "e/2", "E3", "e_2f"];

/// Size limits of a generated query.
#[derive(Debug, Clone, Copy)]
pub struct PropQueryParams {
    /// Distinct propositional variables, `x0` up to at most 6.
    pub max_vars: usize,
    /// Distinct Source_Elements, up to [`ELEMENTS`]'s length.
    pub max_elements: usize,
    /// Assertions before the negated goal.
    pub max_assertions: usize,
    /// Whether Hypotheses may contain an unguardable construct.
    pub opaque: bool,
}

impl Default for PropQueryParams {
    fn default() -> Self {
        Self {
            max_vars: 4,
            max_elements: 4,
            max_assertions: 8,
            opaque: false,
        }
    }
}

fn variable(max_vars: usize) -> impl Strategy<Value = Formula> {
    (0..max_vars.clamp(1, 6)).prop_map(|i| Formula::var(format!("x{i}")))
}

/// A formula over `x0..x{max_vars - 1}`, nested at most three deep.
pub fn formula(max_vars: usize) -> impl Strategy<Value = Formula> {
    let leaf = prop_oneof![
        1 => Just(Formula::True),
        1 => Just(Formula::False),
        6 => variable(max_vars),
    ];
    leaf.prop_recursive(3, 12, 3, |inner| {
        prop_oneof![
            2 => inner.clone().prop_map(Formula::negate),
            2 => prop::collection::vec(inner.clone(), 2..=3).prop_map(Formula::And),
            2 => prop::collection::vec(inner.clone(), 2..=3).prop_map(Formula::Or),
            1 => (inner.clone(), inner).prop_map(|(a, b)| Formula::implies(a, b)),
        ]
    })
}

/// A Hypothesis formula: with `opaque`, sometimes wrapped, at the top or
/// inside, in an unguardable construct.
fn hypothesis(max_vars: usize, opaque: bool) -> BoxedStrategy<Formula> {
    let plain = formula(max_vars).boxed();
    if !opaque {
        return plain;
    }
    prop_oneof![
        8 => plain.clone(),
        1 => plain.clone().prop_map(|f| Formula::Opaque(Box::new(f))),
        1 => (plain.clone(), plain)
            .prop_map(|(a, b)| Formula::And(vec![a, Formula::Opaque(Box::new(b))])),
    ]
    .boxed()
}

fn assertion(params: PropQueryParams) -> impl Strategy<Value = Assertion<Formula>> {
    let elements = params.max_elements.clamp(1, ELEMENTS.len());
    let owners = prop::collection::btree_set(0..elements, 0..=3.min(elements)).prop_map(
        |ix: BTreeSet<usize>| -> BTreeSet<ElementId> {
            ix.into_iter()
                .map(|i| ElementId::new(ELEMENTS[i]))
                .collect()
        },
    );
    prop_oneof![
        2 => formula(params.max_vars).prop_map(Assertion::Prelude),
        7 => (owners, hypothesis(params.max_vars, params.opaque))
            .prop_map(|(owners, hypothesis)| Assertion::Hypothesis { owners, hypothesis }),
        1 => formula(params.max_vars).prop_map(Assertion::Uncertain),
    ]
}

/// An Obligation_Query of the given size, its negated goal last.
pub fn prop_query(params: PropQueryParams) -> impl Strategy<Value = AttributedQuery<Formula>> {
    (
        prop::collection::vec(assertion(params), 0..=params.max_assertions),
        formula(params.max_vars),
    )
        .prop_map(|(mut assertions, goal)| {
            assertions.push(Assertion::NegatedGoal(goal));
            AttributedQuery {
                obligation: ObligationId::new("o1"),
                assertions,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    #[test]
    fn generator_covers_the_interesting_shapes() {
        let mut runner = TestRunner::deterministic();
        let strategy = prop_query(PropQueryParams {
            opaque: true,
            ..PropQueryParams::default()
        });
        let mut seen = BTreeSet::new();
        for _ in 0..300 {
            let q = strategy.new_tree(&mut runner).unwrap().current();
            assert!(matches!(
                q.assertions.last(),
                Some(Assertion::NegatedGoal(_))
            ));
            let goals = q
                .assertions
                .iter()
                .filter(|a| matches!(a, Assertion::NegatedGoal(_)))
                .count();
            assert_eq!(goals, 1);
            for a in &q.assertions {
                match a {
                    Assertion::Prelude(_) => seen.insert("prelude"),
                    Assertion::Uncertain(_) => seen.insert("uncertain"),
                    Assertion::NegatedGoal(_) => seen.insert("goal"),
                    Assertion::Hypothesis { owners, hypothesis } => {
                        if hypothesis.is_opaque() {
                            seen.insert("opaque");
                        }
                        match owners.len() {
                            0 => seen.insert("unattributed"),
                            1 => seen.insert("one owner"),
                            _ => seen.insert("several owners"),
                        }
                    }
                };
            }
        }
        for case in [
            "prelude",
            "uncertain",
            "goal",
            "opaque",
            "unattributed",
            "one owner",
            "several owners",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }
}
