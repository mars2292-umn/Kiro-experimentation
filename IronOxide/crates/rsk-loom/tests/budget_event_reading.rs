//! R18.2, the audit's finding of 2026-12-03: the Budget event of a Job is
//! armed at the instant its Budget runs out.
//!
//! `Kernel::arm_budget` arms the event at the Kernel's reading of the time
//! base plus the Job's remaining Budget. Until 2026-12-03 only an intake
//! and the time base's own entry moved that reading, so a Job resumed at
//! the end of a preempting Job had its event armed from the reading of the
//! preemption's start: early by the preempting Job's whole execution.
//! Every Kernel entry now begins by handing the Kernel a fresh reading
//! (`entry::observe_core`, `Kernel::observe`); the entry of a Job's end is
//! the two calls below.
#![forbid(unsafe_code)]

use rsk_logic::logic::kernel::{Kernel, CYCLES_PER_TICK};
use rsk_logic::logic::log::EV_USAGEFAULT;
use rsk_logic::logic::sched::JOB_RUNNING;
use rsk_logic::logic::time::SLOT_BUDGET;
use rsk_loom::{small_config, NE, NL, SMALL_NP, SMALL_NR, SMALL_NS, SMALL_NT};

/// Task 1 (periodic, Budget 4,000 cycles) starts at instant 0 and is
/// preempted at instant 10 by Task 2 (sporadic), which executes for 30
/// ticks and ends at instant 40. Returns the instant Task 1's Budget
/// event is armed for after Task 2's end, with the entry's observation of
/// the time base (`observed`) or without it (the Kernel before the fix).
fn resumed_event(observed: bool) -> u64 {
    let cfg = small_config();
    assert!(cfg.validate());
    let sb = cfg.slot_budget[1] as usize;
    let mut k = Kernel::<SMALL_NT, SMALL_NR, SMALL_NP, NL, SMALL_NS, NE>::new(&cfg);
    k.start(&cfg);
    // Instant 0: the time base's entry releases the Periodic_Tasks; Task 1
    // (the higher Priority of the two) is dispatched.
    k.timer_event(&cfg, 0, 0);
    assert_eq!(k.settle(&cfg).0, Some(1));
    k.dispatch(&cfg, 1, 0);
    let _ = k.settle(&cfg);
    let whole = cfg.tasks[1].budget as u64 / CYCLES_PER_TICK;
    assert!(k.slots.slots[sb].armed && k.slots.slots[sb].kind == SLOT_BUDGET && k.slots.slots[sb].at == whole);
    // Instant 10: Task 2's Release_Source event; its dispatch preempts
    // Task 1 after 10 ticks of execution.
    k.intake(&cfg, 2, 1, 10, 2);
    assert_eq!(k.settle(&cfg).0, Some(2));
    k.dispatch(&cfg, 2, (10 * CYCLES_PER_TICK) as u32);
    let _ = k.settle(&cfg);
    // Instant 40: Task 2's Job ends after 30 ticks of execution.
    if observed {
        k.observe(&cfg, 40);
    }
    k.job_return(&cfg, (30 * CYCLES_PER_TICK) as u32);
    let _ = k.settle(&cfg);
    assert_eq!(k.sched.job[1], JOB_RUNNING);
    assert!(k.slots.slots[sb].armed && k.slots.slots[sb].kind == SLOT_BUDGET);
    k.slots.slots[sb].at
}

#[test]
fn the_budget_event_of_a_resumed_job_is_armed_from_the_entrys_reading_r18_2() {
    let cfg = small_config();
    let whole = cfg.tasks[1].budget as u64 / CYCLES_PER_TICK;
    // Task 1 has used 10 ticks of its Budget when it resumes at instant
    // 40: the Budget runs out at 40 + (whole - 10).
    assert_eq!(resumed_event(true), 40 + whole - 10);
    // Without the observation the event was armed from the reading of
    // instant 10: 30 ticks early, the preempting Job's execution.
    assert_eq!(resumed_event(false), 10 + whole - 10);
}

/// Task 1 runs from instant 0. At instant 10 an intake, which charges
/// nothing, pends Task 2's dispatch and Task 1's Budget event is disarmed;
/// at instant 12, before the vector is taken, a response of Task 2's
/// Partition drops its Release. The event comes back at its own instant
/// (the finding of 2026-12-16).
#[test]
fn a_withdrawn_dispatch_leaves_the_budget_event_where_it_was_r18_2() {
    let cfg = small_config();
    assert!(cfg.validate());
    let sb = cfg.slot_budget[1] as usize;
    let whole = cfg.tasks[1].budget as u64 / CYCLES_PER_TICK;
    let mut k = Kernel::<SMALL_NT, SMALL_NR, SMALL_NP, NL, SMALL_NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert_eq!(k.settle(&cfg).0, Some(1));
    k.dispatch(&cfg, 1, 0);
    assert_eq!(k.settle(&cfg), (None, false));
    assert!(k.slots.slots[sb].armed && k.slots.slots[sb].at == whole);

    k.observe(&cfg, 10);
    k.intake(&cfg, 2, 1, 10, 2);
    assert_eq!(k.settle(&cfg), (Some(2), true));
    assert!(!k.slots.slots[sb].armed, "no Budget event beside a waiting dispatch");

    k.observe(&cfg, 12);
    k.fault_of(&cfg, EV_USAGEFAULT, 2);
    assert_eq!(k.settle(&cfg), (None, false));
    let s = k.slots.slots[sb];
    assert!(s.armed && s.kind == SLOT_BUDGET && s.task == 1);
    // The Job has run 12 ticks that no charge has counted: computed from
    // the remaining Budget, the event came at 12 + whole.
    assert_eq!(k.budget.remaining(&cfg, 1) as u64 / CYCLES_PER_TICK, whole);
    assert_eq!(s.at, whole);
    // Its entry, one cycle past the Budget, finds the Overrun and applies
    // the Partition's response (the Job is ended).
    k.observe(&cfg, whole);
    k.timer_event(&cfg, whole, cfg.tasks[1].budget + 1);
    assert!(k.budget.reported[1] && k.sched.depth == 0);
}
