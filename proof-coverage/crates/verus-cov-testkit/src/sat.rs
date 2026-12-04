//! Propositional formulas and a brute-force truth-table satisfiability
//! checker, for the labeling property tests (task 6.3, Property 12).
//!
//! [`Formula`] implements the Labeler's `HypothesisRepr`, so the real
//! Labeler guards it; [`Formula::Opaque`] stands for a construct that a
//! representation cannot guard (Requirement 5.6). Satisfiability is decided
//! by enumerating every assignment of the variables, which is exact and
//! fast for the handful of variables the generators produce.

use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::labeler::HypothesisRepr;
use verus_cov_core::solver_api::Label;

/// The most variables [`satisfiable`] and [`equivalent`] enumerate: 2^20
/// assignments.
pub const MAX_VARIABLES: usize = 20;

/// A propositional formula.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Formula {
    True,
    False,
    Var(String),
    Not(Box<Formula>),
    And(Vec<Formula>),
    Or(Vec<Formula>),
    Implies(Box<Formula>, Box<Formula>),
    /// Means its operand, but cannot be guarded.
    Opaque(Box<Formula>),
}

impl Formula {
    pub fn var(name: impl Into<String>) -> Self {
        Formula::Var(name.into())
    }

    pub fn negate(f: Formula) -> Self {
        Formula::Not(Box::new(f))
    }

    pub fn implies(a: Formula, b: Formula) -> Self {
        Formula::Implies(Box::new(a), Box::new(b))
    }

    /// The value under `env`.
    ///
    /// # Panics
    /// If a variable of the formula is not in `env`.
    pub fn eval(&self, env: &BTreeMap<String, bool>) -> bool {
        match self {
            Formula::True => true,
            Formula::False => false,
            Formula::Var(v) => *env
                .get(v)
                .unwrap_or_else(|| panic!("variable {v} has no value")),
            Formula::Not(f) => !f.eval(env),
            Formula::And(fs) => fs.iter().all(|f| f.eval(env)),
            Formula::Or(fs) => fs.iter().any(|f| f.eval(env)),
            Formula::Implies(a, b) => !a.eval(env) || b.eval(env),
            Formula::Opaque(f) => f.eval(env),
        }
    }

    /// Adds the variables of the formula to `out`.
    pub fn vars_into(&self, out: &mut BTreeSet<String>) {
        match self {
            Formula::True | Formula::False => {}
            Formula::Var(v) => {
                out.insert(v.clone());
            }
            Formula::Not(f) | Formula::Opaque(f) => f.vars_into(out),
            Formula::And(fs) | Formula::Or(fs) => fs.iter().for_each(|f| f.vars_into(out)),
            Formula::Implies(a, b) => {
                a.vars_into(out);
                b.vars_into(out);
            }
        }
    }

    /// Whether an [`Formula::Opaque`] occurs anywhere in the formula.
    pub fn is_opaque(&self) -> bool {
        match self {
            Formula::Opaque(_) => true,
            Formula::True | Formula::False | Formula::Var(_) => false,
            Formula::Not(f) => f.is_opaque(),
            Formula::And(fs) | Formula::Or(fs) => fs.iter().any(Formula::is_opaque),
            Formula::Implies(a, b) => a.is_opaque() || b.is_opaque(),
        }
    }
}

impl HypothesisRepr for Formula {
    /// `(=> (and L1 .. Ln) self)`, with each Label a variable of its name;
    /// refused for a formula that contains an opaque construct.
    fn guard(&self, labels: &[Label]) -> Result<Self, String> {
        if self.is_opaque() {
            return Err("opaque construct".to_owned());
        }
        let guard = Formula::And(labels.iter().map(|l| Formula::var(l.as_str())).collect());
        Ok(Formula::implies(guard, self.clone()))
    }
}

/// The variables of `formulas` that `fixed` does not assign.
fn free_vars(formulas: &[&[Formula]], fixed: &BTreeMap<String, bool>) -> Vec<String> {
    let mut vars = BTreeSet::new();
    for fs in formulas {
        fs.iter().for_each(|f| f.vars_into(&mut vars));
    }
    let vars: Vec<String> = vars
        .into_iter()
        .filter(|v| !fixed.contains_key(v))
        .collect();
    assert!(
        vars.len() <= MAX_VARIABLES,
        "{} variables are too many to enumerate",
        vars.len()
    );
    vars
}

/// Every assignment of `vars`, each extended by `fixed`.
fn assignments<'a>(
    vars: &'a [String],
    fixed: &'a BTreeMap<String, bool>,
) -> impl Iterator<Item = BTreeMap<String, bool>> + 'a {
    (0u64..1 << vars.len()).map(move |bits| {
        let mut env = fixed.clone();
        for (i, v) in vars.iter().enumerate() {
            env.insert(v.clone(), bits >> i & 1 == 1);
        }
        env
    })
}

/// Whether the conjunction of `formulas` holds under some assignment that
/// agrees with `fixed`; the other variables are free.
pub fn satisfiable(formulas: &[Formula], fixed: &BTreeMap<String, bool>) -> bool {
    let vars = free_vars(&[formulas], fixed);
    assignments(&vars, fixed).any(|env| formulas.iter().all(|f| f.eval(&env)))
}

/// Whether the conjunctions of `a` and of `b` have the same value under
/// every assignment that agrees with `fixed`.
pub fn equivalent(a: &[Formula], b: &[Formula], fixed: &BTreeMap<String, bool>) -> bool {
    let vars = free_vars(&[a, b], fixed);
    assignments(&vars, fixed)
        .all(|env| a.iter().all(|f| f.eval(&env)) == b.iter().all(|f| f.eval(&env)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x(n: &str) -> Formula {
        Formula::var(n)
    }

    #[test]
    fn truth_tables() {
        let none = BTreeMap::new();
        assert!(satisfiable(&[], &none));
        assert!(satisfiable(&[x("a"), Formula::negate(x("b"))], &none));
        assert!(!satisfiable(&[x("a"), Formula::negate(x("a"))], &none));
        assert!(!satisfiable(&[Formula::False], &none));
        let a_false = BTreeMap::from([("a".to_owned(), false)]);
        assert!(!satisfiable(&[x("a")], &a_false));
        assert!(satisfiable(
            &[Formula::implies(x("a"), Formula::False)],
            &a_false
        ));
        // De Morgan, and a non-equivalence.
        let l = [Formula::negate(Formula::And(vec![x("a"), x("b")]))];
        let r = [Formula::Or(vec![
            Formula::negate(x("a")),
            Formula::negate(x("b")),
        ])];
        assert!(equivalent(&l, &r, &none));
        assert!(!equivalent(&l, &[Formula::negate(x("a"))], &none));
        // Equivalent once `b` is fixed true.
        let b_true = BTreeMap::from([("b".to_owned(), true)]);
        assert!(equivalent(&l, &[Formula::negate(x("a"))], &b_true));
        // Opaque means its operand.
        assert!(equivalent(
            &[Formula::Opaque(Box::new(x("a")))],
            &[x("a")],
            &none
        ));
    }

    #[test]
    fn guard_is_the_label_conjunction_implication_and_refuses_opaque() {
        let h = Formula::Or(vec![x("a"), Formula::Opaque(Box::new(x("b")))]);
        assert_eq!(h.guard(&[Label::new("L")]), Err("opaque construct".into()));
        let g = x("a").guard(&[Label::new("L1"), Label::new("L2")]).unwrap();
        for (l1, l2, a) in [
            (true, true, false),
            (true, false, false),
            (false, true, true),
        ] {
            let env = BTreeMap::from([
                ("L1".to_owned(), l1),
                ("L2".to_owned(), l2),
                ("a".to_owned(), a),
            ]);
            assert_eq!(g.eval(&env), !(l1 && l2) || a);
        }
    }
}
