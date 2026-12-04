//! Smoke tests of the Z3 session against the real Z3 named by
//! `VERUS_Z3_PATH` (task 21.1). Each test skips when the variable is unset
//! or names no file, so `cargo test` passes without Z3. The full real-Z3
//! suite is task 21.3.

use std::path::PathBuf;
use verus_cov_core::solver_api::{Label, LabelSet, SmtQuery, SolverSession};
use verus_cov_model::check::CheckResult;
use verus_cov_solver::z3_session::Z3Session;

fn z3() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("VERUS_Z3_PATH")?);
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

/// `x > 0` under `cov%a`, `x < 0` under `cov%b`, `x = 5` under `|e 1|`
/// (a name that needs quoting): unsat with exactly `cov%a` and `cov%b`.
fn labeled_query() -> SmtQuery {
    SmtQuery {
        script: "(declare-const cov%a Bool)\n\
                 (declare-const cov%b Bool)\n\
                 (declare-const |e 1| Bool)\n\
                 (declare-const x Int)\n\
                 (assert (=> cov%a (> x 0)))\n\
                 (assert (=> cov%b (< x 0)))\n\
                 (assert (=> |e 1| (= x 5)))"
            .into(),
        labels: labels(&["cov%a", "cov%b", "e 1"]),
    }
}

#[test]
fn real_z3_unsat_core_sat_and_repeatable_counts() {
    let Some(z3) = z3() else {
        eprintln!("skipped: VERUS_Z3_PATH is not set");
        return;
    };
    let mut s = Z3Session::start(&z3, labeled_query()).unwrap();
    let first = s.initial_check(Some(1_000_000), 0);
    assert_eq!(first.result, CheckResult::Unsat, "{:?}", s.last_failure());
    assert_eq!(first.core, Some(labels(&["cov%a", "cov%b"])));
    assert!(first.resources_consumed > 0);

    // The same Check in a fresh context consumes the same resources.
    let again = s.initial_check(Some(1_000_000), 0);
    assert_eq!(again, {
        let mut o = first.clone();
        o.duration = again.duration;
        o
    });

    let sat = s.check_with_labels(&labels(&["cov%a", "e 1"]), None, 0);
    assert_eq!(sat.result, CheckResult::Sat);
    assert_eq!(sat.core, None);
    let none = s.check_with_labels(&LabelSet::new(), Some(10_000), 0);
    assert_eq!(none.result, CheckResult::Sat);
}

#[test]
fn real_z3_tiny_limit_is_resource_limit_exceeded() {
    let Some(z3) = z3() else {
        eprintln!("skipped: VERUS_Z3_PATH is not set");
        return;
    };
    let query = SmtQuery {
        script: "(declare-const cov%q Bool)\n\
                 (declare-fun f (Int) Int)\n\
                 (assert (=> cov%q (forall ((z Int)) \
                   (! (> (f z) (f (+ z 1))) :pattern ((f z))))))"
            .into(),
        labels: labels(&["cov%q"]),
    };
    let mut s = Z3Session::start(&z3, query).unwrap();
    let o = s.initial_check(Some(50), 0);
    assert_eq!(
        o.result,
        CheckResult::ResourceLimitExceeded,
        "{:?}",
        s.last_failure()
    );
    assert_eq!(o.resources_consumed, 50, "exactly the limit");
    assert_eq!(o.core, None);
}
