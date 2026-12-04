//! Time_Budget accounting (task 8.1; Requirements 7.10, 9.1 to 9.8).
//!
//! The Time_Budget bounds the sum of the wall-clock durations of all
//! Shrink_Checks of a run, counting the elapsed time of the Shrink_Check in
//! progress (Requirement 9.2). Initial_Checks, Confirmation_Checks and
//! Precondition_Checks are not charged (Requirement 7.10, 14.2): they never
//! go through [`TimeBudget`].
//!
//! The Shrinking_Pass (task 8.2) brackets each Shrink_Check:
//!
//! ```text
//! let Some(permit) = budget.begin_shrink_check(&session.interrupt_handle()) else {
//!     // exhausted: start no further Shrink_Check (9.7), the rest get
//!     // budget_exhausted (9.3)
//! };
//! let outcome = session.check_with_labels(&enabled, limit, seed);
//! budget.end_shrink_check(permit, outcome.duration);
//! ```
//!
//! [`TimeBudget::begin_shrink_check`] schedules a timer on the injected
//! [`Clock`] for the moment the budget runs out. If the Check is still running
//! then, the timer marks the budget exhausted and interrupts the Check through
//! its [`InterruptHandle`], so the session returns `Stopped` within
//! [`TIME_BUDGET_STOP_LATENCY`] (Requirement 9.2). The [`SystemClock`] runs the
//! timer on a thread; the [`SimulatedClock`] runs it when a test advances the
//! clock past its time, so tests need neither threads nor wall-clock time.

use crate::solver_api::InterruptHandle;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub use verus_cov_model::defaults::TIME_BUDGET_STOP_LATENCY;

// ---------------------------------------------------------------------------
// Clocks
// ---------------------------------------------------------------------------

type Action = Box<dyn FnOnce() + Send>;

/// A monotonic clock with one-shot timers.
pub trait Clock: Send + Sync {
    /// The time since the clock's origin.
    fn now(&self) -> Duration;

    /// Run `action` once when [`Clock::now`] reaches `at`. Dropping the
    /// returned [`Timer`] before then cancels it. A time already reached runs
    /// the action as soon as the clock allows (at once for the simulated
    /// clock).
    fn schedule(&self, at: Duration, action: Action) -> Timer;
}

/// A scheduled action; dropping it cancels the action if it has not run.
#[must_use = "dropping a Timer cancels it"]
pub struct Timer {
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

impl Timer {
    fn new(cancel: impl FnOnce() + Send + 'static) -> Self {
        Self {
            cancel: Some(Box::new(cancel)),
        }
    }

    /// Cancel the timer (the same as dropping it).
    pub fn cancel(self) {}
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

impl fmt::Debug for Timer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Timer")
    }
}

/// The wall clock of the process. Each timer waits on its own thread.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock {
    origin: Instant,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    fn schedule(&self, at: Duration, action: Action) -> Timer {
        let (cancel_tx, cancel_rx) = mpsc::channel::<()>();
        let wait = at.saturating_sub(self.now());
        std::thread::spawn(move || {
            // A timeout fires the action; a message or a dropped sender
            // (the Timer) cancels it.
            if let Err(mpsc::RecvTimeoutError::Timeout) = cancel_rx.recv_timeout(wait) {
                action();
            }
        });
        Timer::new(move || drop(cancel_tx))
    }
}

#[derive(Default)]
struct SimState {
    now: Duration,
    next_id: u64,
    /// Pending timers by (time, scheduling order).
    timers: BTreeMap<(Duration, u64), Action>,
}

/// A clock that moves only when a test (or a mock solver) advances it.
/// Clones share the same time and timers. Timer actions run on the thread that
/// advances the clock, outside the clock's lock.
#[derive(Clone, Default)]
pub struct SimulatedClock {
    state: Arc<Mutex<SimState>>,
}

impl SimulatedClock {
    pub fn new() -> Self {
        Self::default()
    }

    /// Advance by `by`, running every timer that falls due, in time order.
    pub fn advance(&self, by: Duration) {
        self.advance_until(by, || false);
    }

    /// Advance by up to `by`, running due timers in time order, and stop
    /// right after a timer whose action makes `stop()` true. Returns how far
    /// the clock moved. A mock Check uses this to end at the moment it is
    /// interrupted.
    pub fn advance_until(&self, by: Duration, stop: impl Fn() -> bool) -> Duration {
        let start = self.now();
        let target = start + by;
        loop {
            let due = {
                let mut s = self.state.lock().unwrap();
                match s.timers.first_key_value() {
                    Some((&(at, id), _)) if at <= target => {
                        let action = s.timers.remove(&(at, id)).expect("present");
                        s.now = s.now.max(at);
                        Some(action)
                    }
                    _ => {
                        s.now = target;
                        None
                    }
                }
            };
            match due {
                Some(action) => {
                    action();
                    if stop() {
                        return self.now() - start;
                    }
                }
                None => return by,
            }
        }
    }

    /// The number of timers not yet run or cancelled.
    pub fn pending_timers(&self) -> usize {
        self.state.lock().unwrap().timers.len()
    }
}

impl Clock for SimulatedClock {
    fn now(&self) -> Duration {
        self.state.lock().unwrap().now
    }

    fn schedule(&self, at: Duration, action: Action) -> Timer {
        let mut s = self.state.lock().unwrap();
        if at <= s.now {
            // Already due: run it at once, outside the lock.
            drop(s);
            action();
            return Timer::new(|| {});
        }
        let key = (at, s.next_id);
        s.next_id += 1;
        s.timers.insert(key, action);
        drop(s);
        let state = Arc::downgrade(&self.state);
        Timer::new(move || {
            if let Some(state) = state.upgrade() {
                state.lock().unwrap().timers.remove(&key);
            }
        })
    }
}

impl fmt::Debug for SimulatedClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SimulatedClock")
            .field("now", &self.now())
            .field("pending_timers", &self.pending_timers())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// The budget
// ---------------------------------------------------------------------------

/// Permission to run one Shrink_Check, from [`TimeBudget::begin_shrink_check`].
/// Hand it back to [`TimeBudget::end_shrink_check`] when the Check returns.
#[derive(Debug)]
#[must_use = "pass the permit to end_shrink_check"]
pub struct ShrinkPermit {
    started: Duration,
    /// Fires when the budget runs out during this Check; cancelled on drop.
    _deadline: Timer,
}

/// The Time_Budget of one run.
pub struct TimeBudget {
    limit: Duration,
    clock: Arc<dyn Clock>,
    /// The charged durations of finished Shrink_Checks.
    spent: Duration,
    /// Set when the budget is reached, by the deadline timer or at the end of
    /// a Check. Shared with the timer.
    exhausted: Arc<AtomicBool>,
    /// When the Shrink_Check in progress started, if one is.
    in_progress: Option<Duration>,
}

impl TimeBudget {
    /// A budget of `limit` (the Time_Budget in effect), measured on `clock`.
    /// A zero limit is exhausted from the start.
    pub fn new(limit: Duration, clock: Arc<dyn Clock>) -> Self {
        Self {
            limit,
            clock,
            spent: Duration::ZERO,
            exhausted: Arc::new(AtomicBool::new(limit.is_zero())),
            in_progress: None,
        }
    }

    pub fn limit(&self) -> Duration {
        self.limit
    }

    /// Shrink_Check time so far, including the elapsed time of the Check in
    /// progress (Requirement 9.2).
    pub fn spent(&self) -> Duration {
        self.spent
            + self
                .in_progress
                .map_or(Duration::ZERO, |t| self.clock.now().saturating_sub(t))
    }

    /// Whether the budget is exhausted: the sum of Shrink_Check durations,
    /// counting the Check in progress, has reached the limit.
    pub fn is_exhausted(&self) -> bool {
        if self.spent() >= self.limit {
            self.exhausted.store(true, Ordering::SeqCst);
        }
        self.exhausted.load(Ordering::SeqCst)
    }

    /// Start a Shrink_Check whose session is stopped through `handle` if the
    /// budget runs out while it runs. `None` if the budget is exhausted: no
    /// Shrink_Check may start (Requirement 9.7).
    ///
    /// # Panics
    /// If a Shrink_Check is already in progress: the Shrinking_Pass runs one
    /// at a time.
    pub fn begin_shrink_check(&mut self, handle: &InterruptHandle) -> Option<ShrinkPermit> {
        assert!(
            self.in_progress.is_none(),
            "a Shrink_Check is already in progress"
        );
        if self.is_exhausted() {
            return None;
        }
        let started = self.clock.now();
        let remaining = self.limit - self.spent;
        let exhausted = Arc::clone(&self.exhausted);
        let handle = handle.clone();
        let deadline = self.clock.schedule(
            started.saturating_add(remaining),
            Box::new(move || {
                exhausted.store(true, Ordering::SeqCst);
                handle.interrupt();
            }),
        );
        self.in_progress = Some(started);
        Some(ShrinkPermit {
            started,
            _deadline: deadline,
        })
    }

    /// End the Shrink_Check of `permit`, charging `duration`, the duration its
    /// Check_Record records, so the charged sum equals the recorded sum. A
    /// Check that reaches the limit exhausts the budget.
    pub fn end_shrink_check(&mut self, permit: ShrinkPermit, duration: Duration) {
        debug_assert_eq!(self.in_progress, Some(permit.started));
        self.in_progress = None;
        // Dropping the permit cancels its deadline timer.
        drop(permit);
        self.spent += duration;
        if self.spent >= self.limit {
            self.exhausted.store(true, Ordering::SeqCst);
        }
    }
}

impl fmt::Debug for TimeBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TimeBudget")
            .field("limit", &self.limit)
            .field("spent", &self.spent())
            .field("exhausted", &self.exhausted.load(Ordering::SeqCst))
            .field("in_progress", &self.in_progress.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn budget(limit: u64) -> (TimeBudget, SimulatedClock) {
        let clock = SimulatedClock::new();
        (TimeBudget::new(secs(limit), Arc::new(clock.clone())), clock)
    }

    /// One simulated Shrink_Check of `d`: the clock moves until `d` or until
    /// the deadline interrupts it, and the moved time is charged.
    fn run_check(b: &mut TimeBudget, clock: &SimulatedClock, d: Duration) -> Option<bool> {
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle)?;
        let moved = clock.advance_until(d, || handle.is_interrupted());
        b.end_shrink_check(permit, moved);
        Some(handle.is_interrupted())
    }

    /// The largest limit, as a Time_Budget too large for a `Duration` gives,
    /// schedules its deadline at the end of time instead of overflowing.
    #[test]
    fn the_largest_limit_does_not_overflow() {
        let clock = SimulatedClock::new();
        clock.advance(secs(5));
        let mut b = TimeBudget::new(Duration::MAX, Arc::new(clock.clone()));
        assert_eq!(run_check(&mut b, &clock, secs(3)), Some(false));
        assert!(!b.is_exhausted());
    }

    #[test]
    fn durations_add_up_until_the_limit() {
        let (mut b, clock) = budget(10);
        assert_eq!(run_check(&mut b, &clock, secs(3)), Some(false));
        assert_eq!(run_check(&mut b, &clock, secs(4)), Some(false));
        assert_eq!(b.spent(), secs(7));
        assert!(!b.is_exhausted());
        // The third Check is cut at the limit: 3 s of its 5 s.
        assert_eq!(run_check(&mut b, &clock, secs(5)), Some(true));
        assert_eq!(b.spent(), secs(10));
        assert!(b.is_exhausted());
        // No further Shrink_Check starts (9.7).
        assert_eq!(run_check(&mut b, &clock, secs(1)), None);
        assert_eq!(clock.pending_timers(), 0);
    }

    #[test]
    fn a_check_ending_exactly_at_the_limit_exhausts_the_budget() {
        let (mut b, clock) = budget(4);
        // The deadline timer and the end coincide; either way it is exhausted.
        run_check(&mut b, &clock, secs(4)).unwrap();
        assert!(b.is_exhausted());
        assert!(b.begin_shrink_check(&InterruptHandle::new()).is_none());
    }

    #[test]
    fn the_check_in_progress_counts() {
        let (mut b, clock) = budget(5);
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle).unwrap();
        clock.advance(secs(3));
        assert_eq!(b.spent(), secs(3));
        assert!(!b.is_exhausted());
        assert!(!handle.is_interrupted());
        clock.advance(secs(2));
        assert!(handle.is_interrupted(), "interrupted at the limit");
        assert!(b.is_exhausted());
        b.end_shrink_check(permit, secs(5));
        assert_eq!(b.spent(), secs(5));
    }

    #[test]
    fn a_finished_check_cancels_its_deadline() {
        let (mut b, clock) = budget(5);
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle).unwrap();
        assert_eq!(clock.pending_timers(), 1);
        clock.advance(secs(1));
        b.end_shrink_check(permit, secs(1));
        assert_eq!(clock.pending_timers(), 0);
        // Time outside Shrink_Checks (Initial and Confirmation checks, 7.10)
        // is not charged.
        clock.advance(secs(100));
        assert!(!handle.is_interrupted());
        assert!(!b.is_exhausted());
        assert_eq!(b.spent(), secs(1));
    }

    #[test]
    fn zero_limit_is_exhausted_from_the_start() {
        let (mut b, _clock) = budget(0);
        assert!(b.is_exhausted());
        assert!(b.begin_shrink_check(&InterruptHandle::new()).is_none());
    }

    #[test]
    #[should_panic(expected = "already in progress")]
    fn one_shrink_check_at_a_time() {
        let (mut b, _clock) = budget(5);
        let _p = b.begin_shrink_check(&InterruptHandle::new()).unwrap();
        let _q = b.begin_shrink_check(&InterruptHandle::new());
    }

    #[test]
    fn simulated_timers_run_in_time_order_and_can_be_cancelled() {
        let clock = SimulatedClock::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        let at = |t: u64, name: &'static str| {
            let log = Arc::clone(&log);
            clock.schedule(secs(t), Box::new(move || log.lock().unwrap().push(name)))
        };
        let _b = at(2, "b");
        let _a = at(1, "a");
        let c = at(3, "c");
        c.cancel();
        clock.advance(secs(5));
        assert_eq!(*log.lock().unwrap(), ["a", "b"]);
        assert_eq!(clock.now(), secs(5));
        // A time already reached runs at once.
        let _d = at(4, "d");
        assert_eq!(*log.lock().unwrap(), ["a", "b", "d"]);
    }

    #[test]
    fn advance_until_stops_at_the_interrupt() {
        let clock = SimulatedClock::new();
        let handle = InterruptHandle::new();
        let h = handle.clone();
        let _t = clock.schedule(secs(2), Box::new(move || h.interrupt()));
        let moved = clock.advance_until(secs(10), || handle.is_interrupted());
        assert_eq!(moved, secs(2));
        assert_eq!(clock.now(), secs(2));
    }

    #[test]
    fn system_clock_timers_fire_and_cancel() {
        let clock = SystemClock::new();
        let fired = Arc::new(AtomicBool::new(false));
        let f = Arc::clone(&fired);
        let (tx, rx) = mpsc::channel();
        let _t = clock.schedule(
            clock.now() + Duration::from_millis(5),
            Box::new(move || {
                f.store(true, Ordering::SeqCst);
                tx.send(()).unwrap();
            }),
        );
        rx.recv_timeout(Duration::from_secs(5))
            .expect("timer fired");
        assert!(fired.load(Ordering::SeqCst));

        let cancelled = Arc::new(AtomicBool::new(false));
        let c = Arc::clone(&cancelled);
        let t = clock.schedule(
            clock.now() + Duration::from_millis(50),
            Box::new(move || c.store(true, Ordering::SeqCst)),
        );
        drop(t);
        std::thread::sleep(Duration::from_millis(100));
        assert!(!cancelled.load(Ordering::SeqCst));
    }

    #[test]
    fn system_clock_budget_interrupts_a_running_check() {
        let clock = Arc::new(SystemClock::new());
        let mut b = TimeBudget::new(Duration::from_millis(20), clock);
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle).unwrap();
        let start = Instant::now();
        while !handle.is_interrupted() {
            assert!(
                start.elapsed() < TIME_BUDGET_STOP_LATENCY,
                "not interrupted"
            );
            std::thread::yield_now();
        }
        b.end_shrink_check(permit, start.elapsed());
        assert!(b.is_exhausted());
    }
}
