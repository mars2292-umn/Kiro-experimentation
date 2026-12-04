//! The pure Labeler (task 6.1; Requirements 5.2 to 5.8 and 5.10; design,
//! Labeler; Spike 1).
//!
//! The Labeler takes one Obligation_Query whose assertions are already
//! sorted into Prelude, Hypotheses (with the Source_Elements they are
//! attributed to), assertions of uncertain Prelude membership, and the
//! negated goal, and returns the labeled query. It is generic over the
//! representation of an assertion ([`HypothesisRepr`]), so the same logic
//! serves AIR expressions, SMT text, and propositional formulas in tests.
//!
//! # Rules
//!
//! - **Labels (5.2):** each Source_Element that owns at least one Hypothesis
//!   of the query and is not unlabelable gets exactly one Label. Label names
//!   are derived injectively from the element identifier ([`label_for`]),
//!   so they are deterministic and distinct within the query.
//! - **Guards (5.3, 5.4):** a Hypothesis whose owners include at least one
//!   labeled element is guarded by the conjunction of the Labels of its
//!   labeled owners, `(=> (and L1 .. Ln) h)` (Spike 1). Disabling any one of
//!   those Labels frees the guard, which is equisatisfiable with removing the
//!   Hypothesis. The Prelude, the negated goal, and Hypotheses with no
//!   labeled owner stay unguarded.
//! - **Unlabelable elements (5.6):** when the representation cannot guard a
//!   Hypothesis, every owner of that Hypothesis gets no Label, is marked
//!   unlabelable with the construct kind the representation reports, and
//!   gets one Unsupported_Feature Diagnostic for this obligation.
//! - **Several owners, one unlabelable (decision of this module):** a
//!   Hypothesis that could be guarded, but one of whose owners is unlabelable
//!   because of another Hypothesis, is guarded by the Labels of its remaining
//!   labeled owners only. This is what 5.3 and 5.4 require: the Hypothesis is
//!   attributed to a labeled element, so it is guarded, and disabling that
//!   element's Label removes it. The unlabelable owner is Assumed_Necessary
//!   with reason unlabelable whatever the Checks return (Requirement 10), so
//!   no Not_Covered claim depends on that Hypothesis staying in. When every
//!   owner is unlabelable the Hypothesis stays unguarded (5.4); it is
//!   attributed, so it is not an Unattributed_Hypothesis.
//! - **Unattributed (5.7, 5.8):** a Hypothesis with no owner, and every
//!   assertion of uncertain Prelude membership, is unguarded and counted as
//!   an Unattributed_Hypothesis.
//! - **Preservation (5.5):** the labeled query keeps every assertion in its
//!   order and changes only the guards, and the Labels are declared; with
//!   every Label enabled each guard is true, so the query is equivalent to
//!   the unlabeled one.
//!
//! Which assertions are Prelude (5.10) is decided by the producer of the
//! [`AttributedQuery`] (the Verus_Driver), which knows where each assertion
//! comes from. A user's `assume(false)` is an ordinary Hypothesis: its guard
//! `(=> L false)` is `(not L)`, which is the form Spike 1 emits.

use crate::driver_api::HypothesisMap;
use crate::solver_api::{Label, LabelSet};
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::span::SourceSpan;

/// The prefix of every Label name.
pub const LABEL_PREFIX: &str = "cov%";

/// The Label of a Source_Element: [`LABEL_PREFIX`] followed by the element
/// identifier with every byte outside `[A-Za-z0-9]` written as `_` and two
/// lower-case hex digits. The encoding is injective, so distinct elements get
/// distinct Labels, and the result is a simple SMT-LIB symbol.
pub fn label_for(element: &ElementId) -> Label {
    let mut name = String::from(LABEL_PREFIX);
    for b in element.as_str().bytes() {
        if b.is_ascii_alphanumeric() {
            name.push(b as char);
        } else {
            name.push_str(&format!("_{b:02x}"));
        }
    }
    Label::new(name)
}

/// One assertion representation that the Labeler can guard.
pub trait HypothesisRepr: Clone {
    /// The assertion guarded by the conjunction of `labels`, which is never
    /// empty: `(=> (and L1 .. Ln) self)`. `Err` carries the construct kind
    /// when the representation cannot guard this assertion (Requirement 5.6).
    fn guard(&self, labels: &[Label]) -> Result<Self, String>;
}

/// One assertion of an Obligation_Query, as the Verus_Driver sorts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assertion<H> {
    /// Prelude by the rule of Requirement 5.10; never guarded.
    Prelude(H),
    /// A Hypothesis and the Source_Elements it is attributed to; an empty set
    /// is an Unattributed_Hypothesis (5.7).
    Hypothesis {
        owners: BTreeSet<ElementId>,
        hypothesis: H,
    },
    /// An assertion whose Prelude membership could not be determined; treated
    /// as an Unattributed_Hypothesis (5.8).
    Uncertain(H),
    /// The negated goal; never guarded.
    NegatedGoal(H),
}

/// The unlabeled Obligation_Query of one Proof_Obligation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributedQuery<H> {
    pub obligation: ObligationId,
    /// In query order.
    pub assertions: Vec<Assertion<H>>,
}

/// One assertion of the labeled query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabeledAssertion<H> {
    /// The assertion, guarded when `guard` is non-empty.
    pub assertion: H,
    /// The Labels guarding it, in Label order; empty when unguarded.
    pub guard: Vec<Label>,
}

/// The labeled Obligation_Query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabeledQuery<H> {
    pub obligation: ObligationId,
    /// Every Label the query declares: those of `map.labels`.
    pub declarations: LabelSet,
    /// Every assertion of the unlabeled query, in the same order.
    pub assertions: Vec<LabeledAssertion<H>>,
    /// Labels, unlabelable elements and the Unattributed_Hypothesis count.
    pub map: HypothesisMap,
    /// One Unsupported_Feature Diagnostic per unlabelable element (5.6), in
    /// element order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Label one Obligation_Query. `element_span` gives the selected Source_Span
/// of an element, for the Requirement 5.6 Diagnostic.
pub fn label_query<H: HypothesisRepr>(
    query: &AttributedQuery<H>,
    element_span: &dyn Fn(&ElementId) -> Option<SourceSpan>,
) -> LabeledQuery<H> {
    // Candidates: every element that owns a Hypothesis (5.2).
    let mut labeled: BTreeSet<ElementId> = query
        .assertions
        .iter()
        .filter_map(|a| match a {
            Assertion::Hypothesis { owners, .. } => Some(owners.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect();
    let mut unlabelable: BTreeMap<ElementId, String> = BTreeMap::new();

    // Guard every attributed Hypothesis with its labeled owners. A failure
    // makes all its labeled owners unlabelable, which changes the guards of
    // other Hypotheses, so repeat until nothing changes. Each round removes
    // at least one element, so this ends.
    let guarded = loop {
        let mut out = Vec::with_capacity(query.assertions.len());
        let mut failed: Vec<(ElementId, String)> = Vec::new();
        for a in &query.assertions {
            out.push(match a {
                Assertion::Prelude(h) | Assertion::Uncertain(h) | Assertion::NegatedGoal(h) => {
                    LabeledAssertion {
                        assertion: h.clone(),
                        guard: vec![],
                    }
                }
                Assertion::Hypothesis { owners, hypothesis } => {
                    let labels: Vec<Label> = owners
                        .iter()
                        .filter(|e| labeled.contains(*e))
                        .map(label_for)
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    if labels.is_empty() {
                        LabeledAssertion {
                            assertion: hypothesis.clone(),
                            guard: vec![],
                        }
                    } else {
                        match hypothesis.guard(&labels) {
                            Ok(g) => LabeledAssertion {
                                assertion: g,
                                guard: labels,
                            },
                            Err(construct) => {
                                for e in owners.iter().filter(|e| labeled.contains(*e)) {
                                    failed.push((e.clone(), construct.clone()));
                                }
                                LabeledAssertion {
                                    assertion: hypothesis.clone(),
                                    guard: vec![],
                                }
                            }
                        }
                    }
                }
            });
        }
        if failed.is_empty() {
            break out;
        }
        for (e, construct) in failed {
            labeled.remove(&e);
            // The first failure in query order names the construct.
            unlabelable.entry(e).or_insert(construct);
        }
    };

    let unattributed_hypotheses = query
        .assertions
        .iter()
        .filter(|a| match a {
            Assertion::Hypothesis { owners, .. } => owners.is_empty(),
            Assertion::Uncertain(_) => true,
            _ => false,
        })
        .count();

    let labels: BTreeMap<ElementId, Label> =
        labeled.iter().map(|e| (e.clone(), label_for(e))).collect();
    let diagnostics = unlabelable
        .iter()
        .map(|(e, construct)| {
            Diagnostic::new(
                DiagnosticKind::UnsupportedFeature,
                format!(
                    "cannot guard a Hypothesis of Source_Element {} in the query of \
                     Proof_Obligation {} ({construct}); the element is unlabelable there",
                    e.as_str(),
                    query.obligation.as_str()
                ),
                element_span(e),
            )
            .expect("non-empty message")
        })
        .collect();

    LabeledQuery {
        obligation: query.obligation.clone(),
        declarations: labels.values().cloned().collect(),
        assertions: guarded,
        map: HypothesisMap {
            labels,
            unlabelable,
            unattributed_hypotheses,
        },
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A propositional formula; `Opaque` stands for a construct the
    /// representation cannot guard.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum F {
        True,
        False,
        Var(String),
        Not(Box<F>),
        And(Vec<F>),
        Or(Vec<F>),
        Implies(Box<F>, Box<F>),
        Opaque(Box<F>),
    }

    impl F {
        fn var(n: &str) -> F {
            F::Var(n.to_owned())
        }

        fn eval(&self, env: &BTreeMap<String, bool>) -> bool {
            match self {
                F::True => true,
                F::False => false,
                F::Var(v) => env[v],
                F::Not(f) => !f.eval(env),
                F::And(fs) => fs.iter().all(|f| f.eval(env)),
                F::Or(fs) => fs.iter().any(|f| f.eval(env)),
                F::Implies(a, b) => !a.eval(env) || b.eval(env),
                F::Opaque(f) => f.eval(env),
            }
        }

        fn vars(&self, out: &mut BTreeSet<String>) {
            match self {
                F::True | F::False => {}
                F::Var(v) => {
                    out.insert(v.clone());
                }
                F::Not(f) | F::Opaque(f) => f.vars(out),
                F::And(fs) | F::Or(fs) => fs.iter().for_each(|f| f.vars(out)),
                F::Implies(a, b) => {
                    a.vars(out);
                    b.vars(out);
                }
            }
        }
    }

    impl HypothesisRepr for F {
        fn guard(&self, labels: &[Label]) -> Result<Self, String> {
            if let F::Opaque(_) = self {
                return Err("opaque construct".into());
            }
            let l = F::And(labels.iter().map(|l| F::var(l.as_str())).collect());
            Ok(F::Implies(Box::new(l), Box::new(self.clone())))
        }
    }

    fn e(s: &str) -> ElementId {
        ElementId::new(s)
    }

    fn hyp(owners: &[&str], h: F) -> Assertion<F> {
        Assertion::Hypothesis {
            owners: owners.iter().map(|o| e(o)).collect(),
            hypothesis: h,
        }
    }

    fn query(assertions: Vec<Assertion<F>>) -> AttributedQuery<F> {
        AttributedQuery {
            obligation: ObligationId::new("o1"),
            assertions,
        }
    }

    fn no_span(_: &ElementId) -> Option<SourceSpan> {
        None
    }

    /// Satisfiable with `assumed` Labels true and every other variable free?
    fn sat(fs: &[F], assumed: &BTreeSet<String>) -> bool {
        let mut vars = BTreeSet::new();
        fs.iter().for_each(|f| f.vars(&mut vars));
        let vars: Vec<String> = vars.into_iter().collect();
        (0u32..1 << vars.len()).any(|bits| {
            let env: BTreeMap<String, bool> = vars
                .iter()
                .enumerate()
                .map(|(i, v)| (v.clone(), bits >> i & 1 == 1))
                .collect();
            assumed.iter().all(|l| env.get(l).copied().unwrap_or(true))
                && fs.iter().all(|f| f.eval(&env))
        })
    }

    fn plain(q: &AttributedQuery<F>, drop: &dyn Fn(&BTreeSet<ElementId>) -> bool) -> Vec<F> {
        q.assertions
            .iter()
            .filter_map(|a| match a {
                Assertion::Prelude(h) | Assertion::Uncertain(h) | Assertion::NegatedGoal(h) => {
                    Some(h.clone())
                }
                Assertion::Hypothesis { owners, hypothesis } => {
                    (!drop(owners)).then(|| hypothesis.clone())
                }
            })
            .collect()
    }

    #[test]
    fn labels_are_injective_simple_symbols() {
        let ids = ["a", "a_", "a_5f", "a.b", "a/b", "é", "A", "x y"];
        let names: BTreeSet<String> = ids
            .iter()
            .map(|i| label_for(&e(i)).as_str().to_owned())
            .collect();
        assert_eq!(names.len(), ids.len());
        for n in &names {
            assert!(n.starts_with(LABEL_PREFIX));
            assert!(
                n[LABEL_PREFIX.len()..]
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "{n}"
            );
        }
        assert_eq!(label_for(&e("a.b")).as_str(), "cov%a_2eb");
    }

    #[test]
    fn one_label_per_owning_element_and_only_hypotheses_guarded() {
        let q = query(vec![
            Assertion::Prelude(F::var("p")),
            hyp(&["e1"], F::var("x")),
            hyp(&["e1"], F::var("y")),
            hyp(&["e2", "e1"], F::var("z")),
            hyp(&[], F::var("u")),
            Assertion::Uncertain(F::var("w")),
            Assertion::NegatedGoal(F::Not(Box::new(F::var("x")))),
        ]);
        let l = label_query(&q, &no_span);
        assert_eq!(l.map.labels.len(), 2);
        assert_eq!(l.map.labels[&e("e1")], label_for(&e("e1")));
        assert_eq!(l.declarations.len(), 2);
        assert!(l.map.unlabelable.is_empty());
        assert_eq!(l.map.unattributed_hypotheses, 2);
        assert!(l.diagnostics.is_empty());
        let guards: Vec<usize> = l.assertions.iter().map(|a| a.guard.len()).collect();
        assert_eq!(guards, [0, 1, 1, 2, 0, 0, 0]);
        assert_eq!(l.assertions.len(), q.assertions.len());
        assert_eq!(l.assertions[0].assertion, F::var("p"));
        assert_eq!(l.assertions[6].assertion, F::Not(Box::new(F::var("x"))));
    }

    #[test]
    fn unguardable_hypothesis_makes_its_owners_unlabelable() {
        let span = SourceSpan::new("src/lib.rs", 3, 1, 3, 9).unwrap();
        let s2 = span.clone();
        let spans = move |el: &ElementId| (el.as_str() == "e2").then(|| s2.clone());
        let q = query(vec![
            hyp(&["e1", "e2"], F::var("a")),
            hyp(&["e2", "e3"], F::Opaque(Box::new(F::var("b")))),
            hyp(&["e3"], F::var("c")),
            hyp(&["e2"], F::Opaque(Box::new(F::var("d")))),
            Assertion::NegatedGoal(F::False),
        ]);
        let l = label_query(&q, &spans);
        // e2 and e3 own the opaque Hypothesis; e1 stays labeled.
        assert_eq!(l.map.labels.keys().cloned().collect::<Vec<_>>(), [e("e1")]);
        assert_eq!(
            l.map.unlabelable.keys().cloned().collect::<Vec<_>>(),
            [e("e2"), e("e3")]
        );
        assert_eq!(l.map.unlabelable[&e("e2")], "opaque construct");
        assert!(l.map.is_well_formed());
        // The shared Hypothesis is guarded by e1 alone; e3's other
        // Hypothesis has no labeled owner and stays unguarded.
        assert_eq!(l.assertions[0].guard, [label_for(&e("e1"))]);
        assert!(l.assertions[1].guard.is_empty());
        assert!(l.assertions[2].guard.is_empty());
        assert_eq!(l.assertions[2].assertion, F::var("c"));
        assert_eq!(l.map.unattributed_hypotheses, 0);
        // One Diagnostic per unlabelable element, with its span.
        assert_eq!(l.diagnostics.len(), 2);
        assert_eq!(l.diagnostics[0].span(), Some(&span));
        assert!(l.diagnostics[0].message().contains("o1"));
        assert!(l.diagnostics[1].span().is_none());
        assert!(
            l.diagnostics
                .iter()
                .all(|d| d.kind() == DiagnosticKind::UnsupportedFeature)
        );
    }

    #[test]
    fn assume_false_guard_is_not_label() {
        let q = query(vec![
            hyp(&["e1"], F::False),
            Assertion::NegatedGoal(F::True),
        ]);
        let l = label_query(&q, &no_span);
        let g = &l.assertions[0].assertion;
        let lab = label_for(&e("e1")).as_str().to_owned();
        for v in [false, true] {
            let env = BTreeMap::from([(lab.clone(), v)]);
            assert_eq!(g.eval(&env), !v);
        }
    }

    /// Requirements 5.3 and 5.5 on a fixed query: all Labels enabled is the
    /// unlabeled query, and disabling a set of Labels is equisatisfiable with
    /// removing the Hypotheses of those elements.
    #[test]
    fn labeling_preserves_meaning_and_disabling_removes() {
        let q = query(vec![
            Assertion::Prelude(F::Or(vec![F::var("x"), F::var("y")])),
            hyp(&["e1"], F::Not(Box::new(F::var("x")))),
            hyp(&["e2"], F::Not(Box::new(F::var("y")))),
            hyp(&["e1", "e3"], F::var("z")),
            hyp(&["e3"], F::Not(Box::new(F::var("z")))),
            hyp(&[], F::Or(vec![F::var("x"), F::var("z")])),
            Assertion::NegatedGoal(F::True),
        ]);
        let l = label_query(&q, &no_span);
        let labeled: Vec<F> = l.assertions.iter().map(|a| a.assertion.clone()).collect();
        let all: Vec<ElementId> = l.map.labels.keys().cloned().collect();

        // Equivalence with every Label true, over all assignments.
        let mut vars = BTreeSet::new();
        labeled.iter().for_each(|f| f.vars(&mut vars));
        let vars: Vec<String> = vars.into_iter().collect();
        let unlabeled = plain(&q, &|_| false);
        for bits in 0u32..1 << vars.len() {
            let mut env: BTreeMap<String, bool> = vars
                .iter()
                .enumerate()
                .map(|(i, v)| (v.clone(), bits >> i & 1 == 1))
                .collect();
            for el in &all {
                env.insert(label_for(el).as_str().to_owned(), true);
            }
            assert_eq!(
                labeled.iter().all(|f| f.eval(&env)),
                unlabeled.iter().all(|f| f.eval(&env))
            );
        }

        // Every subset of disabled Labels.
        for mask in 0u32..1 << all.len() {
            let disabled: BTreeSet<ElementId> = all
                .iter()
                .enumerate()
                .filter(|(i, _)| mask >> i & 1 == 1)
                .map(|(_, el)| el.clone())
                .collect();
            let enabled: BTreeSet<String> = all
                .iter()
                .filter(|el| !disabled.contains(*el))
                .map(|el| label_for(el).as_str().to_owned())
                .collect();
            let removed = plain(&q, &|owners| owners.iter().any(|o| disabled.contains(o)));
            assert_eq!(
                sat(&labeled, &enabled),
                sat(&removed, &BTreeSet::new()),
                "disabled {disabled:?}"
            );
        }
    }

    #[test]
    fn labeling_is_deterministic() {
        let q = query(vec![
            hyp(&["b", "a"], F::var("x")),
            hyp(&["c"], F::Opaque(Box::new(F::True))),
            Assertion::NegatedGoal(F::False),
        ]);
        assert_eq!(label_query(&q, &no_span), label_query(&q, &no_span));
        let l = label_query(&q, &no_span);
        assert_eq!(
            l.assertions[0].guard,
            [label_for(&e("a")), label_for(&e("b"))]
        );
    }
}
