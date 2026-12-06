//! A scripted solver for the core algorithms' tests (task 5.2; design,
//! Testing Strategy, G-oracle).
//!
//! [`MockSolver`] implements [`SolverProvider`]. Each query has a
//! [`SessionScript`]: its Labels and a map from enabled Label set to a
//! [`Scripted`] outcome, with a fallback. Every call is recorded with its
//! seed, Resource_Limit and enabled Labels.
//!
//! Resource_Limits behave as in Z3: an outcome whose scripted consumption
//! exceeds the limit becomes `resource_limit_exceeded`, having consumed
//! exactly the limit (Spike 2). With a [`SimulatedClock`] attached, a Check
//! moves the clock by its scripted duration, and an interrupt through the
//! session's [`InterruptHandle`] (for example the Time_Budget's deadline
//! timer) cuts it short with the result `stopped`, so the Time_Budget is
//! testable without wall-clock time. As with the Z3 session (task 21.2), a
//! stop request ends exactly one Check: the one in flight, or the next one
//! when it arrives between Checks; later Checks on the session run normally.
//! A request that arrives as a Check completes is used up by it.
//!
//! ```
//! use std::time::Duration;
//! use verus_cov_core::solver_api::{LabelSet, QueryRef, SolverProvider};
//! use verus_cov_model::check::CheckResult;
//! use verus_cov_model::ids::ObligationId;
//! use verus_cov_testkit::mock_solver::{labels, MockSolver, QueryKey, Scripted, SessionScript};
//!
//! let o1 = ObligationId::new("o1");
//! let mut solver = MockSolver::new();
//! solver.script(
//!     QueryKey::Obligation(o1.clone()),
//!     SessionScript::new(labels(["a", "b"]))
//!         .on(labels(["a", "b"]), Scripted::unsat().core(labels(["a"])).resources(100))
//!         .on(labels(["a"]), Scripted::unsat().resources(80))
//!         .otherwise(Scripted::sat()),
//! );
//! let mut session = solver.open(QueryRef::Obligation(&o1)).unwrap();
//! let initial = session.initial_check(None, 0);
//! assert_eq!(initial.result, CheckResult::Unsat);
//! assert_eq!(initial.core, Some(labels(["a"])));
//! let shrink = session.check_with_labels(&LabelSet::new(), Some(300), 0);
//! assert_eq!(shrink.result, CheckResult::Sat);
//! assert_eq!(solver.calls().len(), 2);
//! ```

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use verus_cov_core::budget::SimulatedClock;
use verus_cov_core::solver_api::{
    CheckOutcome, InterruptHandle, Label, LabelSet, QueryError, QueryRef, SolverProvider,
    SolverSession,
};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{FunctionId, ObligationId};

/// A Label set from names.
pub fn labels<I, S>(names: I) -> LabelSet
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    names.into_iter().map(|n| Label::new(n)).collect()
}

/// An owned [`QueryRef`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryKey {
    Obligation(ObligationId),
    Precondition(FunctionId),
    ExternalUse(ObligationId),
}

impl QueryKey {
    pub fn of(query: QueryRef<'_>) -> Self {
        match query {
            QueryRef::Obligation(o) => QueryKey::Obligation(o.clone()),
            QueryRef::Precondition(f) => QueryKey::Precondition(f.clone()),
            QueryRef::ExternalUse(o) => QueryKey::ExternalUse(o.clone()),
        }
    }
}

/// What one Check returns, before the Resource_Limit and interrupts apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scripted {
    pub result: CheckResult,
    /// The Unsat_Core returned when one is requested. `None` for an unsat
    /// Initial_Check means the core is every enabled Label.
    pub core: Option<LabelSet>,
    pub resources: u64,
    pub duration: Duration,
}

impl Scripted {
    pub fn new(result: CheckResult) -> Self {
        Self {
            result,
            core: None,
            resources: 1,
            duration: Duration::from_millis(1),
        }
    }

    pub fn unsat() -> Self {
        Self::new(CheckResult::Unsat)
    }

    pub fn sat() -> Self {
        Self::new(CheckResult::Sat)
    }

    pub fn unknown() -> Self {
        Self::new(CheckResult::Unknown)
    }

    pub fn incomplete() -> Self {
        Self::new(CheckResult::Incomplete)
    }

    pub fn resource_limit_exceeded() -> Self {
        Self::new(CheckResult::ResourceLimitExceeded)
    }

    pub fn solver_error() -> Self {
        Self::new(CheckResult::SolverError)
    }

    pub fn stopped() -> Self {
        Self::new(CheckResult::Stopped)
    }

    pub fn core(mut self, core: LabelSet) -> Self {
        self.core = Some(core);
        self
    }

    pub fn resources(mut self, resources: u64) -> Self {
        self.resources = resources;
        self
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }
}

/// The script of one query's session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionScript {
    /// Every Label of the query: the enabled set of the Initial_Check.
    pub labels: LabelSet,
    pub outcomes: BTreeMap<LabelSet, Scripted>,
    /// For enabled sets not in `outcomes`.
    pub fallback: Scripted,
}

impl SessionScript {
    /// A script whose every Check returns unsat with an empty core, until
    /// [`SessionScript::on`] and [`SessionScript::otherwise`] say otherwise.
    pub fn new(labels: LabelSet) -> Self {
        Self {
            labels,
            outcomes: BTreeMap::new(),
            fallback: Scripted::unsat().core(LabelSet::new()),
        }
    }

    /// The outcome of a Check with exactly `enabled` enabled.
    pub fn on(mut self, enabled: LabelSet, outcome: Scripted) -> Self {
        self.outcomes.insert(enabled, outcome);
        self
    }

    /// The outcome of every other Check.
    pub fn otherwise(mut self, outcome: Scripted) -> Self {
        self.fallback = outcome;
        self
    }

    fn outcome_for(&self, enabled: &LabelSet) -> &Scripted {
        self.outcomes.get(enabled).unwrap_or(&self.fallback)
    }
}

/// Which session method was called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallKind {
    InitialCheck,
    CheckWithLabels,
}

/// One recorded call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub query: QueryKey,
    pub kind: CallKind,
    pub seed: u32,
    pub rlimit: Option<u64>,
    pub enabled: LabelSet,
    /// What the session returned.
    pub outcome: CheckOutcome,
}

#[derive(Debug, Default)]
struct Log {
    opened: Vec<QueryKey>,
    calls: Vec<Call>,
}

/// A scripted [`SolverProvider`]. Clones share scripts' copies made at
/// clone time but the same call log.
#[derive(Debug, Clone, Default)]
pub struct MockSolver {
    scripts: BTreeMap<QueryKey, SessionScript>,
    open_errors: BTreeMap<QueryKey, QueryError>,
    default_script: Option<SessionScript>,
    clock: Option<SimulatedClock>,
    stop_latency: Duration,
    log: Arc<Mutex<Log>>,
}

impl MockSolver {
    pub fn new() -> Self {
        Self::default()
    }

    /// Script the session of `query`.
    pub fn script(&mut self, query: QueryKey, script: SessionScript) -> &mut Self {
        self.scripts.insert(query, script);
        self
    }

    /// The script of every query without its own. Without one, opening such
    /// a query fails with [`QueryError::Unavailable`].
    pub fn default_script(&mut self, script: SessionScript) -> &mut Self {
        self.default_script = Some(script);
        self
    }

    /// Make opening `query` fail with `error`.
    pub fn fail_open(&mut self, query: QueryKey, error: QueryError) -> &mut Self {
        self.open_errors.insert(query, error);
        self
    }

    /// Move `clock` by each Check's duration and let interrupts cut Checks
    /// short.
    pub fn with_clock(&mut self, clock: SimulatedClock) -> &mut Self {
        self.clock = Some(clock);
        self
    }

    /// The time an interrupted Check runs after the interrupt before it
    /// returns `stopped` (0 by default; the Time_Budget allows up to
    /// `TIME_BUDGET_STOP_LATENCY`).
    pub fn stop_latency(&mut self, latency: Duration) -> &mut Self {
        self.stop_latency = latency;
        self
    }

    /// Every Check so far, in call order, across all sessions.
    pub fn calls(&self) -> Vec<Call> {
        self.log.lock().unwrap().calls.clone()
    }

    /// The Checks of one query.
    pub fn calls_for(&self, query: &QueryKey) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|c| &c.query == query)
            .collect()
    }

    /// Every successfully opened query, in order.
    pub fn opened(&self) -> Vec<QueryKey> {
        self.log.lock().unwrap().opened.clone()
    }
}

impl SolverProvider for MockSolver {
    fn open(&mut self, query: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
        let key = QueryKey::of(query);
        if let Some(e) = self.open_errors.get(&key) {
            return Err(e.clone());
        }
        let script = self
            .scripts
            .get(&key)
            .or(self.default_script.as_ref())
            .cloned()
            .ok_or_else(|| QueryError::Unavailable {
                reason: format!("no script for {key:?}"),
            })?;
        self.log.lock().unwrap().opened.push(key.clone());
        Ok(Box::new(MockSession {
            key,
            script,
            clock: self.clock.clone(),
            stop_latency: self.stop_latency,
            stop: Arc::new(AtomicBool::new(false)),
            log: Arc::clone(&self.log),
        }))
    }

    /// A clone: the same scripts, clock and call log.
    fn fork(&self) -> Option<Box<dyn SolverProvider + Send + '_>> {
        Some(Box::new(self.clone()))
    }
}

struct MockSession {
    key: QueryKey,
    script: SessionScript,
    clock: Option<SimulatedClock>,
    stop_latency: Duration,
    /// A pending stop request, set by any handle of this session.
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Log>>,
}

impl MockSession {
    fn check(
        &mut self,
        kind: CallKind,
        enabled: LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        let scripted = self.script.outcome_for(&enabled).clone();
        let outcome = self.run(&scripted, kind == CallKind::InitialCheck, &enabled, rlimit);
        self.log.lock().unwrap().calls.push(Call {
            query: self.key.clone(),
            kind,
            seed,
            rlimit,
            enabled,
            outcome: outcome.clone(),
        });
        outcome
    }

    fn run(
        &self,
        s: &Scripted,
        core_requested: bool,
        enabled: &LabelSet,
        rlimit: Option<u64>,
    ) -> CheckOutcome {
        let stopped = |duration: Duration, resources: u64| CheckOutcome {
            result: CheckResult::Stopped,
            core: None,
            resources_consumed: resources,
            duration,
        };
        // A request made between Checks stops this one at once.
        if self.stop.swap(false, Ordering::SeqCst) {
            return stopped(Duration::ZERO, 0);
        }
        // Time passes, unless an interrupt ends the Check first.
        let duration = match &self.clock {
            Some(clock) => {
                let moved = clock.advance_until(s.duration, || self.stop.load(Ordering::SeqCst));
                // A request is used up by the Check it arrived during.
                let requested = self.stop.swap(false, Ordering::SeqCst);
                if requested && moved < s.duration {
                    clock.advance(self.stop_latency);
                    let run = moved + self.stop_latency;
                    let fraction = if s.duration.is_zero() {
                        0.0
                    } else {
                        run.as_secs_f64() / s.duration.as_secs_f64()
                    };
                    let used = ((s.resources as f64) * fraction.min(1.0)) as u64;
                    return stopped(run, rlimit.map_or(used, |l| used.min(l)));
                }
                moved
            }
            None => s.duration,
        };
        // A stopped Check has consumed at most its limit, as in Z3, which
        // stops at the limit first.
        if s.result == CheckResult::Stopped {
            return stopped(duration, rlimit.map_or(s.resources, |l| s.resources.min(l)));
        }
        // Z3 stops at the limit with "max. resource limit exceeded".
        if let Some(limit) = rlimit
            && s.resources > limit
        {
            return CheckOutcome {
                result: CheckResult::ResourceLimitExceeded,
                core: None,
                resources_consumed: limit,
                duration,
            };
        }
        let core = (core_requested && s.result == CheckResult::Unsat).then(|| {
            let core = s.core.clone().unwrap_or_else(|| enabled.clone());
            assert!(
                core.is_subset(enabled),
                "scripted core {core:?} is not a subset of the enabled Labels {enabled:?}"
            );
            core
        });
        CheckOutcome {
            result: s.result,
            core,
            resources_consumed: s.resources,
            duration,
        }
    }
}

impl SolverSession for MockSession {
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
        let enabled = self.script.labels.clone();
        self.check(CallKind::InitialCheck, enabled, rlimit, seed)
    }

    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        self.check(CallKind::CheckWithLabels, enabled.clone(), rlimit, seed)
    }

    /// A fresh handle per call, as the Z3 session gives: the core's handle
    /// flag is sticky, so the request itself is kept by the session.
    fn interrupt_handle(&self) -> InterruptHandle {
        let stop = Arc::clone(&self.stop);
        InterruptHandle::with_action(move || stop.store(true, Ordering::SeqCst))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_core::budget::{Clock, TimeBudget};

    fn ob(id: &str) -> QueryKey {
        QueryKey::Obligation(ObligationId::new(id))
    }

    fn open(solver: &mut MockSolver, id: &str) -> Box<dyn SolverSession> {
        solver
            .open(QueryRef::Obligation(&ObligationId::new(id)))
            .unwrap()
    }

    #[test]
    fn scripted_outcomes_and_call_log() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o1"),
            SessionScript::new(labels(["a", "b", "c"]))
                .on(
                    labels(["a", "b", "c"]),
                    Scripted::unsat().core(labels(["a", "b"])),
                )
                .on(labels(["a", "b"]), Scripted::unsat().resources(40))
                .on(labels(["b"]), Scripted::unknown())
                .otherwise(Scripted::sat()),
        );
        let mut s = open(&mut solver, "o1");
        let i = s.initial_check(Some(1000), 7);
        assert_eq!(i.result, CheckResult::Unsat);
        assert_eq!(i.core, Some(labels(["a", "b"])));
        let c = s.check_with_labels(&labels(["a", "b"]), Some(120), 7);
        assert_eq!(
            (c.result, c.core.clone()),
            (CheckResult::Unsat, None),
            "no core unasked"
        );
        assert_eq!(c.resources_consumed, 40);
        assert_eq!(
            s.check_with_labels(&labels(["b"]), Some(120), 7).result,
            CheckResult::Unknown
        );
        assert_eq!(
            s.check_with_labels(&labels(["a"]), Some(120), 7).result,
            CheckResult::Sat
        );

        let calls = solver.calls_for(&ob("o1"));
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[0].kind, CallKind::InitialCheck);
        assert_eq!(calls[0].enabled, labels(["a", "b", "c"]));
        assert_eq!(calls[0].rlimit, Some(1000));
        assert!(calls.iter().all(|c| c.seed == 7));
        assert_eq!(calls[1].enabled, labels(["a", "b"]));
        assert_eq!(solver.opened(), vec![ob("o1")]);
    }

    #[test]
    fn unscripted_core_is_every_enabled_label() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o"),
            SessionScript::new(labels(["x", "y"])).otherwise(Scripted::unsat()),
        );
        let out = open(&mut solver, "o").initial_check(None, 0);
        assert_eq!(out.core, Some(labels(["x", "y"])));
    }

    #[test]
    fn resource_limits_behave_like_z3() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o"),
            SessionScript::new(labels(["a"])).otherwise(Scripted::unsat().resources(500)),
        );
        let mut s = open(&mut solver, "o");
        let over = s.check_with_labels(&labels(["a"]), Some(499), 0);
        assert_eq!(over.result, CheckResult::ResourceLimitExceeded);
        assert_eq!(over.resources_consumed, 499);
        let at = s.check_with_labels(&labels(["a"]), Some(500), 0);
        assert_eq!(at.result, CheckResult::Unsat);
        let none = s.initial_check(None, 0);
        assert_eq!(
            (none.result, none.resources_consumed),
            (CheckResult::Unsat, 500)
        );
    }

    #[test]
    fn open_failures_and_default_script() {
        let mut solver = MockSolver::new();
        let f = FunctionId::new("f");
        assert!(matches!(
            solver.open(QueryRef::Precondition(&f)),
            Err(QueryError::Unavailable { .. })
        ));
        solver.default_script(SessionScript::new(labels::<_, &str>([])).otherwise(Scripted::sat()));
        let mut s = solver.open(QueryRef::Precondition(&f)).unwrap();
        assert_eq!(
            s.check_with_labels(&LabelSet::new(), None, 0).result,
            CheckResult::Sat
        );
        solver.fail_open(
            QueryKey::Precondition(f.clone()),
            QueryError::Unavailable {
                reason: "no body query".into(),
            },
        );
        assert!(solver.open(QueryRef::Precondition(&f)).is_err());
    }

    #[test]
    fn time_budget_stops_a_check_on_simulated_time() {
        let clock = SimulatedClock::new();
        let mut solver = MockSolver::new();
        solver
            .with_clock(clock.clone())
            .stop_latency(Duration::from_millis(200));
        solver.script(
            ob("o"),
            SessionScript::new(labels(["a", "b"])).otherwise(
                Scripted::sat()
                    .duration(Duration::from_secs(4))
                    .resources(400),
            ),
        );
        let budget = TimeBudget::new(Duration::from_secs(6), Arc::new(clock.clone()));
        let mut s = open(&mut solver, "o");

        let permit = budget.begin_shrink_check(&s.interrupt_handle()).unwrap();
        let first = s.check_with_labels(&labels(["a"]), Some(1000), 0);
        budget.end_shrink_check(permit);
        assert_eq!(first.result, CheckResult::Sat);
        assert_eq!(clock.now(), Duration::from_secs(4));

        let permit = budget.begin_shrink_check(&s.interrupt_handle()).unwrap();
        let second = s.check_with_labels(&labels(["b"]), Some(1000), 0);
        budget.end_shrink_check(permit);
        assert_eq!(second.result, CheckResult::Stopped);
        assert_eq!(
            second.duration,
            Duration::from_millis(2200),
            "2 s, then the stop latency"
        );
        assert_eq!(second.resources_consumed, 220);
        assert!(budget.is_exhausted());
        assert!(budget.begin_shrink_check(&s.interrupt_handle()).is_none());

        // Initial and Confirmation checks still run on a new session (7.10)
        // and on the same one: the stop ended one Check only (21.2).
        let mut other = open(&mut solver, "o");
        assert_eq!(other.initial_check(None, 0).result, CheckResult::Sat);
        assert_eq!(s.initial_check(None, 0).result, CheckResult::Sat);
    }

    #[test]
    fn a_stop_between_checks_ends_only_the_next_check() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o"),
            SessionScript::new(labels(["a"])).otherwise(Scripted::sat()),
        );
        let mut s = open(&mut solver, "o");
        let h = s.interrupt_handle();
        h.interrupt();
        h.interrupt(); // a repeated request on one handle is one request
        assert_eq!(s.initial_check(None, 0).result, CheckResult::Stopped);
        assert_eq!(s.initial_check(None, 0).result, CheckResult::Sat);
        s.interrupt_handle().interrupt();
        let stopped = s.check_with_labels(&labels(["a"]), None, 0);
        assert_eq!(
            (stopped.result, stopped.duration),
            (CheckResult::Stopped, Duration::ZERO)
        );
        assert_eq!(s.initial_check(None, 0).result, CheckResult::Sat);
    }

    #[test]
    fn scripted_stopped_is_returned_as_is() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o"),
            SessionScript::new(labels(["a"])).otherwise(Scripted::stopped()),
        );
        let out = open(&mut solver, "o").initial_check(None, 0);
        assert_eq!((out.result, out.core), (CheckResult::Stopped, None));
    }

    #[test]
    #[should_panic(expected = "not a subset")]
    fn a_core_outside_the_enabled_labels_is_a_script_error() {
        let mut solver = MockSolver::new();
        solver.script(
            ob("o"),
            SessionScript::new(labels(["a"])).otherwise(Scripted::unsat().core(labels(["z"]))),
        );
        open(&mut solver, "o").initial_check(None, 0);
    }
}
