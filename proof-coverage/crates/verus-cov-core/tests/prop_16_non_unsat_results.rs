// Feature: verus-cov, Property 16: Non-unsat Initial or Confirmation checks suppress shrinking with the right reason
//
// For all obligations, if the Initial_Check is not Unsat the Core_Analyzer
// records an Instrumentation_Divergence and marks every labeled/unlabelable
// element Assumed_Necessary(instrumentation_divergence) and runs no
// Confirmation_Check or Shrink_Check; if the Confirmation_Check is not Unsat
// no Shrinking_Pass starts from the Initial_Core: the step is
// `CoreNotConfirmed`, after which the analyzer runs the Fallback_Pass (8.15,
// `analyzer.rs` tests) or, with shrinking disabled, marks them
// Assumed_Necessary(core_not_confirmed) and leaves the Final_Core undefined.
// Validates: Requirements 7.5, 7.6, 7.8, 7.9
//
// What runs here: `run_initial_and_confirmation` per obligation against the
// G-oracle's MockSolver (arbitrary mode), through a session wrapper that can
// break the Initial_Check's contract (an unsat with no core, or a core
// naming a Label the query does not have), which the mock never does. The
// test reads what the solver returned from the wrapper's log and checks the
// Check_Records, the Instrumentation_Divergence, the `NextStep`, the solver
// calls, and the obligation fields `apply_to` fills. An unsat answer without
// a usable core counts as non-unsat (`checks.rs`: recorded as solver_error).
//
// Waiting for later tasks:
// - Task 9.1 (`obligation_status.rs`): the Obligation_Statuses themselves.
//   `checks.rs` assigns none; it returns `NextStep`, and the test checks the
//   variant that names the reason: `Divergence` for
//   Assumed_Necessary(instrumentation_divergence) and `CoreNotConfirmed` for
//   Assumed_Necessary(core_not_confirmed) (see `required_reason`). That the
//   status goes to every element with a Label or unlabelable in the query,
//   whether or not its Label is in the Initial_Core, is 9.1's to keep and
//   its tests' to check.
// - Task 12.1 (`analyzer.rs`): that no Shrinking_Pass runs after a
//   non-`Confirmed` step, and that the analysis continues with the remaining
//   obligations (7.9). The harness here follows `NextStep` itself: the
//   Shrinking_Pass needs `Confirmed`'s Initial_Core, Baseline_Cost and
//   Confirmation_Check, so no other step can start one, and each obligation
//   of the set gets its own session whatever the previous one returned.
//
// The oracle decides the expected step from the solver's answers alone; it
// shares no code with `checks.rs` or `shrink.rs`.

use proptest::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use verus_cov_core::checks::{
    CheckSettings, InitialChecks, NextStep, run_initial_and_confirmation,
};
use verus_cov_core::solver_api::{
    CheckOutcome, InterruptHandle, Label, LabelSet, QueryRef, SolverProvider, SolverSession,
};
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::obligation::InstrumentationDivergence;
use verus_cov_model::status::StatusReason;
use verus_cov_testkit::gen_obligation::{ObligationCase, ObligationParams, ObligationSet};
use verus_cov_testkit::gen_oracle::{Oracle, OracleParams, obligations_with_oracle};

// ---------------------------------------------------------------------------
// A session that breaks the Initial_Check's contract on request
// ---------------------------------------------------------------------------

/// What the wrapper does to an unsat Initial_Check's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Corrupt {
    Nothing,
    /// Unsat with no Unsat_Core.
    DropCore,
    /// Unsat with a core that names a Label the query does not declare.
    ForeignLabel,
}

/// No generated Label has this name: they all start with the Labeler's
/// prefix.
fn foreign_label() -> Label {
    Label::new("not_a_coverage_label")
}

/// One Check as the code under test saw it.
#[derive(Debug, Clone)]
struct Returned {
    initial: bool,
    enabled: Option<LabelSet>,
    rlimit: Option<u64>,
    outcome: CheckOutcome,
}

struct Corrupting {
    inner: Box<dyn SolverSession>,
    corrupt: Corrupt,
    log: Rc<RefCell<Vec<Returned>>>,
}

impl SolverSession for Corrupting {
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
        let mut outcome = self.inner.initial_check(rlimit, seed);
        if outcome.result == CheckResult::Unsat {
            match self.corrupt {
                Corrupt::Nothing => {}
                Corrupt::DropCore => outcome.core = None,
                Corrupt::ForeignLabel => {
                    outcome
                        .core
                        .get_or_insert_with(LabelSet::new)
                        .insert(foreign_label());
                }
            }
        }
        self.log.borrow_mut().push(Returned {
            initial: true,
            enabled: None,
            rlimit,
            outcome: outcome.clone(),
        });
        outcome
    }

    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        let outcome = self.inner.check_with_labels(enabled, rlimit, seed);
        self.log.borrow_mut().push(Returned {
            initial: false,
            enabled: Some(enabled.clone()),
            rlimit,
            outcome: outcome.clone(),
        });
        outcome
    }

    fn interrupt_handle(&self) -> InterruptHandle {
        self.inner.interrupt_handle()
    }
}

// ---------------------------------------------------------------------------
// Oracle
// ---------------------------------------------------------------------------

/// What the requirements make of the two Checks' answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Expected {
    /// 7.6, 7.9: the Initial_Check was not unsat (or gave no usable core).
    Divergence,
    /// 7.5, 7.8: the Confirmation_Check was not unsat.
    CoreNotConfirmed,
    Confirmed,
}

/// The Status_Reason the requirements name for the step: what task 9.1
/// gives every element with a Label (and not unlabelable) in the query.
fn required_reason(e: Expected) -> Option<StatusReason> {
    match e {
        Expected::Divergence => Some(StatusReason::InstrumentationDivergence),
        Expected::CoreNotConfirmed => Some(StatusReason::CoreNotConfirmed),
        Expected::Confirmed => None,
    }
}

fn step_of(next: &NextStep) -> Expected {
    match next {
        NextStep::Divergence => Expected::Divergence,
        NextStep::CoreNotConfirmed => Expected::CoreNotConfirmed,
        NextStep::Confirmed { .. } => Expected::Confirmed,
    }
}

/// An unsat Initial_Check answer backs a core only with a core of the
/// query's Labels (every Label is enabled in the Initial_Check).
fn usable_core<'a>(out: &'a CheckOutcome, all: &LabelSet) -> Option<&'a LabelSet> {
    if out.result != CheckResult::Unsat {
        return None;
    }
    out.core
        .as_ref()
        .filter(|core| core.iter().all(|l| all.contains(l)))
}

/// What one obligation came to, for the coverage test.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Seen {
    step: Expected,
    initial: CheckResult,
    confirmation: Option<CheckResult>,
    corrupt: Corrupt,
    empty_core: bool,
}

/// Run one obligation and check Property 16 for it.
fn check_one(
    oracle: &Oracle,
    case: &ObligationCase,
    corrupt: Corrupt,
    settings: &CheckSettings,
) -> Result<Seen, TestCaseError> {
    let id = case.id();
    let all = case.labels();
    prop_assert!(!all.contains(&foreign_label()));
    let mut solver = oracle.solver();
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut session = Corrupting {
        inner: solver.open(QueryRef::Obligation(id)).expect("scripted"),
        corrupt,
        log: Rc::clone(&log),
    };
    let r: InitialChecks = run_initial_and_confirmation(
        &mut session,
        id,
        &case.hypotheses,
        case.normal_rlimit,
        settings,
    );
    let log = log.borrow().clone();

    prop_assert!(
        !log.is_empty() && log[0].initial,
        "{id:?}: Initial_Check first"
    );
    prop_assert!(
        log[1..].iter().all(|c| !c.initial),
        "{id:?}: one Initial_Check"
    );
    let initial = &log[0].outcome;
    let core = usable_core(initial, &all);
    let expected = match core {
        None => Expected::Divergence,
        Some(_) if log.get(1).map(|c| c.outcome.result) == Some(CheckResult::Unsat) => {
            Expected::Confirmed
        }
        Some(_) => Expected::CoreNotConfirmed,
    };

    // The step, and with it the Status_Reason (7.5, 7.6).
    prop_assert_eq!(
        step_of(&r.next),
        expected,
        "{:?}: Initial {:?} (core {:?}), Confirmation {:?}",
        id,
        initial.result,
        initial.core,
        log.get(1).map(|c| c.outcome.result)
    );
    prop_assert_eq!(required_reason(step_of(&r.next)), required_reason(expected));

    // One Check_Record per Check that ran (7.7), the Initial_Check first.
    prop_assert_eq!(r.records.len(), log.len());
    prop_assert_eq!(r.records[0].kind, CheckKind::Initial);
    prop_assert_eq!(&r.initial_check, &r.records[0].id);
    prop_assert_eq!(r.records[0].obligation.as_ref(), Some(id));

    // The obligation fields, written over stale values: the Final_Core is
    // never touched here.
    let mut ob = case.obligation.clone();
    ob.final_core = None;
    ob.baseline_cost = Some(u64::MAX);
    ob.confirmation_check = Some(CheckResult::Unsat);
    ob.initial_core = Some(Vec::new());
    r.apply_to(&mut ob);
    prop_assert_eq!(ob.final_core, None, "{:?}: Final_Core defined", id);

    match expected {
        Expected::Divergence => {
            // 7.9: no Confirmation_Check, no Shrink_Check.
            prop_assert_eq!(log.len(), 1, "{:?}: Checks after a divergence", id);
            // An unsat answer without a usable core is recorded as
            // solver_error; any other answer as returned.
            let recorded = if initial.result == CheckResult::Unsat {
                CheckResult::SolverError
            } else {
                initial.result
            };
            prop_assert_eq!(r.records[0].result, recorded);
            prop_assert_eq!(r.initial_result, recorded);
            // 7.6: the divergence names the obligation, the result and the
            // Initial_Check's record.
            prop_assert_eq!(
                r.divergence.as_ref(),
                Some(&InstrumentationDivergence {
                    obligation: id.clone(),
                    initial_check_result: recorded,
                    initial_check: r.records[0].id.clone(),
                })
            );
            prop_assert_eq!(r.baseline_cost, None);
            prop_assert_eq!(r.initial_core.as_ref(), None);
            prop_assert_eq!(r.confirmation_result, None);
            prop_assert_eq!(ob.initial_check, Some(recorded));
            prop_assert_eq!(ob.baseline_cost, None);
            prop_assert_eq!(ob.initial_core, None);
            prop_assert_eq!(ob.confirmation_check, None);
        }
        Expected::CoreNotConfirmed | Expected::Confirmed => {
            let core = core.expect("usable");
            // Exactly one Confirmation_Check, with the Initial_Core, and
            // nothing after it from these Checks (7.4, 7.8).
            prop_assert_eq!(log.len(), 2, "{:?}: Checks after the Confirmation", id);
            prop_assert_eq!(log[1].enabled.as_ref(), Some(core));
            prop_assert!(log[1].rlimit.is_some());
            let confirmation = log[1].outcome.result;
            prop_assert_eq!(r.records[1].kind, CheckKind::Confirmation);
            prop_assert_eq!(r.records[1].result, confirmation);
            prop_assert_eq!(r.initial_result, CheckResult::Unsat);
            prop_assert_eq!(r.records[0].result, CheckResult::Unsat);
            prop_assert_eq!(r.divergence.as_ref(), None);
            prop_assert_eq!(r.confirmation_result, Some(confirmation));
            prop_assert_eq!(r.baseline_cost, Some(initial.resources_consumed));
            prop_assert_eq!(r.initial_core.as_ref().map(|c| &c.labels), Some(core));
            prop_assert_eq!(ob.initial_check, Some(CheckResult::Unsat));
            prop_assert_eq!(ob.confirmation_check, Some(confirmation));
            prop_assert_eq!(ob.baseline_cost, Some(initial.resources_consumed));
            let by_label: BTreeMap<_, _> =
                case.hypotheses.labels.iter().map(|(e, l)| (l, e)).collect();
            let mut elements: Vec<_> = core.iter().map(|l| by_label[l].clone()).collect();
            elements.sort();
            prop_assert_eq!(ob.initial_core.as_ref(), Some(&elements));
            if let NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } = &r.next
            {
                prop_assert_eq!(&initial_core.labels, core);
                prop_assert_eq!(*baseline_cost, initial.resources_consumed);
                prop_assert_eq!(confirmation_check, &r.records[1].id);
            }
        }
    }

    Ok(Seen {
        step: expected,
        initial: initial.result,
        confirmation: log.get(1).map(|c| c.outcome.result),
        corrupt,
        empty_core: core.is_some_and(|c| c.is_empty()),
    })
}

fn check_set(
    set: &ObligationSet,
    oracle: &Oracle,
    corruptions: &[Corrupt],
    settings: &CheckSettings,
) -> Result<Vec<Seen>, TestCaseError> {
    let mut seen = Vec::new();
    for (i, case) in set.obligations.iter().enumerate() {
        if set.is_unsupported(case) {
            continue; // Requirement 11.7: the analyzer's to skip (task 12.1).
        }
        let corrupt = corruptions[i % corruptions.len()];
        seen.push(check_one(oracle, case, corrupt, settings)?);
    }
    Ok(seen)
}

// ---------------------------------------------------------------------------
// Strategies
// ---------------------------------------------------------------------------

fn cases() -> impl Strategy<Value = (ObligationSet, Oracle)> {
    obligations_with_oracle(ObligationParams::default(), OracleParams::arbitrary())
}

fn corruptions() -> impl Strategy<Value = Vec<Corrupt>> {
    prop::collection::vec(
        prop_oneof![
            3 => Just(Corrupt::Nothing),
            1 => Just(Corrupt::DropCore),
            1 => Just(Corrupt::ForeignLabel),
        ],
        1..6,
    )
}

fn settings() -> impl Strategy<Value = CheckSettings> {
    (any::<u32>(), 0.01f64..10.0).prop_map(|(seed, cost_multiplier)| CheckSettings {
        seed,
        cost_multiplier,
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn non_unsat_results_stop_the_obligation_with_the_right_step(
        (set, oracle) in cases(),
        corruptions in corruptions(),
        settings in settings(),
    ) {
        check_set(&set, &oracle, &corruptions, &settings)?;
    }
}

/// The generators reach every branch the property names.
#[test]
fn generated_cases_cover_every_branch() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, TestRunner};
    use std::collections::BTreeSet;

    let mut runner = TestRunner::new(Config::default());
    let strategy = (cases(), corruptions(), settings());
    let mut seen: BTreeSet<Seen> = BTreeSet::new();
    for _ in 0..400 {
        let ((set, oracle), corruptions, settings) =
            strategy.new_tree(&mut runner).unwrap().current();
        seen.extend(check_set(&set, &oracle, &corruptions, &settings).unwrap());
    }
    let any = |f: &dyn Fn(&Seen) -> bool| seen.iter().any(f);
    let mut missing = Vec::new();
    for result in [
        CheckResult::Sat,
        CheckResult::Incomplete,
        CheckResult::Unknown,
        CheckResult::ResourceLimitExceeded,
        CheckResult::SolverError,
    ] {
        if !any(&|s| s.step == Expected::Divergence && s.initial == result) {
            missing.push(format!("Initial_Check {result:?}"));
        }
        if !any(&|s| s.step == Expected::CoreNotConfirmed && s.confirmation == Some(result)) {
            missing.push(format!("Confirmation_Check {result:?}"));
        }
    }
    for corrupt in [Corrupt::DropCore, Corrupt::ForeignLabel] {
        if !any(&|s| {
            s.step == Expected::Divergence
                && s.initial == CheckResult::Unsat
                && s.corrupt == corrupt
        }) {
            missing.push(format!("unsat Initial_Check with {corrupt:?}"));
        }
    }
    if !any(&|s| s.step == Expected::Confirmed) {
        missing.push("Confirmed".into());
    }
    if !any(&|s| s.empty_core && s.step != Expected::Divergence) {
        missing.push("an empty Initial_Core".into());
    }
    assert!(missing.is_empty(), "never generated: {missing:?}");
}
