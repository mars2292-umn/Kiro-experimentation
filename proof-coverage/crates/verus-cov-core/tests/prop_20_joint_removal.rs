// Feature: verus-cov, Property 20: Joint-removal invariant
//
// For all obligations with a defined Final_Core, there exists a stored
// Check_Record with result Unsat whose enabled Labels equal the Final_Core
// (the Confirmation_Check when no Shrink_Check dropped a Label, else the last
// dropping Shrink_Check).
// Validates: Requirements 8.11 (and the soundness of Not_Covered claims,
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
// The oracle shares no code with `shrink.rs`. It reads, from the mock
// solver's call log alone, which Check disabled each Label of the
// Initial_Core and what that Check returned, and requires:
// - no Label to be Redundant unless the Check that disabled it returned
//   unsat, and every Label whose Check returned unsat to be Redundant;
// - each Redundant Label's supporting Check_Record to be that unsat Check,
//   with the Label's element not enabled, and its enabled set unsat in the
//   hidden model;
// - the Initial_Core minus all Redundant Labels (removed jointly, not one at
//   a time) to be unsat in the hidden model and equal to the Final_Core;
// - the Final_Core's backing Check_Record to be the Confirmation_Check when
//   no Label is Redundant and otherwise the last unsat Shrink_Check, with
//   result unsat, enabled Labels equal to the Final_Core, and the same Check
//   in the log.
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
use verus_cov_model::status::ObligationStatus;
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

/// The Check of the log that disabled each Label of the Initial_Core, read
/// from the log alone: the Initial_Check's core is the first Working_Core,
/// and an unsat Check's enabled set is the next.
struct Disabling {
    initial_core: LabelSet,
    /// The Label each Shrink_Check disabled, and that Check.
    by_label: Vec<(Label, Call)>,
    /// The last Check of the log that returned unsat.
    last_unsat: Call,
}

fn disabling(calls: &[Call]) -> Result<Disabling, String> {
    let (Some(initial), Some(confirmation)) = (calls.first(), calls.get(1)) else {
        return Err(format!("{} Checks before a Final_Core", calls.len()));
    };
    let initial_core = initial
        .outcome
        .core
        .clone()
        .filter(|_| initial.outcome.result == CheckResult::Unsat)
        .ok_or("a Final_Core after an Initial_Check with no core")?;
    if confirmation.enabled != initial_core || confirmation.outcome.result != CheckResult::Unsat {
        return Err(format!(
            "a Final_Core without an unsat Confirmation_Check of {initial_core:?}: \
             {confirmation:?}"
        ));
    }
    let mut working = initial_core.clone();
    let mut by_label = Vec::new();
    let mut last_unsat = confirmation.clone();
    for call in &calls[2..] {
        let disabled: Vec<&Label> = working.difference(&call.enabled).collect();
        let ([label], true, CallKind::CheckWithLabels) =
            (&disabled[..], call.enabled.is_subset(&working), call.kind)
        else {
            return Err(format!(
                "a Shrink_Check is not the Working_Core {working:?} minus one Label: {call:?}"
            ));
        };
        let label = (*label).clone();
        if by_label.iter().any(|(l, _)| l == &label) {
            return Err(format!("{label:?} disabled twice"));
        }
        by_label.push((label, call.clone()));
        if call.outcome.result == CheckResult::Unsat {
            working = call.enabled.clone();
            last_unsat = call.clone();
        }
    }
    Ok(Disabling {
        initial_core,
        by_label,
        last_unsat,
    })
}

fn element_set(elements: &[ElementId]) -> BTreeSet<&ElementId> {
    elements.iter().collect()
}

fn check_obligation(o: &Observed) -> Result<(), String> {
    let id = o.case.id().as_str();
    let outcome = match &o.shrink {
        None => return Ok(()),
        Some(Err(e)) => return Err(format!("{id}: internal error: {e}")),
        Some(Ok(outcome)) => outcome,
    };
    let d = disabling(&o.calls).map_err(|e| format!("{id}: {e}"))?;
    let unsat_in_model = |labels: &LabelSet, what: &str| {
        if o.model.is_unsat(labels) {
            Ok(())
        } else {
            Err(format!(
                "{id}: {what} {labels:?} is sat in the model {:?}",
                o.model.minimal
            ))
        }
    };

    // Every Label of the Initial_Core has one outcome.
    let outcome_labels: Vec<&Label> = outcome.labels.iter().map(|l| &l.label).collect();
    if outcome_labels
        .iter()
        .copied()
        .cloned()
        .collect::<LabelSet>()
        != d.initial_core
        || outcome_labels.len() != d.initial_core.len()
    {
        return Err(format!(
            "{id}: Label outcomes for {outcome_labels:?}, the Initial_Core is {:?}",
            d.initial_core
        ));
    }

    // No Label is Redundant unless the Check that disabled it returned unsat;
    // its supporting Check_Record is that Check, unsat in the model.
    let mut redundant = LabelSet::new();
    for l in &outcome.labels {
        let disabled_by = d.by_label.iter().find(|(label, _)| label == &l.label);
        let unsat_in_log =
            disabled_by.is_some_and(|(_, call)| call.outcome.result == CheckResult::Unsat);
        let (status, check) = l.status();
        let is_redundant = status == ObligationStatus::Redundant;
        if is_redundant != unsat_in_log {
            return Err(format!(
                "{id}: {:?} is {status:?}, but the Check that disabled it was {:?}",
                l.label,
                disabled_by.map(|(_, c)| c.outcome.result)
            ));
        }
        if !is_redundant {
            continue;
        }
        redundant.insert(l.label.clone());
        let check = check.ok_or(format!("{id}: Redundant {:?} with no Check", l.label))?;
        let record = outcome
            .records
            .iter()
            .find(|r| r.id == check)
            .ok_or(format!("{id}: no Check_Record {check:?} for {:?}", l.label))?;
        let enabled = labels_of(&record.enabled_labels, &o.case)?;
        let (_, call) = disabled_by.expect("unsat in the log");
        if record.kind != CheckKind::Shrink
            || record.result != CheckResult::Unsat
            || element_set(&record.enabled_labels).contains(&l.element)
            || enabled != call.enabled
        {
            return Err(format!(
                "{id}: Redundant {:?} rests on {record:?}, not on the unsat Check {call:?}",
                l.label
            ));
        }
        unsat_in_model(&enabled, "a Redundant Label's supporting Check")?;
    }

    // Removed jointly, the Redundant Labels leave an unsat Final_Core.
    let joint: LabelSet = d.initial_core.difference(&redundant).cloned().collect();
    unsat_in_model(&joint, "the Initial_Core minus every Redundant Label")?;
    if outcome.final_core.labels != joint {
        return Err(format!(
            "{id}: Final_Core {:?}, the Initial_Core minus every Redundant Label is {joint:?}",
            outcome.final_core.labels
        ));
    }

    // The backing Check_Record.
    let last_unsat_shrink = outcome
        .records
        .iter()
        .rfind(|r| r.kind == CheckKind::Shrink && r.result == CheckResult::Unsat);
    let backing = match last_unsat_shrink {
        Some(r) => r,
        None => o
            .initial
            .records
            .iter()
            .find(|r| r.kind == CheckKind::Confirmation)
            .ok_or(format!("{id}: no Confirmation record"))?,
    };
    if redundant.is_empty() != (backing.kind == CheckKind::Confirmation) {
        return Err(format!(
            "{id}: {} Redundant Labels, backed by a {:?} record",
            redundant.len(),
            backing.kind
        ));
    }
    let backing_labels = labels_of(&backing.enabled_labels, &o.case)?;
    if outcome.final_core_check != backing.id
        || backing.result != CheckResult::Unsat
        || element_set(&backing.enabled_labels) != element_set(&outcome.final_core.elements)
        || backing_labels != outcome.final_core.labels
        || d.last_unsat.enabled != backing_labels
        || d.last_unsat.outcome.result != CheckResult::Unsat
    {
        return Err(format!(
            "{id}: the Final_Core {:?} is backed by {:?}, expected {backing:?} (the log's last \
             unsat Check enables {:?})",
            outcome.final_core.labels, outcome.final_core_check, d.last_unsat.enabled
        ));
    }
    unsat_in_model(&backing_labels, "the backing Check's enabled set")?;
    Ok(())
}

fn check_run(observed: &[Observed]) -> Result<(), String> {
    observed.iter().try_for_each(check_obligation)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_final_core_is_backed_by_an_unsat_check_of_exactly_it(
        (set, oracle, config) in scenario()
    ) {
        let observed = run(&set, &oracle, &config);
        if let Err(e) = check_run(&observed) {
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
        check_run(&observed).expect("the property holds");
        for o in &observed {
            let Some(Ok(out)) = &o.shrink else { continue };
            let removed = out.labels.iter().filter(|l| {
                matches!(
                    l.shrink,
                    LabelShrink::Completed {
                        result: CheckResult::Unsat,
                        ..
                    }
                )
            });
            seen.insert(match removed.count() {
                0 => "backed by the Confirmation_Check",
                1 => "one Redundant Label",
                _ => "several Redundant Labels",
            });
            // The last Shrink_Check of the pass did not drop a Label, so the
            // backing record is not simply the last record.
            if out
                .records
                .last()
                .is_some_and(|r| r.result != CheckResult::Unsat)
                && out.records.iter().any(|r| r.result == CheckResult::Unsat)
            {
                seen.insert("backing record before the last Shrink_Check");
            }
            if out.labels.iter().any(|l| {
                matches!(
                    l.shrink,
                    LabelShrink::Stopped { .. } | LabelShrink::NotStarted
                )
            }) && out.records.iter().any(|r| r.result == CheckResult::Unsat)
            {
                seen.insert("removals then the budget ran out");
            }
            if config.lying_cores.is_some() {
                seen.insert("lying core confirmed");
            }
            if !config.shrinking {
                seen.insert("shrinking disabled");
            }
        }
    }
    for case in [
        "backed by the Confirmation_Check",
        "one Redundant Label",
        "several Redundant Labels",
        "backing record before the last Shrink_Check",
        "removals then the budget ran out",
        "lying core confirmed",
        "shrinking disabled",
    ] {
        assert!(seen.contains(case), "never generated: {case}");
    }
}
