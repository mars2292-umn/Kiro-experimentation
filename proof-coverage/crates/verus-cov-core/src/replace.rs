//! The Replacement_Pass (Requirement 28): for each Source_Element that is
//! Necessary for a Proof_Obligation, whether the goal is proven with every
//! Label of its query enabled but that element's.
//!
//! A Shrinking_Pass removes Labels from a set that shrinks, so its
//! Necessary is relative to the elements it had kept: one removed earlier
//! might have taken the element's place. This pass runs afterwards, on the
//! Obligation_Query, one Check per Necessary element in identifier order:
//! unsat gives Replaceable, sat or incomplete gives Needed, any other
//! result gives Undecided with that result. Nothing is left disabled from
//! one Check to the next.
//!
//! An obligation whose Final_Core is every Label of its query runs none:
//! its Shrinking_Pass removed nothing, so each of its Shrink_Checks was the
//! Check this pass would make, and each element is Needed, backed by it.
//!
//! The Checks use the Resource_Limit of a Shrink_Check and count against
//! the Time_Budget as Shrink_Checks do.

use crate::budget::TimeBudget;
use crate::check_ids;
use crate::checks::{CheckSettings, duration_ms};
use crate::driver_api::HypothesisMap;
use crate::solver_api::{LabelSet, QueryRef, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::check_limit;
use verus_cov_model::ids::{CheckId, ElementId};
use verus_cov_model::obligation::ProofObligation;
use verus_cov_model::replace::{Replacement, ReplacementCheck, ReplacementEntry};
use verus_cov_model::status::StatusReason;

/// The inputs of the Replacement_Pass of one Proof_Obligation.
pub struct ReplaceInput<'a> {
    /// The obligation after its own Checks.
    pub obligation: &'a ProofObligation,
    pub hypotheses: &'a HypothesisMap,
    /// The elements that are Necessary for it, each with the Check behind
    /// that status; in identifier order, not empty.
    pub necessary: &'a [(&'a ElementId, Option<&'a CheckId>)],
    pub settings: &'a CheckSettings,
}

/// What the Replacement_Pass of one obligation recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReplaceOutcome {
    pub records: Vec<ReplacementCheck>,
    /// One per element of [`ReplaceInput::necessary`], in its order.
    pub results: Vec<ReplacementEntry>,
}

/// The result a completed Check with one Label disabled gives.
fn result_of(result: CheckResult) -> (Replacement, Option<StatusReason>) {
    let undecided = |r| (Replacement::Undecided, Some(r));
    match result {
        CheckResult::Unsat => (Replacement::Replaceable, None),
        CheckResult::Sat | CheckResult::Incomplete => (Replacement::Needed, None),
        CheckResult::Unknown => undecided(StatusReason::Unknown),
        CheckResult::ResourceLimitExceeded => undecided(StatusReason::ResourceLimitExceeded),
        CheckResult::SolverError => undecided(StatusReason::SolverError),
        CheckResult::Stopped => undecided(StatusReason::BudgetExhausted),
    }
}

/// Run the Replacement_Pass of one Proof_Obligation.
pub fn run_replacement_pass(
    solver: &mut dyn SolverProvider,
    input: &ReplaceInput<'_>,
    budget: &TimeBudget,
) -> ReplaceOutcome {
    let ob = &input.obligation.id;
    let entry = |element: &ElementId,
                 (result, reason): (Replacement, Option<StatusReason>),
                 check: Option<CheckId>| ReplacementEntry {
        obligation: ob.clone(),
        element: element.clone(),
        result,
        reason,
        check,
    };
    let all = |reason: StatusReason, check: Option<&CheckId>| ReplaceOutcome {
        records: Vec::new(),
        results: input
            .necessary
            .iter()
            .map(|(e, _)| entry(e, (Replacement::Undecided, Some(reason)), check.cloned()))
            .collect(),
    };
    let (Some(final_core), Some(baseline_cost)) = (
        input.obligation.final_core.as_ref(),
        input.obligation.baseline_cost,
    ) else {
        return all(StatusReason::CoreNotConfirmed, None);
    };
    let labels = &input.hypotheses.labels;
    // Nothing was removed: the Shrink_Checks were these Checks.
    if final_core.len() == labels.len() && input.necessary.iter().all(|(_, c)| c.is_some()) {
        return ReplaceOutcome {
            records: Vec::new(),
            results: input
                .necessary
                .iter()
                .map(|(e, c)| entry(e, (Replacement::Needed, None), c.cloned()))
                .collect(),
        };
    }
    let limit = check_limit(input.settings.cost_multiplier, baseline_cost);
    let record = |n: usize, without: &ElementId, data: (CheckResult, u64, u64)| ReplacementCheck {
        id: check_ids::replacement(ob, n),
        obligation: ob.clone(),
        disabled: without.clone(),
        result: data.0,
        resource_limit: limit,
        resources_consumed: data.1,
        duration_ms: data.2,
    };
    let mut session = match solver.open(QueryRef::Obligation(ob)) {
        Ok(s) => s,
        Err(_) => {
            let first = input.necessary[0].0;
            let r = record(0, first, (CheckResult::SolverError, 0, 0));
            let mut out = all(StatusReason::SolverError, Some(&r.id));
            out.records.push(r);
            return out;
        }
    };
    let mut out = ReplaceOutcome::default();
    let mut stopped = false;
    for (element, _) in input.necessary {
        // Stopped, or never started (Requirement 9.3).
        let not_run = (Replacement::Undecided, Some(StatusReason::BudgetExhausted));
        let permit = (!stopped)
            .then(|| budget.begin_shrink_check(&session.interrupt_handle()))
            .flatten();
        let Some(permit) = permit else {
            stopped = true;
            out.results.push(entry(element, not_run, None));
            continue;
        };
        let enabled: LabelSet = labels
            .iter()
            .filter(|(e, _)| e != element)
            .map(|(_, l)| l.clone())
            .collect();
        let o = session.check_with_labels(&enabled, Some(limit), input.settings.seed);
        budget.end_shrink_check(permit);
        let r = record(
            out.records.len(),
            element,
            (o.result, o.resources_consumed, duration_ms(o.duration)),
        );
        stopped = o.result == CheckResult::Stopped;
        out.results
            .push(entry(element, result_of(o.result), Some(r.id.clone())));
        out.records.push(r);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::SimulatedClock;
    use crate::solver_api::{CheckOutcome, InterruptHandle, Label, QueryError, SolverSession};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use verus_cov_model::ids::ObligationId;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::span::SpanMark;

    /// Proves the goal when one of the alternative Label sets is enabled.
    struct Proofs {
        proofs: Vec<LabelSet>,
        calls: Arc<Mutex<Vec<LabelSet>>>,
        fail_open: bool,
    }

    struct Session {
        proofs: Vec<LabelSet>,
        calls: Arc<Mutex<Vec<LabelSet>>>,
    }

    impl SolverSession for Session {
        fn initial_check(&mut self, _: Option<u64>, _: u32) -> CheckOutcome {
            unreachable!("the Replacement_Pass asks for no core")
        }

        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            _: Option<u64>,
            _: u32,
        ) -> CheckOutcome {
            self.calls.lock().unwrap().push(enabled.clone());
            let result = if self.proofs.iter().any(|p| p.is_subset(enabled)) {
                CheckResult::Unsat
            } else {
                CheckResult::Sat
            };
            CheckOutcome {
                result,
                core: None,
                resources_consumed: 7,
                duration: Duration::from_millis(1),
            }
        }

        fn interrupt_handle(&self) -> InterruptHandle {
            InterruptHandle::new()
        }
    }

    impl SolverProvider for Proofs {
        fn open(&mut self, q: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
            assert!(matches!(q, QueryRef::Obligation(_)));
            if self.fail_open {
                return Err(QueryError::Unavailable { reason: "x".into() });
            }
            Ok(Box::new(Session {
                proofs: self.proofs.clone(),
                calls: Arc::clone(&self.calls),
            }))
        }
    }

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    fn solver(proofs: &[&[&str]]) -> Proofs {
        Proofs {
            proofs: proofs.iter().map(|p| labels(p)).collect(),
            calls: Arc::default(),
            fail_open: false,
        }
    }

    fn obligation(final_core: &[&str]) -> ProofObligation {
        let mut o = ProofObligation::new(
            ObligationId::new("o"),
            ObligationKind::Postcondition,
            None,
            None,
            SpanMark::Unmapped,
        );
        o.initial_check = Some(CheckResult::Unsat);
        o.confirmation_check = Some(CheckResult::Unsat);
        o.baseline_cost = Some(1_000);
        o.final_core = Some(final_core.iter().map(|e| ElementId::new(*e)).collect());
        o
    }

    fn hyps(names: &[&str]) -> HypothesisMap {
        HypothesisMap {
            labels: names
                .iter()
                .map(|n| (ElementId::new(*n), Label::new(format!("L{n}"))))
                .collect(),
            ..HypothesisMap::default()
        }
    }

    const SETTINGS: CheckSettings = CheckSettings {
        seed: 1,
        cost_multiplier: 3.0,
    };

    fn run(
        solver: &mut Proofs,
        ob: &ProofObligation,
        all: &[&str],
        seconds: u64,
    ) -> ReplaceOutcome {
        let budget = TimeBudget::new(
            Duration::from_secs(seconds),
            Arc::new(SimulatedClock::new()),
        );
        let h = hyps(all);
        let ids: Vec<ElementId> = ob.final_core.clone().expect("a core").into_iter().collect();
        let check = CheckId::new("check:shrink:o:0");
        let necessary: Vec<(&ElementId, Option<&CheckId>)> =
            ids.iter().map(|e| (e, Some(&check))).collect();
        run_replacement_pass(
            solver,
            &ReplaceInput {
                obligation: ob,
                hypotheses: &h,
                necessary: &necessary,
                settings: &SETTINGS,
            },
            &budget,
        )
    }

    fn results(o: &ReplaceOutcome) -> Vec<(&str, Replacement)> {
        o.results
            .iter()
            .map(|r| (r.element.as_str(), r.result))
            .collect()
    }

    #[test]
    fn an_element_another_can_replace_is_replaceable() {
        // Two proofs: {a, b} and {a, c}. The pass kept a and b.
        let mut s = solver(&[&["La", "Lb"], &["La", "Lc"]]);
        let o = run(&mut s, &obligation(&["a", "b"]), &["a", "b", "c"], 100);
        assert_eq!(
            results(&o),
            [("a", Replacement::Needed), ("b", Replacement::Replaceable)]
        );
        // every Label but the element's own, each time from all of them
        assert_eq!(
            *s.calls.lock().unwrap(),
            [labels(&["Lb", "Lc"]), labels(&["La", "Lc"])]
        );
        assert_eq!(o.records.len(), 2);
        let ob = ObligationId::new("o");
        assert_eq!(o.records[1].id, check_ids::replacement(&ob, 1));
        assert_eq!(o.results[1].check, Some(o.records[1].id.clone()));
        assert_eq!(o.records[0].resource_limit, check_limit(3.0, 1_000));
        assert_eq!(o.records[1].disabled, ElementId::new("b"));
        assert!(o.results.iter().all(|r| r.reason.is_none()));
    }

    #[test]
    fn a_pass_that_removed_nothing_needs_no_check() {
        let mut s = solver(&[&["La", "Lb"]]);
        let o = run(&mut s, &obligation(&["a", "b"]), &["a", "b"], 100);
        assert!(s.calls.lock().unwrap().is_empty());
        assert!(o.records.is_empty());
        assert_eq!(
            results(&o),
            [("a", Replacement::Needed), ("b", Replacement::Needed)]
        );
        assert_eq!(o.results[0].check, Some(CheckId::new("check:shrink:o:0")));
    }

    #[test]
    fn a_query_that_cannot_be_opened_leaves_them_undecided() {
        let mut s = solver(&[&["La"]]);
        s.fail_open = true;
        let o = run(&mut s, &obligation(&["a"]), &["a", "b"], 100);
        assert_eq!(results(&o), [("a", Replacement::Undecided)]);
        assert_eq!(o.results[0].reason, Some(StatusReason::SolverError));
        assert_eq!(o.records.len(), 1);
    }

    #[test]
    fn an_exhausted_budget_leaves_the_rest_undecided() {
        let mut s = solver(&[&["La", "Lb"]]);
        let o = run(&mut s, &obligation(&["a", "b"]), &["a", "b", "c"], 0);
        assert!(s.calls.lock().unwrap().is_empty());
        assert_eq!(
            results(&o),
            [("a", Replacement::Undecided), ("b", Replacement::Undecided)]
        );
        assert!(
            o.results
                .iter()
                .all(|r| r.reason == Some(StatusReason::BudgetExhausted) && r.check.is_none())
        );
    }
}
