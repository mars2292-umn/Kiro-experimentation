//! G-oracle: scripted solvers for the Core_Analyzer's tests (task 5.3;
//! design, Testing Strategy).
//!
//! Each query gets a [`SessionScript`] (see [`crate::mock_solver`]) that
//! names an outcome for every subset of its Labels, so a Check's result
//! depends only on the enabled Labels, as with a deterministic solver. Two
//! modes:
//!
//! - **Truthful** ([`OracleMode::Truthful`]): a hidden [`UnsatModel`]
//!   decides which enabled sets are really unsat. It is monotone: a superset
//!   of an unsat set is unsat. Every scripted unsat is true in the model and
//!   every scripted sat is false in it; the other results (unknown,
//!   resource_limit_exceeded, solver_error, stopped) are noise that says
//!   nothing. Every unsat core is a subset of the enabled Labels and is
//!   itself unsat in the model. The soundness properties (19, 20, 24, 25,
//!   27, 28) compare what the analysis claims with the model: a Label set
//!   the analysis treats as proving the goal must be unsat in it.
//! - **Arbitrary** ([`OracleMode::Arbitrary`]): any of the six results for
//!   any subset, with cores that are any subset of the enabled Labels. The
//!   transition properties (16, 17, 21, 22, 23) hold for all scripts.
//!
//! Resources and durations are scripted per subset too, so a computed
//! Resource_Limit can turn a scripted outcome into resource_limit_exceeded
//! (the mock does this as Z3 does) and the Time_Budget can stop a Check
//! when the mock runs on a simulated clock (Property 21).
//!
//! ```
//! use proptest::strategy::{Strategy, ValueTree};
//! use proptest::test_runner::TestRunner;
//! use verus_cov_core::solver_api::{QueryRef, SolverProvider};
//! use verus_cov_testkit::gen_obligation::ObligationParams;
//! use verus_cov_testkit::gen_oracle::{OracleParams, obligations_with_oracle};
//!
//! let mut runner = TestRunner::deterministic();
//! let (set, oracle) = obligations_with_oracle(ObligationParams::single(), OracleParams::truthful())
//!     .new_tree(&mut runner)
//!     .unwrap()
//!     .current();
//! let case = &set.obligations[0];
//! let mut solver = oracle.solver();
//! let mut session = solver.open(QueryRef::Obligation(case.id())).unwrap();
//! let initial = session.initial_check(None, 0);
//! let model = oracle.model(case.id()).unwrap();
//! if initial.result.is_unsat() {
//!     assert!(model.is_unsat(initial.core.as_ref().unwrap()));
//! }
//! ```

use crate::gen_obligation::{ObligationParams, ObligationSet, obligation_set};
use crate::mock_solver::{MockSolver, QueryKey, Scripted, SessionScript};
use proptest::prelude::*;
use proptest::sample::subsequence;
use std::collections::BTreeMap;
use std::time::Duration;
use verus_cov_core::solver_api::{Label, LabelSet};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::ObligationId;

/// Every result a scripted Check can return.
pub const ALL_RESULTS: [CheckResult; 7] = [
    CheckResult::Unsat,
    CheckResult::Sat,
    CheckResult::Unknown,
    CheckResult::Incomplete,
    CheckResult::ResourceLimitExceeded,
    CheckResult::SolverError,
    CheckResult::Stopped,
];

/// The results that say nothing about satisfiability. Incomplete is among
/// them: Z3 may give up on a query whether or not it is satisfiable.
pub const NOISE_RESULTS: [CheckResult; 5] = [
    CheckResult::Unknown,
    CheckResult::Incomplete,
    CheckResult::ResourceLimitExceeded,
    CheckResult::SolverError,
    CheckResult::Stopped,
];

/// Which sets of Labels are really unsat: exactly the supersets of one of
/// `minimal` (an antichain; possibly the empty set, when the goal holds
/// without any labeled Hypothesis, or no set at all, when even every Label
/// enabled is sat).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsatModel {
    pub labels: LabelSet,
    pub minimal: Vec<LabelSet>,
}

impl UnsatModel {
    /// Whether `enabled` is unsat: it contains a minimal unsat set.
    pub fn is_unsat(&self, enabled: &LabelSet) -> bool {
        self.witness(enabled).is_some()
    }

    /// A minimal unsat set inside `enabled`, if any.
    pub fn witness(&self, enabled: &LabelSet) -> Option<&LabelSet> {
        self.minimal.iter().find(|m| m.is_subset(enabled))
    }
}

/// How scripts relate to the truth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OracleMode {
    Truthful,
    Arbitrary,
}

/// Weights and ranges of the scripts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OracleParams {
    pub mode: OracleMode,
    /// Truthful mode: the probability that a subset's outcome is noise.
    pub noise_probability: f64,
    /// Truthful mode: the probability that the model has no unsat set, so
    /// the Initial_Check is sat (an Instrumentation_Divergence).
    pub divergence_probability: f64,
    /// Scripted resources lie in `1..=max_resources`.
    pub max_resources: u64,
    /// Scripted durations lie in `0..=max_duration_ms` milliseconds.
    pub max_duration_ms: u64,
}

impl OracleParams {
    pub fn truthful() -> Self {
        Self {
            mode: OracleMode::Truthful,
            noise_probability: 0.15,
            divergence_probability: 0.05,
            max_resources: 1_000,
            max_duration_ms: 50,
        }
    }

    pub fn arbitrary() -> Self {
        Self {
            mode: OracleMode::Arbitrary,
            ..Self::truthful()
        }
    }
}

/// The script of one query, with its model in truthful mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleScript {
    pub model: Option<UnsatModel>,
    /// Names an outcome for every subset of `script.labels`.
    pub script: SessionScript,
}

/// The scripts of every obligation of an [`ObligationSet`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oracle {
    pub mode: OracleMode,
    pub scripts: BTreeMap<ObligationId, OracleScript>,
}

impl Oracle {
    /// A fresh [`MockSolver`] with every script; its call log starts empty.
    pub fn solver(&self) -> MockSolver {
        let mut solver = MockSolver::new();
        for (id, s) in &self.scripts {
            solver.script(QueryKey::Obligation(id.clone()), s.script.clone());
        }
        solver
    }

    /// The hidden model of an obligation (truthful mode only).
    pub fn model(&self, obligation: &ObligationId) -> Option<&UnsatModel> {
        self.scripts.get(obligation)?.model.as_ref()
    }

    /// The scripted outcome of a Check of `obligation` with `enabled`.
    pub fn outcome(&self, obligation: &ObligationId, enabled: &LabelSet) -> Option<&Scripted> {
        let s = &self.scripts.get(obligation)?.script;
        Some(s.outcomes.get(enabled).unwrap_or(&s.fallback))
    }
}

/// Every subset of `labels`, in a fixed order.
pub fn subsets(labels: &LabelSet) -> Vec<LabelSet> {
    let v: Vec<&Label> = labels.iter().collect();
    assert!(v.len() <= 16, "too many Labels to enumerate");
    (0u32..1 << v.len())
        .map(|bits| {
            v.iter()
                .enumerate()
                .filter(|(i, _)| bits & (1 << i) != 0)
                .map(|(_, l)| (*l).clone())
                .collect()
        })
        .collect()
}

/// A hidden model over `labels`: up to three minimal unsat sets reduced to
/// an antichain, or none with `divergence_probability`.
pub fn unsat_model(labels: LabelSet, params: OracleParams) -> impl Strategy<Value = UnsatModel> {
    let all: Vec<Label> = labels.iter().cloned().collect();
    let n = all.len();
    let sets = prop::collection::vec(subsequence(all, 0..=n), 1..=3);
    (prop::bool::weighted(params.divergence_probability), sets).prop_map(move |(diverge, sets)| {
        let mut minimal: Vec<LabelSet> = Vec::new();
        if !diverge {
            let mut sets: Vec<LabelSet> =
                sets.into_iter().map(|s| s.into_iter().collect()).collect();
            sets.sort_by_key(LabelSet::len);
            for s in sets {
                if !minimal.iter().any(|m| m.is_subset(&s)) {
                    minimal.push(s);
                }
            }
        }
        UnsatModel {
            labels: labels.clone(),
            minimal,
        }
    })
}

/// The random parts of one subset's outcome.
#[derive(Debug, Clone)]
struct OutcomeSeed {
    noise: bool,
    result: CheckResult,
    /// Which enabled Labels join the core (bit i: the i-th enabled Label).
    core_bits: u32,
    resources: u64,
    duration_ms: u64,
}

fn outcome_seed(params: OracleParams) -> impl Strategy<Value = OutcomeSeed> {
    (
        prop::bool::weighted(params.noise_probability),
        match params.mode {
            OracleMode::Truthful => prop::sample::select(NOISE_RESULTS.to_vec()),
            OracleMode::Arbitrary => prop::sample::select(ALL_RESULTS.to_vec()),
        },
        any::<u32>(),
        1..=params.max_resources.max(1),
        0..=params.max_duration_ms,
    )
        .prop_map(
            |(noise, result, core_bits, resources, duration_ms)| OutcomeSeed {
                noise,
                result,
                core_bits,
                resources,
                duration_ms,
            },
        )
}

fn pick(set: &LabelSet, bits: u32) -> LabelSet {
    set.iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << (i % 32)) != 0)
        .map(|(_, l)| l.clone())
        .collect()
}

fn build_outcome(
    mode: OracleMode,
    model: Option<&UnsatModel>,
    enabled: &LabelSet,
    seed: &OutcomeSeed,
) -> Scripted {
    let mut s = match mode {
        OracleMode::Truthful => {
            let model = model.expect("truthful mode has a model");
            if seed.noise {
                Scripted::new(seed.result)
            } else if let Some(w) = model.witness(enabled) {
                // A core that holds a minimal unsat set: unsat in the model.
                let core: LabelSet = w.union(&pick(enabled, seed.core_bits)).cloned().collect();
                Scripted::unsat().core(core)
            } else {
                Scripted::sat()
            }
        }
        OracleMode::Arbitrary => {
            let s = Scripted::new(seed.result);
            if seed.result == CheckResult::Unsat {
                s.core(pick(enabled, seed.core_bits))
            } else {
                s
            }
        }
    };
    s = s
        .resources(seed.resources)
        .duration(Duration::from_millis(seed.duration_ms));
    s
}

/// A script naming an outcome for every subset of `labels`.
pub fn oracle_script(
    labels: LabelSet,
    params: OracleParams,
) -> impl Strategy<Value = OracleScript> {
    let n_subsets = 1usize << labels.len().min(16);
    let model = match params.mode {
        OracleMode::Truthful => unsat_model(labels.clone(), params).prop_map(Some).boxed(),
        OracleMode::Arbitrary => Just(None).boxed(),
    };
    (
        model,
        prop::collection::vec(outcome_seed(params), n_subsets),
    )
        .prop_map(move |(model, seeds)| {
            let mut script = SessionScript::new(labels.clone());
            for (enabled, seed) in subsets(&labels).into_iter().zip(&seeds) {
                let outcome = build_outcome(params.mode, model.as_ref(), &enabled, seed);
                script = script.on(enabled, outcome);
            }
            // Every subset is named; the fallback is never used.
            script = script.otherwise(Scripted::solver_error());
            OracleScript { model, script }
        })
}

/// Scripts for every obligation of `set`.
pub fn oracle_for(
    set: &ObligationSet,
    params: OracleParams,
) -> impl Strategy<Value = Oracle> + use<> {
    let parts: Vec<_> = set
        .obligations
        .iter()
        .map(|o| (Just(o.id().clone()), oracle_script(o.labels(), params)))
        .collect();
    parts.prop_map(move |scripts| Oracle {
        mode: params.mode,
        scripts: scripts.into_iter().collect(),
    })
}

/// An [`ObligationSet`] and an [`Oracle`] for it.
pub fn obligations_with_oracle(
    obligations: ObligationParams,
    oracle: OracleParams,
) -> impl Strategy<Value = (ObligationSet, Oracle)> {
    obligation_set(obligations).prop_flat_map(move |set| {
        let o = oracle_for(&set, oracle);
        (Just(set), o)
    })
}

/// The invariants of a truthful script, or the first one that fails:
/// monotone model, every subset named, unsat only where the model is unsat,
/// sat only where it is sat, and cores inside the enabled Labels and unsat
/// in the model.
pub fn truthful_script_is_consistent(s: &OracleScript) -> Result<(), String> {
    let model = s.model.as_ref().ok_or("no model")?;
    let all = subsets(&s.script.labels);
    for a in &all {
        for b in &all {
            if a.is_subset(b) && model.is_unsat(a) && !model.is_unsat(b) {
                return Err(format!("model not monotone: {a:?} unsat, {b:?} sat"));
            }
        }
        let o = s
            .script
            .outcomes
            .get(a)
            .ok_or_else(|| format!("{a:?} not scripted"))?;
        match o.result {
            CheckResult::Unsat => {
                if !model.is_unsat(a) {
                    return Err(format!("{a:?} scripted unsat but sat in the model"));
                }
                let core = o.core.as_ref().ok_or("unsat without core")?;
                if !core.is_subset(a) || !model.is_unsat(core) {
                    return Err(format!("bad core {core:?} for {a:?}"));
                }
            }
            CheckResult::Sat if model.is_unsat(a) => {
                return Err(format!("{a:?} scripted sat but unsat in the model"));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gen_obligation::ObligationParams;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    use std::collections::BTreeSet;
    use verus_cov_core::solver_api::{QueryRef, SolverProvider};

    fn sample(params: OracleParams, n: usize) -> Vec<(ObligationSet, Oracle)> {
        let mut runner = TestRunner::deterministic();
        let strategy = obligations_with_oracle(ObligationParams::default(), params);
        (0..n)
            .map(|_| strategy.new_tree(&mut runner).unwrap().current())
            .collect()
    }

    #[test]
    fn truthful_scripts_are_consistent_and_cover_every_result() {
        let mut results = BTreeSet::new();
        let mut seen = BTreeSet::new();
        for (set, oracle) in sample(OracleParams::truthful(), 200) {
            assert_eq!(oracle.scripts.len(), set.obligations.len());
            for (id, s) in &oracle.scripts {
                truthful_script_is_consistent(s).unwrap_or_else(|e| panic!("{id:?}: {e}"));
                let model = s.model.as_ref().unwrap();
                if model.minimal.is_empty() {
                    seen.insert("divergent model");
                }
                if model.minimal.iter().any(LabelSet::is_empty) {
                    seen.insert("unsat with nothing enabled");
                }
                if model.minimal.len() > 1 {
                    seen.insert("several minimal sets");
                }
                for (enabled, o) in &s.script.outcomes {
                    results.insert(o.result);
                    if let Some(core) = &o.core
                        && core != enabled
                        && o.result.is_unsat()
                    {
                        seen.insert("core smaller than enabled");
                    }
                }
            }
        }
        assert_eq!(results, ALL_RESULTS.into_iter().collect(), "every result");
        for case in [
            "divergent model",
            "unsat with nothing enabled",
            "several minimal sets",
            "core smaller than enabled",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }

    #[test]
    fn arbitrary_scripts_cover_every_result_with_cores_inside_enabled() {
        let mut results = BTreeSet::new();
        for (_, oracle) in sample(OracleParams::arbitrary(), 100) {
            for s in oracle.scripts.values() {
                assert!(s.model.is_none());
                assert_eq!(s.script.outcomes.len(), 1 << s.script.labels.len());
                for (enabled, o) in &s.script.outcomes {
                    results.insert(o.result);
                    if let Some(core) = &o.core {
                        assert!(core.is_subset(enabled));
                    }
                }
            }
        }
        assert_eq!(results, ALL_RESULTS.into_iter().collect(), "every result");
    }

    #[test]
    fn the_mock_solver_returns_the_scripted_outcomes() {
        for (set, oracle) in sample(OracleParams::truthful(), 50) {
            let mut solver = oracle.solver();
            for case in &set.obligations {
                let mut session = solver.open(QueryRef::Obligation(case.id())).unwrap();
                let all = case.labels();
                let initial = session.initial_check(None, 3);
                let scripted = oracle.outcome(case.id(), &all).unwrap();
                assert_eq!(initial.result, scripted.result);
                if initial.result.is_unsat() {
                    let core = initial.core.unwrap();
                    assert!(core.is_subset(&all));
                    assert!(oracle.model(case.id()).unwrap().is_unsat(&core));
                }
                for enabled in subsets(&all) {
                    let c = session.check_with_labels(&enabled, None, 3);
                    assert_eq!(
                        c.result,
                        oracle.outcome(case.id(), &enabled).unwrap().result
                    );
                    assert_eq!(c.core, None, "no core unasked");
                }
            }
            assert_eq!(solver.opened().len(), set.obligations.len());
        }
    }

    #[test]
    fn a_limit_below_the_scripted_resources_exceeds_it() {
        let labels: LabelSet = ["a", "b"].into_iter().map(Label::new).collect();
        let mut runner = TestRunner::deterministic();
        let s = oracle_script(labels.clone(), OracleParams::truthful())
            .new_tree(&mut runner)
            .unwrap()
            .current();
        let mut solver = MockSolver::new();
        let id = ObligationId::new("o");
        solver.script(QueryKey::Obligation(id.clone()), s.script.clone());
        let mut session = solver.open(QueryRef::Obligation(&id)).unwrap();
        let scripted = &s.script.outcomes[&labels];
        if scripted.result != CheckResult::Stopped && scripted.resources > 1 {
            let c = session.initial_check(Some(scripted.resources - 1), 0);
            assert_eq!(c.result, CheckResult::ResourceLimitExceeded);
        }
    }
}
