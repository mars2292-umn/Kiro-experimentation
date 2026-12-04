//! Check interruption (task 21.2; Requirements 9.2, 21.3).
//!
//! A [`StopControl`] belongs to one [`crate::z3_session::Z3Session`] and owns
//! its Z3 process. Each call of the session's `interrupt_handle` returns a
//! fresh [`InterruptHandle`] whose action asks the control to stop: the Check
//! in flight, or, when none is running, the next Check of the session. Each
//! request is consumed by exactly one Check, so the session stays usable for
//! later Initial_Checks and Confirmation_Checks.
//!
//! How the Check in flight is stopped depends on what Z3 is doing, because
//! Z3 4.16.0 in `-in` mode installs its SIGINT handler only while it solves:
//! measured on the pinned binary, a SIGINT while it solves makes Z3 answer
//! `unknown` within milliseconds and keep running, with `rlimit-count` still
//! readable, while a SIGINT at any other time ends the process. The reason
//! Z3 then gives is `interrupted from keyboard` after `check-sat` but
//! `canceled` after `check-sat-assuming`, the reason a hit Resource_Limit
//! also gives; so the session does not read the reason of an `unknown` that
//! follows a stop request: it is `Stopped` ([`StopControl::leave_solving`]).
//!
//! - [`Phase::Solving`] (the check command is on its way or running): send
//!   SIGINT. Z3 answers, the Check returns `Stopped` with its measured
//!   resources, and the process lives on. A watchdog kills the process if no
//!   answer has come after half the stop latency
//!   ([`TIME_BUDGET_STOP_LATENCY`]), so the stop never waits on Z3. A SIGINT
//!   that reaches Z3 just before it starts solving ends the process; the
//!   Check is then stopped as below.
//! - [`Phase::Preparing`] (reset, options, query, statistics before the
//!   check): kill the process. The Check returns `Stopped` with 0 resources,
//!   which were not measured, and the next Check starts a new process.
//! - [`Phase::Finishing`] (the verdict is read; statistics, core or reason
//!   follow): do nothing; the Check completes with its result.
//! - [`Phase::Idle`]: do nothing now; the next Check returns `Stopped` at
//!   once with zero duration.
//!
//! On a platform without signals the Solving case kills the process too.

use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use verus_cov_core::solver_api::InterruptHandle;
use verus_cov_model::defaults::TIME_BUDGET_STOP_LATENCY;

/// How long Z3 has to answer a SIGINT before the process is killed.
pub const SIGINT_GRACE: Duration = TIME_BUDGET_STOP_LATENCY.checked_div(2).unwrap();

/// What the session is doing, as the stop action sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Preparing,
    Solving,
    Finishing,
}

#[derive(Debug)]
struct State {
    child: Option<Child>,
    phase: Phase,
    /// Counts Checks, so a late watchdog cannot touch a later Check.
    generation: u64,
    /// A stop was requested and no Check has consumed it yet.
    pending: bool,
    /// SIGINT was already sent to the Check of this generation.
    signalled: bool,
}

/// The stop state of one session, shared with its interrupt handles.
#[derive(Debug, Clone)]
pub struct StopControl(Arc<Mutex<State>>);

/// Why a Check may not proceed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopRequested;

impl Default for StopControl {
    fn default() -> Self {
        Self::new()
    }
}

impl StopControl {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(State {
            child: None,
            phase: Phase::Idle,
            generation: 0,
            pending: false,
            signalled: false,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock leaves the state usable.
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A fresh handle whose action requests a stop.
    pub fn handle(&self) -> InterruptHandle {
        let control = self.clone();
        InterruptHandle::with_action(move || control.request_stop())
    }

    /// Request a stop of the Check in flight, or of the next Check.
    pub fn request_stop(&self) {
        let mut s = self.lock();
        s.pending = true;
        match s.phase {
            Phase::Idle | Phase::Finishing => {}
            Phase::Preparing => kill(&mut s),
            Phase::Solving if !s.signalled => {
                s.signalled = true;
                if interrupt(&mut s) {
                    let control = self.clone();
                    let generation = s.generation;
                    std::thread::spawn(move || {
                        std::thread::sleep(SIGINT_GRACE);
                        let mut s = control.lock();
                        if s.generation == generation && s.phase == Phase::Solving {
                            kill(&mut s);
                        }
                    });
                } else {
                    kill(&mut s);
                }
            }
            Phase::Solving => {}
        }
    }

    /// Start a Check. `Err` when a stop requested while no Check ran is
    /// pending: the Check returns `Stopped` at once, consuming it.
    pub fn begin_check(&self) -> Result<(), StopRequested> {
        let mut s = self.lock();
        if std::mem::take(&mut s.pending) {
            return Err(StopRequested);
        }
        s.generation += 1;
        s.phase = Phase::Preparing;
        s.signalled = false;
        Ok(())
    }

    /// The check command is about to be sent. `Err` when a stop was
    /// requested during preparation while no process was running to kill.
    pub fn enter_solving(&self) -> Result<(), StopRequested> {
        let mut s = self.lock();
        if s.pending {
            return Err(StopRequested);
        }
        s.phase = Phase::Solving;
        Ok(())
    }

    /// The verdict is read. Whether a stop was requested while solving: an
    /// `unknown` verdict is then the answer to it.
    pub fn leave_solving(&self) -> bool {
        let mut s = self.lock();
        s.phase = Phase::Finishing;
        s.pending
    }

    /// End the Check. Whether a stop was requested while it ran; the
    /// request is consumed.
    pub fn end_check(&self) -> bool {
        let mut s = self.lock();
        s.phase = Phase::Idle;
        std::mem::take(&mut s.pending)
    }

    /// Install a newly started process.
    pub fn set_child(&self, child: Child) {
        self.lock().child = Some(child);
    }

    /// Kill and reap the process, if any.
    pub fn stop_process(&self) {
        let mut s = self.lock();
        if let Some(mut c) = s.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// The current phase, for tests.
    pub fn phase(&self) -> Phase {
        self.lock().phase
    }
}

/// Kill the process without reaping it: the session reaps it when its read
/// fails, so the pid stays valid while the lock is held.
fn kill(s: &mut State) {
    if let Some(c) = s.child.as_mut() {
        let _ = c.kill();
    }
}

/// Send SIGINT to the process. `false` when no signal could be sent.
#[cfg(unix)]
fn interrupt(s: &mut State) -> bool {
    let Some(c) = s.child.as_mut() else {
        return false;
    };
    // The process has not been reaped (only `stop_process` waits, under the
    // same lock), so the pid still names it.
    if c.try_wait().ok().flatten().is_some() {
        return false;
    }
    let Ok(pid) = libc::pid_t::try_from(c.id()) else {
        return false;
    };
    // SAFETY: `kill` takes no pointers; the pid is our own unreaped child.
    unsafe { libc::kill(pid, libc::SIGINT) == 0 }
}

#[cfg(not(unix))]
fn interrupt(_: &mut State) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_between_checks_stops_exactly_the_next_one() {
        let c = StopControl::new();
        c.handle().interrupt();
        assert_eq!(c.begin_check(), Err(StopRequested));
        assert_eq!(c.begin_check(), Ok(()));
        assert!(!c.end_check());
    }

    #[test]
    fn a_request_during_a_check_is_consumed_by_it() {
        let c = StopControl::new();
        c.begin_check().unwrap();
        c.handle().interrupt();
        assert_eq!(c.enter_solving(), Err(StopRequested));
        assert!(c.end_check());
        assert_eq!(c.begin_check(), Ok(()), "the next Check runs");
        assert_eq!(c.enter_solving(), Ok(()));
        assert_eq!(c.phase(), Phase::Solving);
        assert!(!c.leave_solving());
        // A request after the verdict does not change this Check's result
        // but is reported and consumed.
        c.handle().interrupt();
        assert_eq!(c.phase(), Phase::Finishing);
        assert!(c.end_check());
        assert_eq!(c.begin_check(), Ok(()));
    }

    #[test]
    fn every_handle_is_fresh() {
        let c = StopControl::new();
        let first = c.handle();
        first.interrupt();
        assert!(first.is_interrupted());
        assert!(c.begin_check().is_err());
        let second = c.handle();
        assert!(!second.is_interrupted());
        c.begin_check().unwrap();
        second.interrupt();
        assert!(c.end_check());
    }

    #[test]
    fn the_grace_is_half_the_stop_latency() {
        assert_eq!(SIGINT_GRACE * 2, TIME_BUDGET_STOP_LATENCY);
    }
}
