//! Integration tests of the Z3 session against a real Z3 (task 21.3;
//! Requirements 7.3, 8.8, 9.2, 19.1).
//!
//! The Z3 is the one named by `VERUS_Z3_PATH`: the pinned Z3 4.16.0 when
//! `.tools/env.sh` is sourced. Every test prints a reason and returns when
//! the variable is unset or names no file, so `cargo test` passes without
//! Z3. The queries are small and handwritten; a Verus-produced labeled query
//! is not used, because the captured one in `spikes/01-hypothesis-labeling`
//! relies on a module prelude that the capture does not contain.
//!
//! Folds in the smoke tests of tasks 21.1 and 21.2.

use std::path::PathBuf;
use std::time::{Duration, Instant};
use verus_cov_core::driver_api::{HypothesisMap, QueryAccess};
use verus_cov_core::solver_api::{
    CheckOutcome, Label, LabelSet, QueryError, QueryRef, SmtQuery, SolverProvider, SolverSession,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::TIME_BUDGET_STOP_LATENCY;
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_solver::z3_session::{Z3Provider, Z3Session};

/// The Z3 to test, or `None` (with the reason printed) to skip.
fn z3() -> Option<PathBuf> {
    let Some(path) = std::env::var_os("VERUS_Z3_PATH") else {
        eprintln!("skipped: VERUS_Z3_PATH is not set");
        return None;
    };
    let path = PathBuf::from(path);
    if path.is_file() {
        Some(path)
    } else {
        eprintln!("skipped: VERUS_Z3_PATH names no file");
        None
    }
}

fn labels(names: &[&str]) -> LabelSet {
    names.iter().map(|n| Label::new(*n)).collect()
}

/// The parts of an outcome that must repeat exactly: not the duration.
fn repeatable(o: &CheckOutcome) -> (CheckResult, Option<LabelSet>, u64) {
    (o.result, o.core.clone(), o.resources_consumed)
}

/// `x > 0` under `cov%a`, `x < 0` under `cov%b`, `x = 5` under `e 1`, and
/// `x = 6` under `e 2` (names that need quoting): unsat with exactly `cov%a`
/// and `cov%b` enabled, or with `e 1` and `e 2`.
fn labeled_query() -> SmtQuery {
    SmtQuery {
        script: "(declare-const cov%a Bool)\n\
                 (declare-const cov%b Bool)\n\
                 (declare-const |e 1| Bool)\n\
                 (declare-const |e 2| Bool)\n\
                 (declare-const x Int)\n\
                 (assert (=> cov%a (> x 0)))\n\
                 (assert (=> cov%b (< x 0)))\n\
                 (assert (=> |e 1| (= x 5)))\n\
                 (assert (=> |e 2| (= x 6)))"
            .into(),
        labels: labels(&["cov%a", "cov%b", "e 1", "e 2"]),
    }
}

/// Unsat only through 20 rounds of quantifier instantiation, so a Check
/// consumes a resource count worth comparing: `f(x) = f(x-1) + 1` under
/// `cov%p`, `f(0) = 0` under `cov%q`, `f(20) /= 20` under `cov%r`.
fn chain_query() -> SmtQuery {
    SmtQuery {
        script: "(declare-const cov%p Bool)\n\
                 (declare-const cov%q Bool)\n\
                 (declare-const cov%r Bool)\n\
                 (declare-fun f (Int) Int)\n\
                 (assert (=> cov%p (forall ((x Int)) \
                   (! (= (f x) (+ (f (- x 1)) 1)) :pattern ((f x))))))\n\
                 (assert (=> cov%q (= (f 0) 0)))\n\
                 (assert (=> cov%r (not (= (f 20) 20))))"
            .into(),
        labels: labels(&["cov%p", "cov%q", "cov%r"]),
    }
}

/// A matching loop under `cov%q` that never ends without a limit, and a
/// contradiction under `cov%a` and `cov%b`.
fn loop_query() -> SmtQuery {
    SmtQuery {
        script: "(declare-const cov%q Bool)\n\
                 (declare-const cov%a Bool)\n\
                 (declare-const cov%b Bool)\n\
                 (declare-const w Int)\n\
                 (declare-fun f (Int) Int)\n\
                 (assert (=> cov%q (forall ((z Int)) \
                   (! (> (f z) (f (+ z 1))) :pattern ((f z))))))\n\
                 (assert (=> cov%q (> (f 0) 0)))\n\
                 (assert (=> cov%a (> w 0)))\n\
                 (assert (=> cov%b (< w 0)))"
            .into(),
        labels: labels(&["cov%q", "cov%a", "cov%b"]),
    }
}

/// Under `cov%h`, x³ + y³ = z³ with x, y, z > 1: nonlinear arithmetic that
/// Z3 does not settle in seconds. `cov%a` and `cov%b` contradict.
fn hard_query() -> SmtQuery {
    SmtQuery {
        script: "(declare-const cov%h Bool)\n\
                 (declare-const cov%a Bool)\n\
                 (declare-const cov%b Bool)\n\
                 (declare-const x Int)\n\
                 (declare-const y Int)\n\
                 (declare-const z Int)\n\
                 (declare-const w Int)\n\
                 (assert (=> cov%h (and (> x 1) (> y 1) (> z 1) \
                   (= (+ (* x x x) (* y y y)) (* z z z)))))\n\
                 (assert (=> cov%a (> w 0)))\n\
                 (assert (=> cov%b (< w 0)))"
            .into(),
        labels: labels(&["cov%h", "cov%a", "cov%b"]),
    }
}

// ---------------------------------------------------------------------------
// Check entry points and cores (7.3)
// ---------------------------------------------------------------------------

#[test]
fn every_entry_point_and_cores_within_the_enabled_labels() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, labeled_query()).unwrap();

    // The Initial_Check enables every Label and returns a core of them.
    let initial = s.initial_check(Some(1_000_000), 0);
    assert_eq!(initial.result, CheckResult::Unsat, "{:?}", s.last_failure());
    let core = initial.core.clone().expect("a core on unsat");
    assert!(core.is_subset(&labeled_query().labels));
    assert!(
        core == labels(&["cov%a", "cov%b"]) || core == labels(&["e 1", "e 2"]),
        "a minimal contradiction: {core:?}"
    );
    assert!(initial.resources_consumed > 0);
    assert!(initial.resources_consumed <= 1_000_000);

    // Quoted names come back unquoted in a core.
    let mut q = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(declare-const |e 1| Bool)\n\
                     (declare-const |e 2| Bool)\n\
                     (declare-const x Int)\n\
                     (assert (=> |e 1| (= x 5)))\n\
                     (assert (=> |e 2| (= x 6)))"
                .into(),
            labels: labels(&["e 1", "e 2"]),
        },
    )
    .unwrap();
    let quoted = q.initial_check(None, 0);
    assert_eq!(quoted.result, CheckResult::Unsat, "{:?}", q.last_failure());
    assert_eq!(quoted.core, Some(labels(&["e 1", "e 2"])));

    // check_with_labels: no core is asked for, unsat or not.
    let confirm = s.check_with_labels(&labels(&["cov%a", "cov%b"]), Some(1_000_000), 0);
    assert_eq!(confirm.result, CheckResult::Unsat);
    assert_eq!(confirm.core, None);
    let sat = s.check_with_labels(&labels(&["cov%a", "e 1"]), None, 0);
    assert_eq!(sat.result, CheckResult::Sat);
    assert_eq!(sat.core, None);

    // The empty set, as a Precondition_Check sends it.
    let none = s.check_with_labels(&LabelSet::new(), Some(10_000), 0);
    assert_eq!(none.result, CheckResult::Sat);
    assert_eq!(none.core, None);
}

/// Z3's core also names the query's `:named` assertions; Verus's prelude
/// has one (`prelude_axiom_array_index`) in every query. The core the
/// session returns holds only enabled Labels, and it is still a core.
#[test]
fn named_assertions_are_not_labels_of_the_core() {
    let Some(z3) = z3() else { return };
    let script = "(declare-const cov%a Bool)\n\
                  (declare-const cov%b Bool)\n\
                  (declare-const x Int)\n\
                  (assert (! (> x 0) :named prelude_axiom_array_index))\n\
                  (assert (=> cov%a (< x 0)))\n\
                  (assert (=> cov%b (= x 7)))";
    let mut s = Z3Session::start(
        &z3,
        SmtQuery {
            script: script.into(),
            labels: labels(&["cov%a", "cov%b"]),
        },
    )
    .unwrap();
    let initial = s.initial_check(None, 0);
    assert_eq!(initial.result, CheckResult::Unsat, "{:?}", s.last_failure());
    assert_eq!(initial.core, Some(labels(&["cov%a"])));
    let confirm = s.check_with_labels(&labels(&["cov%a"]), None, 0);
    assert_eq!(confirm.result, CheckResult::Unsat);
}

#[test]
fn an_unguarded_contradiction_gives_an_empty_core_and_an_unsat_empty_set() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(declare-const cov%a Bool)\n\
                     (declare-const x Int)\n\
                     (assert (=> cov%a (> x 0)))\n\
                     (assert (> x 1))\n\
                     (assert (< x 0))"
                .into(),
            labels: labels(&["cov%a"]),
        },
    )
    .unwrap();
    let initial = s.initial_check(None, 0);
    assert_eq!(initial.result, CheckResult::Unsat, "{:?}", s.last_failure());
    assert_eq!(initial.core, Some(LabelSet::new()));
    let none = s.check_with_labels(&LabelSet::new(), None, 0);
    assert_eq!(none.result, CheckResult::Unsat);
}

#[test]
fn a_label_that_cannot_be_a_symbol_is_refused_at_start() {
    let Some(z3) = z3() else { return };
    let err = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(declare-const x Int)".into(),
            labels: labels(&["a|b"]),
        },
    )
    .err()
    .expect("refused");
    assert!(matches!(err, QueryError::Unavailable { .. }), "{err:?}");
}

// ---------------------------------------------------------------------------
// Determinism (19.1)
// ---------------------------------------------------------------------------

#[test]
fn repeated_checks_with_one_seed_repeat_exactly() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, chain_query()).unwrap();
    let first = s.initial_check(Some(10_000_000), 7);
    assert_eq!(first.result, CheckResult::Unsat, "{:?}", s.last_failure());
    assert_eq!(first.core, Some(labels(&["cov%p", "cov%q", "cov%r"])));
    assert!(
        first.resources_consumed > 1_000,
        "a count worth comparing: {}",
        first.resources_consumed
    );
    let all = labels(&["cov%p", "cov%q", "cov%r"]);
    let confirm = s.check_with_labels(&all, Some(10_000_000), 7);
    for i in 0..10 {
        assert_eq!(
            repeatable(&s.initial_check(Some(10_000_000), 7)),
            repeatable(&first),
            "Initial_Check repeat {i}"
        );
        assert_eq!(
            repeatable(&s.check_with_labels(&all, Some(10_000_000), 7)),
            repeatable(&confirm),
            "check_with_labels repeat {i}"
        );
    }
    // Fresh sessions, so fresh processes, give the same outcomes.
    for i in 0..3 {
        let mut fresh = Z3Session::start(&z3, chain_query()).unwrap();
        assert_eq!(
            repeatable(&fresh.initial_check(Some(10_000_000), 7)),
            repeatable(&first),
            "fresh session {i}"
        );
    }
}

#[test]
fn the_seed_is_reported_and_other_seeds_keep_the_result() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, chain_query()).unwrap();
    let mut counts = Vec::new();
    for seed in [0u32, 1, 2, 3, 12_345] {
        let o = s.initial_check(Some(10_000_000), seed);
        assert_eq!(o.result, CheckResult::Unsat, "seed {seed}");
        assert_eq!(o.core, Some(labels(&["cov%p", "cov%q", "cov%r"])));
        // Each seed repeats itself.
        assert_eq!(
            repeatable(&s.initial_check(Some(10_000_000), seed)),
            repeatable(&o)
        );
        counts.push((seed, o.resources_consumed));
    }
    // Whether the count depends on the seed is recorded, not required.
    eprintln!("resources per seed: {counts:?}");
}

#[test]
fn a_check_does_not_depend_on_the_checks_before_it() {
    let Some(z3) = z3() else { return };
    let all = labels(&["cov%p", "cov%q", "cov%r"]);
    let mut alone = Z3Session::start(&z3, chain_query()).unwrap();
    let baseline = alone.check_with_labels(&all, Some(10_000_000), 3);
    assert_eq!(baseline.result, CheckResult::Unsat);

    // Other Checks first, with other Labels, limits and seeds: the context
    // is reset before every Check, so nothing they did carries over.
    let mut s = Z3Session::start(&z3, chain_query()).unwrap();
    assert_eq!(
        s.check_with_labels(&labels(&["cov%p", "cov%q"]), Some(10_000_000), 9)
            .result,
        CheckResult::ResourceLimitExceeded,
        "the matching loop of the quantified sat case uses up the limit"
    );
    assert_eq!(
        s.check_with_labels(&labels(&["cov%q", "cov%r"]), None, 1)
            .result,
        CheckResult::Sat
    );
    assert_eq!(
        s.initial_check(Some(50), 0).result,
        CheckResult::ResourceLimitExceeded
    );
    assert_eq!(
        repeatable(&s.check_with_labels(&all, Some(10_000_000), 3)),
        repeatable(&baseline)
    );
    // An assumption is not kept: `cov%q` and `cov%r` alone are sat again.
    assert_eq!(
        s.check_with_labels(&labels(&["cov%q", "cov%r"]), None, 1)
            .result,
        CheckResult::Sat
    );
}

// ---------------------------------------------------------------------------
// Resource limits (8.8)
// ---------------------------------------------------------------------------

#[test]
fn an_exhausted_limit_consumes_exactly_the_limit() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, loop_query()).unwrap();
    // Limits at which Z3 4.16.0 gives the reason `canceled` on this query;
    // at others it gives `(incomplete quantifiers)`, the defect reproduced
    // by `an_exhausted_limit_with_another_reason_is_still_exceeded`.
    for limit in [50u64, 1_000, 100_000] {
        let o = s.check_with_labels(&labels(&["cov%q"]), Some(limit), 0);
        assert_eq!(
            o.result,
            CheckResult::ResourceLimitExceeded,
            "limit {limit}: {:?}",
            s.last_failure()
        );
        assert_eq!(o.resources_consumed, limit, "exactly the limit");
        assert_eq!(o.core, None);
    }
    let o = s.initial_check(Some(50), 0);
    assert_eq!(o.result, CheckResult::ResourceLimitExceeded);
    assert_eq!(o.resources_consumed, 50);
    // The limit is cleared after a Check: with none, the contradiction is
    // found, and it consumes what it needs, not a leftover limit.
    let next = s.check_with_labels(&labels(&["cov%a", "cov%b"]), None, 0);
    assert_eq!(next.result, CheckResult::Unsat, "{:?}", s.last_failure());
    // A limit the Check stays within: its result, and at most the limit.
    let within = s.check_with_labels(&labels(&["cov%a", "cov%b"]), Some(1_000_000), 0);
    assert_eq!(within.result, CheckResult::Unsat);
    assert!(within.resources_consumed <= 1_000_000);
    assert_eq!(within.resources_consumed, next.resources_consumed);
}

/// Z3 takes an rlimit past 2^32 modulo 2^32 (4294967297 acts as 1), so the
/// session refuses one rather than run a Check under a limit it did not
/// ask for; the computed limits are capped below it.
#[test]
fn a_limit_past_z3s_largest_is_refused() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, labeled_query()).unwrap();
    let all = labeled_query().labels;
    let o = s.check_with_labels(&all, Some(4_294_967_297), 0);
    assert_eq!(o.result, CheckResult::SolverError);
    assert!(s.last_failure().is_some_and(|f| f.contains("largest")));
    let o = s.initial_check(Some(4_294_967_295), 0);
    assert_eq!(o.result, CheckResult::Unsat, "{:?}", s.last_failure());
}

/// When the limit runs out during Z3's final check, Z3 4.16.0 gives the
/// reason `(incomplete quantifiers)`, not `canceled`, although
/// `rlimit-count` rose by exactly the limit. On this query that happens at
/// about 30% of limits from 10,000 to 1,000,000 in steps of 10,000 (10,000,
/// 30,000, 60,000, ...), deterministically. The session reads a used-up
/// limit as exceeded whatever the reason.
#[test]
fn an_exhausted_limit_with_another_reason_is_still_exceeded() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(declare-const cov%q Bool)\n\
                     (declare-fun f (Int) Int)\n\
                     (assert (=> cov%q (forall ((z Int)) \
                       (! (> (f z) (f (+ z 1))) :pattern ((f z))))))\n\
                     (assert (=> cov%q (> (f 0) 0)))"
                .into(),
            labels: labels(&["cov%q"]),
        },
    )
    .unwrap();
    let o = s.check_with_labels(&labels(&["cov%q"]), Some(10_000), 0);
    assert_eq!(o.resources_consumed, 10_000, "the whole limit was used");
    assert_eq!(o.result, CheckResult::ResourceLimitExceeded);
}

/// A quantified query Z3 gives up on well within the limit, under the
/// option Verus sets (`smt.mbqi false`): Z3 answers unknown with
/// `(incomplete quantifiers)`, which is incomplete (DECISIONS.md,
/// 2026-12-04), with no limit, under a limit, and on both entry points.
#[test]
fn a_quantified_query_z3_gives_up_on_is_incomplete() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(set-option :smt.mbqi false)\n\
                     (declare-const cov%a Bool)\n\
                     (declare-fun f (Int) Int)\n\
                     (assert (=> cov%a (forall ((x Int)) \
                       (! (> (f x) 0) :pattern ((f x))))))\n\
                     (assert (> (f 3) 0))"
                .into(),
            labels: labels(&["cov%a"]),
        },
    )
    .unwrap();
    for limit in [None, Some(1_000_000)] {
        let o = s.check_with_labels(&labels(&["cov%a"]), limit, 0);
        assert_eq!(o.result, CheckResult::Incomplete, "{:?}", s.last_failure());
        assert!(limit.is_none_or(|l| o.resources_consumed < l), "{o:?}");
        assert_eq!(o.core, None);
        let i = s.initial_check(limit, 0);
        assert_eq!(i.result, CheckResult::Incomplete);
        assert_eq!(i.core, None, "no core without unsat");
    }
}

// ---------------------------------------------------------------------------
// Interruption (9.2)
// ---------------------------------------------------------------------------

#[test]
fn interrupts_stop_within_a_second_and_the_session_goes_on() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, hard_query()).unwrap();
    let mut latencies = Vec::new();
    for (round, delay_ms) in [(0, 500u64), (1, 200), (2, 50), (3, 800), (4, 300)] {
        let handle = s.interrupt_handle();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(delay_ms));
            handle.interrupt();
            Instant::now()
        });
        let stopped = s.check_with_labels(&labels(&["cov%h"]), None, 0);
        let end = Instant::now();
        let interrupted_at = t.join().unwrap();
        assert_eq!(
            stopped.result,
            CheckResult::Stopped,
            "round {round}: {:?}",
            s.last_failure()
        );
        assert_eq!(stopped.core, None);
        let latency = end.saturating_duration_since(interrupted_at);
        assert!(
            latency < Duration::from_secs(1),
            "round {round}: {latency:?}"
        );
        assert!(
            latency < TIME_BUDGET_STOP_LATENCY,
            "round {round}: {latency:?}"
        );
        latencies.push(latency);

        // The same session runs an Initial_Check and a Confirmation_Check.
        let next = s.initial_check(Some(1_000_000), 0);
        assert_eq!(next.result, CheckResult::Unsat, "round {round}");
        assert_eq!(next.core, Some(labels(&["cov%a", "cov%b"])));
        let confirm = s.check_with_labels(&labels(&["cov%a", "cov%b"]), Some(1_000_000), 0);
        assert_eq!(confirm.result, CheckResult::Unsat, "round {round}");
    }
    eprintln!("interrupt latencies: {latencies:?}");
}

#[test]
fn an_interrupt_between_checks_stops_only_the_next_check() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, hard_query()).unwrap();
    s.interrupt_handle().interrupt();
    let stopped = s.check_with_labels(&labels(&["cov%a", "cov%b"]), None, 0);
    assert_eq!(stopped.result, CheckResult::Stopped);
    assert_eq!(stopped.resources_consumed, 0);
    let next = s.check_with_labels(&labels(&["cov%a", "cov%b"]), None, 0);
    assert_eq!(next.result, CheckResult::Unsat, "{:?}", s.last_failure());
}

// ---------------------------------------------------------------------------
// Errors and recovery
// ---------------------------------------------------------------------------

#[test]
fn a_z3_error_is_a_solver_error_and_the_next_session_works() {
    let Some(z3) = z3() else { return };
    // The query names a symbol it never declares: Z3 answers with an error
    // line on every Check, since the query is sent again each time.
    let mut bad = Z3Session::start(
        &z3,
        SmtQuery {
            script: "(declare-const cov%a Bool)\n\
                     (assert (=> cov%a undeclared_symbol))"
                .into(),
            labels: labels(&["cov%a"]),
        },
    )
    .unwrap();
    for i in 0..2 {
        let t = Instant::now();
        let o = bad.initial_check(None, 0);
        assert_eq!(o.result, CheckResult::SolverError, "check {i}");
        assert!(bad.last_failure().is_some());
        assert!(t.elapsed() < Duration::from_secs(5), "no hang");
    }
    let mut good = Z3Session::start(&z3, labeled_query()).unwrap();
    assert_eq!(good.initial_check(None, 0).result, CheckResult::Unsat);
}

#[test]
fn refused_checks_are_solver_errors_and_the_session_recovers() {
    let Some(z3) = z3() else { return };
    let mut s = Z3Session::start(&z3, labeled_query()).unwrap();
    // A Label the query does not declare.
    let o = s.check_with_labels(&labels(&["cov%zz"]), None, 0);
    assert_eq!(o.result, CheckResult::SolverError);
    assert!(s.last_failure().is_some());
    // A limit of 0, which Z3 would read as no limit.
    let o = s.check_with_labels(&labels(&["cov%a"]), Some(0), 0);
    assert_eq!(o.result, CheckResult::SolverError);
    // The session goes on.
    let o = s.initial_check(None, 0);
    assert_eq!(o.result, CheckResult::Unsat, "{:?}", s.last_failure());
}

// ---------------------------------------------------------------------------
// The provider over QueryAccess
// ---------------------------------------------------------------------------

/// One obligation query and one Precondition_Check query.
struct TwoQueries;

impl QueryAccess for TwoQueries {
    fn hypotheses(&self, _: &ObligationId) -> Result<HypothesisMap, QueryError> {
        Ok(HypothesisMap::default())
    }

    fn query(&self, query: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        match query {
            QueryRef::Obligation(o) if o.as_str() == "o1" => Ok(labeled_query()),
            QueryRef::Precondition(f) if f.as_str() == "f1" => Ok(SmtQuery {
                script: "(declare-const x Int)\n\
                         (assert (> x 0))\n\
                         (assert (< x 0))"
                    .into(),
                labels: LabelSet::new(),
            }),
            other => Err(QueryError::Unavailable {
                reason: format!("no query {other:?}"),
            }),
        }
    }
}

#[test]
fn the_provider_opens_sessions_from_the_query_access() {
    let Some(z3) = z3() else { return };
    let queries = TwoQueries;
    let mut provider = Z3Provider::new(&z3, &queries);

    let o1 = ObligationId::new("o1");
    let mut s = provider.open(QueryRef::Obligation(&o1)).unwrap();
    let initial = s.initial_check(Some(1_000_000), 0);
    assert_eq!(initial.result, CheckResult::Unsat);
    assert!(initial.core.unwrap().is_subset(&labeled_query().labels));

    // A Precondition_Check: no Label, unsat requires.
    let f1 = FunctionId::new("f1");
    let mut p = provider.open(QueryRef::Precondition(&f1)).unwrap();
    let pre = p.check_with_labels(&LabelSet::new(), Some(1_000_000), 0);
    assert_eq!(pre.result, CheckResult::Unsat);
    assert_eq!(pre.core, None);

    let missing = ObligationId::new("o2");
    assert!(matches!(
        provider.open(QueryRef::Obligation(&missing)).err(),
        Some(QueryError::Unavailable { .. })
    ));
}

#[test]
fn a_missing_executable_cannot_start() {
    // Runs without Z3 too: the path names nothing.
    let queries = TwoQueries;
    let mut provider = Z3Provider::new("/nonexistent/z3-for-verus-cov-tests", &queries);
    let o1 = ObligationId::new("o1");
    assert!(matches!(
        provider.open(QueryRef::Obligation(&o1)).err(),
        Some(QueryError::SolverStart { .. })
    ));
}
