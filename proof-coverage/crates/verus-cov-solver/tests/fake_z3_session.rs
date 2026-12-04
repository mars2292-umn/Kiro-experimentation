//! The Z3 session's process layer against a fake Z3 (task 21.1): a shell
//! script that answers the protocol's commands with canned responses and
//! logs every line it receives, so these tests need no Z3. The real Z3 is
//! exercised by the integration tests of task 21.3.

#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use verus_cov_core::driver_api::{HypothesisMap, QueryAccess};
use verus_cov_core::solver_api::{
    Label, LabelSet, QueryError, QueryRef, SmtQuery, SolverProvider, SolverSession,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_solver::z3_session::{Z3Provider, Z3Session};

/// What the fake answers to the n-th check command, counted across
/// restarts of the process.
#[derive(Clone, Copy)]
enum Answer {
    /// A verdict, the rlimit-count the check consumes, the unsat core and
    /// the reason-unknown text.
    Reply {
        verdict: &'static str,
        cost: u64,
        core: &'static str,
        reason: &'static str,
    },
    /// The process exits before answering.
    Die,
    /// The process hangs (replaced by `sleep`, so a kill closes the pipe).
    Hang,
}

fn reply(verdict: &'static str, cost: u64) -> Answer {
    Answer::Reply {
        verdict,
        cost,
        core: "()",
        reason: "",
    }
}

struct Fake {
    dir: PathBuf,
    z3: PathBuf,
}

impl Fake {
    fn new(answers: &[Answer]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "verus-cov-fake-z3-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut arms = String::new();
        for (i, a) in answers.iter().enumerate() {
            let body = match a {
                Answer::Reply {
                    verdict,
                    cost,
                    core,
                    reason,
                } => format!(
                    "count=$((count+{cost})); core='{core}'; reason='{reason}'; \
                     printf '%s\\n' '{verdict}'"
                ),
                Answer::Die => "exit 0".into(),
                Answer::Hang => "exec sleep 30".into(),
            };
            arms.push_str(&format!("      {i}) {body} ;;\n"));
        }
        let log = dir.join("log");
        let n = dir.join("n");
        let script = format!(
            r#"#!/bin/sh
count=100
core='()'
reason=''
while IFS= read -r line; do
  printf '%s\n' "$line" >> '{log}'
  case "$line" in
    '(echo "'*)
      s=${{line#'(echo "'}}; s=${{s%'")'}}; printf '%s\n' "$s" ;;
    '(get-info :all-statistics)')
      printf '(:memory 1.5\n :rlimit-count %s)\n' "$count" ;;
    '(check-sat'*)
      n=$(cat '{n}' 2>/dev/null || echo 0)
      echo $((n+1)) > '{n}'
      case $n in
{arms}      *) printf '%s\n' unknown ;;
      esac ;;
    '(get-unsat-core)')
      printf '%s\n' "$core" ;;
    '(get-info :reason-unknown)')
      printf '(:reason-unknown "%s")\n' "$reason" ;;
    *FAKE-ERROR*)
      printf '%s\n' '(error "line 1 column 1: fake error")' ;;
  esac
done
"#,
            log = log.display(),
            n = n.display(),
        );
        let z3 = dir.join("z3");
        fs::write(&z3, script).unwrap();
        fs::set_permissions(&z3, fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir, z3 }
    }

    /// Every line the fake received, sentinel echoes left out.
    fn log(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.starts_with("(echo "))
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn labels(names: &[&str]) -> LabelSet {
    names.iter().map(|n| Label::new(*n)).collect()
}

fn query(names: &[&str]) -> SmtQuery {
    SmtQuery {
        script: "(declare-const x Int)\n(assert (> x 0))".into(),
        labels: labels(names),
    }
}

fn session(fake: &Fake, names: &[&str]) -> Z3Session {
    Z3Session::start(&fake.z3, query(names)).unwrap()
}

#[test]
fn initial_check_sends_the_protocol_and_reads_the_core() {
    let fake = Fake::new(&[Answer::Reply {
        verdict: "unsat",
        cost: 4321,
        core: "(cov%b)",
        reason: "",
    }]);
    let mut s = session(&fake, &["cov%b", "cov%a"]);
    let o = s.initial_check(Some(60_000), 7);
    assert_eq!(o.result, CheckResult::Unsat);
    assert_eq!(o.core, Some(labels(&["cov%b"])));
    assert_eq!(o.resources_consumed, 4321);
    assert_eq!(
        fake.log(),
        [
            "(reset)",
            "(set-option :produce-unsat-cores true)",
            "(set-option :smt.random_seed 7)",
            "(set-option :sat.random_seed 7)",
            "(declare-const x Int)",
            "(assert (> x 0))",
            "(get-info :all-statistics)",
            "(set-option :rlimit 60000)",
            "(check-sat-assuming (cov%a cov%b))",
            "(set-option :rlimit 0)",
            "(get-info :all-statistics)",
            "(get-unsat-core)",
        ]
    );
}

#[test]
fn each_check_resets_and_resends_the_query() {
    let fake = Fake::new(&[reply("unsat", 10), reply("sat", 20)]);
    let mut s = session(&fake, &["cov%a", "cov%b"]);
    let first = s.check_with_labels(&labels(&["cov%a"]), None, 0);
    assert_eq!(first.result, CheckResult::Unsat);
    assert_eq!(first.core, None, "no core without a request");
    assert_eq!(first.resources_consumed, 10);
    let second = s.check_with_labels(&labels(&[]), None, 0);
    assert_eq!(second.result, CheckResult::Sat);
    assert_eq!(second.resources_consumed, 20);
    let log = fake.log();
    assert_eq!(log.iter().filter(|l| *l == "(reset)").count(), 2);
    assert_eq!(
        log.iter().filter(|l| *l == "(assert (> x 0))").count(),
        2,
        "the query is sent again for each Check"
    );
    assert!(log.contains(&"(check-sat-assuming (cov%a))".to_owned()));
    assert!(log.contains(&"(check-sat)".to_owned()), "no Labels enabled");
    assert!(
        !log.iter().any(|l| l.starts_with("(set-option :rlimit")),
        "no limit sent without a Resource_Limit"
    );
    assert!(!log.contains(&"(get-unsat-core)".to_owned()));
}

#[test]
fn unknown_verdicts_follow_the_reason() {
    let fake = Fake::new(&[
        Answer::Reply {
            verdict: "unknown",
            cost: 10_050,
            core: "()",
            reason: "max. resource limit exceeded",
        },
        Answer::Reply {
            verdict: "unknown",
            cost: 300,
            core: "()",
            reason: "(incomplete quantifiers)",
        },
        Answer::Reply {
            verdict: "unknown",
            cost: 5,
            core: "()",
            reason: "canceled",
        },
    ]);
    let mut s = session(&fake, &["cov%a"]);
    let hit = s.initial_check(Some(10_000), 0);
    assert_eq!(hit.result, CheckResult::ResourceLimitExceeded);
    assert_eq!(hit.resources_consumed, 10_000, "exactly the limit");
    let inc = s.initial_check(Some(10_000), 0);
    assert_eq!(inc.result, CheckResult::Unknown);
    assert_eq!(inc.resources_consumed, 300);
    let no_limit = s.initial_check(None, 0);
    assert_eq!(no_limit.result, CheckResult::ResourceLimitExceeded);
    assert_eq!(no_limit.resources_consumed, 5, "no limit to clamp to");
    assert_eq!(no_limit.core, None);
}

#[test]
fn an_error_answer_is_a_solver_error() {
    let fake = Fake::new(&[reply("sat", 1)]);
    let q = SmtQuery {
        script: "(assert FAKE-ERROR)".into(),
        labels: labels(&["cov%a"]),
    };
    let mut s = Z3Session::start(&fake.z3, q).unwrap();
    let o = s.initial_check(None, 0);
    assert_eq!(o.result, CheckResult::SolverError);
    assert_eq!(o.core, None);
    assert!(s.last_failure().unwrap().contains("fake error"));
    assert!(
        !fake.log().iter().any(|l| l.starts_with("(check-sat")),
        "no check after a failed load"
    );
}

#[test]
fn a_dead_process_is_a_solver_error_and_is_restarted() {
    let fake = Fake::new(&[Answer::Die, reply("unsat", 3)]);
    let mut s = session(&fake, &["cov%a"]);
    let died = s.check_with_labels(&labels(&["cov%a"]), Some(10_000), 0);
    assert_eq!(died.result, CheckResult::SolverError);
    assert!(s.last_failure().unwrap().contains("exited"));
    let next = s.check_with_labels(&labels(&["cov%a"]), Some(10_000), 0);
    assert_eq!(next.result, CheckResult::Unsat, "a new process answers");
    assert_eq!(next.resources_consumed, 3);
}

#[test]
fn the_interrupt_kills_a_hanging_check_and_stops_later_ones() {
    let fake = Fake::new(&[Answer::Hang, reply("unsat", 1)]);
    let mut s = session(&fake, &["cov%a"]);
    let handle = s.interrupt_handle();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        handle.interrupt();
    });
    let start = Instant::now();
    let o = s.initial_check(None, 0);
    t.join().unwrap();
    assert_eq!(o.result, CheckResult::Stopped);
    assert!(start.elapsed() < Duration::from_secs(5), "stopped promptly");
    assert!(o.duration >= Duration::from_millis(150));
    let later = s.check_with_labels(&labels(&["cov%a"]), None, 0);
    assert_eq!(later.result, CheckResult::Stopped);
    assert_eq!(later.duration, Duration::ZERO);
}

#[test]
fn invalid_requests_fail_without_a_check() {
    let fake = Fake::new(&[reply("sat", 1)]);
    let mut s = session(&fake, &["cov%a"]);
    let zero = s.initial_check(Some(0), 0);
    assert_eq!(zero.result, CheckResult::SolverError);
    let stray = s.check_with_labels(&labels(&["cov%other"]), None, 0);
    assert_eq!(stray.result, CheckResult::SolverError);
    assert!(fake.log().is_empty(), "nothing sent: {:?}", fake.log());
}

#[test]
fn start_errors() {
    let missing = Z3Session::start(Path::new("/nonexistent/z3"), query(&["cov%a"]));
    assert!(matches!(missing, Err(QueryError::SolverStart { .. })));
    let fake = Fake::new(&[]);
    let bad = Z3Session::start(&fake.z3, query(&["a|b"]));
    assert!(matches!(bad, Err(QueryError::Unavailable { .. })));
}

#[test]
fn quoted_labels_round_trip_through_the_core() {
    let fake = Fake::new(&[Answer::Reply {
        verdict: "unsat",
        cost: 1,
        core: "(|e 1|)",
        reason: "",
    }]);
    let mut s = session(&fake, &["e 1", "cov%z"]);
    let o = s.initial_check(None, 0);
    assert_eq!(o.core, Some(labels(&["e 1"])));
    assert!(
        fake.log()
            .contains(&"(check-sat-assuming (cov%z |e 1|))".to_owned())
    );
}

struct Queries(BTreeMap<String, SmtQuery>);

impl QueryAccess for Queries {
    fn hypotheses(&self, _: &ObligationId) -> Result<HypothesisMap, QueryError> {
        Ok(HypothesisMap::default())
    }

    fn query(&self, q: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        let key = match q {
            QueryRef::Obligation(o) => o.as_str().to_owned(),
            QueryRef::Precondition(f) => f.as_str().to_owned(),
        };
        self.0.get(&key).cloned().ok_or(QueryError::Unavailable {
            reason: format!("no query {key}"),
        })
    }
}

#[test]
fn the_provider_opens_a_session_per_query() {
    let fake = Fake::new(&[reply("sat", 9)]);
    let queries = Queries(
        [(
            "f".to_owned(),
            SmtQuery {
                script: "(assert true)".into(),
                labels: LabelSet::new(),
            },
        )]
        .into_iter()
        .collect(),
    );
    let mut p = Z3Provider::new(&fake.z3, &queries);
    let mut s = p
        .open(QueryRef::Precondition(&FunctionId::new("f")))
        .unwrap();
    let o = s.check_with_labels(&LabelSet::new(), Some(10_000), 0);
    assert_eq!(o.result, CheckResult::Sat);
    assert_eq!(o.resources_consumed, 9);
    let missing = p.open(QueryRef::Obligation(&ObligationId::new("o")));
    assert!(matches!(missing, Err(QueryError::Unavailable { .. })));
}
