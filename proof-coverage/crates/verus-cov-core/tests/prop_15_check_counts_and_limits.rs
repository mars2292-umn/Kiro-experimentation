// Feature: verus-cov, Property 15: Exactly one Initial_Check per eligible obligation, and limits are never-exceeded multiples of baseline
//
// For all obligation sets, the Core_Analyzer runs exactly one Initial_Check
// per obligation except those subject to Requirement 11.7, and every
// Confirmation_Check and Shrink_Check records a Resource_Limit equal to
// max(Minimum_Resource_Limit, ceil(Cost_Multiplier × Baseline_Cost)), and
// every Initial_Check records max(2L, L + 100,000) for a Normal_Verus_Run
// limit L, or null when L is absent; Initial_Checks and Confirmation_Checks
// run even when the Time_Budget is zero and their durations are excluded
// from the budget.
// Validates: Requirements 7.1, 7.4, 7.10, 8.4
//
// What runs here: the Core_Analyzer that drives every obligation of a run
// (task 12.1, `analyzer.rs`) is not written yet. The test drives each
// obligation the way the design's per-obligation analysis does, with the
// functions that exist: `run_initial_and_confirmation`, then, on
// `NextStep::Confirmed`, `run_shrinking_pass` with the run's Time_Budget,
// all against the G-oracle's MockSolver (arbitrary mode) on a simulated
// clock. Everything is read back from the solver's call log and the
// Check_Records.
//
// Waiting for task 12.1: "exactly one Initial_Check per obligation" across a
// set, and the exclusion of the obligations of Requirement 11.7 from it.
// Here the harness itself skips the unsupported obligations and opens one
// session per obligation, so what this test checks is that the
// per-obligation functions issue exactly one Initial_Check (and the
// Shrinking_Pass none); the set-level count and the 11.7 exclusion are the
// analyzer's to keep, and its own test of this property must check them.
//
// The oracle computes every limit from the requirements' formulas in
// integer and f64 arithmetic of its own; it shares no code with `checks.rs`,
// `shrink.rs` or `defaults.rs` (only the Minimum_Resource_Limit constant is
// read, as the requirement names it).

use proptest::prelude::*;
use std::sync::Arc;
use std::time::Duration;
use verus_cov_core::budget::{SimulatedClock, TimeBudget};
use verus_cov_core::checks::{CheckSettings, NextStep, run_initial_and_confirmation};
use verus_cov_core::shrink::{ShrinkInput, Shrinking, run_shrinking_pass};
use verus_cov_core::solver_api::{QueryRef, SolverProvider};
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::defaults::MINIMUM_RESOURCE_LIMIT;
use verus_cov_model::ids::ElementId;
use verus_cov_testkit::gen_obligation::{ObligationParams, ObligationSet};
use verus_cov_testkit::gen_oracle::{Oracle, OracleParams, obligations_with_oracle};
use verus_cov_testkit::mock_solver::{Call, CallKind, QueryKey};

// ---------------------------------------------------------------------------
// Oracle
// ---------------------------------------------------------------------------

/// Z3's largest rlimit, 2^32 - 1 (the Maximum_Resource_Limit).
const Z3_LARGEST: u64 = 4_294_967_295;

/// Requirement 7.2: max(2L, L + 100,000), none when L is absent (a limit of
/// 0 is Z3's "unlimited", so it is absent too), at most Z3's largest.
fn expected_initial_limit(normal: Option<u64>) -> Option<u64> {
    let l = u128::from(normal.filter(|&l| l > 0)?);
    let limit = (2 * l).max(l + 100_000);
    Some(u64::try_from(limit).unwrap_or(u64::MAX).min(Z3_LARGEST))
}

/// The glossary's limit of a Confirmation_Check and a Shrink_Check:
/// max(Minimum_Resource_Limit, ceil(Cost_Multiplier × Baseline_Cost)), the
/// product in double arithmetic as the report's reader recomputes it, at
/// most Z3's largest.
fn expected_check_limit(multiplier: f64, baseline: u64) -> u64 {
    let product = (multiplier * baseline as f64).ceil();
    let rounded = if product >= 18_446_744_073_709_551_616.0 {
        u64::MAX
    } else {
        product as u64
    };
    rounded.clamp(MINIMUM_RESOURCE_LIMIT, Z3_LARGEST)
}

// ---------------------------------------------------------------------------
// The harness
// ---------------------------------------------------------------------------

/// What the harness saw for one obligation.
struct Ran {
    key: QueryKey,
    normal_rlimit: Option<u64>,
    all_labels: verus_cov_core::solver_api::LabelSet,
    /// Every Check_Record, Initial and Confirmation first, then the
    /// Shrink_Checks.
    records: Vec<CheckRecord>,
    /// The budget's charged time just before and just after the Initial and
    /// Confirmation Checks.
    spent_around_initial: (Duration, Duration),
    shrink_ran: bool,
}

/// Run every supported obligation of `set` as the per-obligation analysis
/// does, sharing one Time_Budget of `budget` across them.
fn analyze(
    set: &ObligationSet,
    oracle: &Oracle,
    settings: &CheckSettings,
    budget: Duration,
) -> (Vec<Ran>, Vec<Call>) {
    let clock = SimulatedClock::new();
    let mut solver = oracle.solver();
    solver.with_clock(clock.clone());
    let mut budget = TimeBudget::new(budget, Arc::new(clock));
    let spans = set.spans();
    let span = |e: &ElementId| spans.get(e).cloned().flatten();
    let mut ran = Vec::new();
    for case in &set.obligations {
        if set.is_unsupported(case) {
            continue; // Requirement 11.7: the analyzer's to skip (task 12.1).
        }
        let id = case.id();
        let mut session = solver.open(QueryRef::Obligation(id)).expect("scripted");
        let before = budget.spent();
        let initial = run_initial_and_confirmation(
            session.as_mut(),
            id,
            &case.hypotheses,
            case.normal_rlimit,
            settings,
        );
        let after = budget.spent();
        let mut records = initial.records.clone();
        let mut shrink_ran = false;
        if let NextStep::Confirmed {
            initial_core,
            baseline_cost,
            confirmation_check,
        } = &initial.next
        {
            let input = ShrinkInput {
                obligation: id,
                initial_core,
                baseline_cost: *baseline_cost,
                confirmation_check,
                hypotheses: &case.hypotheses,
                element_span: &span,
                settings,
                unconfirmed_core: None,
            };
            let outcome = run_shrinking_pass(
                session.as_mut(),
                &input,
                Shrinking::Enabled {
                    budget: &mut budget,
                },
            )
            .expect("the invariant guards hold");
            records.extend(outcome.records);
            shrink_ran = true;
        }
        ran.push(Ran {
            key: QueryKey::Obligation(id.clone()),
            normal_rlimit: case.normal_rlimit,
            all_labels: case.labels(),
            records,
            spent_around_initial: (before, after),
            shrink_ran,
        });
    }
    (ran, solver.calls())
}

/// Check one obligation's calls and records against the formulas.
fn check_obligation(
    r: &Ran,
    calls: &[Call],
    settings: &CheckSettings,
) -> Result<(), TestCaseError> {
    let mine: Vec<&Call> = calls.iter().filter(|c| c.query == r.key).collect();
    prop_assert!(!mine.is_empty(), "{:?}: no Check ran", r.key);

    // Exactly one Initial_Check, first, every Label enabled (7.1).
    let initials = mine
        .iter()
        .filter(|c| c.kind == CallKind::InitialCheck)
        .count();
    prop_assert_eq!(initials, 1, "{:?}: Initial_Checks", r.key);
    let first = mine[0];
    prop_assert_eq!(first.kind, CallKind::InitialCheck);
    prop_assert_eq!(&first.enabled, &r.all_labels);
    prop_assert_eq!(
        first.rlimit,
        expected_initial_limit(r.normal_rlimit),
        "{:?}: Initial_Check limit for L = {:?}",
        r.key,
        r.normal_rlimit
    );

    // One Check_Record per Check, with the limit the Check ran under.
    prop_assert_eq!(
        r.records.len(),
        mine.len(),
        "{:?}: one record per Check",
        r.key
    );
    for (rec, call) in r.records.iter().zip(&mine) {
        prop_assert_eq!(rec.resource_limit, call.rlimit, "{:?}", rec.id);
        prop_assert_eq!(rec.resources_consumed, call.outcome.resources_consumed);
        prop_assert_eq!(call.seed, settings.seed, "one Solver_Seed for every Check");
        // A limit is never exceeded (8.4), whatever the result.
        if let Some(limit) = call.rlimit {
            prop_assert!(
                call.outcome.resources_consumed <= limit,
                "{:?} consumed {} over its limit {}",
                rec.id,
                call.outcome.resources_consumed,
                limit
            );
        }
    }
    prop_assert_eq!(r.records[0].kind, CheckKind::Initial);

    // The Confirmation_Check runs exactly when the Initial_Check returned
    // unsat (with a core, which the mock always gives), with exactly the
    // Initial_Core enabled, under the glossary limit (7.4).
    let initial_out = &first.outcome;
    if initial_out.result != CheckResult::Unsat {
        prop_assert_eq!(
            mine.len(),
            1,
            "{:?}: Checks after a non-unsat Initial_Check",
            r.key
        );
        return Ok(());
    }
    prop_assert!(mine.len() >= 2, "{:?}: no Confirmation_Check", r.key);
    let baseline = initial_out.resources_consumed;
    let limit = expected_check_limit(settings.cost_multiplier, baseline);
    let confirmation = mine[1];
    prop_assert_eq!(confirmation.kind, CallKind::CheckWithLabels);
    prop_assert_eq!(Some(&confirmation.enabled), initial_out.core.as_ref());
    prop_assert_eq!(
        confirmation.rlimit,
        Some(limit),
        "{:?}: Confirmation_Check limit for baseline {} × {}",
        r.key,
        baseline,
        settings.cost_multiplier
    );
    prop_assert_eq!(r.records[1].kind, CheckKind::Confirmation);

    // Every Shrink_Check: the same limit, inside the Initial_Core (8.4).
    for (call, rec) in mine[2..].iter().zip(&r.records[2..]) {
        prop_assert_eq!(rec.kind, CheckKind::Shrink);
        prop_assert_eq!(
            call.kind,
            CallKind::CheckWithLabels,
            "no Initial_Check while shrinking"
        );
        prop_assert_eq!(call.rlimit, Some(limit), "{:?}", rec.id);
    }
    if confirmation.outcome.result != CheckResult::Unsat {
        prop_assert_eq!(
            mine.len(),
            2,
            "{:?}: Shrink_Checks after a failed confirmation",
            r.key
        );
        prop_assert!(!r.shrink_ran);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Strategies
// ---------------------------------------------------------------------------

/// Scripted resources up to 1,000 (every Confirmation and Shrink limit at
/// the minimum) or up to 3,000,000 (limits above it, Initial_Checks under a
/// small normal limit hitting it, Shrink_Checks hitting theirs).
fn cases() -> impl Strategy<Value = (ObligationSet, Oracle)> {
    prop_oneof![Just(1_000u64), Just(3_000_000u64)].prop_flat_map(|max_resources| {
        obligations_with_oracle(
            ObligationParams::default(),
            OracleParams {
                max_resources,
                max_duration_ms: 400,
                ..OracleParams::arbitrary()
            },
        )
    })
}

/// Finite and greater than 0 (Requirement 1.11), whole and fractional, and
/// large enough for a limit past Z3's largest.
fn cost_multiplier() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(3.0),
        Just(2_000.0),
        Just(1.0),
        0.001f64..1.0,
        1.0f64..20.0,
        (1u32..40).prop_map(|n| f64::from(n) / 8.0),
    ]
}

fn settings() -> impl Strategy<Value = CheckSettings> {
    (any::<u32>(), cost_multiplier()).prop_map(|(seed, cost_multiplier)| CheckSettings {
        seed,
        cost_multiplier,
    })
}

/// Zero, short enough to stop Shrink_Checks, or ample.
fn budget() -> impl Strategy<Value = Duration> {
    prop_oneof![
        Just(Duration::ZERO),
        (0u64..600).prop_map(Duration::from_millis),
        Just(Duration::from_secs(3600)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn one_initial_check_and_limits_follow_the_formulas(
        (set, oracle) in cases(),
        settings in settings(),
        budget in budget(),
    ) {
        let (ran, calls) = analyze(&set, &oracle, &settings, budget);
        let supported = set.obligations.iter().filter(|o| !set.is_unsupported(o)).count();
        prop_assert_eq!(ran.len(), supported);
        for r in &ran {
            check_obligation(r, &calls, &settings)?;
            // Initial and Confirmation Checks are not charged (7.10).
            prop_assert_eq!(
                r.spent_around_initial.0,
                r.spent_around_initial.1,
                "{:?}: Initial or Confirmation time charged to the budget",
                r.key
            );
        }
        // No Check of an unsupported obligation (by the harness; see header).
        for case in set.obligations.iter().filter(|o| set.is_unsupported(o)) {
            let key = QueryKey::Obligation(case.id().clone());
            prop_assert!(calls.iter().all(|c| c.query != key));
        }
    }

    #[test]
    fn initial_and_confirmation_checks_run_with_a_zero_budget(
        (set, oracle) in cases(),
        settings in settings(),
    ) {
        let (ran, calls) = analyze(&set, &oracle, &settings, Duration::ZERO);
        for r in &ran {
            check_obligation(r, &calls, &settings)?;
            let mine: Vec<&Call> = calls.iter().filter(|c| c.query == r.key).collect();
            // The Initial_Check ran, and the Confirmation_Check whenever the
            // Initial_Check was unsat; no Shrink_Check could start (9.7).
            let initial_unsat = mine[0].outcome.result == CheckResult::Unsat;
            prop_assert_eq!(mine.len(), if initial_unsat { 2 } else { 1 }, "{:?}", r.key);
            prop_assert_eq!(r.spent_around_initial.1, Duration::ZERO);
        }
    }
}

/// The generated cases reach what the property is about: limits above the
/// minimum, Checks that hit their limit, Shrink_Checks, absent normal
/// limits, and unsupported obligations.
#[test]
fn generated_cases_cover_the_limits() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let strategy = (cases(), settings(), budget());
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..400 {
        let ((set, oracle), settings, budget) = strategy.new_tree(&mut runner).unwrap().current();
        if set.obligations.iter().any(|o| set.is_unsupported(o)) {
            seen.insert("unsupported obligation");
        }
        let (ran, calls) = analyze(&set, &oracle, &settings, budget);
        for r in &ran {
            if r.normal_rlimit.is_none() {
                seen.insert("no normal limit");
            }
            for rec in &r.records {
                match rec.kind {
                    CheckKind::Shrink => seen.insert("shrink check"),
                    CheckKind::Confirmation => seen.insert("confirmation check"),
                    _ => seen.insert("initial check"),
                };
                if rec.result == CheckResult::ResourceLimitExceeded
                    && rec.resource_limit == Some(rec.resources_consumed)
                {
                    seen.insert(match rec.kind {
                        CheckKind::Initial => "initial check at its limit",
                        _ => "confirmation or shrink check at its limit",
                    });
                }
                if rec.kind != CheckKind::Initial
                    && rec
                        .resource_limit
                        .is_some_and(|l| l > MINIMUM_RESOURCE_LIMIT)
                {
                    seen.insert("limit above the minimum");
                }
                if rec.kind != CheckKind::Initial
                    && rec.resource_limit == Some(MINIMUM_RESOURCE_LIMIT)
                {
                    seen.insert("limit at the minimum");
                }
            }
        }
        if calls.len() > ran.len() * 2 {
            seen.insert("more than two Checks in a set");
        }
    }
    for case in [
        "unsupported obligation",
        "no normal limit",
        "initial check",
        "confirmation check",
        "shrink check",
        "initial check at its limit",
        "confirmation or shrink check at its limit",
        "limit above the minimum",
        "limit at the minimum",
    ] {
        assert!(seen.contains(case), "never generated: {case}");
    }
}
