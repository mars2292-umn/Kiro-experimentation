//! G-status: realistic inputs of Obligation_Status assignment (task 9.2 to
//! 9.5; design, Testing Strategy).
//!
//! A [`StatusCase`] is an [`ObligationSet`] with G-oracle scripts, a
//! Shrinking_Pass mode and a Time_Budget. [`run_status_case`] runs each
//! obligation the way the Core_Analyzer does: an obligation whose owner is
//! subject to Requirement 11.7 runs no Check; every other one runs
//! [`run_initial_and_confirmation`] on the mock solver and, when both Checks
//! return unsat, [`run_shrinking_pass`] (disabled, or under one Time_Budget
//! on a simulated clock shared by the whole run, so Shrink_Checks are
//! stopped in flight or never started). The result is a [`StatusRun`] per
//! obligation, holding exactly what
//! [`assign_obligation_statuses`](verus_cov_core::obligation_status::assign_obligation_statuses)
//! takes.
//!
//! To reach every condition of Requirement 10.2 often:
//!
//! - most scripts are arbitrary, with an unsat Initial_Check (with a random
//!   core) and an unsat Confirmation_Check forced on most obligations, so
//!   Shrink_Checks see all six results, scripted `stopped` included;
//! - some scripts are truthful and unforced, so the analysis can be compared
//!   with the hidden model ([`StatusCase::forced`] tells which);
//! - Unattributed_Hypotheses and unsupported owners are more frequent than
//!   in G-obligation's defaults;
//! - some labeled elements are also made unlabelable in the same query
//!   ([`StatusCase::overlap`]), the case of Requirement 10.4 that
//!   [`HypothesisMap::is_well_formed`] excludes.
//!
//! ```
//! use proptest::strategy::{Strategy, ValueTree};
//! use proptest::test_runner::TestRunner;
//! use verus_cov_testkit::gen_status::{StatusParams, run_status_case, status_case};
//!
//! let mut runner = TestRunner::deterministic();
//! let case = status_case(StatusParams::default())
//!     .new_tree(&mut runner)
//!     .unwrap()
//!     .current();
//! for run in run_status_case(&case) {
//!     assert_eq!(run.unsupported, run.initial.is_none());
//! }
//! ```

use crate::gen_obligation::{ObligationParams, ObligationSet, obligation_set};
use crate::gen_oracle::{Oracle, OracleMode, OracleParams, oracle_for};
use crate::mock_solver::Scripted;
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;
use verus_cov_core::budget::{SimulatedClock, TIME_BUDGET_STOP_LATENCY, TimeBudget};
use verus_cov_core::checks::{
    CheckSettings, InitialChecks, NextStep, run_initial_and_confirmation,
};
use verus_cov_core::driver_api::HypothesisMap;
use verus_cov_core::obligation_status::{ObligationChecks, StatusInput};
use verus_cov_core::shrink::{ShrinkInput, ShrinkOutcome, Shrinking, run_shrinking_pass};
use verus_cov_core::solver_api::{LabelSet, QueryRef, SolverProvider};
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::ids::{CheckId, ElementId, ObligationId};
use verus_cov_model::status::{ObligationStatus, StatusReason};

/// Whether the Shrinking_Pass runs, and with what Time_Budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrinkMode {
    /// Shrinking disabled (Requirement 9.6).
    Disabled,
    /// Shrinking enabled with this Time_Budget, in milliseconds.
    Budget(u64),
}

/// Weights of [`status_case`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StatusParams {
    pub obligations: ObligationParams,
    /// The probability that the scripts are truthful and unforced.
    pub truthful_probability: f64,
    /// Arbitrary scripts: the probability that an obligation gets a forced
    /// unsat Initial_Check and Confirmation_Check.
    pub force_probability: f64,
    /// The probability that a labeled element is also unlabelable.
    pub overlap_probability: f64,
}

impl Default for StatusParams {
    fn default() -> Self {
        Self {
            obligations: ObligationParams {
                unattributed_probability: 0.3,
                unsupported_probability: 0.2,
                ..ObligationParams::default()
            },
            truthful_probability: 0.3,
            force_probability: 0.8,
            overlap_probability: 0.08,
        }
    }
}

/// One generated run.
#[derive(Debug, Clone)]
pub struct StatusCase {
    pub set: ObligationSet,
    pub oracle: Oracle,
    /// Whether the oracle's scripts were overwritten for some subsets: when
    /// false and the oracle is truthful, every scripted unsat is unsat in
    /// the model.
    pub forced: bool,
    pub mode: ShrinkMode,
    /// Labeled elements made unlabelable too, per obligation.
    pub overlap: BTreeMap<ObligationId, BTreeSet<ElementId>>,
    pub stop_latency: Duration,
    pub settings: CheckSettings,
}

/// One obligation after its Checks, as the Core_Analyzer would hold it.
#[derive(Debug, Clone)]
pub struct StatusRun {
    pub id: ObligationId,
    /// The obligation's attribution, with [`StatusCase::overlap`] applied.
    pub hypotheses: HypothesisMap,
    /// The owner is subject to Requirement 11.7: no Check ran.
    pub unsupported: bool,
    /// `None` exactly when `unsupported`.
    pub initial: Option<InitialChecks>,
    /// Set exactly when the Confirmation_Check returned unsat.
    pub shrink: Option<ShrinkOutcome>,
}

impl StatusRun {
    pub fn checks(&self) -> ObligationChecks<'_> {
        match &self.initial {
            None => ObligationChecks::Unsupported,
            Some(initial) => ObligationChecks::Ran {
                initial,
                shrink: self.shrink.as_ref(),
            },
        }
    }

    pub fn input(&self) -> StatusInput<'_> {
        StatusInput {
            obligation: &self.id,
            hypotheses: &self.hypotheses,
            checks: self.checks(),
        }
    }

    /// Every Check_Record of the obligation, in the order the Checks ran.
    pub fn records(&self) -> Vec<&CheckRecord> {
        self.initial
            .iter()
            .flat_map(|i| i.records.iter())
            .chain(self.shrink.iter().flat_map(|s| s.records.iter()))
            .collect()
    }
}

fn bits_of(labels: &LabelSet, bits: u32) -> LabelSet {
    labels
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, l)| l.clone())
        .collect()
}

/// Force an unsat Initial_Check with core `bits` and an unsat
/// Confirmation_Check on the obligations marked `true`.
fn force(oracle: &mut Oracle, set: &ObligationSet, forces: &[(bool, u32)]) -> bool {
    let mut any = false;
    for (case, &(on, bits)) in set.obligations.iter().zip(forces) {
        if !on {
            continue;
        }
        any = true;
        let all = case.labels();
        let core = bits_of(&all, bits);
        let s = oracle.scripts.get_mut(case.id()).expect("scripted");
        // The Confirmation_Check's entry first: when the core is every
        // Label, the Initial_Check's entry, with its core, must win.
        s.script = s
            .script
            .clone()
            .on(core.clone(), Scripted::unsat().resources(100))
            .on(all, Scripted::unsat().core(core).resources(100));
    }
    any
}

fn mode() -> impl Strategy<Value = ShrinkMode> {
    prop_oneof![
        2 => Just(ShrinkMode::Disabled),
        1 => Just(ShrinkMode::Budget(0)),
        3 => (1u64..400).prop_map(ShrinkMode::Budget),
        6 => Just(ShrinkMode::Budget(1 << 40)),
    ]
}

/// The labeled elements of each obligation that are also unlabelable.
fn overlap(
    set: &ObligationSet,
    p: f64,
) -> impl Strategy<Value = BTreeMap<ObligationId, BTreeSet<ElementId>>> + use<> {
    let parts: Vec<_> = set
        .obligations
        .iter()
        .map(|o| {
            let labeled: Vec<ElementId> = o.hypotheses.labels.keys().cloned().collect();
            let n = labeled.len();
            (
                Just(o.id().clone()),
                prop::collection::vec(prop::bool::weighted(p), n).prop_map(move |picks| {
                    labeled
                        .iter()
                        .zip(picks)
                        .filter(|(_, on)| *on)
                        .map(|(e, _)| e.clone())
                        .collect::<BTreeSet<_>>()
                }),
            )
        })
        .collect();
    parts.prop_map(|v| v.into_iter().filter(|(_, s)| !s.is_empty()).collect())
}

/// A [`StatusCase`] (G-status).
pub fn status_case(params: StatusParams) -> impl Strategy<Value = StatusCase> {
    (
        obligation_set(params.obligations),
        prop::bool::weighted(params.truthful_probability),
        mode(),
        0u64..=TIME_BUDGET_STOP_LATENCY.as_millis() as u64,
        any::<u32>(),
        1.0f64..4.0,
    )
        .prop_flat_map(move |(set, truthful, mode, latency_ms, seed, cost)| {
            let n = set.obligations.len();
            let oracle_params = OracleParams {
                max_duration_ms: 150,
                ..if truthful {
                    OracleParams::truthful()
                } else {
                    OracleParams::arbitrary()
                }
            };
            let forces = prop::collection::vec(
                (
                    prop::bool::weighted(if truthful {
                        0.0
                    } else {
                        params.force_probability
                    }),
                    any::<u32>(),
                ),
                n,
            );
            (
                Just(set.clone()),
                oracle_for(&set, oracle_params),
                forces,
                overlap(&set, params.overlap_probability),
            )
                .prop_map(move |(set, mut oracle, forces, overlap)| {
                    let forced = force(&mut oracle, &set, &forces);
                    debug_assert!(oracle.mode == OracleMode::Arbitrary || !forced);
                    StatusCase {
                        set,
                        oracle,
                        forced,
                        mode,
                        overlap,
                        stop_latency: Duration::from_millis(latency_ms),
                        settings: CheckSettings {
                            seed,
                            cost_multiplier: cost,
                        },
                    }
                })
        })
}

/// Run every obligation of `case` as the Core_Analyzer does, in order, under
/// one Time_Budget.
///
/// # Panics
///
/// If the Shrinking_Pass reports an invariant violation (Properties 19 and
/// 20 cover those).
pub fn run_status_case(case: &StatusCase) -> Vec<StatusRun> {
    let clock = SimulatedClock::new();
    let mut solver = case.oracle.solver();
    solver.with_clock(clock.clone());
    solver.stop_latency(case.stop_latency);
    let limit = match case.mode {
        ShrinkMode::Budget(ms) => Duration::from_millis(ms),
        ShrinkMode::Disabled => Duration::ZERO,
    };
    let mut budget = TimeBudget::new(limit, Arc::new(clock.clone()));
    let spans = case.set.spans();
    let element_span = |e: &ElementId| spans.get(e).cloned().flatten();

    let mut runs = Vec::with_capacity(case.set.obligations.len());
    for o in &case.set.obligations {
        let id = o.id().clone();
        let mut hypotheses = o.hypotheses.clone();
        for e in case.overlap.get(&id).into_iter().flatten() {
            hypotheses
                .unlabelable
                .insert(e.clone(), "an overlapping construct".into());
        }
        if case.set.is_unsupported(o) {
            runs.push(StatusRun {
                id,
                hypotheses,
                unsupported: true,
                initial: None,
                shrink: None,
            });
            continue;
        }
        let mut session = solver
            .open(QueryRef::Obligation(&id))
            .expect("every obligation is scripted");
        let initial = run_initial_and_confirmation(
            &mut *session,
            &id,
            &hypotheses,
            o.normal_rlimit,
            &case.settings,
        );
        let shrink = match &initial.next {
            NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } => {
                let shrinking = match case.mode {
                    ShrinkMode::Disabled => Shrinking::Disabled,
                    ShrinkMode::Budget(_) => Shrinking::Enabled {
                        budget: &mut budget,
                    },
                };
                Some(
                    run_shrinking_pass(
                        &mut *session,
                        &ShrinkInput {
                            obligation: &id,
                            initial_core,
                            baseline_cost: *baseline_cost,
                            confirmation_check,
                            hypotheses: &hypotheses,
                            element_span: &element_span,
                            settings: &case.settings,
                            unconfirmed_core: None,
                        },
                        shrinking,
                    )
                    .expect("the Shrinking_Pass keeps its invariants"),
                )
            }
            NextStep::Divergence | NextStep::CoreNotConfirmed => None,
        };
        runs.push(StatusRun {
            id,
            hypotheses,
            unsupported: false,
            initial: Some(initial),
            shrink,
        });
    }
    runs
}

// ---------------------------------------------------------------------------
// The reference reading of Requirement 10.2 to 10.9
// ---------------------------------------------------------------------------

/// Which condition of Requirement 10.2 decided a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Branch {
    /// (a) unsupported owner.
    A,
    /// (b) unlabelable element.
    B,
    /// (b) for an element that also has a Label.
    BOverlap,
    /// (c) Initial_Check not unsat.
    C,
    /// (d) Confirmation_Check not unsat.
    D,
    /// (e) Label outside the Initial_Core.
    E,
    /// (f) shrinking disabled.
    F,
    /// (g) with the Shrink_Check's result.
    G(CheckResult),
    /// (h) the budget ran out before the Shrink_Check started.
    HNotStarted,
    /// (h) the Shrink_Check was stopped.
    HStopped,
}

/// The status, supporting Check_Record and deciding condition the
/// requirements give one element, and whether criterion 5 replaced it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected {
    pub status: ObligationStatus,
    pub supporting_check: Option<CheckId>,
    pub branch: Branch,
    pub replaced: bool,
}

/// The Obligation_Statuses Requirement 10 gives `run`, read from its
/// Check_Records, the attribution and the Shrinking_Pass mode only (never
/// from the analysis' own summaries such as `NextStep` or `LabelShrink`).
///
/// The Initial_Core is the Confirmation_Check's enabled set (Requirement
/// 7.4); the Shrink_Check that disabled an Initial_Core element is the first
/// Shrink_Check record whose enabled set excludes it, since the element
/// stays enabled until its own Shrink_Check.
pub fn reference_statuses(mode: ShrinkMode, run: &StatusRun) -> BTreeMap<ElementId, Expected> {
    let records = run.records();
    let of_kind = |k: CheckKind| records.iter().copied().filter(move |r| r.kind == k);
    let initial = of_kind(CheckKind::Initial).next();
    let confirmation = of_kind(CheckKind::Confirmation).next();
    let shrinks: Vec<&CheckRecord> = of_kind(CheckKind::Shrink).collect();
    let assumed = |reason| ObligationStatus::Assumed { reason };

    let elements: BTreeSet<&ElementId> = run
        .hypotheses
        .labels
        .keys()
        .chain(run.hypotheses.unlabelable.keys())
        .collect();
    let mut out = BTreeMap::new();
    for e in elements {
        let (status, check, branch) = if run.unsupported {
            (assumed(StatusReason::UnsupportedFeature), None, Branch::A)
        } else if run.hypotheses.unlabelable.contains_key(e) {
            let b = if run.hypotheses.labels.contains_key(e) {
                Branch::BOverlap
            } else {
                Branch::B
            };
            (assumed(StatusReason::Unlabelable), None, b)
        } else {
            let initial = initial.expect("a supported obligation ran its Initial_Check");
            if initial.result != CheckResult::Unsat {
                (
                    assumed(StatusReason::InstrumentationDivergence),
                    Some(initial.id.clone()),
                    Branch::C,
                )
            } else {
                let conf = confirmation.expect("an unsat Initial_Check is confirmed");
                if conf.result != CheckResult::Unsat {
                    (
                        assumed(StatusReason::CoreNotConfirmed),
                        Some(conf.id.clone()),
                        Branch::D,
                    )
                } else if !conf.enabled_labels.contains(e) {
                    (ObligationStatus::Unused, Some(conf.id.clone()), Branch::E)
                } else if mode == ShrinkMode::Disabled {
                    (assumed(StatusReason::ShrinkingDisabled), None, Branch::F)
                } else {
                    match shrinks.iter().find(|r| !r.enabled_labels.contains(e)) {
                        None => (
                            assumed(StatusReason::BudgetExhausted),
                            None,
                            Branch::HNotStarted,
                        ),
                        Some(r) if r.result == CheckResult::Stopped => (
                            assumed(StatusReason::BudgetExhausted),
                            None,
                            Branch::HStopped,
                        ),
                        Some(r) => {
                            let status = match r.result {
                                CheckResult::Unsat => ObligationStatus::Redundant,
                                CheckResult::Sat | CheckResult::Incomplete => {
                                    ObligationStatus::Necessary
                                }
                                CheckResult::Unknown => assumed(StatusReason::Unknown),
                                CheckResult::ResourceLimitExceeded => {
                                    assumed(StatusReason::ResourceLimitExceeded)
                                }
                                CheckResult::SolverError => assumed(StatusReason::SolverError),
                                CheckResult::Stopped => unreachable!("matched above"),
                            };
                            (status, Some(r.id.clone()), Branch::G(r.result))
                        }
                    }
                }
            }
        };
        let not_covered = matches!(
            status,
            ObligationStatus::Redundant | ObligationStatus::Unused
        );
        let replaced = not_covered && run.hypotheses.unattributed_hypotheses > 0;
        out.insert(
            e.clone(),
            Expected {
                status: if replaced {
                    assumed(StatusReason::UnattributedHypothesis)
                } else {
                    status
                },
                supporting_check: check,
                branch,
                replaced,
            },
        );
    }
    out
}
