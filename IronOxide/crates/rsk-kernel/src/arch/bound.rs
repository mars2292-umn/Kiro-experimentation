//! The bound Kernel and the Kernel_Arch planning functions that are pure
//! computation over the Kernel state, inside `verus!` (GAP-10, task 8.1;
//! verification_plan.md section 4).
//!
//! Before this module existed, `Bound` and `KernelOps` were safe Rust
//! outside `verus!`, so Verus never checked that Kernel_Arch calls the
//! logic entry points only when their `requires` clauses hold (fact A9 of
//! the Verification_Plan). Here every `KernelOps` method carries a
//! specification, and Verus checks the implementation for `Bound`:
//!
//! - **A9**: every call into `Kernel` satisfies that entry point's
//!   `requires`, either because the trait requires `inv()` or because the
//!   method's own guard establishes the rest; a guard that fails to mirror
//!   a `requires` clause fails the proof.
//! - **A6** (views): `inv()` states that every Partition view is
//!   `Layout::view` of the validated layout (`is_view_of`), established by
//!   `init` and kept by every method.
//! - **A1** (computation): `basepri_now` returns exactly the
//!   Hardware_Model's `basepri_for(job_level, ceiling)`; `encode_level`,
//!   `basepri_for_ceiling` and `basepri_for` return the Hardware_Model's
//!   encodings. Writing the value to BASEPRI stays with Kernel_Arch
//!   (`arch::cm4`), outside the proof.
//! - **A4** (half): `eligible` decides exactly `Sched::eligible`, so the
//!   stale-pending-bit check at dispatch entry rejects exactly the Jobs
//!   the logic deems not eligible; `select` names only an eligible Job.
//! - **A11**: `init` is the only method that establishes `inv()`, from
//!   `valid()`, which `validate` establishes; every other method requires
//!   `inv()`. That the callers in `arch::cm4` respect this order remains
//!   by inspection, since they are outside `verus!`.
//!
//! What stays outside: `arch::cm4` (register writes, exception frames,
//! the level records), `System`, `Binding`, and the `static` initializers
//! `placeholder_kernel` and `placeholder_view`.
#![forbid(unsafe_code)]

use vstd::prelude::*;

use crate::hw_model;
use crate::logic::kernel::Kernel;
use crate::logic::mpu::{Layout, View};
use crate::logic::sched::{JOB_KILLED, JOB_NONE, REL_PENDING};
use crate::logic::{Config, KIND_SPORADIC, MAX_PRIORITY};

verus! {

/// The most Partitions the linked Kernel accepts (`Bound::validate`):
/// Kernel_Arch keeps a stack floor for 16 (`cm4::entry::MAX_FLOORS`) and
/// the restart's zero table has 16 entries of which the first is the
/// Kernel's (`hw::INIT_RANGES`). The Generator has the same rule.
pub const MAX_PARTITIONS: usize = 15;


// ------------------------------------------------------- priority encodings

/// NVIC priority encoding of an rsk level: level 0 (Kernel) is 0x00; a
/// Task of Priority p is (8 - p) << 5 (HW-01, DD-02). Mirrors
/// `hw_model::encode_level`, which the dispatch lemmas use.
pub fn encode_level(level: u8) -> (e: u8)
    requires level <= MAX_PRIORITY,
    ensures e as int == hw_model::encode_level(level as int),
{
    if level == 0 { 0 } else { (8 - level) * 32 }
}

/// BASEPRI for a System_Ceiling (HW-03): 0 for the idle level.
pub fn basepri_for_ceiling(c: u8) -> (b: u8)
    requires c <= MAX_PRIORITY,
    ensures b as int == hw_model::basepri_of_ceiling(c as int),
{
    if c == 0 { 0 } else { encode_level(c) }
}

/// BASEPRI while a Job of Priority `top` executes under System_Ceiling
/// `ceiling` (DD-01): the higher of the two levels, so that only the
/// dispatch vectors of Jobs that may preempt (strictly higher Priority
/// than both) and the Kernel level stay open.
pub fn basepri_for(top: u8, ceiling: u8) -> (b: u8)
    requires top <= MAX_PRIORITY, ceiling <= MAX_PRIORITY,
    ensures b as int == hw_model::basepri_for(top as int, ceiling as int),
{
    basepri_for_ceiling(if top > ceiling { top } else { ceiling })
}

// ------------------------------------------------------------------- CRC-32

// The three definitions below are restated in the Config_Checker
// (`rsk-confcheck/src/image_v.rs`), which is proven against them as well
// and shares no code with the Kernel (R26.1).

/// One round of CRC-32 (IEEE 802.3, reflected): the register shifted right
/// by one bit and, when the bit shifted out is 1, the reflected polynomial
/// added.
pub open spec fn crc_round(crc: u32) -> u32 {
    if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320u32 } else { crc >> 1 }
}

pub open spec fn crc_rounds(crc: u32, n: nat) -> u32
    decreases n,
{
    if n == 0 { crc } else { crc_rounds(crc_round(crc), (n - 1) as nat) }
}

/// The register after one more byte: the byte added to the low bits, then
/// eight rounds.
pub open spec fn crc_byte(crc: u32, b: u8) -> u32 {
    crc_rounds(crc ^ (b as u32), 8)
}

/// CRC-32 (IEEE 802.3) of a byte stream, fed one byte at a time.
pub struct Crc32(pub u32);

impl Crc32 {
    pub fn new() -> Crc32 {
        Crc32(0xFFFF_FFFF)
    }

    pub fn byte(self, b: u8) -> (r: Crc32)
        ensures r.0 == crc_byte(self.0, b),
    {
        let ghost start: u32 = self.0 ^ (b as u32);
        let mut crc: u32 = self.0 ^ (b as u32);
        let mut i: usize = 0;
        while i < 8
            invariant i <= 8, crc_rounds(crc, (8 - i) as nat) == crc_rounds(start, 8),
            decreases 8 - i,
        {
            let mask: u32 = if (crc & 1) == 1 { 0xFFFF_FFFF } else { 0 };
            let ghost before = crc;
            crc = (crc >> 1) ^ (0xEDB8_8320u32 & mask);
            proof {
                assert(crc == (if before & 1 == 1 { (before >> 1) ^ 0xEDB8_8320u32 } else { before >> 1 })) by (bit_vector)
                    requires crc == (before >> 1) ^ (0xEDB8_8320u32 & mask), mask == (if (before & 1) == 1 { 0xFFFF_FFFFu32 } else { 0u32 });
                assert(crc_rounds(before, (8 - i) as nat) == crc_rounds(crc_round(before), (8 - i - 1) as nat));
            }
            i += 1;
        }
        proof {
            assert(crc_rounds(crc, 0) == crc);
        }
        Crc32(crc)
    }

    /// Little-endian byte order, as `u32::to_le_bytes`.
    pub fn u32(self, v: u32) -> (r: Crc32) ensures r.0 == crc_bytes(self.0, le32(v)) {
        proof { lemma_crc_le32(self.0, v); }
        self.byte((v & 0xFF) as u8).byte(((v >> 8) & 0xFF) as u8)
            .byte(((v >> 16) & 0xFF) as u8)
            .byte(((v >> 24) & 0xFF) as u8)
    }

    pub fn u64(self, v: u64) -> Crc32 {
        self.u32((v & 0xFFFF_FFFF) as u32).u32(((v >> 32) & 0xFFFF_FFFF) as u32)
    }

    pub fn finish(&self) -> (r: u32) ensures r == !self.0 {
        !self.0
    }
}

/// The CRC-32 over the Generated_Config tables in memory (R12.3), in the
/// field order the Generator hashes (`rsk_gen::derive::config_bytes`) and
/// the Config_Checker recomputes (R26.4).
pub fn config_crc<const NT: usize, const NR: usize, const NP: usize>(cfg: &Config<NT, NR, NP>) -> u32 {
    let mut c = Crc32::new().u32(NT as u32).u32(NR as u32).u32(NP as u32);
    let mut t: usize = 0;
    while t < NT
        invariant t <= NT,
        decreases NT - t,
    {
        let x = cfg.tasks[t];
        c = c.byte(x.priority).byte(x.partition).byte(x.kind).u64(x.offset).u64(x.period).u64(x.deadline)
            .u32(x.budget).byte(x.mit_policy).byte(if x.fpu { 1 } else { 0 });
        t += 1;
    }
    let mut r: usize = 0;
    while r < NR
        invariant r <= NR,
        decreases NR - r,
    {
        c = c.byte(cfg.resources[r].ceiling).byte(cfg.resources[r].partition);
        r += 1;
    }
    let mut t: usize = 0;
    while t < NT
        invariant t <= NT,
        decreases NT - t,
    {
        let mut r: usize = 0;
        while r < NR
            invariant r <= NR, t < NT,
            decreases NR - r,
        {
            c = c.byte(if cfg.access[t][r] { 1 } else { 0 });
            r += 1;
        }
        t += 1;
    }
    let mut p: usize = 0;
    while p < NP
        invariant p <= NP,
        decreases NP - p,
    {
        let x = cfg.partitions[p];
        c = c.byte(x.level).byte(x.fault_response).byte(x.overrun_response).byte(x.deadline_response).u32(x.mit_threshold);
        p += 1;
    }
    c = c.u64(cfg.operating_duration);
    let mut t: usize = 0;
    while t < NT
        invariant t <= NT,
        decreases NT - t,
    {
        c = c.byte(cfg.slot_release[t]);
        t += 1;
    }
    let mut t: usize = 0;
    while t < NT
        invariant t <= NT,
        decreases NT - t,
    {
        c = c.byte(cfg.slot_deadline[t]);
        t += 1;
    }
    let mut t: usize = 0;
    while t < NT
        invariant t <= NT,
        decreases NT - t,
    {
        c = c.byte(cfg.slot_budget[t]);
        t += 1;
    }
    c.byte(cfg.slot_count).finish()
}

/// The CRC-32 over the `LAYOUT` in memory (R12.3), in the field order the
/// Generator hashes (`rsk_gen::derive::layout_bytes`) and the Config_Checker
/// decodes (R26.4): the three Kernel intervals, kernel_window_count and
/// every Kernel peripheral slot (base, size_log2; R16.2), NP, then per
/// Partition code and RAM (base, size_log2, srd), stack_size,
/// window_count, and every window slot (base, size_log2, read-only as 0 or 1;
/// DD-08, audit finding 1).
pub fn layout_crc<const NP: usize>(layout: &Layout<NP>) -> u32 {
    let mut c = Crc32::new();
    c = c.u32(layout.kernel_flash.base).byte(layout.kernel_flash.size_log2).byte(0);
    c = c.u32(layout.shared_code.base).byte(layout.shared_code.size_log2).byte(0);
    c = c.u32(layout.kernel_ram.base).byte(layout.kernel_ram.size_log2).byte(0);
    c = c.byte(layout.kernel_window_count);
    let mut k: usize = 0;
    while k < crate::logic::mpu::MAX_KERNEL_WINDOWS
        invariant k <= crate::logic::mpu::MAX_KERNEL_WINDOWS,
        decreases crate::logic::mpu::MAX_KERNEL_WINDOWS - k,
    {
        c = c.u32(layout.kernel_windows[k].base).byte(layout.kernel_windows[k].size_log2);
        k += 1;
    }
    c = c.u32(NP as u32);
    let mut p: usize = 0;
    while p < NP
        invariant p <= NP,
        decreases NP - p,
    {
        let pl = layout.partitions[p];
        c = c.u32(pl.code.base).byte(pl.code.size_log2).byte(pl.code_srd);
        c = c.u32(pl.ram.base).byte(pl.ram.size_log2).byte(pl.ram_srd);
        c = c.u32(pl.stack_size).byte(pl.window_count);
        let mut w: usize = 0;
        while w < crate::logic::mpu::MAX_WINDOWS
            invariant w <= crate::logic::mpu::MAX_WINDOWS, p < NP,
            decreases crate::logic::mpu::MAX_WINDOWS - w,
        {
            c = c.u32(pl.windows[w].base).byte(pl.windows[w].size_log2).byte(if pl.windows_ro[w] { 1 } else { 0 });
            w += 1;
        }
        p += 1;
    }
    c.finish()
}

// ------------------------------------------------------------ the bound Kernel

/// What Kernel_Arch needs of the executing Job to dispatch it (DD-01).
#[derive(Clone, Copy)]
pub struct JobInfo {
    pub task: u8,
    pub partition: u8,
    pub priority: u8,
    pub fpu: bool,
}

/// A Kernel instance bound to its configuration and Partition views.
pub struct Bound<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize> {
    pub cfg: Config<NT, NR, NP>,
    pub kernel: Kernel<NT, NR, NP, NL, NS, NE>,
    pub layout: Layout<NP>,
    pub views: [View; NP],
}

/// The const-erased operations of a bound Kernel. Every method but
/// `validate` and `init` requires the invariant `inv()`, which `init`
/// establishes from `valid()` and every mutating method preserves; so
/// Verus checks, for the implementation on `Bound`, that each call into
/// the verified logic satisfies that entry point's `requires` (A9).
/// The preemption stack of `a` is `old`'s with Jobs ended from the top only
/// (`Kernel::stack_prefix_of`): what every Kernel operation but a dispatch
/// leaves of it (the audit's lead 2.1 and finding 6, 2026-11-13).
pub open spec fn stack_prefix<K: KernelOps>(a: &K, old: &K) -> bool {
    &&& a.spec_depth() <= old.spec_depth()
    &&& forall|i: int| 0 <= i < a.spec_depth() ==> a.spec_stack(i) == old.spec_stack(i)
    &&& a.spec_prio() == old.spec_prio()
    &&& a.spec_part() == old.spec_part()
    &&& a.task_count_spec() == old.task_count_spec()
}

/// The executing Job's Task, or 0xFF when no Job is in progress: the value
/// Kernel_Arch records as the Job a dispatch preempts
/// (`LevelRecord::previous_task`).
pub open spec fn top_task<K: KernelOps>(k: &K) -> int {
    if k.spec_depth() == 0 { 0xFF } else { k.spec_stack(k.spec_depth() - 1) }
}

pub trait KernelOps: Sized {
    /// The preemption stack: its depth and the Task at each position
    /// (position 0 the first Job started, the last one the executing Job).
    spec fn spec_depth(&self) -> int;
    spec fn spec_stack(&self, i: int) -> int;
    /// The Priority of each Task index 0..=255 (0 beyond the configuration's
    /// Tasks): fixed by the configuration, the same after every operation
    /// (the level of a Job's record, `arch_inv`).
    spec fn spec_prio(&self) -> Seq<int>;
    /// The Partition of each Task index 0..=255 (0 beyond the configuration's
    /// Tasks), fixed like the Priorities (the Partition of a level record).
    spec fn spec_part(&self) -> Seq<int>;
    /// Whether Task `t` is declared FPU-using (R11), by Task index.
    spec fn spec_fpu(&self) -> Seq<bool>;
    /// The preemption stack holds Tasks of the configuration in strictly
    /// rising Priority (`Sched::inv`): a dispatched Job's level is above the
    /// level of every Job in progress.
    proof fn lemma_stack_rising(&self)
        requires self.inv(),
        ensures
            self.task_count_spec() <= 255, self.spec_depth() >= 0,
            forall|i: int| 0 <= i < self.spec_depth() ==> 0 <= #[trigger] self.spec_stack(i) < self.task_count_spec(),
            forall|i: int, j: int| #![trigger self.spec_stack(i), self.spec_stack(j)]
                0 <= i < j < self.spec_depth() ==> self.spec_prio()[self.spec_stack(i)] < self.spec_prio()[self.spec_stack(j)];
    /// The configuration is well formed, the Kernel state satisfies the
    /// logic's invariant, and the Partition views are those of the
    /// validated layout.
    spec fn inv(&self) -> bool;
    /// What `validate` establishes and `init` needs: the tables are well
    /// formed and the const parameters agree with them.
    spec fn valid(&self) -> bool;
    /// The number of Tasks.
    spec fn task_count_spec(&self) -> int;
    /// The executing Job's Priority, 0 when no Job is in progress
    /// (`hw_model::job_level`).
    spec fn top_level(&self) -> int;
    /// The System_Ceiling.
    spec fn ceiling_level(&self) -> int;
    /// `Sched::eligible` for Task `t` (R7.1).
    spec fn task_eligible(&self, t: int) -> bool;

    fn task_count(&self) -> (n: usize)
        requires self.inv(),
        ensures n as int == self.task_count_spec(), n <= 255;
    fn partition_count(&self) -> (n: usize)
        requires self.inv(),
        ensures n <= 255, n as int == self.partition_count_spec();
    /// The number of Partitions is the configuration's, the same for every
    /// value of the Kernel.
    proof fn lemma_partition_count(&self, other: &Self)
        ensures self.partition_count_spec() == other.partition_count_spec();
    /// Boot validation of the tables (R12.1, R12.3).
    fn validate(&self) -> (ok: bool)
        ensures ok ==> self.valid();
    /// CRC-32 over the configuration tables in memory (R12.3).
    fn config_checksum(&self) -> u32;
    /// The boot-check suite's table corruption (feature `boot-mutation`,
    /// HIL builds only; task 7.2): one value of the `Config` copy in memory
    /// changed, so that the computed checksum differs from the recorded one.
    #[cfg(feature = "boot-mutation")]
    fn corrupt_config_for_test(&mut self);
    /// CRC-32 over the `LAYOUT` in memory (R12.3, R26.4).
    fn layout_checksum(&self) -> u32;
    /// Replaces the `static` initializer's placeholder by the verified
    /// initial state and computes the Partition views (A6, A11).
    fn init(&mut self)
        requires old(self).valid(),
        ensures final(self).inv(), final(self).spec_deadline_owned(), final(self).spec_depth() == 0;
    fn start(&mut self)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            final(self).spec_depth() == old(self).spec_depth();
    fn started(&self) -> bool;
    /// Ghost: the system safe state has been entered (R14.4).
    spec fn spec_safe(&self) -> bool;
    fn safe_state(&self) -> (r: bool)
        ensures r == self.spec_safe();
    fn job_info(&self, t: u8) -> (info: JobInfo)
        requires self.inv(),
        ensures info.task == t, info.priority <= MAX_PRIORITY,
            info.priority as int == self.spec_prio()[t as int],
            info.partition as int == self.spec_part()[t as int],
            info.fpu == self.spec_fpu()[t as int],
            (t as int) < self.task_count_spec() ==> info.priority >= 1;
    fn depth(&self) -> (d: usize)
        ensures d as int == self.spec_depth();
    /// `(periodic, due instant, offset, period, index)` of `t`: the instant
    /// its current Release became due and the index of its next periodic
    /// Release, for the HIL release-timing record (R9.10). The index is
    /// what tells that a Release was made when the due instant does not
    /// move: the first Release of a Task with offset 0 is due at instant
    /// 0, the value the due instant starts with (audit of 2026-12-22, M6).
    fn release_info(&self, t: u8) -> (bool, u64, u64, u64, u64);
    /// The due instant of the Release whose Job of `t` is in progress (the
    /// nominal instant of a Periodic_Task, the accepted or deferred event
    /// instant of a Sporadic_Task), for the response-time record of the
    /// HIL build (R18.8).
    fn job_due(&self, t: u8) -> u64;
    /// The execution cycles charged to the Job of `t` in progress by the
    /// Budget accounting (R18.1), for the HIL build's WCET record (task
    /// 19.1); what the Job consumed since the last charge point is not
    /// included.
    fn budget_used(&self, t: u8) -> u32;
    /// The Task's Budget in cycles, and whether its Partition's
    /// Overrun_Response lets an overrunning Job continue (R18.6), for the
    /// HIL build's diagnostic of a completion above the Budget (task 19.1).
    fn budget_of(&self, t: u8) -> u32;
    fn overrun_continues(&self, t: u8) -> bool;
    fn partition_of(&self, t: u8) -> u8;
    fn top(&self) -> (r: Option<u8>)
        requires self.inv(),
        ensures r.is_none() <==> self.spec_depth() == 0,
            r.is_some() ==> r.unwrap() as int == self.spec_stack(self.spec_depth() - 1) && (r.unwrap() as int) < self.task_count_spec() && r.unwrap() != 0xFF;
    /// The Priority of the executing Job, 0 when none.
    fn top_priority(&self) -> (p: u8)
        requires self.inv(),
        ensures p as int == self.top_level();
    /// The Task at stack position `i`.
    /// 2026-11-21: with its contract (it had none, and the Task whose
    /// floating-point access `epilogue_core` restores was read through it).
    fn stack_at(&self, i: usize) -> (t: u8)
        requires self.inv(),
        ensures (i as int) < self.spec_depth() ==> t as int == self.spec_stack(i as int);
    fn is_killed(&self, t: u8) -> bool;
    /// R7.1: whether Task `t` may start now; the dispatch stub rejects a
    /// stale pending bit with it (A4).
    fn eligible(&self, t: u8) -> (e: bool)
        requires self.inv(),
        ensures e == ((t as int) < self.task_count_spec() && self.task_eligible(t as int));
    fn dispatch(&mut self, t: u8, preempted_cycles: u32)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(),
            // The dispatched Job goes on top of the stack, or nothing changes.
            final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(),
            forall|i: int| 0 <= i < old(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i),
            final(self).spec_depth() == old(self).spec_depth()
                || (final(self).spec_depth() == old(self).spec_depth() + 1 && final(self).spec_stack(old(self).spec_depth()) == t as int),
            // 2026-11-15: the dispatch's entry leaves no Budget event armed with a dispatch pending.
            final(self).spec_dispatch_guard();
    fn job_return(&mut self, elapsed_cycles: u32)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            old(self).spec_depth() > 0 ==> final(self).spec_depth() == old(self).spec_depth() - 1;
    /// R8.1, R8.7, R8.10 (2026-11-26): whether the lock of Resource `r` the
    /// executing Job asks for is granted, on the state the request finds
    /// (for the linked Kernel: a Job executes, `r` is a Resource its Task
    /// may access, no Job holds it, and the lock list has room;
    /// `Kernel::svc_lock`'s own statement).
    spec fn spec_lock_grants(&self, r: int) -> bool;
    /// R8.2, R8.6 (2026-11-26): whether the unlock of Resource `r` is
    /// granted (for the linked Kernel: a Job executes and `r` is the
    /// Resource it locked last and still holds; `Kernel::svc_unlock`'s).
    spec fn spec_unlock_grants(&self, r: int) -> bool;
    fn svc_lock(&mut self, r: u8) -> (ok: bool)
        requires old(self).inv(),
        ensures ok == old(self).spec_lock_grants(r as int),
            final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(),
            // 2026-11-15: a lock admits no Task that was not admitted and arms no Budget event.
            old(self).spec_dispatch_guard() ==> final(self).spec_dispatch_guard(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            final(self).spec_depth() == old(self).spec_depth();
    fn svc_unlock(&mut self, r: u8) -> (ok: bool)
        requires old(self).inv(),
        ensures ok == old(self).spec_unlock_grants(r as int),
            final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            final(self).spec_depth() == old(self).spec_depth();
    fn ceiling(&self) -> (c: u8)
        requires self.inv(),
        ensures c as int == self.ceiling_level();
    /// The BASEPRI the Kernel state calls for (DD-01, HW-03): the executing
    /// Job's level or the System_Ceiling, whichever is higher (A1).
    fn basepri_now(&self) -> (b: u8)
        requires self.inv(),
        ensures b as int == hw_model::basepri_for(self.top_level(), self.ceiling_level());
    /// The Job to pend next (Property 1); only an eligible one (A4).
    fn select(&self) -> (sel: Option<u8>)
        requires self.inv(),
        ensures sel.is_some() ==> (sel.unwrap() as int) < self.task_count_spec() && self.task_eligible(sel.unwrap() as int);
    /// A4, exactly (2026-11-26): Task `t` is the one whose dispatch the
    /// Kernel's state calls for: the system is started and not in the safe
    /// state, and `t` is the selection of R7.1 under DD-03's order
    /// (`hw_model::srp_selection`: eligible, of the highest Priority among
    /// the Tasks with a Release pending, the first of them in declaration
    /// order). `settle` returns exactly this Task, and `entry::apply_core`
    /// pends its vector and no other (`entry::selection_pended`).
    spec fn spec_selected(&self, t: int) -> bool;
    /// At most one Task is selected, a Task of the configuration that R7.1 admits.
    proof fn lemma_selected(&self, t: int, u: int)
        requires self.inv(), self.spec_selected(t),
        ensures 0 <= t < self.task_count_spec(), self.task_eligible(t), self.spec_selected(u) ==> u == t;
    /// 2026-11-15 (Verification_Plan 7.3): no Budget event is armed while
    /// a dispatch is pending. Every Kernel entry leaves this state
    /// (`settle`, called by `entry::apply_core`), so a Budget event has no
    /// timer entry of its own ahead of a pending dispatch.
    spec fn spec_dispatch_guard(&self) -> bool;
    /// 2026-12-29 (R18.2; the audit of 2026-12-22, H4): the executing
    /// Job's Budget event is armed whenever R7.1 admits no Task
    /// (`Kernel::budget_covered`). `settle` leaves this state, and so does
    /// every entry that ends with `entry::apply_core`, the supervisor
    /// call's lock among them since that day.
    spec fn spec_budget_covered(&self) -> bool;
    /// Outside the safe state, a timer slot armed with the deadline kind is
    /// the deadline slot of a Task with a Release pending or a Job in
    /// progress (`Kernel::deadline_slots_owned`, 2026-11-25). `init`
    /// establishes it and every operation that changes the Kernel's state
    /// keeps it, so it holds between the Kernel's entries
    /// (`entry::theorem_entries_run`).
    spec fn spec_deadline_owned(&self) -> bool;
    /// The selection of `select`, with the executing Job's Budget event
    /// settled for it (`Kernel::settle`): disarmed when a Job is selected
    /// (the second component: a slot was disarmed, and a compare pended
    /// for it is to be cancelled).
    fn settle(&mut self) -> (r: (Option<u8>, bool))
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(),
            final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(),
            final(self).spec_depth() == old(self).spec_depth(),
            forall|i: int| 0 <= i < old(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i),
            final(self).top_level() == old(self).top_level(), final(self).ceiling_level() == old(self).ceiling_level(),
            forall|t: int| #[trigger] final(self).task_eligible(t) == old(self).task_eligible(t),
            forall|t: int| #[trigger] final(self).spec_source_masked(t) == old(self).spec_source_masked(t),
            forall|p: int| #[trigger] final(self).spec_partition_stopped(p) == old(self).spec_partition_stopped(p),
            r.0.is_some() ==> (r.0.unwrap() as int) < final(self).task_count_spec() && final(self).task_eligible(r.0.unwrap() as int),
            // A4, exactly (2026-11-26): the Task returned is the selection,
            // none is returned only when none is selected, and the
            // selection is the same after as before.
            r.0.is_some() ==> old(self).spec_selected(r.0.unwrap() as int),
            r.0.is_none() ==> forall|t: int| !#[trigger] old(self).spec_selected(t),
            forall|t: int| #[trigger] final(self).spec_selected(t) == old(self).spec_selected(t),
            final(self).spec_dispatch_guard(),
            final(self).spec_budget_covered(),
            final(self).spec_safe() == old(self).spec_safe(),
            // Audit of 2026-12-22 (M4): the Partitions' marks are as they were.
            forall|p: int| #[trigger] final(self).spec_stop_mark(p) == old(self).spec_stop_mark(p),
            forall|p: int| #[trigger] final(self).spec_reinit_mark(p) == old(self).spec_reinit_mark(p);
    /// `offender`: the Task a threshold response is for (DD-10; audit finding
    /// 11): `t` for an interrupt source, the executing sender for a signal
    /// raise or an Endpoint send.
    fn intake(&mut self, t: u8, source_partition: u8, now: u64, offender: u8)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            // R10.5, R10.1 to R10.3 (2026-11-21): the state left is the
            // outcome of that one Release_Source event.
            final(self).spec_intake_of(old(self), t as int, source_partition as int, offender as int, now);
    /// `self` is `old` after the Release_Source event of Task `t` at `now`,
    /// attributed to `source_partition`, a threshold response being for
    /// `offender`: for a Sporadic_Task of the configuration, the outcome
    /// the Kernel logic proves of its intake (an overdue deadline of `t`
    /// served first, R9.6, then the MIT decision of R10.1 to R10.3 for `t`
    /// alone) at `now`, or at the end of the Operating_Duration when `now`
    /// is after it (audit of 2026-12-20, H6); otherwise `old` unchanged.
    spec fn spec_intake_of(&self, old: &Self, t: int, source_partition: int, offender: int, now: u64) -> bool;
    fn timer_event(&mut self, now: u64, running_cycles: u32)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i));
    fn fault(&mut self, kind: u8, kernel: bool)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            kernel ==> final(self).spec_depth() == old(self).spec_depth(),
            // R14.4, R11.5: a fault attributed to the Kernel, or one with no
            // Job executing, enters the safe state.
            kernel || old(self).spec_depth() == 0 ==> final(self).spec_safe(),
            // R14.3, R14.6 (2026-11-22): the state left is that fault's
            // outcome, its event recorded first.
            final(self).spec_fault_of(old(self), kind, kernel);
    /// `self` is `old` after a fault of kind `kind`, the Kernel's when
    /// `kernel` is set: the outcome the Kernel logic proves of its fault
    /// (`Kernel::fault_recorded`). The fault's event is recorded on the
    /// state as found, against the executing Job's Task and that Task's
    /// Partition, or against no Task and the Kernel when the fault is the
    /// Kernel's or no Job executes; then the Partition's declared fault
    /// response is applied, or the safe state entered.
    spec fn spec_fault_of(&self, old: &Self, kind: u8, kernel: bool) -> bool;
    fn next_compare(&self) -> Option<u64>
        requires self.inv();
    /// DD-06: the source of Task `t` is masked for the rest of its MIT window.
    spec fn spec_source_masked(&self, t: int) -> bool;
    fn source_masked(&self, t: u8) -> (m: bool)
        requires self.inv(),
        ensures m == self.spec_source_masked(t as int);
    fn partition_view(&self, p: u8) -> &View
        requires self.inv();
    /// R14.5, R17.6 (audit of 2026-12-22, M4): the Kernel has marked
    /// Partition `p` for the stop of its EasyDMA transfers and the
    /// re-initialization of its Endpoint roles (a stop or a restart of the
    /// Partition), and Kernel_Arch has not yet taken the mark.
    spec fn spec_stop_mark(&self, p: int) -> bool;
    /// The same for the re-initialization of the Partition's image (a
    /// restart).
    spec fn spec_reinit_mark(&self, p: int) -> bool;
    fn take_reinit(&mut self, p: u8) -> (b: bool)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).top_level() == old(self).top_level(), final(self).ceiling_level() == old(self).ceiling_level(),
            old(self).spec_dispatch_guard() ==> final(self).spec_dispatch_guard(),
            old(self).spec_budget_covered() ==> final(self).spec_budget_covered(),
            final(self).spec_safe() == old(self).spec_safe(),
            forall|t: int| #[trigger] final(self).spec_selected(t) == old(self).spec_selected(t),
            final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)), final(self).spec_depth() == old(self).spec_depth(),
            // Audit of 2026-12-22 (M4): the mark is returned and cleared, and
            // no other mark of either kind is touched.
            b == old(self).spec_reinit_mark(p as int), !final(self).spec_reinit_mark(p as int),
            forall|q: int| q != p as int ==> #[trigger] final(self).spec_reinit_mark(q) == old(self).spec_reinit_mark(q),
            forall|q: int| #[trigger] final(self).spec_stop_mark(q) == old(self).spec_stop_mark(q);
    fn take_stop_dma(&mut self, p: u8) -> (b: bool)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).top_level() == old(self).top_level(), final(self).ceiling_level() == old(self).ceiling_level(),
            old(self).spec_dispatch_guard() ==> final(self).spec_dispatch_guard(),
            old(self).spec_budget_covered() ==> final(self).spec_budget_covered(),
            final(self).spec_safe() == old(self).spec_safe(),
            forall|t: int| #[trigger] final(self).spec_selected(t) == old(self).spec_selected(t),
            final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)), final(self).spec_depth() == old(self).spec_depth(),
            // Audit of 2026-12-22 (M4): the mark is returned and cleared, and
            // no other mark of either kind is touched.
            b == old(self).spec_stop_mark(p as int), !final(self).spec_stop_mark(p as int),
            forall|q: int| q != p as int ==> #[trigger] final(self).spec_stop_mark(q) == old(self).spec_stop_mark(q),
            forall|q: int| #[trigger] final(self).spec_reinit_mark(q) == old(self).spec_reinit_mark(q);
    fn log_len(&self) -> usize
        requires self.inv();
    fn log_kind(&self, i: usize) -> u8
        requires self.inv();
    fn log_detail(&self, i: usize) -> u32
        requires self.inv();
    fn log_task(&self, i: usize) -> u8
        requires self.inv();
    fn log_instant(&self, i: usize) -> u64
        requires self.inv();
    /// R3.9: the PR identifiers the event concerns, as a bit set (bit n = PR-n).
    fn log_prs(&self, i: usize) -> u64
        requires self.inv();
    /// The Partition of event `i` (0xFF: the Kernel).
    fn log_partition(&self, i: usize) -> u8
        requires self.inv();
    /// The sequence number of the next event: the events ever pushed
    /// (saturating), the ones the ring dropped included (R14.7).
    fn log_seq(&self) -> u32
        requires self.inv();
    /// R12.2: records the failed boot checks (bit set) before the safe state.
    fn boot_failed(&mut self, failed: u32)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(),
            // R12.2 (2026-11-21): the Kernel is in its safe state.
            final(self).spec_safe(),
            final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i));
    /// Logs the debug state and a watchdog reset at boot (ORQ-30, ORQ-31).
    fn boot_info(&mut self, debugger: bool, watchdog_reset: bool)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i));
    /// Whether Partition `p` is stopped (R14.5): its interrupt sources stay disabled.
    /// R14.5: Partition `p` is stopped (a Partition index beyond the
    /// configuration's counts as stopped).
    spec fn spec_partition_stopped(&self, p: int) -> bool;
    fn partition_stopped(&self, p: u8) -> (st: bool)
        requires self.inv(),
        ensures st == self.spec_partition_stopped(p as int);
    /// R17.1: whether `[ptr, ptr + len)` is DMA-permitted memory of Partition `p`.
    spec fn dma_permitted_spec(&self, p: int, ptr: int, len: int) -> bool;
    fn dma_permitted(&self, p: u8, ptr: u32, len: u32) -> (ok: bool)
        requires self.inv(),
        ensures ok == ((p as int) < self.partition_count_spec() && self.dma_permitted_spec(p as int, ptr as int, len as int));
    /// DD-08, R17.3 (audit finding 1): whether `a` lies in a window of
    /// Partition `p` that its view maps read-only (`Layout::lemma_ro_window_not_writable`:
    /// no Partition's view then grants unprivileged write access to `a`).
    spec fn ro_window_spec(&self, p: int, a: int) -> bool;
    fn in_ro_window(&self, p: u8, a: u32) -> (ok: bool)
        requires self.inv(),
        ensures ok == ((p as int) < self.partition_count_spec() && self.ro_window_spec(p as int, a as int));
    /// R42.2 (task 21.2): `[ptr, ptr + len)` lies in Partition `p`'s RAM interval.
    spec fn message_permitted_spec(&self, p: int, ptr: int, len: int) -> bool;
    fn message_permitted(&self, p: u8, ptr: u32, len: u32) -> (ok: bool)
        requires self.inv(),
        ensures ok == ((p as int) < self.partition_count_spec() && self.message_permitted_spec(p as int, ptr as int, len as int));
    /// The newest entry of the event log: its kind, Task and Partition
    /// (R14.6), `(-1, -1, -1)` for an empty log.
    spec fn spec_last_event(&self) -> (int, int, int);
    /// R40.5 (task 21.2): an event against Task `t` with no response.
    fn record_event(&mut self, kind: u8, t: u8)
        requires old(self).inv(),
        ensures (t as int) < old(self).task_count_spec()
                ==> final(self).spec_last_event() == (kind as int, t as int, old(self).spec_part()[t as int]),
            final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i));
    /// R18.2 (2026-12-03, the audit's finding on the Budget event): the
    /// Kernel's reading of the time base is brought up to `now`, a value
    /// Kernel_Arch has just read. The Budget event of a Job is armed from
    /// this reading; until this operation only an intake and the time
    /// base's own entry moved it, so that a Job dispatched or resumed in
    /// any other entry had its event armed early by the time since the
    /// last of those. Every entry now begins with it
    /// (`entry::observe_core`). Nothing else of the Kernel changes
    /// (`spec_observed`, `lemma_observed`).
    fn observe(&mut self, now: u64)
        requires old(self).inv(),
        ensures final(self).inv(), final(self).spec_observed(old(self)),
            // The reading is brought up to `now`, or to the end of the
            // Operating_Duration when `now` is beyond it.
            final(self).spec_reading() >= now || final(self).spec_reading() == final(self).spec_duration();
    /// `self` is `old` after an observation of the time base.
    spec fn spec_observed(&self, old: &Self) -> bool;
    /// The Kernel's reading of the time base, and the Operating_Duration.
    spec fn spec_reading(&self) -> u64;
    spec fn spec_duration(&self) -> u64;
    /// What an observation leaves: everything the interface's other
    /// statements read.
    proof fn lemma_observed(&self, old: &Self)
        requires self.spec_observed(old),
        ensures
            self.spec_depth() == old.spec_depth(),
            forall|i: int| self.spec_stack(i) == old.spec_stack(i),
            self.spec_prio() == old.spec_prio(), self.spec_part() == old.spec_part(), self.spec_fpu() == old.spec_fpu(),
            self.task_count_spec() == old.task_count_spec(), self.partition_count_spec() == old.partition_count_spec(),
            self.valid() == old.valid(),
            self.top_level() == old.top_level(), self.ceiling_level() == old.ceiling_level(),
            forall|t: int| self.task_eligible(t) == old.task_eligible(t),
            forall|t: int| self.spec_selected(t) == old.spec_selected(t),
            self.spec_safe() == old.spec_safe(),
            forall|r: int| self.spec_lock_grants(r) == old.spec_lock_grants(r),
            forall|r: int| self.spec_unlock_grants(r) == old.spec_unlock_grants(r),
            self.spec_dispatch_guard() == old.spec_dispatch_guard(),
            self.spec_deadline_owned() == old.spec_deadline_owned(),
            forall|t: int| self.spec_source_masked(t) == old.spec_source_masked(t),
            forall|p: int| self.spec_partition_stopped(p) == old.spec_partition_stopped(p),
            forall|p: int, ptr: int, len: int| self.dma_permitted_spec(p, ptr, len) == old.dma_permitted_spec(p, ptr, len),
            forall|p: int, a: int| self.ro_window_spec(p, a) == old.ro_window_spec(p, a),
            forall|p: int, ptr: int, len: int| self.message_permitted_spec(p, ptr, len) == old.message_permitted_spec(p, ptr, len),
            self.spec_last_event() == old.spec_last_event();
    /// R42.4 (task 21.4): a fault of Task `t`'s Partition raised by another
    /// Partition's Job (a rejected message): the event against `t` and
    /// `t`'s Partition's fault response.
    fn fault_of(&mut self, kind: u8, t: u8)
        requires old(self).inv(),
        ensures final(self).inv(), old(self).spec_deadline_owned() ==> final(self).spec_deadline_owned(), final(self).spec_prio() == old(self).spec_prio() && final(self).spec_part() == old(self).spec_part() && final(self).task_count_spec() == old(self).task_count_spec(), final(self).spec_depth() <= old(self).spec_depth()
            && (forall|i: int| 0 <= i < final(self).spec_depth() ==> final(self).spec_stack(i) == old(self).spec_stack(i)),
            // R42.4, R14.6 (2026-12-03, the audit's finding: the operation
            // had no functional statement): for a Task of the configuration
            // the state left is the outcome of that fault against `t`;
            // for any other identifier nothing changes.
            (t as int) < old(self).task_count_spec() ==> final(self).spec_fault_of_task(old(self), kind, t as int),
            (t as int) >= old(self).task_count_spec() ==> *final(self) == *old(self);
    /// `self` is `old` after a fault of kind `kind` raised against Task
    /// `t`: its event recorded against `t` and `t`'s Partition on the
    /// state found, then that Partition's declared fault response applied
    /// (`Kernel::fault_of_recorded`).
    spec fn spec_fault_of_task(&self, old: &Self, kind: u8, t: int) -> bool;
    spec fn partition_count_spec(&self) -> int;
}

impl<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize>
    Bound<NT, NR, NP, NL, NS, NE>
{
    /// What `entry::theorem_entries_run` says of the linked Kernel
    /// (2026-11-25): the state an entry leaves is quieted (while the
    /// Budget event of the Job on top is armed, R7.1 admits no Task:
    /// `Kernel::quieted`), and outside the safe state every timer slot
    /// armed with the deadline kind is the deadline slot of a Task with a
    /// Release pending or a Job in progress.
    pub proof fn lemma_entry_leaves(&self)
        requires KernelOps::inv(self), self.spec_dispatch_guard(), self.spec_deadline_owned(),
        ensures self.kernel.quieted(&self.cfg), self.kernel.deadline_slots_owned(&self.cfg),
    {
        self.kernel.lemma_guard_quieted(&self.cfg);
    }
}

impl<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize> KernelOps
    for Bound<NT, NR, NP, NL, NS, NE>
{
    open spec fn inv(&self) -> bool {
        &&& self.cfg.wf()
        &&& self.kernel.inv(&self.cfg)
        &&& self.layout.wf()
        // A6: the views Kernel_Arch loads are the verified view function's
        // output for the validated layout (Property 12).
        &&& forall|p: int| 0 <= p < NP ==> self.layout.is_view_of(p, &self.views[p])
    }

    open spec fn spec_depth(&self) -> int {
        self.kernel.sched.depth as int
    }

    open spec fn spec_stack(&self, i: int) -> int {
        self.kernel.sched.stack[i] as int
    }

    open spec fn spec_prio(&self) -> Seq<int> {
        Seq::new(256, |t: int| if t < NT { self.cfg.priority(t) as int } else { 0 })
    }

    open spec fn spec_last_event(&self) -> (int, int, int) {
        let v = self.kernel.log.view();
        if v.len() > 0 { (v.last().kind as int, v.last().task as int, v.last().partition as int) } else { (-1, -1, -1) }
    }

    open spec fn spec_part(&self) -> Seq<int> {
        Seq::new(256, |t: int| if t < NT { self.cfg.tasks[t].partition as int } else { 0 })
    }

    open spec fn spec_fpu(&self) -> Seq<bool> {
        Seq::new(256, |t: int| t < NT && self.cfg.tasks[t].fpu)
    }

    proof fn lemma_stack_rising(&self) {
        assert forall|i: int, j: int| #![trigger self.spec_stack(i), self.spec_stack(j)]
            0 <= i < j < self.spec_depth() implies self.spec_prio()[self.spec_stack(i)] < self.spec_prio()[self.spec_stack(j)] by {
            assert((self.kernel.sched.stack[i] as int) < NT);
            assert((self.kernel.sched.stack[j] as int) < NT);
            assert(self.cfg.priority(self.kernel.sched.stack[i] as int) < self.cfg.priority(self.kernel.sched.stack[j] as int));
        }
    }

    open spec fn valid(&self) -> bool {
        &&& self.cfg.wf()
        &&& (self.cfg.slot_count as int) == NS
        &&& NL <= 255
        &&& 0 < NE < 0x4000_0000
        &&& self.layout.wf()
    }

    open spec fn task_count_spec(&self) -> int {
        NT as int
    }

    open spec fn top_level(&self) -> int {
        hw_model::job_level(&self.kernel.sched, &self.cfg)
    }

    open spec fn ceiling_level(&self) -> int {
        self.kernel.sched.ceiling as int
    }

    open spec fn task_eligible(&self, t: int) -> bool {
        self.kernel.sched.eligible(&self.cfg, t)
    }

    open spec fn dma_permitted_spec(&self, p: int, ptr: int, len: int) -> bool {
        self.layout.partitions[p].dma_permitted(ptr, len)
    }

    open spec fn ro_window_spec(&self, p: int, a: int) -> bool {
        self.layout.partitions[p].in_ro_window(a)
    }

    open spec fn message_permitted_spec(&self, p: int, ptr: int, len: int) -> bool {
        self.layout.partitions[p].message_permitted(ptr, len)
    }

    open spec fn partition_count_spec(&self) -> int {
        NP as int
    }

    fn task_count(&self) -> (n: usize) {
        NT
    }

    fn partition_count(&self) -> (n: usize) {
        NP
    }

    proof fn lemma_partition_count(&self, other: &Self) {}

    // Not trusted since 2026-12-06 (it was an `external_body`): checked
    // when the crate is verified with the feature.
    #[cfg(feature = "boot-mutation")]
    fn corrupt_config_for_test(&mut self) {
        if NT > 0 {
            let mut t = self.cfg.tasks[0];
            t.budget = t.budget.wrapping_add(1);
            self.cfg.tasks.set(0, t);
        }
    }

    fn config_checksum(&self) -> u32 {
        config_crc(&self.cfg)
    }

    fn layout_checksum(&self) -> u32 {
        layout_crc(&self.layout)
    }

    fn validate(&self) -> (ok: bool) {
        self.cfg.validate()
            && self.cfg.slot_count as usize == NS
            // 2026-12-04 (the audit's finding): more Partitions than the
            // Kernel keeps stack floors and zero-table entries for passed
            // this check and failed at the first dispatch into one of them.
            && NP <= MAX_PARTITIONS
            && NL <= 255
            && NE > 0
            && NE < 0x4000_0000
            && self.layout.validate()
    }

    fn init(&mut self) {
        // In place (2026-11-27): `Kernel::new` built the whole value in
        // this frame, the boot's, before it was stored (R37.2).
        self.kernel.init(&self.cfg);
        let mut p: usize = 0;
        while p < NP
            invariant
                p <= NP,
                self.cfg == old(self).cfg, self.layout == old(self).layout,
                self.cfg.wf(), self.layout.wf(), self.kernel.inv(&self.cfg),
                self.kernel.deadline_slots_owned(&self.cfg),
                forall|q: int| 0 <= q < p ==> self.layout.is_view_of(q, &self.views[q]),
            decreases NP - p,
        {
            let v = self.layout.view(p);
            self.views[p] = v;
            p += 1;
        }
    }

    fn start(&mut self) {
        if !self.kernel.started {
            self.kernel.start(&self.cfg);
        }
    }

    fn started(&self) -> bool {
        self.kernel.started
    }

    open spec fn spec_safe(&self) -> bool {
        self.kernel.safe_state
    }

    fn safe_state(&self) -> (r: bool) {
        self.kernel.safe_state
    }

    fn job_info(&self, t: u8) -> (info: JobInfo) {
        if (t as usize) < NT {
            proof {
                assert(self.cfg.task_ok(t as int));
            }
            let task = self.cfg.tasks[t as usize];
            JobInfo { task: t, partition: task.partition, priority: task.priority, fpu: task.fpu }
        } else {
            JobInfo { task: t, partition: 0, priority: 0, fpu: false }
        }
    }

    fn depth(&self) -> usize {
        self.kernel.sched.depth
    }

    fn release_info(&self, t: u8) -> (bool, u64, u64, u64, u64) {
        if (t as usize) < NT {
            let c = &self.cfg.tasks[t as usize];
            (c.kind != KIND_SPORADIC, self.kernel.timing.due[t as usize], c.offset, c.period, self.kernel.timing.k[t as usize])
        } else {
            (false, 0, 0, 0, 0)
        }
    }

    fn job_due(&self, t: u8) -> u64 {
        if (t as usize) < NT { self.kernel.timing.job_due[t as usize] } else { 0 }
    }

    fn budget_used(&self, t: u8) -> u32 {
        if (t as usize) < NT { self.kernel.budget.used[t as usize] } else { 0 }
    }

    fn budget_of(&self, t: u8) -> u32 {
        if (t as usize) < NT { self.cfg.tasks[t as usize].budget } else { 0 }
    }

    fn partition_of(&self, t: u8) -> u8 {
        if (t as usize) < NT { self.cfg.tasks[t as usize].partition } else { 0xFF }
    }

    fn overrun_continues(&self, t: u8) -> bool {
        if (t as usize) < NT {
            let p = self.cfg.tasks[t as usize].partition as usize;
            p < NP && self.cfg.partitions[p].overrun_response == rsk_logic::logic::RESP_RECORD_AND_CONTINUE
        } else {
            false
        }
    }

    fn top(&self) -> Option<u8> {
        if self.kernel.sched.depth == 0 {
            None
        } else {
            Some(self.kernel.sched.stack[self.kernel.sched.depth - 1])
        }
    }

    fn top_priority(&self) -> (p: u8) {
        let s = &self.kernel.sched;
        if s.depth == 0 {
            0
        } else {
            self.cfg.tasks[s.stack[s.depth - 1] as usize].priority
        }
    }

    fn stack_at(&self, i: usize) -> (t: u8) {
        proof {
            self.lemma_stack_rising();
        }
        if i < NT { self.kernel.sched.stack[i] } else { 0 }
    }

    fn is_killed(&self, t: u8) -> bool {
        if (t as usize) < NT { self.kernel.sched.job[t as usize] == JOB_KILLED } else { false }
    }

    fn eligible(&self, t: u8) -> (e: bool) {
        if (t as usize) >= NT {
            return false;
        }
        let s = &self.kernel.sched;
        let p = self.cfg.tasks[t as usize].priority;
        s.release[t as usize] == REL_PENDING
            && s.job[t as usize] == JOB_NONE
            && p > s.ceiling
            && (s.depth == 0 || p > self.cfg.tasks[s.stack[s.depth - 1] as usize].priority)
    }

    fn dispatch(&mut self, t: u8, preempted_cycles: u32) {
        // The guards mirror `Kernel::dispatch`'s `requires` (A9); the stub
        // has already rejected a stale pending bit with `eligible`.
        if self.kernel.started && self.eligible(t) {
            self.kernel.dispatch(&self.cfg, t, preempted_cycles);
        }
        // 2026-11-15: the entry's last step, as in `entry::apply_core`. The
        // vector the NVIC took is the selection (Hardware_Model,
        // `lemma_dispatch_selects_srp_choice`), so no Job is selected here
        // and the dispatched Job's Budget event stays armed.
        let _ = self.kernel.settle(&self.cfg);
    }

    fn job_return(&mut self, elapsed_cycles: u32) {
        if self.kernel.sched.depth > 0 {
            self.kernel.job_return(&self.cfg, elapsed_cycles);
        }
    }

    open spec fn spec_lock_grants(&self, r: int) -> bool {
        &&& self.kernel.sched.depth > 0
        &&& 0 <= r < NR
        &&& self.cfg.may_access(self.kernel.sched.top(), r)
        &&& !self.kernel.sched.held(r)
        &&& self.kernel.sched.lock_len < NL
    }

    open spec fn spec_unlock_grants(&self, r: int) -> bool {
        &&& self.kernel.sched.depth > 0
        &&& self.kernel.sched.lock_len > 0
        &&& self.kernel.sched.lock_res[self.kernel.sched.lock_len - 1] as int == r
        &&& self.kernel.sched.entry_of_top(self.kernel.sched.lock_len - 1)
    }

    fn svc_lock(&mut self, r: u8) -> (ok: bool) {
        if self.kernel.sched.depth == 0 || (r as usize) >= NR {
            return false;
        }
        let ghost k0 = self.kernel;
        let ok = self.kernel.svc_lock(&self.cfg, r);
        proof {
            // The System_Ceiling does not fall and nothing else of the
            // eligibility test changes: a Task admitted after was admitted before.
            assert forall|t: int| 0 <= t < NT && self.kernel.sched.eligible(&self.cfg, t) implies k0.sched.eligible(&self.cfg, t) by {}
            if k0.dispatch_guard(&self.cfg) && exists|t: int| 0 <= t < NT && self.kernel.sched.eligible(&self.cfg, t) {
                let t = choose|t: int| 0 <= t < NT && self.kernel.sched.eligible(&self.cfg, t);
                assert(k0.sched.eligible(&self.cfg, t));
                assert(k0.no_budget_slot_armed(&self.cfg));
            }
        }
        ok
    }

    fn svc_unlock(&mut self, r: u8) -> (ok: bool) {
        if self.kernel.sched.depth == 0 {
            return false;
        }
        self.kernel.svc_unlock(&self.cfg, r)
    }

    fn ceiling(&self) -> (c: u8) {
        self.kernel.sched.ceiling
    }

    fn basepri_now(&self) -> (b: u8) {
        proof {
            if self.kernel.sched.depth > 0 {
                assert(self.cfg.task_ok(self.kernel.sched.top()));
            }
        }
        basepri_for(self.top_priority(), self.ceiling())
    }

    fn select(&self) -> (sel: Option<u8>) {
        self.kernel.select(&self.cfg)
    }

    open spec fn spec_dispatch_guard(&self) -> bool {
        self.kernel.dispatch_guard(&self.cfg)
    }

    open spec fn spec_budget_covered(&self) -> bool {
        self.kernel.budget_covered(&self.cfg)
    }

    open spec fn spec_deadline_owned(&self) -> bool {
        self.kernel.deadline_slots_owned(&self.cfg)
    }

    open spec fn spec_selected(&self, t: int) -> bool {
        self.kernel.started && !self.kernel.safe_state && hw_model::srp_selection(&self.kernel.sched, &self.cfg, t)
    }

    proof fn lemma_selected(&self, t: int, u: int) {
    }

    fn settle(&mut self) -> (r: (Option<u8>, bool)) {
        self.kernel.settle(&self.cfg)
    }

    open spec fn spec_intake_of(&self, old: &Self, t: int, source_partition: int, offender: int, now: u64) -> bool {
        if 0 <= t < NT && 0 <= source_partition < NP && old.cfg.tasks[t].kind == KIND_SPORADIC {
            let off = if 0 <= offender < NT { offender } else { t };
            // Audit of 2026-12-20 (H6): an event after the Operating_Duration
            // is taken in at its end, as `timer_event` and `observe` read
            // the time, so that it makes no Release (R10.1 with R9.9) and
            // its source is left masked (DD-06).
            // (Two clauses and no conditional term: the instant stands in
            // the quantifiers' triggers.)
            let end = old.cfg.operating_duration;
            &&& self.cfg == old.cfg
            &&& now <= end ==> exists|m: Kernel<NT, NR, NP, NL, NS, NE>| #[trigger] m.overdue_deadline_served(&old.kernel, &old.cfg, t, now)
                    && self.kernel.intake_outcome(&m, &old.cfg, t, source_partition, off, now)
            &&& now > end ==> exists|m: Kernel<NT, NR, NP, NL, NS, NE>| #[trigger] m.overdue_deadline_served(&old.kernel, &old.cfg, t, end)
                    && self.kernel.intake_outcome(&m, &old.cfg, t, source_partition, off, end)
        } else {
            *self == *old
        }
    }

    // The limit is for the mutant that names another Partition: with the
    // default it runs out before the postcondition is refuted.
    #[verifier::rlimit(100)]
    fn intake(&mut self, t: u8, source_partition: u8, now: u64, offender: u8) {
        if (t as usize) < NT
            && (source_partition as usize) < NP
            && self.cfg.tasks[t as usize].kind == KIND_SPORADIC
        {
            let at = if now > self.cfg.operating_duration { self.cfg.operating_duration } else { now };
            let offender = if (offender as usize) < NT { offender } else { t };
            self.kernel.intake(&self.cfg, t, source_partition, at, offender);
        }
    }

    fn timer_event(&mut self, now: u64, running_cycles: u32) {
        let now = if now > self.cfg.operating_duration { self.cfg.operating_duration } else { now };
        self.kernel.timer_event(&self.cfg, now, running_cycles);
    }

    open spec fn spec_fault_of(&self, old: &Self, kind: u8, kernel: bool) -> bool {
        self.cfg == old.cfg && self.kernel.fault_recorded(&old.kernel, &old.cfg, kind, kernel)
    }

    fn fault(&mut self, kind: u8, kernel: bool) {
        self.kernel.fault(&self.cfg, kind, kernel);
    }

    fn next_compare(&self) -> Option<u64> {
        match self.kernel.slots.next() {
            Some(i) => Some(self.kernel.slots.slots[i].at),
            None => None,
        }
    }

    open spec fn spec_source_masked(&self, t: int) -> bool {
        t < NT && self.kernel.timing.masked[t]
    }

    open spec fn spec_partition_stopped(&self, p: int) -> bool {
        p >= NP || self.kernel.stopped[p]
    }

    fn source_masked(&self, t: u8) -> (m: bool) {
        if (t as usize) < NT { self.kernel.timing.masked[t as usize] } else { false }
    }

    fn partition_view(&self, p: u8) -> &View {
        let i = if (p as usize) < NP { p as usize } else { 0 };
        &self.views[i]
    }

    open spec fn spec_stop_mark(&self, p: int) -> bool {
        0 <= p < NP && self.kernel.stop_dma[p]
    }

    open spec fn spec_reinit_mark(&self, p: int) -> bool {
        0 <= p < NP && self.kernel.reinit_partition[p]
    }

    fn take_reinit(&mut self, p: u8) -> (b: bool) {
        if (p as usize) >= NP {
            return false;
        }
        let v = self.kernel.reinit_partition[p as usize];
        if v {
            self.kernel.ack_reinit(&self.cfg, p);
        }
        v
    }

    fn take_stop_dma(&mut self, p: u8) -> (b: bool) {
        if (p as usize) >= NP {
            return false;
        }
        let v = self.kernel.stop_dma[p as usize];
        if v {
            self.kernel.ack_stop_dma(&self.cfg, p);
        }
        v
    }

    fn log_len(&self) -> usize {
        self.kernel.log.len
    }

    fn log_kind(&self, i: usize) -> u8 {
        if i < self.kernel.log.len { self.kernel.log.get(i).kind } else { 0 }
    }

    fn log_detail(&self, i: usize) -> u32 {
        if i < self.kernel.log.len { self.kernel.log.get(i).detail } else { 0 }
    }

    fn log_task(&self, i: usize) -> u8 {
        if i < self.kernel.log.len { self.kernel.log.get(i).task } else { 0xFF }
    }

    fn log_instant(&self, i: usize) -> u64 {
        if i < self.kernel.log.len { self.kernel.log.get(i).instant } else { 0 }
    }

    fn log_prs(&self, i: usize) -> u64 {
        if i < self.kernel.log.len { self.kernel.log.get(i).prs } else { 0 }
    }

    fn log_partition(&self, i: usize) -> u8 {
        if i < self.kernel.log.len { self.kernel.log.get(i).partition } else { 0xFF }
    }

    fn log_seq(&self) -> u32 {
        self.kernel.log.seq
    }

    fn boot_failed(&mut self, failed: u32) {
        self.kernel.boot_check_failed(&self.cfg, failed);
    }

    fn boot_info(&mut self, debugger: bool, watchdog_reset: bool) {
        self.kernel.boot_info(&self.cfg, debugger, watchdog_reset);
    }

    fn partition_stopped(&self, p: u8) -> (st: bool) {
        if (p as usize) < NP { self.kernel.stopped[p as usize] } else { true }
    }

    fn dma_permitted(&self, p: u8, ptr: u32, len: u32) -> (ok: bool) {
        if (p as usize) >= NP {
            return false;
        }
        proof {
            assert(self.layout.partition_ok(p as int));
        }
        self.layout.partitions[p as usize].dma_permitted_exec(ptr, len)
    }

    fn in_ro_window(&self, p: u8, a: u32) -> (ok: bool) {
        if (p as usize) >= NP {
            return false;
        }
        proof {
            assert(self.layout.partition_ok(p as int));
        }
        self.layout.partitions[p as usize].in_ro_window_exec(a)
    }

    fn message_permitted(&self, p: u8, ptr: u32, len: u32) -> (ok: bool) {
        if (p as usize) >= NP {
            return false;
        }
        proof {
            assert(self.layout.partition_ok(p as int));
        }
        self.layout.partitions[p as usize].message_permitted_exec(ptr, len)
    }

    fn record_event(&mut self, kind: u8, t: u8) {
        if (t as usize) < NT {
            self.kernel.record_event(&self.cfg, kind, t);
        }
    }

    fn fault_of(&mut self, kind: u8, t: u8) {
        if (t as usize) < NT {
            self.kernel.fault_of(&self.cfg, kind, t);
        }
    }

    open spec fn spec_fault_of_task(&self, old: &Self, kind: u8, t: int) -> bool {
        self.cfg == old.cfg && self.kernel.fault_of_recorded(&old.kernel, &old.cfg, kind, t)
    }

    fn observe(&mut self, now: u64) {
        let now = if now > self.cfg.operating_duration { self.cfg.operating_duration } else { now };
        self.kernel.observe(&self.cfg, now);
    }

    open spec fn spec_observed(&self, old: &Self) -> bool {
        &&& self.cfg == old.cfg && self.layout == old.layout && self.views == old.views
        &&& self.kernel.observed_from(&old.kernel)
    }

    proof fn lemma_observed(&self, old: &Self) {
    }

    open spec fn spec_reading(&self) -> u64 {
        self.kernel.now
    }

    open spec fn spec_duration(&self) -> u64 {
        self.cfg.operating_duration
    }
}

/// What `entry::hold_core` reads of the Kernel's timed events, apart from
/// `KernelOps` (2026-12-16). Reads only.
pub trait BudgetNext: KernelOps {
    /// The number of Tasks is the configuration's, the same for every value
    /// of the Kernel (as `KernelOps::lemma_partition_count`).
    proof fn lemma_task_count(&self, other: &Self)
        ensures self.task_count_spec() == other.task_count_spec();
    /// The Budget event of the executing Job is armed, and `at` is its instant.
    spec fn spec_budget_at(&self, at: u64) -> bool;
    /// `at` is the earliest instant of the armed events other than it, or
    /// `None` when there is none.
    spec fn spec_others_next(&self, at: Option<u64>) -> bool;
    /// `None` when the executing Job has no Budget event armed (no Job
    /// executes, its Overrun is reported, or a dispatch is pending);
    /// otherwise the instant of the Budget event and the earliest instant
    /// of the other armed events.
    fn budget_next(&self) -> (r: Option<(u64, Option<u64>)>)
        requires self.inv(),
        ensures r.is_some() ==> self.spec_budget_at(r.unwrap().0) && self.spec_others_next(r.unwrap().1),
            r.is_none() ==> forall|at: u64| !self.spec_budget_at(at);
}

impl<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize> BudgetNext
    for Bound<NT, NR, NP, NL, NS, NE>
{
    proof fn lemma_task_count(&self, other: &Self) {
    }

    open spec fn spec_budget_at(&self, at: u64) -> bool {
        &&& self.kernel.sched.depth > 0
        &&& self.kernel.slots.armed(self.cfg.slot_budget[self.kernel.sched.top()] as int)
        &&& self.kernel.slots.slots[self.cfg.slot_budget[self.kernel.sched.top()] as int].at == at
    }

    open spec fn spec_others_next(&self, at: Option<u64>) -> bool {
        let b = self.cfg.slot_budget[self.kernel.sched.top()] as int;
        match at {
            Some(a) => (exists|j: int| 0 <= j < NS && j != b && #[trigger] self.kernel.slots.armed(j) && self.kernel.slots.slots[j].at == a)
                && forall|j: int| 0 <= j < NS && j != b && #[trigger] self.kernel.slots.armed(j) ==> self.kernel.slots.slots[j].at >= a,
            None => forall|j: int| 0 <= j < NS && j != b ==> !#[trigger] self.kernel.slots.armed(j),
        }
    }

    fn budget_next(&self) -> (r: Option<(u64, Option<u64>)>) {
        if self.kernel.sched.depth == 0 {
            return None;
        }
        let t = self.kernel.sched.stack[self.kernel.sched.depth - 1];
        proof {
            assert(self.cfg.slot_ok(t as int));
        }
        let b = self.cfg.slot_budget[t as usize] as usize;
        if !self.kernel.slots.slots[b].armed {
            return None;
        }
        let at = self.kernel.slots.slots[b].at;
        match self.kernel.slots.next_except(b) {
            Some(j) => {
                let o = self.kernel.slots.slots[j].at;
                Some((at, Some(o)))
            }
            None => Some((at, None)),
        }
    }
}

} // verus!

/// What a handler of last resort does with the Kernel, apart from
/// `KernelOps` (whose contracts ask for the invariant).
pub trait KernelLast {
    /// **R14.4 (2026-11-30)**: the log's indices are put in range
    /// (`Log::repair`), then the Kernel fault is recorded and the safe state
    /// entered (`Kernel::fault` with the Kernel flag). It asks nothing of
    /// the state: the handler may have been taken in the middle of an
    /// update, or before Init. That the second call returns from every
    /// state whose log indices are in range is `Sched/FaultTotal.lean`
    /// (`fault_kernel_any`) and a Kani harness; that the two together
    /// return from every state is `last_resort_total` there and the harness
    /// `the_last_resort_is_total_from_any_state`.
    fn last_resort(&mut self, kind: u8);
    /// The handler's own reading of the time base, taken before
    /// `last_resort` so that the fault's event carries the instant of the
    /// handler and not of the entry before it (2026-12-06):
    /// `Kernel::observe_last`, which asks nothing of the state.
    fn last_instant(&mut self, reading: u64);
}

impl<const NT: usize, const NR: usize, const NP: usize, const NL: usize, const NS: usize, const NE: usize> KernelLast
    for Bound<NT, NR, NP, NL, NS, NE>
{
    /// Plain Rust, outside `verus!`: the contract of `fault` asks for the
    /// invariant, which the state a handler of last resort finds need not
    /// meet. What is proven of these two calls is on the translated code
    /// (`Sched/LastResort.lean`) and by the Kani harness.
    fn last_resort(&mut self, kind: u8) {
        self.kernel.log.repair();
        self.kernel.fault(&self.cfg, kind, true)
    }
    fn last_instant(&mut self, reading: u64) {
        self.kernel.observe_last(reading)
    }
}

// The CRC-32 of a byte sequence, as a specification (2026-12-02). It stands
// at the end of the file, and the contracts of `Crc32::u32` and `finish`
// on their signature lines, so that no line before it moves: the flight
// images hold the line numbers of this file's panic locations.
verus! {

/// The register after a sequence of bytes, fed in order.
pub open spec fn crc_bytes(crc: u32, bytes: Seq<u8>) -> u32
    decreases bytes.len(),
{
    if bytes.len() == 0 { crc } else { crc_byte(crc_bytes(crc, bytes.drop_last()), bytes.last()) }
}

/// The CRC-32 of a byte sequence: the register from all ones, complemented.
pub open spec fn crc32_of(bytes: Seq<u8>) -> u32 {
    !crc_bytes(0xFFFF_FFFFu32, bytes)
}

/// The four bytes of a word, least significant first (`u32::to_le_bytes`).
pub open spec fn le32(v: u32) -> Seq<u8> {
    seq![(v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8, ((v >> 24) & 0xFF) as u8]
}

/// One more byte fed is the sequence one byte longer.
pub proof fn lemma_crc_push(crc: u32, bytes: Seq<u8>, b: u8)
    ensures crc_bytes(crc, bytes.push(b)) == crc_byte(crc_bytes(crc, bytes), b),
{
    assert(bytes.push(b).drop_last() =~= bytes);
}

/// Feeding `a` and then `b` is feeding `a + b`.
pub proof fn lemma_crc_concat(crc: u32, a: Seq<u8>, b: Seq<u8>)
    ensures crc_bytes(crc, a + b) == crc_bytes(crc_bytes(crc, a), b),
    decreases b.len(),
{
    if b.len() == 0 {
        assert(a + b =~= a);
    } else {
        lemma_crc_concat(crc, a, b.drop_last());
        assert((a + b).drop_last() =~= a + b.drop_last());
    }
}

/// The four bytes of a word fed one after another are `le32` of it.
pub proof fn lemma_crc_le32(crc: u32, v: u32)
    ensures
        crc_bytes(crc, le32(v))
            == crc_byte(crc_byte(crc_byte(crc_byte(crc, (v & 0xFF) as u8), ((v >> 8) & 0xFF) as u8), ((v >> 16) & 0xFF) as u8), ((v >> 24) & 0xFF) as u8),
{
    let b0 = (v & 0xFF) as u8;
    let b1 = ((v >> 8) & 0xFF) as u8;
    let b2 = ((v >> 16) & 0xFF) as u8;
    let b3 = ((v >> 24) & 0xFF) as u8;
    let e = Seq::<u8>::empty();
    assert(crc_bytes(crc, e) == crc);
    lemma_crc_push(crc, e, b0);
    lemma_crc_push(crc, e.push(b0), b1);
    lemma_crc_push(crc, e.push(b0).push(b1), b2);
    lemma_crc_push(crc, e.push(b0).push(b1).push(b2), b3);
    assert(le32(v) =~= e.push(b0).push(b1).push(b2).push(b3));
}

} // verus!
