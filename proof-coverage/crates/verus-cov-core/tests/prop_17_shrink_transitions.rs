// Feature: verus-cov, Property 17: Shrink_Check transitions follow the oracle result
//
// For all scripted oracles, each Shrink_Check that returns Unsat removes only
// the processed Label from the Working_Core and marks it Redundant, whatever
// core it returns, and when that core omits other enabled Labels those Labels
// stay in the Working_Core and receive no status from that core; Sat keeps
// the Label and marks it Necessary; Unknown/ResourceLimitExceeded/SolverError
// keep the Label and mark it Assumed_Necessary with that result as the
// reason.
// Validates: Requirements 8.5, 8.6, 8.7, 8.8
//
// The obligations and their scripts come from G-obligation and G-oracle in
// arbitrary mode, so any result can follow any Label set. Most obligations
// get an unsat Initial_Check and Confirmation_Check forced into their
// script, so the Shrinking_Pass runs; every other Label set keeps its
// arbitrary outcome. The mock session withholds cores when none is
// requested, so the harness hands back the scripted core of every unsat
// Shrink_Check: a random subset of the enabled Labels, which the pass must
// ignore. One Time_Budget, on a simulated clock, serves the whole run.
//
// The oracle replays the solver's call log: it keeps its own Working_Core,
// derives each Label's expected status from the result of that Label's
// Shrink_Check, and derives from the charged durations whether the budget
// allowed a Shrink_Check to start. It shares no code with `shrink.rs`.
// Stopped and not-started Shrink_Checks (Requirement 9.3) are checked too,
// since the pass must continue past every result while the budget lasts
// (Requirement 8.14).

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;
use verus_cov_core::budget::{SimulatedClock, TimeBudget};
use verus_cov_core::checks::{
    CheckSettings, InitialChecks, NextStep, run_initial_and_confirmation,
};
use verus_cov_core::shrink::{
    LabelShrink, ShrinkInput, ShrinkOutcome, Shrinking, run_shrinking_pass,
};
use verus_cov_core::solver_api::{
    CheckOutcome, InterruptHandle, Label, LabelSet, QueryRef, SolverProvider, SolverSession,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::status::{ObligationStatus, StatusReason};
use verus_cov_testkit::gen_obligation::{ObligationParams, ObligationSet, obligation_set};
use verus_cov_testkit::gen_oracle::{Oracle, OracleParams, oracle_for};
use verus_cov_testkit::mock_solver::{Call, CallKind, QueryKey, Scripted, SessionScript};

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Case {
    set: ObligationSet,
    oracle: Oracle,
    /// The Time_Budget; `None` for one that never runs out.
    budget_ms: Option<u64>,
    settings: CheckSettings,
}

/// For each obligation: whether to force a confirmed Initial_Core, the core
/// as bits over its Labels, and the forced checks' resources and duration.
type Force = (bool, u32, u64, u64);

fn bits_of(labels: &LabelSet, bits: u32) -> LabelSet {
    labels
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, l)| l.clone())
        .collect()
}

fn force(oracle: &mut Oracle, set: &ObligationSet, forces: &[Force]) {
    for (case, &(on, bits, resources, ms)) in set.obligations.iter().zip(forces) {
        if !on {
            continue;
        }
        let all = case.labels();
        let core = bits_of(&all, bits);
        let s = oracle.scripts.get_mut(case.id()).expect("scripted");
        let timed = |o: Scripted| o.resources(resources).duration(Duration::from_millis(ms));
        // The Confirmation_Check first: when the core is every Label, the
        // Initial_Check's entry, with its core, must win.
        s.script = s
            .script
            .clone()
            .on(core.clone(), timed(Scripted::unsat()))
            .on(all, timed(Scripted::unsat().core(core)));
    }
}

fn case() -> impl Strategy<Value = Case> {
    (
        obligation_set(ObligationParams::default()),
        prop::option::weighted(0.5, 0u64..400),
        any::<u32>(),
        1.0f64..4.0,
    )
        .prop_flat_map(|(set, budget_ms, seed, cost_multiplier)| {
            let n = set.obligations.len();
            let forces = prop::collection::vec(
                (
                    prop::bool::weighted(0.85),
                    any::<u32>(),
                    1u64..1_000,
                    0u64..50,
                ),
                n,
            );
            let oracle = oracle_for(&set, OracleParams::arbitrary());
            (Just(set), oracle, forces).prop_map(move |(set, mut oracle, forces)| {
                force(&mut oracle, &set, &forces);
                Case {
                    set,
                    oracle,
                    budget_ms,
                    settings: CheckSettings {
                        seed,
                        cost_multiplier,
                    },
                }
            })
        })
}

/// The mock session, except that an unsat Shrink_Check hands back the core
/// its script names (the mock returns cores only when one is requested).
struct WithCores {
    inner: Box<dyn SolverSession>,
    script: SessionScript,
}

impl SolverSession for WithCores {
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
        self.inner.initial_check(rlimit, seed)
    }

    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        let mut out = self.inner.check_with_labels(enabled, rlimit, seed);
        if out.result == CheckResult::Unsat {
            out.core = Some(
                self.script
                    .outcomes
                    .get(enabled)
                    .and_then(|s| s.core.clone())
                    .unwrap_or_default(),
            );
        }
        out
    }

    fn interrupt_handle(&self) -> InterruptHandle {
        self.inner.interrupt_handle()
    }
}

struct Pass {
    id: ObligationId,
    initial: InitialChecks,
    shrink: Option<ShrinkOutcome>,
    calls: Vec<Call>,
}

struct Run {
    passes: Vec<Pass>,
    limit: Duration,
}

fn run(c: &Case) -> Run {
    let clock = SimulatedClock::new();
    let mut solver = c.oracle.solver();
    solver.with_clock(clock.clone());
    let limit = c
        .budget_ms
        .map_or(Duration::from_secs(1 << 40), Duration::from_millis);
    let mut budget = TimeBudget::new(limit, Arc::new(clock));
    let spans = c.set.spans();
    let element_span = |e: &ElementId| spans.get(e).cloned().flatten();
    let mut passes = Vec::new();
    for case in &c.set.obligations {
        let id = case.id().clone();
        let inner = solver.open(QueryRef::Obligation(&id)).expect("scripted");
        let mut session = WithCores {
            inner,
            script: c.oracle.scripts[&id].script.clone(),
        };
        let initial = run_initial_and_confirmation(
            &mut session,
            &id,
            &case.hypotheses,
            case.normal_rlimit,
            &c.settings,
        );
        let shrink = match &initial.next {
            NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } => Some(
                run_shrinking_pass(
                    &mut session,
                    &ShrinkInput {
                        obligation: &id,
                        initial_core,
                        baseline_cost: *baseline_cost,
                        confirmation_check,
                        hypotheses: &case.hypotheses,
                        element_span: &element_span,
                        settings: &c.settings,
                        unconfirmed_core: None,
                    },
                    Shrinking::Enabled {
                        budget: &mut budget,
                    },
                )
                .expect("no invariant violation"),
            ),
            _ => None,
        };
        let calls = solver.calls_for(&QueryKey::Obligation(id.clone()));
        passes.push(Pass {
            id,
            initial,
            shrink,
            calls,
        });
    }
    Run { passes, limit }
}

// ---------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------

/// The status a Label gets from its Shrink_Check's result (8.5, 8.7, 8.8)
/// or from a stop (9.3).
fn expected_status(result: CheckResult) -> ObligationStatus {
    let assumed = |reason| ObligationStatus::Assumed { reason };
    match result {
        CheckResult::Unsat => ObligationStatus::Redundant,
        // Incomplete: Z3 gave up, which Verus reports as a failure (8.7).
        CheckResult::Sat | CheckResult::Incomplete => ObligationStatus::Necessary,
        CheckResult::Unknown => assumed(StatusReason::Unknown),
        CheckResult::ResourceLimitExceeded => assumed(StatusReason::ResourceLimitExceeded),
        CheckResult::SolverError => assumed(StatusReason::SolverError),
        CheckResult::Stopped => assumed(StatusReason::BudgetExhausted),
    }
}

#[derive(Default)]
struct Seen {
    passes: usize,
    results: BTreeMap<String, usize>,
    unsat_core_omits_labels: usize,
    not_started: usize,
    budget_stops: usize,
}

/// Check every Shrinking_Pass of `run` against the call log; `charged` is
/// the Shrink_Check time charged to the budget so far.
fn check(c: &Case, r: &Run, seen: &mut Seen) -> Result<(), TestCaseError> {
    let mut charged = Duration::ZERO;
    for p in &r.passes {
        let case = c.set.obligation(&p.id).unwrap();
        let element_of = |l: &Label| case.hypotheses.element_of(l).cloned().unwrap();
        let Some(out) = &p.shrink else {
            // No pass, no Shrink_Check: the Initial and maybe the
            // Confirmation_Check only.
            prop_assert!(
                p.calls.len() <= 2,
                "{}: {} calls",
                p.id.as_str(),
                p.calls.len()
            );
            continue;
        };
        seen.passes += 1;
        let NextStep::Confirmed { initial_core, .. } = &p.initial.next else {
            unreachable!("a pass runs only after a confirmed core");
        };
        prop_assert_eq!(p.calls[0].kind, CallKind::InitialCheck);
        let shrink_calls = &p.calls[2..];
        let mut working = initial_core.labels.clone();
        let mut next_call = 0;
        for lo in &out.labels {
            let (status, support) = lo.status();
            if lo.shrink == LabelShrink::NotStarted {
                // A Shrink_Check is not started only when the budget is
                // exhausted (9.7); otherwise the pass goes on (8.14).
                prop_assert!(
                    charged >= r.limit,
                    "{}: {:?} not started",
                    p.id.as_str(),
                    lo.label
                );
                prop_assert_eq!(&status, &expected_status(CheckResult::Stopped));
                prop_assert_eq!(support, None);
                seen.not_started += 1;
                continue;
            }
            prop_assert!(
                charged < r.limit,
                "a Shrink_Check started after the budget ran out"
            );
            let call = shrink_calls
                .get(next_call)
                .ok_or_else(|| TestCaseError::fail("a Label outcome without a Shrink_Check"))?;
            next_call += 1;
            prop_assert_eq!(call.kind, CallKind::CheckWithLabels);
            // The processed Label alone is disabled.
            prop_assert!(
                working.contains(&lo.label),
                "{:?} is not in the Working_Core",
                lo.label
            );
            let mut want_enabled = working.clone();
            want_enabled.remove(&lo.label);
            prop_assert_eq!(&call.enabled, &want_enabled);

            let result = call.outcome.result;
            *seen.results.entry(format!("{result:?}")).or_insert(0) += 1;
            let record = out
                .records
                .iter()
                .find(|rec| match &lo.shrink {
                    LabelShrink::Completed { check, .. } | LabelShrink::Stopped { check } => {
                        &rec.id == check
                    }
                    _ => false,
                })
                .ok_or_else(|| TestCaseError::fail("no record for the Shrink_Check"))?;
            prop_assert_eq!(record.result, result);
            let mut enabled_elements: Vec<ElementId> =
                call.enabled.iter().map(&element_of).collect();
            enabled_elements.sort();
            prop_assert_eq!(&record.enabled_labels, &enabled_elements);

            match result {
                CheckResult::Stopped => {
                    prop_assert_eq!(
                        &lo.shrink,
                        &LabelShrink::Stopped {
                            check: record.id.clone()
                        }
                    );
                    prop_assert_eq!(support, None);
                    let scripted = c.oracle.outcome(&p.id, &call.enabled).unwrap();
                    if scripted.result != CheckResult::Stopped {
                        // Only the budget stops a Check scripted otherwise.
                        prop_assert!(charged + scripted.duration > r.limit);
                        seen.budget_stops += 1;
                    }
                }
                _ => {
                    prop_assert_eq!(
                        &lo.shrink,
                        &LabelShrink::Completed {
                            result,
                            check: record.id.clone()
                        }
                    );
                    prop_assert_eq!(support, Some(record.id.clone()));
                }
            }
            prop_assert_eq!(&status, &expected_status(result), "{:?}", lo.label);

            if result == CheckResult::Unsat {
                // Only the processed Label leaves, whatever core came back.
                let scripted_core = c
                    .oracle
                    .outcome(&p.id, &call.enabled)
                    .and_then(|s| s.core.clone())
                    .unwrap_or_default();
                if scripted_core != call.enabled {
                    seen.unsat_core_omits_labels += 1;
                }
                working.remove(&lo.label);
            }
            charged += call.outcome.duration;
        }
        prop_assert_eq!(
            next_call,
            shrink_calls.len(),
            "a Shrink_Check without a Label outcome"
        );
        prop_assert_eq!(out.records.len(), shrink_calls.len());
        prop_assert_eq!(&out.final_core.labels, &working, "{}", p.id.as_str());
        let mut final_elements: Vec<ElementId> = working.iter().map(&element_of).collect();
        final_elements.sort();
        prop_assert_eq!(&out.final_core.elements, &final_elements);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn shrink_check_transitions_follow_the_result(c in case()) {
        let r = run(&c);
        check(&c, &r, &mut Seen::default())?;
    }
}

/// The generated runs reach every result, unsat Shrink_Checks whose core
/// omits enabled Labels, and both ways the budget cuts a pass.
#[test]
fn the_runs_cover_every_transition() {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut seen = Seen::default();
    for _ in 0..300 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let r = run(&c);
        check(&c, &r, &mut seen).unwrap();
    }
    assert!(seen.passes >= 100, "only {} passes", seen.passes);
    for result in [
        CheckResult::Unsat,
        CheckResult::Sat,
        CheckResult::Unknown,
        CheckResult::Incomplete,
        CheckResult::ResourceLimitExceeded,
        CheckResult::SolverError,
        CheckResult::Stopped,
    ] {
        let n = seen
            .results
            .get(&format!("{result:?}"))
            .copied()
            .unwrap_or(0);
        assert!(n >= 10, "{result:?} seen {n} times");
    }
    assert!(
        seen.unsat_core_omits_labels >= 10,
        "{}",
        seen.unsat_core_omits_labels
    );
    assert!(seen.not_started >= 10, "{}", seen.not_started);
    assert!(seen.budget_stops >= 5, "{}", seen.budget_stops);
}
