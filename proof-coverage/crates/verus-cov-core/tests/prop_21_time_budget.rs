// Feature: verus-cov, Property 21: Time-budget accounting and the stopped result
//
// For all runs, only Shrink_Checks are charged to the Time_Budget, never an
// Initial_Check or Confirmation_Check; the charged time equals the sum of
// the durations the session reports for the Shrink_Checks; a Shrink_Check in
// flight at the deadline is stopped within the stop latency and recorded as
// stopped; no Shrink_Check starts once the budget is exhausted, and the
// Labels not reached get budget_exhausted; statuses from Shrink_Checks that
// were not stopped are kept; the budget is reported exhausted whenever a
// Shrink_Check was stopped or not started; a zero budget runs no
// Shrink_Check; and with shrinking disabled no Shrink_Check runs and every
// Initial_Core element is Assumed_Necessary(shrinking_disabled).
// Validates: Requirements 9.1, 9.3, 9.6, 9.7, 9.8
//
// The obligations and their scripts come from G-obligation and G-oracle in
// arbitrary mode, with most obligations forced to an unsat Initial_Check and
// Confirmation_Check so the Shrinking_Pass runs. Scripted durations are long
// enough against the budget that Shrink_Checks are cut in flight. A scripted
// `stopped` result is rewritten to `unknown`: here only the budget stops a
// Check (Property 17 covers a stop the solver reports by itself). The mock
// session takes a random stop latency up to TIME_BUDGET_STOP_LATENCY. One
// Time_Budget, on a simulated clock, serves every obligation of the run.
//
// The oracle replays the solver's call log with its own running total of
// charged time: from the remaining budget and each Shrink_Check's scripted
// duration it decides whether the Check may start, whether the deadline
// falls inside it, and what the budget must report. It shares no code with
// `budget.rs` or `shrink.rs`.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use verus_cov_core::budget::{SimulatedClock, TIME_BUDGET_STOP_LATENCY, TimeBudget};
use verus_cov_core::checks::{
    CheckSettings, InitialChecks, NextStep, run_initial_and_confirmation,
};
use verus_cov_core::shrink::{
    LabelShrink, ShrinkInput, ShrinkOutcome, Shrinking, run_shrinking_pass,
};
use verus_cov_core::solver_api::{LabelSet, QueryRef, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::status::{ObligationStatus, StatusReason};
use verus_cov_testkit::gen_obligation::{ObligationParams, ObligationSet, obligation_set};
use verus_cov_testkit::gen_oracle::{Oracle, OracleParams, oracle_for};
use verus_cov_testkit::mock_solver::{Call, CallKind, QueryKey, Scripted};

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Mode {
    /// Shrinking disabled (Requirement 9.6).
    Disabled,
    /// Shrinking enabled with this Time_Budget, in milliseconds.
    Budget(u64),
}

#[derive(Debug, Clone)]
struct Case {
    set: ObligationSet,
    oracle: Oracle,
    mode: Mode,
    /// How long the mock session takes to honour a stop request.
    stop_latency: Duration,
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

/// Rewrite every scripted `stopped` outcome to `unknown`, so only the
/// budget stops a Check.
fn no_scripted_stops(oracle: &mut Oracle) {
    for s in oracle.scripts.values_mut() {
        for o in s
            .script
            .outcomes
            .values_mut()
            .chain(std::iter::once(&mut s.script.fallback))
        {
            if o.result == CheckResult::Stopped {
                o.result = CheckResult::Unknown;
            }
        }
    }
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

fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![
        1 => Just(Mode::Disabled),
        1 => Just(Mode::Budget(0)),
        6 => (1u64..600).prop_map(Mode::Budget),
        1 => Just(Mode::Budget(1 << 40)),
    ]
}

fn case() -> impl Strategy<Value = Case> {
    (
        obligation_set(ObligationParams::default()),
        mode(),
        0u64..=TIME_BUDGET_STOP_LATENCY.as_millis() as u64,
        any::<u32>(),
        1.0f64..4.0,
    )
        .prop_flat_map(|(set, mode, latency_ms, seed, cost_multiplier)| {
            let n = set.obligations.len();
            let forces = prop::collection::vec(
                (
                    prop::bool::weighted(0.85),
                    any::<u32>(),
                    1u64..1_000,
                    0u64..150,
                ),
                n,
            );
            let params = OracleParams {
                max_duration_ms: 150,
                ..OracleParams::arbitrary()
            };
            let oracle = oracle_for(&set, params);
            (Just(set), oracle, forces).prop_map(move |(set, mut oracle, forces)| {
                no_scripted_stops(&mut oracle);
                force(&mut oracle, &set, &forces);
                Case {
                    set,
                    oracle,
                    mode,
                    stop_latency: Duration::from_millis(latency_ms),
                    settings: CheckSettings {
                        seed,
                        cost_multiplier,
                    },
                }
            })
        })
}

struct Pass {
    id: ObligationId,
    initial: InitialChecks,
    shrink: Option<ShrinkOutcome>,
    calls: Vec<Call>,
    /// The budget's spent time before the Initial_Check, after the
    /// Confirmation_Check, and after the Shrinking_Pass.
    spent: [Duration; 3],
    /// The budget's exhaustion after the Shrinking_Pass.
    exhausted_after: bool,
}

struct Run {
    passes: Vec<Pass>,
    /// Timers still scheduled on the clock after the run.
    pending_timers: usize,
}

fn run(c: &Case) -> Run {
    let clock = SimulatedClock::new();
    let mut solver = c.oracle.solver();
    solver.with_clock(clock.clone());
    solver.stop_latency(c.stop_latency);
    let limit = match c.mode {
        Mode::Budget(ms) => Duration::from_millis(ms),
        Mode::Disabled => Duration::ZERO,
    };
    let mut budget = TimeBudget::new(limit, Arc::new(clock.clone()));
    let spans = c.set.spans();
    let element_span = |e: &ElementId| spans.get(e).cloned().flatten();
    let mut passes = Vec::new();
    for case in &c.set.obligations {
        let id = case.id().clone();
        let mut session = solver.open(QueryRef::Obligation(&id)).expect("scripted");
        let before = budget.spent();
        let initial = run_initial_and_confirmation(
            &mut *session,
            &id,
            &case.hypotheses,
            case.normal_rlimit,
            &c.settings,
        );
        let after_initial = budget.spent();
        let shrink = match &initial.next {
            NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } => {
                let shrinking = match c.mode {
                    Mode::Disabled => Shrinking::Disabled,
                    Mode::Budget(_) => Shrinking::Enabled {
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
                            hypotheses: &case.hypotheses,
                            element_span: &element_span,
                            settings: &c.settings,
                            unconfirmed_core: None,
                        },
                        shrinking,
                    )
                    .expect("no invariant violation"),
                )
            }
            _ => None,
        };
        let calls = solver.calls_for(&QueryKey::Obligation(id.clone()));
        passes.push(Pass {
            id,
            initial,
            shrink,
            calls,
            spent: [before, after_initial, budget.spent()],
            exhausted_after: budget.is_exhausted(),
        });
    }
    Run {
        passes,
        pending_timers: clock.pending_timers(),
    }
}

// ---------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------

/// The status a Label gets from a Shrink_Check that ran to its end (8.5,
/// 8.7, 8.8).
fn completed_status(result: CheckResult) -> ObligationStatus {
    let assumed = |reason| ObligationStatus::Assumed { reason };
    match result {
        CheckResult::Unsat => ObligationStatus::Redundant,
        CheckResult::Sat | CheckResult::Incomplete => ObligationStatus::Necessary,
        CheckResult::Unknown => assumed(StatusReason::Unknown),
        CheckResult::ResourceLimitExceeded => assumed(StatusReason::ResourceLimitExceeded),
        CheckResult::SolverError => assumed(StatusReason::SolverError),
        CheckResult::Stopped => unreachable!("a completed Check is not stopped"),
    }
}

fn ms(d: Duration) -> u64 {
    d.as_secs() * 1_000 + u64::from(d.subsec_millis())
}

#[derive(Default)]
struct Seen {
    passes: usize,
    completed: usize,
    budget_stops: usize,
    not_started: usize,
    /// Passes cut by the budget.
    cut_passes: usize,
    /// Passes the budget let finish although Initial and Confirmation_Checks
    /// took time.
    uncut_after_initial_time: usize,
    zero_budget_passes: usize,
    disabled_passes: usize,
}

fn check(c: &Case, r: &Run, seen: &mut Seen) -> Result<(), TestCaseError> {
    // Every deadline timer is cancelled or has fired.
    prop_assert_eq!(r.pending_timers, 0);
    let limit = match c.mode {
        Mode::Budget(ms) => Some(Duration::from_millis(ms)),
        Mode::Disabled => None,
    };
    let mut charged = Duration::ZERO;
    for p in &r.passes {
        let case = c.set.obligation(&p.id).unwrap();
        let element_of = |l| case.hypotheses.element_of(l).cloned().unwrap();
        // Initial and Confirmation_Checks are never charged (9.2).
        prop_assert_eq!(p.spent[0], charged, "{}", p.id.as_str());
        prop_assert_eq!(p.spent[1], charged, "{}", p.id.as_str());
        prop_assert_eq!(p.calls[0].kind, CallKind::InitialCheck);
        let initial_time: Duration = p.calls.iter().take(2).map(|c| c.outcome.duration).sum();

        let Some(out) = &p.shrink else {
            prop_assert!(p.calls.len() <= 2, "{}", p.id.as_str());
            prop_assert_eq!(p.spent[2], charged);
            continue;
        };
        let NextStep::Confirmed {
            initial_core,
            confirmation_check,
            ..
        } = &p.initial.next
        else {
            unreachable!("a pass runs only after a confirmed core");
        };
        seen.passes += 1;
        // Every Initial_Core Label gets one outcome, with its element.
        let labels: Vec<_> = out.labels.iter().map(|l| l.label.clone()).collect();
        prop_assert_eq!(
            labels.iter().cloned().collect::<BTreeSet<_>>(),
            initial_core.labels.iter().cloned().collect::<BTreeSet<_>>()
        );
        prop_assert_eq!(labels.len(), initial_core.labels.len());
        for lo in &out.labels {
            prop_assert_eq!(&lo.element, &element_of(&lo.label));
        }
        let shrink_calls = &p.calls[2..];

        let Some(limit) = limit else {
            // Shrinking disabled: no Shrink_Check, every element
            // Assumed_Necessary(shrinking_disabled) (9.1, 9.6).
            seen.disabled_passes += 1;
            prop_assert!(shrink_calls.is_empty(), "{}", p.id.as_str());
            prop_assert!(out.records.is_empty());
            for lo in &out.labels {
                prop_assert_eq!(&lo.shrink, &LabelShrink::ShrinkingDisabled);
                prop_assert_eq!(
                    lo.status(),
                    (
                        ObligationStatus::Assumed {
                            reason: StatusReason::ShrinkingDisabled
                        },
                        None
                    )
                );
            }
            prop_assert_eq!(&out.final_core.labels, &initial_core.labels);
            prop_assert_eq!(&out.final_core_check, confirmation_check);
            prop_assert!(!out.budget_cut());
            prop_assert_eq!(p.spent[2], Duration::ZERO);
            continue;
        };
        if limit.is_zero() {
            seen.zero_budget_passes += 1;
            prop_assert!(shrink_calls.is_empty(), "a zero budget ran a Shrink_Check");
        }

        let mut next_call = 0;
        let mut cut = false;
        for lo in &out.labels {
            let (status, support) = lo.status();
            let exhausted_status = ObligationStatus::Assumed {
                reason: StatusReason::BudgetExhausted,
            };
            if charged >= limit {
                // No Shrink_Check starts after the budget is exhausted (9.7);
                // the Label gets budget_exhausted (9.3).
                prop_assert_eq!(&lo.shrink, &LabelShrink::NotStarted, "{:?}", lo.label);
                prop_assert_eq!(&status, &exhausted_status);
                prop_assert_eq!(support, None);
                seen.not_started += 1;
                cut = true;
                continue;
            }
            let call = shrink_calls.get(next_call).ok_or_else(|| {
                TestCaseError::fail(format!(
                    "{}: {:?} has no Shrink_Check with budget left",
                    p.id.as_str(),
                    lo.label
                ))
            })?;
            next_call += 1;
            prop_assert_eq!(call.kind, CallKind::CheckWithLabels);
            let scripted = c.oracle.outcome(&p.id, &call.enabled).unwrap();
            let remaining = limit - charged;
            let d = call.outcome.duration;
            let check_id = match &lo.shrink {
                LabelShrink::Completed { check, .. } | LabelShrink::Stopped { check } => {
                    check.clone()
                }
                other => {
                    return Err(TestCaseError::fail(format!(
                        "{}: {:?} ran a Shrink_Check but is {other:?}",
                        p.id.as_str(),
                        lo.label
                    )));
                }
            };
            let record = out
                .records
                .iter()
                .find(|rec| rec.id == check_id)
                .ok_or_else(|| TestCaseError::fail("no record for the Shrink_Check"))?;
            prop_assert_eq!(record.duration_ms, ms(d));
            if scripted.duration > remaining {
                // In flight at the deadline: stopped no earlier than the
                // deadline and within the stop latency of it, and recorded as
                // stopped (9.2, 9.3).
                prop_assert_eq!(call.outcome.result, CheckResult::Stopped);
                prop_assert!(
                    d >= remaining,
                    "stopped {d:?} before the deadline {remaining:?}"
                );
                prop_assert!(
                    d <= remaining + c.stop_latency && d <= remaining + TIME_BUDGET_STOP_LATENCY,
                    "stopped {d:?} after the deadline {remaining:?}"
                );
                prop_assert_eq!(record.result, CheckResult::Stopped);
                prop_assert_eq!(&lo.shrink, &LabelShrink::Stopped { check: check_id });
                prop_assert_eq!(&status, &exhausted_status);
                prop_assert_eq!(support, None);
                seen.budget_stops += 1;
                cut = true;
            } else {
                // Ran to its end: the status its result gives is kept (9.8).
                let result = call.outcome.result;
                prop_assert!(
                    result != CheckResult::Stopped,
                    "{}: stopped {d:?} with {remaining:?} left",
                    p.id.as_str()
                );
                prop_assert_eq!(d, scripted.duration);
                prop_assert_eq!(record.result, result);
                prop_assert_eq!(
                    &lo.shrink,
                    &LabelShrink::Completed {
                        result,
                        check: check_id.clone()
                    }
                );
                prop_assert_eq!(&status, &completed_status(result));
                prop_assert_eq!(support, Some(check_id));
                seen.completed += 1;
            }
            // The session-reported duration is what is charged.
            charged += d;
        }
        prop_assert_eq!(
            next_call,
            shrink_calls.len(),
            "a Shrink_Check without a Label"
        );
        prop_assert_eq!(out.records.len(), shrink_calls.len());
        // The budget spent exactly the Shrink_Checks' reported durations.
        prop_assert_eq!(p.spent[2], charged, "{}", p.id.as_str());
        // Cut exactly when a Shrink_Check was stopped or not started (9.3),
        // and exhausted then; exhausted exactly when the charged time reached
        // the limit.
        prop_assert_eq!(out.budget_cut(), cut, "{}", p.id.as_str());
        prop_assert_eq!(p.exhausted_after, charged >= limit, "{}", p.id.as_str());
        if cut {
            seen.cut_passes += 1;
        } else if !initial_time.is_zero() {
            seen.uncut_after_initial_time += 1;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn time_budget_accounting_and_the_stopped_result(c in case()) {
        let r = run(&c);
        check(&c, &r, &mut Seen::default())?;
    }
}

/// The generated runs reach budget stops, not-started Labels, uncut passes,
/// zero budgets and disabled shrinking.
#[test]
fn the_runs_cover_every_budget_outcome() {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut seen = Seen::default();
    for _ in 0..300 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let r = run(&c);
        check(&c, &r, &mut seen).unwrap();
    }
    assert!(seen.passes >= 100, "only {} passes", seen.passes);
    assert!(seen.completed >= 50, "{}", seen.completed);
    assert!(seen.budget_stops >= 20, "{}", seen.budget_stops);
    assert!(seen.not_started >= 20, "{}", seen.not_started);
    assert!(seen.cut_passes >= 20, "{}", seen.cut_passes);
    assert!(
        seen.uncut_after_initial_time >= 20,
        "{}",
        seen.uncut_after_initial_time
    );
    assert!(seen.zero_budget_passes >= 10, "{}", seen.zero_budget_passes);
    assert!(seen.disabled_passes >= 10, "{}", seen.disabled_passes);
}
