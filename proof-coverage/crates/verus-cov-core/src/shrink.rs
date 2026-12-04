//! The cumulative Shrinking_Pass of one Proof_Obligation (task 8.2;
//! Requirements 8, 9.1, 9.3, 9.6 to 9.8, 1.10; design, Core Algorithms,
//! "Shrinking_Pass (cumulative, bounded)").
//!
//! [`run_shrinking_pass`] runs after [`crate::checks::run_initial_and_confirmation`]
//! returned [`NextStep::Confirmed`](crate::checks::NextStep::Confirmed). It
//! processes the Labels of the Initial_Core in the order of Requirement 8.2,
//! one Shrink_Check per Label, and returns the Check_Records, what happened
//! to each Label ([`LabelShrink`]) and the Final_Core.
//!
//! It does not assign Obligation_Statuses: [`LabelOutcome::status`] gives the
//! status that criterion 2 (f) to (h) of Requirement 10 derives from the
//! Label's Shrink_Check, before the Unattributed_Hypothesis replacement of
//! Requirement 10.5, which the status assignment applies.
//!
//! # What drives the pass
//!
//! - **Unsat** removes only the processed Label from the Working_Core
//!   (Requirement 8.5). The Unsat_Core a Shrink_Check returns is never read:
//!   a core that omits other enabled Labels removes none of them
//!   (Requirement 8.6).
//! - **Sat** and **incomplete** keep the Label (Necessary, 8.7); **unknown**,
//!   **resource_limit_exceeded** and **solver_error** keep it
//!   (Assumed_Necessary with that reason, 8.8).
//! - **Stopped**, and a Shrink_Check never started because the Time_Budget is
//!   exhausted, keep the Label (Assumed_Necessary with budget_exhausted,
//!   9.3). Once the budget is exhausted no Shrink_Check starts (9.7); the
//!   statuses of completed Shrink_Checks stand (9.8).
//!
//! The pass continues after every result while the budget lasts (8.14) and
//! runs at most one Shrink_Check per Initial_Core Label (8.13).
//!
//! # Invariant guards
//!
//! Before returning, the pass checks the shrinking invariant (8.10) and the
//! joint-removal invariant (8.11) from its own records ([`check_invariants`]).
//! A violation is a [`ShrinkError`], which the CLI reports as an
//! Internal_Error (Requirement 1.10); Check results never are.

use crate::budget::TimeBudget;
use crate::check_ids;
use crate::checks::{CheckSettings, Core, duration_ms};
use crate::driver_api::HypothesisMap;
use crate::solver_api::{Label, LabelSet, SolverSession};
use std::collections::BTreeMap;
use std::fmt;
use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::defaults::check_limit;
use verus_cov_model::ids::{CheckId, ElementId, ObligationId};
use verus_cov_model::obligation::ProofObligation;
use verus_cov_model::span::{SourceSpan, SpanKey};
use verus_cov_model::status::{ObligationStatus, StatusReason};

/// Whether the Shrinking_Pass runs, and the run's Time_Budget when it does.
pub enum Shrinking<'b> {
    /// No Shrink_Check runs; every Initial_Core element gets
    /// Assumed_Necessary with shrinking_disabled (Requirements 9.1, 9.6).
    Disabled,
    /// Shrink_Checks run while `budget` lasts.
    Enabled { budget: &'b mut TimeBudget },
}

/// The inputs of one Shrinking_Pass.
pub struct ShrinkInput<'a> {
    pub obligation: &'a ObligationId,
    /// The Initial_Core, from [`NextStep::Confirmed`](crate::checks::NextStep::Confirmed).
    pub initial_core: &'a Core,
    /// The Baseline_Cost, from the same.
    pub baseline_cost: u64,
    /// The Confirmation_Check, which returned unsat with exactly the
    /// Initial_Core enabled.
    pub confirmation_check: &'a CheckId,
    /// The obligation's Label attribution: every Initial_Core Label has an
    /// element here.
    pub hypotheses: &'a HypothesisMap,
    /// The Source_Span of an element as the Coverage_Report records it
    /// (Requirement 8.2 orders by the recorded span); `None` when null.
    pub element_span: &'a dyn Fn(&ElementId) -> Option<SourceSpan>,
    pub settings: &'a CheckSettings,
}

/// What happened to one Initial_Core Label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelShrink {
    /// Its Shrink_Check returned a result other than stopped.
    Completed { result: CheckResult, check: CheckId },
    /// Its Shrink_Check was stopped because the Time_Budget ran out.
    Stopped { check: CheckId },
    /// The Time_Budget was exhausted before its Shrink_Check could start.
    NotStarted,
    /// The Shrinking_Pass is disabled.
    ShrinkingDisabled,
}

/// One Initial_Core Label and what happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelOutcome {
    pub label: Label,
    pub element: ElementId,
    pub shrink: LabelShrink,
}

impl LabelOutcome {
    /// The Obligation_Status and supporting Check_Record that Requirement 10,
    /// criterion 2 (f) to (h), gives this element, before the replacement of
    /// Requirement 10.5: Redundant on unsat, Necessary on sat or incomplete,
    /// Assumed_Necessary with the result on unknown, resource_limit_exceeded
    /// or solver_error, all with the Shrink_Check as supporting Check_Record
    /// (10.7, 10.8); Assumed_Necessary with budget_exhausted or
    /// shrinking_disabled, with none (10.9).
    pub fn status(&self) -> (ObligationStatus, Option<CheckId>) {
        let assumed = |reason| ObligationStatus::Assumed { reason };
        match &self.shrink {
            LabelShrink::Completed { result, check } => {
                let status = match result {
                    CheckResult::Unsat => ObligationStatus::Redundant,
                    CheckResult::Sat | CheckResult::Incomplete => ObligationStatus::Necessary,
                    CheckResult::Unknown => assumed(StatusReason::Unknown),
                    CheckResult::ResourceLimitExceeded => {
                        assumed(StatusReason::ResourceLimitExceeded)
                    }
                    CheckResult::SolverError => assumed(StatusReason::SolverError),
                    CheckResult::Stopped => {
                        unreachable!("a stopped Shrink_Check is LabelShrink::Stopped")
                    }
                };
                (status, Some(check.clone()))
            }
            LabelShrink::Stopped { .. } | LabelShrink::NotStarted => {
                (assumed(StatusReason::BudgetExhausted), None)
            }
            LabelShrink::ShrinkingDisabled => (assumed(StatusReason::ShrinkingDisabled), None),
        }
    }
}

/// The result of [`run_shrinking_pass`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShrinkOutcome {
    /// One per Shrink_Check that ran, stopped ones included, in the order
    /// they ran (Requirement 8.9).
    pub records: Vec<CheckRecord>,
    /// Every Initial_Core Label, in processing order (Requirement 8.2).
    pub labels: Vec<LabelOutcome>,
    /// The Working_Core at the end of the pass.
    pub final_core: Core,
    /// The unsat Check_Record whose enabled Labels equal the Final_Core: the
    /// Confirmation_Check when no Shrink_Check returned unsat, otherwise the
    /// last Shrink_Check that did (Requirement 8.11).
    pub final_core_check: CheckId,
}

impl ShrinkOutcome {
    /// Set the Final_Core of `obligation`.
    pub fn apply_to(&self, obligation: &mut ProofObligation) {
        obligation.final_core = Some(self.final_core.elements.clone());
    }

    /// Whether the Time_Budget stopped or prevented a Shrink_Check of this
    /// pass.
    pub fn budget_cut(&self) -> bool {
        self.labels.iter().any(|l| {
            matches!(
                l.shrink,
                LabelShrink::Stopped { .. } | LabelShrink::NotStarted
            )
        })
    }
}

/// A violated invariant of the Shrinking_Pass: an internal error
/// (Requirement 1.10), never a Check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShrinkError {
    /// An Initial_Core Label has no element in the obligation's attribution.
    UnattributedCoreLabel {
        obligation: ObligationId,
        label: Label,
    },
    /// The Final_Core is not the Initial_Core minus the Labels whose
    /// Shrink_Check returned unsat (Requirement 8.10).
    ShrinkingInvariant {
        obligation: ObligationId,
        expected: Vec<ElementId>,
        actual: Vec<ElementId>,
    },
    /// No unsat Check_Record has exactly the Final_Core enabled
    /// (Requirement 8.11).
    JointRemovalInvariant {
        obligation: ObligationId,
        final_core: Vec<ElementId>,
        check: Option<CheckId>,
    },
}

impl fmt::Display for ShrinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShrinkError::UnattributedCoreLabel { obligation, label } => write!(
                f,
                "internal error: Label {label} of the Initial_Core of {} guards no Source_Element",
                obligation.as_str()
            ),
            ShrinkError::ShrinkingInvariant {
                obligation,
                expected,
                actual,
            } => write!(
                f,
                "internal error: shrinking invariant violated for {}: the Final_Core is {:?}, \
                 but the Initial_Core minus the Labels whose Shrink_Check returned unsat is {:?}",
                obligation.as_str(),
                ids(actual),
                ids(expected)
            ),
            ShrinkError::JointRemovalInvariant {
                obligation,
                final_core,
                check,
            } => write!(
                f,
                "internal error: joint-removal invariant violated for {}: no unsat Check_Record \
                 has exactly the Final_Core {:?} enabled (checked {})",
                obligation.as_str(),
                ids(final_core),
                check.as_ref().map_or("none", |c| c.as_str())
            ),
        }
    }
}

impl std::error::Error for ShrinkError {}

fn ids(v: &[ElementId]) -> Vec<&str> {
    v.iter().map(ElementId::as_str).collect()
}

/// Run the Shrinking_Pass of one Proof_Obligation whose Confirmation_Check
/// returned unsat (Requirements 8.1 to 8.14, 9.1 to 9.8).
pub fn run_shrinking_pass(
    session: &mut dyn SolverSession,
    input: &ShrinkInput<'_>,
    shrinking: Shrinking<'_>,
) -> Result<ShrinkOutcome, ShrinkError> {
    let order = processing_order(input)?;
    let element_of: BTreeMap<&Label, &ElementId> = order.iter().map(|(l, e)| (l, e)).collect();

    let budget = match shrinking {
        Shrinking::Disabled => {
            let labels = order
                .into_iter()
                .map(|(label, element)| LabelOutcome {
                    label,
                    element,
                    shrink: LabelShrink::ShrinkingDisabled,
                })
                .collect();
            return finish(input, Vec::new(), labels, input.initial_core.labels.clone());
        }
        Shrinking::Enabled { budget } => budget,
    };

    let limit = check_limit(input.settings.cost_multiplier, input.baseline_cost);
    let mut working: LabelSet = input.initial_core.labels.clone();
    let mut records = Vec::new();
    let mut labels = Vec::with_capacity(order.len());

    for (index, (label, element)) in order.iter().enumerate() {
        let Some(permit) = budget.begin_shrink_check(&session.interrupt_handle()) else {
            labels.push(LabelOutcome {
                label: label.clone(),
                element: element.clone(),
                shrink: LabelShrink::NotStarted,
            });
            continue;
        };
        // Disable exactly the processed Label; keep the rest of the
        // Working_Core enabled and everything outside it disabled (8.3).
        let mut enabled = working.clone();
        enabled.remove(label);
        let outcome = session.check_with_labels(&enabled, Some(limit), input.settings.seed);
        budget.end_shrink_check(permit, outcome.duration);

        let check = check_ids::shrink(input.obligation, index);
        records.push(CheckRecord::for_obligation(
            check.clone(),
            CheckKind::Shrink,
            input.obligation.clone(),
            CheckOutcomeData {
                enabled_labels: sorted_elements(&enabled, &element_of),
                result: outcome.result,
                resource_limit: Some(limit),
                resources_consumed: outcome.resources_consumed,
                duration_ms: duration_ms(outcome.duration),
            },
        ));
        let shrink = match outcome.result {
            CheckResult::Stopped => LabelShrink::Stopped { check },
            result => {
                if result.is_unsat() {
                    // Remove only the processed Label, whatever core Z3
                    // returned (8.5, 8.6).
                    working = enabled;
                }
                LabelShrink::Completed { result, check }
            }
        };
        labels.push(LabelOutcome {
            label: label.clone(),
            element: element.clone(),
            shrink,
        });
    }
    finish(input, records, labels, working)
}

/// The Initial_Core Labels with their elements, in the order of Requirement
/// 8.2: ascending recorded Source_Span, then element identifier, null spans
/// last.
fn processing_order(input: &ShrinkInput<'_>) -> Result<Vec<(Label, ElementId)>, ShrinkError> {
    let mut v = Vec::with_capacity(input.initial_core.labels.len());
    for label in &input.initial_core.labels {
        let element = input.hypotheses.element_of(label).ok_or_else(|| {
            ShrinkError::UnattributedCoreLabel {
                obligation: input.obligation.clone(),
                label: label.clone(),
            }
        })?;
        v.push((
            label.clone(),
            element.clone(),
            (input.element_span)(element),
        ));
    }
    v.sort_by(|a, b| {
        SpanKey {
            span: a.2.as_ref(),
            tie: &a.1,
        }
        .cmp(&SpanKey {
            span: b.2.as_ref(),
            tie: &b.1,
        })
    });
    Ok(v.into_iter().map(|(l, e, _)| (l, e)).collect())
}

fn sorted_elements(labels: &LabelSet, element_of: &BTreeMap<&Label, &ElementId>) -> Vec<ElementId> {
    let mut v: Vec<ElementId> = labels
        .iter()
        .filter_map(|l| element_of.get(l).map(|e| (*e).clone()))
        .collect();
    v.sort();
    v
}

fn finish(
    input: &ShrinkInput<'_>,
    records: Vec<CheckRecord>,
    labels: Vec<LabelOutcome>,
    working: LabelSet,
) -> Result<ShrinkOutcome, ShrinkError> {
    let element_of: BTreeMap<&Label, &ElementId> =
        labels.iter().map(|l| (&l.label, &l.element)).collect();
    let final_core = Core {
        elements: sorted_elements(&working, &element_of),
        labels: working,
    };
    let final_core_check = check_invariants(input, &records, &labels, &final_core)?;
    Ok(ShrinkOutcome {
        records,
        labels,
        final_core,
        final_core_check,
    })
}

/// Check the shrinking invariant (Requirement 8.10) and the joint-removal
/// invariant (8.11) of a finished pass, from its records alone, and return
/// the Check_Record that backs the Final_Core.
///
/// The Final_Core must be the Initial_Core minus the Labels whose
/// Shrink_Check returned unsat, and an unsat Check_Record must have exactly
/// the Final_Core enabled: the Confirmation_Check when no Shrink_Check
/// returned unsat (it ran with exactly the Initial_Core), otherwise the last
/// Shrink_Check that returned unsat.
pub fn check_invariants(
    input: &ShrinkInput<'_>,
    records: &[CheckRecord],
    labels: &[LabelOutcome],
    final_core: &Core,
) -> Result<CheckId, ShrinkError> {
    let obligation = input.obligation.clone();
    let removed: LabelSet = labels
        .iter()
        .filter(|l| {
            matches!(
                l.shrink,
                LabelShrink::Completed {
                    result: CheckResult::Unsat,
                    ..
                }
            )
        })
        .map(|l| l.label.clone())
        .collect();
    let expected: LabelSet = input
        .initial_core
        .labels
        .difference(&removed)
        .cloned()
        .collect();
    let all_processed = labels.len() == input.initial_core.labels.len()
        && labels
            .iter()
            .all(|l| input.initial_core.labels.contains(&l.label));
    if expected != final_core.labels || !all_processed {
        let element_of: BTreeMap<&Label, &ElementId> =
            labels.iter().map(|l| (&l.label, &l.element)).collect();
        return Err(ShrinkError::ShrinkingInvariant {
            obligation,
            expected: sorted_elements(&expected, &element_of),
            actual: final_core.elements.clone(),
        });
    }

    let last_unsat = records
        .iter()
        .rev()
        .find(|r| r.kind == CheckKind::Shrink && r.result.is_unsat());
    match last_unsat {
        None if removed.is_empty() && final_core.labels == input.initial_core.labels => {
            Ok(input.confirmation_check.clone())
        }
        Some(r) if !removed.is_empty() && r.enabled_labels == final_core.elements => {
            Ok(r.id.clone())
        }
        other => Err(ShrinkError::JointRemovalInvariant {
            obligation,
            final_core: final_core.elements.clone(),
            check: other.map(|r| r.id.clone()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{Clock, SimulatedClock};
    use crate::solver_api::{CheckOutcome, InterruptHandle};
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::time::Duration;
    use verus_cov_model::defaults::MINIMUM_RESOURCE_LIMIT;

    /// One Check the fake received.
    #[derive(Debug, Clone, PartialEq)]
    struct Call {
        enabled: LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    }

    /// One scripted Check: its result, the core it claims, and how long it
    /// runs on the simulated clock.
    #[derive(Clone)]
    struct Step {
        result: CheckResult,
        core: Option<LabelSet>,
        secs: u64,
    }

    fn step(result: CheckResult) -> Step {
        Step {
            result,
            core: None,
            secs: 1,
        }
    }

    /// A session that answers scripted steps in order. Each Check advances
    /// the simulated clock by its duration and returns Stopped if the budget
    /// timer interrupts it on the way.
    struct Fake {
        script: VecDeque<Step>,
        calls: Vec<Call>,
        clock: SimulatedClock,
        handle: InterruptHandle,
    }

    impl Fake {
        fn new(clock: &SimulatedClock, script: Vec<Step>) -> Self {
            Self {
                script: script.into(),
                calls: vec![],
                clock: clock.clone(),
                handle: InterruptHandle::new(),
            }
        }
    }

    impl SolverSession for Fake {
        fn initial_check(&mut self, _: Option<u64>, _: u32) -> CheckOutcome {
            panic!("the Shrinking_Pass runs no Initial_Check")
        }

        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        ) -> CheckOutcome {
            self.calls.push(Call {
                enabled: enabled.clone(),
                rlimit,
                seed,
            });
            let s = self.script.pop_front().expect("scripted step");
            if self.handle.is_interrupted() {
                return outcome(CheckResult::Stopped, None, Duration::ZERO);
            }
            let handle = self.handle.clone();
            let ran = self
                .clock
                .advance_until(Duration::from_secs(s.secs), || handle.is_interrupted());
            if self.handle.is_interrupted() {
                outcome(CheckResult::Stopped, None, ran)
            } else {
                outcome(s.result, s.core, ran)
            }
        }

        fn interrupt_handle(&self) -> InterruptHandle {
            self.handle.clone()
        }
    }

    fn outcome(result: CheckResult, core: Option<LabelSet>, duration: Duration) -> CheckOutcome {
        CheckOutcome {
            result,
            core,
            resources_consumed: 1_234,
            duration,
        }
    }

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    fn ids(names: &[&str]) -> Vec<ElementId> {
        names.iter().map(|n| ElementId::new(*n)).collect()
    }

    fn span(file: &str, line: u32, col: u32) -> SourceSpan {
        SourceSpan::new(file, line, col, line, col + 1).unwrap()
    }

    /// Labels La..Ld guard elements whose spans order them c, b, a, then d
    /// (null span): `src/a.rs` line 3 < `src/b.rs` line 1 col 1 < col 5.
    fn hyps() -> HypothesisMap {
        HypothesisMap {
            labels: [
                ("ea", "La"),
                ("eb", "Lb"),
                ("ec", "Lc"),
                ("ed", "Ld"),
                ("ez", "Lz"),
            ]
            .into_iter()
            .map(|(e, l)| (ElementId::new(e), Label::new(l)))
            .collect(),
            ..HypothesisMap::default()
        }
    }

    fn element_span(e: &ElementId) -> Option<SourceSpan> {
        match e.as_str() {
            "ea" => Some(span("src/b.rs", 1, 5)),
            "eb" => Some(span("src/b.rs", 1, 1)),
            "ec" => Some(span("src/a.rs", 3, 1)),
            "ez" => Some(span("src/z.rs", 1, 1)),
            _ => None,
        }
    }

    const SETTINGS: CheckSettings = CheckSettings {
        seed: 9,
        cost_multiplier: 2.5,
    };

    struct Setup {
        ob: ObligationId,
        core: Core,
        confirmation: CheckId,
        hyps: HypothesisMap,
    }

    fn setup(core: &[&str]) -> Setup {
        let hyps = hyps();
        let core_labels = labels(core);
        let mut elements: Vec<ElementId> = core_labels
            .iter()
            .map(|l| hyps.element_of(l).unwrap().clone())
            .collect();
        elements.sort();
        let ob = ObligationId::new("o");
        Setup {
            confirmation: check_ids::confirmation(&ob),
            ob,
            core: Core {
                labels: core_labels,
                elements,
            },
            hyps,
        }
    }

    impl Setup {
        fn input(&self) -> ShrinkInput<'_> {
            ShrinkInput {
                obligation: &self.ob,
                initial_core: &self.core,
                baseline_cost: 100_000,
                confirmation_check: &self.confirmation,
                hypotheses: &self.hyps,
                element_span: &element_span,
                settings: &SETTINGS,
            }
        }
    }

    fn budget(secs: u64, clock: &SimulatedClock) -> TimeBudget {
        TimeBudget::new(Duration::from_secs(secs), Arc::new(clock.clone()))
    }

    fn shrinks(o: &ShrinkOutcome) -> Vec<(&str, LabelShrink)> {
        o.labels
            .iter()
            .map(|l| (l.label.as_str(), l.shrink.clone()))
            .collect()
    }

    fn done(result: CheckResult, index: usize) -> LabelShrink {
        LabelShrink::Completed {
            result,
            check: check_ids::shrink(&ObligationId::new("o"), index),
        }
    }

    #[test]
    fn a_completed_shrink_check_gives_its_status() {
        let outcome = |result| LabelOutcome {
            label: Label::new("L"),
            element: ElementId::new("e"),
            shrink: done(result, 0),
        };
        let check = Some(check_ids::shrink(&ObligationId::new("o"), 0));
        let assumed = |reason| ObligationStatus::Assumed { reason };
        for (result, status) in [
            (CheckResult::Unsat, ObligationStatus::Redundant),
            (CheckResult::Sat, ObligationStatus::Necessary),
            (CheckResult::Incomplete, ObligationStatus::Necessary),
            (CheckResult::Unknown, assumed(StatusReason::Unknown)),
            (
                CheckResult::ResourceLimitExceeded,
                assumed(StatusReason::ResourceLimitExceeded),
            ),
            (CheckResult::SolverError, assumed(StatusReason::SolverError)),
        ] {
            assert_eq!(
                outcome(result).status(),
                (status, check.clone()),
                "{result:?}"
            );
        }
    }

    #[test]
    fn labels_run_in_span_order_with_null_spans_last_and_unsat_removes_only_that_label() {
        let s = setup(&["La", "Lb", "Lc", "Ld"]);
        let clock = SimulatedClock::new();
        let mut b = budget(100, &clock);
        // Lc unsat with a core that omits Lb: only Lc goes (8.5, 8.6).
        let mut unsat_small_core = step(CheckResult::Unsat);
        unsat_small_core.core = Some(labels(&["La"]));
        let mut fake = Fake::new(
            &clock,
            vec![
                unsat_small_core,
                step(CheckResult::Sat),
                step(CheckResult::Unsat),
                step(CheckResult::Sat),
            ],
        );
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();

        // Order: ec (a.rs), eb (b.rs col 1), ea (b.rs col 5), ed (null).
        let limit = Some(250_000);
        assert_eq!(
            fake.calls,
            [
                Call {
                    enabled: labels(&["La", "Lb", "Ld"]),
                    rlimit: limit,
                    seed: 9
                },
                Call {
                    enabled: labels(&["La", "Ld"]),
                    rlimit: limit,
                    seed: 9
                },
                Call {
                    enabled: labels(&["Lb", "Ld"]),
                    rlimit: limit,
                    seed: 9
                },
                Call {
                    enabled: labels(&["Lb"]),
                    rlimit: limit,
                    seed: 9
                },
            ]
        );
        assert_eq!(
            shrinks(&o),
            [
                ("Lc", done(CheckResult::Unsat, 0)),
                ("Lb", done(CheckResult::Sat, 1)),
                ("La", done(CheckResult::Unsat, 2)),
                ("Ld", done(CheckResult::Sat, 3)),
            ]
        );
        assert_eq!(o.final_core.labels, labels(&["Lb", "Ld"]));
        assert_eq!(o.final_core.elements, ids(&["eb", "ed"]));
        assert_eq!(o.final_core_check, check_ids::shrink(&s.ob, 2));

        // One record per Check, ids by position, enabled as element ids.
        assert_eq!(o.records.len(), 4);
        let r = &o.records[2];
        assert_eq!(r.id, check_ids::shrink(&s.ob, 2));
        assert_eq!(r.kind, CheckKind::Shrink);
        assert_eq!(r.obligation.as_ref(), Some(&s.ob));
        assert_eq!(r.enabled_labels, ids(&["eb", "ed"]));
        assert_eq!(r.resource_limit, limit);
        assert_eq!(r.resources_consumed, 1_234);
        assert_eq!(r.duration_ms, 1_000);
        assert!(r.subject_is_consistent());

        let mut ob = ProofObligation::new(
            s.ob.clone(),
            verus_cov_model::obligation::ObligationKind::Postcondition,
            None,
            None,
            verus_cov_model::span::SpanMark::Unmapped,
        );
        o.apply_to(&mut ob);
        assert_eq!(ob.final_core, Some(ids(&["eb", "ed"])));
        assert!(!o.budget_cut());
    }

    #[test]
    fn every_result_kind_maps_to_its_status_and_the_pass_continues() {
        let s = setup(&["La", "Lb", "Lc", "Ld"]);
        let clock = SimulatedClock::new();
        let mut b = budget(100, &clock);
        let mut fake = Fake::new(
            &clock,
            vec![
                step(CheckResult::Unknown),
                step(CheckResult::ResourceLimitExceeded),
                step(CheckResult::SolverError),
                step(CheckResult::Unsat),
            ],
        );
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();
        let statuses: Vec<_> = o.labels.iter().map(LabelOutcome::status).collect();
        let check = |i| Some(check_ids::shrink(&s.ob, i));
        let assumed = |reason| ObligationStatus::Assumed { reason };
        assert_eq!(
            statuses,
            [
                (assumed(StatusReason::Unknown), check(0)),
                (assumed(StatusReason::ResourceLimitExceeded), check(1)),
                (assumed(StatusReason::SolverError), check(2)),
                (ObligationStatus::Redundant, check(3)),
            ]
        );
        // Every earlier Label stayed enabled.
        assert_eq!(fake.calls[3].enabled, labels(&["La", "Lb", "Lc"]));
        assert_eq!(o.final_core.labels, labels(&["La", "Lb", "Lc"]));
        assert_eq!(o.final_core_check, check_ids::shrink(&s.ob, 3));
    }

    #[test]
    fn the_budget_stops_the_check_in_flight_and_no_further_check_starts() {
        let s = setup(&["La", "Lb", "Lc", "Ld"]);
        let clock = SimulatedClock::new();
        // 5 s: the first Check (unsat, 2 s) completes, the second (sat, 2 s)
        // completes, the third (4 s) is stopped at 5 s, the fourth never
        // starts.
        let mut b = budget(5, &clock);
        let long = |r| Step {
            result: r,
            core: None,
            secs: 4,
        };
        let short = |r| Step {
            result: r,
            core: None,
            secs: 2,
        };
        let mut fake = Fake::new(
            &clock,
            vec![
                short(CheckResult::Unsat),
                short(CheckResult::Sat),
                long(CheckResult::Unsat),
                short(CheckResult::Unsat),
            ],
        );
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();
        assert_eq!(
            fake.calls.len(),
            3,
            "no Shrink_Check after exhaustion (9.7)"
        );
        assert_eq!(
            shrinks(&o),
            [
                ("Lc", done(CheckResult::Unsat, 0)),
                ("Lb", done(CheckResult::Sat, 1)),
                (
                    "La",
                    LabelShrink::Stopped {
                        check: check_ids::shrink(&s.ob, 2)
                    }
                ),
                ("Ld", LabelShrink::NotStarted),
            ]
        );
        // The stopped Check has a record with result stopped (8.9, 9.2).
        assert_eq!(o.records.len(), 3);
        assert_eq!(o.records[2].result, CheckResult::Stopped);
        assert_eq!(o.records[2].duration_ms, 1_000);
        assert!(b.is_exhausted());
        assert_eq!(clock.now(), Duration::from_secs(5));
        // Completed statuses stand (9.8); the rest are budget_exhausted.
        let budget_exhausted = (
            ObligationStatus::Assumed {
                reason: StatusReason::BudgetExhausted,
            },
            None,
        );
        assert_eq!(o.labels[1].status().0, ObligationStatus::Necessary);
        assert_eq!(o.labels[2].status(), budget_exhausted);
        assert_eq!(o.labels[3].status(), budget_exhausted);
        // A stopped unsat is no evidence: La stays (21.3, 8.10).
        assert_eq!(o.final_core.labels, labels(&["La", "Lb", "Ld"]));
        assert_eq!(o.final_core_check, check_ids::shrink(&s.ob, 0));
        assert!(o.budget_cut());
    }

    #[test]
    fn an_exhausted_budget_runs_no_check_and_keeps_the_confirmation_as_backing() {
        let s = setup(&["La", "Lb"]);
        let clock = SimulatedClock::new();
        let mut b = budget(0, &clock);
        let mut fake = Fake::new(&clock, vec![]);
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();
        assert!(fake.calls.is_empty());
        assert!(o.records.is_empty());
        assert!(o.labels.iter().all(|l| l.shrink == LabelShrink::NotStarted));
        assert_eq!(o.final_core, s.core);
        assert_eq!(o.final_core_check, s.confirmation);
    }

    #[test]
    fn shrinking_disabled_runs_no_check() {
        let s = setup(&["La", "Ld"]);
        let clock = SimulatedClock::new();
        let mut fake = Fake::new(&clock, vec![]);
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Disabled).unwrap();
        assert!(fake.calls.is_empty() && o.records.is_empty());
        assert_eq!(
            shrinks(&o),
            [
                ("La", LabelShrink::ShrinkingDisabled),
                ("Ld", LabelShrink::ShrinkingDisabled)
            ]
        );
        assert_eq!(
            o.labels[0].status(),
            (
                ObligationStatus::Assumed {
                    reason: StatusReason::ShrinkingDisabled
                },
                None
            )
        );
        assert_eq!(o.final_core, s.core);
        assert_eq!(o.final_core_check, s.confirmation);
    }

    #[test]
    fn an_empty_initial_core_runs_no_check() {
        let s = setup(&[]);
        let clock = SimulatedClock::new();
        let mut b = budget(10, &clock);
        let mut fake = Fake::new(&clock, vec![]);
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();
        assert!(fake.calls.is_empty() && o.labels.is_empty());
        assert!(o.final_core.labels.is_empty());
        assert_eq!(o.final_core_check, s.confirmation);
    }

    #[test]
    fn labels_outside_the_initial_core_are_never_checked_or_enabled() {
        // Lz is in the query but not in the Initial_Core.
        let s = setup(&["La", "Lb"]);
        let clock = SimulatedClock::new();
        let mut b = budget(10, &clock);
        let mut fake = Fake::new(
            &clock,
            vec![step(CheckResult::Unsat), step(CheckResult::Unsat)],
        );
        let o = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b })
            .unwrap();
        assert!(
            fake.calls
                .iter()
                .all(|c| !c.enabled.contains(&Label::new("Lz")))
        );
        assert_eq!(fake.calls[1].enabled, LabelSet::new());
        assert!(o.final_core.labels.is_empty());
        assert_eq!(o.records[1].enabled_labels, Vec::<ElementId>::new());
        assert_eq!(o.final_core_check, check_ids::shrink(&s.ob, 1));
    }

    #[test]
    fn the_limit_has_the_minimum() {
        let s = setup(&["La"]);
        let mut input = s.input();
        input.baseline_cost = 3;
        let clock = SimulatedClock::new();
        let mut b = budget(10, &clock);
        let mut fake = Fake::new(&clock, vec![step(CheckResult::Sat)]);
        run_shrinking_pass(&mut fake, &input, Shrinking::Enabled { budget: &mut b }).unwrap();
        assert_eq!(fake.calls[0].rlimit, Some(MINIMUM_RESOURCE_LIMIT));
    }

    #[test]
    fn an_unattributed_core_label_is_an_internal_error() {
        let mut s = setup(&["La"]);
        s.core.labels.insert(Label::new("Lghost"));
        let clock = SimulatedClock::new();
        let mut fake = Fake::new(&clock, vec![]);
        let e = run_shrinking_pass(&mut fake, &s.input(), Shrinking::Disabled).unwrap_err();
        assert!(matches!(e, ShrinkError::UnattributedCoreLabel { .. }));
        assert!(e.to_string().starts_with("internal error"));
    }

    /// A finished pass to tamper with: Lc unsat, Lb sat.
    fn finished(s: &Setup) -> ShrinkOutcome {
        let clock = SimulatedClock::new();
        let mut b = budget(10, &clock);
        let mut fake = Fake::new(
            &clock,
            vec![step(CheckResult::Unsat), step(CheckResult::Sat)],
        );
        run_shrinking_pass(&mut fake, &s.input(), Shrinking::Enabled { budget: &mut b }).unwrap()
    }

    #[test]
    fn the_shrinking_invariant_guard_rejects_a_wrong_final_core() {
        let s = setup(&["Lb", "Lc"]);
        let o = finished(&s);
        assert_eq!(o.final_core.labels, labels(&["Lb"]));
        // A Final_Core that also dropped Lb, as if a returned core were used.
        let wrong = Core {
            labels: LabelSet::new(),
            elements: vec![],
        };
        let e = check_invariants(&s.input(), &o.records, &o.labels, &wrong).unwrap_err();
        assert!(matches!(e, ShrinkError::ShrinkingInvariant { .. }), "{e}");
        assert!(e.to_string().contains("shrinking invariant"));
        // A Final_Core that kept the removed Lc.
        let kept = Core {
            labels: labels(&["Lb", "Lc"]),
            elements: ids(&["eb", "ec"]),
        };
        assert!(matches!(
            check_invariants(&s.input(), &o.records, &o.labels, &kept),
            Err(ShrinkError::ShrinkingInvariant { .. })
        ));
        // A Label left unprocessed.
        assert!(matches!(
            check_invariants(&s.input(), &o.records, &o.labels[..1], &o.final_core),
            Err(ShrinkError::ShrinkingInvariant { .. })
        ));
    }

    #[test]
    fn the_joint_removal_guard_needs_an_unsat_record_with_exactly_the_final_core() {
        let s = setup(&["Lb", "Lc"]);
        let o = finished(&s);
        assert_eq!(
            check_invariants(&s.input(), &o.records, &o.labels, &o.final_core),
            Ok(check_ids::shrink(&s.ob, 0))
        );
        // The dropping record lost.
        let e =
            check_invariants(&s.input(), &o.records[1..], &o.labels, &o.final_core).unwrap_err();
        assert!(matches!(
            e,
            ShrinkError::JointRemovalInvariant { check: None, .. }
        ));
        assert!(e.to_string().contains("joint-removal invariant"));
        // The dropping record with other Labels enabled.
        let mut records = o.records.clone();
        records[0].enabled_labels = ids(&["eb", "ec"]);
        assert!(matches!(
            check_invariants(&s.input(), &records, &o.labels, &o.final_core),
            Err(ShrinkError::JointRemovalInvariant { check: Some(_), .. })
        ));
        // An unsat Shrink_Check record although no Label was removed.
        let mut tampered = o.labels.clone();
        tampered[0].shrink = done(CheckResult::Sat, 0);
        let full = Core {
            labels: labels(&["Lb", "Lc"]),
            elements: ids(&["eb", "ec"]),
        };
        assert!(matches!(
            check_invariants(&s.input(), &o.records, &tampered, &full),
            Err(ShrinkError::JointRemovalInvariant { .. })
        ));
    }
}
