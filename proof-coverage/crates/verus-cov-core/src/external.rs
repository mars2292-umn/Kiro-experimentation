//! The External_Pass (Requirement 27): which ensures clauses of the
//! Tracked_Crates' functions the proof of a Proof_Obligation uses.
//!
//! In the Obligation_Query the Labels of the External_Elements are enabled,
//! so the Checks of Requirements 7 and 8 see their Hypotheses as they do
//! without tracking. The External_Pass runs afterwards, on the query that
//! declares those Labels ([`QueryRef::ExternalUse`]), with the Labels of the
//! Final_Core enabled throughout:
//!
//! 1. One Check with every External_Element's Label disabled. Unsat: none
//!    of them is used, each gets Unused, backed by that Check.
//! 2. Otherwise, with two or more of them, one Check of the whole query
//!    that asks Z3 for its core, and one Check with the Final_Core and the
//!    External_Elements of that core enabled. If the second is unsat, the
//!    External_Elements outside the core get Unused, backed by it: a query
//!    holds the ensures clauses of functions the proof never calls, and
//!    without this step each of them would come out Redundant.
//! 3. One Check per External_Element left, in identifier order, with its
//!    Label disabled and the others as the earlier Checks left them, as in
//!    a Shrinking_Pass: unsat gives Redundant and leaves the Label
//!    disabled, sat or incomplete gives Necessary, any other result gives
//!    Assumed_Necessary with that result. With one External_Element left,
//!    the Check of step 1 was this Check.
//!
//! The Checks use the Resource_Limit of a Shrink_Check and count against
//! the Time_Budget as Shrink_Checks do. An obligation without a defined
//! Final_Core runs none: each External_Element of its query gets
//! Assumed_Necessary with the reason that left the core undefined.

use crate::budget::TimeBudget;
use crate::check_ids;
use crate::checks::{CheckSettings, duration_ms};
use crate::driver_api::HypothesisMap;
use crate::solver_api::{Label, LabelSet, QueryRef, SolverProvider};
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::defaults::check_limit;
use verus_cov_model::external::ExternalElement;
use verus_cov_model::ids::{CheckId, ElementId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ProofObligation};
use verus_cov_model::status::{
    ASSUMED_REASON_PRECEDENCE, ElementStatus, ElementStatusEntry, ObligationStatus,
    ObligationStatusEntry, StatusReason,
};

/// The inputs of the External_Pass of one Proof_Obligation.
pub struct ExternalInput<'a> {
    /// The obligation after its own Checks.
    pub obligation: &'a ProofObligation,
    /// Its Label attribution; `None` when it could not be determined.
    pub hypotheses: Option<&'a HypothesisMap>,
    /// Whether the obligation is subject to Requirement 11.7.
    pub unsupported: bool,
    /// The External_Elements with a Hypothesis in its query, by Label; not
    /// empty.
    pub externals: &'a BTreeMap<Label, ElementId>,
    pub settings: &'a CheckSettings,
    pub shrinking_enabled: bool,
}

/// What the External_Pass of one obligation recorded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalOutcome {
    pub records: Vec<CheckRecord>,
    /// One per External_Element of the query, by element.
    pub statuses: Vec<ObligationStatusEntry>,
}

fn entry(
    ob: &ObligationId,
    element: &ElementId,
    status: ObligationStatus,
    check: Option<&CheckId>,
) -> ObligationStatusEntry {
    let check = status
        .has_supporting_check()
        .then(|| check.cloned())
        .flatten();
    ObligationStatusEntry::new(element.clone(), ob.clone(), status, check)
        .expect("a status with the supporting Check it requires")
}

fn assumed(reason: StatusReason) -> ObligationStatus {
    ObligationStatus::Assumed { reason }
}

/// The status a completed Check with one more Label disabled gives.
fn status_of(result: CheckResult) -> ObligationStatus {
    match result {
        CheckResult::Unsat => ObligationStatus::Redundant,
        CheckResult::Sat | CheckResult::Incomplete => ObligationStatus::Necessary,
        CheckResult::Unknown => assumed(StatusReason::Unknown),
        CheckResult::ResourceLimitExceeded => assumed(StatusReason::ResourceLimitExceeded),
        CheckResult::SolverError => assumed(StatusReason::SolverError),
        CheckResult::Stopped => assumed(StatusReason::BudgetExhausted),
    }
}

/// The result of the first Check of a pass.
fn result_of_first(out: &ExternalOutcome) -> CheckResult {
    out.records[0].result
}

/// Run the External_Pass of one Proof_Obligation.
pub fn run_external_pass(
    solver: &mut dyn SolverProvider,
    input: &ExternalInput<'_>,
    budget: &TimeBudget,
) -> ExternalOutcome {
    let ob = &input.obligation.id;
    let mut order: Vec<(&ElementId, &Label)> =
        input.externals.iter().map(|(l, e)| (e, l)).collect();
    order.sort();
    let all = |status: ObligationStatus, check: Option<&CheckId>| ExternalOutcome {
        records: Vec::new(),
        statuses: order
            .iter()
            .map(|(e, _)| entry(ob, e, status, check))
            .collect(),
    };

    // No defined Final_Core: no Check can tell a use from none.
    if input.unsupported {
        return all(assumed(StatusReason::UnsupportedFeature), None);
    }
    if !input
        .obligation
        .initial_check
        .is_some_and(CheckResult::is_unsat)
    {
        return all(
            assumed(StatusReason::InstrumentationDivergence),
            Some(&check_ids::initial(ob)),
        );
    }
    let (Some(final_core), Some(hypotheses), Some(baseline_cost)) = (
        input.obligation.final_core.as_ref(),
        input.hypotheses,
        input.obligation.baseline_cost,
    ) else {
        return all(
            assumed(StatusReason::CoreNotConfirmed),
            Some(&check_ids::confirmation(ob)),
        );
    };
    if !input.shrinking_enabled {
        return all(assumed(StatusReason::ShrinkingDisabled), None);
    }
    let base: LabelSet = final_core
        .iter()
        .filter_map(|e| hypotheses.labels.get(e).cloned())
        .collect();
    let limit = check_limit(input.settings.cost_multiplier, baseline_cost);
    // `whole`: the Check of the whole query, with every Label enabled.
    let record =
        |n: usize, enabled: &BTreeSet<&ElementId>, whole: bool, data: (CheckResult, u64, u64)| {
            let own: Vec<&ElementId> = if whole {
                hypotheses.labels.keys().collect()
            } else {
                final_core.iter().collect()
            };
            let mut labels: Vec<ElementId> = own
                .into_iter()
                .chain(enabled.iter().copied())
                .cloned()
                .collect();
            labels.sort();
            labels.dedup();
            CheckRecord::for_obligation(
                check_ids::external(ob, n),
                CheckKind::Shrink,
                ob.clone(),
                CheckOutcomeData {
                    enabled_labels: labels,
                    result: data.0,
                    resource_limit: Some(limit),
                    resources_consumed: data.1,
                    duration_ms: data.2,
                },
            )
        };

    let mut session = match solver.open(QueryRef::ExternalUse(ob)) {
        Ok(s) => s,
        Err(_) => {
            let enabled: BTreeSet<&ElementId> = order.iter().map(|(e, _)| *e).collect();
            let r = record(0, &enabled, false, (CheckResult::SolverError, 0, 0));
            let mut out = all(assumed(StatusReason::SolverError), Some(&r.id));
            out.records.push(r);
            return out;
        }
    };

    let mut out = ExternalOutcome::default();
    // The Labels still enabled, and the External_Elements settled so far.
    let mut working: BTreeMap<&ElementId, &Label> = order.iter().copied().collect();
    let mut settled: BTreeMap<&ElementId, (ObligationStatus, Option<CheckId>)> = BTreeMap::new();
    let labels_of = |kept: &BTreeSet<&ElementId>| -> LabelSet {
        base.iter()
            .cloned()
            .chain(
                order
                    .iter()
                    .filter(|(e, _)| kept.contains(e))
                    .map(|(_, l)| (*l).clone()),
            )
            .collect()
    };
    // One Check with the External_Elements `kept` enabled, or `None` when
    // the Time_Budget stopped it or let none start.
    let mut n = 0;
    let mut run = |session: &mut Box<dyn crate::solver_api::SolverSession>,
                   out: &mut ExternalOutcome,
                   kept: &BTreeSet<&ElementId>,
                   core: bool|
     -> Option<(CheckId, CheckResult, Option<LabelSet>)> {
        let permit = budget.begin_shrink_check(&session.interrupt_handle())?;
        let o = if core {
            session.initial_check(Some(limit), input.settings.seed)
        } else {
            session.check_with_labels(&labels_of(kept), Some(limit), input.settings.seed)
        };
        budget.end_shrink_check(permit);
        let r = record(
            n,
            kept,
            core,
            (o.result, o.resources_consumed, duration_ms(o.duration)),
        );
        n += 1;
        let id = r.id.clone();
        out.records.push(r);
        (o.result != CheckResult::Stopped).then_some((id, o.result, o.core))
    };

    'pass: {
        // Step 1: none of them enabled.
        let none = BTreeSet::new();
        let Some((first, result, _)) = run(&mut session, &mut out, &none, false) else {
            break 'pass;
        };
        if result.is_unsat() {
            for (e, _) in &order {
                settled.insert(*e, (ObligationStatus::Unused, Some(first.clone())));
            }
            break 'pass;
        }
        if order.len() > 1 {
            // Step 2: the ones in Z3's core of the whole query, once a Check
            // confirms that the Final_Core and they suffice.
            let everything: BTreeSet<&ElementId> = order.iter().map(|(e, _)| *e).collect();
            let Some((_, result, core)) = run(&mut session, &mut out, &everything, true) else {
                break 'pass;
            };
            if let (true, Some(core)) = (result.is_unsat(), core) {
                let inside: BTreeSet<&ElementId> = order
                    .iter()
                    .filter(|(_, l)| core.contains(*l))
                    .map(|(e, _)| *e)
                    .collect();
                if !inside.is_empty() && inside.len() < order.len() {
                    let Some((id, result, _)) = run(&mut session, &mut out, &inside, false) else {
                        break 'pass;
                    };
                    if result.is_unsat() {
                        for (e, _) in &order {
                            if !inside.contains(e) {
                                working.remove(e);
                                settled.insert(*e, (ObligationStatus::Unused, Some(id.clone())));
                            }
                        }
                    }
                }
            }
        }
        // Alone, the Check of step 1 was its Check.
        if working.len() == 1 {
            let e = *working.keys().next().expect("one");
            settled.insert(e, (status_of(result_of_first(&out)), Some(first)));
            break 'pass;
        }
        // Step 3: one each, as in a Shrinking_Pass.
        for (e, _) in &order {
            if !working.contains_key(e) {
                continue;
            }
            let kept: BTreeSet<&ElementId> = working.keys().copied().filter(|k| k != e).collect();
            let Some((id, result, _)) = run(&mut session, &mut out, &kept, false) else {
                break 'pass;
            };
            if result.is_unsat() {
                working.remove(e);
            }
            settled.insert(*e, (status_of(result), Some(id)));
        }
    }
    out.statuses = order
        .iter()
        .map(|(e, _)| match settled.get(e) {
            Some((status, check)) => entry(ob, e, *status, check.as_ref()),
            // Stopped, or never started (Requirement 9.3).
            None => entry(ob, e, assumed(StatusReason::BudgetExhausted), None),
        })
        .collect();
    out
}

/// The Element_Statuses of the External_Elements, three each, by element
/// and category, with the rule of Requirement 11 for a Checked
/// Source_Element: Necessary if some Obligation_Status of the category is;
/// else Assumed_Necessary with the first reason in the precedence order;
/// else Assumed_Necessary if an obligation of the category has an
/// Unattributed_Hypothesis or undetermined Hypotheses (`unattributed`
/// holds those categories); else Redundant, Unused, or Unused with
/// no_hypothesis_occurrence.
pub fn external_element_statuses(
    elements: &[ExternalElement],
    obligations: &[ProofObligation],
    statuses: &[ObligationStatusEntry],
    unattributed: &BTreeSet<ObligationCategory>,
) -> Vec<ElementStatusEntry> {
    let category: BTreeMap<&ObligationId, ObligationCategory> =
        obligations.iter().map(|o| (&o.id, o.category)).collect();
    let mut by: BTreeMap<(&ElementId, ObligationCategory), Vec<ObligationStatus>> = BTreeMap::new();
    for s in statuses {
        if let Some(c) = category.get(&s.obligation) {
            by.entry((&s.element, *c)).or_default().push(s.status);
        }
    }
    let mut out = Vec::with_capacity(elements.len() * 3);
    for el in elements {
        for c in ObligationCategory::ALL {
            let own = by.get(&(&el.id, c)).map(Vec::as_slice).unwrap_or(&[]);
            let reasons: BTreeSet<StatusReason> = own.iter().filter_map(|s| s.reason()).collect();
            let status = if own.contains(&ObligationStatus::Necessary) {
                ElementStatus::Necessary
            } else if let Some(r) = ASSUMED_REASON_PRECEDENCE
                .iter()
                .find(|r| reasons.contains(r))
            {
                ElementStatus::Assumed { reason: *r }
            } else if unattributed.contains(&c) {
                ElementStatus::Assumed {
                    reason: StatusReason::UnattributedHypothesis,
                }
            } else if own.contains(&ObligationStatus::Redundant) {
                ElementStatus::Redundant
            } else if own.contains(&ObligationStatus::Unused) {
                ElementStatus::Unused { reason: None }
            } else {
                ElementStatus::Unused {
                    reason: Some(StatusReason::NoHypothesisOccurrence),
                }
            };
            out.push(ElementStatusEntry {
                element: el.id.clone(),
                category: c,
                status,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::SimulatedClock;
    use crate::solver_api::{CheckOutcome, InterruptHandle, QueryError, SolverSession};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::span::SpanMark;

    /// A solver whose answer is unsat exactly when every Label of `needs`
    /// is enabled; it records what each Check enabled.
    struct Needs {
        needs: LabelSet,
        /// The core of the whole query; `None` for `needs`.
        core: Option<LabelSet>,
        calls: Arc<Mutex<Vec<LabelSet>>>,
        fail_open: bool,
    }

    impl Needs {
        fn calls(&self) -> Vec<LabelSet> {
            self.calls.lock().unwrap().clone()
        }
    }

    struct Session {
        needs: LabelSet,
        core: LabelSet,
        calls: Arc<Mutex<Vec<LabelSet>>>,
    }

    impl SolverSession for Session {
        fn initial_check(&mut self, _: Option<u64>, _: u32) -> CheckOutcome {
            self.calls.lock().unwrap().push(labels(&["whole"]));
            CheckOutcome {
                result: CheckResult::Unsat,
                core: Some(self.core.clone()),
                resources_consumed: 7,
                duration: Duration::from_millis(1),
            }
        }

        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            _: Option<u64>,
            _: u32,
        ) -> CheckOutcome {
            self.calls.lock().unwrap().push(enabled.clone());
            let result = if self.needs.is_subset(enabled) {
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

    impl SolverProvider for Needs {
        fn open(&mut self, q: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
            assert!(matches!(q, QueryRef::ExternalUse(_)));
            if self.fail_open {
                return Err(QueryError::Unavailable { reason: "x".into() });
            }
            Ok(Box::new(Session {
                needs: self.needs.clone(),
                core: self.core.clone().unwrap_or_else(|| self.needs.clone()),
                calls: Arc::clone(&self.calls),
            }))
        }
    }

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    fn obligation(final_core: Option<&[&str]>) -> ProofObligation {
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
        o.final_core = final_core.map(|c| c.iter().map(|e| ElementId::new(*e)).collect());
        o
    }

    fn hyps() -> HypothesisMap {
        HypothesisMap {
            labels: [("a", "La"), ("b", "Lb")]
                .into_iter()
                .map(|(e, l)| (ElementId::new(e), Label::new(l)))
                .collect(),
            ..HypothesisMap::default()
        }
    }

    fn externals(names: &[&str]) -> BTreeMap<Label, ElementId> {
        names
            .iter()
            .map(|n| {
                (
                    Label::new(format!("X{n}")),
                    ElementId::new(format!("extern:{n}")),
                )
            })
            .collect()
    }

    const SETTINGS: CheckSettings = CheckSettings {
        seed: 1,
        cost_multiplier: 3.0,
    };

    fn run(
        solver: &mut Needs,
        ob: &ProofObligation,
        ext: &BTreeMap<Label, ElementId>,
    ) -> ExternalOutcome {
        let clock = SimulatedClock::new();
        let budget = TimeBudget::new(Duration::from_secs(100), Arc::new(clock));
        let h = hyps();
        run_external_pass(
            solver,
            &ExternalInput {
                obligation: ob,
                hypotheses: Some(&h),
                unsupported: false,
                externals: ext,
                settings: &SETTINGS,
                shrinking_enabled: true,
            },
            &budget,
        )
    }

    fn statuses(o: &ExternalOutcome) -> Vec<(&str, ObligationStatus)> {
        o.statuses
            .iter()
            .map(|s| (s.element.as_str(), s.status))
            .collect()
    }

    fn solver(needs: &[&str]) -> Needs {
        Needs {
            needs: labels(needs),
            core: None,
            calls: Arc::default(),
            fail_open: false,
        }
    }

    #[test]
    fn one_check_shows_that_none_is_used() {
        let mut s = solver(&["La"]);
        let o = run(&mut s, &obligation(Some(&["a"])), &externals(&["1", "2"]));
        // the Final_Core enabled, every External_Element disabled
        assert_eq!(s.calls(), [labels(&["La"])]);
        assert_eq!(
            statuses(&o),
            [
                ("extern:1", ObligationStatus::Unused),
                ("extern:2", ObligationStatus::Unused)
            ]
        );
        assert_eq!(o.records.len(), 1);
        assert_eq!(
            o.records[0].id,
            check_ids::external(&ObligationId::new("o"), 0)
        );
        assert_eq!(
            o.statuses[0].supporting_check,
            Some(o.records[0].id.clone())
        );
        assert_eq!(o.records[0].resource_limit, Some(check_limit(3.0, 1_000)));
    }

    #[test]
    fn the_ones_outside_the_core_are_unused() {
        let mut s = solver(&["La", "X2"]);
        let o = run(
            &mut s,
            &obligation(Some(&["a"])),
            &externals(&["1", "2", "3"]),
        );
        assert_eq!(
            s.calls(),
            [
                labels(&["La"]),       // all disabled: not unsat
                labels(&["whole"]),    // the core: La and X2
                labels(&["La", "X2"]), // the core suffices
            ]
        );
        // 2 is the only one left: the first Check was its Check
        assert_eq!(
            statuses(&o),
            [
                ("extern:1", ObligationStatus::Unused),
                ("extern:2", ObligationStatus::Necessary),
                ("extern:3", ObligationStatus::Unused)
            ]
        );
        assert_eq!(
            o.statuses[0].supporting_check,
            Some(o.records[2].id.clone())
        );
        assert_eq!(
            o.statuses[1].supporting_check,
            Some(o.records[0].id.clone())
        );
        // the records name the enabled Labels: of the whole query, every one
        assert_eq!(
            o.records[1].enabled_labels,
            ["a", "b", "extern:1", "extern:2", "extern:3"].map(ElementId::new)
        );
        assert_eq!(
            o.records[2].enabled_labels,
            ["a", "extern:2"].map(ElementId::new)
        );
    }

    #[test]
    fn one_in_the_core_that_is_not_needed_is_redundant() {
        let mut s = Needs {
            core: Some(labels(&["La", "X1", "X2"])),
            ..solver(&["La", "X2"])
        };
        let o = run(
            &mut s,
            &obligation(Some(&["a"])),
            &externals(&["1", "2", "3"]),
        );
        assert_eq!(
            s.calls(),
            [
                labels(&["La"]),
                labels(&["whole"]),
                labels(&["La", "X1", "X2"]), // the core suffices
                labels(&["La", "X2"]),       // without 1: unsat
                labels(&["La"]),             // without 2 (and 1): not unsat
            ]
        );
        assert_eq!(
            statuses(&o),
            [
                ("extern:1", ObligationStatus::Redundant),
                ("extern:2", ObligationStatus::Necessary),
                ("extern:3", ObligationStatus::Unused)
            ]
        );
    }

    #[test]
    fn a_core_that_does_not_suffice_settles_nothing() {
        // Z3's core of the whole query rests on a Label outside the
        // Final_Core in place of X2
        let mut s = Needs {
            core: Some(labels(&["La", "Lb", "X3"])),
            ..solver(&["La", "X2"])
        };
        let o = run(
            &mut s,
            &obligation(Some(&["a"])),
            &externals(&["1", "2", "3"]),
        );
        assert_eq!(
            s.calls(),
            [
                labels(&["La"]),
                labels(&["whole"]),
                labels(&["La", "X3"]),       // the core does not suffice
                labels(&["La", "X2", "X3"]), // without 1: unsat
                labels(&["La", "X3"]),       // without 2: not unsat
                labels(&["La", "X2"]),       // without 3 (and 1): unsat
            ]
        );
        assert_eq!(
            statuses(&o),
            [
                ("extern:1", ObligationStatus::Redundant),
                ("extern:2", ObligationStatus::Necessary),
                ("extern:3", ObligationStatus::Redundant)
            ]
        );
    }

    #[test]
    fn a_single_external_element_takes_one_check() {
        for (needs, status) in [
            (&["La"][..], ObligationStatus::Unused),
            (&["La", "X1"][..], ObligationStatus::Necessary),
        ] {
            let mut s = solver(needs);
            let o = run(&mut s, &obligation(Some(&["a"])), &externals(&["1"]));
            assert_eq!(s.calls().len(), 1);
            assert_eq!(statuses(&o), [("extern:1", status)]);
        }
    }

    #[test]
    fn without_a_final_core_no_check_runs() {
        let assumed = |reason| ObligationStatus::Assumed { reason };
        let ext = externals(&["1"]);
        let mut s = solver(&[]);

        let mut diverged = obligation(None);
        diverged.initial_check = Some(CheckResult::Unknown);
        let o = run(&mut s, &diverged, &ext);
        assert_eq!(
            statuses(&o),
            [("extern:1", assumed(StatusReason::InstrumentationDivergence))]
        );

        let o = run(&mut s, &obligation(None), &ext);
        assert_eq!(
            statuses(&o),
            [("extern:1", assumed(StatusReason::CoreNotConfirmed))]
        );
        assert!(s.calls().is_empty());

        let mut broken = Needs {
            fail_open: true,
            ..solver(&[])
        };
        let o = run(&mut broken, &obligation(Some(&["a"])), &ext);
        assert_eq!(
            statuses(&o),
            [("extern:1", assumed(StatusReason::SolverError))]
        );
        assert_eq!(o.records.len(), 1);
    }

    #[test]
    fn element_statuses_follow_the_strongest_obligation_status() {
        let el = |n: &str| ExternalElement {
            id: ElementId::new(format!("extern:{n}")),
            kind: Default::default(),
            crate_name: "c".into(),
            function: "c::f".into(),
            index: 0,
            default_ensures: false,
            file: "src/lib.rs".into(),
            start_line: 1,
            start_col: 1,
            end_line: 1,
            end_col: 2,
        };
        let ob = obligation(Some(&["a"]));
        let st = |n: &str, status| {
            entry(
                &ob.id,
                &ElementId::new(format!("extern:{n}")),
                status,
                Some(&check_ids::external(&ob.id, 0)),
            )
        };
        let out = external_element_statuses(
            &[el("1"), el("2"), el("3")],
            std::slice::from_ref(&ob),
            &[
                st("1", ObligationStatus::Necessary),
                st("2", ObligationStatus::Unused),
            ],
            &BTreeSet::new(),
        );
        let of = |n: &str, c| {
            out.iter()
                .find(|s| s.element.as_str() == format!("extern:{n}") && s.category == c)
                .unwrap()
                .status
        };
        let cat = ob.category;
        assert_eq!(out.len(), 9);
        assert_eq!(of("1", cat), ElementStatus::Necessary);
        assert_eq!(of("2", cat), ElementStatus::Unused { reason: None });
        assert_eq!(
            of("3", cat),
            ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence)
            }
        );
        // an Unattributed_Hypothesis in the category leaves nothing unused
        let out = external_element_statuses(
            &[el("2")],
            std::slice::from_ref(&ob),
            &[st("2", ObligationStatus::Unused)],
            &[cat].into_iter().collect(),
        );
        assert_eq!(
            out.iter().find(|s| s.category == cat).unwrap().status,
            ElementStatus::Assumed {
                reason: StatusReason::UnattributedHypothesis
            }
        );
    }
}
