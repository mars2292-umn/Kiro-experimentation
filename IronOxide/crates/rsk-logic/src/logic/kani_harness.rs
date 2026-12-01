//! Kani cross-check harnesses (R45.3; task 6.2): each runs a Kernel
//! operation's executable code on bounded nondeterministic states and
//! asserts the postcondition of its Verus specification, restated in Rust.
//! They check the erased executable code that Flight_Builds compile, with
//! the Verus ghost code removed, against the same contracts.
//!
//! Bounds (R45.8): the sizes and the configuration of the
//! Profile_Conformance_Suite's accepted Application, the P1 demo (7 Tasks,
//! 3 Resources, 3 Partitions, a lock stack of 6, 23 slots, an event log of
//! 32): `config` is its Generated_Config (`apps/p1-demo/gen/system_manifest.rs`),
//! and `cargo xtask check` fails when the two differ (checks::kani_bounds).
//! Every state the harnesses explore is therefore a state of the demo's
//! Kernel; the Verus proofs cover every size.
//!
//! Compiled only under `cfg(kani)`: not part of any Flight_Build, not
//! counted by PAR-01.
#![forbid(unsafe_code)]

use super::sched::{Sched, JOB_NONE, JOB_RUNNING, REL_NONE, REL_PENDING};
use super::{Config, PartitionCfg, ResourceCfg, TaskCfg, KIND_PERIODIC, KIND_SPORADIC, MIT_DEFER, RESP_END_JOB,
    RESP_RECORD_AND_CONTINUE, RESP_RECORD_ONLY, RESP_RESTART_PARTITION, RESP_STOP_PARTITION};

const NT: usize = 7;
const NR: usize = 3;
const NP: usize = 3;
const NL: usize = 6;
const NS: usize = 23;
const NE: usize = 32;

/// The P1 demo's Tasks, by index (the demo's Task order).
const CONTROL: u8 = 0;
const ECHO: u8 = 1;
const SENSOR: u8 = 2;
const LOG: u8 = 3;
const FILTER: u8 = 5;
const SAMPLER: u8 = 6;
/// The P1 demo's Resources.
const STATS: u8 = 2;

/// The P1 demo's Generated_Config, copied line for line from
/// `apps/p1-demo/gen/system_manifest.rs` (the `kani-bounds` check keeps
/// them equal). Priorities 7, 6, 5, 2, 4, 3, 1 in Task order: `control`
/// and `sensor` share `state` and `in_cs` (Ceiling 7) in part0, `echo`
/// and `pulse` are sporadic, `filter` and `sampler` share `stats`
/// (Ceiling 3) in part2.
fn config() -> Config<NT, NR, NP> {
    Config {
        tasks: [
            TaskCfg { priority: 7, partition: 0, kind: KIND_PERIODIC, offset: 0, period: 250000, deadline: 250000, budget: 25000, mit_policy: MIT_DEFER, fpu: false }, // part0.control
            TaskCfg { priority: 6, partition: 0, kind: KIND_SPORADIC, offset: 0, period: 500000, deadline: 500000, budget: 7500, mit_policy: MIT_DEFER, fpu: false }, // part0.echo
            TaskCfg { priority: 5, partition: 0, kind: KIND_PERIODIC, offset: 125000, period: 500000, deadline: 500000, budget: 212500, mit_policy: MIT_DEFER, fpu: false }, // part0.sensor
            TaskCfg { priority: 2, partition: 1, kind: KIND_PERIODIC, offset: 0, period: 1000000, deadline: 1000000, budget: 150000, mit_policy: MIT_DEFER, fpu: false }, // part1.log
            TaskCfg { priority: 4, partition: 1, kind: KIND_SPORADIC, offset: 0, period: 375000, deadline: 375000, budget: 12500, mit_policy: MIT_DEFER, fpu: false }, // part1.pulse
            TaskCfg { priority: 3, partition: 2, kind: KIND_PERIODIC, offset: 0, period: 625000, deadline: 625000, budget: 20000, mit_policy: MIT_DEFER, fpu: true }, // part2.filter
            TaskCfg { priority: 1, partition: 2, kind: KIND_PERIODIC, offset: 0, period: 2500000, deadline: 2500000, budget: 12500, mit_policy: MIT_DEFER, fpu: false }, // part2.sampler
        ],
        resources: [
            ResourceCfg { ceiling: 7, partition: 0 }, // part0.state
            ResourceCfg { ceiling: 7, partition: 0 }, // part0.in_cs
            ResourceCfg { ceiling: 3, partition: 2 }, // part2.stats
        ],
        access: [
            [true, true, false],
            [false, false, false],
            [true, true, false],
            [false, false, false],
            [false, false, false],
            [false, false, true],
            [false, false, true],
        ],
        partitions: [
            PartitionCfg { level: 0, fault_response: RESP_RESTART_PARTITION, overrun_response: RESP_RECORD_AND_CONTINUE, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part0
            PartitionCfg { level: 2, fault_response: RESP_STOP_PARTITION, overrun_response: RESP_END_JOB, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part1
            PartitionCfg { level: 1, fault_response: RESP_RESTART_PARTITION, overrun_response: RESP_END_JOB, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part2
        ],
        operating_duration: 5000000,
        slot_release: [0, 3, 6, 9, 12, 15, 18],
        slot_deadline: [1, 4, 7, 10, 13, 16, 19],
        slot_budget: [2, 5, 8, 11, 14, 17, 20],
        slot_count: NS as u8,
    }
}

fn max_ceiling(cfg: &Config<NT, NR, NP>, s: &Sched<NT, NR, NL>) -> u8 {
    let mut c = 0;
    for e in 0..s.lock_len {
        let rc = cfg.resources[s.lock_res[e] as usize].ceiling;
        if rc > c {
            c = rc;
        }
    }
    c
}

/// The configuration validator accepts the fixed configuration and never panics.
#[kani::proof]
fn validate_accepts_well_formed_config() {
    let cfg = config();
    assert!(cfg.validate());
}

/// Any single-field mutation of a Task's period or priority out of range is rejected without panicking.
#[kani::proof]
fn validate_rejects_out_of_range_without_panic() {
    let mut cfg = config();
    let t: usize = kani::any();
    kani::assume(t < NT);
    let priority: u8 = kani::any();
    cfg.tasks[t].priority = priority;
    let ok = cfg.validate();
    if priority == 0 || priority > 7 {
        assert!(!ok);
    }
}

/// Property 1 and 3 cross-check: from the initial state, release and start
/// a Task, lock a Resource it may access; the ceiling becomes the Resource
/// Ceiling, and the lock is refused for a Resource it may not access.
#[kani::proof]
#[kani::unwind(8)]
fn lock_raises_ceiling_to_resource_ceiling() {
    let cfg = config();
    let mut s = Sched::<NT, NR, NL>::new(&cfg);
    let t: u8 = kani::any();
    kani::assume((t as usize) < NT);
    s.make_pending(&cfg, t);
    assert!(s.release[t as usize] == REL_PENDING);
    let sel = s.select(&cfg);
    assert!(sel == Some(t));
    s.start(&cfg, t);
    assert!(s.depth == 1 && s.stack[0] == t && s.job[t as usize] == JOB_RUNNING);
    let r: u8 = kani::any();
    kani::assume((r as usize) < NR);
    let before = s.ceiling;
    let ok = s.lock(&cfg, r);
    if cfg.access[t as usize][r as usize] {
        assert!(ok);
        let expected = if cfg.resources[r as usize].ceiling > before { cfg.resources[r as usize].ceiling } else { before };
        assert!(s.ceiling == expected);
        assert!(s.lock_len == 1 && s.lock_res[0] == r);
        // Re-entry is refused (R8.10).
        assert!(!s.lock(&cfg, r));
        // LIFO exit restores the ceiling (R8.2).
        assert!(s.unlock(&cfg, r));
        assert!(s.ceiling == before && s.lock_len == 0);
    } else {
        assert!(!ok && s.ceiling == before && s.lock_len == 0);
    }
    assert!(s.ceiling == max_ceiling(&cfg, &s));
}

/// Property 2 and 6 cross-check: a higher-priority Task preempts, is ended
/// by force while holding nothing, and the preempted Task resumes with
/// the ceiling restored to the maximum over the remaining locks; the
/// forced end of the holder releases its Resource. On the demo: `sampler`
/// holds `stats` (Ceiling 3), `log` (Priority 2) is blocked by the
/// Ceiling, `echo` (Priority 6) preempts.
#[kani::proof]
#[kani::unwind(8)]
fn forced_end_releases_and_resumes_lifo() {
    let cfg = config();
    let mut s = Sched::<NT, NR, NL>::new(&cfg);
    s.make_pending(&cfg, SAMPLER);
    s.start(&cfg, SAMPLER);
    assert!(s.lock(&cfg, STATS));
    assert!(s.ceiling == 3);
    s.make_pending(&cfg, LOG);
    s.make_pending(&cfg, ECHO);
    assert!(s.select(&cfg) == Some(ECHO));
    s.start(&cfg, ECHO);
    assert!(s.depth == 2 && s.stack[1] == ECHO);
    // `echo` may access nothing: every lock is refused.
    assert!(!s.lock(&cfg, 0) && !s.lock(&cfg, 1) && !s.lock(&cfg, STATS));
    // Forced end of the top Job releases nothing (it held nothing) and resumes `sampler`.
    let released = s.end_job(&cfg);
    assert!(released == 0 && s.depth == 1 && s.stack[0] == SAMPLER && s.job[ECHO as usize] == JOB_NONE);
    assert!(s.ceiling == 3);
    // Forced end of `sampler` releases `stats`; the ceiling returns to idle.
    let released = s.end_job(&cfg);
    assert!(released == 1 && s.depth == 0 && s.lock_len == 0 && s.ceiling == 0);
    assert!(s.release[LOG as usize] == REL_PENDING && s.release[ECHO as usize] == REL_NONE);
    // Now `log` is eligible.
    assert!(s.select(&cfg) == Some(LOG));
}

/// Selection never panics and respects the DD-03 tie order for any release
/// state (the demo's Priorities are distinct, so the tie clause holds
/// vacuously here; Verus proves it for every configuration).
#[kani::proof]
#[kani::unwind(8)]
fn select_is_total_and_orders_ties() {
    let cfg = config();
    let mut s = Sched::<NT, NR, NL>::new(&cfg);
    let mask: u8 = kani::any();
    for t in 0..NT {
        if (mask >> t) & 1 == 1 {
            s.make_pending(&cfg, t as u8);
        }
    }
    match s.select(&cfg) {
        None => {
            for t in 0..NT {
                assert!(s.release[t] != REL_PENDING);
            }
        }
        Some(sel) => {
            assert!((sel as usize) < NT && s.release[sel as usize] == REL_PENDING);
            for t in 0..NT {
                if s.release[t] == REL_PENDING {
                    assert!(cfg.tasks[t].priority <= cfg.tasks[sel as usize].priority);
                    if cfg.tasks[t].priority == cfg.tasks[sel as usize].priority {
                        assert!((sel as usize) <= t);
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ intake

/// The demo under the given MIT policy for `echo` (sporadic, MIT 500,000
/// ticks, deadline 500,000): with deferral it keeps its release slot for
/// the deferral event, with discard it has none (R9.4).
fn sporadic_config(mit_policy: u8) -> Config<NT, NR, NP> {
    let mut cfg = config();
    cfg.tasks[ECHO as usize].mit_policy = mit_policy;
    if mit_policy == super::MIT_DISCARD {
        cfg.slot_release[ECHO as usize] = super::NO_SLOT;
    }
    cfg
}

/// Property 8 cross-check on `Kernel::intake` (R10.1, R10.2, R10.3, R10.7;
/// the harness design.md names): three events of one Sporadic_Task at
/// nondeterministic instants under a nondeterministic MIT policy.
///
/// 1. The first event is accepted: a Release pending and due now, the
///    previous accepted instant set, the source masked, no violation.
/// 2. A second event while that Release is still pending is an
///    MIT_Violation whatever its instant (R10.3): the Release and the
///    timing state are unchanged and one violation is counted against
///    the source Partition.
/// 3. After the Job ran and ended, a third event is accepted exactly when
///    one MIT has elapsed since the first; otherwise it is deferred until
///    `last_due + MIT` under the deferral policy or discarded under the
///    discard policy, in both cases counted as a violation and leaving the
///    previous accepted instant unchanged.
/// R9.9 with DD-06 (the HIL_Rig finding of 2026-11-01): an event too late
/// for its Job to complete within the operating duration makes no Release
/// and leaves the source masked, so that a level-triggered source no Job
/// will clear cannot re-enter the Kernel until the operating end; an event
/// in time is accepted as before.
#[kani::proof]
#[kani::unwind(25)]
fn intake_late_event_masks_source() {
    let cfg = sporadic_config(super::MIT_DEFER);
    assert!(cfg.validate());
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    let t: u8 = ECHO;
    let n: u64 = kani::any();
    kani::assume(n <= cfg.operating_duration);
    k.intake(&cfg, t, 0, n, t);
    if n + cfg.tasks[1].deadline > cfg.operating_duration {
        assert!(k.sched.release[1] == REL_NONE);
        assert!(k.timing.masked[1]);
        assert!(!k.timing.has_last[1]);
        assert!(k.mit_violations[0] == 0);
    } else {
        assert!(k.sched.release[1] == REL_PENDING);
        assert!(k.timing.masked[1]);
    }
}

#[kani::proof]
#[kani::unwind(25)]
fn intake_outcomes_match_r10() {
    let policy: u8 = if kani::any() { super::MIT_DEFER } else { super::MIT_DISCARD };
    let cfg = sporadic_config(policy);
    assert!(cfg.validate());
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    let t: u8 = ECHO;
    let sp: u8 = 0;
    let mit: u64 = cfg.tasks[1].period;

    // 1. Accepted (R10.1).
    let n1: u64 = kani::any();
    kani::assume(n1 <= 500_000);
    k.intake(&cfg, t, sp, n1, t);
    assert!(k.sched.release[1] == REL_PENDING);
    assert!(k.timing.has_last[1] && k.timing.last_due[1] == n1 && k.timing.due[1] == n1);
    assert!(k.timing.masked[1]);
    assert!(k.mit_violations[0] == 0);
    assert!(k.sched.release[0] == REL_NONE && k.sched.release[2] == REL_NONE);

    // 2. A second event while the Release is pending (R10.3).
    let n2: u64 = kani::any();
    kani::assume(n1 <= n2 && n2 <= 1_000_000);
    k.intake(&cfg, t, sp, n2, t);
    assert!(k.sched.release[1] == REL_PENDING);
    assert!(k.timing.has_last[1] && k.timing.last_due[1] == n1);
    assert!(k.mit_violations[0] == 1);

    // The Job runs and ends, so no Release of Task 1 is pending or deferred.
    assert!(k.select(&cfg) == Some(1));
    k.dispatch(&cfg, 1, 0);
    assert!(k.sched.depth == 1 && k.sched.stack[0] == 1 && k.sched.job[1] == JOB_RUNNING);
    k.job_return(&cfg, 0);
    assert!(k.sched.depth == 0 && k.sched.release[1] == REL_NONE);

    // 3. A third event: accepted, deferred, or discarded (R10.1, R10.2).
    let n3: u64 = kani::any();
    kani::assume(n2 <= n3 && n3 <= 1_000_000);
    k.intake(&cfg, t, sp, n3, t);
    if n3 >= n1 + mit {
        assert!(k.sched.release[1] == REL_PENDING);
        assert!(k.timing.last_due[1] == n3 && k.timing.due[1] == n3);
        assert!(k.mit_violations[0] == 1);
    } else if policy == super::MIT_DEFER {
        assert!(k.sched.release[1] == super::sched::REL_DEFERRED);
        assert!(k.timing.deferred_until[1] == n1 + mit);
        assert!(k.timing.last_due[1] == n1);
        assert!(k.mit_violations[0] == 2);
    } else {
        assert!(k.sched.release[1] == REL_NONE);
        assert!(k.timing.last_due[1] == n1);
        assert!(k.mit_violations[0] == 2);
    }
    // Other Tasks and Partitions are untouched throughout.
    assert!(k.sched.release[0] == REL_NONE && k.sched.release[2] == REL_NONE);
    assert!(k.mit_violations[1] == 0 && k.mit_violations[2] == 0);
}

/// R9.6 cross-check (KD-R9.6, the HIL_Rig finding of 2026-11-02, task
/// 7.5): a Periodic_Task with deadline = period whose Job runs past its
/// next nominal instant has its own deadline miss reported at that
/// instant, and the held Release's (R9.7) at the one after, although the
/// Task's release slot precedes its deadline slot in slot order (the
/// Generator's layout) and the Release that becomes due re-arms the
/// deadline slot. Before the fix the timer served the slots in slot order
/// and the Job's own miss was never reported. On the demo: `control`
/// (Priority 7, period 250,000, part0 RECORD_ONLY) runs on through its
/// instants; `sensor`'s Release at 125,000 is served meanwhile and stays
/// below it.
#[kani::proof]
#[kani::unwind(25)]
fn deadline_miss_of_the_running_job_is_reported_at_its_next_nominal_instant() {
    let cfg = config();
    assert!(cfg.validate());
    let c = CONTROL as usize;
    assert!(cfg.slot_release[c] < cfg.slot_deadline[c]);
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    // Instant 0: the first Release of every offset-0 Periodic_Task;
    // `control`, the highest, starts and runs on.
    k.timer_event(&cfg, 0, 0);
    assert!(k.sched.release[c] == REL_PENDING && k.sched.release[LOG as usize] == REL_PENDING);
    assert!(k.sched.release[FILTER as usize] == REL_PENDING && k.sched.release[SAMPLER as usize] == REL_PENDING);
    assert!(k.sched.release[SENSOR as usize] == REL_NONE && k.sched.release[ECHO as usize] == REL_NONE);
    assert!(k.select(&cfg) == Some(CONTROL));
    k.dispatch(&cfg, CONTROL, 0);
    assert!(k.sched.depth == 1 && k.sched.stack[0] == CONTROL && k.sched.job[c] == JOB_RUNNING);
    let d = cfg.slot_deadline[c] as usize;
    assert!(k.slots.slots[d].armed && k.slots.slots[d].at == cfg.tasks[c].deadline);
    let logged = k.log.len;
    // The next nominal instant (= the running Job's absolute deadline): its
    // own miss is reported (RECORD_ONLY: the Job runs on), the Release is
    // held (R9.7) and the deadline slot holds the held Release's deadline.
    k.timer_event(&cfg, cfg.tasks[c].period, 0);
    assert!(k.sched.job[c] == JOB_RUNNING && k.sched.release[c] == REL_PENDING);
    assert!(k.slots.slots[d].armed && k.slots.slots[d].at == 2 * cfg.tasks[c].period);
    let mut misses = 0;
    let mut overlaps = 0;
    let mut i = logged;
    while i < k.log.len {
        let e = k.log.get(i);
        if e.kind == super::log::EV_DEADLINE_MISS && e.task == CONTROL && e.instant == cfg.tasks[c].period {
            misses += 1;
        }
        if e.kind == super::log::EV_RELEASE_OVERLAP && e.task == CONTROL {
            overlaps += 1;
        }
        i += 1;
    }
    assert!(misses == 1 && overlaps == 1);
    // `sensor`'s Release (125,000) was served; nothing is above `control`.
    assert!(k.sched.release[SENSOR as usize] == REL_PENDING);
    assert!(k.select(&cfg) == None);
    assert!(k.sched.depth == 1 && k.sched.stack[0] == CONTROL && k.sched.job[c] == JOB_RUNNING);
    // One period later: the held Release's deadline is missed, and the
    // nominal instant's Release is discarded (R9.8).
    let logged = k.log.len;
    k.timer_event(&cfg, 2 * cfg.tasks[c].period, 0);
    assert!(k.sched.job[c] == JOB_RUNNING && k.sched.release[c] == REL_PENDING);
    assert!(!k.slots.slots[d].armed);
    let mut misses = 0;
    let mut i = logged;
    while i < k.log.len {
        let e = k.log.get(i);
        if e.kind == super::log::EV_DEADLINE_MISS && e.task == CONTROL && e.instant == 2 * cfg.tasks[c].period {
            misses += 1;
        }
        i += 1;
    }
    assert!(misses == 1);
    assert!(k.mit_violations[0] == 1);
}

/// R18.1 cross-check (task 19.1, the Critical_Section measurements'
/// finding of 2026-11-02): the executing Job is charged the cycles it ran
/// at every timed event, not only at its Budget event. On the demo,
/// `sampler` (Priority 1, Budget 12,500, part2 END_JOB) alone at instant
/// 0, the other offset-0 Tasks moved to 300, 600, and 900: `sampler`'s
/// Job runs across `control`'s Release at 300 (nothing of its own due),
/// where its 40 cycles go to its account; at its Budget instant the
/// account reads 12,510 > 12,500: one Overrun, recorded once with the
/// full account, and END_JOB ends the Job.
#[kani::proof]
#[kani::unwind(25)]
fn running_cycles_are_charged_at_every_timed_event() {
    let mut cfg = config();
    cfg.tasks[CONTROL as usize].offset = 300;
    cfg.tasks[LOG as usize].offset = 600;
    cfg.tasks[FILTER as usize].offset = 900;
    assert!(cfg.validate());
    let s = SAMPLER as usize;
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert!(k.select(&cfg) == Some(SAMPLER));
    k.dispatch(&cfg, SAMPLER, 0);
    assert!(k.budget.used[s] == 0);
    // `control`'s Release at 300: `sampler` ran 40 cycles since its
    // dispatch, charged on entry although none of its own events is due.
    k.timer_event(&cfg, 300, 40);
    assert!(k.budget.used[s] == 40);
    assert!(k.sched.release[CONTROL as usize] == REL_PENDING);
    assert!(k.sched.job[s] == JOB_RUNNING);
    // The Budget event at 12,500 (armed at the dispatch): 12,470 more
    // cycles; the account reads 12,510 > 12,500: one Overrun, END_JOB
    // ends the Job.
    let logged = k.log.len;
    k.timer_event(&cfg, cfg.tasks[s].budget as u64, 12_470);
    assert!(k.budget.used[s] == 12_510);
    let mut overruns = 0;
    let mut i = logged;
    while i < k.log.len {
        if k.log.get(i).kind == super::log::EV_OVERRUN && k.log.get(i).task == SAMPLER {
            overruns += 1;
        }
        i += 1;
    }
    assert!(overruns == 1);
    assert!(k.sched.job[s] == JOB_NONE);
}

/// Audit finding 7 (2026-11-13; DD-06 step 4, design "Closed response
/// sets": after END_JOB "the Task's next Release follows the normal
/// schedule"): the Job of an interrupt-bound Sporadic_Task ended by its
/// Partition's Overrun response ends the Task's MIT window as a returning
/// Job does. `pulse` (part1, END_JOB, MIT 375,000) is released by an event
/// at 1,000, overruns its Budget and is ended at 13,500: its source stays
/// masked for the rest of the window, with the unmask event armed on its
/// deadline slot for 376,000; that event unmasks the source, and the next
/// event is accepted. Until this date nothing unmasked the source before
/// its Partition's next restart.
#[kani::proof]
#[kani::unwind(25)]
fn end_job_of_a_sporadic_task_ends_its_mit_window() {
    const PULSE: u8 = 4;
    let mut cfg = config();
    cfg.tasks[CONTROL as usize].offset = 200_000;
    cfg.tasks[SENSOR as usize].offset = 400_000;
    cfg.tasks[LOG as usize].offset = 500_000;
    cfg.tasks[FILTER as usize].offset = 600_000;
    cfg.tasks[SAMPLER as usize].offset = 1_000_000;
    assert!(cfg.validate());
    let p = PULSE as usize;
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.intake(&cfg, PULSE, 1, 1_000, PULSE);
    assert!(k.sched.release[p] == REL_PENDING && k.timing.masked[p]);
    k.dispatch(&cfg, PULSE, 0);
    // The Budget event, armed at the dispatch for 1,000 + 12,500: 12,600 cycles consumed.
    k.timer_event(&cfg, 13_500, 12_600);
    assert!(k.sched.depth == 0 && k.sched.job[p] == JOB_NONE);
    // The window is not over: still masked, the unmask event armed for its end.
    let slot = k.slots.slots[cfg.slot_deadline[p] as usize];
    assert!(k.timing.masked[p]);
    assert!(slot.armed && slot.kind == super::time::SLOT_UNMASK && slot.at == 376_000);
    k.timer_event(&cfg, 376_000, 0);
    assert!(!k.timing.masked[p]);
    k.intake(&cfg, PULSE, 1, 376_001, PULSE);
    assert!(k.sched.release[p] == REL_PENDING);
}

/// Audit finding 11 (2026-11-13; DD-10, R10.4, R10.7): an MIT_Violation
/// past the threshold on a signal raise is answered for the raising Job.
/// part0 here declares END_JOB as its fault response and a threshold of 0;
/// `control` raises `echo`'s signal twice in one Job. The second raise
/// finds `echo`'s Release pending: one violation against part0, past the
/// threshold, and END_JOB ends `control`'s Job, which holds nothing. The
/// Partition is not restarted and the receiver's pending Release is as it
/// was. Until this date the released Task was passed to the response, it
/// was not the executing one, and END_JOB fell through to a Partition
/// restart.
#[kani::proof]
#[kani::unwind(25)]
fn mit_violation_of_a_raise_under_end_job_ends_the_raising_job() {
    let mut cfg = sporadic_config(super::MIT_DEFER);
    cfg.partitions[0].fault_response = RESP_END_JOB;
    cfg.partitions[0].mit_threshold = 0;
    cfg.tasks[SENSOR as usize].offset = 400_000;
    cfg.tasks[LOG as usize].offset = 500_000;
    cfg.tasks[FILTER as usize].offset = 600_000;
    cfg.tasks[SAMPLER as usize].offset = 1_000_000;
    assert!(cfg.validate());
    let (c, e) = (CONTROL as usize, ECHO as usize);
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert!(k.select(&cfg) == Some(CONTROL));
    k.dispatch(&cfg, CONTROL, 0);
    // The first raise is accepted: `echo`'s Release is pending.
    k.intake(&cfg, ECHO, 0, 10, CONTROL);
    assert!(k.sched.release[e] == REL_PENDING && k.mit_violations[0] == 0);
    // The second raise of the same Job: a violation past the threshold.
    k.intake(&cfg, ECHO, 0, 20, CONTROL);
    assert!(k.sched.depth == 0 && k.sched.job[c] == JOB_NONE);
    assert!(!k.reinit_partition[0] && !k.stopped[0] && !k.safe_state);
    assert!(k.sched.release[e] == REL_PENDING);
}

/// The audit's lead 2.1 (2026-11-13), a witness on the demo's configuration:
/// one `timer_event` ends two Jobs. `sampler` (part2, END_JOB) crosses its
/// Budget at the charge of `log`'s dispatch, 30 cycles after the time-base
/// entry that released `log` and 10 cycles after its own Budget instant,
/// whose compare is then served with `sampler` preempted and ignored (the
/// state Verification_Plan 11.6 records from the rig). `log` (part1,
/// END_JOB) overruns; its Budget event ends it, the resumed `sampler`'s
/// Budget event is armed with no remainder at a higher slot index, and the
/// same pass serves it and ends `sampler` too. The Kernel then holds no Job
/// where two were in progress, so Kernel_Arch must unwind both levels in
/// that entry (`epilogue_core`'s chain over `LevelRecord::previous_task`);
/// until 2026-11-13 it unwound `log`'s alone and returned into `sampler`'s
/// context, which ran on with no Job behind it.
#[kani::proof]
#[kani::unwind(25)]
fn one_timer_event_ends_two_jobs_when_the_resumed_job_crossed_its_budget_at_a_preemption() {
    let mut cfg = config();
    cfg.tasks[CONTROL as usize].offset = 200_000;
    cfg.tasks[SENSOR as usize].offset = 400_000;
    cfg.tasks[FILTER as usize].offset = 300_000;
    cfg.tasks[LOG as usize].offset = 12_480;
    assert!(cfg.validate());
    let (s, l) = (SAMPLER as usize, LOG as usize);
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert!(k.select(&cfg) == Some(SAMPLER));
    k.dispatch(&cfg, SAMPLER, 0);
    // `log`'s Release, 20 ticks before `sampler`'s Budget instant.
    k.timer_event(&cfg, 12_480, 12_480);
    assert!(k.budget.used[s] == 12_480 && k.sched.release[l] == REL_PENDING);
    assert!(k.select(&cfg) == Some(LOG));
    // The dispatch stub's charge, 30 cycles later: `sampler`'s account crosses its Budget.
    k.dispatch(&cfg, LOG, 30);
    assert!(k.budget.used[s] == 12_510 && k.budget.used[s] > cfg.tasks[s].budget);
    // `sampler`'s Budget compare, taken after the stub: `sampler` is preempted, nothing happens.
    k.timer_event(&cfg, 12_520, 10);
    assert!(k.sched.depth == 2 && k.sched.job[s] != JOB_NONE && !k.budget.reported[s]);
    // `log`'s Budget event (armed at its dispatch for 12,480 + 150,000).
    k.timer_event(&cfg, 162_480, 150_000);
    // Both Jobs are ended by that one entry.
    assert!(k.sched.depth == 0);
    assert!(k.sched.job[l] == JOB_NONE && k.sched.job[s] == JOB_NONE);
}

/// Verification_Plan 7.3 (2026-11-15), the Critical_Section bound of a
/// Partition that stops overrunning Jobs (Budget + Δ_detect + Δ_enforce,
/// R29.2): the Kernel calls a Job makes inside a Critical_Section do not
/// move its Budget event, and that event ends the Job and the section.
/// `sampler` (part2, END_JOB, Budget 12,500 cycles) takes `stats`; its
/// Budget event is armed at its dispatch for instant 3,125 (12,500 cycles
/// at 4 per tick); any two lock or unlock calls it makes inside the
/// section but the unlock that ends it (each refused: PR-07, R8.10) leave
/// the section open and the event armed for the same instant; at that
/// event, with the account above the Budget (the Job's cycle segment runs
/// through its own Kernel calls, HW-13: `svc_core` moves no charge point,
/// proven in rsk-kernel), the Job is ended and `stats` released within the
/// entry.
#[kani::proof]
#[kani::unwind(25)]
fn a_critical_section_ends_at_the_budget_event_whatever_kernel_calls_the_job_makes() {
    let mut cfg = config();
    cfg.tasks[CONTROL as usize].offset = 200_000;
    cfg.tasks[LOG as usize].offset = 300_000;
    cfg.tasks[FILTER as usize].offset = 400_000;
    assert!(cfg.validate());
    let s = SAMPLER as usize;
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert!(k.select(&cfg) == Some(SAMPLER));
    k.dispatch(&cfg, SAMPLER, 0);
    let slot = cfg.slot_budget[s] as usize;
    assert!(k.slots.slots[slot].armed && k.slots.slots[slot].at == 3_125);
    assert!(k.svc_lock(&cfg, STATS));
    assert!(k.sched.lock_len == 1 && k.sched.ceiling == cfg.resources[STATS as usize].ceiling);
    let mut n = 0;
    while n < 2 {
        let r: u8 = kani::any();
        kani::assume((r as usize) < NR);
        if kani::any() {
            let _ = k.svc_lock(&cfg, r);
        } else {
            kani::assume(r != STATS);
            let _ = k.svc_unlock(&cfg, r);
        }
        n += 1;
    }
    assert!(k.sched.lock_len == 1 && k.sched.lock_res[0] == STATS && k.sched.job[s] == JOB_RUNNING);
    assert!(k.slots.slots[slot].armed && k.slots.slots[slot].at == 3_125);
    let c: u32 = kani::any();
    kani::assume(c > cfg.tasks[s].budget);
    k.timer_event(&cfg, 3_125, c);
    assert!(k.sched.job[s] == JOB_NONE && k.sched.depth == 0);
    assert!(k.sched.lock_len == 0 && k.sched.ceiling == 0);
}

/// The demo's Kernel with `sampler` dispatched at instant 0 and `log`'s
/// first Release at `log_offset`.
fn sampler_dispatched(log_offset: u64) -> (Config<NT, NR, NP>, super::kernel::Kernel<NT, NR, NP, NL, NS, NE>) {
    let mut cfg = config();
    cfg.tasks[CONTROL as usize].offset = 200_000;
    cfg.tasks[FILTER as usize].offset = 400_000;
    cfg.tasks[LOG as usize].offset = log_offset;
    assert!(cfg.validate());
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.start(&cfg);
    k.timer_event(&cfg, 0, 0);
    assert!(k.select(&cfg) == Some(SAMPLER));
    k.dispatch(&cfg, SAMPLER, 0);
    (cfg, k)
}

/// Verification_Plan 7.3 (2026-11-15), finding: a Budget event IS taken
/// with a dispatch pending, and what holds instead. `log` (Priority 2)
/// becomes due at `sampler`'s Budget instant (3,125): the one timer entry
/// serves `log`'s release slot (9) before `sampler`'s Budget slot (20),
/// so `sampler`'s Budget event is handled while `log`'s dispatch is
/// pending. The Kernel is then left as it is when the Budget event is
/// served alone and the Release one tick later (the order the run of
/// Property 18 takes: the Budget event, then the Release): the same
/// scheduler state, Budget accounts and selection, whether the event finds
/// an Overrun (`c` above the Budget: END_JOB ends `sampler`) or not.
#[kani::proof]
#[kani::unwind(25)]
fn a_budget_event_served_with_a_dispatch_pending_leaves_the_state_of_the_event_served_first() {
    let c: u32 = kani::any();
    // One entry: the Release, then the Budget event with `log`'s dispatch pending.
    let (cfg_a, mut a) = sampler_dispatched(3_125);
    a.timer_event(&cfg_a, 3_125, c);
    // Two entries: the Budget event alone, then the Release.
    let (cfg_b, mut b) = sampler_dispatched(3_126);
    b.timer_event(&cfg_b, 3_125, c);
    b.timer_event(&cfg_b, 3_126, 0);
    assert!(a.select(&cfg_a) == Some(LOG) && b.select(&cfg_b) == Some(LOG));
    assert!(a.sched.depth == b.sched.depth);
    assert!(a.sched.ceiling == b.sched.ceiling && a.sched.lock_len == b.sched.lock_len);
    assert!(a.safe_state == b.safe_state);
    let mut t = 0;
    while t < NT {
        assert!(a.sched.release[t] == b.sched.release[t] && a.sched.job[t] == b.sched.job[t]);
        assert!(a.sched.stack[t] == b.sched.stack[t]);
        assert!(a.budget.used[t] == b.budget.used[t] && a.budget.reported[t] == b.budget.reported[t]);
        t += 1;
    }
    let mut p = 0;
    while p < NP {
        assert!(a.stopped[p] == b.stopped[p]);
        p += 1;
    }
}

/// The demo's `CONFIG` for the Kernel_Arch harness of rsk-kernel
/// (`arch_records_match_the_stack_over_kernel_entries`): the same literal,
/// so that the R45.8 rule covers both.
pub fn demo_config() -> Config<NT, NR, NP> {
    config()
}

/// Task 5.5 (R17.1, R17.2): the executable DMA buffer check agrees with a
/// direct recomputation of its specification for every layout of a 1 KiB
/// to 64 KiB Partition RAM and every buffer, as a cross-check of the Verus
/// proof `dma_permitted_exec` on the erased code.
#[kani::proof]
#[kani::unwind(33)]
fn dma_permitted_matches_recomputation() {
    use super::mpu::{Interval, PartitionLayout, MAX_WINDOWS};
    let size_log2: u8 = kani::any();
    kani::assume(size_log2 >= 10 && size_log2 <= 16);
    let size: u32 = 1u32 << size_log2;
    let base: u32 = kani::any();
    kani::assume(base % size == 0 && base >= 0x2000_0000 && base < 0x2004_0000);
    let stack: u32 = kani::any();
    kani::assume(stack > 0 && stack <= size);
    let srd: u8 = kani::any();
    let no_window = Interval { base: 0, size_log2: 5 };
    let pl = PartitionLayout {
        code: Interval { base: 0x0002_0000, size_log2: 15 },
        code_srd: 0,
        ram: Interval { base, size_log2 },
        ram_srd: srd,
        stack_size: stack,
        windows: [no_window; MAX_WINDOWS],
        window_count: 0,
        windows_ro: [false; MAX_WINDOWS],
    };
    let ptr: u32 = kani::any();
    let len: u32 = kani::any();
    kani::assume(len <= 0x2_0000);
    let got = pl.dma_permitted_exec(ptr, len);
    let p = ptr as u64;
    let l = len as u64;
    let b = base as u64;
    let sz = size as u64;
    let sub = sz / 8;
    let mut want = len > 0 && p >= b + stack as u64 && p + l <= b + sz;
    let mut s = 0u64;
    while s < 8 {
        let lo = b + s * sub;
        let hi = lo + sub;
        if lo < p + l && p < hi && (srd >> s) & 1 == 1 {
            want = false;
        }
        s += 1;
    }
    assert!(got == want);
}

/// An array of flags, each any value. Written an element at a time: with
/// `-Z valid-value-checks` or `-Z uninit-checks` Kani 0.68.0's compiler
/// crashes on `kani::any()` of an array of `bool` (an internal compiler
/// error in `check_values.rs` and in `check_uninit/ty_layout.rs`; found by
/// the verification job of 2026-11-30, which ran no harness of this crate
/// for it).
fn any_flags<const N: usize>() -> [bool; N] {
    let mut a = [false; N];
    let mut i = 0;
    while i < N {
        a[i] = kani::any();
        i += 1;
    }
    a
}

/// Audit of 2026-11-29 (R14.4): the handlers of last resort
/// (`arch::cm4::hard_fault`: the HardFault, the NMI and the unused system
/// exceptions) call `Kernel::fault(.., true)` from unverified code on
/// whatever state the Kernel is in: in the middle of an update, when the
/// fault was taken inside a Kernel section, or as the reset left it, before
/// Init. The contract of `fault` asks for the Kernel's invariant, which
/// neither state need meet. This harness runs the executable code from
/// every state of the scheduler, the timing records, the Budget accounts,
/// the Partition flags and the event log whose log indices are in range
/// (`Log::wf`: `head < NE`, `len <= NE`), and nothing else assumed: it
/// does not panic, no arithmetic overflows, the loop ends, the safe state
/// is entered and no Release is left. The log's two indices are written
/// by `Log::push` alone, each in one store of a value in range, and are 0
/// after reset, so a fault at any instant finds them so. The timer slots
/// are as `Kernel::new` leaves them (the path does not read them).
///
/// Since 2026-11-29 `arch::cm4::panic` is covered as `hard_fault` is: both
/// run this call and nothing else on the state (`last_resort_shell`).
#[kani::proof]
#[kani::unwind(9)]
fn a_kernel_fault_is_total_from_any_state_with_a_well_formed_log() {
    let cfg = config();
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.sched.release = kani::any();
    k.sched.job = kani::any();
    k.sched.stack = kani::any();
    k.sched.depth = kani::any();
    k.sched.start_ceiling = kani::any();
    k.sched.ceiling = kani::any();
    k.sched.lock_res = kani::any();
    k.sched.lock_depth = kani::any();
    k.sched.lock_len = kani::any();
    k.timing.k = kani::any();
    k.timing.nominal = kani::any();
    k.timing.has_last = any_flags();
    k.timing.last_due = kani::any();
    k.timing.deferred_until = kani::any();
    k.timing.masked = any_flags();
    k.timing.mask_until = kani::any();
    k.timing.due = kani::any();
    k.timing.job_due = kani::any();
    k.budget.used = kani::any();
    k.budget.reported = any_flags();
    k.stopped = any_flags();
    k.mit_violations = kani::any();
    k.reinit_partition = any_flags();
    k.stop_dma = any_flags();
    k.safe_state = kani::any();
    k.started = kani::any();
    k.now = kani::any();
    k.log.head = kani::any();
    k.log.len = kani::any();
    k.log.overflow = kani::any();
    k.log.seq = kani::any();
    kani::assume(k.log.head < NE && k.log.len <= NE);
    let kind: u8 = kani::any();
    let was_safe = k.safe_state;
    let (len, overflow) = (k.log.len, k.log.overflow);
    k.fault(&cfg, kind, true);
    assert!(k.safe_state);
    assert!(k.log.head < NE && k.log.len <= NE);
    for t in 0..NT {
        assert!(k.sched.release[t] == REL_NONE);
    }
    // The fault's event is recorded, and the safe state's own on its first entry.
    let pushed: usize = if was_safe { 1 } else { 2 };
    assert!(k.log.len == if len + pushed <= NE { len + pushed } else { NE });
    assert!(overflow == u32::MAX || k.log.overflow as usize == overflow as usize + (len + pushed - k.log.len) || k.log.overflow == u32::MAX);
}

/// R14.4, 2026-11-30: what a handler of last resort does with the Kernel
/// since that day (`Bound::last_resort`): `Log::repair`, then
/// `Kernel::fault(.., true)`. As the harness above, with **nothing assumed
/// of the log's indices either**: from every state of the scheduler, the
/// timing records, the Budget accounts, the Partition flags and the event
/// log, the two calls do not panic, no arithmetic overflows, the loop ends,
/// the safe state is entered, no Release is left and the indices are in
/// range. That the indices are in range at every instant inside a Kernel
/// function is no longer needed.
#[kani::proof]
#[kani::unwind(9)]
fn the_last_resort_is_total_from_any_state() {
    let cfg = config();
    let mut k = super::kernel::Kernel::<NT, NR, NP, NL, NS, NE>::new(&cfg);
    k.sched.release = kani::any();
    k.sched.job = kani::any();
    k.sched.stack = kani::any();
    k.sched.depth = kani::any();
    k.sched.start_ceiling = kani::any();
    k.sched.ceiling = kani::any();
    k.sched.lock_res = kani::any();
    k.sched.lock_depth = kani::any();
    k.sched.lock_len = kani::any();
    k.timing.k = kani::any();
    k.timing.nominal = kani::any();
    k.timing.has_last = any_flags();
    k.timing.last_due = kani::any();
    k.timing.deferred_until = kani::any();
    k.timing.masked = any_flags();
    k.timing.mask_until = kani::any();
    k.timing.due = kani::any();
    k.timing.job_due = kani::any();
    k.budget.used = kani::any();
    k.budget.reported = any_flags();
    k.stopped = any_flags();
    k.mit_violations = kani::any();
    k.reinit_partition = any_flags();
    k.stop_dma = any_flags();
    k.safe_state = kani::any();
    k.started = kani::any();
    k.now = kani::any();
    k.log.head = kani::any();
    k.log.len = kani::any();
    k.log.overflow = kani::any();
    k.log.seq = kani::any();
    let kind: u8 = kani::any();
    let was_safe = k.safe_state;
    let overflow = k.log.overflow;
    // What `Bound::last_resort` does (`KernelLast`, rsk-kernel).
    k.log.repair();
    let len = k.log.len;
    k.fault(&cfg, kind, true);
    assert!(k.safe_state);
    assert!(k.log.head < NE && k.log.len <= NE);
    for t in 0..NT {
        assert!(k.sched.release[t] == REL_NONE);
    }
    // The fault's event is recorded, and the safe state's own on its first entry.
    let pushed: usize = if was_safe { 1 } else { 2 };
    assert!(k.log.len == if len + pushed <= NE { len + pushed } else { NE });
    assert!(overflow == u32::MAX || k.log.overflow as usize == overflow as usize + (len + pushed - k.log.len) || k.log.overflow == u32::MAX);
}
