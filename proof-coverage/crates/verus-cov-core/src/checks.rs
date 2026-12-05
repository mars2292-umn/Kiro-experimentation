//! The Initial_Check and the Confirmation_Check of one Proof_Obligation
//! (task 7.3; Requirements 7.1 to 7.10; design, Core Algorithms,
//! "Per-obligation analysis").
//!
//! [`run_initial_and_confirmation`] runs the Initial_Check and, when it is
//! unsat, the Confirmation_Check, and returns their Check_Records, the
//! obligation fields they determine, and what the caller does next
//! ([`NextStep`]). It does not assign Obligation_Statuses: the caller gives
//! the reasons of Requirements 7.5 and 7.6 from [`NextStep`]. These Checks do
//! not use the Time_Budget (Requirement 7.10): they run whether or not it is
//! exhausted, and their time is not counted against it.
//!
//! # A solver answer that breaks the Check's contract
//!
//! An Initial_Check that returns unsat must return an Unsat_Core of enabled
//! Labels. If it returns unsat with no core, or with a core naming a Label
//! that was not enabled, the answer cannot back any status, so the Check is
//! recorded with result `solver_error` (the core is dropped) and handled as
//! any other non-unsat Initial_Check: an Instrumentation_Divergence and no
//! further Check (Requirements 7.6, 7.9). That only ever makes statuses
//! Assumed_Necessary, never Not_Covered. A core returned by a
//! Confirmation_Check, which asks for none, is ignored.

use crate::check_ids;
use crate::driver_api::HypothesisMap;
use crate::solver_api::{CheckOutcome, Label, LabelSet, SolverSession};
use std::collections::BTreeMap;
use std::time::Duration;
use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::defaults::{check_limit, initial_check_limit};
use verus_cov_model::ids::{CheckId, ElementId, ObligationId};
use verus_cov_model::obligation::{InstrumentationDivergence, ProofObligation};

/// The settings these Checks use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckSettings {
    /// The Solver_Seed, the same for every Check of the run (Requirement
    /// 19.1).
    pub seed: u32,
    /// Finite and greater than 0 (Requirement 1.11).
    pub cost_multiplier: f64,
}

/// An Unsat_Core as Labels and as the Source_Elements they guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    pub labels: LabelSet,
    /// The elements of `labels`, sorted by element identifier.
    pub elements: Vec<ElementId>,
}

/// What the caller does after these Checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NextStep {
    /// The Initial_Check was not unsat: every labeled element gets
    /// Assumed_Necessary with reason instrumentation_divergence, and no other
    /// Check runs (Requirements 7.6, 7.9).
    Divergence,
    /// The Confirmation_Check was not unsat: no Shrinking_Pass starts from
    /// the Initial_Core (7.8). With shrinking enabled the Fallback_Pass starts
    /// from every Label of the query instead (8.15); with it disabled every
    /// labeled element gets Assumed_Necessary with reason core_not_confirmed
    /// and the Final_Core stays undefined (7.5).
    CoreNotConfirmed,
    /// Both Checks returned unsat: the Final_Core is defined and the
    /// Shrinking_Pass (or, when it is disabled, the Initial_Core as the
    /// Final_Core) comes next.
    Confirmed {
        initial_core: Core,
        baseline_cost: u64,
        /// The Confirmation_Check, which returned unsat with exactly the
        /// Initial_Core enabled: the supporting Check of each Unused
        /// Obligation_Status (Requirement 10).
        confirmation_check: CheckId,
    },
}

/// The result of [`run_initial_and_confirmation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitialChecks {
    /// One per Check that ran, Initial first (Requirement 7.7).
    pub records: Vec<CheckRecord>,
    pub initial_check: CheckId,
    /// The Initial_Check result as recorded (see the module documentation).
    pub initial_result: CheckResult,
    /// Set when the Initial_Check returned unsat.
    pub baseline_cost: Option<u64>,
    /// Set when the Initial_Check returned unsat, possibly empty
    /// (Requirement 7.3).
    pub initial_core: Option<Core>,
    /// Set when the Confirmation_Check ran.
    pub confirmation_result: Option<CheckResult>,
    /// Set when the Initial_Check was not unsat (Requirement 7.6).
    pub divergence: Option<InstrumentationDivergence>,
    pub next: NextStep,
}

impl InitialChecks {
    /// Fill the fields of `obligation` these Checks determine: the
    /// Initial_Check and Confirmation_Check results, the Baseline_Cost and
    /// the Initial_Core. The Final_Core is left as it is; the
    /// Shrinking_Pass sets it when [`NextStep::Confirmed`].
    pub fn apply_to(&self, obligation: &mut ProofObligation) {
        obligation.initial_check = Some(self.initial_result);
        obligation.baseline_cost = self.baseline_cost;
        obligation.initial_core = self.initial_core.as_ref().map(|c| c.elements.clone());
        obligation.confirmation_check = self.confirmation_result;
    }
}

/// Run the Initial_Check of `obligation` and, when it is unsat, the
/// Confirmation_Check (Requirements 7.1 to 7.9).
///
/// `hypotheses` is the obligation's Label attribution: every Label of the
/// query is enabled in the Initial_Check. `normal_rlimit` is the limit the
/// Normal_Verus_Run applied to the goal's query (`None` when it had none).
pub fn run_initial_and_confirmation(
    session: &mut dyn SolverSession,
    obligation: &ObligationId,
    hypotheses: &HypothesisMap,
    normal_rlimit: Option<u64>,
    settings: &CheckSettings,
) -> InitialChecks {
    let element_of: BTreeMap<&Label, &ElementId> =
        hypotheses.labels.iter().map(|(e, l)| (l, e)).collect();
    let all_labels: LabelSet = hypotheses.labels.values().cloned().collect();

    // Initial_Check: every Label enabled, core requested (7.1, 7.2).
    let initial_limit = initial_check_limit(normal_rlimit);
    let initial_id = check_ids::initial(obligation);
    let mut outcome = session.initial_check(initial_limit, settings.seed);
    if outcome.result.is_unsat()
        && !outcome
            .core
            .as_ref()
            .is_some_and(|core| core.is_subset(&all_labels))
    {
        outcome.result = CheckResult::SolverError;
        outcome.core = None;
    }
    let mut records = vec![record(
        initial_id.clone(),
        CheckKind::Initial,
        obligation,
        elements_of(&all_labels, &element_of),
        &outcome,
        initial_limit,
    )];

    if !outcome.result.is_unsat() {
        return InitialChecks {
            records,
            initial_check: initial_id.clone(),
            initial_result: outcome.result,
            baseline_cost: None,
            initial_core: None,
            confirmation_result: None,
            divergence: Some(InstrumentationDivergence {
                obligation: obligation.clone(),
                initial_check_result: outcome.result,
                initial_check: initial_id,
            }),
            next: NextStep::Divergence,
        };
    }

    // Initial_Core and Baseline_Cost (7.3).
    let core_labels = outcome.core.take().unwrap_or_default();
    let initial_core = Core {
        elements: elements_of(&core_labels, &element_of),
        labels: core_labels,
    };
    let baseline_cost = outcome.resources_consumed;

    // Confirmation_Check: only the Initial_Core enabled (7.4).
    let confirmation_limit = check_limit(settings.cost_multiplier, baseline_cost);
    let confirmation_id = check_ids::confirmation(obligation);
    let confirmation = session.check_with_labels(
        &initial_core.labels,
        Some(confirmation_limit),
        settings.seed,
    );
    records.push(record(
        confirmation_id.clone(),
        CheckKind::Confirmation,
        obligation,
        initial_core.elements.clone(),
        &confirmation,
        Some(confirmation_limit),
    ));

    let next = if confirmation.result.is_unsat() {
        NextStep::Confirmed {
            initial_core: initial_core.clone(),
            baseline_cost,
            confirmation_check: confirmation_id,
        }
    } else {
        NextStep::CoreNotConfirmed
    };
    InitialChecks {
        records,
        initial_check: initial_id,
        initial_result: CheckResult::Unsat,
        baseline_cost: Some(baseline_cost),
        initial_core: Some(initial_core),
        confirmation_result: Some(confirmation.result),
        divergence: None,
        next,
    }
}

/// The elements of `labels`, sorted by element identifier. Every Label comes
/// from the obligation's own attribution, so each has an element.
fn elements_of(labels: &LabelSet, element_of: &BTreeMap<&Label, &ElementId>) -> Vec<ElementId> {
    let mut elements: Vec<ElementId> = labels
        .iter()
        .filter_map(|l| element_of.get(l).map(|e| (*e).clone()))
        .collect();
    elements.sort();
    elements
}

fn record(
    id: CheckId,
    kind: CheckKind,
    obligation: &ObligationId,
    enabled_labels: Vec<ElementId>,
    outcome: &CheckOutcome,
    resource_limit: Option<u64>,
) -> CheckRecord {
    CheckRecord::for_obligation(
        id,
        kind,
        obligation.clone(),
        CheckOutcomeData {
            enabled_labels,
            result: outcome.result,
            resource_limit,
            resources_consumed: outcome.resources_consumed,
            duration_ms: duration_ms(outcome.duration),
        },
    )
}

/// Whole milliseconds, saturating.
pub fn duration_ms(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver_api::InterruptHandle;
    use std::collections::VecDeque;
    use verus_cov_model::defaults::MINIMUM_RESOURCE_LIMIT;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::span::SpanMark;

    /// One call the fake received.
    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Initial {
            rlimit: Option<u64>,
            seed: u32,
        },
        WithLabels {
            enabled: LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        },
    }

    /// A session that returns scripted outcomes in order and records calls.
    struct Fake {
        script: VecDeque<CheckOutcome>,
        calls: Vec<Call>,
    }

    impl Fake {
        fn new(script: Vec<CheckOutcome>) -> Self {
            Self {
                script: script.into(),
                calls: vec![],
            }
        }
    }

    impl SolverSession for Fake {
        fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
            self.calls.push(Call::Initial { rlimit, seed });
            self.script.pop_front().expect("scripted outcome")
        }

        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        ) -> CheckOutcome {
            self.calls.push(Call::WithLabels {
                enabled: enabled.clone(),
                rlimit,
                seed,
            });
            self.script.pop_front().expect("scripted outcome")
        }

        fn interrupt_handle(&self) -> InterruptHandle {
            InterruptHandle::new()
        }
    }

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    fn out(result: CheckResult, core: Option<&[&str]>, consumed: u64) -> CheckOutcome {
        CheckOutcome {
            result,
            core: core.map(labels),
            resources_consumed: consumed,
            duration: Duration::from_millis(7),
        }
    }

    /// Labels L1..L3 guard elements e3, e1, e2 (Label order differs from
    /// element order, to check the sorting).
    fn hyps() -> HypothesisMap {
        HypothesisMap {
            labels: [("e3", "L1"), ("e1", "L2"), ("e2", "L3")]
                .into_iter()
                .map(|(e, l)| (ElementId::new(e), Label::new(l)))
                .collect(),
            unlabelable: BTreeMap::new(),
            unattributed_hypotheses: 0,
        }
    }

    fn ob() -> ObligationId {
        ObligationId::new("o1")
    }

    const SETTINGS: CheckSettings = CheckSettings {
        seed: 42,
        cost_multiplier: 3.0,
    };

    fn ids(names: &[&str]) -> Vec<ElementId> {
        names.iter().map(|n| ElementId::new(*n)).collect()
    }

    #[test]
    fn confirmed_core_runs_both_checks_with_the_right_limits_and_seed() {
        let mut s = Fake::new(vec![
            out(CheckResult::Unsat, Some(&["L1", "L3"]), 50_000),
            out(CheckResult::Unsat, None, 30_000),
        ]);
        let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), Some(1_000_000), &SETTINGS);
        assert_eq!(
            s.calls,
            [
                Call::Initial {
                    rlimit: Some(2_000_000),
                    seed: 42
                },
                Call::WithLabels {
                    enabled: labels(&["L1", "L3"]),
                    rlimit: Some(150_000),
                    seed: 42
                },
            ]
        );
        assert_eq!(r.records.len(), 2);
        let (i, c) = (&r.records[0], &r.records[1]);
        assert_eq!(i.id, check_ids::initial(&ob()));
        assert_eq!(i.kind, CheckKind::Initial);
        assert_eq!(i.enabled_labels, ids(&["e1", "e2", "e3"]));
        assert_eq!(i.resource_limit, Some(2_000_000));
        assert_eq!(i.resources_consumed, 50_000);
        assert_eq!(i.duration_ms, 7);
        assert_eq!(c.id, check_ids::confirmation(&ob()));
        assert_eq!(c.kind, CheckKind::Confirmation);
        assert_eq!(c.enabled_labels, ids(&["e2", "e3"]));
        assert_eq!(c.resource_limit, Some(150_000));
        assert!(i.subject_is_consistent() && c.subject_is_consistent());

        assert_eq!(r.baseline_cost, Some(50_000));
        assert_eq!(
            r.initial_core.as_ref().unwrap().elements,
            ids(&["e2", "e3"])
        );
        assert_eq!(r.confirmation_result, Some(CheckResult::Unsat));
        assert!(r.divergence.is_none());
        assert_eq!(
            r.next,
            NextStep::Confirmed {
                initial_core: Core {
                    labels: labels(&["L1", "L3"]),
                    elements: ids(&["e2", "e3"])
                },
                baseline_cost: 50_000,
                confirmation_check: check_ids::confirmation(&ob()),
            }
        );

        let mut o = ProofObligation::new(
            ob(),
            ObligationKind::Assertion,
            None,
            None,
            SpanMark::Unmapped,
        );
        r.apply_to(&mut o);
        assert_eq!(o.initial_check, Some(CheckResult::Unsat));
        assert_eq!(o.baseline_cost, Some(50_000));
        assert_eq!(o.initial_core, Some(ids(&["e2", "e3"])));
        assert_eq!(o.confirmation_check, Some(CheckResult::Unsat));
        assert_eq!(o.final_core, None);
    }

    #[test]
    fn empty_and_full_cores_are_confirmed() {
        for core in [&[][..], &["L1", "L2", "L3"][..]] {
            let mut s = Fake::new(vec![
                out(CheckResult::Unsat, Some(core), 0),
                out(CheckResult::Unsat, None, 0),
            ]);
            let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), None, &SETTINGS);
            assert_eq!(r.records.len(), 2, "{core:?}");
            assert_eq!(
                s.calls[1],
                Call::WithLabels {
                    enabled: labels(core),
                    // Baseline 0: the Minimum_Resource_Limit, never 0.
                    rlimit: Some(MINIMUM_RESOURCE_LIMIT),
                    seed: 42
                }
            );
            assert_eq!(r.initial_core.unwrap().labels, labels(core));
            assert!(matches!(r.next, NextStep::Confirmed { .. }));
        }
    }

    #[test]
    fn no_normal_limit_means_no_initial_limit() {
        let mut s = Fake::new(vec![out(CheckResult::Sat, None, 9)]);
        let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), None, &SETTINGS);
        assert_eq!(
            s.calls,
            [Call::Initial {
                rlimit: None,
                seed: 42
            }]
        );
        assert_eq!(r.records[0].resource_limit, None);
        // A Normal_Verus_Run limit of 0 is Z3's "unlimited" as well.
        let mut s = Fake::new(vec![out(CheckResult::Sat, None, 9)]);
        run_initial_and_confirmation(&mut s, &ob(), &hyps(), Some(0), &SETTINGS);
        assert_eq!(
            s.calls,
            [Call::Initial {
                rlimit: None,
                seed: 42
            }]
        );
    }

    #[test]
    fn initial_limit_takes_the_larger_of_double_and_added_headroom() {
        for (normal, expected) in [(300, 100_300), (100_000, 200_000), (5_000_000, 10_000_000)] {
            let mut s = Fake::new(vec![out(CheckResult::Unknown, None, 1)]);
            run_initial_and_confirmation(&mut s, &ob(), &hyps(), Some(normal), &SETTINGS);
            assert_eq!(
                s.calls,
                [Call::Initial {
                    rlimit: Some(expected),
                    seed: 42
                }]
            );
        }
    }

    #[test]
    fn confirmation_limit_rounds_up_and_has_a_floor() {
        let settings = CheckSettings {
            seed: 0,
            cost_multiplier: 1.5,
        };
        for (baseline, expected) in [
            (100_001, 150_002),
            (1, MINIMUM_RESOURCE_LIMIT),
            (6_667, 10_001),
        ] {
            let mut s = Fake::new(vec![
                out(CheckResult::Unsat, Some(&[]), baseline),
                out(CheckResult::Unsat, None, 0),
            ]);
            let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), None, &settings);
            assert_eq!(r.records[1].resource_limit, Some(expected), "{baseline}");
        }
    }

    #[test]
    fn every_non_unsat_initial_result_is_a_divergence_with_one_record() {
        for result in [
            CheckResult::Sat,
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
            CheckResult::Stopped,
        ] {
            let mut s = Fake::new(vec![out(result, None, 11)]);
            let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), Some(10), &SETTINGS);
            assert_eq!(s.calls.len(), 1, "{result:?}: no Confirmation_Check");
            assert_eq!(r.records.len(), 1);
            assert_eq!(r.records[0].result, result);
            assert_eq!(r.initial_result, result);
            assert_eq!(r.next, NextStep::Divergence);
            assert_eq!(r.baseline_cost, None);
            assert_eq!(r.initial_core, None);
            assert_eq!(r.confirmation_result, None);
            assert_eq!(
                r.divergence,
                Some(InstrumentationDivergence {
                    obligation: ob(),
                    initial_check_result: result,
                    initial_check: check_ids::initial(&ob()),
                })
            );
            let mut o =
                ProofObligation::new(ob(), ObligationKind::Bounds, None, None, SpanMark::Unmapped);
            r.apply_to(&mut o);
            assert_eq!(o.initial_check, Some(result));
            assert_eq!(o.baseline_cost, None);
            assert_eq!(o.initial_core, None);
            assert_eq!(o.confirmation_check, None);
        }
    }

    #[test]
    fn every_non_unsat_confirmation_result_leaves_the_core_unconfirmed() {
        for result in [
            CheckResult::Sat,
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
            CheckResult::Stopped,
        ] {
            let mut s = Fake::new(vec![
                out(CheckResult::Unsat, Some(&["L2"]), 20_000),
                out(result, None, 60_000),
            ]);
            let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), None, &SETTINGS);
            assert_eq!(r.records.len(), 2, "{result:?}");
            assert_eq!(r.records[1].result, result);
            assert_eq!(r.confirmation_result, Some(result));
            assert_eq!(r.next, NextStep::CoreNotConfirmed);
            assert_eq!(r.baseline_cost, Some(20_000));
            assert_eq!(r.initial_core.as_ref().unwrap().elements, ids(&["e1"]));
            assert!(r.divergence.is_none());
        }
    }

    #[test]
    fn a_core_outside_the_enabled_labels_or_a_missing_core_is_a_solver_error() {
        for core in [Some(&["L1", "L9"][..]), None] {
            let mut s = Fake::new(vec![out(CheckResult::Unsat, core, 5)]);
            let r = run_initial_and_confirmation(&mut s, &ob(), &hyps(), None, &SETTINGS);
            assert_eq!(s.calls.len(), 1, "{core:?}");
            assert_eq!(r.records[0].result, CheckResult::SolverError);
            assert_eq!(r.next, NextStep::Divergence);
            assert_eq!(
                r.divergence.unwrap().initial_check_result,
                CheckResult::SolverError
            );
        }
    }

    #[test]
    fn a_query_without_labels_still_runs_both_checks() {
        let mut s = Fake::new(vec![
            out(CheckResult::Unsat, Some(&[]), 3),
            out(CheckResult::Unsat, None, 3),
        ]);
        let r =
            run_initial_and_confirmation(&mut s, &ob(), &HypothesisMap::default(), None, &SETTINGS);
        assert_eq!(r.records.len(), 2);
        assert!(r.records.iter().all(|c| c.enabled_labels.is_empty()));
        assert!(matches!(r.next, NextStep::Confirmed { .. }));
    }

    #[test]
    fn durations_round_down_to_whole_milliseconds() {
        assert_eq!(duration_ms(Duration::from_micros(1_999)), 1);
        assert_eq!(duration_ms(Duration::MAX), u64::MAX);
    }
}
