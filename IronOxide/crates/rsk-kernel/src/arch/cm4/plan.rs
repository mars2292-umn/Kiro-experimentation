//! Kernel_Arch planning computations inside `verus!` (task 5.7, first
//! increment; GAP-10): the parts of `arch::cm4` that compute a value from
//! Kernel_Arch state without touching a register, with the properties the
//! Hardware_Model and the requirements ask of them.
//!
//! - [`plan_frame`]: where a new Job's initial exception frame goes. The
//!   frame is 8-byte aligned (HW-06, STKALIGN) and lies inside the
//!   Partition's stack region, at or above its bottom (R16.5: a Job never
//!   starts on a frame that already overflows its stack) and below its
//!   top, and it is the highest such address below the current floor. Both
//!   bounds are results of the function since 2026-11-13 (the audit's
//!   finding 8): the floor is a Job's stack pointer as a Kernel entry found
//!   it, taken only when its frame lies inside the region
//!   ([`frame_in_stack`], `entry::psp_in_stack`), and a floor above the
//!   region's top places no frame.
//! - [`frame_in_stack`]: whether the exception frame at a process stack
//!   pointer lies inside a Partition's stack region: the check before the
//!   Kernel reads or writes through the pointer or takes it as a floor.
//! - [`compare_target`]: the TIMER compare value for a target instant,
//!   never closer than `MIN_COMPARE_DISTANCE` to the counter (HW-12, the
//!   near-counter rule, ASM-19): exactly `hw_model::compare_for`.
//! - [`top_active`]: the greatest level whose record is active, which
//!   the unwind takes (the last Job dispatched and not yet unwound; 0
//!   when none).
//! - [`LevelRecord`] and [`ArchState`]: the per-level records of the
//!   preempted contexts and the Partition stack floors, so that the
//!   functions above and, in later increments, the entry points can be
//!   specified over them.
//!
//! Register writes, exception frames in memory, and the `System` trait
//! stay in `arch::cm4` outside `verus!` until the register-access
//! functions of the Kernel_Unsafe_Module carry trusted specifications
//! (task 5.7, later increments).
#![forbid(unsafe_code)]

use vstd::prelude::*;

use crate::hw_model::{self, MIN_COMPARE_DISTANCE};

verus! {

/// One EasyDMA channel of a Partition's peripheral (DD-08, R17): the
/// absolute addresses of its pointer register and (0 when the peripheral
/// has none) its count register, the peripheral's stop task registers, and
/// its list-mode registers (0 for none). Generated_Config lists one per
/// channel of every EasyDMA-capable peripheral a Partition owns.
#[derive(Clone, Copy)]
pub struct DmaCfg {
    pub partition: u8,
    pub ptr: u32,
    pub maxcnt: u32,
    pub stops: [u32; 2],
    pub lists: [u32; 2],
    /// The peripheral's SHORTS register (0 when it has none), cleared
    /// before the stop tasks (R17.6; task 19.2).
    pub shorts: u32,
    /// The pins the owning Partition declares (R15.8, R17.8; the audit of
    /// 2026-12-22, H7): bit `n` of word `w` stands for pin `n` of port `w`,
    /// so pin-selection value `v` (port in bit 5, pin in bits 0 to 4) is
    /// bit `v % 32` of word `v / 32`. `entry::dma_write_core` connects a
    /// pin-selection register of the channel's window to these pins alone.
    pub pins: [u32; 2],
}

/// One Release_Signal (R10.5): the Partition that declares it (the raising
/// Tasks' Partition, R10.7) and the index of the Sporadic_Task it releases
/// (0xFF when it is bound to none).
#[derive(Clone, Copy)]
pub struct SignalCfg {
    pub partition: u8,
    pub task: u8,
}

/// What the boot checks of R12.1 compare the hardware against: the values
/// Generated_Config records for the Target (ASM-01, ASM-03, ASM-05) and
/// whether any Task uses the FPU (R11.2).
#[derive(Clone, Copy)]
pub struct BootExpect {
    /// Implemented NVIC priority bits (ASM-03).
    pub priority_bits: u8,
    /// The full CPUID word: implementer, variant, part number, revision (ASM-01).
    pub cpuid: u32,
    /// Whether the high-frequency clock must run from the crystal (ASM-05).
    pub hfclk_xtal: bool,
    /// Whether any Task is FPU-using, so the FPU must be present (R12.1).
    pub fpu_needed: bool,
}

/// Basic exception frame size (HW-06).
pub const FRAME_BYTES: u32 = 32;

/// Instants stay below 2^62 ticks (R9.5, `Config::wf` bounds the operating
/// duration), so adding `MIN_COMPARE_DISTANCE` never overflows.
pub const MAX_INSTANT: u64 = 0x4000_0000_0000_0000;

/// The saved context of the Job that a level's stub preempted.
#[derive(Clone, Copy)]
pub struct LevelRecord {
    pub exception_number: u16,
    pub task: u8,
    pub partition: u8,
    pub psp: u32,
    pub control: u32,
    pub exc_return: u32,
    /// The Partition stack floor before this Job's frame was placed.
    pub floor_before: u32,
    /// The partition of the preempted Job whose view was loaded, 0xFF for the Kernel/idle.
    pub previous_partition: u8,
    /// The Job this level's dispatch preempted, whose context the record
    /// holds; 0xFF when it preempted the idle activity. The unwind of this
    /// level resumes that context only while that Job is still the Kernel's
    /// executing Job (the audit's lead 2.1, 2026-11-13: one Kernel entry
    /// can end the Job of this level and the one it preempted).
    pub previous_task: u8,
    /// Whether the record is of a Job in progress: set by the dispatch that
    /// wrote it, cleared by the unwind of its level (`arch_matches`: the
    /// active records are those of the Kernel's preemption stack).
    pub active: bool,
}

/// One Endpoint of Generated_Config (task 21.2; R38.1, R40.1): two roles,
/// each bound to a Task, and two directed channels of `capacity` messages
/// of `payload` bytes each (`payload` a multiple of 4), in Kernel-owned
/// storage at byte offset `storage` (channel `d`, the messages role `d`
/// sends, at `storage + d * capacity * payload`). `release[r]` says that a
/// message arriving for role `r` is a Release_Source event of its Task
/// (R40.3). An absent entry has `capacity` 0.
#[derive(Clone, Copy)]
pub struct EndpointCfg {
    pub capacity: u8,
    pub payload: u16,
    /// The number of roles, 2 to `MAX_ROLES` (task 21.7: multiparty
    /// Endpoints; one directed channel per ordered pair of distinct roles).
    pub roles: u8,
    pub tasks: [u8; MAX_ROLES],
    pub partitions: [u8; MAX_ROLES],
    pub release: [bool; MAX_ROLES],
    pub storage: u32,
    /// R42.4 (audit finding 2, 2026-11-13): `validates[r][f]` says that role
    /// `r` declares a validation function for a message it receives from
    /// role `f`, a role of another Partition of lower Criticality_Level (an
    /// upward edge). The Kernel accepts a rejection report of role `r`
    /// against role `f` only then, and only after a delivery
    /// (`ArchState::delivered`).
    pub validates: [[bool; MAX_ROLES]; MAX_ROLES],
}

/// The most roles an Endpoint may bind (task 21.7).
pub const MAX_ROLES: usize = 4;
/// The most Endpoints a configuration may declare (the Generator rejects
/// more). Each Endpoint owns `MAX_ROLES * MAX_ROLES` channel slots in
/// `ArchState::fifos` (channel `from * MAX_ROLES + to`; the diagonal and
/// the slots beyond the Endpoint's roles are unused) and `MAX_ROLES`
/// peer-state flags.
pub const MAX_ENDPOINTS: usize = 8;
pub const MAX_CHANNELS: usize = MAX_ENDPOINTS * MAX_ROLES * MAX_ROLES;
pub const MAX_ROLE_SLOTS: usize = MAX_ENDPOINTS * MAX_ROLES;

/// Per-level records (one Job in progress per level) and per-Partition
/// stack floors.
#[derive(Clone, Copy)]
pub struct ArchState {
    pub levels: [LevelRecord; 8],
    pub floor: [u32; 16],
    /// The loaded MPU view's Partition, 0xFF for the Kernel map.
    pub current_partition: u8,
    /// DWT CYCCNT at the last context switch.
    pub last_switch: u32,
    pub booted: bool,
    /// The first MemManage fault since boot (R14.3 diagnosis on the HIL
    /// bench): CFSR with bit 31 set as the record mark, and the faulting
    /// address (MMFAR when valid, else the stacked PC); zero until a fault.
    pub first_fault_cfsr: u32,
    /// The dispatch vectors deferred from a dispatch stub's entry
    /// instruction (Verification_Plan 5.8a): each disabled in the NVIC and
    /// re-enabled, pending, by the next entry taken from Thread mode. Zero
    /// is an empty slot.
    pub deferred: [u16; 8],
    /// The unwind a Kernel-level entry owed while a dispatch stub was at
    /// its entry instruction (5.8a): the ended Job's level, unwound by that
    /// stub once it has pushed its own record. Zero when none. A second
    /// entry in the same window keeps the first (topmost) level; the levels
    /// below it follow by the unwind's chain (audit finding 6).
    pub pending_unwind: u32,
    /// The index state of every Endpoint channel (task 21.2; Property 11):
    /// channel `2 * e + d` carries what role `d` of Endpoint `e` sends.
    pub fifos: [crate::logic::endpoint::Fifo; MAX_CHANNELS],
    /// R42.3 (task 21.4): entry `2 * e + r` is set when the other role of
    /// Endpoint `e`, in another Partition, was re-initialized by its
    /// Partition's stop or restart since role `r`'s last operation; the
    /// next send or receive of role `r` returns the peer-state error and
    /// clears it.
    pub peer_changed: [bool; MAX_ROLE_SLOTS],
    /// R42.4 (audit finding 2, 2026-11-13): the delivery latch of a
    /// rejection report. Entry `channel_index(e, from, to)` is set when the
    /// receive service delivers a message of that channel to role `to` on a
    /// validated upward edge (`EndpointCfg::validates`), and cleared when
    /// the Endpoint is re-initialized, which an accepted rejection report
    /// does. A report with the entry clear is API misuse of the caller:
    /// until this date any role could report a rejection against its peer
    /// at any time and impose the peer Partition's fault response.
    pub delivered: [bool; MAX_CHANNELS],
    pub first_fault_addr: u32,
    /// Ghost: the Tasks of the active level records, from the first Job
    /// dispatched to the last (`entry::arch_inv`): Kernel_Arch's own view of
    /// the preemption stack, of which the Kernel's is a prefix. A dispatch
    /// appends, the unwind of a level removes the last.
    pub chain: Ghost<Seq<int>>,
    /// Ghost: the level of each record of `chain`.
    pub chain_levels: Ghost<Seq<int>>,
}

/// The level records, the owed unwind, and the ghost chain of `a` are those
/// of `b`: what every Kernel_Arch function but a dispatch and an unwind
/// leaves of them.
pub open spec fn arch_frame(a: ArchState, b: ArchState) -> bool {
    &&& a.levels == b.levels
    &&& a.current_partition == b.current_partition
    &&& a.pending_unwind == b.pending_unwind
    &&& a.chain@ == b.chain@
    &&& a.chain_levels@ == b.chain_levels@
}

/// The greatest level 1..=7 whose record is active, or 0 when none is: the
/// level of the last Job dispatched and not yet unwound.
pub fn top_active(levels: &[LevelRecord; 8]) -> (level: usize)
    ensures
        level < 8,
        level != 0 ==> levels[level as int].active,
        forall|i: int| level < i < 8 ==> !levels[i].active,
        level == 0 ==> forall|i: int| 1 <= i < 8 ==> !levels[i].active,
{
    let mut level: usize = 0;
    let mut i: usize = 1;
    while i < 8
        invariant
            1 <= i <= 8, level < i,
            level != 0 ==> levels[level as int].active,
            forall|j: int| level < j < i ==> !levels[j].active,
            level == 0 ==> forall|j: int| 1 <= j < i ==> !levels[j].active,
        decreases 8 - i,
    {
        if levels[i].active {
            level = i;
        }
        i += 1;
    }
    level
}

/// Ticks in one period of the 32-bit time-base counter (268 s at 16 MHz).
pub open spec fn counter_period() -> int {
    0x1_0000_0000
}

/// The counter reads `low` at the true instant `at`, less than one counter
/// period after the instant `previous` of the reading before it (and inside
/// the 64-bit time base).
pub open spec fn counter_reads(previous: int, low: u32, at: int) -> bool {
    previous <= at < previous + counter_period()
        && at < 0x1_0000_0000_0000_0000
        && low as int == at % counter_period()
}

/// The 64-bit extension of the time-base counter (DD-05): the count of
/// wraps and the last reading.
///
/// Its own value, in its own static, since 2026-12-03 (the audit's
/// finding): the two words were fields of `ArchState`, and the read of the
/// time base (`KernelArch::now`, `&self`) wrote them through a second
/// `&mut ArchState` while the calling entry core held the first as its
/// `state`: two live mutable references to one object, and a write the
/// cores' contracts over `state` did not see. No core's `state` holds
/// these words now.
#[derive(Clone, Copy)]
pub struct TimeExt {
    pub hi: u32,
    pub last_lo: u32,
}

impl TimeExt {
    /// The extension at reset: no wrap, last reading 0.
    pub const fn new() -> (s: TimeExt)
        ensures s.hi == 0, s.last_lo == 0,
    {
        TimeExt { hi: 0, last_lo: 0 }
    }


    /// The instant of the last counter reading, as the wrap count and the
    /// reading stand for it (DD-05).
    pub open spec fn time(&self) -> int {
        self.hi as int * counter_period() + self.last_lo as int
    }

    /// Extends a 32-bit counter reading to the 64-bit time base (HW-12,
    /// DD-05, R9.5): a reading below the previous one means the counter
    /// wrapped.
    ///
    /// The contract: whatever the true instant `at` of this reading is,
    /// if it lies less than one counter period after the previous reading's
    /// instant and `low` is its low 32 bits, the result is `at`, and the
    /// state stands for `at` afterwards. So by induction over the
    /// readings the time base equals the true count of ticks across every
    /// wrap, as long as two consecutive readings are less than a period
    /// apart (assumed, not proven here: every timer entry reads the
    /// counter and the housekeeping slot is due every
    /// `HOUSEKEEPING_PERIOD` ticks, `lemma_housekeeping_within_a_period`).
    pub fn extend(&mut self, low: u32) -> (t: u64)
        ensures
            final(self).last_lo == low,
            forall|at: int| #[trigger] counter_reads(old(self).time(), low, at)
                ==> t as int == at && final(self).time() == at,
    {
        let ghost before = self.time();
        let ghost hi0 = self.hi;
        let ghost last = self.last_lo;
        if low < self.last_lo {
            self.hi = self.hi.wrapping_add(1);
        }
        self.last_lo = low;
        let h = self.hi as u64;
        let l = low as u64;
        let t = (h << 32) | l;
        proof {
            assert((h << 32) | l == h * 0x1_0000_0000 + l) by (bit_vector)
                requires h <= 0xFFFF_FFFF, l <= 0xFFFF_FFFF;
            assert forall|at: int| #[trigger] counter_reads(before, low, at)
                implies t as int == at && self.time() == at by {
                // `at` and the candidate agree modulo the period and lie
                // less than a period apart.
                let q = at / 0x1_0000_0000;
                assert(at == q * 0x1_0000_0000 + low as int);
                if low < last {
                    assert(q == hi0 as int + 1);
                    assert(hi0 < 0xFFFF_FFFF);
                } else {
                    assert(q == hi0 as int);
                }
            }
        }
        t
    }
}

impl ArchState {
    /// The Kernel_Arch state at reset. Proven (2026-12-01): every peer-state
    /// flag is clear, every channel empty and every delivery latch clear
    /// (R42.3: no role is told of a peer's stop before one happens).
    pub const fn new() -> (s: ArchState)
        ensures
            forall|i: int| 0 <= i < MAX_ROLE_SLOTS ==> !(#[trigger] s.peer_changed[i]),
            forall|i: int| 0 <= i < MAX_CHANNELS ==> (#[trigger] s.fifos[i]).head == 0 && s.fifos[i].count == 0,
            forall|i: int| 0 <= i < MAX_CHANNELS ==> !(#[trigger] s.delivered[i]),
    {
        ArchState {
            levels: [LevelRecord {
                exception_number: 0,
                task: 0,
                partition: 0,
                psp: 0,
                control: 0,
                exc_return: 0,
                floor_before: 0,
                previous_partition: 0xFF,
                previous_task: 0xFF,
                active: false,
            }; 8],
            floor: [0; 16],
            current_partition: 0xFF,
            last_switch: 0,
            booted: false,
            deferred: [0; 8],
            pending_unwind: 0,
            fifos: [crate::logic::endpoint::Fifo { head: 0, count: 0 }; MAX_CHANNELS],
            peer_changed: [false; MAX_ROLE_SLOTS],
            delivered: [false; MAX_CHANNELS],
            chain: Ghost(Seq::empty()),
            chain_levels: Ghost(Seq::empty()),
            first_fault_cfsr: 0,
            first_fault_addr: 0,
        }
    }
}

/// Whether the eight-word exception frame at `psp` lies inside the stack
/// region `[bottom, top)` of a Partition (R16.5; the audit's findings 8
/// and 9, 2026-11-13): the condition under which the Kernel reads or writes
/// through a process stack pointer it was entered with, and takes it as a
/// Partition's stack floor.
pub open spec fn spec_frame_in_stack(psp: int, bottom: int, top: int) -> bool {
    bottom <= psp && psp + FRAME_BYTES <= top
}

pub fn frame_in_stack(psp: u32, bottom: u32, top: u32) -> (ok: bool)
    ensures ok == spec_frame_in_stack(psp as int, bottom as int, top as int),
{
    psp >= bottom && top >= FRAME_BYTES && psp <= top - FRAME_BYTES
}

/// The highest 8-byte-aligned address whose frame of `FRAME_BYTES` lies
/// below `floor`, if that address is not below `bottom` (the lowest address
/// of the Partition's stack region) and `floor` is not above `top` (its
/// end). `None` means the frame would lie outside the region: the caller
/// raises a Kernel fault (R16.5 backstop) instead of writing there. The
/// upper bound is a result since 2026-11-13 (the audit's finding 8): until
/// then `floor` had none, and a floor taken from a stack pointer outside
/// the region placed the frame outside it.
pub fn plan_frame(floor: u32, bottom: u32, top: u32) -> (frame: Option<u32>)
    ensures
        frame.is_some() ==> frame.unwrap() % 8 == 0,
        frame.is_some() ==> bottom <= frame.unwrap(),
        frame.is_some() ==> frame.unwrap() + FRAME_BYTES <= floor,
        frame.is_some() ==> floor < frame.unwrap() + FRAME_BYTES + 8,
        // The frame lies inside the stack region.
        frame.is_some() ==> floor <= top && spec_frame_in_stack(frame.unwrap() as int, bottom as int, top as int),
        frame.is_none() ==> floor > top || floor < FRAME_BYTES || ((floor - FRAME_BYTES) / 8) * 8 < bottom,
{
    if floor > top {
        return None;
    }
    if floor < FRAME_BYTES {
        return None;
    }
    let top = floor - FRAME_BYTES;
    let f = (top / 8) * 8;
    proof {
        assert(f % 8 == 0) by (nonlinear_arith) requires f == (top / 8) * 8 {}
        assert(f <= top && top < f + 8) by (nonlinear_arith) requires f == (top / 8) * 8 {}
    }
    if f < bottom { None } else { Some(f) }
}

/// The compare value for target `at` while the counter reads `now`: never
/// closer than `MIN_COMPARE_DISTANCE` ticks (HW-12).
pub fn compare_target(now: u64, at: u64) -> (target: u64)
    requires now <= MAX_INSTANT,
    ensures
        target as int == hw_model::compare_for(now as int, at as int),
        target >= now + MIN_COMPARE_DISTANCE,
        target >= at,
{
    if at < now + MIN_COMPARE_DISTANCE { now + MIN_COMPARE_DISTANCE } else { at }
}

/// The premise of `ArchState::extend`, in the Kernel's own numbers: the
/// housekeeping slot recurs every `HOUSEKEEPING_PERIOD` ticks (125 ms), so
/// a reading that follows the previous one by that period and any service
/// latency up to 4,290,000,000 ticks (268.1 s) is still less than one
/// counter period after it. That a timer entry does run within that
/// latency is the rig's evidence, not this lemma's.
pub proof fn lemma_housekeeping_within_a_period(latency: int)
    requires 0 <= latency <= 4_290_000_000,
    ensures crate::logic::kernel::HOUSEKEEPING_PERIOD as int + latency < counter_period(),
{
}

} // verus!
