// Feature: verus-cov, Property 18: Labels are processed in span order, at most once each, only within the Initial_Core
//
// For all Initial_Cores, the Shrinking_Pass processes Labels in ascending
// Source_Span order (nulls last by element id), runs at most one
// Shrink_Check per Initial_Core Label and none for Labels outside it, so an
// empty Initial_Core runs no Shrink_Check, and while the Time_Budget is not
// exhausted it continues until every Initial_Core Label has a completed
// Shrink_Check.
// Validates: Requirements 8.2, 8.13, 8.14
//
// The obligations and their scripts come from G-obligation and G-oracle in
// arbitrary mode; their spans tie often and are null about a quarter of the
// time. Most obligations get an unsat Initial_Check and Confirmation_Check
// forced into their script, with a random Initial_Core (sometimes empty),
// so the Shrinking_Pass runs; every other Label set keeps its arbitrary
// outcome, so every result occurs. The mock session withholds cores when
// none is requested, so the harness hands back the scripted core of every
// unsat Shrink_Check, which the pass must ignore. One Time_Budget, on a
// simulated clock, serves the whole run, so budget cuts land anywhere.
//
// The oracle orders the Labels with its own comparator, replays the call
// log to recover each Shrink_Check's processed Label from its enabled set,
// and derives from the charged durations when the budget ran out. It shares
// no code with `shrink.rs`.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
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
use verus_cov_model::span::SourceSpan;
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

/// The order of Requirement 8.2: spans first, null spans last; a span by
/// file path (bytes), start line, start column, end line, end column; then
/// the element identifier by bytes.
type OrderKey = (bool, Vec<u8>, u32, u32, u32, u32, Vec<u8>);

fn order_key(span: Option<&SourceSpan>, element: &ElementId) -> OrderKey {
    let id = element.as_str().as_bytes().to_vec();
    match span {
        Some(s) => (
            false,
            s.file().as_bytes().to_vec(),
            s.start_line(),
            s.start_col(),
            s.end_line(),
            s.end_col(),
            id,
        ),
        None => (true, Vec::new(), 0, 0, 0, 0, id),
    }
}

#[derive(Default)]
struct Seen {
    passes: usize,
    empty_cores: usize,
    span_ties: usize,
    null_pairs: usize,
    null_and_spanned: usize,
    cut_passes: usize,
    whole_passes: usize,
}

fn check(c: &Case, r: &Run, seen: &mut Seen) -> Result<(), TestCaseError> {
    let spans = c.set.spans();
    let mut charged = Duration::ZERO;
    for p in &r.passes {
        let case = c.set.obligation(&p.id).unwrap();
        let element_of = |l: &Label| case.hypotheses.element_of(l).cloned().unwrap();
        let Some(out) = &p.shrink else {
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
        let core = &initial_core.labels;
        let shrink_calls = &p.calls[2..];

        // Every Initial_Core Label once, and no other (8.13).
        let outcome_labels: LabelSet = out.labels.iter().map(|lo| lo.label.clone()).collect();
        prop_assert_eq!(out.labels.len(), core.len(), "a Label twice");
        prop_assert_eq!(&outcome_labels, core);
        if core.is_empty() {
            seen.empty_cores += 1;
            prop_assert!(shrink_calls.is_empty(), "a Shrink_Check for an empty core");
        }

        // Ascending order (8.2); Labels of one element may come either way.
        let keys: Vec<OrderKey> = out
            .labels
            .iter()
            .map(|lo| {
                let e = element_of(&lo.label);
                order_key(spans.get(&e).cloned().flatten().as_ref(), &e)
            })
            .collect();
        for (i, w) in keys.windows(2).enumerate() {
            prop_assert!(
                w[0] <= w[1],
                "{}: {:?} before {:?}",
                p.id.as_str(),
                out.labels[i].label,
                out.labels[i + 1].label
            );
            let span_of = |k: &OrderKey| (k.0, k.1.clone(), k.2, k.3, k.4, k.5);
            if !w[0].0 && span_of(&w[0]) == span_of(&w[1]) && w[0].6 != w[1].6 {
                seen.span_ties += 1;
            }
            if w[0].0 && w[1].0 {
                seen.null_pairs += 1;
            }
        }
        for lo in &out.labels {
            prop_assert_eq!(&lo.element, &element_of(&lo.label));
        }
        if keys.first().is_some_and(|k| !k.0) && keys.last().is_some_and(|k| k.0) {
            seen.null_and_spanned += 1;
        }

        // Each Shrink_Check disables exactly the Label processed next, out
        // of the Working_Core; the checks run in the Labels' order.
        let mut working = core.clone();
        let mut next_call = 0;
        let mut ran = 0;
        let mut not_started = 0;
        for lo in &out.labels {
            if lo.shrink == LabelShrink::NotStarted {
                // Only once the budget is spent (8.14), and from then on.
                prop_assert!(charged >= r.limit, "{:?} not started", lo.label);
                not_started += 1;
                continue;
            }
            prop_assert_eq!(not_started, 0, "a Shrink_Check after a Label was skipped");
            prop_assert!(
                matches!(
                    lo.shrink,
                    LabelShrink::Completed { .. } | LabelShrink::Stopped { .. }
                ),
                "{:?}",
                lo.shrink
            );
            let call = shrink_calls
                .get(next_call)
                .ok_or_else(|| TestCaseError::fail("a Label outcome without a Shrink_Check"))?;
            next_call += 1;
            ran += 1;
            prop_assert_eq!(call.kind, CallKind::CheckWithLabels);
            prop_assert!(
                call.enabled.is_subset(core),
                "a Label outside the Initial_Core"
            );
            prop_assert!(call.enabled.is_subset(&working));
            let processed: Vec<&Label> = working.difference(&call.enabled).collect();
            prop_assert_eq!(processed, vec![&lo.label]);
            if call.outcome.result == CheckResult::Unsat {
                working.remove(&lo.label);
            }
            charged += call.outcome.duration;
        }
        prop_assert_eq!(next_call, shrink_calls.len(), "a Shrink_Check for no Label");
        prop_assert_eq!(&out.final_core.labels, &working);
        if c.budget_ms.is_none() {
            prop_assert_eq!(not_started, 0, "an unlimited budget skipped a Label");
        }
        if ran > 0 && not_started > 0 {
            seen.cut_passes += 1;
        }
        if core.len() >= 3 && not_started == 0 {
            seen.whole_passes += 1;
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn labels_are_processed_in_span_order_once_each(c in case()) {
        let r = run(&c);
        check(&c, &r, &mut Seen::default())?;
    }
}

/// The generated runs reach empty cores, span ties between elements, null
/// spans beside recorded ones, and passes the budget cuts part way.
#[test]
fn the_runs_cover_the_orderings_and_cuts() {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut seen = Seen::default();
    for _ in 0..300 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let r = run(&c);
        check(&c, &r, &mut seen).unwrap();
    }
    assert!(seen.passes >= 100, "only {} passes", seen.passes);
    assert!(seen.empty_cores >= 10, "{}", seen.empty_cores);
    assert!(seen.span_ties >= 5, "{}", seen.span_ties);
    assert!(seen.null_pairs >= 10, "{}", seen.null_pairs);
    assert!(seen.null_and_spanned >= 10, "{}", seen.null_and_spanned);
    assert!(seen.cut_passes >= 5, "{}", seen.cut_passes);
    assert!(seen.whole_passes >= 50, "{}", seen.whole_passes);
}
