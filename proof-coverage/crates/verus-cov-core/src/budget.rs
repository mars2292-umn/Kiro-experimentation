//! Time_Budget accounting (task 8.1; Requirements 7.10, 9.1 to 9.8).
//!
//! The Time_Budget bounds the elapsed wall-clock time during which at least
//! one Shrink_Check of the run is in progress, counting the busy period in
//! progress (Requirement 9.2). With one worker that is the sum of the
//! Shrink_Check durations; with several, overlapping Checks are charged once.
//! Initial_Checks, Confirmation_Checks and Precondition_Checks are not
//! charged (Requirement 7.10, 14.2): they never go through [`TimeBudget`],
//! though time one of them spends while another worker's Shrink_Check runs
//! is inside a busy period.
//!
//! The Shrinking_Pass (task 8.2) brackets each Shrink_Check:
//!
//! ```text
//! let Some(permit) = budget.begin_shrink_check(&session.interrupt_handle()) else {
//!     // exhausted: start no further Shrink_Check (9.7), the rest get
//!     // budget_exhausted (9.3)
//! };
//! let outcome = session.check_with_labels(&enabled, limit, seed);
//! budget.end_shrink_check(permit);
//! ```
//!
//! The first Shrink_Check of a busy period schedules a timer on the injected
//! [`Clock`] for the moment the budget runs out. If the period is still going
//! then, the timer marks the budget exhausted and interrupts every Check in
//! progress through its [`InterruptHandle`], so each session returns
//! `Stopped` within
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
    id: u64,
}

/// The accounting a [`TimeBudget`] shares with its deadline timer.
#[derive(Default)]
struct Account {
    /// The charged time of the busy periods that have ended.
    spent: Duration,
    /// When the busy period in progress began: some Shrink_Check has been
    /// in progress ever since.
    busy_since: Option<Duration>,
    /// The interrupt handles of the Shrink_Checks in progress, by permit.
    running: BTreeMap<u64, InterruptHandle>,
    next_id: u64,
    /// The number of busy periods begun; a deadline timer acts only in the
    /// period it was scheduled for.
    period: u64,
    /// Fires when the budget runs out during the busy period in progress.
    deadline: Option<Timer>,
}

/// The Time_Budget of one run. It is shared by the workers of the run
/// (`&TimeBudget` is `Sync`), and charges the elapsed wall-clock time during
/// which at least one Shrink_Check is in progress (Requirement 9.2): with
/// one worker, the sum of the Shrink_Check durations.
pub struct TimeBudget {
    limit: Duration,
    clock: Arc<dyn Clock>,
    account: Arc<Mutex<Account>>,
    /// Set when the budget is reached, by the deadline timer or at the end of
    /// a busy period.
    exhausted: Arc<AtomicBool>,
}

impl TimeBudget {
    /// A budget of `limit` (the Time_Budget in effect), measured on `clock`.
    /// A zero limit is exhausted from the start.
    pub fn new(limit: Duration, clock: Arc<dyn Clock>) -> Self {
        Self {
            limit,
            clock,
            account: Arc::new(Mutex::new(Account::default())),
            exhausted: Arc::new(AtomicBool::new(limit.is_zero())),
        }
    }

    pub fn limit(&self) -> Duration {
        self.limit
    }

    /// Shrink_Check time so far, including the busy period in progress
    /// (Requirement 9.2).
    pub fn spent(&self) -> Duration {
        let a = self.account.lock().unwrap();
        a.spent
            + a.busy_since
                .map_or(Duration::ZERO, |t| self.clock.now().saturating_sub(t))
    }

    /// Whether the budget is exhausted: the charged Shrink_Check time,
    /// counting the busy period in progress, has reached the limit.
    pub fn is_exhausted(&self) -> bool {
        if self.spent() >= self.limit {
            self.exhausted.store(true, Ordering::SeqCst);
        }
        self.exhausted.load(Ordering::SeqCst)
    }

    /// Start a Shrink_Check whose session is stopped through `handle` if the
    /// budget runs out while it runs. `None` if the budget is exhausted: no
    /// Shrink_Check may start (Requirement 9.7).
    pub fn begin_shrink_check(&self, handle: &InterruptHandle) -> Option<ShrinkPermit> {
        let (id, deadline) = {
            let mut a = self.account.lock().unwrap();
            // Between busy periods the charged time is `spent`; during one,
            // the deadline timer marks the budget exhausted when it runs out.
            if a.busy_since.is_none() && a.spent >= self.limit {
                self.exhausted.store(true, Ordering::SeqCst);
            }
            if self.exhausted.load(Ordering::SeqCst) {
                return None;
            }
            let id = a.next_id;
            a.next_id += 1;
            a.running.insert(id, handle.clone());
            let deadline = if a.busy_since.is_none() {
                let now = self.clock.now();
                a.busy_since = Some(now);
                a.period += 1;
                Some((a.period, now.saturating_add(self.limit - a.spent)))
            } else {
                None
            };
            (id, deadline)
        };
        // Scheduled outside the lock: another worker may have moved the
        // clock past the deadline since `now` was read, and a clock runs a
        // due action at once, which takes the lock.
        if let Some((period, at)) = deadline {
            let timer = self.clock.schedule(at, self.deadline_action(period));
            let mut a = self.account.lock().unwrap();
            if a.period == period && a.busy_since.is_some() {
                a.deadline = Some(timer);
            } else {
                // The period ended meanwhile: cancel outside the lock.
                drop(a);
                drop(timer);
            }
        }
        Some(ShrinkPermit { id })
    }

    /// The deadline of busy period `period`: exhaust the budget and interrupt
    /// every Shrink_Check in progress, if that period is still in progress.
    fn deadline_action(&self, period: u64) -> Action {
        let exhausted = Arc::clone(&self.exhausted);
        let account = Arc::downgrade(&self.account);
        Box::new(move || {
            let Some(account) = account.upgrade() else {
                return;
            };
            let handles: Vec<InterruptHandle> = {
                let a = account.lock().unwrap();
                if a.period != period || a.busy_since.is_none() {
                    return;
                }
                exhausted.store(true, Ordering::SeqCst);
                a.running.values().cloned().collect()
            };
            for h in handles {
                h.interrupt();
            }
        })
    }

    /// End the Shrink_Check of `permit`. The last Shrink_Check in progress
    /// ends the busy period, which is charged; a busy period that reaches
    /// the limit exhausts the budget.
    pub fn end_shrink_check(&self, permit: ShrinkPermit) {
        let deadline = {
            let mut a = self.account.lock().unwrap();
            a.running.remove(&permit.id);
            if !a.running.is_empty() {
                return;
            }
            let since = a.busy_since.take().expect("a busy period in progress");
            a.spent += self.clock.now().saturating_sub(since);
            if a.spent >= self.limit {
                self.exhausted.store(true, Ordering::SeqCst);
            }
            a.deadline.take()
        };
        // Cancelled outside the lock: the timer may be waiting for it.
        drop(deadline);
    }
}

impl fmt::Debug for TimeBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TimeBudget")
            .field("limit", &self.limit)
            .field("spent", &self.spent())
            .field("exhausted", &self.exhausted.load(Ordering::SeqCst))
            .field("in_progress", &self.account.lock().unwrap().running.len())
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
    /// the deadline interrupts it, and the time it moved is charged.
    fn run_check(b: &TimeBudget, clock: &SimulatedClock, d: Duration) -> Option<bool> {
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle)?;
        clock.advance_until(d, || handle.is_interrupted());
        b.end_shrink_check(permit);
        Some(handle.is_interrupted())
    }

    /// The largest limit, as a Time_Budget too large for a `Duration` gives,
    /// schedules its deadline at the end of time instead of overflowing.
    #[test]
    fn the_largest_limit_does_not_overflow() {
        let clock = SimulatedClock::new();
        clock.advance(secs(5));
        let b = TimeBudget::new(Duration::MAX, Arc::new(clock.clone()));
        assert_eq!(run_check(&b, &clock, secs(3)), Some(false));
        assert!(!b.is_exhausted());
    }

    #[test]
    fn durations_add_up_until_the_limit() {
        let (b, clock) = budget(10);
        assert_eq!(run_check(&b, &clock, secs(3)), Some(false));
        assert_eq!(run_check(&b, &clock, secs(4)), Some(false));
        assert_eq!(b.spent(), secs(7));
        assert!(!b.is_exhausted());
        // The third Check is cut at the limit: 3 s of its 5 s.
        assert_eq!(run_check(&b, &clock, secs(5)), Some(true));
        assert_eq!(b.spent(), secs(10));
        assert!(b.is_exhausted());
        // No further Shrink_Check starts (9.7).
        assert_eq!(run_check(&b, &clock, secs(1)), None);
        assert_eq!(clock.pending_timers(), 0);
    }

    #[test]
    fn a_check_ending_exactly_at_the_limit_exhausts_the_budget() {
        let (b, clock) = budget(4);
        // The deadline timer and the end coincide; either way it is exhausted.
        run_check(&b, &clock, secs(4)).unwrap();
        assert!(b.is_exhausted());
        assert!(b.begin_shrink_check(&InterruptHandle::new()).is_none());
    }

    #[test]
    fn the_check_in_progress_counts() {
        let (b, clock) = budget(5);
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle).unwrap();
        clock.advance(secs(3));
        assert_eq!(b.spent(), secs(3));
        assert!(!b.is_exhausted());
        assert!(!handle.is_interrupted());
        clock.advance(secs(2));
        assert!(handle.is_interrupted(), "interrupted at the limit");
        assert!(b.is_exhausted());
        b.end_shrink_check(permit);
        assert_eq!(b.spent(), secs(5));
    }

    #[test]
    fn a_finished_check_cancels_its_deadline() {
        let (b, clock) = budget(5);
        let handle = InterruptHandle::new();
        let permit = b.begin_shrink_check(&handle).unwrap();
        assert_eq!(clock.pending_timers(), 1);
        clock.advance(secs(1));
        b.end_shrink_check(permit);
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
        let (b, _clock) = budget(0);
        assert!(b.is_exhausted());
        assert!(b.begin_shrink_check(&InterruptHandle::new()).is_none());
    }

    /// Overlapping Shrink_Checks are charged once: the budget counts the
    /// time during which at least one is in progress (9.2).
    #[test]
    fn overlapping_checks_are_charged_once() {
        let (b, clock) = budget(10);
        let (h1, h2) = (InterruptHandle::new(), InterruptHandle::new());
        let p1 = b.begin_shrink_check(&h1).unwrap();
        clock.advance(secs(1));
        let p2 = b.begin_shrink_check(&h2).unwrap();
        clock.advance(secs(2));
        b.end_shrink_check(p1);
        assert_eq!(b.spent(), secs(3));
        clock.advance(secs(1));
        b.end_shrink_check(p2);
        assert_eq!(b.spent(), secs(4));
        assert_eq!(clock.pending_timers(), 0);
        // Time with no Shrink_Check in progress is not charged.
        clock.advance(secs(50));
        assert_eq!(b.spent(), secs(4));
        assert!(!b.is_exhausted());
    }

    /// When the budget runs out, every Shrink_Check in progress is
    /// interrupted, and none starts after (9.2, 9.7).
    #[test]
    fn the_deadline_interrupts_every_check_in_progress() {
        let (b, clock) = budget(5);
        let (h1, h2) = (InterruptHandle::new(), InterruptHandle::new());
        let p1 = b.begin_shrink_check(&h1).unwrap();
        clock.advance(secs(2));
        let p2 = b.begin_shrink_check(&h2).unwrap();
        clock.advance(secs(3));
        assert!(h1.is_interrupted() && h2.is_interrupted());
        assert!(b.is_exhausted());
        assert!(b.begin_shrink_check(&InterruptHandle::new()).is_none());
        b.end_shrink_check(p2);
        b.end_shrink_check(p1);
        assert_eq!(b.spent(), secs(5));
    }

    /// A clock that another worker moves past the deadline between the
    /// budget's reading of `now` and its scheduling of the deadline.
    struct LateClock(SimulatedClock, Duration);

    impl Clock for LateClock {
        fn now(&self) -> Duration {
            self.0.now()
        }
        fn schedule(&self, at: Duration, action: Action) -> Timer {
            self.0.advance(self.1);
            self.0.schedule(at, action)
        }
    }

    /// A deadline already due when it is scheduled runs at once, and must
    /// neither deadlock on the budget's lock nor be lost.
    #[test]
    fn a_deadline_due_when_scheduled_exhausts_the_budget() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let clock = LateClock(SimulatedClock::new(), secs(10));
            let b = TimeBudget::new(secs(5), Arc::new(clock));
            let handle = InterruptHandle::new();
            let permit = b.begin_shrink_check(&handle).unwrap();
            let interrupted = handle.is_interrupted();
            b.end_shrink_check(permit);
            tx.send((interrupted, b.is_exhausted())).unwrap();
        });
        let got = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("begin_shrink_check deadlocked");
        assert_eq!(got, (true, true));
    }

    /// Workers on threads share one budget.
    #[test]
    fn the_budget_is_shared_by_threads() {
        let b = TimeBudget::new(secs(3600), Arc::new(SystemClock::new()));
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..50 {
                        let p = b.begin_shrink_check(&InterruptHandle::new()).unwrap();
                        std::thread::yield_now();
                        b.end_shrink_check(p);
                    }
                });
            }
        });
        assert!(!b.is_exhausted());
        assert!(b.spent() < secs(60));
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
        let b = TimeBudget::new(Duration::from_millis(20), clock);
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
        b.end_shrink_check(permit);
        assert!(b.is_exhausted());
    }
}
