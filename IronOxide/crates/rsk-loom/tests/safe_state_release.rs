//! R9.9, R14.4 (the audit's low finding, closed 2026-12-04): no Release is
//! made in the safe state, also not by a release slot served in the timer
//! entry that entered it.
//!
//! `Kernel::timer_event` tests the safe state once, at its entry, and
//! serves the due deadline events before the other slots. Until that day a
//! Deadline miss whose response is the safe state cleared every Release,
//! and a release slot due at the same entry then made its Release pending
//! again, armed the Task's deadline slot and recorded the Release after
//! the safe state. Since later the same day the due deadline and Budget
//! events of that entry take no effect either (`serve_slot`).
#![forbid(unsafe_code)]

use rsk_logic::logic::kernel::Kernel;
use rsk_logic::logic::log::{EV_DEADLINE_MISS, EV_SAFE_STATE};
use rsk_logic::logic::sched::{REL_NONE, REL_PENDING};
use rsk_logic::logic::RESP_SAFE_STATE;
use rsk_loom::{small_config, NE, NL, SMALL_NP, SMALL_NR, SMALL_NS, SMALL_NT};

#[test]
fn a_release_slot_served_after_the_safe_state_is_entered_makes_no_release() {
    let mut cfg = small_config();
    cfg.partitions[0].deadline_response = RESP_SAFE_STATE;
    assert!(cfg.validate());
    // Tasks 0 and 1: periodic, period and deadline 1000, of Partition 0.
    assert_eq!((cfg.tasks[0].period, cfg.tasks[0].deadline, cfg.tasks[1].period, cfg.tasks[1].deadline), (1000, 1000, 1000, 1000));
    let mut k = Kernel::<SMALL_NT, SMALL_NR, SMALL_NP, NL, SMALL_NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert_eq!((k.sched.release[0], k.sched.release[1]), (REL_PENDING, REL_PENDING));
    // Task 1's Job starts and does not end; Task 0's Release stays pending.
    let _ = k.settle(&cfg);
    k.dispatch(&cfg, 1, 0);
    // Instant 1000: both Deadlines are missed and both release slots are due.
    k.timer_event(&cfg, 1000, 0);
    assert!(k.safe_state);
    assert_eq!((k.sched.release[0], k.sched.release[1], k.sched.release[2]), (REL_NONE, REL_NONE, REL_NONE), "no Release is pending in the safe state");
    assert!(!k.slots.slots[cfg.slot_deadline[0] as usize].armed && !k.slots.slots[cfg.slot_deadline[1] as usize].armed, "no deadline event is armed for a Release that was not made");
    // Nothing is recorded after the safe state: the other Deadline miss of
    // the same entry takes no effect either (2026-12-04, later; until then
    // it was recorded and its response applied).
    let entered = (0..k.log.len).position(|i| k.log.get(i).kind == EV_SAFE_STATE).expect("the safe state is recorded");
    assert_eq!(entered + 1, k.log.len, "the safe state is the last record");
    assert_eq!((0..k.log.len).filter(|&i| k.log.get(i).kind == EV_DEADLINE_MISS).count(), 1, "one Deadline miss, the one that entered the safe state");
}
