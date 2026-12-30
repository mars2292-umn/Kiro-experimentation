//! The composed Kernel state machine: the five entry points of the design
//! (dispatch stub entry and exit, SVC, timer event, peripheral intake, and
//! fault) over the verified components, plus the Health_Monitor's closed
//! response sets (DD-10; R9, R10, R14, R18).
//!
//! Every entry point requires and re-establishes `inv`: the invariants of
//! the scheduler (`Sched::inv`), the timing state (`Timing::inv`), and the
//! log, together with the slot-table validity of the configuration.
//!
//! The entry points also state their behaviour, lifted from the component
//! specifications: `dispatch`, `job_return`, `svc_lock`, `svc_unlock`, and
//! `select` carry the postconditions of `Sched::start`, `finish_top`,
//! `lock`, `unlock`, and `select`, with the Budget attribution of
//! Property 10 and the Budget and deadline events they arm or disarm;
//! `fault` states the safe state for a Kernel fault and, through
//! `response_applied`, the effect of each closed response on the faulting
//! Partition (R14.5) and that every response but SAFE_STATE leaves every
//! other Partition unchanged (R14.9, `others_unchanged`); `start`,
//! `enter_safe_state`, and the guards of `intake` and `timer_event` state
//! what they leave untouched.
//!
//! Property 8 (MIT enforcement). `inv` requires that a deferred Release
//! belongs to a Sporadic_Task under the deferral policy and becomes due
//! exactly one MIT after the previous accepted Release (R10.2). `intake`
//! states each outcome of R10.1 to R10.3: accepted (`accepted`), deferred
//! (`deferred`), or discarded, the last two with one MIT_Violation against
//! the source Partition (`violation_applied`, R10.7): below the threshold
//! the violation is counted and nothing else changes, so a discarded
//! event leaves the existing Release unchanged; past it the Partition's
//! fault response applies (R10.4). `periodic_release` states R9.8 the same
//! way, and `deferred_release` the deferred Release becoming due. Every
//! entry point preserves `mit_spaced`: the previous accepted due instant
//! of a Sporadic_Task is never forgotten and only moves at least one MIT
//! later, and only an accepted Release moves it, to its own due instant.
//! That two accepted Releases never become due less than one MIT apart
//! follows by induction over a run of entry points, and is one theorem
//! over the ghost history (`history::lemma_mit_spacing_over_run`, task
//! 4.14; this text said "is open" until 2026-12-22).
//!
//! The ghost history (task 4.11). `history` records every scheduling
//! transition as a `Step` (`super::history`): dispatch, Job end, lock,
//! unlock, Release due, kill. `inv` carries `history_wf`; every entry
//! point extends the history (`history_extends`) and records exactly its
//! own transitions. The field is ghost: a Flight_Build carries nothing.
//!
//! Property 7's link (task 4.5 follow-up, 2026-11-05). `inv` carries
//! `release_slots_consistent`: every armed slot of kind `SLOT_RELEASE` is
//! the release slot of the Periodic_Task it names, armed at that Task's
//! current nominal instant, so the timer's Releases are the Tasks' own,
//! one slot each. `timer_event` then states what it does for every
//! Periodic_Task: one whose nominal instant is due at the entry
//! (`periodic_due_at`) has its Release served (`periodic_release_served`:
//! a Release step at the nominal instant joined the history, R9.1 and
//! R9.2, unless the Job could not complete within the operating duration,
//! R9.9, or the instant was discarded against a pending Release with the
//! MIT_Violation counted, R9.8, or a response of the same entry stopped
//! or restarted the Partition or entered the safe state; and the next
//! nominal instant O + (k + 1)T is armed, or none past the duration,
//! R9.3 and R9.5), and every other Periodic_Task's release slot, nominal
//! instant, and absent Release are as they were (`periodic_kept`). The
//! served slots compose through `periodic_env` (what every served event
//! keeps: the other Tasks' release state, the flags only setting, the
//! counts only rising but for a re-initialization, the instant) and the
//! lemmas `lemma_kept_trans`, `lemma_periodic_served_trans`, and
//! `lemma_periodic_served_rebase` over the two loops of `timer_event`.
//!
//! Property 9 (task 4.6 follow-up, 2026-11-05; R19.1). Every event that
//! reaches `intake` is recorded as an `ST_INTAKE` step, effective when
//! the source was unmasked at entry (the hardware delivers from an
//! enabled vector only; a Release_Signal raise or a stale event from a
//! masked source is recorded as such and never counts). Every outcome of
//! an intake, acceptance, deferral, discard, or the R9.9 refusal, masks
//! the source for one MIT from the event (`Timing::mask_until`), and the
//! mask is lifted only once that instant has passed (`end_mit_window` at
//! the Job's end, or the unmask slot). `inv` carries `intakes_linked`:
//! every effective intake is either one MIT old or still covered by its
//! source's mask; `record` turns it into `intakes_spaced` of the history,
//! and `history::lemma_intake_count_bound` reads the count back: between
//! two effective intakes of a source with `n` effective intakes between
//! them, at least `(n - 1)` MITs elapse, so a half-open window of length
//! `T` holds at most `ceil(T / MIT)` entries of that source, each one
//! `Delta_irq` (R19.1). The hardware half, that the NVIC delivers an
//! intake only from an enabled vector and that `apply_core` enables a
//! source's vector exactly when it is unmasked and its Partition not
//! stopped, is Kernel_Arch (Verification_Plan section 4, A13).
//!
//! R10.4 over the run (2026-11-05). Every MIT_Violation is recorded as an
//! `ST_VIOLATION` step against the Partition it is attributed to, and
//! every RESTART_PARTITION as an `ST_RESTART` step of that Partition;
//! `inv` carries `violations_linked`: each Partition's count is the
//! saturated number of its violation steps since instant 0 or its last
//! restart step (`history::violations_since_restart`), and
//! `mit_violation` applies the response exactly when that count, the new
//! violation included, exceeds the threshold (`lemma_r10_4_count`). The
//! windowed form of the count is ORQ-26, a Phase 3 decision.
//!
//! Not stated here: nothing further of Properties 7 to 9 or R10.4 at the
//! logic level. The responses that `timer_event` and `intake` apply
//! (deadline miss, Overrun, MIT_Violation threshold) go through
//! `apply_response` and so satisfy R14.9 relative to the state in which
//! each is applied.
//! Kernel_Arch calls these functions with PRIMASK held or at the Kernel
//! level (DD-02), reads the resulting state (System_Ceiling, next compare
//! instant, source masks, Partition flags), and applies it to the hardware.
//!
//! Hardware actions that the logic cannot perform are recorded as flags
//! for Kernel_Arch: `reinit_partition` (RESTART_PARTITION: stop EasyDMA,
//! re-initialize the Partition image, re-run its Init), `stop_dma`, and
//! `safe_state` (apply the declared system safe state, stop every
//! Release).
#![forbid(unsafe_code)]

use vstd::prelude::*;

use super::budget::Budget;
use super::log::{Event, Log, EV_BOOT_CHECK, EV_BUSFAULT, EV_DEBUGGER, EV_MEMMANAGE, EV_PANIC, EV_USAGEFAULT, EV_WATCHDOG_RESET, EV_DEADLINE_MISS, EV_END_JOB, EV_MIT_VIOLATION, EV_OPERATING_END,
    EV_OVERRUN, EV_PARTITION_RESTART, EV_PARTITION_STOP, EV_RELEASE_OVERLAP, EV_RESOURCE_RELEASED, EV_SAFE_STATE,
    EV_API_MISUSE};
// Spec and proof items of `history` are named by path: ghost erasure removes them from the stable build.
use super::history::{Step, ST_DISPATCH, ST_END, ST_INTAKE, ST_KILL, ST_LOCK, ST_RELEASE, ST_RESTART, ST_UNLOCK, ST_VIOLATION};
use super::sched::{Sched, JOB_KILLED, JOB_NONE, JOB_RUNNING, REL_DEFERRED, REL_NONE, REL_PENDING};
use super::time::{Slots, Timing, INTAKE_ACCEPT, INTAKE_DEFER, SLOT_BUDGET, SLOT_DEADLINE, SLOT_DEFER, SLOT_END, SLOT_UNMASK,
    SLOT_HOUSEKEEPING, SLOT_RELEASE};
use super::{Config, KIND_PERIODIC, KIND_SPORADIC, MIT_DEFER, NO_SLOT, RESP_END_JOB, RESP_RECORD_AND_CONTINUE,
    RESP_RECORD_ONLY, RESP_RESTART_PARTITION, RESP_SAFE_STATE, RESP_STOP_PARTITION};

verus! {

/// PR identifier bits for log entries (R3.9).
pub const PRS_RELEASE: u64 = 1u64 << 12; // PR-12
pub const PRS_BUDGET: u64 = 1u64 << 27; // PR-27 (declared Budget)
pub const PRS_PANIC: u64 = 1u64 << 19; // PR-19
/// PR-22: privileged state and the Private Peripheral Bus (BusFault, UsageFault).
pub const PRS_PRIVILEGE: u64 = 1u64 << 22;
/// PR-29 with PR-22: memory and peripheral ownership (MemManage).
pub const PRS_OWNERSHIP: u64 = (1u64 << 29) | (1u64 << 22);

/// PR-29 alone: an EasyDMA request outside the requesting Partition's
/// memory (R17.1), refused by the Kernel's check and not by the MPU.
pub const PRS_DMA: u64 = 1u64 << 29;

/// R3.9, R14.6: the restriction identifiers a fault event concerns, by the
/// detecting mechanism: a panic is PR-19; a BusFault or UsageFault is a
/// privilege or PPB violation (PR-22); a MemManage fault or a stack
/// violation is an ownership violation (PR-29, through the MPU view of
/// PR-22); a refused EasyDMA request is PR-29; a HardFault may be any of
/// the three.
///
/// Audit of 2026-12-20 (low): every other kind a fault is raised with (an
/// API misuse, a rejected message, an interrupt on an unbound line, and
/// any kind not named here) concerns no restriction that the Profile
/// enforces at run time, and carries no identifier. Until 2026-12-22 the
/// last branch was the HardFault's for every kind not named, so those
/// events were logged with PR-19, PR-22 and PR-29. (The `EV_API_MISUSE`
/// events of `svc_lock`, `svc_unlock` and `job_return` are pushed there
/// with PR-07, the Resource rule they concern; an API misuse raised as a
/// fault is of an Endpoint or a signal call, which no restriction with a
/// run-time category names.) Looked at again on 2026-12-22: PR-07 is
/// the rule of the lock operations on Resources and lists no run-time
/// category itself, so R3.9 asks for it on neither path; the lock path
/// records it under R14.6 as the restriction concerned, and the faults
/// raised here (a signal the Task may not raise, an Endpoint operation
/// outside the Task's role, a rejection report not permitted) concern no
/// Resource. PR-07 on them would name the wrong rule.
pub fn fault_prs(kind: u8) -> u64 {
    if kind == EV_PANIC {
        PRS_PANIC
    } else if kind == EV_BUSFAULT || kind == EV_USAGEFAULT {
        PRS_PRIVILEGE
    } else if kind == EV_MEMMANAGE || kind == super::log::EV_STACK_VIOLATION {
        PRS_OWNERSHIP
    } else if kind == super::log::EV_DMA_REJECTED {
        PRS_DMA
    } else if kind == super::log::EV_HARDFAULT {
        PRS_PANIC | PRS_OWNERSHIP
    } else {
        0
    }
}

/// CPU cycles per time-base tick (PAR-08, DD-05): 64 MHz over 16 MHz on the
/// nRF52840. On the QEMU mps2-an386 board the timer runs at the CPU clock
/// (feature `board-qemu-mps2`, since 2026-11-30; until then the value was 4
/// there too and a Budget event was armed at a quarter of the Budget left).
#[cfg(not(feature = "board-qemu-mps2"))]
pub const CYCLES_PER_TICK: u64 = 4;
#[cfg(feature = "board-qemu-mps2")]
pub const CYCLES_PER_TICK: u64 = 1;

/// Ticks between housekeeping events (watchdog feed, DD "Watchdog").
pub const HOUSEKEEPING_PERIOD: u64 = 16_000_000 / 8;

pub struct Kernel<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize> {
    pub sched: Sched<NT, NR, NL>,
    pub timing: Timing<NT>,
    pub slots: Slots<NS>,
    pub budget: Budget<NT>,
    pub log: Log<NE>,
    pub stopped: [bool; NP],
    pub mit_violations: [u32; NP],
    /// Set by RESTART_PARTITION until Kernel_Arch has re-initialized the Partition.
    pub reinit_partition: [bool; NP],
    /// Set by a stop or restart until Kernel_Arch has stopped the Partition's EasyDMA transfers (R17.6).
    pub stop_dma: [bool; NP],
    /// The system safe state has been entered: no Release becomes effective (R9.9, R14.4).
    pub safe_state: bool,
    /// Releases enabled: Init and the checks of Requirement 12 are complete (PR-34).
    pub started: bool,
    /// The last observed time-base instant.
    pub now: u64,
    /// The ghost history of scheduling transitions (task 4.11).
    pub history: Ghost<Seq<Step>>,
}

impl<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize>
    Kernel<NT, NR, NP, NL, NS, NE>
{
    pub open spec fn inv(&self, cfg: &Config<NT, NR, NP>) -> bool {
        &&& self.inv_unrecorded(cfg)
        // The link from the last recorded lock snapshot to the scheduler
        // (task 4.13): every lock change is recorded by the entry point
        // that makes it.
        &&& self.locks_match()
        // The last recorded top is the executing Task (task 4.12).
        &&& self.top_match()
        // The link from the Release steps to the MIT state (task 4.14):
        // every accepted Release of a Sporadic_Task is recorded, due at
        // the instant `Timing::last_due` then holds. A function of the
        // fields it reads, and opaque, so that it carries over any change
        // to the other fields without a proof step.
        &&& Self::releases_linked(self.history@, self.timing.has_last, self.timing.last_due, cfg)
        // R10.4 over the run (2026-11-05): each Partition's MIT_Violation
        // count is the number of violation steps attributed to it since
        // instant 0 or its last restart step, saturating.
        &&& self.violations_linked()
    }

    /// A count saturating at `u32::MAX`.
    pub open spec fn saturated(c: int) -> int {
        if c > u32::MAX as int { u32::MAX as int } else { c }
    }

    /// R10.4's link (2026-11-05): the MIT_Violation count of every
    /// Partition is the saturated number of violation steps attributed to
    /// it since instant 0 or its last restart step in the history.
    pub open spec fn violations_linked(&self) -> bool {
        forall|p: int| 0 <= p < NP ==> #[trigger] self.mit_violations[p] as int
            == Self::saturated(super::history::violations_since_restart(self.history@, p))
    }

    /// R10.4 as `mit_violation` applies it: the response applies exactly
    /// when the saturated count of violations attributed to `sp` since
    /// instant 0 or its last restart, this one included, exceeds the
    /// Partition's threshold (`violation_applied` with the link).
    pub proof fn lemma_r10_4_count(old: &Self, cfg: &Config<NT, NR, NP>, sp: int)
        requires old.inv(cfg), 0 <= sp < NP,
        ensures Self::incremented(old.mit_violations[sp]) as int
            == Self::saturated(super::history::violations_since_restart(old.history@, sp) + 1),
    {
        super::history::lemma_violations_nonneg(old.history@, sp);
    }

    /// Whether step `k` of the history is a Release step of Task `u`.
    pub open spec fn release_step(&self, k: int, u: int) -> bool {
        Self::release_step_in(self.history@, k, u)
    }

    pub open spec fn release_step_in(h: Seq<Step>, k: int, u: int) -> bool {
        0 <= k < h.len() && h[k].kind == ST_RELEASE && h[k].task == u
    }

    /// For a Sporadic_Task `u`: every recorded Release is due no later
    /// than the previous accepted due instant, which exists once any was
    /// recorded and is the due instant of one of them (the last).
    pub open spec fn release_match_in(h: Seq<Step>, has_last: [bool; NT], last_due: [u64; NT], cfg: &Config<NT, NR, NP>, u: int) -> bool {
        cfg.tasks[u].kind == KIND_SPORADIC ==> {
            &&& forall|k: int| #[trigger] Self::release_step_in(h, k, u) ==> has_last[u] && h[k].arg <= last_due[u] as int
            &&& has_last[u] ==> exists|k: int| #[trigger] Self::release_step_in(h, k, u) && h[k].arg == last_due[u] as int
        }
    }

    pub open spec fn release_match(&self, cfg: &Config<NT, NR, NP>, u: int) -> bool {
        Self::release_match_in(self.history@, self.timing.has_last, self.timing.last_due, cfg, u)
    }

    #[verifier::opaque]
    pub open spec fn releases_linked(h: Seq<Step>, has_last: [bool; NT], last_due: [u64; NT], cfg: &Config<NT, NR, NP>) -> bool {
        forall|u: int| 0 <= u < NT ==> #[trigger] Self::release_match_in(h, has_last, last_due, cfg, u)
    }

    /// `inv` opens the link for every Task.
    pub proof fn lemma_releases_linked(&self, cfg: &Config<NT, NR, NP>)
        requires self.inv(cfg),
        ensures forall|u: int| 0 <= u < NT ==> #[trigger] self.release_match(cfg, u),
    {
        reveal(Kernel::releases_linked);
    }

    /// `release_match` for every Task but `except` (-1 for none) carried
    /// from a state `before` with the same history and the same MIT state
    /// of those Tasks: the proof obligation of `record` for the Tasks a
    /// step does not concern.
    pub proof fn lemma_release_match_kept(&self, before: &Self, cfg: &Config<NT, NR, NP>, except: int)
        requires before.inv(cfg), self.history@ == before.history@,
            forall|u: int| 0 <= u < NT && u != except ==> self.timing.has_last[u] == before.timing.has_last[u]
                && self.timing.last_due[u] == before.timing.last_due[u],
        ensures forall|u: int| 0 <= u < NT && u != except ==> #[trigger] self.release_match(cfg, u),
    {
        before.lemma_releases_linked(cfg);
        assert forall|u: int| 0 <= u < NT && u != except implies #[trigger] self.release_match(cfg, u) by {
            assert(before.release_match(cfg, u));
            let h = before.history@;
            if cfg.tasks[u].kind == KIND_SPORADIC {
                assert forall|k: int| #[trigger] Self::release_step_in(h, k, u)
                    implies self.timing.has_last[u] && h[k].arg <= self.timing.last_due[u] as int by {
                    assert(before.timing.has_last[u] && h[k].arg <= before.timing.last_due[u] as int);
                }
                if self.timing.has_last[u] {
                    let k = choose|k: int| #[trigger] Self::release_step_in(h, k, u) && h[k].arg == before.timing.last_due[u] as int;
                    assert(Self::release_step_in(h, k, u) && h[k].arg == self.timing.last_due[u] as int);
                }
            }
        }
    }

    /// A Release of Sporadic_Task `t` due at `arg`, at least one MIT after
    /// the previous accepted due instant of `before` (the acceptance rule
    /// of `Timing::accept`, or the deferral clause of `inv`), is at least
    /// one MIT after every Release step of `t` recorded so far.
    pub proof fn lemma_release_spaced(&self, before: &Self, cfg: &Config<NT, NR, NP>, t: int, arg: int)
        requires before.inv(cfg), self.history@ == before.history@, 0 <= t < NT, cfg.tasks[t].kind == KIND_SPORADIC,
            before.timing.has_last[t] ==> arg >= before.timing.last_due[t] as int + cfg.tasks[t].period as int,
        ensures forall|k: int| 0 <= k < self.history@.len() && #[trigger] self.history@[k].kind == ST_RELEASE && self.history@[k].task == t
            ==> self.history@[k].arg + cfg.tasks[t].period as int <= arg,
    {
        before.lemma_releases_linked(cfg);
        assert(before.release_match(cfg, t));
        let h = before.history@;
        assert forall|k: int| 0 <= k < h.len() && #[trigger] h[k].kind == ST_RELEASE && h[k].task == t
            implies h[k].arg + cfg.tasks[t].period as int <= arg by {
            assert(Self::release_step_in(h, k, t));
            assert(before.timing.has_last[t] && h[k].arg <= before.timing.last_due[t] as int);
        }
    }

    // ------------------------------------------------- Property 8 (MIT enforcement)

    /// The instant an event at `now` is processed at: the observed instant
    /// never moves back (`observe`).
    pub open spec fn observed(was: u64, now: u64) -> int {
        if now > was { now as int } else { was as int }
    }

    /// Property 8, MIT spacing, one step (R10.1, R10.2): the instant at
    /// which a Sporadic_Task's previous accepted Release became due is never
    /// forgotten and moves only to an instant at least one MIT later. Every
    /// accepted Release sets it to its own due instant (`accepted`,
    /// `deferred_release`), so two accepted Releases of a Sporadic_Task never
    /// become due less than one MIT apart.
    pub open spec fn mit_spaced(&self, old: &Self, cfg: &Config<NT, NR, NP>) -> bool {
        forall|u: int| 0 <= u < NT && cfg.tasks[u].kind == KIND_SPORADIC && #[trigger] old.timing.has_last[u]
            ==> self.timing.has_last[u]
                && (self.timing.last_due[u] == old.timing.last_due[u]
                    || self.timing.last_due[u] as int >= old.timing.last_due[u] as int + cfg.tasks[u].period as int)
    }

    /// MIT spacing composes over consecutive steps.
    pub proof fn lemma_mit_spaced_trans(a: &Self, b: &Self, c: &Self, cfg: &Config<NT, NR, NP>)
        requires b.mit_spaced(a, cfg), c.mit_spaced(b, cfg),
        ensures c.mit_spaced(a, cfg),
    {
        assert forall|u: int| 0 <= u < NT && cfg.tasks[u].kind == KIND_SPORADIC && #[trigger] a.timing.has_last[u]
            implies c.timing.has_last[u]
                && (c.timing.last_due[u] == a.timing.last_due[u]
                    || c.timing.last_due[u] as int >= a.timing.last_due[u] as int + cfg.tasks[u].period as int) by {
            assert(b.timing.has_last[u]);
        }
    }

    /// The event of Task `t` at instant `n` is processed: the system runs,
    /// the Task's Partition is not stopped, and a Job released at `n` could
    /// complete within the operating duration (R9.9, R12.4, R14.5).
    pub open spec fn intake_active(&self, cfg: &Config<NT, NR, NP>, t: int, n: int) -> bool {
        &&& !self.safe_state && self.started
        &&& !self.stopped[cfg.tasks[t].partition as int]
        &&& n + cfg.tasks[t].deadline <= cfg.operating_duration
    }

    /// R10.1: no Release of `t` is pending or deferred, and either none has
    /// become due since instant 0 or at least one MIT has elapsed since the
    /// previous accepted one became due.
    pub open spec fn mit_accepts(&self, cfg: &Config<NT, NR, NP>, t: int, n: int) -> bool {
        &&& self.sched.release[t] == REL_NONE
        &&& (!self.timing.has_last[t] || n >= self.timing.last_due[t] as int + cfg.tasks[t].period as int)
    }

    /// R10.2: no Release of `t` is pending or deferred, the event comes less
    /// than one MIT after the previous accepted Release, and the Task's MIT
    /// policy defers.
    pub open spec fn mit_defers(&self, cfg: &Config<NT, NR, NP>, t: int, n: int) -> bool {
        &&& self.sched.release[t] == REL_NONE
        &&& !self.mit_accepts(cfg, t, n)
        &&& cfg.tasks[t].mit_policy == MIT_DEFER
    }

    /// R10.2: the deferral event of `t` makes its deferred Release due: the
    /// Partition is not stopped, the Release is still deferred, and its Job
    /// could complete within the operating duration (R9.9).
    pub open spec fn deferral_fires(&self, cfg: &Config<NT, NR, NP>, t: int) -> bool {
        &&& !self.stopped[cfg.tasks[t].partition as int]
        &&& self.sched.release[t] == REL_DEFERRED
        &&& self.timing.deferred_until[t] as int + cfg.tasks[t].deadline as int <= cfg.operating_duration as int
    }

    /// R9.8: the nominal instant of Periodic_Task `t` arrives while its
    /// previous Release is still pending (the Partition is not stopped, and
    /// the new Release's Job could complete within the operating duration).
    pub open spec fn periodic_discards(&self, cfg: &Config<NT, NR, NP>, t: int) -> bool {
        &&& cfg.tasks[t].kind == KIND_PERIODIC
        &&& !self.stopped[cfg.tasks[t].partition as int]
        &&& self.timing.nominal[t] as int + cfg.tasks[t].deadline as int <= cfg.operating_duration as int
        &&& self.sched.release[t] != REL_NONE
    }

    /// `self` is `before` except for the event log and the observed instant.
    pub open spec fn unchanged_but_log(&self, before: &Self) -> bool {
        &&& self.sched == before.sched && self.timing == before.timing
        &&& self.slots == before.slots && self.budget == before.budget
        &&& self.stopped == before.stopped && self.mit_violations == before.mit_violations
        &&& self.reinit_partition == before.reinit_partition && self.stop_dma == before.stop_dma
        &&& self.safe_state == before.safe_state && self.started == before.started
    }

    /// R9.9 with DD-06: `self` is `before` with the source of `t` masked
    /// and nothing else changed but the log (an event too late for its Job
    /// to complete within the operating duration).
    pub open spec fn unchanged_but_log_and_mask(&self, before: &Self, t: int) -> bool {
        &&& self.sched == before.sched
        &&& self.slots == before.slots && self.budget == before.budget
        &&& self.stopped == before.stopped && self.mit_violations == before.mit_violations
        &&& self.reinit_partition == before.reinit_partition && self.stop_dma == before.stop_dma
        &&& self.safe_state == before.safe_state && self.started == before.started
        &&& self.timing.masked[t]
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.timing.masked[u] == before.timing.masked[u]
        &&& self.timing.k == before.timing.k && self.timing.nominal == before.timing.nominal
        &&& self.timing.has_last == before.timing.has_last && self.timing.last_due == before.timing.last_due
        &&& self.timing.deferred_until == before.timing.deferred_until && self.timing.due == before.timing.due
        &&& self.timing.job_due == before.timing.job_due
    }

    /// R10.1, R10.7: `self` is `old` with the event of Task `t` accepted at
    /// `n`: its Release is pending and due at `n`, which becomes the
    /// previous accepted due instant; its source is masked for the MIT
    /// window (DD-06) and its deadline event armed. No MIT_Violation is
    /// recorded and nothing else changes.
    pub open spec fn accepted(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int, n: int) -> bool {
        &&& self.sched.release[t] == REL_PENDING
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.sched.release[u] == old.sched.release[u]
        &&& self.jobs_eq(old)
        &&& self.timing.has_last[t] && self.timing.last_due[t] as int == n && self.timing.due[t] as int == n
        &&& self.timing.masked[t]
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.timing.has_last[u] == old.timing.has_last[u]
            && self.timing.last_due[u] == old.timing.last_due[u] && self.timing.due[u] == old.timing.due[u]
            && self.timing.masked[u] == old.timing.masked[u]
        &&& self.timing.k == old.timing.k && self.timing.nominal == old.timing.nominal
        &&& self.timing.deferred_until == old.timing.deferred_until && self.timing.job_due == old.timing.job_due
        &&& ({
                let s = self.slots.slots[cfg.slot_deadline[t] as int];
                s.armed && s.at as int == n + cfg.tasks[t].deadline && s.kind == SLOT_DEADLINE && s.task as int == t
            })
        &&& forall|j: int| 0 <= j < NS && j != cfg.slot_deadline[t] ==> self.slots.slots[j] == old.slots.slots[j]
        &&& self.budget == old.budget
        &&& self.stopped == old.stopped && self.mit_violations == old.mit_violations
        &&& self.reinit_partition == old.reinit_partition && self.stop_dma == old.stop_dma
        &&& self.safe_state == old.safe_state && self.started == old.started
    }

    /// R10.2: `self` is `old` with the event of Task `t` deferred: its
    /// Release is deferred until one MIT after the previous accepted Release
    /// became due, its source is masked, and its deferral event is armed for
    /// that instant (or for the end of the operating duration, beyond which
    /// no Release becomes effective, R9.9). The previous accepted due
    /// instant is unchanged.
    pub open spec fn deferred(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int) -> bool {
        &&& self.sched.release[t] == REL_DEFERRED
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.sched.release[u] == old.sched.release[u]
        &&& self.jobs_eq(old)
        &&& self.timing.deferred_until[t] as int == old.timing.last_due[t] as int + cfg.tasks[t].period as int
        &&& self.timing.masked[t]
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.timing.deferred_until[u] == old.timing.deferred_until[u]
            && self.timing.masked[u] == old.timing.masked[u]
        &&& self.timing.has_last == old.timing.has_last && self.timing.last_due == old.timing.last_due
        &&& self.timing.k == old.timing.k && self.timing.nominal == old.timing.nominal
        &&& self.timing.due == old.timing.due && self.timing.job_due == old.timing.job_due
        &&& ({
                let s = self.slots.slots[cfg.slot_release[t] as int];
                &&& s.armed && s.kind == SLOT_DEFER && s.task as int == t
                &&& s.at == (if self.timing.deferred_until[t] > cfg.operating_duration { cfg.operating_duration }
                    else { self.timing.deferred_until[t] })
            })
        &&& forall|j: int| 0 <= j < NS && j != cfg.slot_release[t] ==> self.slots.slots[j] == old.slots.slots[j]
        &&& self.budget == old.budget
        &&& self.stopped == old.stopped && self.mit_violations == old.mit_violations
        &&& self.reinit_partition == old.reinit_partition && self.stop_dma == old.stop_dma
        &&& self.safe_state == old.safe_state && self.started == old.started
    }

    /// A violation count incremented by one, saturating.
    pub open spec fn incremented(c: u32) -> u32 {
        super::budget::charged(c, 1)
    }

    /// `self` is `before` with the count of Partition `sp` set to `c`, and
    /// nothing else changed but the event log and the observed instant.
    pub open spec fn counted(&self, before: &Self, sp: int, c: u32) -> bool {
        &&& self.sched == before.sched && self.timing == before.timing
        &&& self.slots == before.slots && self.budget == before.budget
        &&& self.stopped == before.stopped
        &&& self.reinit_partition == before.reinit_partition && self.stop_dma == before.stop_dma
        &&& self.safe_state == before.safe_state && self.started == before.started
        &&& self.mit_violations[sp] == c
        &&& forall|q: int| 0 <= q < NP && q != sp ==> self.mit_violations[q] == before.mit_violations[q]
    }

    /// R10.3, R10.4, R10.7, R9.8: the outcome of one MIT_Violation of Task
    /// `t`, attributed to Partition `sp`, from state `before`. Up to the
    /// Partition's threshold the violation is counted and nothing else
    /// changes, so a discarded event leaves the existing Release unchanged.
    /// Past the threshold, the Partition's fault response is applied to the
    /// state with the violation counted (`response_applied`).
    pub open spec fn violation_applied(&self, before: &Self, cfg: &Config<NT, NR, NP>, sp: int, t: int) -> bool {
        if Self::incremented(before.mit_violations[sp]) <= cfg.partitions[sp].mit_threshold {
            self.counted(before, sp, Self::incremented(before.mit_violations[sp]))
        } else {
            exists|m: Self| #[trigger] m.counted(before, sp, Self::incremented(before.mit_violations[sp]))
                && self.response_applied(&m, cfg, sp, cfg.partitions[sp].fault_response, t)
        }
    }

    /// Every response keeps the timing state, MIT history included (R14.5),
    /// but for the unmasking of an ended Sporadic_Task's source (END_JOB,
    /// audit finding 7).
    pub proof fn lemma_response_keeps_timing(&self, before: &Self, cfg: &Config<NT, NR, NP>, p: int, response: u8, t: int)
        requires self.response_applied(before, cfg, p, response, t),
        ensures self.timing.unmasked_only(&before.timing),
    {
    }

    /// So does every MIT_Violation, whether or not it trips the threshold.
    pub proof fn lemma_violation_keeps_timing(&self, before: &Self, cfg: &Config<NT, NR, NP>, sp: int, t: int)
        requires self.violation_applied(before, cfg, sp, t),
        ensures self.timing.unmasked_only(&before.timing),
    {
        if Self::incremented(before.mit_violations[sp]) > cfg.partitions[sp].mit_threshold {
            let m = choose|m: Self| #[trigger] m.counted(before, sp, Self::incremented(before.mit_violations[sp]))
                && self.response_applied(&m, cfg, sp, cfg.partitions[sp].fault_response, t);
            self.lemma_response_keeps_timing(&m, cfg, sp, cfg.partitions[sp].fault_response, t);
        }
    }

    /// A violation outcome stated against `a` holds against any `b` that
    /// differs from `a` only in the event log and the observed instant.
    pub proof fn lemma_violation_rebase(&self, a: &Self, b: &Self, cfg: &Config<NT, NR, NP>, sp: int, t: int)
        requires a.unchanged_but_log(b), self.violation_applied(a, cfg, sp, t),
        ensures self.violation_applied(b, cfg, sp, t),
    {
        assert(a.mit_violations[sp] == b.mit_violations[sp]);
        if Self::incremented(a.mit_violations[sp]) > cfg.partitions[sp].mit_threshold {
            let m = choose|m: Self| #[trigger] m.counted(a, sp, Self::incremented(a.mit_violations[sp]))
                && self.response_applied(&m, cfg, sp, cfg.partitions[sp].fault_response, t);
            assert(m.counted(b, sp, Self::incremented(b.mit_violations[sp])));
        }
    }

    // ------------------------------------------- specifications of the entry points

    /// The Kernel flags are those of `other`.
    pub open spec fn flags_eq(&self, other: &Self) -> bool {
        &&& self.stopped == other.stopped
        &&& self.mit_violations == other.mit_violations
        &&& self.reinit_partition == other.reinit_partition
        &&& self.stop_dma == other.stop_dma
        &&& self.safe_state == other.safe_state
        &&& self.started == other.started
        &&& self.now == other.now
    }

    /// No Release is pending or deferred.
    pub open spec fn no_release(&self) -> bool {
        forall|u: int| 0 <= u < NT ==> self.sched.release[u] == REL_NONE
    }

    /// The Jobs in progress and the lock stack are those of `other` (only
    /// the Release states may differ).
    pub open spec fn jobs_eq(&self, other: &Self) -> bool {
        &&& self.sched.job == other.sched.job
        &&& self.sched.stack == other.sched.stack
        &&& self.sched.depth == other.sched.depth
        &&& self.sched.start_ceiling == other.sched.start_ceiling
        &&& self.sched.ceiling == other.sched.ceiling
        &&& self.sched.lock_len == other.sched.lock_len
        &&& self.sched.lock_res == other.sched.lock_res
        &&& self.sched.lock_depth == other.sched.lock_depth
    }

    /// `Sched::end_job` lifted (Property 2 completion, Property 6, R8.9):
    /// the Job that executed in `old` has ended, the preempted Jobs keep
    /// their stack positions, the ended Job's lock entries are released and
    /// no others, the System_Ceiling is the maximum over the remaining
    /// entries, and every Release state is unchanged (R9.7).
    pub open spec fn ended_top(&self, old: &Self, cfg: &Config<NT, NR, NP>) -> bool {
        let t = old.sched.top();
        &&& self.sched.depth == old.sched.depth - 1
        &&& self.sched.job[t] == JOB_NONE
        &&& forall|u: int| 0 <= u < NT && u != t ==> self.sched.job[u] == old.sched.job[u]
        &&& self.sched.release == old.sched.release
        &&& forall|i: int| 0 <= i < self.sched.depth ==> self.sched.stack[i] == old.sched.stack[i]
        &&& self.sched.lock_len <= old.sched.lock_len
        &&& self.sched.lock_res == old.sched.lock_res
        &&& self.sched.lock_depth == old.sched.lock_depth
        &&& forall|e: int| 0 <= e < self.sched.lock_len ==> !old.sched.entry_of_top(e)
        &&& forall|e: int| self.sched.lock_len <= e < old.sched.lock_len ==> old.sched.entry_of_top(e)
        &&& self.sched.ceiling == super::sched::max_ceiling(cfg, old.sched.lock_res, self.sched.lock_len as int)
    }

    /// R9.1, R9.3: Periodic_Task `u`'s release slot is armed for its
    /// current nominal instant.
    pub open spec fn release_armed(&self, cfg: &Config<NT, NR, NP>, u: int) -> bool {
        let s = self.slots.slots[cfg.slot_release[u] as int];
        s.armed && s.at == self.timing.nominal[u] && s.kind == SLOT_RELEASE && s.task as int == u
    }

    /// Property 7's link (R9.1, R9.3; task 4 follow-up, 2026-11-05):
    /// Periodic_Task `u`'s release slot, nominal instant, and absent
    /// Release are as in `old`. An absent Release stays absent: nothing
    /// but the Task's own release slot makes one; a pending one may be
    /// cleared by a Partition restart, which `periodic_release_served`
    /// accounts for.
    pub open spec fn periodic_kept(&self, old: &Self, cfg: &Config<NT, NR, NP>, u: int) -> bool {
        &&& self.slots.slots[cfg.slot_release[u] as int] == old.slots.slots[cfg.slot_release[u] as int]
        &&& self.timing.nominal[u] == old.timing.nominal[u] && self.timing.k[u] == old.timing.k[u]
        &&& (old.sched.release[u] == REL_NONE ==> self.sched.release[u] == REL_NONE)
    }

    /// `periodic_kept` for every Periodic_Task but the one whose release
    /// slot is `except` (`-1`: every Periodic_Task).
    pub open spec fn periodic_releases_kept(&self, old: &Self, cfg: &Config<NT, NR, NP>, except: int) -> bool {
        forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != except
            ==> self.periodic_kept(old, cfg, u)
    }

    /// What every step of a timer entry keeps: the Periodic_Tasks' release
    /// state (but the slot served), the flags' monotonicity, the counts'.
    pub open spec fn periodic_env(&self, old: &Self, cfg: &Config<NT, NR, NP>, except: int) -> bool {
        &&& self.periodic_releases_kept(old, cfg, except)
        &&& self.flags_monotone(old)
        &&& self.violations_monotone(old)
        &&& self.now == old.now
    }

    /// The Partition flags only ever set within an entry point: a stopped
    /// Partition stays stopped, a requested re-initialization stays
    /// requested, the safe state is never left.
    pub open spec fn flags_monotone(&self, old: &Self) -> bool {
        &&& forall|p: int| 0 <= p < NP && #[trigger] old.stopped[p] ==> self.stopped[p]
        &&& forall|p: int| 0 <= p < NP && #[trigger] old.reinit_partition[p] ==> self.reinit_partition[p]
        &&& old.safe_state ==> self.safe_state
    }

    /// A Partition's MIT_Violation count only rises within an entry point,
    /// unless a restart reset it (then re-initialization is requested),
    /// the Partition was stopped, or the safe state entered.
    pub open spec fn violations_monotone(&self, old: &Self) -> bool {
        forall|p: int| 0 <= p < NP ==> #[trigger] self.mit_violations[p] >= old.mit_violations[p]
            || self.reinit_partition[p] || self.stopped[p] || self.safe_state
    }

    /// Every armed slot of kind `SLOT_RELEASE` is the release slot of the
    /// Periodic_Task it names (`inv`): the timer's Releases are then the
    /// Tasks' own, one slot each.
    pub open spec fn release_slots_consistent(&self, cfg: &Config<NT, NR, NP>) -> bool {
        &&& forall|i: int| 0 <= i < NS && #[trigger] self.slots.slots[i].armed && self.slots.slots[i].kind == SLOT_RELEASE
            ==> (self.slots.slots[i].task as int) < NT && cfg.tasks[self.slots.slots[i].task as int].kind == KIND_PERIODIC
                && (cfg.slot_release[self.slots.slots[i].task as int] as int) == i
        &&& forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            && self.slots.slots[cfg.slot_release[u] as int].armed
            ==> self.slots.slots[cfg.slot_release[u] as int].kind == SLOT_RELEASE && (self.slots.slots[cfg.slot_release[u] as int].task as int) == u
                && self.slots.slots[cfg.slot_release[u] as int].at == self.timing.nominal[u]
    }

    /// R9.4 for a Periodic_Task's release slot: it is no Task's deadline or
    /// Budget slot, no other Task's release slot, and neither reserved slot.
    pub proof fn lemma_release_slot_apart(cfg: &Config<NT, NR, NP>, t: int)
        requires cfg.wf(), 0 <= t < NT,
        ensures forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            ==> (cfg.slot_release[u] as int) < cfg.slot_count - 2
                && cfg.slot_release[u] != cfg.slot_deadline[t] && cfg.slot_release[u] != cfg.slot_budget[t]
                && (u != t ==> cfg.slot_release[u] != cfg.slot_release[t]),
            // 2026-11-15: no Task's Budget slot is `t`'s deadline slot, its
            // release or deferral slot, or a reserved slot.
            forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) < cfg.slot_count - 2
                && cfg.slot_budget[u] != cfg.slot_deadline[t]
                && ((cfg.tasks[t].kind == KIND_PERIODIC || cfg.tasks[t].mit_policy == MIT_DEFER) ==> cfg.slot_budget[u] != cfg.slot_release[t]),
    {
        assert forall|u: int| 0 <= u < NT implies (#[trigger] cfg.slot_budget[u] as int) < cfg.slot_count - 2
                && cfg.slot_budget[u] != cfg.slot_deadline[t]
                && ((cfg.tasks[t].kind == KIND_PERIODIC || cfg.tasks[t].mit_policy == MIT_DEFER) ==> cfg.slot_budget[u] != cfg.slot_release[t]) by {
            assert(cfg.slot_ok(u));
            assert(cfg.slot_ok(t));
            if u != t {
                assert(cfg.slots_distinct(t, u));
            }
        }
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            implies (cfg.slot_release[u] as int) < cfg.slot_count - 2
                && cfg.slot_release[u] != cfg.slot_deadline[t] && cfg.slot_release[u] != cfg.slot_budget[t]
                && (u != t ==> cfg.slot_release[u] != cfg.slot_release[t]) by {
            assert(cfg.slot_ok(u));
            if u != t {
                Self::lemma_slots_apart(cfg, t, u);
            }
        }
    }

    /// An armed slot of another kind is no Periodic_Task's release slot.
    pub proof fn lemma_armed_other_kind(before: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires before.release_slots_consistent(cfg), 0 <= i < NS,
            before.slots.slots[i].armed, before.slots.slots[i].kind != SLOT_RELEASE,
        ensures forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC ==> (cfg.slot_release[u] as int) != i,
    {
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            implies (cfg.slot_release[u] as int) != i by {
            if (cfg.slot_release[u] as int) == i {
                assert(before.slots.slots[i].kind == SLOT_RELEASE);
            }
        }
    }

    /// `release_slots_consistent` after a slot is disarmed.
    pub proof fn lemma_consistent_disarm(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, before.release_slots_consistent(cfg), 0 <= i < NS,
            forall|j: int| 0 <= j < NS && j != i ==> after.slots.slots[j] == before.slots.slots[j],
            !after.slots.slots[i].armed, after.timing.nominal == before.timing.nominal,
        ensures after.release_slots_consistent(cfg),
            // 2026-11-15, `budget_slots_owned`: kept with the same stack; and
            // with the executing Job's Budget slot disarmed, none is armed.
            before.budget_slots_owned(cfg) && after.sched.depth == before.sched.depth && after.sched.stack == before.sched.stack
                ==> after.budget_slots_owned(cfg),
            before.budget_slots_owned(cfg) && (before.sched.depth == 0 || i == cfg.slot_budget[before.sched.top()] as int)
                ==> after.no_budget_slot_armed(cfg),
            before.no_budget_slot_armed(cfg) ==> after.no_budget_slot_armed(cfg),
    {
        Self::lemma_consistent_from(before, after, cfg, i);
        if before.budget_slots_owned(cfg) && (before.sched.depth == 0 || i == cfg.slot_budget[before.sched.top()] as int) {
            assert forall|u: int| 0 <= u < NT implies !#[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed by {
                assert(cfg.slot_ok(u));
            }
        }
        if before.no_budget_slot_armed(cfg) {
            assert forall|u: int| 0 <= u < NT implies !#[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed by {
                assert(cfg.slot_ok(u));
                assert(!before.slots.slots[cfg.slot_budget[u] as int].armed);
            }
        }
        if before.budget_slots_owned(cfg) && after.sched.depth == before.sched.depth && after.sched.stack == before.sched.stack {
            assert forall|u: int| 0 <= u < NT && #[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed
                implies after.sched.depth > 0 && after.sched.top() == u by {
                assert(cfg.slot_ok(u));
                assert(before.slots.slots[cfg.slot_budget[u] as int].armed);
            }
        }
    }

    /// `release_slots_consistent` after a slot that is no Periodic_Task's
    /// release slot is armed with another kind.
    pub proof fn lemma_consistent_arm_other(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, before.release_slots_consistent(cfg), 0 <= i < NS,
            forall|j: int| 0 <= j < NS && j != i ==> after.slots.slots[j] == before.slots.slots[j],
            after.slots.slots[i].kind != SLOT_RELEASE, after.timing.nominal == before.timing.nominal,
            forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC ==> (cfg.slot_release[u] as int) != i,
        ensures after.release_slots_consistent(cfg),
            // 2026-11-15, `budget_slots_owned`: kept when slot `i` is no
            // Task's Budget slot.
            before.budget_slots_owned(cfg) && after.sched.depth == before.sched.depth && after.sched.stack == before.sched.stack
                && (forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) != i)
                ==> after.budget_slots_owned(cfg),
            before.no_budget_slot_armed(cfg) && (forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) != i)
                ==> after.no_budget_slot_armed(cfg),
    {
        Self::lemma_consistent_from(before, after, cfg, i);
        Self::lemma_owned_other(before, after, cfg, i);
    }

    /// `budget_slots_owned` after an armed slot is armed again, or after
    /// the executing Job's Budget slot is armed.
    pub proof fn lemma_owned_rearm(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, 0 <= i < NS, before.budget_slots_owned(cfg),
            forall|j: int| 0 <= j < NS && j != i ==> after.slots.slots[j] == before.slots.slots[j],
            after.sched.depth == before.sched.depth, after.sched.stack == before.sched.stack,
            before.slots.slots[i].armed
                || (before.sched.depth > 0 && 0 <= before.sched.top() < NT && i == cfg.slot_budget[before.sched.top()] as int),
        ensures after.budget_slots_owned(cfg),
    {
        assert forall|u: int| 0 <= u < NT && #[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed
            implies after.sched.depth > 0 && after.sched.top() == u by {
            assert(cfg.slot_ok(u));
            if (cfg.slot_budget[u] as int) != i {
                assert(before.slots.slots[cfg.slot_budget[u] as int].armed);
            } else if before.slots.slots[i].armed {
                assert(before.slots.slots[cfg.slot_budget[u] as int].armed);
            } else {
                let tp = before.sched.top();
                if u != tp {
                    assert(0 <= tp < NT);
                    assert(cfg.slots_distinct(u, tp));
                }
            }
        }
    }

    /// `budget_slots_owned` and `no_budget_slot_armed` after a change to a
    /// slot that is no Task's Budget slot.
    pub proof fn lemma_owned_other(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, 0 <= i < NS,
            forall|j: int| 0 <= j < NS && j != i ==> after.slots.slots[j] == before.slots.slots[j],
        ensures
            before.budget_slots_owned(cfg) && after.sched.depth == before.sched.depth && after.sched.stack == before.sched.stack
                && (forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) != i)
                ==> after.budget_slots_owned(cfg),
            before.no_budget_slot_armed(cfg) && (forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) != i)
                ==> after.no_budget_slot_armed(cfg),
    {
        if forall|u: int| 0 <= u < NT ==> (#[trigger] cfg.slot_budget[u] as int) != i {
            if before.budget_slots_owned(cfg) && after.sched.depth == before.sched.depth && after.sched.stack == before.sched.stack {
                assert forall|u: int| 0 <= u < NT && #[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed
                    implies after.sched.depth > 0 && after.sched.top() == u by {
                    assert(cfg.slot_ok(u));
                    assert((cfg.slot_budget[u] as int) != i);
                    assert(before.slots.slots[cfg.slot_budget[u] as int].armed);
                }
            }
            if before.no_budget_slot_armed(cfg) {
                assert forall|u: int| 0 <= u < NT implies !#[trigger] after.slots.slots[cfg.slot_budget[u] as int].armed by {
                    assert(cfg.slot_ok(u));
                    assert((cfg.slot_budget[u] as int) != i);
                    assert(!before.slots.slots[cfg.slot_budget[u] as int].armed);
                }
            }
        }
    }

    /// The two lemmas above: slot `i` is not armed as a release slot after.
    proof fn lemma_consistent_from(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, before.release_slots_consistent(cfg), 0 <= i < NS,
            forall|j: int| 0 <= j < NS && j != i ==> after.slots.slots[j] == before.slots.slots[j],
            !after.slots.slots[i].armed || after.slots.slots[i].kind != SLOT_RELEASE,
            after.timing.nominal == before.timing.nominal,
            after.slots.slots[i].armed ==> forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC ==> (cfg.slot_release[u] as int) != i,
        ensures after.release_slots_consistent(cfg),
    {
        assert forall|j: int| 0 <= j < NS && #[trigger] after.slots.slots[j].armed && after.slots.slots[j].kind == SLOT_RELEASE
            implies (after.slots.slots[j].task as int) < NT && cfg.tasks[after.slots.slots[j].task as int].kind == KIND_PERIODIC
                && (cfg.slot_release[after.slots.slots[j].task as int] as int) == j by {
            assert(j != i);
            assert(before.slots.slots[j].armed);
        }
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            && after.slots.slots[cfg.slot_release[u] as int].armed
            implies after.slots.slots[cfg.slot_release[u] as int].kind == SLOT_RELEASE
                && (after.slots.slots[cfg.slot_release[u] as int].task as int) == u
                && after.slots.slots[cfg.slot_release[u] as int].at == after.timing.nominal[u] by {
            assert(cfg.slot_ok(u));
            assert((cfg.slot_release[u] as int) != i);
            assert(before.slots.slots[cfg.slot_release[u] as int].armed);
        }
    }

    /// `release_slots_consistent` after Periodic_Task `t`'s release slot is
    /// armed for its (possibly advanced) nominal instant.
    pub proof fn lemma_consistent_arm_release(before: &Self, after: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS, before.release_slots_consistent(cfg),
            0 <= t < NT, cfg.tasks[t].kind == KIND_PERIODIC,
            forall|j: int| 0 <= j < NS && j != cfg.slot_release[t] ==> after.slots.slots[j] == before.slots.slots[j],
            after.slots.slots[cfg.slot_release[t] as int].armed,
            after.slots.slots[cfg.slot_release[t] as int].kind == SLOT_RELEASE,
            (after.slots.slots[cfg.slot_release[t] as int].task as int) == t,
            after.slots.slots[cfg.slot_release[t] as int].at == after.timing.nominal[t],
            forall|u: int| 0 <= u < NT && u != t ==> after.timing.nominal[u] == before.timing.nominal[u],
        ensures after.release_slots_consistent(cfg),
    {
        Self::lemma_release_slot_apart(cfg, t);
        assert(cfg.slot_ok(t));
        let r = cfg.slot_release[t] as int;
        assert forall|j: int| 0 <= j < NS && #[trigger] after.slots.slots[j].armed && after.slots.slots[j].kind == SLOT_RELEASE
            implies (after.slots.slots[j].task as int) < NT && cfg.tasks[after.slots.slots[j].task as int].kind == KIND_PERIODIC
                && (cfg.slot_release[after.slots.slots[j].task as int] as int) == j by {
            if j != r {
                assert(before.slots.slots[j].armed);
            }
        }
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
            && after.slots.slots[cfg.slot_release[u] as int].armed
            implies after.slots.slots[cfg.slot_release[u] as int].kind == SLOT_RELEASE
                && (after.slots.slots[cfg.slot_release[u] as int].task as int) == u
                && after.slots.slots[cfg.slot_release[u] as int].at == after.timing.nominal[u] by {
            if u != t {
                assert(cfg.slot_ok(u));
                assert((cfg.slot_release[u] as int) != r);
                assert(before.slots.slots[cfg.slot_release[u] as int].armed);
            }
        }
    }

    /// `periodic_env` after a step that touched no slot but `i` and `j`
    /// (`j` no Periodic_Task's release slot), no nominal instant of a Task
    /// whose release slot is not `i`, no Release, no flag, no count, and
    /// not the instant.
    pub proof fn lemma_env_slots(old: &Self, new: &Self, cfg: &Config<NT, NR, NP>, i: int, j: int)
        requires cfg.wf(), (cfg.slot_count as int) == NS,
            forall|k: int| 0 <= k < NS && k != i && k != j ==> new.slots.slots[k] == old.slots.slots[k],
            j == i || forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC ==> (cfg.slot_release[u] as int) != j,
            forall|u: int| 0 <= u < NT && (#[trigger] cfg.slot_release[u] as int) != i
                ==> new.timing.nominal[u] == old.timing.nominal[u] && new.timing.k[u] == old.timing.k[u]
                    && new.sched.release[u] == old.sched.release[u],
            new.stopped == old.stopped, new.reinit_partition == old.reinit_partition, new.safe_state == old.safe_state,
            new.mit_violations == old.mit_violations, new.now == old.now,
        ensures new.periodic_env(old, cfg, i),
    {
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != i
            implies new.periodic_kept(old, cfg, u) by {
            assert(cfg.slot_ok(u));
        }
    }

    /// `periodic_env` but slot `i` is `periodic_env` outright when `i` is
    /// no Periodic_Task's release slot.
    pub proof fn lemma_kept_except_none(old: &Self, new: &Self, cfg: &Config<NT, NR, NP>, i: int)
        requires new.periodic_env(old, cfg, i),
            forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC ==> (cfg.slot_release[u] as int) != i,
        ensures new.periodic_env(old, cfg, -1),
    {
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
            implies new.periodic_kept(old, cfg, u) by {
            assert((cfg.slot_release[u] as int) != i);
        }
    }

    /// `periodic_releases_kept` composes: a first step keeping all but
    /// slot `a`, a second keeping all (or all but `a` again).
    pub proof fn lemma_kept_trans(old: &Self, mid: &Self, new: &Self, cfg: &Config<NT, NR, NP>, a: int, b: int)
        requires mid.periodic_env(old, cfg, a), new.periodic_env(mid, cfg, b), b == -1 || b == a,
        ensures new.periodic_env(old, cfg, a),
    {
        assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != a
            implies new.periodic_kept(old, cfg, u) by {
            assert(mid.periodic_kept(old, cfg, u));
            assert(new.periodic_kept(mid, cfg, u));
        }
    }

    /// Property 7's link (R9.1, R9.2, R9.3, R9.8, R9.9): the Release of
    /// Periodic_Task `t` whose nominal instant was due in `old` has been
    /// served. (1) With no Release pending and the Job able to complete
    /// within the operating duration, the Release is made: a Release step
    /// of `t` at the nominal instant joined the history, unless a response
    /// of the same entry stopped the Partition or entered the safe state.
    /// (2) With a Release pending (R9.7's held Release), the nominal
    /// instant is discarded with an MIT_Violation counted against the
    /// Partition, unless the pending Release was cleared first (a restart,
    /// which also resets the count) and the new one made, or the Partition
    /// was stopped, or the safe state entered. (3) The next nominal instant
    /// `O + (k + 1)T` is armed on the Task's release slot, or none when it
    /// lies beyond the operating duration.
    pub open spec fn periodic_release_served(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int) -> bool {
        let p = cfg.tasks[t].partition as int;
        let nominal = old.timing.nominal[t] as int;
        let within = nominal + cfg.tasks[t].deadline as int <= cfg.operating_duration as int;
        let made = exists|k: int| old.history@.len() <= k < self.history@.len() && #[trigger] self.release_step(k, t) && self.history@[k].arg == nominal;
        &&& (old.sched.release[t] == REL_NONE && within ==> made || self.stopped[p] || self.safe_state)
        &&& (old.sched.release[t] != REL_NONE && within
            ==> made || self.stopped[p] || self.reinit_partition[p] || self.safe_state
                || self.mit_violations[p] >= Self::incremented(old.mit_violations[p]))
        &&& ((self.timing.k[t] == old.timing.k[t] + 1 && self.release_armed(cfg, t)
                && self.timing.nominal[t] as int == super::time::nominal_of(cfg, t, old.timing.k[t] as int + 1))
            || (super::time::nominal_of(cfg, t, old.timing.k[t] as int + 1) > cfg.operating_duration as int
                && self.timing.k[t] == old.timing.k[t] && !self.slots.slots[cfg.slot_release[t] as int].armed))
    }

    /// Whether Periodic_Task `t`'s nominal instant is due at `now`: its
    /// release slot armed for that instant.
    pub open spec fn periodic_due_at(&self, cfg: &Config<NT, NR, NP>, t: int, now: int) -> bool {
        cfg.tasks[t].kind == KIND_PERIODIC && self.release_armed(cfg, t) && self.timing.nominal[t] as int <= now
    }

    /// The second loop of `timer_event` at slot `i`: every Periodic_Task
    /// due at `now` whose release slot lies below `i` has its Release
    /// served since `entry`; every other Periodic_Task is kept.
    pub open spec fn served_below(&self, entry: &Self, cfg: &Config<NT, NR, NP>, now: int, i: int) -> bool {
        forall|t: int| 0 <= t < NT && #[trigger] cfg.tasks[t].kind == KIND_PERIODIC ==>
            if entry.periodic_due_at(cfg, t, now) && (cfg.slot_release[t] as int) < i {
                self.periodic_release_served(entry, cfg, t)
            } else {
                self.periodic_kept(entry, cfg, t)
            }
    }

    /// A served Release stays served through a later step that keeps the
    /// Task: the history only grows, the flags only set, the count only
    /// rises unless the Partition is re-initialized.
    pub proof fn lemma_periodic_served_trans(old: &Self, mid: &Self, new: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires cfg.wf(), 0 <= t < NT, cfg.tasks[t].kind == KIND_PERIODIC,
            mid.periodic_release_served(old, cfg, t), new.periodic_kept(mid, cfg, t),
            new.flags_monotone(mid), new.violations_monotone(mid), new.history_extends(mid),
        ensures new.periodic_release_served(old, cfg, t),
    {
        assert(cfg.task_ok(t));
        let p = cfg.tasks[t].partition as int;
        let nominal = old.timing.nominal[t] as int;
        if exists|k: int| old.history@.len() <= k < mid.history@.len() && #[trigger] mid.release_step(k, t) && mid.history@[k].arg == nominal {
            let k = choose|k: int| old.history@.len() <= k < mid.history@.len() && #[trigger] mid.release_step(k, t) && mid.history@[k].arg == nominal;
            assert(new.history@[k] == mid.history@[k]);
            assert(new.release_step(k, t));
        }
    }

    /// A served Release stated against the state at the slot's service
    /// holds against the entry's state the Task was kept from.
    pub proof fn lemma_periodic_served_rebase(old: &Self, mid: &Self, new: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires cfg.wf(), 0 <= t < NT, cfg.tasks[t].kind == KIND_PERIODIC,
            mid.periodic_kept(old, cfg, t), mid.flags_monotone(old), mid.violations_monotone(old), mid.history_extends(old),
            new.periodic_release_served(mid, cfg, t), new.flags_monotone(mid), new.history_extends(mid),
        ensures new.periodic_release_served(old, cfg, t),
    {
        assert(cfg.task_ok(t));
        let p = cfg.tasks[t].partition as int;
        let nominal = old.timing.nominal[t] as int;
        if old.sched.release[t] != REL_NONE && mid.sched.release[t] == REL_NONE {
            // The pending Release was cleared before the slot was served
            // (a restart or the safe state): clause (2) holds by the flag.
        }
        if exists|k: int| mid.history@.len() <= k < new.history@.len() && #[trigger] new.release_step(k, t) && new.history@[k].arg == nominal {
            let k = choose|k: int| mid.history@.len() <= k < new.history@.len() && #[trigger] new.release_step(k, t) && new.history@[k].arg == nominal;
            assert(old.history@.len() <= k < new.history@.len());
        }
    }

    /// `periodic_release_served` assembled from the Release (or the
    /// violation) in `v` and the advance of the nominal instant with the
    /// slot armed (or disarmed) in `new`.
    pub proof fn lemma_served_after_advance(old: &Self, v: &Self, new: &Self, cfg: &Config<NT, NR, NP>, t: int, i: int)
        requires cfg.wf(), 0 <= t < NT, cfg.tasks[t].kind == KIND_PERIODIC, (cfg.slot_release[t] as int) == i, 0 <= i < NS,
            ({
                let p = cfg.tasks[t].partition as int;
                let nominal = old.timing.nominal[t] as int;
                let within = nominal + cfg.tasks[t].deadline as int <= cfg.operating_duration as int;
                &&& (old.sched.release[t] == REL_NONE && !old.stopped[p] && within
                    ==> (exists|k: int| old.history@.len() <= k < v.history@.len() && #[trigger] v.release_step(k, t) && v.history@[k].arg == nominal) || v.safe_state)
                &&& (old.sched.release[t] != REL_NONE && !old.stopped[p] && within
                    ==> v.mit_violations[p] >= Self::incremented(old.mit_violations[p])
                        || v.reinit_partition[p] || v.stopped[p] || v.safe_state)
                &&& (old.stopped[p] ==> v.stopped[p])
            }),
            new.history@ == v.history@, new.stopped == v.stopped, new.reinit_partition == v.reinit_partition,
            new.safe_state == v.safe_state, new.mit_violations == v.mit_violations,
            v.timing.k[t] == old.timing.k[t], v.timing.nominal[t] == old.timing.nominal[t],
            (new.timing.k[t] == v.timing.k[t] + 1
                && new.timing.nominal[t] as int == super::time::nominal_of(cfg, t, v.timing.k[t] as int + 1)
                && new.slots.slots[i].armed && new.slots.slots[i].at == new.timing.nominal[t]
                && new.slots.slots[i].kind == SLOT_RELEASE && (new.slots.slots[i].task as int) == t)
            || (super::time::nominal_of(cfg, t, v.timing.k[t] as int + 1) > cfg.operating_duration as int
                && new.timing.k[t] == v.timing.k[t] && !new.slots.slots[i].armed),
        ensures new.periodic_release_served(old, cfg, t),
    {
        assert(cfg.task_ok(t));
        let p = cfg.tasks[t].partition as int;
        let nominal = old.timing.nominal[t] as int;
        let within = nominal + cfg.tasks[t].deadline as int <= cfg.operating_duration as int;
        if old.sched.release[t] == REL_NONE && !old.stopped[p] && within && !v.safe_state {
            let k = choose|k: int| old.history@.len() <= k < v.history@.len() && #[trigger] v.release_step(k, t) && v.history@[k].arg == nominal;
            assert(new.release_step(k, t));
        }
    }

    /// `periodic_kept`, the flags, and the counts compose over two steps.
    pub proof fn lemma_periodic_env_trans(old: &Self, mid: &Self, new: &Self, cfg: &Config<NT, NR, NP>, u: int)
        requires 0 <= u < NT, mid.periodic_kept(old, cfg, u), new.periodic_kept(mid, cfg, u),
            mid.flags_monotone(old), new.flags_monotone(mid), mid.violations_monotone(old), new.violations_monotone(mid),
        ensures new.periodic_kept(old, cfg, u), new.flags_monotone(old), new.violations_monotone(old),
    {
    }

    /// R9.9: the end-of-operation slot is armed for the operating duration.
    pub open spec fn end_armed(&self, cfg: &Config<NT, NR, NP>) -> bool {
        let s = self.slots.slots[cfg.slot_of_end()];
        s.armed && s.at == cfg.operating_duration && s.kind == SLOT_END
    }

    /// R14.5: every Job of Partition `p` has ended or is marked to end when
    /// Kernel_Arch unwinds to it (`JOB_KILLED`), and no Release of `p` is
    /// pending or deferred.
    pub open spec fn partition_ended(&self, cfg: &Config<NT, NR, NP>, p: int) -> bool {
        forall|u: int| 0 <= u < NT && (cfg.tasks[u].partition as int) == p
            ==> self.sched.release[u] == REL_NONE && self.sched.job[u] != JOB_RUNNING
    }

    /// The Partition of the holder of lock entry `e`.
    pub open spec fn holder_partition(&self, cfg: &Config<NT, NR, NP>, e: int) -> int {
        cfg.tasks[self.sched.stack[self.sched.lock_depth[e] as int] as int].partition as int
    }

    /// Task `u` is as it was in `old`: its Release and Job states, its Budget
    /// account, its timing state (nominal instant, MIT history, deadline
    /// reference, source mask), and its release and deadline events. Its
    /// Budget event is unchanged too, unless `u`'s Job is the one that
    /// resumed because the executing Job ended (re-armed for its remaining
    /// Budget, as on every resumption).
    pub open spec fn task_unchanged(&self, old: &Self, cfg: &Config<NT, NR, NP>, u: int) -> bool {
        &&& self.sched.release[u] == old.sched.release[u]
        &&& self.sched.job[u] == old.sched.job[u]
        &&& self.budget.used[u] == old.budget.used[u]
        &&& self.timing.k[u] == old.timing.k[u] && self.timing.nominal[u] == old.timing.nominal[u]
        &&& self.timing.has_last[u] == old.timing.has_last[u] && self.timing.last_due[u] == old.timing.last_due[u]
        &&& self.timing.due[u] == old.timing.due[u] && self.timing.job_due[u] == old.timing.job_due[u]
        &&& self.timing.deferred_until[u] == old.timing.deferred_until[u] && self.timing.masked[u] == old.timing.masked[u]
        &&& self.slots.slots[cfg.slot_deadline[u] as int] == old.slots.slots[cfg.slot_deadline[u] as int]
        &&& (cfg.slot_release[u] != NO_SLOT
            ==> self.slots.slots[cfg.slot_release[u] as int] == old.slots.slots[cfg.slot_release[u] as int])
        &&& (self.sched.depth == old.sched.depth || self.sched.depth == 0 || u != self.sched.top()
            ==> self.slots.slots[cfg.slot_budget[u] as int] == old.slots.slots[cfg.slot_budget[u] as int])
    }

    /// R14.9: an action on Partition `p` leaves every other Partition as it
    /// was in `old`. "Unchanged" is per Partition, because the
    /// System_Ceiling is global: when `p` releases a Resource the ceiling
    /// falls, which can only let other Partitions' Jobs start sooner, so the
    /// ceiling itself is required only not to rise. What stays the same is
    /// what another Partition owns: every one of its Tasks
    /// (`task_unchanged`), the stack positions of its Jobs in progress, every
    /// lock entry its Jobs hold (Resource and holder), so every Ceiling it
    /// imposes is still in force (`lemma_others_ceilings_in_force`), and its
    /// Partition flags. The Endpoint roles are Kernel_Arch's state, not this
    /// one's: what a stop or restart does to them is `endpoint_reinit`'s
    /// contract (`arch::cm4::entry`, R14.9's exception, R42.3).
    pub open spec fn others_unchanged(&self, old: &Self, cfg: &Config<NT, NR, NP>, p: int) -> bool {
        &&& forall|u: int| 0 <= u < NT && (#[trigger] cfg.tasks[u].partition as int) != p ==> self.task_unchanged(old, cfg, u)
        &&& forall|i: int| 0 <= i < old.sched.depth && (cfg.tasks[old.sched.stack[i] as int].partition as int) != p
            ==> i < self.sched.depth && self.sched.stack[i] == old.sched.stack[i]
        &&& forall|e: int| 0 <= e < old.sched.lock_len && #[trigger] old.holder_partition(cfg, e) != p
            ==> e < self.sched.lock_len && self.sched.lock_res[e] == old.sched.lock_res[e]
                && self.sched.lock_depth[e] == old.sched.lock_depth[e]
        &&& forall|q: int| 0 <= q < NP && q != p ==> self.stopped[q] == old.stopped[q]
            && self.mit_violations[q] == old.mit_violations[q]
            && self.reinit_partition[q] == old.reinit_partition[q] && self.stop_dma[q] == old.stop_dma[q]
        &&& self.sched.ceiling <= old.sched.ceiling
    }

    /// R14.9, the global ceiling: after an action on Partition `p`, the
    /// System_Ceiling still covers the Ceiling of every Resource that
    /// another Partition held before it, so no Job that those Resources
    /// blocked starts.
    pub proof fn lemma_others_ceilings_in_force(&self, old: &Self, cfg: &Config<NT, NR, NP>, p: int)
        requires self.inv(cfg), self.others_unchanged(old, cfg, p),
        ensures forall|e: int| 0 <= e < old.sched.lock_len && #[trigger] old.holder_partition(cfg, e) != p
            ==> cfg.ceiling(old.sched.lock_res[e] as int) <= self.sched.ceiling,
    {
        assert forall|e: int| 0 <= e < old.sched.lock_len && #[trigger] old.holder_partition(cfg, e) != p
            implies cfg.ceiling(old.sched.lock_res[e] as int) <= self.sched.ceiling by {
            Sched::<NT, NR, NL>::lemma_entry_le_ceiling(cfg, self.sched.lock_res, self.sched.lock_len as int, e);
        }
    }

    /// An event record changes only the log, so a specification stated
    /// against the state after it (`mid`) holds against the state before it
    /// (`old`).
    pub proof fn lemma_same_but_log(&self, mid: &Self, old: &Self, cfg: &Config<NT, NR, NP>, p: int, response: u8, t: int)
        requires mid.sched == old.sched, mid.slots == old.slots, mid.budget == old.budget,
            mid.timing == old.timing, mid.flags_eq(old),
        ensures
            self.others_unchanged(mid, cfg, p) ==> self.others_unchanged(old, cfg, p),
            self.response_applied(mid, cfg, p, response, t) ==> self.response_applied(old, cfg, p, response, t),
    {
        self.lemma_others_same_but_log(mid, old, cfg, p);
        self.lemma_others_same_but_log(mid, old, cfg, cfg.tasks[t].partition as int);
    }

    proof fn lemma_others_same_but_log(&self, mid: &Self, old: &Self, cfg: &Config<NT, NR, NP>, p: int)
        requires mid.sched == old.sched, mid.slots == old.slots, mid.budget == old.budget,
            mid.timing == old.timing, mid.flags_eq(old),
        ensures self.others_unchanged(mid, cfg, p) ==> self.others_unchanged(old, cfg, p),
    {
        if self.others_unchanged(mid, cfg, p) {
            assert forall|u: int| 0 <= u < NT && (#[trigger] cfg.tasks[u].partition as int) != p
                implies self.task_unchanged(old, cfg, u) by {
                assert(self.task_unchanged(mid, cfg, u));
            }
            assert forall|e: int| 0 <= e < old.sched.lock_len && #[trigger] old.holder_partition(cfg, e) != p
                implies e < self.sched.lock_len && self.sched.lock_res[e] == old.sched.lock_res[e]
                    && self.sched.lock_depth[e] == old.sched.lock_depth[e] by {
                assert(mid.holder_partition(cfg, e) == old.holder_partition(cfg, e));
            }
        }
    }

    /// R9.4: distinct Tasks' timed-event slots are distinct, and every slot
    /// lies below the two reserved slots.
    proof fn lemma_slots_apart(cfg: &Config<NT, NR, NP>, t: int, u: int)
        requires cfg.wf(), 0 <= t < NT, 0 <= u < NT, t != u,
        ensures
            cfg.slot_deadline[u] != cfg.slot_deadline[t], cfg.slot_deadline[u] != cfg.slot_budget[t],
            cfg.slot_budget[u] != cfg.slot_deadline[t], cfg.slot_budget[u] != cfg.slot_budget[t],
            cfg.slot_release[u] != NO_SLOT ==> cfg.slot_release[u] != cfg.slot_deadline[t]
                && cfg.slot_release[u] != cfg.slot_budget[t] && cfg.slot_release[u] != cfg.slot_release[t],
            cfg.slot_release[t] != NO_SLOT ==> cfg.slot_release[t] != cfg.slot_deadline[u]
                && cfg.slot_release[t] != cfg.slot_budget[u],
            (cfg.slot_deadline[u] as int) < cfg.slot_count - 2, (cfg.slot_budget[u] as int) < cfg.slot_count - 2,
            cfg.slot_release[u] != NO_SLOT ==> (cfg.slot_release[u] as int) < cfg.slot_count - 2,
    {
        assert(cfg.slots_distinct(t, u));
        assert(cfg.slots_distinct(u, t));
        Self::lemma_slots_own(cfg, u);
    }

    /// R9.4: one Task's slots are distinct from each other.
    proof fn lemma_slots_own(cfg: &Config<NT, NR, NP>, u: int)
        requires cfg.wf(), 0 <= u < NT,
        ensures
            cfg.slot_deadline[u] != cfg.slot_budget[u],
            cfg.slot_release[u] != NO_SLOT ==> cfg.slot_release[u] != cfg.slot_budget[u]
                && cfg.slot_release[u] != cfg.slot_deadline[u] && (cfg.slot_release[u] as int) < cfg.slot_count - 2,
            (cfg.slot_deadline[u] as int) < cfg.slot_count - 2, (cfg.slot_budget[u] as int) < cfg.slot_count - 2,
    {
        assert(cfg.slot_ok(u));
        assert(cfg.task_ok(u));
    }

    /// The preemption stack is `old`'s with Jobs ended from the top only: what
    /// every transition but a dispatch leaves of it (the audit's lead 2.1 and
    /// finding 6, 2026-11-13: Kernel_Arch's level records follow the stack
    /// through this fact, `arch::cm4::entry::arch_matches`).
    pub open spec fn stack_prefix_of(&self, old: &Self) -> bool {
        &&& self.sched.depth <= old.sched.depth
        &&& forall|i: int| 0 <= i < self.sched.depth ==> self.sched.stack[i] == old.sched.stack[i]
    }

    /// DD-10, R14.5, R14.9: the effect of `response` on Partition `p` for an
    /// event of Task `t`, from state `old`, as `apply_response` applies it.
    /// Every response but SAFE_STATE (which stops the whole system, R14.4)
    /// leaves the other Partitions unchanged (`others_unchanged`).
    pub open spec fn response_applied(&self, old: &Self, cfg: &Config<NT, NR, NP>, p: int, response: u8, t: int) -> bool {
        if response == RESP_RECORD_ONLY || response == RESP_RECORD_AND_CONTINUE {
            // Logged by the caller; the Job continues.
            &&& self.sched == old.sched && self.flags_eq(old)
            &&& self.budget == old.budget && self.slots == old.slots && self.timing == old.timing
        } else if response == RESP_END_JOB && old.sched.depth > 0 && old.sched.top() == t && old.sched.top_holds_nothing() {
            &&& self.ended_top(old, cfg)
            &&& self.others_unchanged(old, cfg, cfg.tasks[t].partition as int)
            // The MIT history is kept; the ended Sporadic_Task's MIT window
            // ends as at a Job's return (DD-06; audit finding 7), so its
            // source may be unmasked.
            &&& self.timing.unmasked_only(&old.timing)
        } else if response == RESP_END_JOB || response == RESP_RESTART_PARTITION {
            // END_JOB on a Job holding a Resource escalates (R18.4).
            &&& self.partition_ended(cfg, p)
            &&& self.reinit_partition[p] && self.stop_dma[p]
            &&& self.mit_violations[p] == 0
            &&& self.others_unchanged(old, cfg, p)
            // Releases resume at the next nominal instants; MIT history is kept.
            &&& self.timing == old.timing
        } else if response == RESP_STOP_PARTITION {
            &&& self.partition_ended(cfg, p) && self.stopped[p] && self.stop_dma[p]
            &&& self.others_unchanged(old, cfg, p)
            &&& self.timing == old.timing
        } else {
            self.safe_state && self.no_release() && self.timing == old.timing
        }
    }

    /// The history grew from `old`'s by this entry point's own steps only.
    pub open spec fn history_extends(&self, old: &Self) -> bool {
        super::history::extends(self.history@, old.history@)
    }

    /// The lock stack as a snapshot: the Resources held, bottom to top.
    pub open spec fn locks_now(&self) -> Seq<int> {
        Seq::new(self.sched.lock_len as nat, |e: int| self.sched.lock_res[e] as int)
    }

    /// The last step's lock snapshot (nothing before the first step).
    pub open spec fn locks_recorded(&self) -> Seq<int> {
        super::history::locks_before(self.history@, self.history@.len() as int)
    }

    /// The scheduler's lock stack is the last recorded snapshot: every
    /// lock change is recorded by the entry point that makes it.
    pub open spec fn locks_match(&self) -> bool {
        &&& self.locks_recorded().len() == self.sched.lock_len
        &&& forall|e: int| 0 <= e < self.sched.lock_len ==> #[trigger] self.locks_recorded()[e] == self.sched.lock_res[e]
    }

    /// The executing Task, -1 when no Job is in progress.
    pub open spec fn top_now(&self) -> int {
        if self.sched.depth == 0 { -1 } else { self.sched.top() }
    }

    /// The last recorded step's top is the executing Task.
    pub open spec fn top_match(&self) -> bool {
        super::history::before(self.history@, self.history@.len() as int).top == self.top_now()
    }

    /// The last recorded step's ceiling is the scheduler's mirror (from
    /// `locks_match` and invariant 2).
    pub proof fn lemma_ceiling_recorded(&self, cfg: &Config<NT, NR, NP>)
        requires self.inv(cfg),
        ensures super::history::before(self.history@, self.history@.len() as int).ceiling == self.sched.ceiling as int,
    {
        reveal(super::history::history_wf);
        let h = self.history@;
        let n = h.len() as int;
        super::history::lemma_ceiling_of_array(cfg, self.sched.lock_res, self.sched.lock_len as int);
        if n == 0 {
            assert(self.sched.lock_len == 0);
            assert(self.locks_now() =~= Seq::<int>::empty());
        } else {
            assert(super::history::step_wf(h[n - 1], cfg));
            assert(h[n - 1].locks == self.locks_recorded());
            super::history::lemma_ceiling_of_ext(cfg, self.locks_recorded(), self.locks_now());
        }
    }

    /// `inv` without `locks_match`: the state between a lock change and
    /// the `record` that reports it.
    pub open spec fn inv_unrecorded(&self, cfg: &Config<NT, NR, NP>) -> bool {
        &&& self.sched.inv(cfg)
        &&& self.timing.inv(cfg)
        &&& self.log.wf()
        &&& (cfg.slot_count as int) == NS
        &&& self.now <= cfg.operating_duration
        &&& super::history::history_wf(self.history@, cfg, self.now as int)
        &&& forall|u: int| 0 <= u < NT && #[trigger] self.sched.release[u] == REL_DEFERRED
            ==> cfg.tasks[u].kind == KIND_SPORADIC && cfg.tasks[u].mit_policy == MIT_DEFER
                && self.timing.has_last[u]
                && self.timing.deferred_until[u] as int == self.timing.last_due[u] as int + cfg.tasks[u].period as int
        // Every armed release slot is its Periodic_Task's own (Property 7's link, 2026-11-05).
        &&& self.release_slots_consistent(cfg)
        // Property 9's link (R19.1, 2026-11-05): every effective intake is
        // either one MIT old or still covered by its source's mask.
        &&& self.intakes_linked(cfg)
        // R18.2 (2026-11-05): a reported Overrun is one the account shows.
        &&& self.budget.inv(cfg)
        // 2026-11-15: an armed Budget slot is the executing Job's.
        &&& self.budget_slots_owned(cfg)        // R9.9, R14.4 (2026-12-04): in the safe state no Release is pending
        // or deferred. Until this date a postcondition of the functions
        // that enter it and of nothing after them.
        &&& (self.safe_state ==> self.no_release())
    }

    /// The Budget slot of a Task is armed only while its Job executes (is
    /// on top of the stack): `dispatch` disarms the preempted Job's and
    /// arms the new one's, a Job's end disarms its own and arms the resumed
    /// Job's, and a served slot is disarmed. So a Budget event's timer
    /// entry is always the executing Job's (Verification_Plan 7.3).
    pub open spec fn budget_slots_owned(&self, cfg: &Config<NT, NR, NP>) -> bool {
        forall|u: int| 0 <= u < NT && #[trigger] self.slots.slots[cfg.slot_budget[u] as int].armed
            ==> self.sched.depth > 0 && self.sched.top() == u
    }

    /// The owner of an armed deadline slot `i` (2026-11-25, with
    /// `deadline_slots_owned_but`): the slot names a Task of the
    /// configuration, is that Task's deadline slot, and the Task has a
    /// Release pending or a Job in progress, or is exempt: it is Task
    /// `ext`, or a Task of Partition `exp` (-1 for none).
    pub open spec fn deadline_owner_ok(&self, cfg: &Config<NT, NR, NP>, i: int, ext: int, exp: int) -> bool {
        let t = self.slots.slots[i].task as int;
        &&& t < NT
        &&& cfg.slot_deadline[t] as int == i
        &&& (self.sched.release[t] == REL_PENDING || self.sched.job[t] == JOB_RUNNING || t == ext
            || cfg.tasks[t].partition as int == exp)
    }

    /// Outside the safe state, a timer slot armed with the deadline kind is
    /// the deadline slot of a Task that has a Release pending or a Job in
    /// progress (2026-11-25; the statement of `Sched/Deadline.lean`'s `DG`,
    /// here on the source). So a deadline event has a timer entry only for
    /// a Job with work left: a miss.
    ///
    /// The exemptions are for the three places where the statement is false
    /// for a moment inside one Kernel function: a Job has ended
    /// (`Sched::finish_top`, `Sched::end_job`) and its slot is disarmed a
    /// few statements later, with a record and a log entry in between; the
    /// preempted Jobs of a Partition are marked killed before the
    /// Partition's Releases are cleared and their slots disarmed. For that
    /// reason it is not a clause of `inv`, which those statements in between
    /// require: it is carried beside it, kept by every function of the
    /// Kernel with no exemption before or after (`deadline_kept`).
    ///
    /// The safe state is excluded: `enter_safe_state` drops every Release
    /// and disarms no slot (no Job is dispatched there, and Kernel_Arch
    /// stops the time base).
    pub open spec fn deadline_slots_owned_but(&self, cfg: &Config<NT, NR, NP>, ext: int, exp: int) -> bool {
        !self.safe_state ==> forall|i: int| 0 <= i < NS && (#[trigger] self.slots.slots[i]).armed
            && self.slots.slots[i].kind == SLOT_DEADLINE ==> self.deadline_owner_ok(cfg, i, ext, exp)
    }

    /// `deadline_slots_owned_but` with no Task exempt: what holds between
    /// the Kernel's functions.
    pub open spec fn deadline_slots_owned(&self, cfg: &Config<NT, NR, NP>) -> bool {
        self.deadline_slots_owned_but(cfg, -1, -1)
    }

    /// The function from `old` to `self` keeps `deadline_slots_owned`.
    pub open spec fn deadline_kept(&self, old: &Self, cfg: &Config<NT, NR, NP>) -> bool {
        old.deadline_slots_owned(cfg) ==> self.deadline_slots_owned(cfg)
    }

    /// The same under every exemption: for the functions called while a
    /// Task is exempt (they change no slot, Release or Job).
    pub open spec fn deadline_kept_but(&self, old: &Self, cfg: &Config<NT, NR, NP>) -> bool {
        forall|a: int, b: int| #[trigger] old.deadline_slots_owned_but(cfg, a, b) ==> self.deadline_slots_owned_but(cfg, a, b)
    }

    /// No Task's Budget slot is armed: the state between the disarm of the
    /// executing Job's slot and the arming of the next one's.
    pub open spec fn no_budget_slot_armed(&self, cfg: &Config<NT, NR, NP>) -> bool {
        forall|u: int| 0 <= u < NT ==> !#[trigger] self.slots.slots[cfg.slot_budget[u] as int].armed
    }

    /// Property 9's link from the history to the mask (R19.1, DD-06): for
    /// every effective intake of Sporadic_Task `t` recorded at instant `a`,
    /// either one MIT has elapsed since `a`, or the source is masked with
    /// the mask lasting to at least `a + MIT`. An intake records itself
    /// masked for one MIT (`intake_release`), the mask is lifted only once
    /// `mask_until` has passed (`end_mit_window`, the unmask slot), and the
    /// instant only grows: so a source whose mask is lifted has had no
    /// effective intake for one MIT, which `record` turns into
    /// `intakes_spaced` over the run (`lemma_intake_spacing_over_run`).
    pub open spec fn intakes_linked(&self, cfg: &Config<NT, NR, NP>) -> bool {
        forall|t: int, k: int| 0 <= t < NT && #[trigger] super::history::intake_step_in(self.history@, k, t)
            ==> self.now as int >= self.history@[k].at + cfg.tasks[t].period as int
                || (self.timing.masked[t] && self.timing.mask_until[t] as int >= self.history@[k].at + cfg.tasks[t].period as int)
    }

    /// `intakes_linked` after the source of `t` is masked for one MIT from
    /// now, from a state `m0` that satisfied `inv` with the same instant,
    /// the same history (or that history with one step that is no intake),
    /// and the other sources' masks unchanged.
    pub proof fn lemma_intakes_linked_after_mask(m0: &Self, cur: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires m0.inv(cfg), 0 <= t < NT, cur.now == m0.now,
            cur.history_extends(m0), cur.history@.len() <= m0.history@.len() + 1,
            cur.history@.len() > m0.history@.len() ==> cur.history@[m0.history@.len() as int].kind != ST_INTAKE,
            cur.timing.masked[t], cur.timing.mask_until[t] as int >= cur.now as int + cfg.tasks[t].period as int,
            forall|u: int| 0 <= u < NT && u != t ==> cur.timing.masked[u] == m0.timing.masked[u] && cur.timing.mask_until[u] == m0.timing.mask_until[u],
        ensures cur.intakes_linked(cfg),
    {
        assert forall|u: int, k: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(cur.history@, k, u)
            implies cur.now as int >= cur.history@[k].at + cfg.tasks[u].period as int
                || (cur.timing.masked[u] && cur.timing.mask_until[u] as int >= cur.history@[k].at + cfg.tasks[u].period as int) by {
            assert(k < m0.history@.len());
            assert(cur.history@[k] == m0.history@[k]);
            assert(super::history::intake_step_in(m0.history@, k, u));
            if u == t {
                super::history::lemma_step_at_bounded(m0.history@, cfg, m0.now as int, k);
            }
        }
    }

    /// `intakes_linked` after the mask of `t` is lifted (or left) at an
    /// instant at or past `mask_until`, nothing else changed.
    pub proof fn lemma_intakes_linked_unmask(&self, before: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires before.intakes_linked(cfg), 0 <= t < NT, self.now == before.now, self.history@ == before.history@,
            self.timing.mask_until == before.timing.mask_until,
            forall|u: int| 0 <= u < NT && u != t ==> self.timing.masked[u] == before.timing.masked[u],
            !self.timing.masked[t] ==> before.timing.masked[t] ==> self.now >= before.timing.mask_until[t],
        ensures self.intakes_linked(cfg),
    {
        assert forall|u: int, k: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(self.history@, k, u)
            implies self.now as int >= self.history@[k].at + cfg.tasks[u].period as int
                || (self.timing.masked[u] && self.timing.mask_until[u] as int >= self.history@[k].at + cfg.tasks[u].period as int) by {
            assert(super::history::intake_step_in(before.history@, k, u));
        }
    }

    /// An effective intake of `t` finds every earlier effective intake of
    /// `t` one MIT old: the source was unmasked at `m0`, so `intakes_linked`
    /// leaves only that disjunct; `cur` may have recorded one step since.
    pub proof fn lemma_intake_entry_spaced(m0: &Self, cur: &Self, cfg: &Config<NT, NR, NP>, t: int)
        requires m0.inv(cfg), 0 <= t < NT, !m0.timing.masked[t], cur.now == m0.now,
            cur.history_extends(m0), cur.history@.len() <= m0.history@.len() + 1,
            cur.history@.len() > m0.history@.len() ==> cur.history@[m0.history@.len() as int].kind != ST_INTAKE,
        ensures forall|k: int| 0 <= k < cur.history@.len() && #[trigger] cur.history@[k].kind == ST_INTAKE && cur.history@[k].task == t && cur.history@[k].arg < 8
            ==> cur.history@[k].at + cfg.tasks[t].period as int <= cur.now as int,
    {
        assert forall|k: int| 0 <= k < cur.history@.len() && #[trigger] cur.history@[k].kind == ST_INTAKE && cur.history@[k].task == t && cur.history@[k].arg < 8
            implies cur.history@[k].at + cfg.tasks[t].period as int <= cur.now as int by {
            assert(k < m0.history@.len());
            assert(cur.history@[k] == m0.history@[k]);
            assert(super::history::intake_step_in(m0.history@, k, t));
        }
    }

    /// The step `record` would append now.
    pub open spec fn step_now(&self, kind: u8, task: int, arg: int) -> Step {
        Step { kind, task, at: self.now as int, arg, locks: self.locks_now(), ceiling: self.sched.ceiling as int, top: self.top_now() }
    }

    /// The last recorded top, from a state `before` with the same history
    /// and the same executing Task (the Sched operation kept the stack).
    pub proof fn lemma_top_kept(&self, before: &Self, cfg: &Config<NT, NR, NP>)
        requires before.inv(cfg), self.history@ == before.history@, self.top_now() == before.top_now(),
        ensures super::history::before(self.history@, self.history@.len() as int).top == self.top_now(),
    {
    }

    // The lock-snapshot relation `record` requires, from the scheduler
    // postconditions of the change since `before` (a state with
    // `locks_match`, the last one recorded). Kept out of the entry points
    // so that their own proofs stay within the resource limit.

    /// A Job end released a suffix (`Sched::end_job`, `finish_top`).
    pub proof fn lemma_rel_shrink(&self, before: &Self, kind: u8, task: int, arg: int)
        requires before.locks_match(), self.history@ == before.history@, kind == ST_END || kind == ST_KILL,
            self.sched.lock_len <= before.sched.lock_len, self.sched.lock_res == before.sched.lock_res,
        ensures super::history::step_rel(self.locks_recorded(), self.step_now(kind, task, arg)),
    {
        let s = self.step_now(kind, task, arg);
        assert(self.locks_recorded() == before.locks_recorded());
        assert forall|e: int| 0 <= e < s.locks.len() implies #[trigger] s.locks[e] == self.locks_recorded()[e] by {
            assert(s.locks[e] == self.sched.lock_res[e] as int);
            assert(before.locks_recorded()[e] == before.sched.lock_res[e] as int);
        }
    }

    /// A lock pushed `r` (`Sched::lock` with `ok`).
    pub proof fn lemma_rel_lock(&self, before: &Self, task: int, r: int)
        requires before.locks_match(), self.history@ == before.history@,
            self.sched.lock_len == before.sched.lock_len + 1,
            forall|e: int| 0 <= e < before.sched.lock_len ==> self.sched.lock_res[e] == before.sched.lock_res[e],
            self.sched.lock_res[before.sched.lock_len as int] as int == r,
        ensures super::history::step_rel(self.locks_recorded(), self.step_now(ST_LOCK, task, r)),
    {
        let s = self.step_now(ST_LOCK, task, r);
        assert(self.locks_recorded() == before.locks_recorded());
        assert forall|e: int| 0 <= e < before.sched.lock_len implies #[trigger] s.locks[e] == self.locks_recorded()[e] by {
            assert(s.locks[e] == self.sched.lock_res[e] as int);
            assert(before.locks_recorded()[e] == before.sched.lock_res[e] as int);
        }
        assert(s.locks.last() == self.sched.lock_res[before.sched.lock_len as int] as int);
    }

    /// An unlock popped `r` (`Sched::unlock` with `ok`).
    pub proof fn lemma_rel_unlock(&self, before: &Self, task: int, r: int)
        requires before.locks_match(), self.history@ == before.history@, before.sched.lock_len >= 1,
            self.sched.lock_len == before.sched.lock_len - 1, self.sched.lock_res == before.sched.lock_res,
            before.sched.lock_res[before.sched.lock_len - 1] as int == r,
        ensures super::history::step_rel(self.locks_recorded(), self.step_now(ST_UNLOCK, task, r)),
    {
        let s = self.step_now(ST_UNLOCK, task, r);
        assert(self.locks_recorded() == before.locks_recorded());
        assert forall|e: int| 0 <= e < s.locks.len() implies #[trigger] s.locks[e] == self.locks_recorded()[e] by {
            assert(s.locks[e] == self.sched.lock_res[e] as int);
            assert(before.locks_recorded()[e] == before.sched.lock_res[e] as int);
        }
        assert(self.locks_recorded().last() == before.sched.lock_res[before.sched.lock_len - 1] as int);
    }

    /// One step, performed now, appended to the ghost history (task 4.11):
    /// `post` is `pre` with the step pushed and nothing else changed. The
    /// entry points extend the history in a `proof` block and call this
    /// lemma (2026-11-15: until then an executable `record` took the step's
    /// Task and argument as `Ghost` arguments, which the erased build turns
    /// into closures; Verification_Plan 7.3).
    proof fn lemma_record(pre: &Self, post: &Self, cfg: &Config<NT, NR, NP>, kind: u8, task: int, arg: int)
        requires pre.inv_unrecorded(cfg), ST_DISPATCH <= kind <= ST_RESTART, 0 <= task < NT, 0 <= arg,
            (kind == ST_LOCK || kind == ST_UNLOCK) ==> arg < NR,
            (kind == ST_VIOLATION || kind == ST_RESTART) ==> arg < NP,
            // R10.4: every Partition's count is linked to the history this
            // step extends: a violation step was counted, a restart step
            // reset the count, any other step changed no count.
            forall|p: int| 0 <= p < NP ==> #[trigger] pre.mit_violations[p] as int
                == Self::saturated(if kind == ST_RESTART && p == arg { 0 }
                    else if kind == ST_VIOLATION && p == arg { super::history::violations_since_restart(pre.history@, p) + 1 }
                    else { super::history::violations_since_restart(pre.history@, p) }),
            // Property 9 (R19.1): an effective intake is recorded with its
            // source masked for one MIT from now, one MIT after every
            // earlier effective intake of the Task.
            kind == ST_INTAKE && arg < 8
                ==> pre.timing.masked[task]
                    && pre.timing.mask_until[task] as int >= pre.now as int + cfg.tasks[task].period as int
                    && forall|k: int| 0 <= k < pre.history@.len() && #[trigger] pre.history@[k].kind == ST_INTAKE
                        && pre.history@[k].task == task && pre.history@[k].arg < 8
                        ==> pre.history@[k].at + cfg.tasks[task].period as int <= pre.now as int,
            // The lock change since the last step is the one this kind reports.
            super::history::step_rel(pre.locks_recorded(), pre.step_now(kind, task, arg)),
            // The top follows from the last recorded one by this kind (task 4.12).
            super::history::top_rel(super::history::before(pre.history@, pre.history@.len() as int), pre.step_now(kind, task, arg), cfg),
            // The MIT state of every Task this step does not release is linked
            // to the history (task 4.14) ...
            forall|u: int| 0 <= u < NT && !(kind == ST_RELEASE && u == task) ==> #[trigger] pre.release_match(cfg, u),
            // ... and a Release of a Sporadic_Task is the one `last_due` now
            // records, one MIT after every Release of that Task so far.
            kind == ST_RELEASE && cfg.tasks[task].kind == KIND_SPORADIC
                ==> pre.timing.has_last[task] && pre.timing.last_due[task] as int == arg
                    && forall|k: int| 0 <= k < pre.history@.len() && #[trigger] pre.history@[k].kind == ST_RELEASE
                        && pre.history@[k].task == task
                        ==> pre.history@[k].arg + cfg.tasks[task].period as int <= arg,
            post.history@ == pre.history@.push(pre.step_now(kind, task, arg)),
            post.sched == pre.sched, post.timing == pre.timing, post.slots == pre.slots,
            post.budget == pre.budget, post.log == pre.log, post.stopped == pre.stopped,
            post.mit_violations == pre.mit_violations, post.safe_state == pre.safe_state,
            post.started == pre.started, post.now == pre.now,
            post.reinit_partition == pre.reinit_partition, post.stop_dma == pre.stop_dma,
        ensures post.stack_prefix_of(pre),
            post.inv(cfg), post.history_extends(pre),
    {
        let s = pre.step_now(kind, task, arg);
        // The snapshot's Resources are the scheduler's (invariant 3) and
        // its ceiling the scheduler's mirror (invariant 2).
        super::history::lemma_ceiling_of_array(cfg, pre.sched.lock_res, pre.sched.lock_len as int);
        assert(super::history::step_wf(s, cfg));
        let p = pre.history@.push(s);
        assert(super::history::locks_before(p, pre.history@.len() as int) == pre.locks_recorded());
        assert(super::history::intake_spaced_after(pre.history@, s, cfg));
        super::history::lemma_history_push(pre.history@, s, cfg, pre.now as int);
        let h = pre.history@;
        let p = post.history@;
        // R10.4's link holds of the extended history (the count moved
        // as this step's kind says).
        assert forall|q: int| 0 <= q < NP implies #[trigger] post.mit_violations[q] as int
            == Self::saturated(super::history::violations_since_restart(p, q)) by {
            super::history::lemma_violations_push(h, s, q);
        }
        // Property 9's link holds of the extended history: the old
        // intakes by the old link (nothing else changed), the new step
        // by this record's requires when it is an effective intake.
        assert forall|u: int, k: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(p, k, u)
            implies post.now as int >= p[k].at + cfg.tasks[u].period as int
                || (post.timing.masked[u] && post.timing.mask_until[u] as int >= p[k].at + cfg.tasks[u].period as int) by {
            if k < h.len() {
                assert(p[k] == h[k]);
                assert(super::history::intake_step_in(h, k, u));
            } else {
                assert(p[k] == s);
            }
        }
        let has_last = post.timing.has_last;
        let last_due = post.timing.last_due;
        assert forall|u: int| 0 <= u < NT implies #[trigger] Self::release_match_in(p, has_last, last_due, cfg, u) by {
            if cfg.tasks[u].kind == KIND_SPORADIC {
                if kind == ST_RELEASE && u == task {
                    assert forall|k: int| #[trigger] Self::release_step_in(p, k, u)
                        implies has_last[u] && p[k].arg <= last_due[u] as int by {
                        if k < h.len() {
                            assert(p[k] == h[k]);
                            assert(h[k].kind == ST_RELEASE && h[k].task == task);
                        } else {
                            assert(p[k] == s);
                        }
                    }
                    assert(p[h.len() as int] == s);
                    assert(Self::release_step_in(p, h.len() as int, u) && p[h.len() as int].arg == last_due[u] as int);
                } else {
                    assert(pre.release_match(cfg, u));
                    assert(Self::release_match_in(h, has_last, last_due, cfg, u));
                    assert forall|k: int| #[trigger] Self::release_step_in(p, k, u)
                        implies has_last[u] && p[k].arg <= last_due[u] as int by {
                        if k < h.len() {
                            assert(p[k] == h[k]);
                            assert(Self::release_step_in(h, k, u));
                        } else {
                            assert(p[k] == s);
                        }
                    }
                    if has_last[u] {
                        let k = choose|k: int| #[trigger] Self::release_step_in(h, k, u) && h[k].arg == last_due[u] as int;
                        assert(p[k] == h[k]);
                        assert(Self::release_step_in(p, k, u) && p[k].arg == last_due[u] as int);
                    }
                }
            }
        }
        reveal(Kernel::releases_linked);
    }

    /// The empty ghost history. Its own function (2026-11-15) so that `new`
    /// constructs no `Ghost` value itself: the erased build turns the
    /// construction into a closure, which Aeneas does not translate
    /// (Verification_Plan 7.3).
    ///
    /// Two bodies since 2026-11-20. Under Verus (`verus_keep_ghost`) the
    /// function is the verified one. In every other build `Ghost` is a
    /// zero-sized marker and the body constructs it directly, with no
    /// closure, so that the Lean translation has this function's body too
    /// and `Kernel::new` is proven to return there without an assumption.
    #[cfg(verus_keep_ghost)]
    fn no_history() -> (h: Ghost<Seq<Step>>)
        ensures h@ == Seq::<Step>::empty(),
    {
        Ghost(Seq::<Step>::empty())
    }

    #[cfg(not(verus_keep_ghost))]
    fn no_history() -> Ghost<Seq<Step>> {
        Ghost::assume_new()
    }

    /// Init: everything idle, no Release before `start` (PR-34, R12.4).
    pub fn new(cfg: &Config<NT, NR, NP>) -> (k: Self)
        requires cfg.wf(), NL <= 255, 0 < NE < 0x4000_0000, (cfg.slot_count as int) == NS,
        ensures k.inv(cfg), !k.started, !k.safe_state, k.sched.depth == 0, k.history@ == Seq::<Step>::empty(),
            k.deadline_slots_owned(cfg),
    {
        proof {
            super::history::lemma_history_empty(cfg, 0);
        }
        let k = Kernel {
            sched: Sched::new(cfg),
            timing: Timing::new(cfg),
            slots: Slots::new(),
            budget: Budget::new(),
            log: Log::new(),
            stopped: [false; NP],
            mit_violations: [0; NP],
            reinit_partition: [false; NP],
            stop_dma: [false; NP],
            safe_state: false,
            started: false,
            now: 0,
            history: Self::no_history(),
        };
        proof {
            // Nothing recorded, nothing accepted: the link holds vacuously.
            let h = Seq::<Step>::empty();
            assert forall|u: int| 0 <= u < NT implies #[trigger] Self::release_match_in(h, k.timing.has_last, k.timing.last_due, cfg, u) by {
                assert forall|j: int| !(#[trigger] Self::release_step_in(h, j, u)) by {}
            }
            reveal(Kernel::releases_linked);
            assert(k.top_now() == -1);
            assert forall|i: int| 0 <= i < NS implies !k.slots.slots[i].armed by {
                assert(!k.slots.armed(i));
            }
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
                implies !k.slots.slots[cfg.slot_release[u] as int].armed by {
                assert(cfg.slot_ok(u));
            }
            assert(k.release_slots_consistent(cfg));
            assert forall|u: int| 0 <= u < NT implies !#[trigger] k.slots.slots[cfg.slot_budget[u] as int].armed by {
                assert(cfg.slot_ok(u));
                assert(!k.slots.armed(cfg.slot_budget[u] as int));
            }
            assert forall|u: int, j: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(k.history@, j, u) implies false by {}
            assert forall|p: int| 0 <= p < NP implies #[trigger] k.mit_violations[p] as int
                == Self::saturated(super::history::violations_since_restart(k.history@, p)) by {
                assert(super::history::violations_since_restart(k.history@, p) == 0);
            }
        }
        k
    }

    /// Init in place (2026-11-27): the state `new` returns, written field
    /// by field into the Kernel's own storage. `new` builds the whole
    /// value before it is stored; for the demo's sizes that is 1,696 bytes
    /// of the caller's frame (the boot's, on the main stack), where this
    /// needs the largest one field's. The fields are computed by the same
    /// constructors in the same order, and the statement is `new`'s.
    pub fn init(&mut self, cfg: &Config<NT, NR, NP>)
        requires cfg.wf(), NL <= 255, 0 < NE < 0x4000_0000, (cfg.slot_count as int) == NS,
        ensures final(self).inv(cfg), !final(self).started, !final(self).safe_state, final(self).sched.depth == 0,
            final(self).history@ == Seq::<Step>::empty(),
            final(self).deadline_slots_owned(cfg),
    {
        proof {
            super::history::lemma_history_empty(cfg, 0);
        }
        self.sched = Sched::new(cfg);
        self.timing = Timing::new(cfg);
        self.slots = Slots::new();
        self.budget = Budget::new();
        self.log = Log::new();
        self.stopped = [false; NP];
        self.mit_violations = [0; NP];
        self.reinit_partition = [false; NP];
        self.stop_dma = [false; NP];
        self.safe_state = false;
        self.started = false;
        self.now = 0;
        self.history = Self::no_history();
        proof {
            // Nothing recorded, nothing accepted: the link holds vacuously.
            let h = Seq::<Step>::empty();
            assert forall|u: int| 0 <= u < NT implies #[trigger] Self::release_match_in(h, self.timing.has_last, self.timing.last_due, cfg, u) by {
                assert forall|j: int| !(#[trigger] Self::release_step_in(h, j, u)) by {}
            }
            reveal(Kernel::releases_linked);
            assert(self.top_now() == -1);
            assert forall|i: int| 0 <= i < NS implies !self.slots.slots[i].armed by {
                assert(!self.slots.armed(i));
            }
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
                implies !self.slots.slots[cfg.slot_release[u] as int].armed by {
                assert(cfg.slot_ok(u));
            }
            assert(self.release_slots_consistent(cfg));
            assert forall|u: int| 0 <= u < NT implies !#[trigger] self.slots.slots[cfg.slot_budget[u] as int].armed by {
                assert(cfg.slot_ok(u));
                assert(!self.slots.armed(cfg.slot_budget[u] as int));
            }
            assert forall|u: int, j: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(self.history@, j, u) implies false by {}
            assert forall|p: int| 0 <= p < NP implies #[trigger] self.mit_violations[p] as int
                == Self::saturated(super::history::violations_since_restart(self.history@, p)) by {
                assert(super::history::violations_since_restart(self.history@, p) == 0);
            }
        }
    }

    // ------------------------------------------------------------ helpers

    fn push_event(&mut self, cfg: &Config<NT, NR, NP>, kind: u8, task: u8, partition: u8, prs: u64, detail: u32)
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept_but(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).sched == old(self).sched, final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).stopped == old(self).stopped,
            final(self).mit_violations == old(self).mit_violations, final(self).safe_state == old(self).safe_state,
            final(self).started == old(self).started, final(self).now == old(self).now,
            final(self).reinit_partition == old(self).reinit_partition, final(self).stop_dma == old(self).stop_dma,
            // R14.6 (2026-11-16): the event is the log's newest entry, with
            // its kind, Task and Partition as given.
            final(self).log.view().len() > 0,
            final(self).log.view().last().kind == kind && final(self).log.view().last().task == task
                && final(self).log.view().last().partition == partition,
            // R14.6 (the audit's low finding 1, 2026-12-05): its instant
            // is the Kernel's reading of the time base, which every entry
            // shell but the handlers of last resort takes before its core
            // (`observe_core`, since 2026-12-03).
            final(self).log.view().last().instant == old(self).now,
    {
        let instant = self.now;
        self.log.push(Event { kind, task, partition, prs, instant, detail });
    }

    /// Records an event against Task `t` and its Partition with no response
    /// (R40.5: a send that found its buffer full is reported to the
    /// Health_Monitor and attributed to the sending Partition; task 21.2).
    pub fn record_event(&mut self, cfg: &Config<NT, NR, NP>, kind: u8, t: u8)
        requires old(self).inv(cfg), (t as int) < NT,
        ensures final(self).deadline_kept_but(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).sched == old(self).sched, final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).stopped == old(self).stopped,
            final(self).safe_state == old(self).safe_state, final(self).now == old(self).now,
            // R40.5 (2026-11-16): the event is the log's newest entry,
            // against Task `t` and `t`'s own Partition.
            final(self).log.view().len() > 0,
            final(self).log.view().last().kind == kind && final(self).log.view().last().task == t
                && final(self).log.view().last().partition == cfg.tasks[t as int].partition,
    {
        proof {
            assert(cfg.task_ok(t as int));
        }
        self.push_event(cfg, kind, t, cfg.tasks[t as usize].partition, 1u64 << 14, 0);
    }

    /// `self` is `old` but for the reading of the time base, which is not
    /// earlier (2026-12-03): what an observation leaves of the Kernel.
    pub open spec fn observed_from(&self, old: &Self) -> bool {
        &&& self.now >= old.now
        &&& self.sched == old.sched && self.timing == old.timing && self.slots == old.slots
        &&& self.budget == old.budget && self.log == old.log && self.stopped == old.stopped
        &&& self.mit_violations == old.mit_violations && self.reinit_partition == old.reinit_partition
        &&& self.stop_dma == old.stop_dma && self.safe_state == old.safe_state && self.started == old.started
        &&& self.history@ == old.history@
    }

    /// The reading of a handler of last resort (2026-12-06; the audit's low
    /// finding 1, what was left of it): the Kernel's reading is brought up
    /// to `reading` when that is later by no more than the time base's own
    /// 32 bits, and nothing else changes. It asks nothing of the state
    /// (the handler may have been taken in the middle of an update), so it
    /// is not `observe`; the span is the guard against a reading taken
    /// while the extension of the time base was itself being updated. Until
    /// this date the event of a HardFault or of a panic in Kernel code
    /// carried the instant of the entry before it.
    pub fn observe_last(&mut self, reading: u64)
        ensures
            final(self).now == (if reading > old(self).now && reading - old(self).now <= 0xFFFF_FFFF { reading } else { old(self).now }),
            final(self).now >= old(self).now,
            final(self).sched == old(self).sched, final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).log == old(self).log, final(self).stopped == old(self).stopped,
            final(self).mit_violations == old(self).mit_violations, final(self).reinit_partition == old(self).reinit_partition,
            final(self).stop_dma == old(self).stop_dma, final(self).safe_state == old(self).safe_state,
            final(self).started == old(self).started, final(self).history@ == old(self).history@,
    {
        if reading > self.now && reading - self.now <= 0xFFFF_FFFF {
            self.now = reading;
        }
    }

    /// Advances the observed instant (monotone; Kernel_Arch reads the time base).
    pub fn observe(&mut self, cfg: &Config<NT, NR, NP>, now: u64)
        requires old(self).inv(cfg), now <= cfg.operating_duration,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            // 2026-12-03: nothing but the reading changes.
            final(self).observed_from(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).now == (if now > old(self).now { now } else { old(self).now }),
            final(self).sched == old(self).sched, final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).started == old(self).started, final(self).safe_state == old(self).safe_state,
            final(self).budget == old(self).budget, final(self).stopped == old(self).stopped,
            final(self).mit_violations == old(self).mit_violations,
            final(self).reinit_partition == old(self).reinit_partition, final(self).stop_dma == old(self).stop_dma,
    {
        if now > self.now {
            proof {
                super::history::lemma_history_later(self.history@, cfg, self.now as int, now as int);
            }
            self.now = now;
            proof {
                // Property 9's link: a later instant keeps every effective intake one MIT old or masked.
                assert forall|u: int, k: int| 0 <= u < NT && #[trigger] super::history::intake_step_in(self.history@, k, u)
                    implies self.now as int >= self.history@[k].at + cfg.tasks[u].period as int
                        || (self.timing.masked[u] && self.timing.mask_until[u] as int >= self.history@[k].at + cfg.tasks[u].period as int) by {
                    assert(super::history::intake_step_in(old(self).history@, k, u));
                }
            }
        }
    }

    /// PR-34: Init and the checks of Requirement 12 are complete. Arms the
    /// first release of every Periodic_Task, the end-of-operation slot, and
    /// the housekeeping slot.
    ///
    /// Audit of 2026-12-20 (low; the text said "instant 0 is now" until
    /// 2026-12-22): the instant of this call is not instant 0 of the time
    /// base. This function neither reads nor rebases it; Kernel_Arch
    /// starts the counter. Until the audit of 2026-12-22 (M6) it did so in
    /// the boot (`boot_core`), so that the boot's remaining steps lay
    /// between instant 0 and this call and a first Release with a smaller
    /// offset was late by them; since then the shell of the start
    /// (`start_shell`) starts the counter as its last step before the
    /// entry that makes this call, and what lies between instant 0 and
    /// this call is that entry's first steps. The offsets, the end of the
    /// operating duration and the housekeeping instants count from the
    /// counter's start. R9.1 as amended on 2026-12-22: instant 0 is the
    /// start of the time base, and a Release whose nominal instant
    /// precedes this call is made effective once Releases are enabled,
    /// its nominal instant and deadline unchanged.
    pub fn start(&mut self, cfg: &Config<NT, NR, NP>)
        requires old(self).inv(cfg), !old(self).started,
        ensures final(self).deadline_kept(old(self), cfg), final(self).inv(cfg), final(self).history_extends(old(self)), final(self).started,
            // No Release is made here: Releases begin when their events fire (PR-34).
            final(self).sched == old(self).sched, final(self).timing == old(self).timing,
            final(self).budget == old(self).budget,
            final(self).safe_state == old(self).safe_state, final(self).stopped == old(self).stopped,
            final(self).now == old(self).now,
            // R9.1, R9.3: the first Release of every Periodic_Task is armed at its nominal instant.
            forall|u: int| 0 <= u < NT && cfg.tasks[u].kind == KIND_PERIODIC ==> final(self).release_armed(cfg, u),
            // R9.9: the end of the operating duration is armed.
            final(self).end_armed(cfg),
            final(self).mit_spaced(old(self), cfg),
    {
        let mut t: usize = 0;
        while t < NT
            invariant self.inv(cfg), self.history_extends(old(self)), t <= NT, (cfg.slot_count as int) == NS, !self.started,
                self.deadline_kept(old(self), cfg),
                self.sched == old(self).sched, self.timing == old(self).timing, self.budget == old(self).budget,
                self.flags_eq(old(self)),
                forall|u: int| #![trigger cfg.slot_release[u]]
                    0 <= u < t && cfg.tasks[u].kind == KIND_PERIODIC ==> self.release_armed(cfg, u),
            decreases NT - t,
        {
            proof {
                // Release slots of distinct Periodic_Tasks are distinct.
                assert forall|u: int| 0 <= u < t && cfg.tasks[u].kind == KIND_PERIODIC
                    implies (cfg.slot_release[u] as int) < NS && cfg.slot_release[u] != cfg.slot_release[t as int] by {
                    assert(cfg.slot_ok(u));
                    assert(cfg.slots_distinct(u, t as int));
                }
            }
            if cfg.tasks[t].kind == KIND_PERIODIC {
                proof {
                    assert(cfg.slot_ok(t as int));
                }
                let slot = cfg.slot_release[t] as usize;
                let at = self.timing.nominal[t];
                let ghost before = *self;
                self.slots.arm(slot, at, SLOT_RELEASE, t as u8);
                proof {
                    Self::lemma_consistent_arm_release(&before, self, cfg, t as int);
                    Self::lemma_release_slot_apart(cfg, t as int);
                    Self::lemma_owned_other(&before, self, cfg, slot as int);
                }
            }
            t = t + 1;
        }
        proof {
            // Release slots lie below the two reserved slots.
            assert forall|u: int| 0 <= u < NT && cfg.tasks[u].kind == KIND_PERIODIC
                implies (cfg.slot_release[u] as int) < cfg.slot_count - 2 by {
                assert(cfg.slot_ok(u));
            }
        }
        let end = (cfg.slot_count - 2) as usize;
        let ghost b1 = *self;
        self.slots.arm(end, cfg.operating_duration, SLOT_END, 0xFF);
        proof {
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
                implies (cfg.slot_release[u] as int) != end as int by {
                assert(cfg.slot_ok(u));
            }
            assert forall|u: int| 0 <= u < NT implies (#[trigger] cfg.slot_budget[u] as int) != end as int by {
                assert(cfg.slot_ok(u));
            }
            Self::lemma_consistent_arm_other(&b1, self, cfg, end as int);
        }
        let hk = (cfg.slot_count - 1) as usize;
        let hk_at = if HOUSEKEEPING_PERIOD < cfg.operating_duration { HOUSEKEEPING_PERIOD } else { cfg.operating_duration };
        let ghost b2 = *self;
        self.slots.arm(hk, hk_at, SLOT_HOUSEKEEPING, 0xFF);
        proof {
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
                implies (cfg.slot_release[u] as int) != hk as int by {
                assert(cfg.slot_ok(u));
            }
            assert forall|u: int| 0 <= u < NT implies (#[trigger] cfg.slot_budget[u] as int) != hk as int by {
                assert(cfg.slot_ok(u));
            }
            Self::lemma_consistent_arm_other(&b2, self, cfg, hk as int);
        }
        self.started = true;
    }

    // ------------------------------------------------- dispatch stub entry and exit

    /// Dispatch stub entry: the NVIC took Task `t`'s vector, so `t` is
    /// eligible (Property 1 over the Hardware_Model); the preempted Job (if
    /// any) is charged the cycles it consumed since it last resumed. Arms
    /// the Budget event of `t`.
    pub fn dispatch(&mut self, cfg: &Config<NT, NR, NP>, t: u8, preempted_cycles: u32)
        requires old(self).inv(cfg), (t as int) < NT, old(self).sched.eligible(cfg, t as int), old(self).started,
        ensures final(self).deadline_kept(old(self), cfg), final(self).inv(cfg), final(self).history_extends(old(self)),
            // `Sched::start` lifted (Property 1 start, R7.1, R7.2).
            final(self).sched.depth == old(self).sched.depth + 1,
            final(self).sched.top() == t as int,
            final(self).sched.job[t as int] == JOB_RUNNING,
            final(self).sched.release[t as int] == REL_NONE,
            forall|u: int| 0 <= u < NT && u != t ==> final(self).sched.job[u] == old(self).sched.job[u]
                && final(self).sched.release[u] == old(self).sched.release[u],
            forall|i: int| 0 <= i < old(self).sched.depth ==> final(self).sched.stack[i] == old(self).sched.stack[i],
            final(self).sched.ceiling == old(self).sched.ceiling,
            final(self).sched.lock_len == old(self).sched.lock_len,
            final(self).sched.lock_res == old(self).sched.lock_res,
            final(self).sched.lock_depth == old(self).sched.lock_depth,
            // Property 10 attribution (R18.1): the preempted Job is charged its
            // segment, the new Job starts from zero, no other account changes.
            final(self).budget.used[t as int] == 0,
            old(self).sched.depth > 0 ==> final(self).budget.used[old(self).sched.top()]
                == super::budget::charged(old(self).budget.used[old(self).sched.top()], preempted_cycles),
            forall|u: int| 0 <= u < NT && u != t && (old(self).sched.depth == 0 || u != old(self).sched.top())
                ==> final(self).budget.used[u] == old(self).budget.used[u],
            // R18.2: the new Job's Budget event is armed; R9.6: its deadline
            // check refers to the Release it serves.
            final(self).slots.armed(cfg.slot_budget[t as int] as int),
            // 2026-11-14: the preempted Job's Budget event is not left armed
            // (no stale timer entry while the preempting Job executes).
            old(self).sched.depth > 0 ==> !final(self).slots.armed(cfg.slot_budget[old(self).sched.top()] as int),
            final(self).timing.job_due[t as int] == old(self).timing.due[t as int],
            final(self).flags_eq(old(self)),
            final(self).timing.has_last == old(self).timing.has_last,
            final(self).timing.last_due == old(self).timing.last_due,
            final(self).mit_spaced(old(self), cfg),
    {
        proof {
            // The executing Job is in progress and `t` is not, so they differ.
            if self.sched.depth > 0 {
                assert(self.sched.in_progress(self.sched.top()));
                assert(self.sched.top() != t as int);
            }
        }
        if self.sched.depth > 0 {
            let prev = self.sched.stack[self.sched.depth - 1];
            self.budget.charge(prev, preempted_cycles);
            // 2026-11-14: the preempted Job's Budget event is disarmed (it is
            // armed again when the Job resumes, `job_return` and `end_top`).
            // Left armed it fired once, stale, while the preempting Job
            // executed: a timer entry at the Kernel level that the
            // response-time analysis had to charge to every preemption.
            proof {
                assert(cfg.task_ok(prev as int));
                assert(cfg.slot_ok(prev as int));
            }
            let ghost b0 = *self;
            self.slots.disarm(cfg.slot_budget[prev as usize] as usize);
            proof {
                Self::lemma_consistent_disarm(&b0, self, cfg, cfg.slot_budget[prev as int] as int);
            }
        }
        self.sched.start(cfg, t);
        self.timing.job_started(cfg, t);
        self.budget.reset(t);
        proof {
            self.lemma_release_match_kept(old(self), cfg, -1);
            // `top_rel` for a dispatch: `t` was eligible in `old(self)`.
            old(self).lemma_ceiling_recorded(cfg);
            assert(self.top_now() == t as int);
        }
        // Recorded before the Budget event is armed: `arm_budget` requires
        // the full invariant, which the step re-establishes.
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_DISPATCH, t as int, 0));
            Self::lemma_record(&pre, self, cfg, ST_DISPATCH, t as int, 0);
        }
        let ghost before_arm = *self;
        self.arm_budget(cfg, t);
        proof {
            // The preempted Job's Budget slot is another slot than `t`'s,
            // and nothing since the disarm has armed it.
            if old(self).sched.depth > 0 {
                let pv = old(self).sched.top();
                assert(cfg.task_ok(pv));
                assert(cfg.slots_distinct(pv, t as int));
                assert(!before_arm.slots.armed(cfg.slot_budget[pv] as int));
            }
        }
    }

    /// Arms the Budget event of the executing Job of `t` for its remaining Budget.
    fn arm_budget(&mut self, cfg: &Config<NT, NR, NP>, t: u8)
        requires old(self).inv(cfg), (t as int) < NT,
            // 2026-11-15: only the executing Job's Budget event is armed.
            old(self).sched.depth > 0, old(self).sched.top() == t as int,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).sched == old(self).sched, final(self).timing == old(self).timing,
            final(self).started == old(self).started,
            final(self).budget == old(self).budget, final(self).flags_eq(old(self)), final(self).log == old(self).log,
            final(self).slots.armed(cfg.slot_budget[t as int] as int),
            forall|j: int| 0 <= j < NS && j != cfg.slot_budget[t as int] ==> final(self).slots.slots[j] == old(self).slots.slots[j],
    {
        proof {
            assert(cfg.slot_ok(t as int));
        }
        let remaining = self.budget.remaining(cfg, t) as u64;
        let ticks = (remaining + CYCLES_PER_TICK - 1) / CYCLES_PER_TICK;
        let at = if self.now + ticks > cfg.operating_duration { cfg.operating_duration } else { self.now + ticks };
        let ghost before = *self;
        self.slots.arm(cfg.slot_budget[t as usize] as usize, at, SLOT_BUDGET, t);
        proof {
            Self::lemma_release_slot_apart(cfg, t as int);
            Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_budget[t as int] as int);
            Self::lemma_owned_rearm(&before, self, cfg, cfg.slot_budget[t as int] as int);
        }
    }

    /// Dispatch stub exit (the Task body returned, or Kernel_Arch unwound to
    /// a killed Job): charges the Job's last segment, completes it, disarms
    /// its Budget and deadline events, re-arms the Budget event of the
    /// resumed Job, and reports any Resources it still held (R8.9): as a
    /// forced release for a killed Job, as API misuse (PR-07) for a Job that
    /// returned holding one.
    // Raised from 40 on 2026-11-13: with the stack-prefix clause the mutant
    // `job-return-disarms-held-deadline` reached the limit before its failing
    // postcondition was reported.
    #[verifier::rlimit(80)]
    pub fn job_return(&mut self, cfg: &Config<NT, NR, NP>, elapsed_cycles: u32)
        requires old(self).inv(cfg), old(self).sched.depth > 0,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            // `Sched::finish_top` lifted (Property 2 completion, R7.5, R8.9).
            final(self).ended_top(old(self), cfg),
            old(self).sched.top_holds_nothing() ==> final(self).sched.lock_len == old(self).sched.lock_len
                && final(self).sched.ceiling == old(self).sched.ceiling,
            // Property 10 attribution (R18.1): only the ended Job is charged.
            final(self).budget.used[old(self).sched.top()]
                == super::budget::charged(old(self).budget.used[old(self).sched.top()], elapsed_cycles),
            forall|u: int| 0 <= u < NT && u != old(self).sched.top() ==> final(self).budget.used[u] == old(self).budget.used[u],
            // R9.6, R18.2: the ended Job's deadline and Budget events are
            // disarmed; the resumed Job's Budget event is armed.
            // With no Release of the Task pending, the deadline slot is disarmed,
            // or holds the unmask event of the Task's MIT window (DD-06), never
            // a deadline. With a Release pending (R9.7: it became due while this
            // Job was in progress) the slot holds that Release's deadline event
            // and is kept, so that the Job started from it has its miss
            // reported (R9.6; audit finding 5, 2026-11-13: until then the slot
            // was disarmed here and such a miss was never logged). A deferred
            // Release has not armed the slot (`deferred_release` does, when it
            // makes the Release): the slot then still holds the ended Job's
            // deadline and is disarmed (finding of 2026-11-17: until then it
            // was kept, and a Job that ended in time was reported late).
            old(self).sched.release[old(self).sched.top() as int] != REL_PENDING ==>
                (final(self).slots.armed(cfg.slot_deadline[old(self).sched.top()] as int)
                    ==> final(self).slots.slots[cfg.slot_deadline[old(self).sched.top()] as int].kind == SLOT_UNMASK),
            old(self).sched.release[old(self).sched.top() as int] == REL_PENDING ==>
                final(self).slots.slots[cfg.slot_deadline[old(self).sched.top()] as int]
                    == old(self).slots.slots[cfg.slot_deadline[old(self).sched.top()] as int],
            !final(self).slots.armed(cfg.slot_budget[old(self).sched.top()] as int),
            final(self).sched.depth > 0 ==> final(self).slots.armed(cfg.slot_budget[final(self).sched.top()] as int),
            final(self).flags_eq(old(self)),
            final(self).timing.has_last == old(self).timing.has_last,
            final(self).timing.last_due == old(self).timing.last_due,
            final(self).mit_spaced(old(self), cfg),
    {
        let t = self.sched.stack[self.sched.depth - 1];
        proof {
            assert(cfg.slot_ok(t as int));
        }
        self.budget.charge(t, elapsed_cycles);
        // The ended Job's Budget event is disarmed before the Job leaves the
        // stack (2026-11-15: an armed Budget slot is the executing Job's at
        // every recorded step, `budget_slots_owned`).
        let ghost b1 = *self;
        self.slots.disarm(cfg.slot_budget[t as usize] as usize);
        proof {
            Self::lemma_consistent_disarm(&b1, self, cfg, cfg.slot_budget[t as int] as int);
        }
        // Resources are released in both cases (R8.9), but the two causes are
        // logged apart: a killed Job's Resources are released by force
        // (EV_RESOURCE_RELEASED); a Job that returned to its Release_Point
        // still holding a Resource broke PR-07, which the type system should
        // have rejected, and is logged as API misuse (EV_API_MISUSE).
        let killed = self.sched.job[t as usize] == JOB_KILLED;
        let released = self.sched.finish_top(cfg);
        proof {
            self.lemma_rel_shrink(old(self), ST_END, t as int, if killed { 1int } else { 0int });
            self.lemma_release_match_kept(old(self), cfg, -1);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_END, t as int, if killed { 1int } else { 0int }));
            Self::lemma_record(&pre, self, cfg, ST_END, t as int, if killed { 1int } else { 0int });
        }
        if released > 0 {
            let partition = cfg.tasks[t as usize].partition;
            let kind = if killed { EV_RESOURCE_RELEASED } else { EV_API_MISUSE };
            self.push_event(cfg, kind, t, partition, 1u64 << 7, released as u32);
        }
        // R9.6 (audit finding 5): the slot is the ended Job's deadline event
        // unless a Release of the Task is pending, whose deadline it then
        // holds. A deferred Release arms the slot only when it is made.
        if self.sched.release[t as usize] != REL_PENDING {
            let ghost b2 = *self;
            self.slots.disarm(cfg.slot_deadline[t as usize] as usize);
            proof {
                Self::lemma_consistent_disarm(&b2, self, cfg, cfg.slot_deadline[t as int] as int);
            }
        }
        if cfg.tasks[t as usize].kind == KIND_SPORADIC {
            self.end_mit_window(cfg, t);
        }
        if self.sched.depth > 0 {
            let resumed = self.sched.stack[self.sched.depth - 1];
            proof {
                // The resumed Job is not the ended one, so its Budget slot is not
                // one of the ended Job's slots.
                assert(old(self).sched.stack[self.sched.depth - 1] != old(self).sched.stack[old(self).sched.depth - 1]);
                assert(cfg.slots_distinct(resumed as int, t as int));
                assert(cfg.slots_distinct(t as int, resumed as int));
            }
            self.arm_budget(cfg, resumed);
        }
    }

    fn top_holds_nothing_exec(&self) -> (b: bool)
        requires self.sched.lock_len <= NL, self.sched.depth > 0,
        ensures b == self.sched.top_holds_nothing(),
    {
        let mut e: usize = 0;
        let mut all = true;
        while e < self.sched.lock_len
            invariant e <= self.sched.lock_len, self.sched.lock_len <= NL, self.sched.depth > 0,
                all == forall|f: int| 0 <= f < e ==> self.sched.lock_depth[f] < self.sched.depth - 1,
            decreases self.sched.lock_len - e,
        {
            if !(self.sched.lock_depth[e] < self.sched.depth - 1) {
                all = false;
            }
            e = e + 1;
        }
        all
    }

    /// The instant the mask of `t`'s source ends, for the unmask event
    /// (DD-06): `mask_until`, which `Timing::mask` sets to the instant of
    /// the event that masked it plus one MIT (later than `last_due + MIT`
    /// after a deferral or a discard; the text said `last_due + MIT` until
    /// 2026-12-22), cut to the operating duration.
    fn unmask_instant(&self, cfg: &Config<NT, NR, NP>, t: u8) -> (at: u64)
        requires self.inv(cfg), (t as int) < NT,
        ensures at <= cfg.operating_duration,
    {
        proof {
            assert(cfg.task_ok(t as int));
        }
        let end = self.timing.mask_until[t as usize];
        if end > cfg.operating_duration { cfg.operating_duration } else { end }
    }

    /// The Job of Sporadic_Task `t` ended (DD-06): the source is unmasked
    /// if the MIT window is over; otherwise, with no Release pending, the
    /// unmask event is armed on the Task's deadline slot (free until its
    /// next Release) for the end of the window. With a deferred Release the
    /// deferral event fires first and that Job's end re-arms the window.
    fn end_mit_window(&mut self, cfg: &Config<NT, NR, NP>, t: u8)
        requires old(self).inv(cfg), (t as int) < NT, cfg.tasks[t as int].kind == KIND_SPORADIC,
            old(self).sched.release[t as int] == REL_NONE ==> !old(self).slots.armed(cfg.slot_deadline[t as int] as int),
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).sched == old(self).sched, final(self).budget == old(self).budget, final(self).flags_eq(old(self)),
            final(self).log == old(self).log,
            final(self).timing.has_last == old(self).timing.has_last, final(self).timing.last_due == old(self).timing.last_due,
            final(self).timing.k == old(self).timing.k, final(self).timing.nominal == old(self).timing.nominal,
            final(self).timing.deferred_until == old(self).timing.deferred_until, final(self).timing.due == old(self).timing.due,
            final(self).timing.job_due == old(self).timing.job_due, final(self).timing.mask_until == old(self).timing.mask_until,
            forall|j: int| 0 <= j < NS && j != cfg.slot_deadline[t as int] ==> final(self).slots.slots[j] == old(self).slots.slots[j],
            old(self).sched.release[t as int] == REL_NONE ==>
                (final(self).slots.armed(cfg.slot_deadline[t as int] as int)
                    ==> final(self).slots.slots[cfg.slot_deadline[t as int] as int].kind == SLOT_UNMASK),
            // A held Release's deadline event stays in the slot (R9.6).
            old(self).sched.release[t as int] != REL_NONE ==>
                final(self).slots.slots[cfg.slot_deadline[t as int] as int] == old(self).slots.slots[cfg.slot_deadline[t as int] as int],
            // Only t's source may be unmasked.
            final(self).timing.unmasked_only(&old(self).timing),
            forall|u: int| 0 <= u < NT && u != t ==> final(self).timing.masked[u] == old(self).timing.masked[u],
            final(self).stopped == old(self).stopped && final(self).mit_violations == old(self).mit_violations,
    {
        proof {
            assert(cfg.task_ok(t as int));
            assert(cfg.slot_ok(t as int));
        }
        let now = self.now;
        let unmasked = self.timing.try_unmask(cfg, t, now, true);
        proof {
            // Property 9's link: the mask is lifted only once `mask_until`
            // has passed, so every effective intake of t is one MIT old.
            self.lemma_intakes_linked_unmask(old(self), cfg, t as int);
        }
        if !unmasked && self.sched.release[t as usize] == REL_NONE {
            let at = self.unmask_instant(cfg, t);
            let ghost before = *self;
            self.slots.arm(cfg.slot_deadline[t as usize] as usize, at, SLOT_UNMASK, t);
            proof {
                Self::lemma_release_slot_apart(cfg, t as int);
                Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_deadline[t as int] as int);
            }
        }
    }

    // ------------------------------------------------------------ SVC services

    /// SVC lock (R8.1, R8.7, R8.10). Returns whether the lock was taken;
    /// Kernel_Arch then writes BASEPRI from `sched.ceiling`.
    pub fn svc_lock(&mut self, cfg: &Config<NT, NR, NP>, r: u8) -> (ok: bool)
        requires old(self).inv(cfg), old(self).sched.depth > 0, (r as int) < NR,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            ok == (cfg.may_access(old(self).sched.top(), r as int) && !old(self).sched.held(r as int) && old(self).sched.lock_len < NL),
            // `Sched::lock` lifted (Property 3 lock entry, R8.1; Property 4, R8.3).
            ok ==> final(self).sched.lock_len == old(self).sched.lock_len + 1
                && final(self).sched.lock_res[old(self).sched.lock_len as int] == r
                && final(self).sched.entry_of_top(old(self).sched.lock_len as int)
                && final(self).sched.ceiling == (if cfg.ceiling(r as int) > old(self).sched.ceiling { cfg.ceiling(r as int) } else { old(self).sched.ceiling }),
            ok ==> forall|e: int| 0 <= e < old(self).sched.lock_len
                ==> final(self).sched.lock_res[e] == old(self).sched.lock_res[e] && final(self).sched.lock_depth[e] == old(self).sched.lock_depth[e],
            !ok ==> final(self).sched.ceiling == old(self).sched.ceiling && final(self).sched.lock_len == old(self).sched.lock_len
                && final(self).sched.lock_res == old(self).sched.lock_res && final(self).sched.lock_depth == old(self).sched.lock_depth,
            cfg.may_access(old(self).sched.top(), r as int) ==> forall|e: int| 0 <= e < old(self).sched.lock_len
                && old(self).sched.lock_res[e] == r ==> old(self).sched.entry_of_top(e),
            final(self).sched.depth == old(self).sched.depth, final(self).sched.stack == old(self).sched.stack,
            final(self).sched.job == old(self).sched.job, final(self).sched.release == old(self).sched.release,
            final(self).sched.start_ceiling == old(self).sched.start_ceiling,
            final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).flags_eq(old(self)),
            final(self).mit_spaced(old(self), cfg),
    {
        let ok = self.sched.lock(cfg, r);
        if ok {
            proof {
                self.lemma_rel_lock(old(self), self.sched.top(), r as int);
                self.lemma_release_match_kept(old(self), cfg, -1);
                self.lemma_top_kept(old(self), cfg);
            }
            proof {
                let pre = *self;
                self.history@ = self.history@.push(pre.step_now(ST_LOCK, self.sched.top(), r as int));
                Self::lemma_record(&pre, self, cfg, ST_LOCK, self.sched.top(), r as int);
            }
        }
        if !ok {
            let t = self.sched.stack[self.sched.depth - 1];
            self.push_event(cfg, EV_API_MISUSE, t, cfg.tasks[t as usize].partition, 1u64 << 7, r as u32);
        }
        ok
    }

    /// SVC unlock (R8.2, R8.6).
    pub fn svc_unlock(&mut self, cfg: &Config<NT, NR, NP>, r: u8) -> (ok: bool)
        requires old(self).inv(cfg), old(self).sched.depth > 0,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            // `Sched::unlock` lifted (Property 3 lock exit, R8.2, R8.6).
            ok == (old(self).sched.lock_len > 0 && old(self).sched.lock_res[old(self).sched.lock_len - 1] == r
                && old(self).sched.entry_of_top(old(self).sched.lock_len - 1)),
            ok ==> final(self).sched.lock_len == old(self).sched.lock_len - 1
                && final(self).sched.ceiling == super::sched::max_ceiling(cfg, old(self).sched.lock_res, old(self).sched.lock_len - 1),
            !ok ==> final(self).sched.lock_len == old(self).sched.lock_len && final(self).sched.ceiling == old(self).sched.ceiling,
            final(self).sched.lock_res == old(self).sched.lock_res, final(self).sched.lock_depth == old(self).sched.lock_depth,
            final(self).sched.depth == old(self).sched.depth, final(self).sched.stack == old(self).sched.stack,
            final(self).sched.job == old(self).sched.job, final(self).sched.release == old(self).sched.release,
            final(self).sched.start_ceiling == old(self).sched.start_ceiling,
            final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).flags_eq(old(self)),
            final(self).mit_spaced(old(self), cfg),
    {
        let ok = self.sched.unlock(cfg, r);
        if ok {
            proof {
                self.lemma_rel_unlock(old(self), self.sched.top(), r as int);
                self.lemma_release_match_kept(old(self), cfg, -1);
                self.lemma_top_kept(old(self), cfg);
            }
            proof {
                let pre = *self;
                self.history@ = self.history@.push(pre.step_now(ST_UNLOCK, self.sched.top(), r as int));
                Self::lemma_record(&pre, self, cfg, ST_UNLOCK, self.sched.top(), r as int);
            }
        }
        if !ok {
            let t = self.sched.stack[self.sched.depth - 1];
            self.push_event(cfg, EV_API_MISUSE, t, cfg.tasks[t as usize].partition, 1u64 << 7, r as u32);
        }
        ok
    }

    // --------------------------------------------------------- release events

    /// R9.6 with R10 (KD-R9.6, task 7.5): `self` is `old` at the observed
    /// instant with an overdue deadline event of Task `t` (its absolute
    /// deadline reached with the Job not complete) served first, a
    /// deadline miss and its response, or `old` unchanged when no deadline
    /// of `t` was overdue; the Task's timing state is untouched either way.
    pub open spec fn overdue_deadline_served(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int, now: u64) -> bool {
        let s = old.slots.slots[cfg.slot_deadline[t] as int];
        &&& self.inv(cfg) && self.history_extends(old) && self.timing.unmasked_only(&old.timing)
        &&& !(s.armed && s.kind == SLOT_DEADLINE && s.at as int <= Self::observed(old.now, now)) ==> self.unchanged_but_log(old)
        // 2026-12-03 (the audit's finding: the overdue case said nothing):
        // with the deadline event armed and due, `self` is the deadline
        // miss of `t` (`deadline_missed`) on `old` as observed.
        &&& s.armed && s.kind == SLOT_DEADLINE && s.at as int <= Self::observed(old.now, now)
            ==> exists|o: Self| #[trigger] o.observed_from(old) && o.now as int == Self::observed(old.now, now)
                && self.deadline_missed(&o, cfg, t, cfg.slot_deadline[t] as int)
    }

    /// R9.6, R14.6 (2026-12-03): `self` is `old` with slot `i` disarmed and
    /// `EV_DEADLINE_MISS` the log's newest entry, against Task `t` and
    /// Partition `p`; nothing else of the scheduling state has changed.
    pub open spec fn miss_logged(&self, old: &Self, t: int, p: int, i: int) -> bool {
        &&& self.log.view().len() > 0
        &&& self.log.view().last().kind == EV_DEADLINE_MISS && self.log.view().last().task as int == t
            && self.log.view().last().partition as int == p
        &&& self.sched == old.sched && self.timing == old.timing && self.budget == old.budget
        &&& self.stopped == old.stopped && self.safe_state == old.safe_state && self.started == old.started && self.now == old.now
        &&& !self.slots.armed(i)
        &&& forall|j: int| 0 <= j < NS && j != i ==> self.slots.slots[j] == old.slots.slots[j]
    }

    /// R9.6 (2026-12-03): what a deadline miss of Task `t` with deadline
    /// slot `i` does, in its order: the slot is disarmed and the miss
    /// recorded against `t` and its Partition (`miss_logged`), then that
    /// Partition's declared deadline response is applied.
    pub open spec fn deadline_missed(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int, i: int) -> bool {
        let p = cfg.tasks[t].partition as int;
        exists|mid: Self| #[trigger] mid.miss_logged(old, t, p, i)
            && self.response_applied(&mid, cfg, p, cfg.partitions[p].deadline_response, t)
    }

    /// The outcome of the Release_Source event of Sporadic_Task `t` at
    /// `now`, from the state `old` it is taken in from (`intake_release`).
    pub open spec fn intake_outcome(&self, old: &Self, cfg: &Config<NT, NR, NP>, t: int, source_partition: int, offender: int, now: u64) -> bool {
        let n = Self::observed(old.now, now);
        &&& !old.intake_active(cfg, t, n) ==> self.unchanged_but_log(old) || self.unchanged_but_log_and_mask(old, t)
        &&& !old.intake_active(cfg, t, n) && !old.safe_state && old.started && !old.stopped[cfg.tasks[t].partition as int]
            ==> self.unchanged_but_log_and_mask(old, t)
        &&& old.intake_active(cfg, t, n) && old.mit_accepts(cfg, t, n) ==> self.accepted(old, cfg, t, n)
        &&& old.intake_active(cfg, t, n) && old.mit_defers(cfg, t, n)
            ==> exists|d: Self| #[trigger] d.deferred(old, cfg, t) && self.violation_applied(&d, cfg, source_partition, offender)
        &&& old.intake_active(cfg, t, n) && !old.mit_accepts(cfg, t, n) && !old.mit_defers(cfg, t, n)
            ==> exists|d: Self| #[trigger] d.unchanged_but_log_and_mask(old, t) && self.violation_applied(&d, cfg, source_partition, offender)
        &&& self.mit_spaced(old, cfg)
    }

    /// A Release_Source event of Sporadic_Task `t` (R10.1 to R10.3, R10.7):
    /// an interrupt intake (DD-06) or a Release_Signal raise (R10.5).
    /// `source_partition` is the Partition the violation is attributed to.
    ///
    /// R9.6 (KD-R9.6, task 7.5): an overdue deadline event of `t` is served
    /// before the event is taken in, so that the Release the event may make
    /// cannot re-arm the Task's deadline slot over an unreported miss when
    /// the event and the deadline fall at one instant (the deadline event
    /// pending behind this entry). The event's outcome is then that of
    /// `intake_release` from the state after the miss.
    pub fn intake(&mut self, cfg: &Config<NT, NR, NP>, t: u8, source_partition: u8, now: u64, offender: u8)
        requires old(self).inv(cfg), (t as int) < NT, cfg.tasks[t as int].kind == KIND_SPORADIC,
            (source_partition as int) < NP, now <= cfg.operating_duration, (offender as int) < NT,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            exists|m: Self| #[trigger] m.overdue_deadline_served(old(self), cfg, t as int, now)
                && final(self).intake_outcome(&m, cfg, t as int, source_partition as int, offender as int, now),
            final(self).mit_spaced(old(self), cfg),
    {
        self.observe(cfg, now);
        let ghost seen = *self;
        proof {
            assert(cfg.slot_ok(t as int));
        }
        let sd = cfg.slot_deadline[t as usize] as usize;
        let s = self.slots.slots[sd];
        if s.armed && s.kind == SLOT_DEADLINE && s.at <= self.now {
            self.deadline_miss(cfg, t, sd);
        }
        let ghost m = *self;
        proof {
            assert(m.overdue_deadline_served(old(self), cfg, t as int, now));
        }
        self.intake_release(cfg, t, source_partition, now, offender);
        proof {
            assert(self.intake_outcome(&m, cfg, t as int, source_partition as int, offender as int, now));
            assert(m.mit_spaced(old(self), cfg));
            Self::lemma_mit_spaced_trans(old(self), &m, self, cfg);
        }
    }

    /// Records the intake step of Property 9 (R19.1) from the state after
    /// the source of `t` was masked for one MIT from now: `m0` is the state
    /// at entry (after the observation), whose history this state extends
    /// by at most the Release step; `outcome` is the step's `arg`.
    proof fn lemma_record_intake(pre: &Self, post: &Self, cfg: &Config<NT, NR, NP>, t: u8, m0: &Self, outcome: int)
        requires pre.inv(cfg), (t as int) < NT, cfg.tasks[t as int].kind == KIND_SPORADIC,
            m0.inv(cfg), pre.now == m0.now, 0 <= outcome < 16,
            pre.history_extends(m0), pre.history@.len() <= m0.history@.len() + 1,
            pre.history@.len() > m0.history@.len() ==> pre.history@[m0.history@.len() as int].kind != ST_INTAKE,
            outcome < 8 ==> !m0.timing.masked[t as int],
            pre.timing.masked[t as int],
            pre.timing.mask_until[t as int] as int >= pre.now as int + cfg.tasks[t as int].period as int,
            post.history@ == pre.history@.push(pre.step_now(ST_INTAKE, t as int, outcome)),
            post.sched == pre.sched, post.timing == pre.timing, post.slots == pre.slots,
            post.budget == pre.budget, post.log == pre.log, post.stopped == pre.stopped,
            post.mit_violations == pre.mit_violations, post.safe_state == pre.safe_state,
            post.started == pre.started, post.now == pre.now,
            post.reinit_partition == pre.reinit_partition, post.stop_dma == pre.stop_dma,
        ensures post.stack_prefix_of(pre),
            post.inv(cfg), post.history_extends(pre),
    {
        assert(cfg.task_ok(t as int));
        pre.lemma_release_match_kept(pre, cfg, -1);
        pre.lemma_top_kept(pre, cfg);
        if outcome < 8 {
            Self::lemma_intake_entry_spaced(m0, pre, cfg, t as int);
        }
        Self::lemma_record(pre, post, cfg, ST_INTAKE, t as int, outcome);
    }

    /// The Release_Source event of Sporadic_Task `t` taken in from the
    /// current state: the MIT decision of R10.1 to R10.3 and its record.
    // Given a limit of its own on 2026-11-13 (the default is 10): with the
    // stack-prefix clause the function sat at the default, and mutants of
    // other functions were reported with a resource-limit failure here.
    #[verifier::rlimit(30)]
    fn intake_release(&mut self, cfg: &Config<NT, NR, NP>, t: u8, source_partition: u8, now: u64, offender: u8)
        requires old(self).inv(cfg), (t as int) < NT, cfg.tasks[t as int].kind == KIND_SPORADIC,
            (source_partition as int) < NP, now <= cfg.operating_duration, (offender as int) < NT,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            // R9.9, R12.4, R14.5: an event in the safe state, before instant 0,
            // for a stopped Partition, or too late for its Job to complete
            // within the operating duration makes no Release; in the last
            // case the source is masked (DD-06: no Job will clear its level).
            !old(self).intake_active(cfg, t as int, Self::observed(old(self).now, now))
                ==> final(self).unchanged_but_log(old(self)) || final(self).unchanged_but_log_and_mask(old(self), t as int),
            !old(self).intake_active(cfg, t as int, Self::observed(old(self).now, now))
                && !old(self).safe_state && old(self).started && !old(self).stopped[cfg.tasks[t as int].partition as int]
                ==> final(self).unchanged_but_log_and_mask(old(self), t as int),
            // R10.1: the event is accepted as a Release due now, at least one
            // MIT after the previous accepted one.
            old(self).intake_active(cfg, t as int, Self::observed(old(self).now, now))
                && old(self).mit_accepts(cfg, t as int, Self::observed(old(self).now, now))
                ==> final(self).accepted(old(self), cfg, t as int, Self::observed(old(self).now, now)),
            // R10.2: the event is deferred until one MIT after the previous
            // accepted Release, and one MIT_Violation is recorded against the
            // source Partition (R10.7) from the deferred state.
            old(self).intake_active(cfg, t as int, Self::observed(old(self).now, now))
                && old(self).mit_defers(cfg, t as int, Self::observed(old(self).now, now))
                ==> exists|d: Self| #[trigger] d.deferred(old(self), cfg, t as int)
                    && final(self).violation_applied(&d, cfg, source_partition as int, offender as int),
            // R10.2 under the discard policy, and R10.3 (a Release is already
            // pending or deferred): the event is discarded, the Task's timing
            // state is unchanged, and one MIT_Violation is recorded against
            // the source Partition; below the threshold the existing Release
            // is unchanged.
            old(self).intake_active(cfg, t as int, Self::observed(old(self).now, now))
                && !old(self).mit_accepts(cfg, t as int, Self::observed(old(self).now, now))
                && !old(self).mit_defers(cfg, t as int, Self::observed(old(self).now, now))
                ==> exists|d: Self| #[trigger] d.unchanged_but_log_and_mask(old(self), t as int)
                    && final(self).violation_applied(&d, cfg, source_partition as int, offender as int),
            final(self).mit_spaced(old(self), cfg),
    {
        self.observe(cfg, now);
        let now = self.now;
        // Property 9 (R19.1): the entry's own record. The source was
        // unmasked at entry for an effective intake (the hardware delivers
        // from an enabled vector only); a Release_Signal raise, or an event
        // from a masked source, is recorded with `was_masked`.
        let ghost m0 = *self;
        let ghost was_masked: int = if self.timing.masked[t as int] { 8 } else { 0 };
        proof {
            assert(cfg.slot_ok(t as int));
            assert(cfg.task_ok(t as int));
        }
        let partition = cfg.tasks[t as usize].partition as usize;
        if self.safe_state || !self.started || self.stopped[partition] {
            return;
        }
        if now + cfg.tasks[t as usize].deadline > cfg.operating_duration {
            // R9.9: the Job could not complete within the operating duration,
            // and neither could any later one: the source is masked for good
            // (DD-06, R19.1), else a level no Job clears re-enters at once.
            self.timing.mask(cfg, t, now);
            proof {
                Self::lemma_intakes_linked_after_mask(&m0, self, cfg, t as int);
            }
            proof {
                let pre = *self;
                self.history@ = self.history@.push(pre.step_now(ST_INTAKE, t as int, 3 + was_masked));
                Self::lemma_record_intake(&pre, self, cfg, t, &m0, 3 + was_masked);
            }
            return;
        }
        let release_none = self.sched.release[t as usize] == REL_NONE;
        let d = self.timing.intake_decision(cfg, t, release_none, now);
        if d == INTAKE_ACCEPT {
            self.timing.accept(cfg, t, now);
            self.sched.make_pending(cfg, t);
            let deadline = now + cfg.tasks[t as usize].deadline;
            let ghost before = *self;
            self.slots.arm(cfg.slot_deadline[t as usize] as usize, deadline, SLOT_DEADLINE, t);
            proof {
                Self::lemma_release_slot_apart(cfg, t as int);
                Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_deadline[t as int] as int);
                self.lemma_release_match_kept(old(self), cfg, t as int);
                self.lemma_release_spaced(old(self), cfg, t as int, now as int);
                self.lemma_top_kept(old(self), cfg);
                Self::lemma_intakes_linked_after_mask(&m0, self, cfg, t as int);
            }
            proof {
                let pre = *self;
                self.history@ = self.history@.push(pre.step_now(ST_RELEASE, t as int, now as int));
                Self::lemma_record(&pre, self, cfg, ST_RELEASE, t as int, now as int);
            }
            proof {
                let pre = *self;
                self.history@ = self.history@.push(pre.step_now(ST_INTAKE, t as int, 0 + was_masked));
                Self::lemma_record_intake(&pre, self, cfg, t, &m0, 0 + was_masked);
            }
        } else {
            if d == INTAKE_DEFER && release_none {
                proof {
                    // Only the late-event case defers, so a previous Release exists.
                    if !self.timing.has_last[t as int] {
                        assert(d == INTAKE_ACCEPT);
                    }
                    assert(self.timing.has_last[t as int]);
                    assert(cfg.tasks[t as int].mit_policy == MIT_DEFER);
                }
                let at = self.timing.defer(cfg, t, now);
                let at = if at > cfg.operating_duration { cfg.operating_duration } else { at };
                self.sched.defer(cfg, t);
                let ghost before = *self;
                self.slots.arm(cfg.slot_release[t as usize] as usize, at, SLOT_DEFER, t);
                proof {
                    // A deferral slot is a Sporadic_Task's: no Periodic_Task's.
                    Self::lemma_release_slot_apart(cfg, t as int);
                    assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC
                        implies (cfg.slot_release[u] as int) != cfg.slot_release[t as int] as int by {
                        assert(u != t as int);
                    }
                    Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_release[t as int] as int);
                }
                proof {
                    Self::lemma_intakes_linked_after_mask(&m0, self, cfg, t as int);
                }
                proof {
                    let pre = *self;
                    self.history@ = self.history@.push(pre.step_now(ST_INTAKE, t as int, 1 + was_masked));
                    Self::lemma_record_intake(&pre, self, cfg, t, &m0, 1 + was_masked);
                }
            } else {
                // R10.2 (discard policy) and R10.3: the event is discarded.
                // Property 9 (R19.1): the source is masked for one MIT all the
                // same, else a level-triggered source with a Release pending
                // re-enters at once, each entry a discard (the window of a
                // Job past its deadline under a continue response).
                self.timing.mask(cfg, t, now);
                proof {
                    Self::lemma_intakes_linked_after_mask(&m0, self, cfg, t as int);
                }
                proof {
                    let pre = *self;
                    self.history@ = self.history@.push(pre.step_now(ST_INTAKE, t as int, 2 + was_masked));
                    Self::lemma_record_intake(&pre, self, cfg, t, &m0, 2 + was_masked);
                }
            }
            // The violation may trip the threshold and stop or restart the
            // Partition, which then suppresses the Release just deferred.
            let ghost before = *self;
            self.mit_violation(cfg, t, source_partition, offender);
            proof {
                self.lemma_violation_keeps_timing(&before, cfg, source_partition as int, offender as int);
                if d == INTAKE_DEFER && release_none {
                    assert(before.deferred(old(self), cfg, t as int));
                    assert(before.deferred(old(self), cfg, t as int)
                        && self.violation_applied(&before, cfg, source_partition as int, offender as int));
                } else {
                    assert(before.unchanged_but_log_and_mask(old(self), t as int));
                    assert(before.unchanged_but_log_and_mask(old(self), t as int)
                        && self.violation_applied(&before, cfg, source_partition as int, offender as int));
                }
            }
        }
    }

    /// Records an MIT_Violation of Task `t`'s Release against `partition` and
    /// applies the fault response when the threshold is exceeded (R10.4).
    /// `offender` is the Task the response is for (DD-10; audit finding 11,
    /// 2026-11-13): `t` itself for a periodic Release and an interrupt
    /// source, the executing sender for a signal raise or an Endpoint send
    /// (R10.7: its Partition is `partition`). Under END_JOB the offender's
    /// executing Job is ended; until this date the released Task was passed,
    /// which is not the executing one on those two paths, and END_JOB
    /// restarted the sender's Partition.
    fn mit_violation(&mut self, cfg: &Config<NT, NR, NP>, t: u8, partition: u8, offender: u8)
        requires old(self).inv(cfg), (t as int) < NT, (partition as int) < NP, (offender as int) < NT,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).violation_applied(old(self), cfg, partition as int, offender as int),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).periodic_env(old(self), cfg, -1),
            // The count rose, unless the response reset it (re-initialization), stopped the Partition, or entered the safe state.
            final(self).mit_violations[partition as int] >= Self::incremented(old(self).mit_violations[partition as int])
                || final(self).reinit_partition[partition as int] || final(self).stopped[partition as int] || final(self).safe_state,
    {
        self.push_event(cfg, EV_MIT_VIOLATION, t, partition, PRS_RELEASE, 0);
        let ghost pe = *self;
        let count = self.mit_violations[partition as usize].saturating_add(1);
        self.mit_violations[partition as usize] = count;
        proof {
            // R10.4: the violation step, counted against `partition`.
            assert(count == Self::incremented(old(self).mit_violations[partition as int]));
            super::history::lemma_violations_nonneg(self.history@, partition as int);
            self.lemma_release_match_kept(&pe, cfg, -1);
            self.lemma_top_kept(&pe, cfg);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_VIOLATION, t as int, partition as int));
            Self::lemma_record(&pre, self, cfg, ST_VIOLATION, t as int, partition as int);
        }
        let ghost mid = *self;
        proof {
            assert(count == Self::incremented(old(self).mit_violations[partition as int]));
            assert(mid.counted(old(self), partition as int, count));
            // The count only rose; nothing else changed but the log.
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                implies mid.periodic_kept(old(self), cfg, u) by {}
            assert(mid.periodic_env(old(self), cfg, -1));
        }
        if count > cfg.partitions[partition as usize].mit_threshold {
            let response = cfg.partitions[partition as usize].fault_response;
            self.apply_response(cfg, partition, response, EV_MIT_VIOLATION, offender);
            proof {
                assert(mid.counted(old(self), partition as int, Self::incremented(old(self).mit_violations[partition as int]))
                    && self.response_applied(&mid, cfg, partition as int, response, offender as int));
                Self::lemma_kept_trans(old(self), &mid, self, cfg, -1, -1);
            }
        }
    }

    // ------------------------------------------------------------ timer events

    /// The time base reached the armed compare instant: every due slot is
    /// served once (bounded by `NS`, PR-16): the due deadline events first,
    /// then the rest in slot order. Kernel_Arch then arms the compare at
    /// `slots.next()`.
    ///
    /// R9.6 (KD-R9.6, the HIL_Rig finding of 2026-11-02, task 7.5): a
    /// Task's release slot precedes its deadline slot, and a Release that
    /// becomes due re-arms the Task's single deadline slot for its own
    /// deadline; served in slot order, a Release due at the instant of the
    /// running Job's deadline (deadline = period, R9.7) replaced the miss
    /// before it was served, and the Job's own miss was never reported.
    /// With the deadline slot of a Task holding at most one deadline and
    /// the Config_Checker bounding every deadline by the period or MIT, the
    /// running Job's deadline is at or before the next Release's instant,
    /// so serving the due deadlines first reports every miss.
    // 2026-11-15: its own prover instance; with `record` a lemma the shared
    // context left this function at the resource limit.
    #[verifier::spinoff_prover]
    pub fn timer_event(&mut self, cfg: &Config<NT, NR, NP>, now: u64, running_cycles: u32)
        requires old(self).inv(cfg), now <= cfg.operating_duration,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            // R9.9, R14.4: in the safe state no timed event takes effect.
            old(self).safe_state ==> final(self).sched == old(self).sched && final(self).slots == old(self).slots
                && final(self).budget == old(self).budget,
            // Property 8: deferred Releases that become due keep the MIT spacing.
            final(self).mit_spaced(old(self), cfg),
            // R18.1 (the accounting defect of task 19.1, 2026-11-02): the
            // Job executing at entry is charged exactly the cycles it ran
            // since the last charge point, whatever events this entry
            // serves (a Release or deadline of another Task, its own
            // Budget event), and nothing is charged to any other Task: the
            // Budget measures the Job's own execution, and nothing a timed
            // event does for another Task reaches an account. The one
            // other change an account can take is a reset to 0, when a
            // response of this entry ends the Task's Partition (R14.5).
            !old(self).safe_state ==> forall|u: int| 0 <= u < NT ==>
                #[trigger] final(self).budget.used[u] == (if old(self).sched.depth > 0 && u == old(self).sched.top() {
                    super::budget::charged(old(self).budget.used[u], running_cycles)
                } else {
                    old(self).budget.used[u]
                }) || final(self).budget.used[u] == 0,
            // Property 7's link (R9.1, R9.2, R9.3, R9.8, R9.9; 2026-11-05):
            // every Periodic_Task whose nominal instant is due at this entry
            // has its Release served (`periodic_release_served`), and every
            // other Periodic_Task's release slot, nominal instant, and absent
            // Release are as they were. The flags only set and the counts
            // only rise (but for a re-initialization) within the entry.
            !old(self).safe_state ==> forall|t: int| 0 <= t < NT && #[trigger] cfg.tasks[t].kind == KIND_PERIODIC ==>
                if old(self).periodic_due_at(cfg, t, Self::observed(old(self).now, now)) {
                    final(self).periodic_release_served(old(self), cfg, t)
                } else {
                    final(self).periodic_kept(old(self), cfg, t)
                },
            final(self).flags_monotone(old(self)), final(self).violations_monotone(old(self)),
    {
        self.observe(cfg, now);
        if self.safe_state {
            return;
        }
        // R18.1: the executing Job is charged the cycles it ran since the
        // last charge point at every timed event, not only at its Budget
        // event: Kernel_Arch takes the charge point at each (the account's
        // origin moves), so a Release or deadline of another Task dropped
        // the segment from the account and Overruns were detected late by
        // the dropped cycles (the Critical_Section measurements of task
        // 19.1 found it, 2026-11-02).
        if self.sched.depth > 0 {
            let t = self.sched.stack[self.sched.depth - 1];
            self.budget.charge(t, running_cycles);
        }
        // The accounts after the entry charge: the served events change
        // them only by the resets of a Partition-ending response (R18.1).
        let ghost charged = self.budget;
        // The entry's state after the observation and the charge: the
        // release state the served slots are judged from.
        let ghost entry = *self;
        let ghost now_obs = self.now;
        // The deadline slots are the Tasks' `slot_deadline` (the only
        // slots armed with `SLOT_DEADLINE`): the first pass visits those,
        // one per Task, not the whole table (2026-11-20).
        let mut t: usize = 0;
        while t < NT
            invariant self.inv(cfg), self.history_extends(old(self)), t <= NT, (cfg.slot_count as int) == NS,
                self.deadline_kept(old(self), cfg),
                self.stack_prefix_of(old(self)),
                self.mit_spaced(old(self), cfg), self.budget.only_reset_from(&charged),
                self.now == now_obs, self.history_extends(&entry),
                // Deadline slots only: no Periodic_Task's release slot is served.
                self.periodic_env(&entry, cfg, -1),
            decreases NT - t,
        {
            proof {
                assert(cfg.slot_ok(t as int));
            }
            let i = cfg.slot_deadline[t] as usize;
            let slot = self.slots.slots[i];
            if slot.armed && slot.kind == SLOT_DEADLINE && slot.at <= self.now {
                let ghost before = *self;
                self.serve_slot(cfg, i);
                proof {
                    Self::lemma_mit_spaced_trans(old(self), &before, self, cfg);
                    Budget::lemma_only_reset_trans(&charged, &before.budget, &self.budget);
                    // Slot i is a deadline slot: not a Periodic_Task's release slot
                    // (an armed release slot has kind SLOT_RELEASE, `inv`).
                    Self::lemma_armed_other_kind(&before, cfg, i as int);
                    Self::lemma_kept_except_none(&before, self, cfg, i as int);
                    Self::lemma_kept_trans(&entry, &before, self, cfg, -1, -1);
                }
            }
            t = t + 1;
        }
        let mut i: usize = 0;
        while i < NS
            invariant self.inv(cfg), self.history_extends(old(self)), i <= NS, (cfg.slot_count as int) == NS,
                self.deadline_kept(old(self), cfg),
                self.stack_prefix_of(old(self)),
                self.mit_spaced(old(self), cfg), self.budget.only_reset_from(&charged),
                self.now == now_obs, self.history_extends(&entry),
                self.flags_monotone(&entry), self.violations_monotone(&entry),
                // Served below i, kept at or above (Property 7's link).
                self.served_below(&entry, cfg, now_obs as int, i as int),
            decreases NS - i,
        {
            let slot = self.slots.slots[i];
            if slot.armed && slot.at <= self.now {
                let ghost before = *self;
                self.serve_slot(cfg, i);
                proof {
                    Self::lemma_mit_spaced_trans(old(self), &before, self, cfg);
                    Budget::lemma_only_reset_trans(&charged, &before.budget, &self.budget);
                    assert forall|t: int| 0 <= t < NT && #[trigger] cfg.tasks[t].kind == KIND_PERIODIC
                        implies (if entry.periodic_due_at(cfg, t, now_obs as int) && (cfg.slot_release[t] as int) < i as int + 1 {
                            self.periodic_release_served(&entry, cfg, t)
                        } else {
                            self.periodic_kept(&entry, cfg, t)
                        }) by {
                        assert(cfg.slot_ok(t));
                        if (cfg.slot_release[t] as int) == i as int {
                            // t's own release slot: served now, or not due (then its
                            // slot is unchanged since the entry and not armed at or
                            // before now, so it was not served).
                            assert(before.periodic_kept(&entry, cfg, t));
                            assert(before.slots.slots[i as int] == entry.slots.slots[i as int]);
                            if entry.periodic_due_at(cfg, t, now_obs as int) {
                                assert(before.slots.slots[i as int].kind == SLOT_RELEASE);
                                assert(before.slots.slots[i as int].task as int == t);
                                assert(self.periodic_release_served(&before, cfg, t));
                                Self::lemma_periodic_served_rebase(&entry, &before, self, cfg, t);
                            } else {
                                // Armed at or before now: by `inv` the slot is t's Release
                                // at its nominal instant, so t was due.
                                assert(before.release_slots_consistent(cfg));
                                assert(before.slots.slots[i as int].kind == SLOT_RELEASE
                                    && before.slots.slots[i as int].task as int == t
                                    && before.slots.slots[i as int].at == before.timing.nominal[t]);
                                assert(entry.release_armed(cfg, t));
                                assert(entry.periodic_due_at(cfg, t, now_obs as int));
                                assert(false);
                            }
                        } else {
                            if entry.periodic_due_at(cfg, t, now_obs as int) && (cfg.slot_release[t] as int) < i as int {
                                Self::lemma_periodic_served_trans(&entry, &before, self, cfg, t);
                            } else {
                                assert(self.periodic_kept(&before, cfg, t));
                            }
                        }
                    }
                    assert(self.served_below(&entry, cfg, now_obs as int, i as int + 1));
                }
            } else {
                proof {
                    // A due Periodic_Task's release slot is armed at or before now
                    // (kept since the entry), so slot i is not it.
                    assert forall|t: int| 0 <= t < NT && #[trigger] cfg.tasks[t].kind == KIND_PERIODIC
                        implies (if entry.periodic_due_at(cfg, t, now_obs as int) && (cfg.slot_release[t] as int) < i as int + 1 {
                            self.periodic_release_served(&entry, cfg, t)
                        } else {
                            self.periodic_kept(&entry, cfg, t)
                        }) by {
                        if (cfg.slot_release[t] as int) == i as int && entry.periodic_due_at(cfg, t, now_obs as int) {
                            assert(self.periodic_kept(&entry, cfg, t));
                            assert(self.slots.slots[i as int] == entry.slots.slots[i as int]);
                            assert(false);
                        }
                    }
                    assert(self.served_below(&entry, cfg, now_obs as int, i as int + 1));
                }
            }
            i = i + 1;
        }
        proof {
            assert forall|t: int| 0 <= t < NT && #[trigger] cfg.tasks[t].kind == KIND_PERIODIC
                implies (if old(self).periodic_due_at(cfg, t, Self::observed(old(self).now, now)) {
                    self.periodic_release_served(old(self), cfg, t)
                } else {
                    self.periodic_kept(old(self), cfg, t)
                }) by {
                // `entry` and `old(self)` agree on every field but `now`, `budget`,
                // and the history's length-preserving observation.
                assert(entry.slots == old(self).slots && entry.timing == old(self).timing && entry.sched == old(self).sched);
                assert(entry.history@ == old(self).history@);
                assert(entry.stopped == old(self).stopped && entry.reinit_partition == old(self).reinit_partition
                    && entry.mit_violations == old(self).mit_violations && entry.safe_state == old(self).safe_state);
                assert(now_obs as int == Self::observed(old(self).now, now));
                assert(cfg.slot_ok(t));
                assert((cfg.slot_release[t] as int) < NS);
            }
            // The flags and counts since the entry's observation are those since the entry.
            assert forall|p: int| 0 <= p < NP && #[trigger] old(self).stopped[p] implies self.stopped[p] by {
                assert(entry.stopped[p]);
            }
            assert forall|p: int| 0 <= p < NP && #[trigger] old(self).reinit_partition[p] implies self.reinit_partition[p] by {
                assert(entry.reinit_partition[p]);
            }
            assert forall|p: int| 0 <= p < NP implies #[trigger] self.mit_violations[p] >= old(self).mit_violations[p]
                || self.reinit_partition[p] || self.stopped[p] || self.safe_state by {
                assert(entry.mit_violations[p] == old(self).mit_violations[p]);
            }
        }
        proof {
            assert forall|u: int| 0 <= u < NT implies
                #[trigger] self.budget.used[u] == (if old(self).sched.depth > 0 && u == old(self).sched.top() {
                    super::budget::charged(old(self).budget.used[u], running_cycles)
                } else {
                    old(self).budget.used[u]
                }) || self.budget.used[u] == 0 by {
                assert(self.budget.used[u] == charged.used[u] || self.budget.used[u] == 0);
            }
        }
    }

    /// Serves one due slot. No account is charged (R18.1: the executing
    /// Job's cycles were charged on entry); an account is reset only by a
    /// response that ends its Task's Partition.
    fn serve_slot(&mut self, cfg: &Config<NT, NR, NP>, i: usize)
        requires old(self).inv(cfg), i < NS, old(self).slots.slots[i as int].armed,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).mit_spaced(old(self), cfg), final(self).budget.only_reset_from(&old(self).budget),
            // Property 7's link: the served slot's Periodic_Task has its
            // Release served; every other Periodic_Task is kept.
            final(self).periodic_env(old(self), cfg, i as int),
            old(self).slots.slots[i as int].kind == SLOT_RELEASE
                ==> final(self).periodic_release_served(old(self), cfg, old(self).slots.slots[i as int].task as int),
            // R9.9, R14.4 (2026-12-04): in the safe state a deadline or Budget
            // event takes no effect: nothing is recorded, no response applied.
            old(self).safe_state && (old(self).slots.slots[i as int].task as int) < NT
                && (old(self).slots.slots[i as int].kind == SLOT_DEADLINE || old(self).slots.slots[i as int].kind == SLOT_BUDGET)
                ==> final(self).sched == old(self).sched && final(self).log == old(self).log && final(self).budget == old(self).budget
                    && final(self).flags_eq(old(self)),
    {
        let slot = self.slots.slots[i];
        let t = slot.task;
        proof {
            // An armed release slot is its Periodic_Task's own (`inv`).
            if slot.kind == SLOT_RELEASE {
                assert((t as int) < NT && cfg.tasks[t as int].kind == KIND_PERIODIC);
            } else {
                Self::lemma_armed_other_kind(old(self), cfg, i as int);
            }
        }
        if slot.kind == SLOT_END {
            self.slots.disarm(i);
            proof {
                Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
            }
            self.push_event(cfg, EV_OPERATING_END, 0xFF, 0xFF, 0, 0);
            let ghost mid = *self;
            proof {
                Self::lemma_env_slots(old(self), &mid, cfg, i as int, i as int);
            }
            self.enter_safe_state(cfg);
            proof {
                Self::lemma_kept_trans(old(self), &mid, self, cfg, i as int, -1);
            }
        } else if slot.kind == SLOT_HOUSEKEEPING {
            let next = if self.now + HOUSEKEEPING_PERIOD > cfg.operating_duration { cfg.operating_duration } else { self.now + HOUSEKEEPING_PERIOD };
            self.slots.arm(i, next, SLOT_HOUSEKEEPING, 0xFF);
            proof {
                Self::lemma_consistent_arm_other(old(self), self, cfg, i as int);
                Self::lemma_owned_rearm(old(self), self, cfg, i as int);
                Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
            }
        } else if (t as usize) < NT {
            if slot.kind == SLOT_RELEASE {
                self.periodic_release(cfg, t, i);
            } else if slot.kind == SLOT_DEFER {
                self.deferred_release(cfg, t, i);
            } else if slot.kind == SLOT_DEADLINE {
                // 2026-12-04, later (the audit's low finding, its second half): in
                // the safe state a deadline or Budget event takes no effect
                // (R9.9, R14.4). `timer_event` tests the safe state once, at
                // its entry; a slot served earlier in the same entry can
                // enter it, and until this date the due events after it
                // were still recorded and their responses applied.
                if self.safe_state {
                    self.slots.disarm(i);
                    proof {
                        Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
                        Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
                    }
                } else {
                    self.deadline_miss(cfg, t, i);
                }
            } else if slot.kind == SLOT_BUDGET {
                if self.safe_state {
                    self.slots.disarm(i);
                    proof {
                        Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
                        Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
                    }
                } else {
                    self.budget_event(cfg, t, i);
                }
            } else if slot.kind == SLOT_UNMASK {
                // DD-06: the MIT window is over; Kernel_Arch re-enables the
                // source from `masked` at the next `apply`.
                self.slots.disarm(i);
                proof {
                    Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
                }
                // Property 9 (R19.1): the slot was armed for `mask_until` or the
                // operating duration, whichever is earlier; the mask is lifted
                // only once `mask_until` has passed.
                if self.now >= self.timing.mask_until[t as usize] {
                    let ghost before_unmask = *self;
                    self.timing.unmask(cfg, t);
                    proof {
                        self.lemma_intakes_linked_unmask(&before_unmask, cfg, t as int);
                    }
                }
                proof {
                    Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
                }
            } else {
                self.slots.disarm(i);
                proof {
                    Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
                    Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
                }
            }
        } else {
            self.slots.disarm(i);
            proof {
                Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
                Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
            }
        }
    }

    /// R9.1, R9.2, R9.7, R9.8: the nominal instant of Periodic_Task `t`
    /// arrived. The Release becomes pending unless one is already pending
    /// (discard with MIT_Violation), and the next nominal instant is armed.
    // 2026-12-04: 40 until the safe-state branch.
    #[verifier::rlimit(120)]
    #[verifier::spinoff_prover]
    fn periodic_release(&mut self, cfg: &Config<NT, NR, NP>, t: u8, i: usize)
        requires old(self).inv(cfg), (t as int) < NT, i < NS,
            old(self).slots.slots[i as int].armed, old(self).slots.slots[i as int].kind == SLOT_RELEASE,
            old(self).slots.slots[i as int].task == t,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).periodic_env(old(self), cfg, i as int),
            final(self).periodic_release_served(old(self), cfg, t as int),
            // A periodic Release never touches the MIT history.
            final(self).timing.has_last == old(self).timing.has_last,
            final(self).timing.last_due == old(self).timing.last_due,
            final(self).timing.deferred_until == old(self).timing.deferred_until,
            // R9.8, R10.7: a periodic Release that becomes due while one is
            // pending is discarded, and one MIT_Violation is recorded against
            // the Task's own Partition; below the threshold the pending
            // Release is unchanged. Only the next nominal instant is armed
            // after it.
            old(self).periodic_discards(cfg, t as int) ==> exists|v: Self|
                #[trigger] v.violation_applied(old(self), cfg, cfg.tasks[t as int].partition as int, t as int)
                    && final(self).sched == v.sched && final(self).budget == v.budget && final(self).flags_eq(&v),
    {
        proof {
            assert(cfg.slot_ok(t as int));
            assert(cfg.task_ok(t as int));
            // The armed release slot is t's own (`inv`): t is periodic and i its slot.
            assert(cfg.tasks[t as int].kind == KIND_PERIODIC);
            assert((cfg.slot_release[t as int] as int) == i as int);
            Self::lemma_release_slot_apart(cfg, t as int);
        }
        let partition = cfg.tasks[t as usize].partition;
        let nominal = self.timing.nominal[t as usize];
        if cfg.tasks[t as usize].kind != KIND_PERIODIC {
            // Unreachable (above); kept as the executable guard.
            proof {
                assert(false);
            }
            self.slots.disarm(i);
            return;
        }
        // R9.9: a Job whose absolute deadline lies beyond the operating
        // duration can never complete within it; its Release is not made.
        let within_duration = nominal + cfg.tasks[t as usize].deadline <= cfg.operating_duration;
        // 2026-12-04 (the audit's low finding): no Release is made in the
        // safe state (R9.9, R14.4). `timer_event` tests the safe state once,
        // at its entry; a slot served earlier in the same entry can enter it
        // (a Deadline miss or an Overrun whose response is the safe state,
        // the end of the operating duration), and until this date a release
        // slot due at the same entry still made its Release pending, armed
        // the Task's deadline slot and recorded the Release after the safe
        // state. The nominal instant advances as for a stopped Partition;
        // a Release already pending is discarded as before (R9.8).
        if !self.stopped[partition as usize] && within_duration {
            if self.sched.release[t as usize] == REL_NONE && !self.safe_state {
                if self.sched.job[t as usize] == JOB_RUNNING {
                    // R9.7: the previous Job has not completed; the Release waits.
                    // Audit of 2026-12-20 (low): a Job that a Health_Monitor
                    // action ended and Kernel_Arch has not unwound yet
                    // (`JOB_KILLED`) has ended (R7.1); the Release waits
                    // for the unwind all the same, but no overlap is
                    // reported for it. Until 2026-12-22 the test was
                    // `!= JOB_NONE`, and the Release after a Partition's
                    // restart was reported as an overlap with the Job the
                    // restart ended.
                    self.push_event(cfg, EV_RELEASE_OVERLAP, t, partition, PRS_RELEASE, 0);
                }
                self.sched.make_pending(cfg, t);
                self.timing.periodic_due(cfg, t, nominal);
                let deadline = nominal + cfg.tasks[t as usize].deadline;
                let ghost before = *self;
                self.slots.arm(cfg.slot_deadline[t as usize] as usize, deadline, SLOT_DEADLINE, t);
                proof {
                    Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_deadline[t as int] as int);
                    self.lemma_release_match_kept(old(self), cfg, -1);
                    self.lemma_top_kept(old(self), cfg);
                }
                proof {
                    let pre = *self;
                    self.history@ = self.history@.push(pre.step_now(ST_RELEASE, t as int, nominal as int));
                    Self::lemma_record(&pre, self, cfg, ST_RELEASE, t as int, nominal as int);
                }
                proof {
                    // The Release step is the last of the history, at the nominal instant.
                    let k = old(self).history@.len() as int;
                    assert(self.release_step(k, t as int));
                    assert(self.history@[k].arg == nominal as int);
                    assert(exists|k: int| old(self).history@.len() <= k < self.history@.len()
                        && #[trigger] self.release_step(k, t as int) && self.history@[k].arg == nominal as int);
                    // Every other Periodic_Task is kept: only t's deadline slot was armed.
                    Self::lemma_env_slots(old(self), self, cfg, i as int, cfg.slot_deadline[t as int] as int);
                }
            } else if self.sched.release[t as usize] != REL_NONE {
                // R9.8: a Release is already pending; discard this one.
                let ghost before = *self;
                self.mit_violation(cfg, t, partition, t);
                proof {
                    self.lemma_violation_keeps_timing(&before, cfg, partition as int, t as int);
                    assert(before == *old(self));
                }
            } else {
                // The safe state: nothing is made.
                proof {
                    assert(*self == *old(self) && self.safe_state);
                    Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
                }
            }
        } else {
            proof {
                Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
            }
        }
        let ghost v = *self;
        proof {
            assert(v.periodic_env(old(self), cfg, i as int));
            assert(v.timing.k[t as int] == old(self).timing.k[t as int]);
            assert(v.timing.nominal[t as int] == old(self).timing.nominal[t as int]);
        }
        match self.timing.advance_periodic(cfg, t) {
            Some(next) => {
                self.slots.arm(i, next, SLOT_RELEASE, t);
                proof {
                    Self::lemma_consistent_arm_release(&v, self, cfg, t as int);
                }
            }
            None => {
                self.slots.disarm(i);
                proof {
                    Self::lemma_consistent_disarm(&v, self, cfg, i as int);
                }
            }
        }
        proof {
            Self::lemma_env_slots(&v, self, cfg, i as int, i as int);
            Self::lemma_kept_trans(old(self), &v, self, cfg, i as int, i as int);
            assert(self.history@ == v.history@);
            Self::lemma_served_after_advance(old(self), &v, self, cfg, t as int, i as int);
            if old(self).periodic_discards(cfg, t as int) {
                assert(v.violation_applied(old(self), cfg, partition as int, t as int)
                    && self.sched == v.sched && self.budget == v.budget && self.flags_eq(&v));
            }
        }
    }

    /// R10.2: a deferred Release becomes due.
    fn deferred_release(&mut self, cfg: &Config<NT, NR, NP>, t: u8, i: usize)
        requires old(self).inv(cfg), (t as int) < NT, i < NS,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).budget == old(self).budget,
            final(self).periodic_env(old(self), cfg, i as int),
            // R10.2: the deferred Release becomes due, and pending, exactly one
            // MIT after the previous accepted Release, which it then replaces
            // as the previous accepted due instant.
            old(self).deferral_fires(cfg, t as int) ==> final(self).sched.release[t as int] == REL_PENDING
                && final(self).timing.has_last[t as int]
                && final(self).timing.due[t as int] == old(self).timing.deferred_until[t as int]
                && final(self).timing.last_due[t as int] == old(self).timing.deferred_until[t as int]
                && final(self).timing.last_due[t as int] as int
                    == old(self).timing.last_due[t as int] as int + cfg.tasks[t as int].period as int,
            // R9.9: a deferred Release whose Job could not complete within the
            // operating duration is dropped.
            !old(self).stopped[cfg.tasks[t as int].partition as int]
                && old(self).sched.release[t as int] == REL_DEFERRED && !old(self).deferral_fires(cfg, t as int)
                ==> final(self).sched.release[t as int] == REL_NONE,
            // A deferral event of a stopped Partition, or for a Release no
            // longer deferred, changes nothing but its slot.
            old(self).stopped[cfg.tasks[t as int].partition as int] || old(self).sched.release[t as int] != REL_DEFERRED
                ==> final(self).sched == old(self).sched && final(self).timing == old(self).timing,
            forall|u: int| 0 <= u < NT && u != t ==> final(self).sched.release[u] == old(self).sched.release[u],
            final(self).jobs_eq(old(self)), final(self).budget == old(self).budget, final(self).flags_eq(old(self)),
            final(self).mit_spaced(old(self), cfg),
    {
        proof {
            assert(cfg.slot_ok(t as int));
            assert(cfg.task_ok(t as int));
            Self::lemma_release_slot_apart(cfg, t as int);
        }
        self.slots.disarm(i);
        proof {
            Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
        }
        let partition = cfg.tasks[t as usize].partition;
        if self.stopped[partition as usize] || self.sched.release[t as usize] != REL_DEFERRED {
            proof {
                Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
            }
            return;
        }
        proof {
            // A deferred Release is a Sporadic_Task's (`inv`): no Periodic_Task is t.
            assert(cfg.tasks[t as int].kind == KIND_SPORADIC);
        }
        let at = self.timing.deferred_until[t as usize];
        if at + cfg.tasks[t as usize].deadline > cfg.operating_duration {
            // R9.9: cannot complete within the operating duration.
            self.sched.clear_release(cfg, t);
            proof {
                assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != i as int
                    implies self.periodic_kept(old(self), cfg, u) by {
                    assert(cfg.slot_ok(u));
                    assert(u != t as int);
                }
                assert(self.periodic_env(old(self), cfg, i as int));
            }
            return;
        }
        self.timing.deferred_due_clamped(cfg, t, at);
        self.sched.make_pending(cfg, t);
        let deadline = at + cfg.tasks[t as usize].deadline;
        let ghost before = *self;
        self.slots.arm(cfg.slot_deadline[t as usize] as usize, deadline, SLOT_DEADLINE, t);
        proof {
            Self::lemma_consistent_arm_other(&before, self, cfg, cfg.slot_deadline[t as int] as int);
            self.lemma_release_match_kept(old(self), cfg, t as int);
            self.lemma_release_spaced(old(self), cfg, t as int, at as int);
            self.lemma_top_kept(old(self), cfg);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_RELEASE, t as int, at as int));
            Self::lemma_record(&pre, self, cfg, ST_RELEASE, t as int, at as int);
        }
        proof {
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != i as int
                implies self.periodic_kept(old(self), cfg, u) by {
                assert(cfg.slot_ok(u));
                assert(u != t as int);
            }
            assert(self.periodic_env(old(self), cfg, i as int));
        }
    }

    /// R9.6: the absolute deadline of a Release passed while its Job had
    /// not completed (the slot is disarmed on completion).
    fn deadline_miss(&mut self, cfg: &Config<NT, NR, NP>, t: u8, i: usize)
        requires old(self).inv(cfg), (t as int) < NT, i < NS,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).timing.unmasked_only(&old(self).timing),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).periodic_env(old(self), cfg, i as int),
            // 2026-12-03: the slot disarmed, the miss recorded, the response applied.
            final(self).deadline_missed(old(self), cfg, t as int, i as int),
    {
        self.slots.disarm(i);
        proof {
            assert(cfg.task_ok(t as int));
            Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
        }
        let partition = cfg.tasks[t as usize].partition;
        self.push_event(cfg, EV_DEADLINE_MISS, t, partition, PRS_BUDGET, 0);
        let ghost before = *self;
        proof {
            Self::lemma_env_slots(old(self), &before, cfg, i as int, i as int);
        }
        let response = cfg.partitions[partition as usize].deadline_response;
        self.apply_response(cfg, partition, response, EV_DEADLINE_MISS, t);
        proof {
            assert(before.miss_logged(old(self), t as int, partition as int, i as int));
            self.lemma_response_keeps_timing(&before, cfg, partition as int, response, t as int);
            Self::lemma_kept_trans(old(self), &before, self, cfg, i as int, -1);
        }
    }

    /// R18.2, R18.3: the Budget compare of the executing Job fired. The
    /// cycles consumed since it last resumed were charged by `timer_event`
    /// on entry, as at every timed event (task 19.1); an Overrun not yet
    /// reported for this Job triggers the Partition's Overrun_Response,
    /// otherwise the compare is re-armed for the remainder. A Job that
    /// runs on after its Overrun (RECORD_AND_CONTINUE, R18.6) has its
    /// compare re-armed with no remainder at every resume, which fires at
    /// once: `Budget::reported` keeps the Overrun recorded once per Job,
    /// not once per resume (the HIL response suite found a dozen records
    /// of one Overrun, task 7.5). Until 2026-11-05 "already reported" was
    /// inferred from the account having been past the Budget before this
    /// event's charge; an account that crossed the Budget at a
    /// preemption's charge was then taken for reported, and the Job ran on
    /// with no compare and no Overrun (Verification_Plan 11.6).
    fn budget_event(&mut self, cfg: &Config<NT, NR, NP>, t: u8, i: usize)
        requires old(self).inv(cfg), (t as int) < NT, i < NS,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).timing.unmasked_only(&old(self).timing),
            // R18.1: the event judges and responds; it charges nothing.
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).periodic_env(old(self), cfg, i as int),
            // R18.6: an Overrun already reported for this Job is not reported again.
            old(self).budget.reported[t as int] ==> final(self).log == old(self).log
                && final(self).budget == old(self).budget && final(self).sched == old(self).sched,
            // R18.2: the executing Job's Overrun, found by this event, is
            // reported (unless the response ended its Partition, which
            // reset its account).
            old(self).sched.depth > 0 && old(self).sched.top() == t as int && !old(self).budget.reported[t as int]
                && old(self).budget.used[t as int] > cfg.tasks[t as int].budget
                ==> final(self).budget.reported[t as int] || final(self).budget.used[t as int] == 0,
    {
        self.slots.disarm(i);
        proof {
            Self::lemma_consistent_disarm(old(self), self, cfg, i as int);
            Self::lemma_env_slots(old(self), self, cfg, i as int, i as int);
        }
        if self.sched.depth == 0 || self.sched.stack[self.sched.depth - 1] != t {
            return;
        }
        if self.budget.reported[t as usize] {
            return;
        }
        if self.budget.overrun(cfg, t) {
            proof {
                assert(cfg.task_ok(t as int));
            }
            self.budget.report(cfg, t);
            let partition = cfg.tasks[t as usize].partition;
            // R18.2: the Overrun is marked reported here, before the response
            // (stated at once, so that an omitted mark fails this assertion).
            assert(self.budget.reported[t as int]);
            self.push_event(cfg, EV_OVERRUN, t, partition, PRS_BUDGET, self.budget.used[t as usize]);
            let ghost before = *self;
            proof {
                Self::lemma_env_slots(old(self), &before, cfg, i as int, i as int);
            }
            let response = cfg.partitions[partition as usize].overrun_response;
            self.apply_response(cfg, partition, response, EV_OVERRUN, t);
            proof {
                self.lemma_response_keeps_timing(&before, cfg, partition as int, response, t as int);
                Self::lemma_kept_trans(old(self), &before, self, cfg, i as int, -1);
            }
        } else {
            self.arm_budget(cfg, t);
            proof {
                Self::lemma_release_slot_apart(cfg, t as int);
                Self::lemma_env_slots(old(self), self, cfg, i as int, cfg.slot_budget[t as int] as int);
            }
        }
    }

    // ------------------------------------------------------- Health_Monitor

    /// `self` is `old` with one event pushed, the log's newest: its kind,
    /// Task and Partition as given, and nothing else of the state changed.
    pub open spec fn event_pushed(&self, old: &Self, kind: u8, task: int, partition: int) -> bool {
        &&& self.log.view().len() > 0
        &&& self.log.view().last().kind == kind && self.log.view().last().task as int == task
            && self.log.view().last().partition as int == partition
        &&& self.sched == old.sched && self.timing == old.timing && self.slots == old.slots && self.budget == old.budget
        &&& self.stopped == old.stopped && self.safe_state == old.safe_state && self.started == old.started && self.now == old.now
    }

    /// R14.3, R14.4, R14.6 (2026-11-22): what a fault of kind `kind` does,
    /// in its order. First its event is recorded on the state as found:
    /// against the executing Job's Task and that Task's Partition, or
    /// against no Task and the Kernel (0xFF, 0xFF) when the fault is the
    /// Kernel's or no Job executes. Then, on that state, the Partition's
    /// declared fault response is applied, or the safe state entered. The
    /// response may log events of its own after the fault's; whether an
    /// event is later overwritten is the ring's (`Log::push`, R14.7).
    pub open spec fn fault_recorded(&self, old: &Self, cfg: &Config<NT, NR, NP>, kind: u8, kernel: bool) -> bool {
        if kernel || old.sched.depth == 0 {
            exists|mid: Self| #[trigger] mid.event_pushed(old, kind, 0xFF, 0xFF)
                && self.safe_state && self.jobs_eq(&mid) && self.history_extends(&mid)
        } else {
            let t = old.sched.top();
            let p = cfg.tasks[t].partition as int;
            exists|mid: Self| #[trigger] mid.event_pushed(old, kind, t, p)
                && self.response_applied(&mid, cfg, p, cfg.partitions[p].fault_response, t)
        }
    }

    /// A fault attributed to the executing Job's Partition (R14.3), or to
    /// the Kernel when `kernel` is set (R14.4).
    pub fn fault(&mut self, cfg: &Config<NT, NR, NP>, kind: u8, kernel: bool)
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            // R14.4: a Kernel fault, or a fault with no Job executing, enters
            // the safe state.
            kernel || old(self).sched.depth == 0 ==> final(self).safe_state && final(self).no_release()
                && final(self).jobs_eq(old(self)),
            // R14.3, R14.5: otherwise the executing Job's Partition receives its
            // declared fault response.
            !kernel && old(self).sched.depth > 0 ==> final(self).response_applied(old(self), cfg,
                cfg.tasks[old(self).sched.top()].partition as int,
                cfg.partitions[cfg.tasks[old(self).sched.top()].partition as int].fault_response,
                old(self).sched.top()),
            // Every response keeps the MIT history (R14.5).
            final(self).timing.unmasked_only(&old(self).timing), final(self).mit_spaced(old(self), cfg),
            // R14.3, R14.6 (2026-11-22): the fault's event is recorded first,
            // against the executing Job's Task and Partition or the Kernel.
            final(self).fault_recorded(old(self), cfg, kind, kernel),
    {
        let prs = fault_prs(kind);
        if kernel || self.sched.depth == 0 {
            self.push_event(cfg, kind, 0xFF, 0xFF, prs, 0);
            let ghost mid0 = *self;
            self.enter_safe_state(cfg);
            proof {
                assert(mid0.event_pushed(old(self), kind, 0xFF, 0xFF));
            }
            return;
        }
        let t = self.sched.stack[self.sched.depth - 1];
        proof {
            assert(cfg.task_ok(t as int));
        }
        let partition = cfg.tasks[t as usize].partition;
        self.push_event(cfg, kind, t, partition, prs, 0);
        let ghost mid = *self;
        let response = cfg.partitions[partition as usize].fault_response;
        self.apply_response(cfg, partition, response, kind, t);
        proof {
            assert(mid.event_pushed(old(self), kind, t as int, partition as int));
            assert(self.response_applied(&mid, cfg, partition as int, response, t as int));
            self.lemma_same_but_log(&mid, old(self), cfg, partition as int, response, t as int);
            self.lemma_response_keeps_timing(&mid, cfg, partition as int, response, t as int);
        }
    }

    /// R42.4, R14.6 (2026-12-03): what a fault raised against Task `t`
    /// does, in its order (`fault_recorded` for a Task that is not the
    /// executing one). First its event is recorded on the state as found,
    /// against `t` and `t`'s Partition; then that Partition's declared
    /// fault response is applied.
    pub open spec fn fault_of_recorded(&self, old: &Self, cfg: &Config<NT, NR, NP>, kind: u8, t: int) -> bool {
        let p = cfg.tasks[t].partition as int;
        exists|mid: Self| #[trigger] mid.event_pushed(old, kind, t, p)
            && self.response_applied(&mid, cfg, p, cfg.partitions[p].fault_response, t)
    }

    /// R42.4 (task 21.4): a fault attributed to Task `t`'s Partition by a
    /// Job of another Partition: the receiver of a message `t` sent whose
    /// validation function rejected it. The event is recorded against `t`
    /// and `t`'s Partition receives its declared fault response, whether
    /// or not one of its Jobs is executing (an END_JOB response with no
    /// executing Job of `t` escalates to the restart, as R18.4 has it for
    /// a Job holding a Resource). The executing Job's Partition is left as
    /// R14.9 requires unless it is `t`'s own.
    pub fn fault_of(&mut self, cfg: &Config<NT, NR, NP>, kind: u8, t: u8)
        requires old(self).inv(cfg), (t as int) < NT,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).response_applied(old(self), cfg,
                cfg.tasks[t as int].partition as int,
                cfg.partitions[cfg.tasks[t as int].partition as int].fault_response,
                t as int),
            final(self).timing.unmasked_only(&old(self).timing), final(self).mit_spaced(old(self), cfg),
            // R42.4 (2026-12-03): the event is recorded first, against `t`.
            final(self).fault_of_recorded(old(self), cfg, kind, t as int),
    {
        let prs = fault_prs(kind);
        proof {
            assert(cfg.task_ok(t as int));
        }
        let partition = cfg.tasks[t as usize].partition;
        self.push_event(cfg, kind, t, partition, prs, 0);
        let ghost mid = *self;
        let response = cfg.partitions[partition as usize].fault_response;
        self.apply_response(cfg, partition, response, kind, t);
        proof {
            assert(mid.event_pushed(old(self), kind, t as int, partition as int));
            self.lemma_same_but_log(&mid, old(self), cfg, partition as int, response, t as int);
            self.lemma_response_keeps_timing(&mid, cfg, partition as int, response, t as int);
        }
    }

    /// DD-10, R14.5: applies one response of the closed sets.
    #[verifier::spinoff_prover]
    fn apply_response(&mut self, cfg: &Config<NT, NR, NP>, partition: u8, response: u8, cause: u8, t: u8)
        requires old(self).inv(cfg), (partition as int) < NP, (t as int) < NT,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).response_applied(old(self), cfg, partition as int, response, t as int),
            // R18.1: no response charges an account; a Partition-ending
            // response resets its Tasks' accounts (an ended Job's account
            // is otherwise reset by its Task's next dispatch).
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).budget.reported_kept(&old(self).budget),
            final(self).periodic_env(old(self), cfg, -1),
    {
        if response == RESP_RECORD_ONLY || response == RESP_RECORD_AND_CONTINUE {
            proof {
                Self::lemma_env_slots(old(self), self, cfg, -1, -1);
            }
            return;
        }
        if response == RESP_END_JOB {
            // Ends the executing Job if it belongs to the Partition; escalates to
            // RESTART_PARTITION when the Job holds a Resource (R18.4).
            if self.sched.depth > 0 {
                let top = self.sched.stack[self.sched.depth - 1];
                if top == t {
                    let holds_nothing = self.top_holds_nothing_exec();
                    if holds_nothing {
                        self.push_event(cfg, EV_END_JOB, t, partition, 0, cause as u32);
                        let ghost mid = *self;
                        proof {
                            Self::lemma_env_slots(old(self), &mid, cfg, -1, -1);
                        }
                        self.end_top(cfg);
                        proof {
                            assert(mid.sched == old(self).sched);
                            assert(self.stack_prefix_of(old(self)));
                            self.lemma_others_same_but_log(&mid, old(self), cfg, cfg.tasks[t as int].partition as int);
                            Self::lemma_kept_trans(old(self), &mid, self, cfg, -1, -1);
                        }
                        // Audit finding 7 (2026-11-13): the ended Job of a
                        // Sporadic_Task ends its MIT window as a returning
                        // one does (DD-06): the source is unmasked when the
                        // window is over, else the unmask event is armed.
                        // Until this date END_JOB left an interrupt-bound
                        // source masked until its Partition's next restart.
                        proof {
                            assert(cfg.task_ok(t as int));
                        }
                        if cfg.tasks[t as usize].kind == KIND_SPORADIC {
                            let ghost e = *self;
                            self.end_mit_window(cfg, t);
                            proof {
                                assert(self.sched == e.sched);
                                assert(self.stack_prefix_of(old(self)));
                                assert(cfg.slot_ok(t as int));
                                Self::lemma_release_slot_apart(cfg, t as int);
                                Self::lemma_env_slots(&e, self, cfg, -1, cfg.slot_deadline[t as int] as int);
                                Self::lemma_kept_trans(old(self), &e, self, cfg, -1, -1);
                                // R14.9: the unmask touches t's source and t's deadline slot only.
                                let pt = cfg.tasks[t as int].partition as int;
                                assert(e.others_unchanged(old(self), cfg, pt));
                                assert forall|u: int| 0 <= u < NT && (#[trigger] cfg.tasks[u].partition as int) != pt
                                    implies self.task_unchanged(old(self), cfg, u) by {
                                    Self::lemma_slots_apart(cfg, t as int, u);
                                    Self::lemma_slots_own(cfg, u);
                                    assert(e.task_unchanged(old(self), cfg, u));
                                }
                                assert(self.others_unchanged(old(self), cfg, pt));
                            }
                        }
                        return;
                    }
                }
            }
            self.restart_partition(cfg, partition, cause);
            return;
        }
        if response == RESP_RESTART_PARTITION {
            self.restart_partition(cfg, partition, cause);
            return;
        }
        if response == RESP_STOP_PARTITION {
            self.stop_partition(cfg, partition, cause);
            return;
        }
        self.enter_safe_state(cfg);
    }

    /// Ends the executing Job by force (R8.9) and resumes the preempted one.
    /// The first half of `end_top`: ends the executing Job by force,
    /// records the step, and disarms its events. Split from `end_top` so
    /// that the `others_unchanged` proof there and the lock-snapshot
    /// bookkeeping here (task 4.13) are separate solver queries.
    fn end_top_release(&mut self, cfg: &Config<NT, NR, NP>)
        requires old(self).inv(cfg), old(self).sched.depth > 0,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).ended_top(old(self), cfg),
            final(self).flags_eq(old(self)),
            final(self).budget == old(self).budget, final(self).timing == old(self).timing,
            !final(self).slots.armed(cfg.slot_budget[old(self).sched.top()] as int),
            // R9.6 (audit finding 5): the ended Job's deadline event is disarmed;
            // a pending Release's deadline event, in the same slot, is kept
            // (a deferred Release has armed none: finding of 2026-11-17).
            old(self).sched.release[old(self).sched.top() as int] != REL_PENDING ==>
                !final(self).slots.armed(cfg.slot_deadline[old(self).sched.top()] as int),
            old(self).sched.release[old(self).sched.top() as int] == REL_PENDING ==>
                final(self).slots.slots[cfg.slot_deadline[old(self).sched.top()] as int]
                    == old(self).slots.slots[cfg.slot_deadline[old(self).sched.top()] as int],
            forall|j: int| 0 <= j < NS && j != cfg.slot_budget[old(self).sched.top()] && j != cfg.slot_deadline[old(self).sched.top()]
                ==> final(self).slots.slots[j] == old(self).slots.slots[j],
    {
        let t = self.sched.stack[self.sched.depth - 1];
        proof {
            assert(cfg.slot_ok(t as int));
            assert(cfg.task_ok(t as int));
        }
        // As in `job_return`: the Budget event first (`budget_slots_owned`).
        let ghost b1 = *self;
        self.slots.disarm(cfg.slot_budget[t as usize] as usize);
        proof {
            Self::lemma_consistent_disarm(&b1, self, cfg, cfg.slot_budget[t as int] as int);
        }
        let released = self.sched.end_job(cfg);
        proof {
            self.lemma_rel_shrink(old(self), ST_KILL, t as int, 1);
            self.lemma_release_match_kept(old(self), cfg, -1);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_KILL, t as int, 1));
            Self::lemma_record(&pre, self, cfg, ST_KILL, t as int, 1);
        }
        if released > 0 {
            self.push_event(cfg, EV_RESOURCE_RELEASED, t, cfg.tasks[t as usize].partition, 1u64 << 7, released as u32);
        }
        if self.sched.release[t as usize] != REL_PENDING {
            let ghost b2 = *self;
            self.slots.disarm(cfg.slot_deadline[t as usize] as usize);
            proof {
                Self::lemma_consistent_disarm(&b2, self, cfg, cfg.slot_deadline[t as int] as int);
            }
        }
    }

    fn end_top(&mut self, cfg: &Config<NT, NR, NP>)
        requires old(self).inv(cfg), old(self).sched.depth > 0,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).periodic_env(old(self), cfg, -1),
            // `Sched::end_job` lifted (Property 6, R8.9).
            final(self).ended_top(old(self), cfg),
            final(self).flags_eq(old(self)),
            final(self).budget == old(self).budget, final(self).timing == old(self).timing,
            // R14.9: only the ended Job's Partition is affected.
            final(self).others_unchanged(old(self), cfg, cfg.tasks[old(self).sched.top()].partition as int),
            // With no Release of the ended Job's Task held, its deadline slot is
            // free (for the unmask event of its MIT window, audit finding 7).
            old(self).sched.release[old(self).sched.top() as int] == REL_NONE ==>
                !final(self).slots.armed(cfg.slot_deadline[old(self).sched.top()] as int),
    {
        let t = self.sched.stack[self.sched.depth - 1];
        proof {
            assert(cfg.slot_ok(t as int));
            assert(cfg.task_ok(t as int));
        }
        self.end_top_release(cfg);
        let ghost m = *self;
        if self.sched.depth > 0 {
            let resumed = self.sched.stack[self.sched.depth - 1];
            proof {
                assert(cfg.task_ok(resumed as int));
                // The resumed Job is not the ended one: its Budget slot is
                // none of the ended Job's slots.
                assert(old(self).sched.stack[m.sched.depth - 1] != old(self).sched.stack[old(self).sched.depth - 1]);
                assert(cfg.slots_distinct(resumed as int, t as int));
                assert(cfg.slots_distinct(t as int, resumed as int));
                assert(cfg.slot_ok(resumed as int));
            }
            self.arm_budget(cfg, resumed);
            proof {
                assert((cfg.slot_budget[resumed as int] as int) != (cfg.slot_deadline[t as int] as int));
                assert(self.slots.slots[cfg.slot_deadline[t as int] as int] == m.slots.slots[cfg.slot_deadline[t as int] as int]);
            }
        }
        proof {
            // The slots touched are t's Budget and deadline slots and the
            // resumed Job's Budget slot: no Periodic_Task's release slot.
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                implies self.periodic_kept(old(self), cfg, u) by {
                assert(cfg.slot_ok(u));
                Self::lemma_release_slot_apart(cfg, t as int);
                if m.sched.depth > 0 {
                    Self::lemma_release_slot_apart(cfg, m.sched.top());
                }
                assert(m.slots.slots[cfg.slot_release[u] as int] == old(self).slots.slots[cfg.slot_release[u] as int]);
            }
            assert(self.periodic_env(old(self), cfg, -1));
            let pt = cfg.tasks[t as int].partition as int;
            // Every other Partition's Task keeps its slots: the ones touched
            // here are t's Budget and deadline slots and the resumed Job's
            // Budget slot.
            assert forall|u: int| 0 <= u < NT && (cfg.tasks[u].partition as int) != pt
                implies #[trigger] self.task_unchanged(old(self), cfg, u) by {
                Self::lemma_slots_apart(cfg, t as int, u);
                Self::lemma_slots_own(cfg, u);
                if self.sched.depth > 0 {
                    let r = self.sched.top();
                    if r != u {
                        Self::lemma_slots_apart(cfg, r, u);
                    }
                }
            }
            // Another Partition's lock entries are not the ended Job's, so they
            // sit below the new top of the lock stack.
            assert forall|e: int| 0 <= e < old(self).sched.lock_len && #[trigger] old(self).holder_partition(cfg, e) != pt
                implies e < self.sched.lock_len by {
                assert(!old(self).sched.entry_of_top(e));
            }
            Sched::<NT, NR, NL>::lemma_max_ceiling_mono(cfg, old(self).sched.lock_res,
                self.sched.lock_len as int, old(self).sched.lock_len as int);
        }
    }

    /// Ends every Job of `partition`: the executing one at once, preempted
    /// ones when Kernel_Arch unwinds to them (`kill`); suppresses its
    /// Releases and disarms their deadline and deferral events. Periodic
    /// release events stay armed at the next nominal instants (R14.5); MIT
    /// history is kept. Other Partitions are untouched (R14.9,
    /// `others_unchanged`): only the Partition's own Jobs are ended or
    /// killed, and only its own Releases, events, and Budget accounts change.
    /// Marks the preempted Job at stack position `i` killed (R14.5) and
    /// records the step. Its own function so that the kill loop of
    /// `end_partition_jobs` sees only this specification.
    fn kill_at(&mut self, cfg: &Config<NT, NR, NP>, i: usize)
        requires old(self).inv(cfg), i < old(self).sched.depth,
        ensures final(self).stack_prefix_of(old(self)),
            // The killed Job's Task is exempt until its Partition's Releases are cleared.
            old(self).deadline_slots_owned(cfg) ==> final(self).deadline_slots_owned_but(cfg, old(self).sched.stack[i as int] as int, -1),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).sched.job[old(self).sched.stack[i as int] as int] == JOB_KILLED,
            forall|u: int| 0 <= u < NT && u != old(self).sched.stack[i as int] ==> final(self).sched.job[u] == old(self).sched.job[u],
            final(self).sched.release == old(self).sched.release,
            final(self).sched.depth == old(self).sched.depth, final(self).sched.stack == old(self).sched.stack,
            final(self).sched.ceiling == old(self).sched.ceiling, final(self).sched.lock_len == old(self).sched.lock_len,
            final(self).sched.lock_res == old(self).sched.lock_res, final(self).sched.lock_depth == old(self).sched.lock_depth,
            final(self).sched.start_ceiling == old(self).sched.start_ceiling,
            final(self).timing == old(self).timing, final(self).slots == old(self).slots, final(self).budget == old(self).budget,
            final(self).log == old(self).log, final(self).flags_eq(old(self)), final(self).now == old(self).now,
    {
        let u = self.sched.stack[i];
        self.sched.kill(cfg, i);
        proof {
            self.lemma_release_match_kept(old(self), cfg, -1);
            self.lemma_top_kept(old(self), cfg);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_KILL, u as int, 0));
            Self::lemma_record(&pre, self, cfg, ST_KILL, u as int, 0);
        }
    }

    /// `others_unchanged` composes across two steps when the second keeps
    /// the stack (so the holders of the lock entries and the executing Job
    /// are those of the middle state).
    pub proof fn lemma_others_unchanged_trans(&self, mid: &Self, old: &Self, cfg: &Config<NT, NR, NP>, p: int)
        requires old.inv(cfg), mid.others_unchanged(old, cfg, p), self.others_unchanged(mid, cfg, p),
            self.sched.depth == mid.sched.depth, self.sched.stack == mid.sched.stack,
        ensures self.others_unchanged(old, cfg, p),
    {
        assert forall|u: int| 0 <= u < NT && (#[trigger] cfg.tasks[u].partition as int) != p
            implies self.task_unchanged(old, cfg, u) by {
            assert(mid.task_unchanged(old, cfg, u));
            assert(self.task_unchanged(mid, cfg, u));
        }
        assert forall|e: int| 0 <= e < old.sched.lock_len && #[trigger] old.holder_partition(cfg, e) != p
            implies e < self.sched.lock_len && self.sched.lock_res[e] == old.sched.lock_res[e]
                && self.sched.lock_depth[e] == old.sched.lock_depth[e] by {
            let i = old.sched.lock_depth[e] as int;
            assert(i < old.sched.depth);
            assert(mid.sched.stack[i] == old.sched.stack[i]);
            assert(mid.holder_partition(cfg, e) == old.holder_partition(cfg, e));
        }
    }

    /// Marks every preempted Job of `partition` killed (R14.5); the
    /// executing one, if the Partition's, has been ended already.
    fn kill_partition_jobs(&mut self, cfg: &Config<NT, NR, NP>, partition: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).stack_prefix_of(old(self)),
            // The Partition's Tasks are exempt until its Releases are cleared.
            old(self).deadline_slots_owned(cfg) ==> final(self).deadline_slots_owned_but(cfg, -1, partition as int),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).periodic_env(old(self), cfg, -1),
            final(self).budget == old(self).budget,
            forall|u: int| 0 <= u < NT && cfg.tasks[u].partition == partition ==> final(self).sched.job[u] != JOB_RUNNING,
            final(self).others_unchanged(old(self), cfg, partition as int),
            final(self).timing == old(self).timing,
            final(self).sched.depth == old(self).sched.depth, final(self).sched.stack == old(self).sched.stack,
    {
        let mut i: usize = 0;
        while i < self.sched.depth
            invariant self.inv(cfg), self.history_extends(old(self)), i <= self.sched.depth, (partition as int) < NP,
                old(self).deadline_slots_owned(cfg) ==> self.deadline_slots_owned_but(cfg, -1, partition as int),
                forall|j: int| 0 <= j < i && cfg.tasks[self.sched.stack[j] as int].partition == partition
                    ==> self.sched.job[self.sched.stack[j] as int] != JOB_RUNNING,
                self.others_unchanged(old(self), cfg, partition as int),
                self.timing == old(self).timing, self.budget == old(self).budget, self.slots == old(self).slots,
                self.sched.release == old(self).sched.release,
                self.stopped == old(self).stopped, self.reinit_partition == old(self).reinit_partition,
                self.safe_state == old(self).safe_state, self.mit_violations == old(self).mit_violations,
                self.now == old(self).now,
                self.sched.depth == old(self).sched.depth, self.sched.stack == old(self).sched.stack,
            decreases self.sched.depth - i,
        {
            let u = self.sched.stack[i];
            proof {
                // Stack entries are distinct, so killing entry i leaves the
                // Jobs below it as they were.
                assert forall|j: int| 0 <= j < i implies self.sched.stack[j] != u by {}
            }
            if cfg.tasks[u as usize].partition == partition && self.sched.job[u as usize] != JOB_NONE {
                self.kill_at(cfg, i);
            }
            i = i + 1;
        }
        proof {
            Self::lemma_env_slots(old(self), self, cfg, -1, -1);
            // Every Job of the Partition in progress is on the stack, so it was
            // reached by the loop.
            assert forall|u: int| 0 <= u < NT && cfg.tasks[u].partition == partition
                implies self.sched.job[u] != JOB_RUNNING by {
                if self.sched.job[u] != JOB_NONE {
                    assert(self.sched.in_progress(u));
                    assert(self.sched.on_stack(u));
                    let j = choose|j: int| 0 <= j < self.sched.depth && self.sched.stack[j] == u;
                    assert(cfg.tasks[self.sched.stack[j] as int].partition == partition);
                }
            }
        }
    }

    /// Clears the Releases of `partition`, disarms their events, resets
    /// their Budget accounts, and requests the EasyDMA stop (R17.6).
    fn clear_partition_releases(&mut self, cfg: &Config<NT, NR, NP>, partition: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
            forall|u: int| 0 <= u < NT && cfg.tasks[u].partition == partition ==> old(self).sched.job[u] != JOB_RUNNING,
        ensures final(self).stack_prefix_of(old(self)),
            // The exemption of the Partition's Tasks ends here: none of
            // their deadline slots holds a deadline event afterwards.
            old(self).deadline_slots_owned_but(cfg, -1, partition as int) ==> final(self).deadline_slots_owned(cfg),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).periodic_env(old(self), cfg, -1),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).budget.reported_kept(&old(self).budget),
            final(self).partition_ended(cfg, partition as int),
            final(self).stop_dma[partition as int],
            final(self).others_unchanged(old(self), cfg, partition as int),
            final(self).timing == old(self).timing,
            final(self).sched.depth == old(self).sched.depth, final(self).sched.stack == old(self).sched.stack,
    {
        let mut t: usize = 0;
        while t < NT
            invariant self.inv(cfg), self.history_extends(old(self)), t <= NT, (cfg.slot_count as int) == NS, (partition as int) < NP,
                old(self).deadline_slots_owned_but(cfg, -1, partition as int) ==> self.deadline_slots_owned_but(cfg, -1, partition as int),
                forall|u: int| 0 <= u < t && cfg.tasks[u].partition == partition
                    ==> !((#[trigger] self.slots.slots[cfg.slot_deadline[u] as int]).armed
                        && self.slots.slots[cfg.slot_deadline[u] as int].kind == SLOT_DEADLINE),
                forall|u: int| 0 <= u < NT && cfg.tasks[u].partition == partition ==> self.sched.job[u] != JOB_RUNNING,
                forall|u: int| 0 <= u < t && cfg.tasks[u].partition == partition ==> self.sched.release[u] == REL_NONE,
                self.others_unchanged(old(self), cfg, partition as int),
                self.timing == old(self).timing, self.budget.only_reset_from(&old(self).budget),
                self.budget.reported_kept(&old(self).budget),
                self.periodic_env(old(self), cfg, -1),
                self.sched.depth == old(self).sched.depth, self.sched.stack == old(self).sched.stack,
            decreases NT - t,
        {
            if cfg.tasks[t].partition == partition {
                let ghost b = *self;
                proof {
                    assert(cfg.slot_ok(t as int));
                    assert(cfg.task_ok(t as int));
                    Self::lemma_release_slot_apart(cfg, t as int);
                }
                self.sched.clear_release(cfg, t as u8);
                let ghost b1 = *self;
                if cfg.tasks[t].kind == KIND_SPORADIC && self.timing.masked[t] {
                    // A masked source keeps an unmask event (on the deadline
                    // slot, whose deadline is cleared with the Release) so that
                    // the MIT window still ends (DD-06; R14.5 keeps the MIT state).
                    let at = self.unmask_instant(cfg, t as u8);
                    self.slots.arm(cfg.slot_deadline[t] as usize, at, SLOT_UNMASK, t as u8);
                    proof {
                        Self::lemma_consistent_arm_other(&b1, self, cfg, cfg.slot_deadline[t as int] as int);
                    }
                } else {
                    self.slots.disarm(cfg.slot_deadline[t] as usize);
                    proof {
                        Self::lemma_consistent_disarm(&b1, self, cfg, cfg.slot_deadline[t as int] as int);
                    }
                }
                let ghost b2 = *self;
                if cfg.tasks[t].kind == KIND_SPORADIC && cfg.tasks[t].mit_policy == MIT_DEFER {
                    self.slots.disarm(cfg.slot_release[t] as usize);
                    proof {
                        Self::lemma_consistent_disarm(&b2, self, cfg, cfg.slot_release[t as int] as int);
                    }
                }
                self.budget.reset(t as u8);
                proof {
                    // The slots disarmed here are t's, distinct from every other
                    // Partition's Tasks' slots.
                    assert forall|u: int| 0 <= u < NT && (cfg.tasks[u].partition as int) != partition as int
                        implies self.task_unchanged(old(self), cfg, u) by {
                        Self::lemma_slots_apart(cfg, t as int, u);
                    }
                    // The deadline slots of the Tasks before t are none of t's slots.
                    assert forall|u: int| 0 <= u < t && cfg.tasks[u].partition == partition
                        implies !((#[trigger] self.slots.slots[cfg.slot_deadline[u] as int]).armed
                            && self.slots.slots[cfg.slot_deadline[u] as int].kind == SLOT_DEADLINE) by {
                        Self::lemma_slots_apart(cfg, t as int, u);
                        Self::lemma_slots_own(cfg, u);
                        assert(self.slots.slots[cfg.slot_deadline[u] as int] == b.slots.slots[cfg.slot_deadline[u] as int]);
                    }
                    // No Periodic_Task's release slot was touched (a Periodic_Task's
                    // Release cleared here stays cleared), so every one is kept.
                    assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                        implies self.periodic_kept(&b, cfg, u) by {
                        assert(cfg.slot_ok(u));
                        if cfg.tasks[t as int].kind == KIND_SPORADIC {
                            assert(u != t as int);
                        }
                    }
                    assert(self.periodic_env(&b, cfg, -1));
                    Self::lemma_kept_trans(old(self), &b, self, cfg, -1, -1);
                }
            }
            t = t + 1;
        }
        self.stop_dma[partition as usize] = true;
    }

    /// Ends every Job of `partition` (R14.5): the executing one by force,
    /// the preempted ones by marking, then the Releases. Three functions so
    /// that each solver query stays small.
    fn end_partition_jobs(&mut self, cfg: &Config<NT, NR, NP>, partition: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).periodic_env(old(self), cfg, -1),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).budget.reported_kept(&old(self).budget),
            final(self).partition_ended(cfg, partition as int),
            final(self).stop_dma[partition as int],
            // R14.9: every other Partition is as it was; MIT history is kept.
            final(self).others_unchanged(old(self), cfg, partition as int),
            final(self).timing == old(self).timing,
    {
        // The executing Job first, if it belongs to the Partition.
        if self.sched.depth > 0 {
            let top = self.sched.stack[self.sched.depth - 1];
            proof {
                assert(cfg.task_ok(top as int));
            }
            if cfg.tasks[top as usize].partition == partition {
                self.end_top(cfg);
            }
        }
        let ghost m1 = *self;
        assert(m1.others_unchanged(old(self), cfg, partition as int));
        proof {
            if !(old(self).sched.depth > 0 && cfg.tasks[old(self).sched.top()].partition == partition) {
                Self::lemma_env_slots(old(self), &m1, cfg, -1, -1);
            }
        }
        self.kill_partition_jobs(cfg, partition);
        proof {
            self.lemma_others_unchanged_trans(&m1, old(self), cfg, partition as int);
            Self::lemma_kept_trans(old(self), &m1, self, cfg, -1, -1);
        }
        let ghost m2 = *self;
        self.clear_partition_releases(cfg, partition);
        proof {
            self.lemma_others_unchanged_trans(&m2, old(self), cfg, partition as int);
            Self::lemma_kept_trans(old(self), &m2, self, cfg, -1, -1);
            // The accounts: ended by `end_top` unchanged (`m1`), kept by the kills (`m2`), reset by the clearing.
            Budget::lemma_reported_kept_trans(&old(self).budget, &m2.budget, &self.budget);
        }
    }

    fn restart_partition(&mut self, cfg: &Config<NT, NR, NP>, partition: u8, cause: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)),
            final(self).periodic_env(old(self), cfg, -1),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).budget.reported_kept(&old(self).budget),
            final(self).partition_ended(cfg, partition as int),
            final(self).reinit_partition[partition as int], final(self).stop_dma[partition as int],
            final(self).mit_violations[partition as int] == 0,
            final(self).others_unchanged(old(self), cfg, partition as int),
            final(self).timing == old(self).timing,
    {
        self.push_event(cfg, EV_PARTITION_RESTART, 0xFF, partition, 0, cause as u32);
        let ghost mid = *self;
        proof {
            Self::lemma_env_slots(old(self), &mid, cfg, -1, -1);
        }
        self.end_partition_jobs(cfg, partition);
        let ghost m2 = *self;
        self.mit_violations[partition as usize] = 0;
        self.reinit_partition[partition as usize] = true;
        proof {
            // R10.4: the restart step, from which the Partition's count starts again.
            self.lemma_release_match_kept(&m2, cfg, -1);
            self.lemma_top_kept(&m2, cfg);
        }
        proof {
            let pre = *self;
            self.history@ = self.history@.push(pre.step_now(ST_RESTART, 0, partition as int));
            Self::lemma_record(&pre, self, cfg, ST_RESTART, 0, partition as int);
        }
        proof {
            self.lemma_others_same_but_log(&mid, old(self), cfg, partition as int);
            // The count reset is covered by the re-initialization requested.
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                implies self.periodic_kept(&m2, cfg, u) by {}
            assert(self.periodic_env(&m2, cfg, -1));
            Self::lemma_kept_trans(old(self), &mid, &m2, cfg, -1, -1);
            Self::lemma_kept_trans(old(self), &m2, self, cfg, -1, -1);
        }
    }

    fn stop_partition(&mut self, cfg: &Config<NT, NR, NP>, partition: u8, cause: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).stopped[partition as int],
            final(self).periodic_env(old(self), cfg, -1),
            final(self).budget.only_reset_from(&old(self).budget),
            final(self).budget.reported_kept(&old(self).budget),
            final(self).partition_ended(cfg, partition as int), final(self).stop_dma[partition as int],
            final(self).others_unchanged(old(self), cfg, partition as int),
            final(self).timing == old(self).timing,
    {
        self.push_event(cfg, EV_PARTITION_STOP, 0xFF, partition, 0, cause as u32);
        let ghost mid = *self;
        proof {
            Self::lemma_env_slots(old(self), &mid, cfg, -1, -1);
        }
        self.end_partition_jobs(cfg, partition);
        let ghost m2 = *self;
        self.stopped[partition as usize] = true;
        proof {
            self.lemma_others_same_but_log(&mid, old(self), cfg, partition as int);
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                implies self.periodic_kept(&m2, cfg, u) by {}
            assert(self.periodic_env(&m2, cfg, -1));
            Self::lemma_kept_trans(old(self), &mid, &m2, cfg, -1, -1);
            Self::lemma_kept_trans(old(self), &m2, self, cfg, -1, -1);
        }
    }

    /// R9.9, R12.2, R14.4: the system safe state. No Release becomes
    /// effective afterwards; Kernel_Arch applies the declared outputs.
    pub fn enter_safe_state(&mut self, cfg: &Config<NT, NR, NP>)
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).safe_state,
            final(self).periodic_env(old(self), cfg, -1),
            // No Release stays pending or deferred; the Jobs in progress and
            // the lock stack are untouched (Kernel_Arch applies the outputs).
            final(self).no_release(), final(self).jobs_eq(old(self)),
            final(self).started == old(self).started, final(self).stopped == old(self).stopped,
            final(self).budget == old(self).budget, final(self).slots == old(self).slots,
            final(self).timing == old(self).timing, final(self).mit_spaced(old(self), cfg),
    {
        if !self.safe_state {
            self.push_event(cfg, EV_SAFE_STATE, 0xFF, 0xFF, 0, 0);
        }
        // 2026-12-04: the Releases are cleared before the state is marked,
        // so that the invariant's "no Release in the safe state" holds at
        // every step; until this date the mark came first.
        let ghost marked = *self;
        let mut t: usize = 0;
        while t < NT
            invariant self.inv(cfg), self.history_extends(old(self)), t <= NT, self.safe_state == old(self).safe_state,
                self.history@ == marked.history@, self.log == marked.log,
                self.jobs_eq(old(self)),
                self.started == old(self).started, self.stopped == old(self).stopped,
                self.budget == old(self).budget, self.slots == old(self).slots,
                self.timing == old(self).timing,
                self.reinit_partition == old(self).reinit_partition, self.mit_violations == old(self).mit_violations,
                self.now == old(self).now,
                forall|u: int| 0 <= u < t ==> self.sched.release[u] == REL_NONE,
            decreases NT - t,
        {
            self.sched.clear_release(cfg, t as u8);
            t = t + 1;
        }
        self.safe_state = true;
        proof {
            assert forall|u: int| 0 <= u < NT && #[trigger] cfg.tasks[u].kind == KIND_PERIODIC && (cfg.slot_release[u] as int) != -1
                implies self.periodic_kept(old(self), cfg, u) by {}
            assert(self.periodic_env(old(self), cfg, -1));
        }
    }

    /// R12.2: a boot check failed; the identifiers (a bit set, `detail`)
    /// are logged and the safe state entered without any Release.
    /// Boot information (ORQ-30, ORQ-31): a debugger attached, a watchdog
    /// reset. Logged before the boot checks' verdict; nothing else changes.
    pub fn boot_info(&mut self, cfg: &Config<NT, NR, NP>, debugger: bool, watchdog_reset: bool)
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).history@ == old(self).history@,
            final(self).sched == old(self).sched, final(self).timing == old(self).timing, final(self).slots == old(self).slots,
            final(self).budget == old(self).budget, final(self).flags_eq(old(self)),
    {
        if debugger {
            self.push_event(cfg, EV_DEBUGGER, 0xFF, 0xFF, 0, 1);
        }
        if watchdog_reset {
            self.push_event(cfg, EV_WATCHDOG_RESET, 0xFF, 0xFF, 0, 1);
        }
    }

    pub fn boot_check_failed(&mut self, cfg: &Config<NT, NR, NP>, failed: u32)
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), final(self).safe_state,
            final(self).no_release(), final(self).jobs_eq(old(self)),
            final(self).timing == old(self).timing, final(self).mit_spaced(old(self), cfg),
    {
        self.push_event(cfg, EV_BOOT_CHECK, 0xFF, 0xFF, 0, failed);
        self.enter_safe_state(cfg);
    }

    /// Kernel_Arch acknowledges a Partition re-initialization.
    pub fn ack_reinit(&mut self, cfg: &Config<NT, NR, NP>, partition: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), !final(self).reinit_partition[partition as int],
            final(self).timing == old(self).timing, final(self).mit_spaced(old(self), cfg),
            final(self).sched == old(self).sched,
            final(self).slots == old(self).slots, final(self).started == old(self).started, final(self).safe_state == old(self).safe_state,
            final(self).budget == old(self).budget,
            // Audit of 2026-12-22 (M4): no other mark is touched.
            final(self).stop_dma == old(self).stop_dma,
            forall|q: int| 0 <= q < NP && q != partition as int ==> final(self).reinit_partition[q] == old(self).reinit_partition[q],
    {
        self.reinit_partition[partition as usize] = false;
    }

    /// Kernel_Arch acknowledges that a Partition's EasyDMA transfers are stopped.
    pub fn ack_stop_dma(&mut self, cfg: &Config<NT, NR, NP>, partition: u8)
        requires old(self).inv(cfg), (partition as int) < NP,
        ensures final(self).deadline_kept(old(self), cfg), final(self).stack_prefix_of(old(self)),
            final(self).inv(cfg), final(self).history_extends(old(self)), !final(self).stop_dma[partition as int],
            final(self).timing == old(self).timing, final(self).mit_spaced(old(self), cfg),
            final(self).sched == old(self).sched,
            final(self).slots == old(self).slots, final(self).started == old(self).started, final(self).safe_state == old(self).safe_state,
            final(self).budget == old(self).budget,
            // Audit of 2026-12-22 (M4): no other mark is touched.
            final(self).reinit_partition == old(self).reinit_partition,
            forall|q: int| 0 <= q < NP && q != partition as int ==> final(self).stop_dma[q] == old(self).stop_dma[q],
    {
        self.stop_dma[partition as usize] = false;
    }

    /// The selected Job to pend next (Property 1), for Kernel_Arch to pend
    /// its vector after a transition that may have made a Job eligible.
    /// The selection is the one that the NVIC then takes
    /// (`hw_model::lemma_dispatch_selects_srp_choice`).
    pub fn select(&self, cfg: &Config<NT, NR, NP>) -> (sel: Option<u8>)
        requires self.inv(cfg),
        ensures sel.is_some() ==> self.sched.eligible(cfg, sel.unwrap() as int),
            sel.is_some() ==> crate::hw_model::srp_selection(&self.sched, cfg, sel.unwrap() as int),
            // `Sched::select` lifted: no Job is selected only in the safe state,
            // before instant 0 (PR-34), or when no Job is eligible (R7.1).
            sel.is_some() ==> self.started && !self.safe_state,
            sel.is_none() ==> self.safe_state || !self.started
                || forall|t: int| 0 <= t < NT ==> !self.sched.eligible(cfg, t),
    {
        if self.safe_state || !self.started {
            return None;
        }
        self.sched.select(cfg)
    }

    /// The executing Job's Budget event is armed whenever R7.1 admits no
    /// Task (2026-12-29; R18.2; the audit of 2026-12-22, H4 and its P2): a
    /// Job in progress with no Overrun reported, which goes on executing
    /// because no Task is admitted, has its Budget event armed. `settle`
    /// leaves this state, so every Kernel entry that ends with it does.
    /// The supervisor call's lock did not until that day: served behind
    /// the entry that had admitted a higher Task, it masked the Task again
    /// and left the event disarmed.
    pub open spec fn budget_covered(&self, cfg: &Config<NT, NR, NP>) -> bool {
        self.started && !self.safe_state && self.sched.depth > 0
            && self.sched.job[self.sched.top()] == JOB_RUNNING && !self.budget.reported[self.sched.top()]
            && (forall|t: int| 0 <= t < NT ==> !self.sched.eligible(cfg, t))
            ==> self.slots.slots[cfg.slot_budget[self.sched.top()] as int].armed
    }

    /// No Budget event is armed while a dispatch is pending (2026-11-15,
    /// Verification_Plan 7.3): the state every Kernel entry leaves
    /// (`settle`). A Budget event's timer entry is then never taken ahead
    /// of a pending dispatch, which the response-time analysis has no term
    /// for.
    pub open spec fn dispatch_guard(&self, cfg: &Config<NT, NR, NP>) -> bool {
        (exists|t: int| 0 <= t < NT && self.sched.eligible(cfg, t)) ==> self.no_budget_slot_armed(cfg)
    }

    /// A quieted Kernel state (2026-11-25; `Quieted` of
    /// `Sched/Calls.lean`, here on the source): while the Budget event of
    /// the Job on top is armed, R7.1 admits no Task. It is what a Budget
    /// event's own timer entry needs of the state it finds: no dispatch is
    /// pending ahead of it.
    pub open spec fn quieted(&self, cfg: &Config<NT, NR, NP>) -> bool {
        self.sched.depth > 0 && self.slots.armed(cfg.slot_budget[self.sched.top()] as int)
            ==> forall|t: int| 0 <= t < NT ==> !self.sched.eligible(cfg, t)
    }

    /// The state every Kernel entry leaves (`dispatch_guard`, which
    /// `settle` establishes and the entry cores of Kernel_Arch carry to
    /// their return) is quieted, and with `inv` the two say the same: an
    /// armed Budget slot is the top Job's (`budget_slots_owned`).
    pub proof fn lemma_guard_quieted(&self, cfg: &Config<NT, NR, NP>)
        requires self.inv(cfg),
        ensures self.dispatch_guard(cfg) <==> self.quieted(cfg),
    {
        if self.sched.depth > 0 {
            assert(cfg.task_ok(self.sched.top()));
        }
        if self.quieted(cfg) && exists|t: int| 0 <= t < NT && self.sched.eligible(cfg, t) {
            assert forall|u: int| 0 <= u < NT implies !#[trigger] self.slots.slots[cfg.slot_budget[u] as int].armed by {
                if self.slots.slots[cfg.slot_budget[u] as int].armed {
                    assert(self.sched.depth > 0 && self.sched.top() == u);
                    assert(self.slots.armed(cfg.slot_budget[self.sched.top()] as int));
                }
            }
        }
    }

    /// In a quieted state with the top Job's Budget event armed, `select`
    /// returns no Task (the statement as the Lean proof has it): whatever
    /// satisfies the contract of `select`, and of `Sched::select`, for this
    /// state is `None`. A lemma about the contract, so that no executable
    /// function is added to the Kernel for it.
    pub proof fn lemma_quieted_selects_none(&self, cfg: &Config<NT, NR, NP>, sel: Option<u8>)
        requires self.quieted(cfg),
            self.sched.depth > 0, self.slots.armed(cfg.slot_budget[self.sched.top()] as int),
            sel.is_some() ==> (sel.unwrap() as int) < NT && self.sched.eligible(cfg, sel.unwrap() as int),
        ensures sel.is_none(),
    {
    }

    /// The executing Job's Budget event was disarmed by `settle` for a
    /// dispatch, and its slot still holds it: the Job is in progress with no
    /// Overrun reported.
    pub open spec fn budget_event_held(&self, cfg: &Config<NT, NR, NP>) -> bool {
        let t = self.sched.top();
        let s = self.slots.slots[cfg.slot_budget[t] as int];
        &&& self.started && !self.safe_state && self.sched.depth > 0
        &&& self.sched.job[t] == JOB_RUNNING && !self.budget.reported[t]
        &&& !s.armed && s.kind == SLOT_BUDGET && s.task as int == t
    }

    /// The last step of every Kernel entry (2026-11-15): the selection of
    /// `select`, with the executing Job's Budget event settled for it.
    ///
    /// When R7.1 admits a Task (`Sched::select`), its dispatch is pended
    /// (or, before instant 0 and in the safe state, nothing is dispatched
    /// and nothing executes on) and the executing Job
    /// is about to be preempted: its Budget event is disarmed here, in the
    /// same entry (the second component is true when a slot was disarmed,
    /// so that Kernel_Arch cancels a compare already pended for it).
    /// `dispatch` disarmed it only at the dispatch's own entry, and a
    /// compare that fired in between gave the Budget event a timer entry
    /// of its own ahead of the dispatch. The event is armed again when the
    /// Job resumes (`job_return`, `end_top`).
    ///
    /// When no Job is selected and the executing Job is in progress with
    /// no Overrun reported and no Budget event armed, the event is armed
    /// again: a dispatch pended by an earlier entry was
    /// withdrawn (its Task's Release dropped by a response before the
    /// vector was taken, section 5.8), and the Job goes on executing. The
    /// instant is the one the event had (2026-12-16): disarming it here
    /// keeps it in the slot (`Slots::hold`). Until then it was computed
    /// from the remaining Budget at the Job's last charge, without the
    /// cycles the Job had run since, so the event came late by those when
    /// the entry that pended the dispatch took no charge (an intake). A
    /// slot that holds no such event is armed for the remaining Budget.
    pub fn settle(&mut self, cfg: &Config<NT, NR, NP>) -> (r: (Option<u8>, bool))
        requires old(self).inv(cfg),
        ensures final(self).deadline_kept(old(self), cfg), final(self).inv(cfg), final(self).history@ == old(self).history@,
            final(self).stack_prefix_of(old(self)),
            final(self).sched == old(self).sched, final(self).timing == old(self).timing,
            final(self).budget == old(self).budget, final(self).log == old(self).log,
            final(self).flags_eq(old(self)),
            // The selection is `select`'s.
            r.0.is_some() ==> old(self).sched.eligible(cfg, r.0.unwrap() as int),
            r.0.is_some() ==> crate::hw_model::srp_selection(&old(self).sched, cfg, r.0.unwrap() as int),
            r.0.is_some() ==> old(self).started && !old(self).safe_state,
            r.0.is_none() ==> old(self).safe_state || !old(self).started
                || forall|t: int| 0 <= t < NT ==> !old(self).sched.eligible(cfg, t),
            // No Budget event stays armed with a dispatch pending.
            r.0.is_some() ==> final(self).no_budget_slot_armed(cfg),
            final(self).dispatch_guard(cfg),
            // 2026-12-29: and the executing Job's is armed with none admitted.
            final(self).budget_covered(cfg),
            // The slot is disarmed exactly when R7.1 admits a Task.
            (exists|t: int| 0 <= t < NT && old(self).sched.eligible(cfg, t)) ==> final(self).no_budget_slot_armed(cfg),
            // Only the executing Job's Budget slot changes.
            old(self).sched.depth == 0 ==> final(self).slots == old(self).slots,
            old(self).sched.depth > 0 ==> forall|j: int| 0 <= j < NS && j != cfg.slot_budget[old(self).sched.top()]
                ==> final(self).slots.slots[j] == old(self).slots.slots[j],
            r.1 ==> old(self).sched.depth > 0
                && old(self).slots.armed(cfg.slot_budget[old(self).sched.top()] as int),
            !r.1 && r.0.is_some() ==> final(self).slots == old(self).slots,
            // 2026-12-16: the event disarmed for a dispatch is kept in its slot,
            r.1 ==> final(self).slots.slots[cfg.slot_budget[old(self).sched.top()] as int]
                == (super::time::Slot { armed: false, ..old(self).slots.slots[cfg.slot_budget[old(self).sched.top()] as int] }),
            // and armed again as it was when the dispatch is withdrawn.
            old(self).budget_event_held(cfg) && (forall|t: int| 0 <= t < NT ==> !old(self).sched.eligible(cfg, t))
                ==> final(self).slots.slots[cfg.slot_budget[old(self).sched.top()] as int]
                    == (super::time::Slot { armed: true, ..old(self).slots.slots[cfg.slot_budget[old(self).sched.top()] as int] }),
    {
        // R7.1's selection whatever the system's state, for the Budget
        // event; what Kernel_Arch pends is `select`'s.
        let admitted = self.sched.select(cfg);
        let sel = if self.safe_state || !self.started { None } else { admitted };
        if self.sched.depth == 0 {
            proof {
                // With no Job in progress no Budget slot is armed (`budget_slots_owned`).
                assert(self.no_budget_slot_armed(cfg));
            }
            return (sel, false);
        }
        let t = self.sched.stack[self.sched.depth - 1];
        proof {
            assert(cfg.task_ok(t as int));
            assert(cfg.slot_ok(t as int));
        }
        let i = cfg.slot_budget[t as usize] as usize;
        match admitted {
            Some(_) => {
                if self.slots.slots[i].armed {
                    let ghost b0 = *self;
                    self.slots.hold(i);
                    proof {
                        Self::lemma_consistent_disarm(&b0, self, cfg, i as int);
                    }
                    (sel, true)
                } else {
                    proof {
                        assert forall|u: int| 0 <= u < NT implies !#[trigger] self.slots.slots[cfg.slot_budget[u] as int].armed by {
                            assert(cfg.slot_ok(u));
                            if self.slots.slots[cfg.slot_budget[u] as int].armed {
                                assert(self.sched.top() == u);
                            }
                        }
                    }
                    (sel, false)
                }
            }
            None => {
                if self.started && !self.safe_state && !self.slots.slots[i].armed
                    && self.sched.job[t as usize] == JOB_RUNNING && !self.budget.reported[t as usize]
                {
                    if self.slots.slots[i].kind == SLOT_BUDGET && self.slots.slots[i].task == t {
                        let ghost b0 = *self;
                        self.slots.restore(i);
                        proof {
                            Self::lemma_release_slot_apart(cfg, t as int);
                            Self::lemma_consistent_arm_other(&b0, self, cfg, i as int);
                            Self::lemma_owned_rearm(&b0, self, cfg, i as int);
                        }
                    } else {
                        self.arm_budget(cfg, t);
                    }
                }
                (sel, false)
            }
        }
    }
}

} // verus!

#[cfg(test)]
mod tests {
    use super::super::log::{
        EV_API_MISUSE, EV_BOOT_CHECK, EV_BUSFAULT, EV_DMA_REJECTED, EV_HARDFAULT, EV_INIT_FAULT, EV_MEMMANAGE, EV_MESSAGE_REJECTED, EV_PANIC,
        EV_STACK_VIOLATION, EV_UNBOUND_IRQ, EV_USAGEFAULT,
    };
    use super::fault_prs;

    /// Audit of 2026-12-20 (low): the restriction identifiers of a fault
    /// event (R3.9, R14.6). The processor faults and the panic as before;
    /// a refused EasyDMA request is PR-29; the kinds that concern no
    /// restriction enforced at run time carry none (until 2026-12-22 they
    /// were logged with PR-19, PR-22 and PR-29, the HardFault's set).
    #[test]
    fn a_fault_event_carries_the_identifiers_of_its_kind_only() {
        let (pr19, pr22, pr29) = (1u64 << 19, 1u64 << 22, 1u64 << 29);
        assert_eq!(fault_prs(EV_PANIC), pr19);
        assert_eq!(fault_prs(EV_BUSFAULT), pr22);
        assert_eq!(fault_prs(EV_USAGEFAULT), pr22);
        assert_eq!(fault_prs(EV_MEMMANAGE), pr29 | pr22);
        assert_eq!(fault_prs(EV_STACK_VIOLATION), pr29 | pr22);
        assert_eq!(fault_prs(EV_HARDFAULT), pr19 | pr22 | pr29);
        assert_eq!(fault_prs(EV_DMA_REJECTED), pr29);
        for kind in [EV_API_MISUSE, EV_MESSAGE_REJECTED, EV_UNBOUND_IRQ, EV_INIT_FAULT, EV_BOOT_CHECK, 0, 200, 255] {
            assert_eq!(fault_prs(kind), 0, "kind {kind}");
        }
    }
}
