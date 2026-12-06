// Feature: verus-cov, Property 19: Shrinking invariant
//
// For all obligations with a defined Final_Core, the Final_Core equals the
// Initial_Core minus exactly the Labels whose Shrink_Check returned Unsat.
// Validates: Requirements 8.10 (and the soundness of Not_Covered claims,
// Requirement 21)
//
// Each case runs the real Initial and Confirmation Checks and the real
// Shrinking_Pass of every generated obligation against a truthful G-oracle:
// a scripted unsat is unsat in a hidden monotone model, a scripted sat is
// sat in it, and noise results (unknown, resource_limit_exceeded,
// solver_error, stopped) say nothing. Cases vary the Time_Budget (none, cut
// mid-pass, zero), the Cost_Multiplier, shrinking enabled or disabled, and
// "lying cores": Initial_Check cores replaced by arbitrary subsets of the
// enabled Labels, which the Confirmation_Check must catch.
//
// The oracle shares no code with `shrink.rs`. It rebuilds the Working_Core
// from the mock solver's call log alone: starting from the core the
// Initial_Check returned, every later Check must disable exactly one Label
// of the Working_Core, and an unsat result removes that Label. It then
// requires:
// - the pass to end without an internal error whenever the Final_Core is
//   defined;
// - the Final_Core to equal both the rebuilt Working_Core and the
//   Initial_Core minus the Labels whose Shrink_Check returned unsat in the
//   log;
// - every Working_Core along the way, as the pass's own records state it,
//   and the Final_Core, to be unsat in the hidden model: the Final_Core never
//   rests on a sat Label set;
// - with shrinking disabled, no Shrink_Check and the Final_Core equal to the
//   Initial_Core.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use verus_cov_core::budget::{SimulatedClock, TimeBudget};
use verus_cov_core::checks::{
    CheckSettings, InitialChecks, NextStep, run_initial_and_confirmation,
};
use verus_cov_core::shrink::{
    LabelShrink, ShrinkError, ShrinkInput, ShrinkOutcome, Shrinking, run_shrinking_pass,
};
use verus_cov_core::solver_api::{Label, LabelSet, QueryRef, SolverProvider};
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::ids::ElementId;
use verus_cov_testkit::gen_obligation::{ObligationCase, ObligationParams, ObligationSet};
use verus_cov_testkit::gen_oracle::{Oracle, OracleParams, UnsatModel, obligations_with_oracle};
use verus_cov_testkit::mock_solver::{Call, CallKind, QueryKey};

// ---------------------------------------------------------------------------
// Running the analysis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Config {
    shrinking: bool,
    /// The Time_Budget in milliseconds; `None` for one that never runs out.
    budget_ms: Option<u64>,
    cost_multiplier: f64,
    seed: u32,
    /// Replace every scripted unsat core by an arbitrary subset of the
    /// enabled Labels, drawn from this seed.
    lying_cores: Option<u64>,
    stop_latency_ms: u64,
}

fn config() -> impl Strategy<Value = Config> {
    (
        prop::bool::weighted(0.85),
        prop_oneof![3 => Just(None), 2 => (0u64..300).prop_map(Some), 1 => Just(Some(0))],
        prop::sample::select(vec![0.5, 1.0, 3.0, 10.0]),
        any::<u32>(),
        prop::option::weighted(0.3, any::<u64>()),
        0u64..20,
    )
        .prop_map(
            |(shrinking, budget_ms, cost_multiplier, seed, lying_cores, stop_latency_ms)| Config {
                shrinking,
                budget_ms,
                cost_multiplier,
                seed,
                lying_cores,
                stop_latency_ms,
            },
        )
}

fn scenario() -> impl Strategy<Value = (ObligationSet, Oracle, Config)> {
    let noisy = OracleParams {
        noise_probability: 0.4,
        ..OracleParams::truthful()
    };
    let sets = prop_oneof![
        obligations_with_oracle(ObligationParams::default(), OracleParams::truthful()),
        obligations_with_oracle(ObligationParams::default(), noisy),
    ];
    (sets, config()).prop_map(|((set, oracle), config)| (set, oracle, config))
}

/// A small deterministic generator for the lying cores.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

/// Replace every scripted unsat core by an arbitrary subset of its enabled
/// Labels: the verdicts stay truthful, the cores may be sat in the model.
fn lie_about_cores(oracle: &mut Oracle, seed: u64) {
    let mut rng = XorShift(seed);
    for script in oracle.scripts.values_mut() {
        for (enabled, outcome) in script.script.outcomes.iter_mut() {
            if outcome.result == CheckResult::Unsat {
                let bits = rng.next();
                let core: LabelSet = enabled
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| bits & (1 << i) != 0)
                    .map(|(_, l)| l.clone())
                    .collect();
                outcome.core = Some(core);
            }
        }
    }
}

/// What the analysis did for one obligation.
struct Observed {
    case: ObligationCase,
    model: UnsatModel,
    initial: InitialChecks,
    shrink: Option<Result<ShrinkOutcome, ShrinkError>>,
    /// This obligation's Checks, in call order.
    calls: Vec<Call>,
}

fn run(set: &ObligationSet, oracle: &Oracle, config: &Config) -> Vec<Observed> {
    let mut oracle = oracle.clone();
    if let Some(seed) = config.lying_cores {
        lie_about_cores(&mut oracle, seed);
    }
    let clock = SimulatedClock::new();
    let mut solver = oracle.solver();
    solver
        .with_clock(clock.clone())
        .stop_latency(Duration::from_millis(config.stop_latency_ms));
    let limit = config
        .budget_ms
        .map_or(Duration::from_secs(1_000_000), Duration::from_millis);
    let mut budget = TimeBudget::new(limit, Arc::new(clock));
    let settings = CheckSettings {
        seed: config.seed,
        cost_multiplier: config.cost_multiplier,
    };
    let spans = set.spans();
    let element_span = |e: &ElementId| spans.get(e).cloned().flatten();

    let mut observed = Vec::new();
    for case in &set.obligations {
        let id = case.id();
        let mut session = solver
            .open(QueryRef::Obligation(id))
            .expect("every obligation is scripted");
        let initial = run_initial_and_confirmation(
            session.as_mut(),
            id,
            &case.hypotheses,
            case.normal_rlimit,
            &settings,
        );
        let shrink = match &initial.next {
            NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } => {
                let input = ShrinkInput {
                    obligation: id,
                    initial_core,
                    baseline_cost: *baseline_cost,
                    confirmation_check,
                    hypotheses: &case.hypotheses,
                    element_span: &element_span,
                    settings: &settings,
                    unconfirmed_core: None,
                };
                let shrinking = if config.shrinking {
                    Shrinking::Enabled {
                        budget: &mut budget,
                    }
                } else {
                    Shrinking::Disabled
                };
                Some(run_shrinking_pass(session.as_mut(), &input, shrinking))
            }
            NextStep::Divergence | NextStep::CoreNotConfirmed => None,
        };
        observed.push(Observed {
            case: case.clone(),
            model: oracle.model(id).expect("truthful mode").clone(),
            initial,
            shrink,
            calls: solver.calls_for(&QueryKey::Obligation(id.clone())),
        });
    }
    observed
}

// ---------------------------------------------------------------------------
// The oracle
// ---------------------------------------------------------------------------

/// The Working_Core as the call log alone shows it.
struct Replay {
    /// The Initial_Core: the core the Initial_Check returned.
    initial_core: LabelSet,
    /// Whether the Confirmation_Check (the second Check) returned unsat.
    confirmed: bool,
    /// The Labels whose Shrink_Check returned unsat, in order.
    removed: Vec<Label>,
    /// The Working_Core after the last Shrink_Check.
    working: LabelSet,
    shrink_checks: usize,
}

fn replay(calls: &[Call], all_labels: &LabelSet) -> Result<Option<Replay>, String> {
    let Some(first) = calls.first() else {
        return Err("no Initial_Check ran".into());
    };
    if first.kind != CallKind::InitialCheck || &first.enabled != all_labels {
        return Err(format!(
            "the first Check is not an Initial_Check with every Label: {first:?}"
        ));
    }
    let valid_core = first
        .outcome
        .core
        .as_ref()
        .filter(|c| c.is_subset(all_labels));
    let initial_core = match (first.outcome.result, valid_core) {
        (CheckResult::Unsat, Some(core)) => core.clone(),
        _ => {
            if calls.len() > 1 {
                return Err(format!(
                    "{} Checks after an Initial_Check that gave no Initial_Core",
                    calls.len() - 1
                ));
            }
            return Ok(None);
        }
    };
    let Some(confirmation) = calls.get(1) else {
        return Err("no Confirmation_Check after an unsat Initial_Check".into());
    };
    if confirmation.kind != CallKind::CheckWithLabels || confirmation.enabled != initial_core {
        return Err(format!(
            "the second Check does not enable exactly the Initial_Core {initial_core:?}: \
             {confirmation:?}"
        ));
    }
    let confirmed = confirmation.outcome.result == CheckResult::Unsat;
    if !confirmed && calls.len() > 2 {
        return Err("a Shrink_Check ran after an unconfirmed core".into());
    }
    let mut working = initial_core.clone();
    let mut removed = Vec::new();
    for call in &calls[2..] {
        if call.kind != CallKind::CheckWithLabels || !call.enabled.is_subset(&working) {
            return Err(format!(
                "a Shrink_Check enables a Label outside the Working_Core {working:?}: {call:?}"
            ));
        }
        let disabled: Vec<&Label> = working.difference(&call.enabled).collect();
        let [label] = disabled[..] else {
            return Err(format!(
                "a Shrink_Check disables {} Labels of the Working_Core, not one: {call:?}",
                disabled.len()
            ));
        };
        let label = label.clone();
        if call.outcome.result == CheckResult::Unsat {
            working.remove(&label);
            removed.push(label);
        }
    }
    Ok(Some(Replay {
        initial_core,
        confirmed,
        removed,
        working,
        shrink_checks: calls.len() - 2,
    }))
}

fn labels_of(elements: &[ElementId], case: &ObligationCase) -> Result<LabelSet, String> {
    elements
        .iter()
        .map(|e| {
            case.hypotheses
                .labels
                .get(e)
                .cloned()
                .ok_or_else(|| format!("{e:?} has no Label in the query"))
        })
        .collect()
}

fn check_obligation(o: &Observed, shrinking: bool) -> Result<(), String> {
    let id = o.case.id().as_str();
    let all_labels = o.case.labels();
    let Some(r) = replay(&o.calls, &all_labels).map_err(|e| format!("{id}: {e}"))? else {
        return match &o.shrink {
            None => Ok(()),
            Some(_) => Err(format!(
                "{id}: a Shrinking_Pass ran without an Initial_Core"
            )),
        };
    };
    let outcome = match (&o.shrink, r.confirmed) {
        (None, false) => return Ok(()),
        (None, true) => {
            return Err(format!(
                "{id}: the Confirmation_Check returned unsat but no Final_Core was produced"
            ));
        }
        (Some(_), false) => {
            return Err(format!(
                "{id}: a Final_Core was produced for an unconfirmed core"
            ));
        }
        (Some(Err(e)), true) => return Err(format!("{id}: internal error: {e}")),
        (Some(Ok(outcome)), true) => outcome,
    };
    let reported_initial = match &o.initial.next {
        NextStep::Confirmed { initial_core, .. } => &initial_core.labels,
        other => return Err(format!("{id}: a Final_Core after {other:?}")),
    };
    if reported_initial != &r.initial_core {
        return Err(format!(
            "{id}: the Initial_Core {reported_initial:?} is not the core the Initial_Check \
             returned {:?}",
            r.initial_core
        ));
    }

    // Requirement 8.10: Initial_Core minus the Labels whose Shrink_Check
    // returned unsat, as the log shows them.
    let removed: BTreeSet<&Label> = r.removed.iter().collect();
    let expected: LabelSet = r
        .initial_core
        .iter()
        .filter(|l| !removed.contains(l))
        .cloned()
        .collect();
    if outcome.final_core.labels != expected || expected != r.working {
        return Err(format!(
            "{id}: Final_Core {:?}, but the Initial_Core {:?} minus the Labels whose \
             Shrink_Check returned unsat {:?} is {expected:?}",
            outcome.final_core.labels, r.initial_core, r.removed
        ));
    }
    let elements = labels_of(&outcome.final_core.elements, &o.case)?;
    if elements != outcome.final_core.labels {
        return Err(format!(
            "{id}: the Final_Core's elements {:?} are not its Labels' elements",
            outcome.final_core.elements
        ));
    }

    // Soundness: the Final_Core, and every Working_Core the pass's records
    // pass through, is unsat in the hidden model.
    if !o.model.is_unsat(&outcome.final_core.labels) {
        return Err(format!(
            "{id}: the Final_Core {:?} is sat in the model {:?}",
            outcome.final_core.labels, o.model.minimal
        ));
    }
    let mut working = r.initial_core.clone();
    for record in &outcome.records {
        if record.kind != CheckKind::Shrink {
            return Err(format!("{id}: a non-Shrink record {:?}", record.id));
        }
        if record.result == CheckResult::Unsat {
            let enabled = labels_of(&record.enabled_labels, &o.case)?;
            if !enabled.is_subset(&working) || working.len() != enabled.len() + 1 {
                return Err(format!(
                    "{id}: unsat record {:?} is not the Working_Core {working:?} minus one Label",
                    record.id
                ));
            }
            working = enabled;
            if !o.model.is_unsat(&working) {
                return Err(format!(
                    "{id}: the Working_Core {working:?} after {:?} is sat in the model",
                    record.id
                ));
            }
        }
    }
    if working != outcome.final_core.labels {
        return Err(format!(
            "{id}: the records end at {working:?}, the Final_Core is {:?}",
            outcome.final_core.labels
        ));
    }

    // Shrinking disabled: no Shrink_Check, the Initial_Core is the Final_Core.
    if !shrinking
        && (r.shrink_checks != 0
            || outcome.final_core.labels != r.initial_core
            || outcome
                .labels
                .iter()
                .any(|l| l.shrink != LabelShrink::ShrinkingDisabled))
    {
        return Err(format!(
            "{id}: shrinking is disabled but {} Shrink_Checks ran",
            r.shrink_checks
        ));
    }
    Ok(())
}

fn check_run(observed: &[Observed], config: &Config) -> Result<(), String> {
    observed
        .iter()
        .try_for_each(|o| check_obligation(o, config.shrinking))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_final_core_is_the_initial_core_minus_the_unsat_removals(
        (set, oracle, config) in scenario()
    ) {
        let observed = run(&set, &oracle, &config);
        if let Err(e) = check_run(&observed, &config) {
            prop_assert!(false, "{}", e);
        }
    }
}

/// The generated runs reach every situation the property speaks about.
#[test]
fn scenarios_cover_the_interesting_runs() {
    let mut runner = TestRunner::deterministic();
    let strategy = scenario();
    let mut seen = BTreeSet::new();
    for _ in 0..600 {
        let (set, oracle, config) = strategy.new_tree(&mut runner).unwrap().current();
        let observed = run(&set, &oracle, &config);
        check_run(&observed, &config).expect("the property holds");
        for o in &observed {
            match (&o.initial.next, &o.shrink) {
                (NextStep::Divergence, _) => {
                    seen.insert("divergence");
                }
                (NextStep::CoreNotConfirmed, _) => {
                    seen.insert(if config.lying_cores.is_some() {
                        "lying core rejected"
                    } else {
                        "core not confirmed"
                    });
                }
                (NextStep::Confirmed { initial_core, .. }, Some(Ok(out))) => {
                    if out.final_core.labels.len() < initial_core.labels.len() {
                        seen.insert("Labels removed");
                    }
                    if out.final_core.labels.is_empty() && !initial_core.labels.is_empty() {
                        seen.insert("every Label removed");
                    }
                    if config.lying_cores.is_some() {
                        seen.insert("lying core confirmed");
                    }
                    for l in &out.labels {
                        seen.insert(match &l.shrink {
                            LabelShrink::Completed {
                                result: CheckResult::Unsat,
                                ..
                            } => "shrink unsat",
                            LabelShrink::Completed {
                                result: CheckResult::Sat,
                                ..
                            } => "shrink sat",
                            LabelShrink::Completed { .. } => "shrink noise",
                            LabelShrink::Stopped { .. } => "shrink stopped",
                            LabelShrink::NotStarted => "shrink not started",
                            LabelShrink::ShrinkingDisabled => "shrinking disabled",
                        });
                    }
                    let unsat_then_kept = out.labels.windows(2).any(|w| {
                        matches!(
                            w[0].shrink,
                            LabelShrink::Completed {
                                result: CheckResult::Unsat,
                                ..
                            }
                        ) && !matches!(
                            w[1].shrink,
                            LabelShrink::Completed {
                                result: CheckResult::Unsat,
                                ..
                            }
                        )
                    });
                    if unsat_then_kept {
                        seen.insert("removal followed by a kept Label");
                    }
                }
                _ => {}
            }
        }
    }
    for case in [
        "divergence",
        "core not confirmed",
        "lying core rejected",
        "lying core confirmed",
        "Labels removed",
        "every Label removed",
        "shrink unsat",
        "shrink sat",
        "shrink noise",
        "shrink stopped",
        "shrink not started",
        "shrinking disabled",
        "removal followed by a kept Label",
    ] {
        assert!(seen.contains(case), "never generated: {case}");
    }
}
