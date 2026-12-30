//! The Kernel_Arch entry points inside `verus!` (task 5.7; GAP-10).
//!
//! Every entry point of `arch::cm4` (boot, start, dispatch entry, SVC,
//! timer, unwind, faults) is a verified *core* here, generic over three
//! traits:
//!
//! - [`KernelOps`] (`arch::bound`): the bound Kernel, whose specification
//!   ties every transition to the verified logic;
//! - [`KernelArch`]: the hardware. Its one mutating operation, `apply`,
//!   performs one [`Action`] (a register write, an NVIC pend or mask, an
//!   MPU view load, a TIMER compare, a frame write) and is specified as a
//!   step of the ghost [`HwModel`], the Kernel's view of the state it has
//!   written to the hardware. [`Cm4Hw`] implements it with five trusted
//!   functions (`#[verifier::external_body]`, listed in
//!   `docs/proof_assumptions.toml`): `apply`, which dispatches to the
//!   register-access functions of the Kernel_Unsafe_Module, and the three
//!   reads `now`, `cycles`, `boot_checks`;
//! - [`Tables`]: what the generated system crate knows (vector bindings,
//!   stack bounds, entry addresses, Target constants). `arch::cm4` adapts
//!   the `System` trait to it.
//!
//! The thin shells in `arch::cm4` (outside `verus!`) only fetch the three
//! objects, call the core, and enter the system safe state when the core
//! says so (`S::safe_state()` never returns, which `verus!` cannot express).
//!
//! What the cores prove, beyond absence of panics and overflow and the
//! preconditions of every `KernelOps` call (Verification_Plan section 4):
//!
//! - **A1**: after every transition that writes BASEPRI (`apply_core`,
//!   the dispatch path, SVC lock, the unwind), the model's BASEPRI is
//!   `hw_model::basepri_for(job_level, ceiling)` of the Kernel state
//!   (`basepri_matches`), or 0 in the safe state.
//! - **A3**: `boot_core` programs every dispatch vector at
//!   `encode_level(priority)` and the Kernel exceptions at level 0, with
//!   PRIGROUP all-preempt, NONBASETHRDENA clear, DISDEFWBUF and eager FP
//!   stacking set, the MPU, time base, and DWT enabled.
//! - **A5**: a dispatched Job returns to Thread mode on the PSP with
//!   CONTROL = 0b001 (unprivileged, no FP context) on an 8-byte-aligned
//!   frame inside its Partition's stack (`plan_frame`), with its
//!   Partition's view loaded (A6, together with `Bound::inv`).
//! - **A11**: `boot_core` calls `validate` before `init` before any other
//!   operation, so the invariant holds at the first transition.
//!
//! Not modelled: the effect of the NVIC taking an exception (the pending
//! set only records what the Kernel pended), PRIMASK inside the assembly
//! stubs (A2), the RBAR/RASR word encoding (A7, Kani), and the stub-level
//! register save and restore (Property 2).
#![forbid(unsafe_code)]

use crate::logic::kernel::HOUSEKEEPING_PERIOD;
use vstd::prelude::*;

use super::plan::{compare_target, top_active, frame_in_stack, plan_frame, ArchState, LevelRecord, MAX_INSTANT, BootExpect, DmaCfg, SignalCfg, EndpointCfg, MAX_ENDPOINTS, MAX_CHANNELS, MAX_ROLES, MAX_ROLE_SLOTS};
use super::ghostv::{no_job_in_progress, ghost_snap, ghost_int, ghost_partition, ghost_seq_empty, ghost_seq_push_u8, ghost_seq_push_usize, ghost_seq_drop_last};
use crate::arch::bound::{encode_level, BudgetNext, KernelOps};
use crate::hw_model;
use crate::logic::log::{EV_HARDFAULT, EV_PANIC, EV_UNBOUND_IRQ, EV_DMA_REJECTED, EV_API_MISUSE, EV_ENDPOINT_FULL, EV_PROTOCOL_VIOLATION, EV_MESSAGE_REJECTED, EV_STACK_VIOLATION};
use crate::logic::mpu::View;

verus! {

// ------------------------------------------------------------- constants

/// SVC service numbers.
pub const SVC_LOCK: u8 = 1;
pub const SVC_UNLOCK: u8 = 2;
pub const SVC_JOB_END: u8 = 3;
pub const SVC_NOW: u8 = 4;
/// A panic in an unprivileged Job (the panic handler's SVC, PR-19).
pub const SVC_PANIC: u8 = 5;
/// EasyDMA request (DD-08, R17.2): r0 channel, r1 buffer address, r2 length; r0 out 0 accepted, 1 refused.
pub const SVC_DMA: u8 = 6;
/// Release_Signal raise (R10.5): r0 signal; r0 out 0 accepted as an event, 1 refused.
pub const SVC_RAISE: u8 = 7;
/// The Endpoint send and receive services (task 21.2; DD-09, R42.2): r0 is
/// the Endpoint index in its low byte and the role in bit 8, r1 the
/// message's address in the Partition, r2 its length; r0 returns
/// `ENDPOINT_OK`, `ENDPOINT_FULL` (send) or `ENDPOINT_EMPTY` (receive),
/// `ENDPOINT_REFUSED` (API misuse: a fault of the Partition), or
/// `ENDPOINT_PEER` (the peer-state change of R42.3, task 21.4).
pub const SVC_SEND: u8 = 8;
pub const SVC_RECV: u8 = 9;
pub const ENDPOINT_OK: u32 = 0;
pub const ENDPOINT_FULL: u32 = 1;
pub const ENDPOINT_EMPTY: u32 = 1;
pub const ENDPOINT_REFUSED: u32 = 2;
/// R42.3 (task 21.4): the other role's Partition was stopped or restarted
/// since this role's last operation; the Endpoint was re-initialized and
/// the operation not performed. Returned once, by the next operation.
pub const ENDPOINT_PEER: u32 = 3;
/// A Protocol violation reported by the Endpoint_Library (task 21.3; R41.2):
/// a role state dropped outside an end or recursion state, a Job that
/// returned with its RoleSlot empty, or a message with a label the role's
/// state does not expect. Recorded against the executing Task's Partition
/// (`EV_PROTOCOL_VIOLATION`), no response.
pub const SVC_VIOLATION: u8 = 10;
/// The EasyDMA disarm (R17.5; audit of 2026-12-03): channel `r0` of the
/// executing Job's own Partition has its pointer and count registers set to
/// 0, so that a transfer started on it afterwards moves no byte. The
/// Partition library issues it when a buffer is taken back
/// (`rsk::DmaBuf::reclaim`): until then a reclaimed buffer's address and
/// length stayed programmed, and a start task written through the
/// register-write service restarted the transfer over it.
pub const SVC_DMA_DISARM: u8 = 11;
/// Not an SVC number: an SVC entry whose frame's return address does not
/// follow an SVC instruction (`unsafe_module::svc_number`): a stale,
/// late-arriving SVC of a killed Job, ignored by `arch::cm4::svc`.
pub const SVC_STALE: u8 = 0xFF;

/// EXC_RETURN values (HW-07).
pub const EXC_RETURN_HANDLER_MSP: u32 = 0xFFFF_FFF1;
pub const EXC_RETURN_THREAD_MSP: u32 = 0xFFFF_FFF9;
pub const EXC_RETURN_THREAD_PSP: u32 = 0xFFFF_FFFD;
/// xPSR with the Thumb bit for a new frame.
pub const XPSR_THUMB: u32 = 0x0100_0000;
/// CONTROL for a Job: nPRIV = 1 (unprivileged Thread mode), FPCA = 0.
pub const CONTROL_JOB: u32 = 1;
/// `stack_violation_core`'s Task argument for the stack violation of the
/// executing Job (no Task has this index: `NT` is at most 16).
pub const EXECUTING_JOB: u8 = 0xFF;

/// Partition stack floors kept by `ArchState` (PAR-07 bounds Partitions well below this).
pub const MAX_FLOORS: usize = 16;
/// The Armv7-M maximum of external interrupt lines.
pub const MAX_IRQS: u16 = 496;
/// Boot-check bit for a configuration checksum mismatch (R12.3).
pub const BOOT_FAIL_CHECKSUM: u32 = 32;
/// Boot-check bit for an interrupt-line count the Kernel_Arch cannot serve.
pub const BOOT_FAIL_IRQ_COUNT: u32 = 64;
/// Bit 7: the reset that led here was a watchdog reset (ORQ-31): the
/// system enters the safe state rather than running again.
pub const BOOT_FAIL_WATCHDOG_RESET: u32 = 128;
/// Bit 13: the `LAYOUT` in memory does not match the checksum Generated_Config recorded (R12.3).
pub const BOOT_FAIL_LAYOUT_CHECKSUM: u32 = 1 << 13;
/// Bit 14 is `hw::boot_checks`'s: a PPI channel enabled after the boot clear (DD-08).
/// Bit 15: an EasyDMA register the Kernel mediates lies outside the read-only
/// windows of its Partition (DD-08, R17.3; audit finding 1).
pub const BOOT_FAIL_DMA_WINDOW: u32 = 1 << 15;
/// Bit 16: the vector tables disagree: a Task's dispatch vector is not bound
/// to its dispatch, or a Sporadic_Task's intake vector not to its intake
/// (A12, A13; 2026-11-13).
pub const BOOT_FAIL_VECTORS: u32 = 0x1_0000;
/// R12.1 (2026-12-03): with an FPU-using Task, the floating-point
/// context-preservation settings read back after the boot's configuration
/// are not automatic state preservation without lazy stacking (FPCCR.ASPEN
/// set, FPCCR.LSPEN clear: R11.2, DD-04). Reported by `boot_checks`.
pub const BOOT_FAIL_FP_SETTINGS: u32 = 1 << 17;
/// `KernelArch::boot_info` bits.
pub const BOOT_INFO_DEBUGGER: u32 = 1;
pub const BOOT_INFO_WATCHDOG_RESET: u32 = 2;
/// The reset was the core's lockup (2026-12-03, R16.5): what an overflow of
/// the Kernel's main stack ends in. Treated as a failed check, like a
/// watchdog reset: the Kernel's own fault, answered with the safe state.
pub const BOOT_INFO_LOCKUP_RESET: u32 = 4;
pub const BOOT_FAIL_LOCKUP_RESET: u32 = 1 << 18;
/// The watchdog clock (nRF52840 WDT: 32.768 kHz).
pub const WATCHDOG_HZ: u64 = 32_768;
/// Watchdog timeout in housekeeping periods: the time-base handler runs
/// at least once per housekeeping period, so the handler stopping for
/// this many periods resets the Target.
pub const WATCHDOG_HOUSEKEEPING_PERIODS: u64 = 4;

/// The watchdog reload value for a time base of `tick_hz` ticks per
/// second: `WATCHDOG_HOUSEKEEPING_PERIODS` housekeeping periods in
/// watchdog ticks, saturated; the full range for a zero `tick_hz`.
pub fn watchdog_reload(tick_hz: u64) -> (r: u32)
    ensures tick_hz > 0 ==> r as int == (
        if (HOUSEKEEPING_PERIOD as int) * (WATCHDOG_HOUSEKEEPING_PERIODS as int) * (WATCHDOG_HZ as int) / (tick_hz as int) > 0xFFFF_FFFF { 0xFFFF_FFFF as int }
        else { (HOUSEKEEPING_PERIOD as int) * (WATCHDOG_HOUSEKEEPING_PERIODS as int) * (WATCHDOG_HZ as int) / (tick_hz as int) }),
{
    if tick_hz == 0 {
        return 0xFFFF_FFFF;
    }
    let ticks: u64 = HOUSEKEEPING_PERIOD * WATCHDOG_HOUSEKEEPING_PERIODS * WATCHDOG_HZ;
    let r = ticks / tick_hz;
    if r > 0xFFFF_FFFF { 0xFFFF_FFFF } else { r as u32 }
}

/// How an exception vector is bound (Generated_Config `irq` table, R24.1).
#[derive(Clone, Copy)]
pub enum Binding {
    /// The dispatch vector of a Task (DD-01).
    Dispatch(u8),
    /// A peripheral interrupt that releases a Sporadic_Task; the Partition
    /// that owns the peripheral is attributed MIT_Violations (R10.7).
    Intake { task: u8, partition: u8 },
    /// A Kernel-owned interrupt line (the time-base timer).
    Kernel,
    /// Not bound: must stay disabled; an exception from it is a Kernel fault (R19.5).
    Unbound,
}

/// The plan the dispatch stub executes after `irq_entry`.
#[derive(Clone, Copy)]
pub struct DispatchPlan {
    /// The PSP of the new Job's frame, or 0 to return with the entry EXC_RETURN unchanged.
    pub psp: u32,
    /// CONTROL to install (nPRIV, FPCA cleared).
    pub control: u32,
    pub exc_return: u32,
    /// With `psp == 0`: the unwind plan when the handler ended the
    /// executing Job (its level's exception number), else 0.
    pub hop: ReturnPlan,
}

/// The plan after an SVC, timer or fault handler: 0 returns normally;
/// otherwise the exception number of the ended Job's level, which
/// `rsk_unwind` unwinds (the dispatch stub's pushes of that level are the
/// MSP top once the handler popped its own).
pub type ReturnPlan = u32;

// ------------------------------------------------------ hardware actions

/// One hardware effect of Kernel_Arch (DD-01 "actions"), applied by
/// `KernelArch::apply`.
#[derive(Clone, Copy)]
pub enum Action {
    /// MSR BASEPRI (HW-03).
    SetBasepri(u8),
    /// NVIC ISPR: pend exception `n` (HW-05).
    Pend(u16),
    /// NVIC ISER / ICER.
    Enable(u16),
    Disable(u16),
    /// NVIC IPR: the encoded priority of exception `n` (HW-01).
    SetPriority(u16, u8),
    /// TIMER compare for an instant (HW-12).
    ArmCompare(u64),
    /// 2026-11-15: cancels the compare that is armed or already pended
    /// (its event and the time base's pending interrupt are cleared) and
    /// arms the compare for an instant; an instant already reached pends
    /// the time base at once, so that no due event is lost.
    RearmCompare(u64),
    /// 2026-11-15: cancels the compare that is armed or already pended,
    /// with no timed event left to arm one for.
    CancelCompare,
    TimebaseAck,
    TimebaseInit,
    DwtEnable,
    /// MPU RBAR/RASR for every region of a Partition's view (HW-09).
    LoadView(u8, View),
    /// The floating-point access of the Job about to run, as declared for
    /// its Task. Recorded in the model (`HwModel::fpu_access`); no register
    /// is written for it.
    FpuAccess(bool),
    /// The initial exception frame of a Job at (frame address, entry address) (HW-06).
    WriteFrame(u32, u32),
    PrimaskSet,
    PrimaskClear,
    PrigroupAllPreempt,
    Nonbasethrdena(bool),
    Disdefwbuf(bool),
    /// Eager FP stacking (DD-04) with FPDSCR's flush-to-zero as declared.
    FpuEager(bool),
    KernelExceptionPriorities,
    MpuEnableBackground,
    ClearFaultStatus,
    /// NVIC ICPR: clear the pending state of exception `n` (an intake source
    /// unmasked after its MIT window drops the events of the window, DD-06).
    ClearPending(u16),
    /// EasyDMA (DD-08): write the pointer register and, when non-zero, the count register.
    DmaProgram(u32, u32, u32, u32),
    /// EasyDMA: trigger a stop task register (R17.6).
    DmaStop(u32),
    /// EasyDMA: clear a list-mode register (list mode forbidden, DD-08).
    DmaListOff(u32),
    /// EasyDMA: clear a peripheral's SHORTS register before its stop tasks
    /// (R17.6): a Partition's END_START shortcut restarted a stopped
    /// transfer on the rig (task 19.2, 2026-11-06).
    DmaShortsOff(u32),
    /// EasyDMA (DD-08, task 19.2): the Kernel-mediated write of one
    /// register of an EasyDMA-capable peripheral at (address, value);
    /// `dma_write_core` has refused every pointer, count, and list-mode
    /// register of the peripheral's channels.
    DmaWrite(u32, u32),
    /// PPI: disable every channel (Kernel-owned, DD-08).
    PpiDisableAll,
    /// R14.5: re-initializes the RAM image of a restarted or stopped
    /// Partition (its `.bss`/`.data` range of the linker's table zeroed;
    /// every Partition static is zero-initialized by construction, see
    /// `hw::partition_reinit`). Every Job of the Partition has ended or
    /// been killed when this is applied.
    ReinitPartition(u8),
    /// Start the Kernel-owned watchdog with a reload value (ORQ-31).
    WatchdogStart(u32),
    /// Feed the watchdog (every time-base event).
    WatchdogFeed,
    /// Endpoint message copy (task 21.2; DD-09, R42.2): `len` bytes from
    /// `src` to `dst`, both word-aligned and `len` a multiple of 4; the
    /// cores have checked the Partition's buffer against its RAM interval
    /// and the Kernel's slot against the Endpoint storage.
    Copy(u32, u32, u32),
    /// Debug trace (feature `trace` only): tag, value.
    Trace(u8, u32),
}

/// The Kernel's view of what it has written to the hardware: the ghost
/// state of `KernelArch`. `pending` and `enabled` record the Kernel's own
/// pends and masks; what the NVIC then takes is the Hardware_Model's
/// business (`hw_model::nvic_selects`).
pub struct HwModel {
    pub basepri: int,
    pub pending: Set<int>,
    pub enabled: Set<int>,
    pub priority: Map<int, int>,
    pub compare: Option<int>,
    /// The Partition whose view is loaded, `None` for the Kernel map.
    pub view: Option<int>,
    /// The floating-point access last requested (`Action::FpuAccess`). A
    /// flag of this model only: the hardware operation writes no register
    /// (`hw::fpu_set_access`), and CPACR grants the coprocessors to every
    /// Job (audit of 2026-12-20, low).
    pub fpu_access: bool,
    pub primask: bool,
    /// Whether an action has cleared PRIMASK since this model was created
    /// (one model per entry point; 2026-11-22, R40.6). Only
    /// `Action::PrimaskClear` sets it and nothing resets it, so an entry
    /// that leaves it as it was applied no such action at any point, not
    /// only none on balance.
    pub primask_cleared: bool,
    pub prigroup_all_preempt: bool,
    pub nonbasethrdena: bool,
    pub disdefwbuf: bool,
    pub fpu_eager: bool,
    pub kernel_exceptions_level0: bool,
    pub mpu_enabled: bool,
    pub timebase_running: bool,
    pub dwt_enabled: bool,
    pub watchdog_running: bool,
    /// Fed since this model was created (one model per entry point).
    pub watchdog_fed: bool,
    /// The first word of every message copied into the Endpoint storage
    /// (A-P2, Verification_Plan 5.15): word address to word. The storage is
    /// Kernel-owned (R16.1), so `copy_in` is its only writer.
    pub store: Map<int, int>,
    /// The words of the SRAM the Endpoint message copy reads and writes
    /// (2026-11-21): word address to word, as the two word leaves of
    /// `Cm4Hw` (`ram_read`, `ram_write`) see it during one Kernel entry.
    /// No action changes it; the copy is its only writer in the Kernel.
    pub mem: Map<int, int>,
    /// Every EasyDMA transfer the Kernel has programmed, in order (R17.2;
    /// 2026-11-16): the pointer register, the buffer, the count register
    /// and the length of each `Action::DmaProgram`. No other action adds
    /// to it, so a request that leaves it as it was wrote no pointer and
    /// no count register.
    pub dma: Seq<(int, int, int, int)>,
    /// Every register the Kernel has written for a Partition through the
    /// EasyDMA register-write service, in order (R17.3; 2026-11-16): the
    /// register's address and the value of each `Action::DmaWrite`.
    pub dma_writes: Seq<(int, int)>,
    /// R17.6 (2026-12-03, the audit's finding: the stop of a Partition's
    /// EasyDMA transfers had no statement, the three actions were no-ops
    /// of the model): every shortcut clear, every stop request and every
    /// re-initialization of a Partition's image the Kernel has applied, in
    /// order, as (`stop_shorts`, register), (`stop_request`, register) or
    /// (`stop_reinit`, Partition).
    pub stops: Seq<(int, int)>,
}

/// The kinds of `HwModel::stops`.
pub open spec fn stop_shorts() -> int { 0 }
pub open spec fn stop_request() -> int { 1 }
pub open spec fn stop_reinit() -> int { 2 }

/// The model's step for one action.
pub open spec fn step(h: HwModel, a: Action) -> HwModel {
    match a {
        Action::SetBasepri(v) => HwModel { basepri: v as int, ..h },
        Action::Pend(n) => HwModel { pending: h.pending.insert(n as int), ..h },
        Action::Enable(n) => HwModel { enabled: h.enabled.insert(n as int), ..h },
        Action::Disable(n) => HwModel { enabled: h.enabled.remove(n as int), ..h },
        Action::SetPriority(n, p) => HwModel { priority: h.priority.insert(n as int, p as int), ..h },
        Action::ArmCompare(at) => HwModel { compare: Some(at as int), ..h },
        Action::RearmCompare(at) => HwModel { compare: Some(at as int), ..h },
        Action::CancelCompare => HwModel { compare: None, ..h },
        Action::TimebaseAck => h,
        Action::TimebaseInit => HwModel { timebase_running: true, ..h },
        Action::DwtEnable => HwModel { dwt_enabled: true, ..h },
        Action::LoadView(p, _) => HwModel { view: Some(p as int), ..h },
        Action::FpuAccess(b) => HwModel { fpu_access: b, ..h },
        Action::WriteFrame(_, _) => h,
        Action::PrimaskSet => HwModel { primask: true, ..h },
        Action::PrimaskClear => HwModel { primask: false, primask_cleared: true, ..h },
        Action::PrigroupAllPreempt => HwModel { prigroup_all_preempt: true, ..h },
        Action::Nonbasethrdena(b) => HwModel { nonbasethrdena: b, ..h },
        Action::Disdefwbuf(b) => HwModel { disdefwbuf: b, ..h },
        Action::FpuEager(_) => HwModel { fpu_eager: true, ..h },
        Action::KernelExceptionPriorities => HwModel { kernel_exceptions_level0: true, ..h },
        Action::MpuEnableBackground => HwModel { mpu_enabled: true, ..h },
        Action::ClearFaultStatus => h,
        Action::ClearPending(n) => HwModel { pending: h.pending.remove(n as int), ..h },
        Action::DmaProgram(ptr_reg, ptr, cnt_reg, len) => HwModel { dma: h.dma.push((ptr_reg as int, ptr as int, cnt_reg as int, len as int)), ..h },
        Action::DmaStop(reg) => HwModel { stops: h.stops.push((stop_request(), reg as int)), ..h },
        Action::DmaListOff(_) => h,
        Action::DmaShortsOff(reg) => HwModel { stops: h.stops.push((stop_shorts(), reg as int)), ..h },
        Action::DmaWrite(reg, value) => HwModel { dma_writes: h.dma_writes.push((reg as int, value as int)), ..h },
        Action::PpiDisableAll => h,
        Action::ReinitPartition(p) => HwModel { stops: h.stops.push((stop_reinit(), p as int)), ..h },
        Action::Copy(_, _, _) => h,
        Action::WatchdogStart(_) => HwModel { watchdog_running: true, ..h },
        Action::WatchdogFeed => HwModel { watchdog_fed: true, ..h },
        Action::Trace(_, _) => h,
    }
}

/// The hardware as Kernel_Arch drives it.
pub trait KernelArch: Sized {
    /// The ghost model of what has been written.
    spec fn hw(&self) -> HwModel;
    /// Ghost: a pending SVCall was dropped, and a stacking fault discarded,
    /// since this value was created (one per Kernel entry). Kept apart from
    /// `HwModel`: no action changes them.
    spec fn svc_dropped(&self) -> bool;
    spec fn stacking_discarded(&self) -> bool;
    /// Performs one action; the model takes the corresponding step.
    fn apply(&mut self, a: Action)
        ensures final(self).hw() == step(old(self).hw(), a),
            final(self).svc_dropped() == old(self).svc_dropped(),
            final(self).stacking_discarded() == old(self).stacking_discarded();
    /// Audit finding 4: drops a pending SVCall (SHCSR.SVCALLPENDED), which
    /// can only be that of a Job a Kernel entry other than the SVC handler
    /// has just ended.
    fn svc_clear_pending(&mut self)
        ensures final(self).hw() == old(self).hw(), final(self).svc_dropped(),
            final(self).stacking_discarded() == old(self).stacking_discarded();
    /// Audit finding 9; audit of 2026-12-22, H3: discards the faults left
    /// pending behind an entry that ended the Job that raised them (a
    /// pending UsageFault, MemManage and BusFault, and the fault status).
    fn stacking_fault_discard(&mut self)
        ensures final(self).hw() == old(self).hw(), final(self).stacking_discarded(),
            final(self).svc_dropped() == old(self).svc_dropped();
    /// The copy of a message into the Endpoint storage (`len` bytes from the
    /// Partition's `src` to the slot `dst`), returning the first word now
    /// at `dst`: the model records it as the slot's label (A-P2).
    /// Since 2026-11-21 the model also says what the copy does to the
    /// memory (`copied`): nothing outside the destination range, and, for
    /// word-aligned disjoint ranges that do not wrap (`copy_ok`), every
    /// word of the destination is the source's word.
    fn copy_in(&mut self, dst: u32, src: u32, len: u32) -> (first: u32)
        ensures final(self).hw() == (HwModel { store: old(self).hw().store.insert(dst as int, first as int), mem: final(self).hw().mem, ..old(self).hw() }),
            first as int == final(self).hw().mem[dst as int],
            copied(old(self).hw().mem, final(self).hw().mem, dst as int, src as int, len as int);
    /// The copy of a message out of the Endpoint storage (`len` bytes from
    /// the slot `src` to the Partition's `dst`), returning the first word at
    /// `src`, which is the recorded label: the storage is written by
    /// `copy_in` alone (R16.1, Kernel-owned).
    fn copy_out(&mut self, dst: u32, src: u32, len: u32) -> (first: u32)
        ensures
            final(self).hw() == (HwModel { mem: final(self).hw().mem, ..old(self).hw() }),
            old(self).hw().store.contains_key(src as int) ==> first as int == old(self).hw().store[src as int],
            first as int == old(self).hw().mem[src as int],
            copied(old(self).hw().mem, final(self).hw().mem, dst as int, src as int, len as int);
    /// Ghost (2026-11-26): `t` is a value the time base's reading
    /// returned. Uninterpreted for the hardware: it says of a value only
    /// that `now` returned it, so that what a core does with a reading can
    /// be stated (`svc_abi::now_served`).
    spec fn clock_reading(&self, t: u64) -> bool;
    /// The 64-bit time base (DD-05, HW-12).
    fn now(&self) -> (t: u64)
        ensures self.clock_reading(t);
    /// Ghost (the audit's low finding 22, 2026-12-05): `c` is a value the
    /// cycle counter's reading returned. Uninterpreted for the hardware,
    /// as `clock_reading`: it says of a value only that `cycles` returned
    /// it, so that what `charge_point` charges can be stated.
    spec fn cycle_reading(&self, c: u32) -> bool;
    /// DWT CYCCNT (HW-13).
    fn cycles(&self) -> (c: u32)
        ensures self.cycle_reading(c);
    /// The boot checks of R12.1 as a bit set of failures (0 when all pass).
    fn boot_checks(&self, expect: &BootExpect) -> u32;
    /// Boot information for the log: `BOOT_INFO_DEBUGGER`, `BOOT_INFO_WATCHDOG_RESET`.
    fn boot_info(&self) -> u32;
}

/// The one reading of the interrupt controller's pending bits the Kernel
/// makes, apart from `KernelArch` (2026-12-16, `hold_core`).
pub trait PendRead: KernelArch {
    /// Ghost: `p` is what the controller's pending bit of exception `n` read.
    spec fn pend_reading(&self, n: u16, p: bool) -> bool;
    /// What counts as a reading of the time base is the hardware's, not
    /// one value's of this type.
    proof fn lemma_clock_reading(&self, other: &Self, t: u64)
        ensures self.clock_reading(t) == other.clock_reading(t);
    /// Whether the interrupt of exception number `n` is pending (HW-05).
    fn pending(&self, n: u16) -> (p: bool)
        ensures self.pend_reading(n, p);
}

/// The Endpoint table of a `Tables` as a specification: uninterpreted, the
/// generated constants (A-P2, Verification_Plan 5.15).
pub uninterp spec fn spec_endpoint_of<T: ?Sized>(t: &T, i: int) -> EndpointCfg;
/// The EasyDMA channel table as a specification (as `spec_endpoint_of`).
pub uninterp spec fn spec_dma_of<T: ?Sized>(t: &T, i: int) -> DmaCfg;
pub uninterp spec fn spec_dma_count_of<T: ?Sized>(t: &T) -> int;
/// The Endpoint storage base of a `Tables` as a specification.
pub uninterp spec fn spec_storage_base_of<T: ?Sized>(t: &T) -> int;
/// The Endpoint storage's length in bytes, and the number of Endpoints.
pub uninterp spec fn spec_storage_len_of<T: ?Sized>(t: &T) -> int;
pub uninterp spec fn spec_endpoint_count_of<T: ?Sized>(t: &T) -> int;
/// The Release_Signal table as a specification (as `spec_endpoint_of`;
/// 2026-11-21, for `raise_core`'s acceptance rule).
pub uninterp spec fn spec_signal_of<T: ?Sized>(t: &T, i: int) -> SignalCfg;
pub uninterp spec fn spec_signal_count_of<T: ?Sized>(t: &T) -> int;
/// The stack region `[bottom, top)` of Partition `p` of a `Tables`, as a specification.
pub uninterp spec fn spec_stack_bottom_of<T: ?Sized>(t: &T, p: int) -> int;
pub uninterp spec fn spec_stack_top_of<T: ?Sized>(t: &T, p: int) -> int;

/// The vector tables of a `Tables` as specifications (the generated
/// constants): the binding of an exception number, a Task's dispatch vector,
/// a Sporadic_Task's intake vector, and the number of interrupt lines.
pub uninterp spec fn spec_binding_of<T: ?Sized>(t: &T, n: int) -> Binding;
pub uninterp spec fn spec_dispatch_vector_of<T: ?Sized>(t: &T, task: int) -> int;
pub uninterp spec fn spec_intake_vector_of<T: ?Sized>(t: &T, task: int) -> Option<u16>;
pub uninterp spec fn spec_irq_count_of<T: ?Sized>(t: &T) -> int;

/// The vector tables agree for Task `t`: its dispatch vector is bound to its
/// dispatch, and its intake vector, when it has one, to its intake.
pub open spec fn vectors_of_ok<T: Tables>(tables: &T, t: int) -> bool {
    &&& spec_binding_of(tables, spec_dispatch_vector_of(tables, t)) == Binding::Dispatch(t as u8)
    &&& match spec_intake_vector_of(tables, t) {
        Some(v) => match spec_binding_of(tables, v as int) {
            Binding::Intake { task, partition: _ } => task as int == t,
            _ => false,
        },
        None => true,
    }
}

/// The vector tables agree for every Task (checked at boot, `vectors_ok`):
/// so no two Tasks share a vector, and no intake vector is a dispatch vector
/// (until 2026-11-13 a Generator fact, A12 and A13 of the Verification_Plan).
pub open spec fn tables_wf<T: Tables>(tables: &T, nt: int) -> bool {
    forall|t: int| 0 <= t < nt ==> #[trigger] vectors_of_ok(tables, t)
}

/// What the generated system crate provides (the `System` trait of
/// `arch`, adapted by `arch::cm4`).
pub trait Tables {
    fn binding(&self, n: u16) -> (b: Binding)
        ensures b == spec_binding_of(self, n as int);
    fn dispatch_vector(&self, t: u8) -> (v: u16)
        ensures v as int == spec_dispatch_vector_of(self, t as int);
    fn intake_vector(&self, t: u8) -> (v: Option<u16>)
        ensures v == spec_intake_vector_of(self, t as int);
    fn stack_top(&self, p: u8) -> (a: u32)
        ensures a as int == spec_stack_top_of(self, p as int);
    fn stack_bottom(&self, p: u8) -> (a: u32)
        ensures a as int == spec_stack_bottom_of(self, p as int);
    /// The address of Task `t`'s Job wrapper.
    fn task_entry_address(&self, t: u8) -> u32;
    fn irq_count(&self) -> (n: u16)
        ensures n as int == spec_irq_count_of(self);
    fn config_checksum(&self) -> u32;
    fn layout_checksum(&self) -> u32;
    fn timer_vector(&self) -> u16;
    fn priority_bits(&self) -> u8;
    /// What the boot checks compare the hardware against (R12.1).
    fn boot_expect(&self) -> BootExpect;
    /// FPDSCR.FZ for every Job's floating-point context (erratum 839676).
    fn fp_flush_to_zero(&self) -> bool;
    /// Time-base ticks per second (R21.2), for the watchdog reload.
    fn tick_hz(&self) -> u64;
    /// The EasyDMA channels (DD-08).
    fn dma_count(&self) -> (n: usize)
        ensures n as int == spec_dma_count_of(self);
    fn dma(&self, i: usize) -> (c: DmaCfg)
        ensures c == spec_dma_of(self, i as int);
    /// The Endpoints (task 21.2) and their Kernel-owned storage (base, bytes).
    fn endpoint_count(&self) -> (n: usize)
        ensures n as int == spec_endpoint_count_of(self);
    /// The table as a specification (the generated crate's constants, a
    /// pure function of the index; trusted, as every `Tables` method).
    fn endpoint(&self, i: usize) -> (c: EndpointCfg)
        ensures c == spec_endpoint_of(self, i as int);
    fn endpoint_storage(&self) -> (r: (u32, u32))
        ensures r.0 as int == spec_storage_base_of(self), r.1 as int == spec_storage_len_of(self);
    /// The Release_Signals (R10.5).
    fn signal_count(&self) -> (n: usize)
        ensures n as int == spec_signal_count_of(self);
    fn signal(&self, i: usize) -> (c: SignalCfg)
        ensures c == spec_signal_of(self, i as int);
}

// ------------------------------------------------ the Cortex-M4F hardware

/// `t` is a reading of the Target's time base: the extension of some
/// counter reading by some state of the wrap count (`drivers::Clock`).
/// Defined since 2026-12-06, on the user's word (it was uninterpreted, a
/// name for "a value `hw::timebase_now` returned", and `Cm4Hw::now` was
/// trusted for it). `clock_reads` is itself uninterpreted, so this says of
/// a value that it is an extension and nothing of which; the rule of the
/// extension is `TimeExt::extend`'s (plan.rs).
pub open spec fn timebase_reading(t: u64) -> bool {
    exists|m: int, low: u32| t == #[trigger] super::drivers::clock_reads(m, low)
}

/// `c` is a reading of the Target's cycle counter: the word of DWT CYCCNT
/// in some state of the register file. Defined since 2026-12-06, on the
/// user's word (it was uninterpreted, and `Cm4Hw::cycles` was trusted for
/// it). Every value is the word of some state, so this holds of every
/// `c`: it names where the value came from and bounds nothing, as before.
pub open spec fn dwt_reading(c: u32) -> bool {
    exists|s: super::drivers::RegState| c == #[trigger] s.mem[super::drivers::addr::DWT_CYCCNT]
}

/// `p` is a reading of the pending bit of exception `n` in some state of the
/// register file (as `dwt_reading`: it names where the value came from).
pub open spec fn pending_reading(n: u16, p: bool) -> bool {
    exists|s: super::drivers::RegState| p == #[trigger] super::drivers::line_reading(s, n)
}

/// The Cortex-M4F registers behind `KernelArch`. The ghost `model` is the
/// state the Kernel has written since this value was created (one value
/// per entry point); the five trusted functions below are the whole
/// register-facing surface of the planning code.
pub struct Cm4Hw {
    pub model: Ghost<HwModel>,
    pub dropped: Ghost<bool>,
    pub discarded: Ghost<bool>,
}

impl Cm4Hw {
    pub fn new() -> Cm4Hw {
        Cm4Hw { model: Ghost(arbitrary()), dropped: Ghost(false), discarded: Ghost(false) }
    }
}

impl PendRead for Cm4Hw {
    open spec fn pend_reading(&self, n: u16, p: bool) -> bool {
        pending_reading(n, p)
    }

    proof fn lemma_clock_reading(&self, other: &Self, t: u64) {
    }

    /// The register driver `drivers::nvic_is_pending` on `Mmio`.
    #[inline(always)]
    fn pending(&self, n: u16) -> (p: bool) {
        let mut r = super::drivers::Mmio::new();
        let ghost s = r.model@;
        let p = super::drivers::nvic_is_pending(&mut r, n);
        assert(p == super::drivers::line_reading(s, n));
        p
    }
}

impl KernelArch for Cm4Hw {
    open spec fn svc_dropped(&self) -> bool {
        self.dropped@
    }

    open spec fn stacking_discarded(&self) -> bool {
        self.discarded@
    }

    /// The register driver `drivers::svc_clear_pending` on `Mmio` (Kani
    /// `svc_clear_pending_clears_only_the_pending_bit`). Not trusted since
    /// 2026-12-06: the body is checked, and the driver's own contract says
    /// what is written. The `HwModel` has no word for SHCSR, so the
    /// statement here is as before: the model is unchanged and the ghost
    /// mark is set.
    fn svc_clear_pending(&mut self) {
        super::drivers::svc_clear_pending(&mut super::drivers::Mmio::new());
        proof {
            self.dropped@ = true;
        }
    }

    /// The register driver `drivers::stacking_fault_discard` on `Mmio`;
    /// inlined as it was before it was a driver. Not trusted since
    /// 2026-12-06, as `svc_clear_pending`.
    #[inline(always)]
    fn stacking_fault_discard(&mut self) {
        super::drivers::stacking_fault_discard(&mut super::drivers::Mmio::new());
        proof {
            self.discarded@ = true;
        }
    }

    open spec fn hw(&self) -> HwModel {
        self.model@
    }

    /// Trusted (docs/proof_assumptions.toml): each action is exactly one
    /// register-access function of the Kernel_Unsafe_Module, whose own
    /// justification identifier names its Kani harness or review. Since
    /// 2026-11-27 the choice of the function is `apply::apply_on`, which
    /// Lean reads (`proofs/aeneas/lean/Sched/ApplyHw.lean`: the contract
    /// above, for BASEPRI, PRIMASK and the interrupt lines, of that
    /// function on the register model); the contract stays trusted here.
    #[verifier::external_body]
    fn apply(&mut self, a: Action) {
        super::apply::apply_on(&mut super::drivers::Mmio::new(), &mut super::apply::Target, a)
    }

    /// Proven since 2026-11-21 (it was trusted whole): the copy
    /// (`Cm4Hw::copy_words`), one read of the word now at `dst`, and the
    /// label record.
    fn copy_in(&mut self, dst: u32, src: u32, len: u32) -> (first: u32) {
        self.copy_words(dst, src, len);
        let first = self.ram_read(dst);
        proof {
            self.model@ = HwModel { store: self.model@.store.insert(dst as int, first as int), ..self.model@ };
        }
        first
    }

    /// Proven since 2026-11-21 (it was trusted whole): one read of the
    /// stored word, the recorded label (`read_label`), then the copy.
    fn copy_out(&mut self, dst: u32, src: u32, len: u32) -> (first: u32) {
        let first = self.read_label(src);
        self.copy_words(dst, src, len);
        first
    }

    open spec fn clock_reading(&self, t: u64) -> bool {
        timebase_reading(t)
    }

    /// The extended TIMER counter (DD-05). Not trusted since 2026-12-06:
    /// the body is the board's reading (`timer0::now` on the nRF52840, as
    /// `unsafe_module::hw::timebase_now` is; on the QEMU board the
    /// free-running down-counter's distance from its reload, as that
    /// board's `timebase::now`), on `Mmio` and `Clock`.
    #[cfg(not(feature = "board-qemu-mps2"))]
    fn now(&self) -> (t: u64) {
        let mut r = super::drivers::Mmio::new();
        let mut e = super::drivers::Clock::new();
        let ghost m = e.model@;
        let ghost low = r.model@.mem[(super::drivers::addr::NRF_TIMER0 + super::drivers::timer0::CC1) as u32];
        let t = super::drivers::timer0::now(&mut r, &mut e);
        assert(t == super::drivers::clock_reads(m, low));
        t
    }

    #[cfg(feature = "board-qemu-mps2")]
    fn now(&self) -> (t: u64) {
        let mut r = super::drivers::Mmio::new();
        let mut e = super::drivers::Clock::new();
        let ghost m = e.model@;
        // CMSDK TIMER0's VALUE (0x4000_0004), a down-counter from 0xFFFF_FFFF.
        let v = super::drivers::Regs::read(&mut r, 0x4000_0004);
        let low = 0xFFFF_FFFFu32 - v;
        let t = super::drivers::Extend::extend(&mut e, low);
        assert(t == super::drivers::clock_reads(m, low));
        t
    }

    open spec fn cycle_reading(&self, c: u32) -> bool {
        dwt_reading(c)
    }

    /// DWT CYCCNT (HW-13). Not trusted since 2026-12-06: one read of the
    /// register on `Mmio`, as `unsafe_module::hw::dwt_cyccnt` is.
    fn cycles(&self) -> (c: u32) {
        let mut r = super::drivers::Mmio::new();
        let ghost s = r.model@;
        let c = super::drivers::Regs::read(&mut r, super::drivers::addr::DWT_CYCCNT);
        assert(c == s.mem[super::drivers::addr::DWT_CYCCNT]);
        c
    }

    /// Trusted: the hardware boot checks of R12.1.
    #[verifier::external_body]
    fn boot_checks(&self, expect: &BootExpect) -> u32 {
        super::unsafe_module::hw::boot_checks(expect)
    }

    /// Trusted: the debug state and the reset reason (ORQ-30, ORQ-31).
    #[verifier::external_body]
    fn boot_info(&self) -> u32 {
        super::unsafe_module::hw::boot_info()
    }
}

// ---------------------------------------------------------- the cores

/// Trace tags (`Action::Trace`).
pub const TR_BOOT: u8 = 1;
pub const TR_INVALID: u8 = 2;
pub const TR_BOOTFAIL: u8 = 3;
pub const TR_BOOTED: u8 = 4;
pub const TR_START: u8 = 5;
pub const TR_IRQ: u8 = 6;
pub const TR_DISPATCH: u8 = 7;
pub const TR_TICK: u8 = 8;
pub const TR_SVC: u8 = 9;
pub const TR_EPILOGUE: u8 = 10;
pub const TR_FAULT: u8 = 11;
pub const TR_ARM: u8 = 12;
/// A dispatch vector taken at another dispatch stub's entry instruction and deferred (5.8a; 2026-11-06).
pub const TR_WINDOW: u8 = 17;
/// The deferral of 5.8a is in every build but the `defer-nofix` witness
/// (HIL only), which shows the open window faulting as the unfixed Kernel did.
#[cfg(not(feature = "defer-nofix"))]
pub const WINDOW_DEFER: bool = true;
#[cfg(feature = "defer-nofix")]
pub const WINDOW_DEFER: bool = false;

/// A1: the model's BASEPRI is the Hardware_Model's value for the Kernel
/// state (DD-01, HW-03).
pub open spec fn basepri_matches<K: KernelOps, A: KernelArch>(k: &K, hw: &A) -> bool {
    hw.hw().basepri == hw_model::basepri_for(k.top_level(), k.ceiling_level())
}

/// A1 of a Kernel state and a Hardware_Model state (`basepri_matches`
/// without the `KernelArch` value around the model).
pub open spec fn a1_holds<K: KernelOps>(k: &K, h: HwModel) -> bool {
    h.basepri == hw_model::basepri_for(k.top_level(), k.ceiling_level())
}

/// What every entry of the Kernel does to A1 (2026-11-21): unless it takes
/// the Target to the safe state, an entry that finds BASEPRI at the value
/// the Kernel's state calls for leaves it at the value the state it leaves
/// calls for. Each core the shells call ensures it of its own call
/// (`start_core`, `irq_entry_core`, `timer_core`, `svc_check_core`,
/// `svc_core`, `epilogue_core`, `fault_core`), so the run theorem below is
/// about those contracts and nothing weaker.
pub open spec fn a1_step<K: KernelOps>(k0: &K, h0: HwModel, k1: &K, h1: HwModel, safe: bool) -> bool {
    !safe && a1_holds(k0, h0) ==> a1_holds(k1, h1)
}

/// One Kernel entry of a run: the Kernel state and the model at the call
/// of its core and at the core's return, and whether it ended in the safe
/// state.
pub ghost struct EntryStep<K> {
    pub k0: K,
    pub h0: HwModel,
    pub k1: K,
    pub h1: HwModel,
    pub safe: bool,
}

/// A run of Kernel entries from the start of the system: every entry is a
/// call of a core (`a1_step`), the first is `start_core`'s (it establishes
/// A1 unless it ends in the safe state), between two entries neither the
/// Kernel's state nor BASEPRI changes, and no entry follows one that ended
/// in the safe state.
///
/// The second and third of these are the trust base of the composition and
/// are not proven here: the cores run one at a time (each with PRIMASK
/// held or, the supervisor call's, at the Kernel level, where no
/// configurable exception is taken: `theorem_svc_not_preempted`; and an
/// entry preempted in a stub's window has not called its core yet:
/// `stub_model::theorem_nested_irq`); what executes between two cores
/// is a Job, unprivileged, which can write neither the Kernel's memory
/// (R16.1, the MPU views) nor BASEPRI (HW-03), a shell of `arch/cm4/mod.rs`
/// (safe Rust that calls its core once), or a stub, none of whose
/// instructions writes BASEPRI (`stub_model::lemma_stubs_keep_basepri`,
/// over the model the static check holds to the assembly); the register
/// keeps its value across an exception entry and return (Armv7-M B1.5);
/// and the safe state does not return.
pub open spec fn a1_run<K: KernelOps>(es: Seq<EntryStep<K>>) -> bool {
    &&& es.len() > 0
    &&& !es[0].safe ==> a1_holds(&es[0].k1, es[0].h1)
    &&& forall|i: int| 0 <= i < es.len() ==> a1_step(&(#[trigger] es[i]).k0, es[i].h0, &es[i].k1, es[i].h1, es[i].safe)
    &&& forall|i: int| 0 < i < es.len() ==> (#[trigger] es[i]).k0 == es[i - 1].k1 && es[i].h0.basepri == es[i - 1].h1.basepri
    &&& forall|i: int| 0 <= i < es.len() - 1 ==> !(#[trigger] es[i]).safe
}

/// **A1 across entries (R7; 2026-11-21).** In a run of Kernel entries from
/// the start of the system, BASEPRI is the value the Kernel's state calls
/// for at the return of every entry that does not end in the safe state,
/// and so at the call of every entry after the first: whatever executes
/// between two entries, a Job included, executes under the mask of the
/// Kernel state the entry before it left.
pub proof fn theorem_a1_run<K: KernelOps>(es: Seq<EntryStep<K>>)
    requires a1_run(es),
    ensures
        forall|i: int| 0 <= i < es.len() && !(#[trigger] es[i]).safe ==> a1_holds(&es[i].k1, es[i].h1),
        forall|i: int| 0 < i < es.len() ==> a1_holds(&(#[trigger] es[i]).k0, es[i].h0),
{
    assert forall|i: int| 0 <= i < es.len() implies (!(#[trigger] es[i]).safe ==> a1_holds(&es[i].k1, es[i].h1))
        && (0 < i ==> a1_holds(&es[i].k0, es[i].h0)) by {
        lemma_a1_run_upto(es, i);
    }
}

proof fn lemma_a1_run_upto<K: KernelOps>(es: Seq<EntryStep<K>>, i: int)
    requires a1_run(es), 0 <= i < es.len(),
    ensures
        !es[i].safe ==> a1_holds(&es[i].k1, es[i].h1),
        0 < i ==> a1_holds(&es[i].k0, es[i].h0),
    decreases i,
{
    if i > 0 {
        lemma_a1_run_upto(es, i - 1);
        assert(!es[i - 1].safe);
        assert(es[i].k0 == es[i - 1].k1 && es[i].h0.basepri == es[i - 1].h1.basepri);
        assert(a1_holds(&es[i].k0, es[i].h0));
        assert(a1_step(&es[i].k0, es[i].h0, &es[i].k1, es[i].h1, es[i].safe));
    }
}

/// What every entry of the Kernel does to the two statements about the
/// timer slots (2026-11-25): an entry that finds no Budget event armed
/// with a dispatch pending (`spec_dispatch_guard`, the quieted state of
/// `Kernel::lemma_guard_quieted`) leaves none, and an entry that finds
/// every armed deadline slot owned by a Task with a Release pending or a
/// Job in progress (`spec_deadline_owned`) leaves them so. Each core the
/// shells call ensures it of its own call, as for `a1_step`.
pub open spec fn slots_step<K: KernelOps>(k0: &K, k1: &K) -> bool {
    &&& k0.spec_dispatch_guard() ==> k1.spec_dispatch_guard()
    &&& k0.spec_deadline_owned() ==> k1.spec_deadline_owned()
}

/// A run of Kernel entries from the start of the system, for the slots'
/// statements: the first entry is `start_core`'s, called on the state
/// `boot_core` left (which has the deadline slots' statement) and
/// returning a quieted state; every entry is a call of a core
/// (`slots_step`); and between two entries the Kernel's state does not
/// change. The last is the trust base `a1_run` names (the cores run one at
/// a time, and nothing between them writes the Kernel's memory). An entry
/// that ends in the safe state needs no exception here: both statements
/// are stated of the safe state too (the deadline slots' holds there
/// vacuously).
pub open spec fn entries_run<K: KernelOps>(es: Seq<EntryStep<K>>) -> bool {
    &&& es.len() > 0
    &&& es[0].k0.spec_deadline_owned()
    &&& es[0].k1.spec_dispatch_guard()
    &&& forall|i: int| 0 <= i < es.len() ==> slots_step(&(#[trigger] es[i]).k0, &es[i].k1)
    &&& forall|i: int| 0 < i < es.len() ==> (#[trigger] es[i]).k0 == es[i - 1].k1
}

/// **Every entry leaves the Kernel quieted, with its deadline slots owned
/// (2026-11-25; in Lean `Sched/Quiet.lean` and `Sched/Deadline.lean`'s
/// `kreachs_di`).** In a run of Kernel entries from the start of the
/// system, the state at the return of every entry, and so the state every
/// later entry finds, has no Budget event armed with a dispatch pending,
/// and every timer slot armed with the deadline kind is the deadline slot
/// of a Task with a Release pending or a Job in progress (outside the safe
/// state).
pub proof fn theorem_entries_run<K: KernelOps>(es: Seq<EntryStep<K>>)
    requires entries_run(es),
    ensures
        forall|i: int| 0 <= i < es.len() ==> (#[trigger] es[i]).k1.spec_dispatch_guard() && es[i].k1.spec_deadline_owned(),
        forall|i: int| 0 < i < es.len() ==> (#[trigger] es[i]).k0.spec_dispatch_guard() && es[i].k0.spec_deadline_owned(),
{
    assert forall|i: int| 0 <= i < es.len() implies (#[trigger] es[i]).k1.spec_dispatch_guard() && es[i].k1.spec_deadline_owned()
        && (0 < i ==> es[i].k0.spec_dispatch_guard() && es[i].k0.spec_deadline_owned()) by {
        lemma_entries_run_upto(es, i);
    }
}

proof fn lemma_entries_run_upto<K: KernelOps>(es: Seq<EntryStep<K>>, i: int)
    requires entries_run(es), 0 <= i < es.len(),
    ensures
        es[i].k1.spec_dispatch_guard(), es[i].k1.spec_deadline_owned(),
        0 < i ==> es[i].k0.spec_dispatch_guard() && es[i].k0.spec_deadline_owned(),
    decreases i,
{
    assert(slots_step(&es[i].k0, &es[i].k1));
    if i > 0 {
        lemma_entries_run_upto(es, i - 1);
        assert(es[i].k0 == es[i - 1].k1);
    }
}

/// The boot flags `boot_core` establishes (A3 and DD-02, DD-04, DD-07, DD-12).
///
/// Audit of 2026-12-22 (M6): until 2026-12-30 the list had the time base,
/// which the boot started. The start shell starts it now, after a boot
/// that passed and immediately before Releases are enabled
/// (`start_shell`, which states that it runs); the boot starts none,
/// whether it passes or fails (`boot_core`, `boot_shell`).
pub open spec fn booted(h: HwModel) -> bool {
    &&& h.prigroup_all_preempt
    &&& !h.nonbasethrdena
    &&& h.disdefwbuf
    &&& h.fpu_eager
    &&& h.kernel_exceptions_level0
    &&& h.mpu_enabled
    &&& h.dwt_enabled
    &&& h.watchdog_running
}

/// The cycles from the charge point `last` to the reading `c` of the
/// 32-bit cycle counter, which wraps (HW-13): the count is exact while
/// fewer than 2^32 cycles pass between two charge points.
pub open spec fn spec_charged(c: u32, last: u32) -> int {
    if c >= last { c - last } else { c + 0x1_0000_0000 - last }
}

/// `spec_charged` is the true count when fewer than 2^32 cycles passed
/// (2026-12-05): a counter that read `last` and has since counted `e`
/// cycles, `e` below 2^32, reads `c`, and `spec_charged(c, last)` is `e`.
pub proof fn lemma_charged_exact(last: u32, c: u32, e: int)
    requires 0 <= e < 0x1_0000_0000, c as int == (last as int + e) % 0x1_0000_0000,
    ensures spec_charged(c, last) == e,
{
}

/// The premise of `lemma_charged_exact` in the Kernel's own numbers
/// (2026-12-05), as `plan::lemma_housekeeping_within_a_period` for the
/// time base: every timer entry is a charge point (`timer_core`) and the
/// housekeeping slot recurs every `HOUSEKEEPING_PERIOD` ticks, which are
/// `CYCLES_PER_TICK` cycles each, so a charge point that follows the one
/// before by that period and any service latency up to 4,280,000,000
/// cycles (66.8 s at 64 MHz) is fewer than 2^32 cycles after it. Checked
/// for the tick length of the configuration Verus is run on. That a timer
/// entry does run within that latency is the rig's evidence, not this
/// lemma's.
pub proof fn lemma_housekeeping_within_the_cycle_counter(latency: int)
    requires 0 <= latency <= 4_280_000_000,
    ensures HOUSEKEEPING_PERIOD as int * crate::logic::kernel::CYCLES_PER_TICK as int + latency < 0x1_0000_0000,
{
}

/// Cycles consumed by the executing context since the last switch
/// (HW-13), updating the switch point.
///
/// The audit's low finding 22 (2026-12-05): the function's value. One
/// reading of the cycle counter is taken; what is returned is the count
/// from the charge point before to that reading, and the reading is the
/// charge point after. So two calls in a row charge two stretches that
/// meet at one reading and share no cycle. With fewer than 2^32 cycles
/// between two charge points the count is the true one
/// (`lemma_charged_exact`), which holds while a timer entry runs within
/// 66.8 s of the housekeeping period
/// (`lemma_housekeeping_within_the_cycle_counter`). That the cores pass
/// the value on to the Budget account of the right context is not stated
/// here.
fn charge_point<A: KernelArch>(hw: &A, state: &mut ArchState) -> (elapsed: u32)
    ensures
        exists|c: u32| #[trigger] hw.cycle_reading(c)
            && elapsed as int == spec_charged(c, old(state).last_switch)
            && final(state).last_switch == c,
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        super::plan::arch_frame(*final(state), *old(state)),
{
    let now = hw.cycles();
    let elapsed = now.wrapping_sub(state.last_switch);
    state.last_switch = now;
    elapsed
}

/// The first step of every Kernel entry but the start (2026-12-03): the
/// time base is read and the reading handed to the Kernel
/// (`KernelOps::observe`), before the entry's core runs. The interrupt
/// entry's shell calls it for every vector, the time base's own included
/// (`irq_entry_shell`; `timer_core` then reads the time base a second
/// time for `timer_event`), so a time-base entry makes two readings. (The
/// text said "but the time base's own" until 2026-12-22; audit of
/// 2026-12-20.)
///
/// The Budget event of a Job is armed at the Kernel's reading plus the
/// Job's remaining Budget (`Kernel::arm_budget`). A dispatch, a Job's end,
/// a fault response that resumes a preempted Job and `settle` all arm it,
/// and none of them read the time: the reading was that of the last
/// intake or time-base entry, so the event came early by the time since
/// then (the audit of 2026-12-03 reproduced 30 ticks after a 30-tick
/// preemption). Early only: the Job was charged what it used, and the
/// early event cost one more timer entry inside the Job.
///
/// Nothing else of the Kernel or of the hardware changes.
pub fn observe_core<K: KernelOps, A: KernelArch>(k: &mut K, hw: &A)
    requires old(k).inv(),
    ensures final(k).inv(), final(k).spec_observed(old(k)),
        // The Kernel's reading is brought up to a value the time base
        // returned in this entry (or to the end of the Operating_Duration).
        exists|t: u64| #[trigger] hw.clock_reading(t) && (final(k).spec_reading() >= t || final(k).spec_reading() == final(k).spec_duration()),
{
    let now = hw.now();
    k.observe(now);
}

/// Arms the time-base compare for `at`, never closer than
/// `MIN_COMPARE_DISTANCE` ticks (HW-12, `compare_target`). The time base
/// counts from instant 0 and the operating duration is below 2^62 (R9.5),
/// so the guard is never taken on the Target; it keeps the call total.
fn arm_compare<A: KernelArch>(hw: &mut A, at: u64)
    ensures final(hw).hw().basepri == old(hw).hw().basepri,
        final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        final(hw).hw().pending == old(hw).hw().pending, final(hw).hw().enabled == old(hw).hw().enabled,
        final(hw).hw().compare.is_some(),
        final(hw).hw().stops == old(hw).hw().stops,
{
    let now = hw.now();
    let target = if now <= MAX_INSTANT { compare_target(now, at) } else { at };
    hw.apply(Action::ArmCompare(target));
}

/// Cancels the compare armed or pended and arms it for `at` (2026-11-15,
/// after `KernelOps::settle` disarmed a Budget event). An instant already
/// reached is passed as it is, and the driver pends the time base at once;
/// a later one is kept `MIN_COMPARE_DISTANCE` ticks away as in `arm_compare`.
fn rearm_compare<A: KernelArch>(hw: &mut A, at: u64)
    ensures final(hw).hw().basepri == old(hw).hw().basepri,
        final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        final(hw).hw().pending == old(hw).hw().pending, final(hw).hw().enabled == old(hw).hw().enabled,
        final(hw).hw().compare.is_some(),
        final(hw).hw().stops == old(hw).hw().stops,
        // Only the compare changes (2026-12-16).
        final(hw).hw() == (HwModel { compare: final(hw).hw().compare, ..old(hw).hw() }),
        final(hw).svc_dropped() == old(hw).svc_dropped(),
        final(hw).stacking_discarded() == old(hw).stacking_discarded(),
{
    let now = hw.now();
    let target = if at <= now || now > MAX_INSTANT { at } else { compare_target(now, at) };
    hw.apply(Action::RearmCompare(target));
}

/// Whether a Task's dispatch vector is pending that the controller takes
/// before the executing Job goes on: its Priority is above the level
/// BASEPRI masks (`basepri_now`). Its Task's Release may have been dropped
/// by a response since the vector was pended; the stub then dispatches
/// nothing, and its entry still comes first.
#[inline(always)]
fn dispatch_waiting<K: KernelOps, A: PendRead, T: Tables>(k: &K, hw: &A, tables: &T) -> (w: bool)
    requires k.inv(), tables_wf(tables, k.task_count_spec()),
{
    let masked = k.basepri_now();
    let n = k.task_count();
    let mut waiting = false;
    let mut t: usize = 0;
    while t < n
        invariant k.inv(), tables_wf(tables, k.task_count_spec()), n <= 255, t <= n, n as int == k.task_count_spec(),
        decreases n - t,
    {
        if !waiting && hw.pending(tables.dispatch_vector(t as u8)) {
            let level = k.job_info(t as u8).priority;
            if level >= 1 && (masked == 0 || encode_level(level) < masked) {
                waiting = true;
            }
        }
        t += 1;
    }
    waiting
}

/// The last step of every Kernel entry that returns (2026-12-16), after the
/// entry's core: **no Budget event has a timer entry of its own ahead of a
/// dispatch vector that is taken first.**
///
/// The time base's interrupt is above every dispatch vector. `settle`
/// disarms the executing Job's Budget event while a dispatch is pending,
/// but a vector whose Task's Release was dropped after it was pended is
/// still taken, with no Task selected: a Budget event that came due then
/// was served in a timer entry of its own before it, and after an event
/// that found no Overrun, or the end of a Job, another could follow. The
/// analysis has one Budget event for a dropped Release.
///
/// While such a vector waits (`dispatch_waiting`), or this entry was nested
/// in the entry window of a dispatch stub (`nested`: that stub's core comes
/// first), the compare is armed for the earliest of the other events. The
/// Budget event stays armed in the Kernel's state, at its instant: an entry
/// of another event serves it when it is due. No Job executes until the
/// waiting vector's own entry has ended, which comes here again and, having
/// dispatched nothing (`rearm`), arms the compare for every event; every
/// other entry that returns to a Job has done so in its core
/// (`apply_core`, `dispatch_job_core`).
///
/// Only the compare changes. One copy for its five callers, to keep the Kernel small.
#[inline(never)]
pub fn hold_core<K: BudgetNext, A: PendRead, T: Tables>(k: &K, hw: &mut A, tables: &T, nested: bool, rearm: bool)
    requires k.inv(), tables_wf(tables, k.task_count_spec()),
    ensures final(hw).hw() == (HwModel { compare: final(hw).hw().compare, ..old(hw).hw() }),
        final(hw).svc_dropped() == old(hw).svc_dropped(),
        final(hw).stacking_discarded() == old(hw).stacking_discarded(),
{
    if nested || dispatch_waiting(k, hw, tables) {
        match k.budget_next() {
            Some((_, Some(at))) => rearm_compare(hw, at),
            Some((_, None)) => hw.apply(Action::CancelCompare),
            None => {}
        }
    } else if rearm {
        match k.next_compare() {
            Some(at) => rearm_compare(hw, at),
            None => {}
        }
    }
}

/// Applies the Kernel's hardware-facing state after a transition: BASEPRI
/// from the executing Job's level and the System_Ceiling (A1), the compare
/// of the next timed event, the pending bit of the selected Job's vector
/// (A4: only the selection of `KernelOps::select`), the intake source
/// masks, and the Partition requests. Returns whether the Kernel is in the
/// safe state; the shell then enters `System::safe_state`.
#[verifier::rlimit(40)]
// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
#[verifier::spinoff_prover]
pub fn apply_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState) -> (safe: bool)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()),
    ensures
        // R17.6 (2026-12-03): what the entry applies to stop transfers and
        // re-initialize images is, Partition after Partition, the stop of
        // every channel of a Partition whose stop mark was taken, followed
        // by its re-initialization when that mark was taken: a Partition's
        // image is never re-initialized before its transfers are stopped
        // in the same entry.
        // (`n`: the Partitions the entry went through, the Kernel's count.)
        exists|stopped: Seq<bool>, reinit: Seq<bool>, n: int|
            final(hw).hw().stops == old(hw).hw().stops + #[trigger] reinit_segs(tables, stopped, reinit, n),
        // Audit of 2026-12-22 (M4): and those marks are the Kernel's. The
        // entry goes through every Partition of the configuration; what it
        // applies for each is by the two marks the Kernel's state held for
        // it when the entry's core ended (`stop_marks`, `reinit_marks`),
        // and afterwards no Partition has a mark left. The clause above is
        // true of an entry that goes through no Partition.
        final(hw).hw().stops == old(hw).hw().stops
            + reinit_segs(tables, stop_marks(old(k)), reinit_marks(old(k)), old(k).partition_count_spec()),
        forall|p: int| 0 <= p < old(k).partition_count_spec()
            ==> !#[trigger] final(k).spec_stop_mark(p) && !final(k).spec_reinit_mark(p),
        final(k).partition_count_spec() == old(k).partition_count_spec(),
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).task_count_spec() == old(k).task_count_spec(),
        // A4 and A13 (`vectors_applied`).
        vectors_applied(old(k), tables, old(hw).hw(), final(hw).hw()),
        // A4, exactly (2026-11-26): the selected Task's vector is pended and
        // no other, and the selection is not changed.
        selection_pended(final(k), tables, old(hw).hw(), final(hw).hw()),
        forall|t: int| #[trigger] final(k).spec_selected(t) == old(k).spec_selected(t),
        final(k).inv(),
        final(k).top_level() == old(k).top_level(),
        final(k).ceiling_level() == old(k).ceiling_level(),
        !safe ==> basepri_matches(final(k), final(hw)),
        safe ==> final(hw).hw().basepri == 0,
        final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        // The Kernel's stack, the level records and the owed unwind are untouched.
        final(k).spec_depth() == old(k).spec_depth(),
        forall|i: int| 0 <= i < old(k).spec_depth() ==> final(k).spec_stack(i) == old(k).spec_stack(i),
        final(k).spec_prio() == old(k).spec_prio(), final(k).spec_part() == old(k).spec_part(),
        super::plan::arch_frame(*final(state), *old(state)),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        // 2026-12-29 (R18.2): and the executing Job's is armed when no Task is admitted.
        final(k).spec_budget_covered(),
        // The entry reports the safe state exactly when the Kernel is in
        // it, and does not itself enter or leave it.
        safe == final(k).spec_safe(), final(k).spec_safe() == old(k).spec_safe(),
{
    // 2026-11-15 (Verification_Plan 7.3): the selection, with the
    // executing Job's Budget event disarmed when a dispatch is pended.
    let (sel, quieted) = k.settle();
    hw.apply(Action::SetBasepri(k.basepri_now()));
    if quieted {
        // A compare for the disarmed Budget event may be armed or already
        // pended: it is cancelled, and the compare armed for the earliest
        // event that is left. An event already due pends the time base at
        // once (it is served before the dispatch, in an entry of its own
        // source).
        match k.next_compare() {
            Some(at) => rearm_compare(hw, at),
            None => hw.apply(Action::CancelCompare),
        }
    } else {
        match k.next_compare() {
            Some(at) => arm_compare(hw, at),
            None => {}
        }
    }
    let ghost h0 = hw.hw();
    let ghost dv: int = match sel {
        Some(t) => spec_dispatch_vector_of(tables, t as int),
        None => -1,
    };
    match sel {
        Some(t) => {
            hw.apply(Action::Pend(tables.dispatch_vector(t)));
            proof {
                assert(spec_dispatch_vector_of(tables, t as int) == spec_dispatch_vector_of(tables, t as int));
                assert(eligible_vector(k, tables, spec_dispatch_vector_of(tables, t as int)));
            }
        }
        None => {}
    }
    let ghost h1 = hw.hw();
    let ghost k1 = *k;
    proof {
        // `k1` is the Kernel state `settle` left: `old(k)` but for a Budget slot.
        assert forall|v: int| #[trigger] h1.pending.contains(v) && !old(hw).hw().pending.contains(v)
            implies eligible_vector(&k1, tables, v) by {}
    }
    let n = k.task_count();
    let mut t: usize = 0;
    while t < n
        invariant
            state.last_switch == old(state).last_switch,
            k.inv(), *k == k1, n <= 255, t <= n, n as int == k1.task_count_spec(),
            tables_wf(tables, k1.task_count_spec()),
            hw.hw().basepri == h1.basepri, hw.hw().view == h1.view, hw.hw().primask == h1.primask && hw.hw().primask_cleared == h1.primask_cleared && hw.hw().timebase_running == h1.timebase_running && hw.hw().watchdog_fed == h1.watchdog_fed && hw.hw().kernel_exceptions_level0 == h1.kernel_exceptions_level0 && hw.hw().prigroup_all_preempt == h1.prigroup_all_preempt,
            forall|v: int| #[trigger] hw.hw().pending.contains(v) ==> h1.pending.contains(v),
            hw.hw().stops == old(hw).hw().stops,
            forall|u: int| 0 <= u < t ==> #[trigger] intake_done(&k1, tables, hw.hw(), u),
            sel.is_some() ==> (sel.unwrap() as int) < k1.task_count_spec() && dv == spec_dispatch_vector_of(tables, sel.unwrap() as int)
                && hw.hw().pending.contains(dv),
        decreases n - t,
    {
        let ghost hb = hw.hw();
        proof {
            // The vector touched in this round is no earlier Task's.
            assert(vectors_of_ok(tables, t as int));
            // Nor the selected Task's dispatch vector, which stays pended.
            if sel.is_some() {
                assert(vectors_of_ok(tables, sel.unwrap() as int));
            }
            assert forall|u: int| 0 <= u < t implies spec_intake_vector_of(tables, u) != spec_intake_vector_of(tables, t as int)
                || spec_intake_vector_of(tables, t as int) is None by {
                assert(vectors_of_ok(tables, u));
            }
        }
        match tables.intake_vector(t as u8) {
            Some(v) => {
                let partition = k.job_info(t as u8).partition;
                if k.source_masked(t as u8) || k.partition_stopped(partition) {
                    // DD-06: masked for the rest of the MIT window; R14.5: a
                    // stopped Partition's sources stay disabled.
                    hw.apply(Action::Disable(v));
                } else {
                    // Events that arrived while masked belong to the window
                    // and are dropped (R19.1); a level still asserted pends
                    // again at once.
                    hw.apply(Action::ClearPending(v));
                    hw.apply(Action::Enable(v));
                }
            }
            None => {}
        }
        proof {
            assert forall|u: int| 0 <= u < t + 1 implies #[trigger] intake_done(&k1, tables, hw.hw(), u) by {
                if u < t {
                    assert(intake_done(&k1, tables, hb, u));
                }
            }
        }
        t += 1;
    }
    let ghost h2 = hw.hw();
    let np = k.partition_count();
    let mut p: usize = 0;
    let ghost mut stopped: Seq<bool> = Seq::empty();
    let ghost mut reinit: Seq<bool> = Seq::empty();
    assert(h2.stops + reinit_segs(tables, stopped, reinit, 0) =~= h2.stops);
    proof {
        k.lemma_partition_count(old(k));
    }
    while p < np
        invariant
            p <= np, stopped.len() == p, reinit.len() == p,
            // Audit of 2026-12-22 (M4): the marks taken so far are the ones
            // the Kernel held, none is left behind, and those ahead are
            // as they were.
            np as int == k1.partition_count_spec(),
            forall|q: int| 0 <= q < p ==> stopped[q] == #[trigger] k1.spec_stop_mark(q),
            forall|q: int| 0 <= q < p ==> reinit[q] == #[trigger] k1.spec_reinit_mark(q),
            forall|q: int| 0 <= q < p ==> !#[trigger] k.spec_stop_mark(q),
            forall|q: int| 0 <= q < p ==> !#[trigger] k.spec_reinit_mark(q),
            forall|q: int| p <= q ==> #[trigger] k.spec_stop_mark(q) == k1.spec_stop_mark(q),
            forall|q: int| p <= q ==> #[trigger] k.spec_reinit_mark(q) == k1.spec_reinit_mark(q),
            hw.hw().stops == h2.stops + reinit_segs(tables, stopped, reinit, p as int),
            state.last_switch == old(state).last_switch,
            k.inv(), np <= 255, old(k).spec_deadline_owned() ==> k.spec_deadline_owned(),
            k.top_level() == k1.top_level(), k.ceiling_level() == k1.ceiling_level(),
            k.spec_depth() == k1.spec_depth(),
            forall|i: int| 0 <= i < k1.spec_depth() ==> k.spec_stack(i) == k1.spec_stack(i),
            k.spec_prio() == k1.spec_prio(), k.spec_part() == k1.spec_part(),
            k.task_count_spec() == k1.task_count_spec(),
            k.spec_dispatch_guard(),
            k.spec_budget_covered(),
            k.spec_safe() == k1.spec_safe(),
            forall|t: int| #[trigger] k.spec_selected(t) == k1.spec_selected(t),
            super::plan::arch_frame(*state, *old(state)),
            fifos_kept(*old(state), *state),
            floors_kept(*old(state), *state),
            hw.hw().pending == h2.pending, hw.hw().enabled == h2.enabled,
            hw.hw().basepri == h1.basepri, hw.hw().view == h1.view, hw.hw().primask == h1.primask && hw.hw().primask_cleared == h1.primask_cleared && hw.hw().timebase_running == h1.timebase_running && hw.hw().watchdog_fed == h1.watchdog_fed && hw.hw().kernel_exceptions_level0 == h1.kernel_exceptions_level0 && hw.hw().prigroup_all_preempt == h1.prigroup_all_preempt,
        decreases np - p,
    {
        // R17.6: a stopped or restarted Partition's EasyDMA transfers are
        // stopped before its memory is re-initialized (DD-08); then the
        // image (R14.5: every static of the Partition back to its initial
        // value; task 7.5 found the request acknowledged and nothing done,
        // so that a restarted Partition kept its state).
        let ghost hp = hw.hw();
        let ghost (stopped0, reinit0) = (stopped, reinit);
        let ghost kp = *k;
        let b = k.take_stop_dma(p as u8);
        let ghost kq = *k;
        if b {
            dma_stop_partition(hw, tables, p as u8);
            // R14.10 (tasks 21.2 and 21.4): the Partition's Endpoint roles
            // are re-initialized with it, on a stop as on a restart (the
            // DMA stop marks both): both channels of each of its Endpoints
            // are emptied and the other Partition's role is told (R42.3).
            let ghost s_r = *state;
            endpoint_reinit(tables, state, p as u8);
            proof {
                lemma_fifos_kept_trans(*old(state), s_r, *state);
            }
        }
        let b1 = k.take_reinit(p as u8);
        if b1 {
            hw.apply(Action::ReinitPartition(p as u8));
        }
        proof {
            stopped = stopped0.push(b);
            reinit = reinit0.push(b1);
            // Audit of 2026-12-22 (M4): the two marks taken are the ones
            // the Kernel held for this Partition.
            assert(b == kp.spec_stop_mark(p as int) && kp.spec_stop_mark(p as int) == k1.spec_stop_mark(p as int));
            assert(b1 == kq.spec_reinit_mark(p as int) && kq.spec_reinit_mark(p as int) == kp.spec_reinit_mark(p as int)
                && kp.spec_reinit_mark(p as int) == k1.spec_reinit_mark(p as int));
            assert forall|q: int| 0 <= q < p + 1 implies stopped[q] == #[trigger] k1.spec_stop_mark(q) by {
                if q < p {
                    assert(stopped[q] == stopped0[q]);
                }
            }
            assert forall|q: int| 0 <= q < p + 1 implies reinit[q] == #[trigger] k1.spec_reinit_mark(q) by {
                if q < p {
                    assert(reinit[q] == reinit0[q]);
                }
            }
            assert forall|q: int| 0 <= q < p + 1 implies !#[trigger] k.spec_stop_mark(q) by {
                assert(k.spec_stop_mark(q) == kq.spec_stop_mark(q));
                if q < p {
                    assert(kq.spec_stop_mark(q) == kp.spec_stop_mark(q));
                }
            }
            assert forall|q: int| 0 <= q < p + 1 implies !#[trigger] k.spec_reinit_mark(q) by {
                if q < p {
                    assert(k.spec_reinit_mark(q) == kq.spec_reinit_mark(q));
                    assert(kq.spec_reinit_mark(q) == kp.spec_reinit_mark(q));
                }
            }
            assert forall|q: int| p + 1 <= q implies #[trigger] k.spec_stop_mark(q) == k1.spec_stop_mark(q) by {
                assert(k.spec_stop_mark(q) == kq.spec_stop_mark(q) && kq.spec_stop_mark(q) == kp.spec_stop_mark(q));
            }
            assert forall|q: int| p + 1 <= q implies #[trigger] k.spec_reinit_mark(q) == k1.spec_reinit_mark(q) by {
                assert(k.spec_reinit_mark(q) == kq.spec_reinit_mark(q) && kq.spec_reinit_mark(q) == kp.spec_reinit_mark(q));
            }
            lemma_segs_prefix(tables, stopped0, reinit0, stopped, reinit, p as int);
            assert(hw.hw().stops =~= hp.stops + reinit_seg(tables, p as int, b, b1));
            assert((h2.stops + reinit_segs(tables, stopped0, reinit0, p as int)) + reinit_seg(tables, p as int, b, b1)
                =~= h2.stops + reinit_segs(tables, stopped, reinit, p as int + 1));
        }
        p += 1;
    }
    let safe = k.safe_state();
    if safe {
        hw.apply(Action::SetBasepri(0));
    }
    proof {
        assert(h2.stops == old(hw).hw().stops);
        assert(hw.hw().stops == old(hw).hw().stops + reinit_segs(tables, stopped, reinit, np as int));
        // Audit of 2026-12-22 (M4).
        k.lemma_partition_count(old(k));
        k1.lemma_partition_count(old(k));
        assert forall|q: int| #![auto] 0 <= q < np implies stopped[q] == stop_marks(old(k))[q] && reinit[q] == reinit_marks(old(k))[q] by {
            assert(stopped[q] == k1.spec_stop_mark(q));
            assert(reinit[q] == k1.spec_reinit_mark(q));
            assert(k1.spec_stop_mark(q) == old(k).spec_stop_mark(q) && k1.spec_reinit_mark(q) == old(k).spec_reinit_mark(q));
        }
        assert(stopped =~= stop_marks(old(k)));
        assert(reinit =~= reinit_marks(old(k)));
        assert(hw.hw().pending == h2.pending && hw.hw().enabled == h2.enabled);
        assert forall|u: int| 0 <= u < k1.task_count_spec() implies #[trigger] intake_done(&k1, tables, hw.hw(), u) by {
            assert(intake_done(&k1, tables, h2, u));
        }
        assert forall|v: int| #[trigger] hw.hw().pending.contains(v) && !old(hw).hw().pending.contains(v)
            implies eligible_vector(old(k), tables, v) by {
            assert(h2.pending.contains(v));
            assert(h1.pending.contains(v));
            assert(eligible_vector(&k1, tables, v));
            let u = choose|u: int| 0 <= u < k1.task_count_spec() && k1.task_eligible(u) && v == #[trigger] spec_dispatch_vector_of(tables, u);
            assert(k1.task_eligible(u) == old(k).task_eligible(u));
        }
        assert forall|u: int| 0 <= u < old(k).task_count_spec() implies #[trigger] intake_done(old(k), tables, hw.hw(), u) by {
            assert(intake_done(&k1, tables, hw.hw(), u));
            assert(k1.spec_source_masked(u) == old(k).spec_source_masked(u));
            assert(k1.spec_partition_stopped(k1.spec_part()[u]) == old(k).spec_partition_stopped(k1.spec_part()[u]));
        }
        reveal(vectors_applied);
        // A4, exactly: what was pended is the selection's vector, still pended.
        assert forall|v: int| #[trigger] hw.hw().pending.contains(v) && !old(hw).hw().pending.contains(v)
            implies selected_vector(k, tables, v) by {
            assert(h2.pending.contains(v));
            assert(h1.pending.contains(v));
            assert(v == dv && sel.is_some());
            assert(k.spec_selected(sel.unwrap() as int));
        }
        assert forall|u: int| k.spec_selected(u) implies hw.hw().pending.contains(#[trigger] spec_dispatch_vector_of(tables, u)) by {
            assert(old(k).spec_selected(u));
            assert(sel.is_some());
            old(k).lemma_selected(sel.unwrap() as int, u);
            assert(h2.pending.contains(dv));
        }
        reveal(selection_pended);
    }
    safe
}

/// The boot check of the vector tables (`tables_wf`).
fn vectors_ok<K: KernelOps, T: Tables>(k: &K, tables: &T) -> (ok: bool)
    requires k.inv(),
    ensures ok ==> tables_wf(tables, k.task_count_spec()),
{
    let n = k.task_count();
    let mut t: usize = 0;
    while t < n
        invariant
            t <= n, n as int == k.task_count_spec(), n <= 255,
            forall|u: int| 0 <= u < t ==> #[trigger] vectors_of_ok(tables, u),
        decreases n - t,
    {
        match tables.binding(tables.dispatch_vector(t as u8)) {
            Binding::Dispatch(u) => {
                if u as usize != t {
                    return false;
                }
            }
            _ => {
                return false;
            }
        }
        match tables.intake_vector(t as u8) {
            Some(v) => match tables.binding(v) {
                Binding::Intake { task, partition: _ } => {
                    if task as usize != t {
                        return false;
                    }
                }
                _ => {
                    return false;
                }
            },
            None => {}
        }
        t += 1;
    }
    true
}

/// A3: what boot programs for exception number `v`: a dispatch vector at
/// the level of its Task's Priority, an intake or Kernel line at the Kernel
/// level, each enabled; an unbound line disabled (R19.5).
pub open spec fn boot_vector_ok<K: KernelOps, T: Tables>(k: &K, tables: &T, h: HwModel, v: int) -> bool {
    match spec_binding_of(tables, v) {
        Binding::Dispatch(t) => h.priority.contains_key(v) && h.priority[v] == hw_model::encode_level(k.spec_prio()[t as int])
            && h.enabled.contains(v),
        Binding::Unbound => !h.enabled.contains(v),
        _ => h.priority.contains_key(v) && h.priority[v] == hw_model::encode_level(0) && h.enabled.contains(v),
    }
}

/// A13: after a Kernel transition the intake vector of Task `u` is enabled
/// exactly when its source is not masked and its Partition not stopped.
pub open spec fn intake_done<K: KernelOps, T: Tables>(k: &K, tables: &T, h: HwModel, u: int) -> bool {
    match spec_intake_vector_of(tables, u) {
        Some(v) => h.enabled.contains(v as int) <==> !(k.spec_source_masked(u) || k.spec_partition_stopped(k.spec_part()[u])),
        None => true,
    }
}

/// What `apply_core` does to the vectors after a Kernel transition, from the
/// Kernel state `k` and the hardware state `h0` at its entry. A4: a vector
/// it pends is the dispatch vector of a Task the Kernel found eligible, and
/// nothing else is pended. A13: every intake vector is enabled exactly when
/// its source is unmasked and its Partition not stopped. Opaque: the cores
/// carry it as one fact.
#[verifier::opaque]
pub open spec fn vectors_applied<K: KernelOps, T: Tables>(k: &K, tables: &T, h0: HwModel, h: HwModel) -> bool {
    &&& forall|v: int| #[trigger] h.pending.contains(v) && !h0.pending.contains(v) ==> eligible_vector(k, tables, v)
    &&& forall|u: int| 0 <= u < k.task_count_spec() ==> #[trigger] intake_done(k, tables, h, u)
}

/// A4, exactly (2026-11-26): vector `v` is the dispatch vector of the Task
/// the Kernel's state selects (`KernelOps::spec_selected`).
pub open spec fn selected_vector<K: KernelOps, T: Tables>(k: &K, tables: &T, v: int) -> bool {
    exists|u: int| k.spec_selected(u) && v == #[trigger] spec_dispatch_vector_of(tables, u)
}

/// What `apply_core` pends (A4, exactly; 2026-11-26), from the hardware
/// state `h0` at its entry to `h` at its return, `k` the Kernel state it
/// returns (whose selection is the one of the state it was called on): a
/// vector pending in `h` and not in `h0` is the dispatch vector of the
/// selected Task, and that Task's vector is pending in `h`. So with no
/// Task selected nothing is pended, and with one selected its vector is
/// pended and no other. Opaque: the cores carry it as one fact.
#[verifier::opaque]
pub open spec fn selection_pended<K: KernelOps, T: Tables>(k: &K, tables: &T, h0: HwModel, h: HwModel) -> bool {
    &&& forall|v: int| #[trigger] h.pending.contains(v) && !h0.pending.contains(v) ==> selected_vector(k, tables, v)
    &&& forall|u: int| k.spec_selected(u) ==> h.pending.contains(#[trigger] spec_dispatch_vector_of(tables, u))
}

/// What a Kernel entry pends (A4 at the entries; 2026-11-26), from the
/// hardware state `h0` its core was called with to `h1` at its return, `k1`
/// the Kernel state it returns: a vector pending in `h1` and not in `h0` is
/// the dispatch vector of the Task `k1` selects, or one of `others` (empty
/// for every entry but a dispatch vector's own, `irq_others`). Opaque: the
/// cores carry it as one fact, through the three lemmas below.
#[verifier::opaque]
pub open spec fn pends_only<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, h1: HwModel, others: ISet<int>) -> bool {
    forall|v: int| #[trigger] h1.pending.contains(v) && !h0.pending.contains(v) ==> selected_vector(k1, tables, v) || others.contains(v)
}

/// No vector: the `others` of every entry but a dispatch vector's own.
pub open spec fn no_others() -> ISet<int> {
    ISet::new(|v: int| false)
}

/// An entry that pends nothing but vectors of `others`.
pub proof fn lemma_pends_none<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, h1: HwModel, others: ISet<int>)
    requires forall|v: int| #[trigger] h1.pending.contains(v) ==> h0.pending.contains(v) || others.contains(v),
    ensures pends_only(k1, tables, h0, h1, others),
{
    reveal(pends_only);
}

/// An entry whose one `apply_core` ran from `ha` to `hb` and left the
/// Kernel state `k1`, and that pends nothing else but vectors of `others`.
pub proof fn lemma_pends_applied<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, ha: HwModel, hb: HwModel, h1: HwModel, others: ISet<int>)
    requires
        selection_pended(k1, tables, ha, hb),
        forall|v: int| #[trigger] ha.pending.contains(v) ==> h0.pending.contains(v) || others.contains(v),
        forall|v: int| #[trigger] h1.pending.contains(v) ==> hb.pending.contains(v) || others.contains(v),
    ensures pends_only(k1, tables, h0, h1, others),
{
    reveal(pends_only);
    reveal(selection_pended);
}

/// `lemma_pends_applied` for an entry that pends nothing itself.
pub proof fn lemma_pends_applied_only<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, ha: HwModel, hb: HwModel, h1: HwModel)
    requires selection_pended(k1, tables, ha, hb), ha.pending == h0.pending, h1.pending == hb.pending,
    ensures pends_only(k1, tables, h0, h1, no_others()),
{
    lemma_pends_applied(k1, tables, h0, ha, hb, h1, no_others());
}

/// An entry that leaves the pending set as it found it.
pub proof fn lemma_pends_same<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, h1: HwModel)
    requires h1.pending == h0.pending,
    ensures pends_only(k1, tables, h0, h1, no_others()),
{
    lemma_pends_none(k1, tables, h0, h1, no_others());
}

/// `pends_only` of an entry whose last step (`hold_core`) changed no
/// pending bit.
pub proof fn lemma_pends_held<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, h1: HwModel, h2: HwModel, others: ISet<int>)
    requires pends_only(k1, tables, h0, h1, others), h2.pending == h1.pending,
    ensures pends_only(k1, tables, h0, h2, others),
{
    reveal(pends_only);
}

/// `lemma_pends_none` and `lemma_pends_applied` with the pending sets equal, for any `others`.
pub proof fn lemma_pends_kept<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, h1: HwModel, others: ISet<int>)
    requires h1.pending == h0.pending,
    ensures pends_only(k1, tables, h0, h1, others),
{
    lemma_pends_none(k1, tables, h0, h1, others);
}

pub proof fn lemma_pends_applied_kept<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, ha: HwModel, hb: HwModel, h1: HwModel, others: ISet<int>)
    requires selection_pended(k1, tables, ha, hb), ha.pending == h0.pending, h1.pending == hb.pending,
    ensures pends_only(k1, tables, h0, h1, others),
{
    lemma_pends_applied(k1, tables, h0, ha, hb, h1, others);
}

/// The one vector a dispatch vector's entry pends besides the selection's:
/// its own (exception number `n`), pended again by an entry taken from
/// Thread mode (EXC_RETURN bit 3 set) that consumed an owed unwind (5.8a)
/// or reported a stack violation of the preempted Job (R16.5): the vector
/// is taken again from the context the unwind resumes.
pub open spec fn own_vector(n: int, exc_return: u32) -> ISet<int> {
    ISet::new(|v: int| v == n && exc_return & 0x8 != 0)
}

/// Vector `v` was deferred from a dispatch stub's entry instruction (5.8a)
/// and is recorded in `s0`.
pub open spec fn deferred_vector(s0: ArchState, v: int) -> bool {
    exists|i: int| 0 <= i < 8 && s0.deferred[i] != 0 && v == #[trigger] s0.deferred[i] as int
}

/// The vectors `irq_entry_core` pends besides the selection's, and only
/// when taken from Thread mode (EXC_RETURN bit 3 set): its own, when it is
/// a dispatch vector (`own_vector`), and the vectors deferred from a
/// dispatch stub's entry instruction, which it enables and pends again
/// (5.8a). An entry taken from Handler mode pends nothing but the selection.
pub open spec fn irq_others<T: Tables>(tables: &T, s0: ArchState, n: int, exc_return: u32) -> ISet<int> {
    ISet::new(|v: int| exc_return & 0x8 != 0 && ((v == n && spec_binding_of(tables, n) is Dispatch) || deferred_vector(s0, v)))
}

/// An entry that contains another's run from `ha` to `hb` (which pends
/// only the selection and `inner`), and pends nothing else but vectors of
/// `others`.
pub proof fn lemma_pends_within<K: KernelOps, T: Tables>(k1: &K, tables: &T, h0: HwModel, ha: HwModel, hb: HwModel, h1: HwModel, inner: ISet<int>, others: ISet<int>)
    requires
        pends_only(k1, tables, ha, hb, inner),
        forall|v: int| #[trigger] ha.pending.contains(v) ==> h0.pending.contains(v) || others.contains(v),
        forall|v: int| #[trigger] h1.pending.contains(v) ==> hb.pending.contains(v) || others.contains(v),
        forall|v: int| #[trigger] inner.contains(v) ==> others.contains(v),
    ensures pends_only(k1, tables, h0, h1, others),
{
    reveal(pends_only);
}

/// A4: vector `v` is the dispatch vector of a Task the Kernel finds eligible.
pub open spec fn eligible_vector<K: KernelOps, T: Tables>(k: &K, tables: &T, v: int) -> bool {
    exists|u: int| 0 <= u < k.task_count_spec() && k.task_eligible(u) && v == #[trigger] spec_dispatch_vector_of(tables, u)
}

/// Boot's vector programming (A3): every interrupt line is disabled, then
/// given the priority of its binding and enabled; an unbound line stays
/// disabled (R19.5).
fn boot_vectors<K: KernelOps, A: KernelArch, T: Tables>(k: &K, hw: &mut A, tables: &T, irqs: u16)
    requires k.inv(), irqs <= MAX_IRQS,
    ensures
        forall|v: int| 16 <= v < 16 + irqs ==> #[trigger] boot_vector_ok(k, tables, final(hw).hw(), v),
        final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt, final(hw).hw().nonbasethrdena == old(hw).hw().nonbasethrdena,
        final(hw).hw().disdefwbuf == old(hw).hw().disdefwbuf, final(hw).hw().fpu_eager == old(hw).hw().fpu_eager,
        final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0,
        final(hw).hw().mpu_enabled == old(hw).hw().mpu_enabled, final(hw).hw().timebase_running == old(hw).hw().timebase_running,
        final(hw).hw().dwt_enabled == old(hw).hw().dwt_enabled, final(hw).hw().watchdog_running == old(hw).hw().watchdog_running,
        final(hw).hw().view == old(hw).hw().view, final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared,
{
    let ghost h1 = hw.hw();
    let end: u16 = 16 + irqs;
    let mut n: u16 = 16;
    while n < end
        invariant
            k.inv(), end <= 16 + MAX_IRQS, 16 <= n <= end,
            forall|v: int| 16 <= v < n ==> #[trigger] boot_vector_ok(k, tables, hw.hw(), v),
            hw.hw().prigroup_all_preempt == h1.prigroup_all_preempt, hw.hw().nonbasethrdena == h1.nonbasethrdena,
            hw.hw().disdefwbuf == h1.disdefwbuf, hw.hw().fpu_eager == h1.fpu_eager,
            hw.hw().kernel_exceptions_level0 == h1.kernel_exceptions_level0,
            hw.hw().mpu_enabled == h1.mpu_enabled, hw.hw().timebase_running == h1.timebase_running,
            hw.hw().dwt_enabled == h1.dwt_enabled, hw.hw().watchdog_running == h1.watchdog_running,
            hw.hw().view == h1.view, hw.hw().primask == h1.primask && hw.hw().primask_cleared == h1.primask_cleared,
        decreases end - n,
    {
        let ghost hb = hw.hw();
        hw.apply(Action::Disable(n));
        match tables.binding(n) {
            Binding::Dispatch(t) => {
                let p = k.job_info(t).priority;
                hw.apply(Action::SetPriority(n, encode_level(p)));
                hw.apply(Action::Enable(n));
            }
            Binding::Intake { task: _, partition: _ } => {
                hw.apply(Action::SetPriority(n, encode_level(0)));
                hw.apply(Action::Enable(n));
            }
            Binding::Kernel => {
                hw.apply(Action::SetPriority(n, encode_level(0)));
                hw.apply(Action::Enable(n));
            }
            Binding::Unbound => {}
        }
        proof {
            assert forall|v: int| 16 <= v < n + 1 implies #[trigger] boot_vector_ok(k, tables, hw.hw(), v) by {
                if v < n {
                    assert(boot_vector_ok(k, tables, hb, v));
                }
            }
        }
        n += 1;
    }
}

/// Boot (R12.4: before any Release): validates the tables (R12.1, R12.3)
/// and initializes the Kernel before anything else touches it (A11), then
/// programs priority grouping, the Kernel-level priorities, NONBASETHRDENA,
/// precise BusFaults, eager FP stacking, every vector's priority (A3), the
/// Partition stack floors, the MPU background map, the watchdog, and the
/// DWT. Returns `false` when a check fails (R12.2); the shell then enters
/// the safe state.
///
/// Audit of 2026-12-22 (M6): the time base is not started here (it was
/// until 2026-12-30, as the last step but one). The reset path goes on
/// after this function (the PPI channels' write with the configuration
/// checksum, some 9,800 cycles on the pacemaker by the audit's count), and
/// every offset-0 Task's first Release was late by that stretch, which no
/// measured J_rel had in it. `start_shell` starts the counter immediately
/// before `start_core` enables Releases, so instant 0 and the enabling
/// are one entry apart.
// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
// Raised from the default on 2026-12-03: with the lockup-reset check (one
// more failure bit) the proof no longer fits the default limit.
// Raised again on 2026-12-04 (100 to 200) with the stack floors' clause.
#[verifier::spinoff_prover]
#[verifier::rlimit(200)]
pub fn boot_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState) -> (ok: bool)
    ensures
        // 2026-12-03: the boot leaves the Endpoint channels' index states.
        final(state).fifos == old(state).fifos,
        // 2026-12-04: a boot that passes leaves the Partition stack floors
        // at the tops of their regions and no record of a Job in progress
        // (`floors_at`), for a configuration whose regions are ordered.
        ok && stacks_ordered(tables, final(k).partition_count_spec()) ==> floors_at(tables, *final(state), final(k).partition_count_spec()),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        ok ==> final(k).inv(),
        // The deadline slots' statement starts here (`Kernel::new` arms none).
        ok ==> final(k).spec_deadline_owned(),
        ok ==> booted(final(hw).hw()),
        // Audit of 2026-12-22 (M6): the boot starts no time base, whether
        // it passes or fails.
        final(hw).hw().timebase_running == old(hw).hw().timebase_running,
        // R17.3 (2026-12-03): a boot that passes found every EasyDMA
        // channel's pointer and count register in a read-only window of
        // its Partition.
        ok ==> dma_windows_checked(final(k), tables),
        ok ==> final(state).booted,
        // Boot establishes the invariant of the entry cores: no level
        // record is active, nothing is owed, and no Job is in progress.
        ok ==> arch_inv(final(k), *final(state), 0),
        ok ==> view_matches(*final(state), final(hw)),
        // The vector tables agree (A12, A13), and every vector has its
        // priority and its enable (A3).
        ok ==> tables_wf(tables, final(k).task_count_spec()),
        ok ==> forall|v: int| 16 <= v < 16 + spec_irq_count_of(tables) ==> #[trigger] boot_vector_ok(final(k), tables, final(hw).hw(), v),
        // R12.2, R12.4 (2026-11-16): a boot that fails has enabled no
        // interrupt, pended none, armed no compare and not started the time
        // base: nothing that can cause a Release is live when it returns.
        !ok ==> final(hw).hw().enabled == old(hw).hw().enabled && final(hw).hw().pending == old(hw).hw().pending
            && final(hw).hw().compare == old(hw).hw().compare && final(hw).hw().timebase_running == old(hw).hw().timebase_running,
        // R12.2 (2026-11-21): a boot that fails leaves the Kernel in its
        // safe state (the failed checks' identifiers went to the log with
        // it, `boot_check_failed`), or, when the tables themselves were
        // refused, has not touched the Kernel's state at all: the shell
        // then enters the safe state the tables name without it.
        !ok ==> final(k).spec_safe() || *final(k) == *old(k), final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared,
{
    // The floating-point configuration is the boot's first action
    // (2026-12-03, the audit's two findings on it). LLVM may emit VFP loads
    // and stores for 64-bit data moves in Kernel code, and with the
    // coprocessor disabled one is a UsageFault: until this date the enable
    // came after the validation, the initialization, the checks and every
    // failure return, so nothing excluded such a move on those paths. And
    // the boot checks, which follow, can now read the context-preservation
    // settings back (R12.1, `boot_checks` bit 17).
    hw.apply(Action::FpuEager(tables.fp_flush_to_zero()));
    hw.apply(Action::Trace(TR_BOOT, 0));
    if !k.validate() {
        hw.apply(Action::Trace(TR_INVALID, 0));
        return false;
    }
    // No level record is of a Job in progress and no unwind is owed, whatever
    // the initializer held (the invariant `arch_inv` starts here).
    let mut l: usize = 0;
    while l < 8
        invariant l <= 8, forall|i: int| 0 <= i < l ==> !(#[trigger] state.levels[i]).active,
        decreases 8 - l,
    {
        let mut rec = state.levels[l];
        rec.active = false;
        state.levels[l] = rec;
        l += 1;
    }
    state.pending_unwind = 0;
    state.current_partition = 0xFF;
    state.chain = ghost_seq_empty();
    state.chain_levels = ghost_seq_empty();
    let ghost sb = *state;
    proof {
        lemma_levels_idle(state.levels);
    }
    k.init();
    // The debug state and the reset reason go to the log first (ORQ-30,
    // ORQ-31); a watchdog reset is then treated as a failed check.
    let info = hw.boot_info();
    k.boot_info(info & BOOT_INFO_DEBUGGER != 0, info & BOOT_INFO_WATCHDOG_RESET != 0);
    let expect = tables.boot_expect();
    // DD-08: PPI is Kernel-owned; every channel is cleared before the checks,
    // which read the enable register back (bit 14).
    hw.apply(Action::PpiDisableAll);
    let mut failed = hw.boot_checks(&expect);
    if k.config_checksum() != tables.config_checksum() {
        failed = failed | BOOT_FAIL_CHECKSUM;
    }
    if k.layout_checksum() != tables.layout_checksum() {
        failed = failed | BOOT_FAIL_LAYOUT_CHECKSUM;
    }
    if info & BOOT_INFO_WATCHDOG_RESET != 0 {
        failed = failed | BOOT_FAIL_WATCHDOG_RESET;
    }
    if info & BOOT_INFO_LOCKUP_RESET != 0 {
        failed = failed | BOOT_FAIL_LOCKUP_RESET;
    }
    let ghost k_checked = *k;
    if !dma_windows_ok(k, tables) {
        let ghost before = failed;
        failed = failed | BOOT_FAIL_DMA_WINDOW;
        proof {
            assert(BOOT_FAIL_DMA_WINDOW == 0x8000u32) by (compute_only);
            assert(before | 0x8000u32 != 0) by (bit_vector);
            assert(failed != 0);
        }
    }
    let ghost dma_ok = dma_windows_checked(&k_checked, tables);
    let ghost failed_dma = failed;
    assert(!dma_ok ==> failed_dma != 0);
    let vectors = vectors_ok(k, tables);
    if !vectors {
        let before = failed;
        failed = before | BOOT_FAIL_VECTORS;
        proof {
            assert(before | 0x10000u32 != 0) by (bit_vector);
        }
    }
    let irqs = tables.irq_count();
    if irqs > MAX_IRQS {
        // An interrupt-line count the Kernel_Arch cannot serve (Armv7-M
        // allows 496): a configuration failure like the checks above.
        failed = failed | BOOT_FAIL_IRQ_COUNT;
        hw.apply(Action::Trace(TR_BOOTFAIL, failed));
        k.boot_failed(failed);
        return false;
    }
    if failed != 0 {
        hw.apply(Action::Trace(TR_BOOTFAIL, failed));
        k.boot_failed(failed);
        return false;
    }
    dma_boot(k, hw, tables);
    hw.apply(Action::PrigroupAllPreempt);
    // No Job executes with an exception active (DD-01 as revised), so
    // NONBASETHRDENA stays at its reset value 0 and every exception return
    // to Thread mode is a return to the base level.
    hw.apply(Action::Nonbasethrdena(false));
    hw.apply(Action::Disdefwbuf(true));
    // Applied a second time (the first is the boot's first action): the
    // contracts of the two hardware reads in between (`boot_info`,
    // `boot_checks`) do not say that they leave the configuration, and
    // `booted` is stated of the model after this point.
    hw.apply(Action::FpuEager(tables.fp_flush_to_zero()));
    hw.apply(Action::KernelExceptionPriorities);
    boot_vectors(k, hw, tables, irqs);
    let ghost hl = hw.hw();
    let np = k.partition_count();
    let mut p: usize = 0;
    proof {
        lemma_floors_top_zero(tables, state.floor);
    }
    while p < np && p < MAX_FLOORS
        invariant p <= MAX_FLOORS, super::plan::arch_frame(*state, sb),
            floors_top(tables, state.floor, p as int),
        decreases MAX_FLOORS - p,
    {
        let ghost f0 = state.floor;
        state.floor[p] = tables.stack_top(p as u8);
        let ghost f1 = state.floor;
        proof {
            lemma_floors_top_step(tables, f0, f1, p as int);
        }
        p += 1;
    }
    proof {
        lemma_boot_floors(tables, *state, np as int, p as int);
    }
    let ghost fl = *state;
    hw.apply(Action::MpuEnableBackground);
    // The watchdog starts before the time base (which `start_shell` starts,
    // audit of 2026-12-22, M6), so no window exists in which the handler
    // could stop unwatched (ORQ-31).
    hw.apply(Action::WatchdogStart(watchdog_reload(tables.tick_hz())));
    hw.apply(Action::DwtEnable);
    state.booted = true;
    hw.apply(Action::Trace(TR_BOOTED, 1));
    proof {
        lemma_boot_floors_kept(tables, fl, *state, np as int, k.partition_count_spec());
        k.lemma_stack_rising();
        lemma_fresh(k, *state);
        assert(hw.hw().priority == hl.priority && hw.hw().enabled == hl.enabled && hw.hw().timebase_running == hl.timebase_running);
        assert forall|v: int| 16 <= v < 16 + spec_irq_count_of(tables) implies #[trigger] boot_vector_ok(k, tables, hw.hw(), v) by {
            assert(boot_vector_ok(k, tables, hl, v));
        }
    }
    true
}

/// R17.6: what stopping one EasyDMA channel applies, in order: its
/// shortcuts cleared when it has a shortcut register, then a stop request
/// on each stop register it has.
pub open spec fn stop_one(d: DmaCfg) -> Seq<(int, int)> {
    (if d.shorts != 0 { seq![(stop_shorts(), d.shorts as int)] } else { Seq::empty() })
        + (if d.stops[0] != 0 { seq![(stop_request(), d.stops[0] as int)] } else { Seq::empty() })
        + (if d.stops[1] != 0 { seq![(stop_request(), d.stops[1] as int)] } else { Seq::empty() })
}

/// R17.6: what stopping Partition `p`'s transfers applies over the first
/// `n` channels of the table: `stop_one` of each channel of `p`, in table
/// order, and nothing for a channel of another Partition.
pub open spec fn stop_seq<T: Tables>(tables: &T, p: int, n: int) -> Seq<(int, int)>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        let d = spec_dma_of(tables, n - 1);
        stop_seq(tables, p, n - 1) + (if d.partition as int == p { stop_one(d) } else { Seq::empty() })
    }
}

/// R17.5, R17.6 (2026-12-21; audit of 2026-12-20, M7): what stopping
/// Partition `p`'s transfers programs over the first `n` channels of the
/// table: the address 0 and the length 0 on each channel of `p`, in table
/// order, and nothing on a channel of another Partition. Until this date
/// a stopped channel kept its address and length: a restarted Partition,
/// whose buffers are no longer lent (R14.5), could start the channel
/// again over bytes its Tasks read.
pub open spec fn disarm_seq<T: Tables>(tables: &T, p: int, n: int) -> Seq<(int, int, int, int)>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        let d = spec_dma_of(tables, n - 1);
        disarm_seq(tables, p, n - 1) + (if d.partition as int == p { seq![(d.ptr as int, 0int, d.maxcnt as int, 0int)] } else { Seq::empty() })
    }
}

/// R17.6: what `apply_core` applies for Partition `p`: when its stop mark
/// was taken, the stop of every one of its channels (`stop_seq`); then,
/// when its re-initialization mark was taken, the re-initialization of
/// its image. The stops come first.
pub open spec fn reinit_seg<T: Tables>(tables: &T, p: int, stopped: bool, reinit: bool) -> Seq<(int, int)> {
    (if stopped { stop_seq(tables, p, spec_dma_count_of(tables)) } else { Seq::empty() })
        + (if reinit { seq![(stop_reinit(), p)] } else { Seq::empty() })
}

/// `reinit_seg` of the first `n` Partitions, in order.
pub open spec fn reinit_segs<T: Tables>(tables: &T, stopped: Seq<bool>, reinit: Seq<bool>, n: int) -> Seq<(int, int)>
    decreases n,
{
    if n <= 0 {
        Seq::empty()
    } else {
        reinit_segs(tables, stopped, reinit, n - 1) + reinit_seg(tables, n - 1, stopped[n - 1], reinit[n - 1])
    }
}

/// The stop mark of each Partition of the configuration, in order
/// (audit of 2026-12-22, M4; `KernelOps::spec_stop_mark`).
pub open spec fn stop_marks<K: KernelOps>(k: &K) -> Seq<bool> {
    Seq::new(k.partition_count_spec() as nat, |p: int| k.spec_stop_mark(p))
}

/// The re-initialization mark of each Partition, in order.
pub open spec fn reinit_marks<K: KernelOps>(k: &K) -> Seq<bool> {
    Seq::new(k.partition_count_spec() as nat, |p: int| k.spec_reinit_mark(p))
}

/// `reinit_segs` reads only the first `n` marks.
pub proof fn lemma_segs_prefix<T: Tables>(tables: &T, a: Seq<bool>, b: Seq<bool>, a2: Seq<bool>, b2: Seq<bool>, n: int)
    requires
        0 <= n <= a.len(), n <= b.len(), n <= a2.len(), n <= b2.len(),
        forall|i: int| 0 <= i < n ==> a[i] == a2[i] && b[i] == b2[i],
    ensures reinit_segs(tables, a, b, n) == reinit_segs(tables, a2, b2, n),
    decreases n,
{
    if n > 0 {
        lemma_segs_prefix(tables, a, b, a2, b2, n - 1);
    }
}

/// Stops one EasyDMA channel (R17.6): its shortcuts cleared when it has
/// a shortcut register, then a stop request on each stop register it has
/// (`stop_one`). The body `dma_stop_partition` had inline until
/// 2026-12-21.
#[inline(always)]
#[verifier::spinoff_prover]
#[verifier::rlimit(100)]
fn dma_stop_channel<A: KernelArch>(hw: &mut A, d: &DmaCfg)
    ensures
        final(hw).hw().stops == old(hw).hw().stops + stop_one(*d),
        final(hw).hw().dma == old(hw).hw().dma,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        final(hw).hw().pending == old(hw).hw().pending, final(hw).hw().enabled == old(hw).hw().enabled,
{
    let ghost hi = hw.hw();
    let ghost mut added: Seq<(int, int)> = Seq::empty();
    if d.shorts != 0 {
        hw.apply(Action::DmaShortsOff(d.shorts));
        proof {
            added = added.push((stop_shorts(), d.shorts as int));
        }
    }
    assert(hw.hw().stops =~= hi.stops + added);
    if d.stops[0] != 0 {
        hw.apply(Action::DmaStop(d.stops[0]));
        proof {
            added = added.push((stop_request(), d.stops[0] as int));
        }
    }
    assert(hw.hw().stops =~= hi.stops + added);
    if d.stops[1] != 0 {
        hw.apply(Action::DmaStop(d.stops[1]));
        proof {
            added = added.push((stop_request(), d.stops[1] as int));
        }
    }
    assert(hw.hw().stops =~= hi.stops + added);
    assert(added =~= stop_one(*d));
}

/// Disarms one EasyDMA channel (R17.5; audit of 2026-12-20, M7): its
/// address and length are programmed with 0, so a start task written
/// after the stop moves nothing.
#[inline(always)]
#[verifier::spinoff_prover]
fn dma_clear_channel<A: KernelArch>(hw: &mut A, d: &DmaCfg)
    ensures
        final(hw).hw().stops == old(hw).hw().stops,
        final(hw).hw().dma == old(hw).hw().dma.push((d.ptr as int, 0int, d.maxcnt as int, 0int)),
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        final(hw).hw().pending == old(hw).hw().pending, final(hw).hw().enabled == old(hw).hw().enabled,
{
    hw.apply(Action::DmaProgram(d.ptr, 0, d.maxcnt, 0));
}

/// Triggers the stop tasks of every EasyDMA channel of Partition `p`
/// (R17.6), each peripheral's SHORTS register cleared first: with an
/// END_START shortcut set, the END event the stop raises would start the
/// next transfer (seen on the rig under the traffic scenario of task
/// 19.2: one restart in about ninety left a transfer running after the
/// stop task).
// Checked in a solver instance of its own, as `dma_request_core` below
// (2026-11-16: with the channel table's specification and the model's
// record of programmed transfers in the shared context the loop passed the
// default resource limit; alone it does not).
#[verifier::spinoff_prover]
#[verifier::rlimit(100)]
fn dma_stop_partition<A: KernelArch, T: Tables>(hw: &mut A, tables: &T, p: u8)
    ensures
        // R17.6 (2026-12-03): every channel of the Partition is stopped,
        // and no other.
        final(hw).hw().stops == old(hw).hw().stops + stop_seq(tables, p as int, spec_dma_count_of(tables)),
        // R17.5 (2026-12-21): and every channel of the Partition is
        // disarmed, and no other.
        final(hw).hw().dma == old(hw).hw().dma + disarm_seq(tables, p as int, spec_dma_count_of(tables)),
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        final(hw).hw().pending == old(hw).hw().pending, final(hw).hw().enabled == old(hw).hw().enabled,
{
    let ghost h0 = hw.hw();
    let n = tables.dma_count();
    let mut i: usize = 0;
    while i < n
        invariant hw.hw().basepri == h0.basepri, hw.hw().view == h0.view, hw.hw().primask == h0.primask && hw.hw().primask_cleared == h0.primask_cleared && hw.hw().timebase_running == h0.timebase_running && hw.hw().watchdog_fed == h0.watchdog_fed && hw.hw().kernel_exceptions_level0 == h0.kernel_exceptions_level0 && hw.hw().prigroup_all_preempt == h0.prigroup_all_preempt,
            hw.hw().pending == h0.pending, hw.hw().enabled == h0.enabled,
            i <= n, n as int == spec_dma_count_of(tables),
            hw.hw().stops == h0.stops + stop_seq(tables, p as int, i as int),
            hw.hw().dma == h0.dma + disarm_seq(tables, p as int, i as int),
        decreases n - i,
    {
        let d = tables.dma(i);
        let ghost hi = hw.hw();
        let ghost before = stop_seq(tables, p as int, i as int);
        let ghost dbefore = disarm_seq(tables, p as int, i as int);
        if d.partition == p {
            dma_stop_channel(hw, &d);
            dma_clear_channel(hw, &d);
        }
        proof {
            assert(d == spec_dma_of(tables, i as int));
            let step = if d.partition as int == p as int { stop_one(d) } else { Seq::<(int, int)>::empty() };
            let dstep = if d.partition as int == p as int { seq![(d.ptr as int, 0int, d.maxcnt as int, 0int)] } else { Seq::<(int, int, int, int)>::empty() };
            assert(stop_seq(tables, p as int, i as int + 1) == before + step);
            assert(disarm_seq(tables, p as int, i as int + 1) == dbefore + dstep);
            assert(hw.hw().stops =~= hi.stops + step);
            assert(hw.hw().dma =~= hi.dma + dstep);
            assert((h0.stops + before) + step =~= h0.stops + (before + step));
            assert((h0.dma + dbefore) + dstep =~= h0.dma + (dbefore + dstep));
        }
        i += 1;
    }
    proof {
        assert(h0.stops + stop_seq(tables, p as int, 0) =~= h0.stops);
        assert(h0.dma + disarm_seq(tables, p as int, 0) =~= h0.dma);
    }
}

/// DD-08, R17.3 (audit finding 1, 2026-11-13): every pointer and count
/// register of every EasyDMA channel in Generated_Config lies in a window
/// that its Partition's view maps read-only, so that the registers are
/// reachable from a Job only through `dma_request_core`
/// (`Layout::lemma_ro_window_not_writable`: no view grants unprivileged write
/// access to such an address). A boot check (bit 15), since the channel table
/// is Generated_Config's and the windows are the layout's.
/// R17.3 (2026-12-03, the audit's finding: the check had no statement):
/// every EasyDMA channel of the table has its pointer register, and its
/// count register when it has one, in a read-only window of its own
/// Partition (`ro_window_spec`: no view grants unprivileged write access
/// to the address, `Layout::lemma_ro_window_not_writable`).
#[verifier::opaque]
pub open spec fn dma_windows_checked<K: KernelOps, T: Tables>(k: &K, tables: &T) -> bool {
    forall|i: int| 0 <= i < spec_dma_count_of(tables) ==> dma_window_ok(k, #[trigger] spec_dma_of(tables, i))
}

/// One channel of `dma_windows_checked`.
pub open spec fn dma_window_ok<K: KernelOps>(k: &K, d: DmaCfg) -> bool {
    &&& (d.partition as int) < k.partition_count_spec()
    &&& k.ro_window_spec(d.partition as int, d.ptr as int)
    &&& d.maxcnt != 0 ==> k.ro_window_spec(d.partition as int, d.maxcnt as int)
}

fn dma_windows_ok<K: KernelOps, T: Tables>(k: &K, tables: &T) -> (ok: bool)
    requires k.inv(),
    ensures ok == dma_windows_checked(k, tables),
{
    let n = tables.dma_count();
    let mut i: usize = 0;
    while i < n
        invariant k.inv(), i <= n, n as int == spec_dma_count_of(tables),
            forall|j: int| 0 <= j < i ==> dma_window_ok(k, #[trigger] spec_dma_of(tables, j)),
        decreases n - i,
    {
        let d = tables.dma(i);
        if !k.in_ro_window(d.partition, d.ptr) {
            proof {
                reveal(dma_windows_checked);
                assert(!dma_window_ok(k, spec_dma_of(tables, i as int)));
            }
            return false;
        }
        if d.maxcnt != 0 && !k.in_ro_window(d.partition, d.maxcnt) {
            proof {
                reveal(dma_windows_checked);
                assert(!dma_window_ok(k, spec_dma_of(tables, i as int)));
            }
            return false;
        }
        i += 1;
    }
    proof {
        reveal(dma_windows_checked);
    }
    true
}

/// Clears every EasyDMA list-mode register at boot (DD-08: list mode
/// forbidden). The PPI channels are cleared by `boot_core` before its checks.
fn dma_boot<K: KernelOps, A: KernelArch, T: Tables>(k: &K, hw: &mut A, tables: &T)
    requires k.inv(), ensures final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().timebase_running == old(hw).hw().timebase_running,
{
    let n = tables.dma_count();
    let mut i: usize = 0;
    while i < n
        invariant hw.hw().primask == old(hw).hw().primask && hw.hw().primask_cleared == old(hw).hw().primask_cleared && hw.hw().timebase_running == old(hw).hw().timebase_running, decreases n - i,
    {
        let d = tables.dma(i);
        if d.lists[0] != 0 {
            hw.apply(Action::DmaListOff(d.lists[0]));
        }
        if d.lists[1] != 0 {
            hw.apply(Action::DmaListOff(d.lists[1]));
        }
        i += 1;
    }
}

/// R17.1, R17.2: when the Kernel accepts an EasyDMA request. Channel `i`
/// exists, a Job is executing, the channel's peripheral belongs to that
/// Job's Partition, and `[ptr, ptr + len)` is DMA-permitted memory of that
/// Partition (`Layout::dma_permitted`: above the stack, inside the
/// Partition's RAM, in no disabled part of it).
pub open spec fn dma_accepts<K: KernelOps, T: Tables>(k: &K, tables: &T, i: int, ptr: int, len: int) -> bool {
    &&& 0 <= i < spec_dma_count_of(tables)
    &&& k.spec_depth() > 0
    &&& k.spec_part()[k.spec_stack(k.spec_depth() - 1)] == spec_dma_of(tables, i).partition as int
    &&& (spec_dma_of(tables, i).partition as int) < k.partition_count_spec()
    &&& k.dma_permitted_spec(spec_dma_of(tables, i).partition as int, ptr, len)
}

/// The EasyDMA mediation service (DD-08; R17.1, R17.2): channel `i` of
/// the executing Job's own Partition, with a buffer in that Partition's
/// DMA-permitted memory, is programmed; anything else is refused before
/// any register is written, and the refusal is a spatial violation of the
/// Partition (R14.3). Returns whether the request was accepted.
// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
#[verifier::spinoff_prover]
fn dma_request_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, i: usize, ptr: u32, len: u32) -> (ok: bool)
    requires old(k).inv(),
    ensures old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), crate::arch::bound::stack_prefix(final(k), old(k)),
        // 2026-11-26: the service pends no vector.
        final(hw).hw().pending == old(hw).hw().pending,
        ok ==> *final(k) == *old(k),
        // R17.1, R17.2 (2026-11-16): the request is accepted exactly when
        // the channel is one of the executing Job's own Partition and the
        // buffer is DMA-permitted memory of that Partition; an accepted
        // request programs that channel's registers with that buffer and
        // nothing else, and a refused one programs nothing.
        ok == dma_accepts(old(k), tables, i as int, ptr as int, len as int),
        ok ==> final(hw).hw().dma == old(hw).hw().dma.push((spec_dma_of(tables, i as int).ptr as int, ptr as int,
            spec_dma_of(tables, i as int).maxcnt as int, len as int)),
        !ok ==> final(hw).hw().dma == old(hw).hw().dma,
        final(hw).hw().dma_writes == old(hw).hw().dma_writes,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
{
    let accepted = if i < tables.dma_count() {
        let d = tables.dma(i);
        match k.top() {
            Some(t) => {
                let info = k.job_info(t);
                info.partition == d.partition && k.dma_permitted(d.partition, ptr, len)
            }
            None => false,
        }
    } else {
        false
    };
    proof {
        // The depth is never negative, so "no Job executing" is depth 0.
        k.lemma_stack_rising();
        assert(accepted == dma_accepts(k, tables, i as int, ptr as int, len as int));
    }
    if accepted {
        let d = tables.dma(i);
        hw.apply(Action::DmaProgram(d.ptr, ptr, d.maxcnt, len));
    } else {
        k.fault(EV_DMA_REJECTED, false);
    }
    accepted
}

/// R17.5: when the Kernel accepts an EasyDMA disarm. Channel `i` exists, a
/// Job is executing, and the channel's peripheral belongs to that Job's
/// Partition.
pub open spec fn dma_disarm_accepts<K: KernelOps, T: Tables>(k: &K, tables: &T, i: int) -> bool {
    &&& 0 <= i < spec_dma_count_of(tables)
    &&& k.spec_depth() > 0
    &&& k.spec_part()[k.spec_stack(k.spec_depth() - 1)] == spec_dma_of(tables, i).partition as int
}

/// The EasyDMA disarm service (R17.5; audit of 2026-12-03): channel `i` of
/// the executing Job's own Partition is programmed with the address 0 and
/// the length 0; anything else is refused before any register is written,
/// and the refusal is a spatial violation of the Partition, as for the
/// request (R17.2). Returns whether the disarm was accepted.
#[verifier::spinoff_prover]
fn dma_disarm_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, i: usize) -> (ok: bool)
    requires old(k).inv(),
    ensures old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), crate::arch::bound::stack_prefix(final(k), old(k)),
        final(hw).hw().pending == old(hw).hw().pending,
        ok ==> *final(k) == *old(k),
        // Accepted exactly for a channel of the executing Job's own
        // Partition; an accepted disarm programs that channel's two
        // registers with 0 and nothing else, and a refused one programs
        // nothing.
        ok == dma_disarm_accepts(old(k), tables, i as int),
        ok ==> final(hw).hw().dma == old(hw).hw().dma.push((spec_dma_of(tables, i as int).ptr as int, 0int,
            spec_dma_of(tables, i as int).maxcnt as int, 0int)),
        !ok ==> final(hw).hw().dma == old(hw).hw().dma,
        final(hw).hw().dma_writes == old(hw).hw().dma_writes,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
{
    let accepted = if i < tables.dma_count() {
        let d = tables.dma(i);
        match k.top() {
            Some(t) => {
                let info = k.job_info(t);
                info.partition == d.partition
            }
            None => false,
        }
    } else {
        false
    };
    proof {
        k.lemma_stack_rising();
        assert(accepted == dma_disarm_accepts(k, tables, i as int));
    }
    if accepted {
        let d = tables.dma(i);
        hw.apply(Action::DmaProgram(d.ptr, 0, d.maxcnt, 0));
    } else {
        k.fault(EV_DMA_REJECTED, false);
    }
    accepted
}

/// The EasyDMA register-write service (DD-08; R17.3, Δ_dma_write; task
/// 19.2): a Partition reaches the registers of its EasyDMA-capable
/// peripherals, which its MPU view maps read-only, through the Kernel.
/// The write goes to `offset` within the window of channel `i`'s
/// peripheral when `i` is a channel of the executing Job's own Partition,
/// the offset is a word of the 4 KiB window, and the register is none of
/// the pointer, count, or list-mode registers of any channel of that
/// window (those are programmed by `dma_request_core` alone, after the
/// buffer check of R17.1; list mode stays off); anything else is refused
/// before any register is written and is a spatial violation of the
/// Partition (R17.2). Tasks (START, STOP), events, shortcuts, ENABLE
/// (with the values of `dma_enable_ok` only, since 2026-12-04),
/// FREQUENCY, CONFIG, and pin selection (of the pins the Partition
/// declares only, `dma_pin_ok`, since 2026-12-29) are what a Partition
/// drives this way. Returns whether the write was performed.
/// R17.3: the register the write service addresses for channel `i` and
/// `offset`: that offset in the 4 KiB window of the channel's pointer
/// register.
pub open spec fn dma_write_reg<T: Tables>(tables: &T, i: int, offset: u32) -> u32 {
    (spec_dma_of(tables, i).ptr & 0xFFFF_F000) | offset
}

/// R17.3: `reg` is none of the registers `dma_request_core` alone programs:
/// the pointer, the count and the two list-mode registers of every channel
/// whose pointer register lies in the same window as channel `i`'s.
pub open spec fn dma_reg_unmediated<T: Tables>(tables: &T, i: int, reg: u32) -> bool {
    forall|j: int| 0 <= j < spec_dma_count_of(tables)
        && (#[trigger] spec_dma_of(tables, j)).ptr & 0xFFFF_F000 == spec_dma_of(tables, i).ptr & 0xFFFF_F000
        ==> reg != spec_dma_of(tables, j).ptr && reg != spec_dma_of(tables, j).maxcnt
            && reg != spec_dma_of(tables, j).lists[0] && reg != spec_dma_of(tables, j).lists[1]
}

/// The ENABLE register of an nRF serial peripheral (PS 6.26: offset 0x500)
/// and the value that selects the SPI master with EasyDMA.
pub const DMA_ENABLE_OFFSET: u32 = 0x500;
pub const DMA_ENABLE_SPIM: u32 = 7;

/// R17.5, R17.6 (2026-12-04, the audit's low finding): what a Partition
/// may write to the ENABLE register of the window: 0 (disabled) or the
/// SPIM mode. The serial peripherals of the nRF52 share a register block
/// between the SPI master, the SPI slave and the two-wire modes, selected
/// by ENABLE, with the EasyDMA pointer and count registers at the same
/// offsets. The channel tables describe the SPIM class alone
/// (`rsk_gen::target::SPIM_DMA`): the stop task the Kernel triggers at a
/// Partition's stop or restart is SPIM's and ends no transfer of another
/// mode, and the lending library reads ENABLE != 7 as "no transfer". Until
/// this date any value was written.
pub open spec fn spec_dma_enable_ok(offset: u32, value: u32) -> bool {
    offset == DMA_ENABLE_OFFSET ==> value == 0 || value == DMA_ENABLE_SPIM
}

#[verifier::when_used_as_spec(spec_dma_enable_ok)]
fn dma_enable_ok(offset: u32, value: u32) -> (ok: bool)
    ensures ok == spec_dma_enable_ok(offset, value),
{
    offset != DMA_ENABLE_OFFSET || value == 0 || value == DMA_ENABLE_SPIM
}

/// The pin-selection registers of an nRF serial peripheral: four words
/// from offset 0x508 (PS 6.26, SPIM: PSEL.SCK 0x508, PSEL.MOSI 0x50C,
/// PSEL.MISO 0x510, PSEL.CSN 0x514; the other modes of the shared block
/// select their pins at the same four offsets). Bit 31 of such a register
/// is CONNECT, 1 for "disconnected" (the reset value); a connected value
/// names the port in bit 5 and the pin in bits 0 to 4.
pub const DMA_PSEL_FIRST: u32 = 0x508;
pub const DMA_PSEL_LAST: u32 = 0x514;
pub const DMA_PSEL_DISCONNECT: u32 = 0x8000_0000;

/// R17.8 (2026-12-29; the audit of 2026-12-22, H7): what a Partition may
/// write to a pin-selection register of the window: a value that
/// disconnects the signal, or the selection of a pin the Partition
/// declares (`DmaCfg::pins`), with every reserved bit clear. Until this
/// date any value was written, so a Partition that owns a serial
/// peripheral could connect it to a pin another Partition drives or
/// reads. As for ENABLE, the offsets are constants of Kernel_Arch for the
/// one class the channel tables describe.
pub open spec fn spec_dma_pin_ok(pins: [u32; 2], offset: u32, value: u32) -> bool {
    DMA_PSEL_FIRST <= offset <= DMA_PSEL_LAST ==> value >= DMA_PSEL_DISCONNECT
        || (value < 64 && pins[value as int / 32] & (1u32 << (value % 32)) != 0)
}

#[verifier::when_used_as_spec(spec_dma_pin_ok)]
fn dma_pin_ok(pins: [u32; 2], offset: u32, value: u32) -> (ok: bool)
    ensures ok == spec_dma_pin_ok(pins, offset, value),
{
    if offset < DMA_PSEL_FIRST || offset > DMA_PSEL_LAST {
        return true;
    }
    if value >= DMA_PSEL_DISCONNECT {
        return true;
    }
    if value >= 64 {
        return false;
    }
    let port = (value / 32) as usize;
    let bit = value % 32;
    pins[port] & (1u32 << bit) != 0
}

// In a solver instance of its own, as the two functions before it.
#[verifier::spinoff_prover]
fn dma_write_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, i: usize, offset: u32, value: u32) -> (ok: bool)
    requires old(k).inv(),
    ensures old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), crate::arch::bound::stack_prefix(final(k), old(k)),
        // 2026-11-26: the service pends no vector.
        final(hw).hw().pending == old(hw).hw().pending,
        ok ==> *final(k) == *old(k),
        // R17.3 (2026-11-16): a write is performed only for a channel of
        // the executing Job's own Partition, at a word of that channel's
        // window, and never to a pointer, count or list-mode register of
        // any channel of that window; what is written is that register
        // and that value, once; a refused request writes nothing; and
        // this service never programs a transfer.
        ok ==> 0 <= i < spec_dma_count_of(tables) && old(k).spec_depth() > 0
            && old(k).spec_part()[old(k).spec_stack(old(k).spec_depth() - 1)] == spec_dma_of(tables, i as int).partition as int,
        ok ==> offset < 0x1000 && offset % 4 == 0,
        ok ==> dma_reg_unmediated(tables, i as int, dma_write_reg(tables, i as int, offset)),
        // 2026-12-04 (the audit's low finding): the ENABLE register takes
        // "disabled" or the SPIM mode and no other value (`dma_enable_ok`).
        ok ==> dma_enable_ok(offset, value),
        // R17.8 (2026-12-29; the audit of 2026-12-22, H7): a pin-selection
        // register takes "disconnected" or a pin the channel's Partition
        // declares, and no other value (`dma_pin_ok`).
        ok ==> dma_pin_ok(spec_dma_of(tables, i as int).pins, offset, value),
        ok ==> final(hw).hw().dma_writes == old(hw).hw().dma_writes.push((dma_write_reg(tables, i as int, offset) as int, value as int)),
        !ok ==> final(hw).hw().dma_writes == old(hw).hw().dma_writes,
        final(hw).hw().dma == old(hw).hw().dma,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
{
    let n = tables.dma_count();
    let mut accepted = false;
    let mut reg: u32 = 0;
    if i < n && offset < 0x1000 && offset % 4 == 0 {
        let d = tables.dma(i);
        let owned = match k.top() {
            Some(t) => {
                let info = k.job_info(t);
                info.partition == d.partition
            }
            None => false,
        };
        // The window: the 4 KiB block of the channel's pointer register.
        let window = d.ptr & 0xFFFF_F000;
        reg = window | offset;
        let mut mediated = false;
        let mut j: usize = 0;
        while j < n
            invariant j <= n, n as int == spec_dma_count_of(tables),
                window == spec_dma_of(tables, i as int).ptr & 0xFFFF_F000,
                !mediated ==> forall|q: int| 0 <= q < j
                    && (#[trigger] spec_dma_of(tables, q)).ptr & 0xFFFF_F000 == window
                    ==> reg != spec_dma_of(tables, q).ptr && reg != spec_dma_of(tables, q).maxcnt
                        && reg != spec_dma_of(tables, q).lists[0] && reg != spec_dma_of(tables, q).lists[1],
            decreases n - j,
        {
            let e = tables.dma(j);
            if e.ptr & 0xFFFF_F000 == window {
                if reg == e.ptr || reg == e.maxcnt || reg == e.lists[0] || reg == e.lists[1] {
                    mediated = true;
                }
            }
            j += 1;
        }
        accepted = owned && d.ptr != 0 && !mediated && dma_enable_ok(offset, value) && dma_pin_ok(d.pins, offset, value);
        proof {
            k.lemma_stack_rising();
        }
    }
    if accepted {
        hw.apply(Action::DmaWrite(reg, value));
    } else {
        k.fault(EV_DMA_REJECTED, false);
    }
    accepted
}

/// A Release_Signal raise (R10.5, R10.7): signal `i` of the executing Job's
/// own Partition is a Release_Source event of its bound Sporadic_Task,
/// attributed to that Partition; a signal of another Partition, an unbound
/// one, or an index beyond the table is API misuse (the Context exposes a
/// Job only its Partition's signals, PR-06) and a fault of the Partition.
fn raise_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, i: usize) -> (ok: bool)
    requires old(k).inv(),
    ensures old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), crate::arch::bound::stack_prefix(final(k), old(k)),
        // 2026-11-26: the service pends no vector.
        final(hw).hw().pending == old(hw).hw().pending,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        // R10.5, R10.7 (2026-11-21): a raise is taken as an event exactly
        // when a Job executes, the signal is one of the table, it is
        // declared by the executing Job's Partition, and it is bound to a
        // Task of the configuration (`raise_accepts`). The event is then
        // `KernelOps::intake` for that one Task, charged to that Partition,
        // a threshold response being for the raising Job (DD-10), and
        // nothing else is done to the Kernel's state.
        ok == raise_accepts(old(k), tables, i as int),
        ok ==> exists|now: u64| #[trigger] final(k).spec_intake_of(old(k), spec_signal_of(tables, i as int).task as int,
            spec_signal_of(tables, i as int).partition as int, crate::arch::bound::top_task(old(k)), now),
{
    let accepted = if i < tables.signal_count() {
        let sg = tables.signal(i);
        match k.top() {
            Some(t) => {
                let info = k.job_info(t);
                info.partition == sg.partition && (sg.task as usize) < k.task_count()
            }
            None => false,
        }
    } else {
        false
    };
    proof {
        // The depth is not negative (a fact of the Kernel's invariant).
        k.lemma_stack_rising();
        assert(accepted == raise_accepts(k, tables, i as int));
    }
    if accepted {
        let sg = tables.signal(i);
        let now = hw.now();
        // DD-10 (audit finding 11): a threshold response is for the raising Job.
        let offender = match k.top() {
            Some(t) => t,
            None => sg.task,
        };
        k.intake(sg.task, sg.partition, now, offender);
    } else {
        k.fault(EV_API_MISUSE, false);
    }
    accepted
}

/// Re-initializes the Endpoints of Partition `p`'s roles when `p` is
/// stopped or restarted (R14.10; R42.3, task 21.4): both channels of each
/// such Endpoint are emptied (what `p` had sent is of a state that no
/// longer exists; what it had not read went with its state), and the other
/// role, when it belongs to another Partition, is marked so that its next
/// operation reports the peer-state change and the two roles start over
/// from the Protocol's initial state (the restarted role's zeroed slot is
/// that state).
/// The `ArchState::fifos` index of the channel from role `from` to role
/// `to` of Endpoint `e` (task 21.7).
pub open spec fn spec_channel_index(e: int, from: int, to: int) -> int {
    e * (MAX_ROLES * MAX_ROLES) as int + from * MAX_ROLES as int + to
}

fn channel_index(e: usize, from: usize, to: usize) -> (r: usize)
    requires e < MAX_ENDPOINTS, from < MAX_ROLES, to < MAX_ROLES,
    ensures r as int == spec_channel_index(e as int, from as int, to as int), r < MAX_CHANNELS,
{
    assert(e * (MAX_ROLES * MAX_ROLES) <= (MAX_ENDPOINTS - 1) * (MAX_ROLES * MAX_ROLES)) by (nonlinear_arith)
        requires e < MAX_ENDPOINTS;
    assert(from * MAX_ROLES <= (MAX_ROLES - 1) * MAX_ROLES) by (nonlinear_arith)
        requires from < MAX_ROLES;
    e * (MAX_ROLES * MAX_ROLES) + from * MAX_ROLES + to
}

/// The peer-state flag of role `r` of Endpoint `e`.
fn role_slot(e: usize, r: usize) -> (i: usize)
    requires e < MAX_ENDPOINTS, r < MAX_ROLES,
    ensures i as int == e as int * MAX_ROLES as int + r as int, i < MAX_ROLE_SLOTS,
{
    assert(e * MAX_ROLES <= (MAX_ENDPOINTS - 1) * MAX_ROLES) by (nonlinear_arith)
        requires e < MAX_ENDPOINTS;
    e * MAX_ROLES + r
}

/// Partition `p` holds a role of `cfg`.
pub open spec fn spec_partition_in(cfg: EndpointCfg, p: int) -> bool {
    exists|i: int| 0 <= i < MAX_ROLES && i < cfg.roles as int && (#[trigger] cfg.partitions[i]) as int == p
}

/// Every channel of Endpoint `e` is empty and its delivery latch clear.
pub open spec fn endpoint_cleared(state: ArchState, e: int) -> bool {
    forall|i: int| e * 16 <= i < e * 16 + 16 ==> (#[trigger] state.fifos[i]) == crate::logic::endpoint::Fifo::empty_spec() && !state.delivered[i]
}

/// The roles of Endpoint `e` in Partitions other than `p` have their
/// peer-state flag set (R42.3).
pub open spec fn peers_told(state: ArchState, cfg: EndpointCfg, e: int, p: int) -> bool {
    forall|q: int| 0 <= q < MAX_ROLES && q < cfg.roles as int && cfg.partitions[q] as int != p ==> #[trigger] state.peer_changed[e * 4 + q]
}

/// The re-initialization of Partition `p`'s Endpoint roles, for Endpoint
/// `e` (A-P6): cleared and its peers told when `p` holds a role of it,
/// its channels untouched otherwise.
pub open spec fn reinit_done<T: Tables>(tables: &T, state: ArchState, old: ArchState, e: int, p: int) -> bool {
    let cfg = spec_endpoint_of(tables, e);
    if spec_partition_in(cfg, p) {
        endpoint_cleared(state, e) && peers_told(state, cfg, e, p)
    } else {
        forall|i: int| e * 16 <= i < e * 16 + 16 ==> (#[trigger] state.fifos[i]) == old.fifos[i] && state.delivered[i] == old.delivered[i]
    }
}

/// Whether Partition `p` holds a role of `cfg`.
fn partition_in(cfg: &EndpointCfg, p: u8) -> (r: bool)
    ensures r == spec_partition_in(*cfg, p as int),
{
    let mut i: usize = 0;
    let mut found = false;
    while i < MAX_ROLES
        invariant i <= MAX_ROLES,
            found == (exists|j: int| 0 <= j < i && j < cfg.roles as int && (#[trigger] cfg.partitions[j]) as int == p as int),
        decreases MAX_ROLES - i,
    {
        if (i as u8) < cfg.roles && cfg.partitions[i] == p {
            found = true;
        }
        i += 1;
    }
    found
}

/// Empties every channel of Endpoint `e`.
// A solver of its own since 2026-11-21: the proof went through or not
// with what else the file declared (twice that day), though nothing it
// uses had changed. The statement and the proof text are as they were.
#[verifier::spinoff_prover]
fn clear_channels(state: &mut ArchState, e: usize)
    requires e < MAX_ENDPOINTS,
    ensures
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        super::plan::arch_frame(*final(state), *old(state)),
        // A-P6 (audit finding 14): every channel of the Endpoint is empty and
        // its delivery latch clear; nothing else changes.
        endpoint_cleared(*final(state), e as int),
        forall|i: int| 0 <= i < MAX_CHANNELS && !(e as int * 16 <= i < e as int * 16 + 16)
            ==> (#[trigger] final(state).fifos[i]) == old(state).fifos[i] && final(state).delivered[i] == old(state).delivered[i],
        final(state).peer_changed == old(state).peer_changed,
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
{
    let ghost before = *state;
    assert(MAX_ROLES * MAX_ROLES == 16) by (compute);
    assert(MAX_CHANNELS == 128) by (compute);
    assert(e * 16 + 16 <= 128) by (nonlinear_arith)
        requires e < 8;
    let base = e * (MAX_ROLES * MAX_ROLES);
    let mut c: usize = 0;
    while c < MAX_ROLES * MAX_ROLES
        invariant c <= 16, base + 16 <= MAX_CHANNELS, MAX_ROLES * MAX_ROLES == 16, base == e * 16,
            super::plan::arch_frame(*state, *old(state)),
            forall|i: int| base as int <= i < base as int + c ==> (#[trigger] state.fifos[i]) == crate::logic::endpoint::Fifo::empty_spec() && !state.delivered[i],
            forall|i: int| 0 <= i < MAX_CHANNELS && !(base as int <= i < base as int + c)
                ==> (#[trigger] state.fifos[i]) == before.fifos[i] && state.delivered[i] == before.delivered[i],
            state.peer_changed == before.peer_changed,
        decreases MAX_ROLES * MAX_ROLES - c,
    {
        state.fifos[base + c].clear();
        // R42.4 (audit finding 2): no delivery of this Endpoint is left to report.
        state.delivered[base + c] = false;
        c += 1;
    }
}

/// One round of `endpoint_reinit`: from the state `s_e` before Endpoint `e`
/// was considered to the state `s` after it. The round touched the channels
/// and the flags of Endpoint `e` only, and set flags without clearing any.
// A solver of its own since 2026-11-21, and three steps spelled out in
// one branch: the proof went through or not with what else the file
// declared (twice that day), though nothing it uses had changed. The
// statement is as it was.
#[verifier::spinoff_prover]
proof fn lemma_reinit_round<T: Tables>(tables: &T, before: ArchState, s_e: ArchState, s: ArchState, e: int, p: int)
    requires
        0 <= e < 8,
        forall|f: int| 0 <= f < e ==> #[trigger] reinit_done(tables, s_e, before, f, p),
        forall|i: int| e * 16 <= i < 128 ==> (#[trigger] s_e.fifos[i]) == before.fifos[i] && s_e.delivered[i] == before.delivered[i],
        forall|i: int| 0 <= i < 128 && !(e * 16 <= i < e * 16 + 16) ==> (#[trigger] s.fifos[i]) == s_e.fifos[i] && s.delivered[i] == s_e.delivered[i],
        forall|i: int| 0 <= i < 32 && s_e.peer_changed[i] ==> #[trigger] s.peer_changed[i],
        spec_partition_in(spec_endpoint_of(tables, e), p)
            ==> endpoint_cleared(s, e) && peers_told(s, spec_endpoint_of(tables, e), e, p),
        !spec_partition_in(spec_endpoint_of(tables, e), p)
            ==> forall|i: int| e * 16 <= i < e * 16 + 16 ==> (#[trigger] s.fifos[i]) == s_e.fifos[i] && s.delivered[i] == s_e.delivered[i],
    ensures
        forall|f: int| 0 <= f < e + 1 ==> #[trigger] reinit_done(tables, s, before, f, p),
        forall|i: int| (e + 1) * 16 <= i < 128 ==> (#[trigger] s.fifos[i]) == before.fifos[i] && s.delivered[i] == before.delivered[i],
{
    assert forall|f: int| 0 <= f < e + 1 implies #[trigger] reinit_done(tables, s, before, f, p) by {
        let cf = spec_endpoint_of(tables, f);
        if f < e {
            assert(reinit_done(tables, s_e, before, f, p));
            assert forall|i: int| f * 16 <= i < f * 16 + 16
                implies (#[trigger] s.fifos[i]) == s_e.fifos[i] && s.delivered[i] == s_e.delivered[i] by {
                assert(f * 16 + 16 <= e * 16);
                assert(0 <= i);
                assert(i < 128);
                assert(!(e * 16 <= i < e * 16 + 16));
                assert(s.fifos[i] == s_e.fifos[i]);
                assert(s.delivered[i] == s_e.delivered[i]);
            }
            if spec_partition_in(cf, p) {
                assert(endpoint_cleared(s_e, f));
                assert forall|i: int| f * 16 <= i < f * 16 + 16
                    implies (#[trigger] s.fifos[i]) == crate::logic::endpoint::Fifo::empty_spec() && !s.delivered[i] by {
                    assert(s_e.fifos[i] == crate::logic::endpoint::Fifo::empty_spec());
                }
                assert(peers_told(s_e, cf, f, p));
                assert forall|q: int| 0 <= q < MAX_ROLES && q < cf.roles as int && cf.partitions[q] as int != p
                    implies #[trigger] s.peer_changed[f * 4 + q] by {
                    assert(s_e.peer_changed[f * 4 + q]);
                }
            } else {
                assert forall|i: int| f * 16 <= i < f * 16 + 16
                    implies (#[trigger] s.fifos[i]) == before.fifos[i] && s.delivered[i] == before.delivered[i] by {
                    assert(s_e.fifos[i] == before.fifos[i]);
                    // Steps spelled out (2026-11-21), each already a premise
                    // or shown above: the round left this channel alone, and
                    // the rounds before it had.
                    assert(s.fifos[i] == s_e.fifos[i]);
                    assert(s.delivered[i] == s_e.delivered[i]);
                    assert(s_e.delivered[i] == before.delivered[i]);
                }
            }
        } else if !spec_partition_in(cf, p) {
            assert forall|i: int| f * 16 <= i < f * 16 + 16
                implies (#[trigger] s.fifos[i]) == before.fifos[i] && s.delivered[i] == before.delivered[i] by {
                assert(s_e.fifos[i] == before.fifos[i]);
            }
        }
    }
    assert forall|i: int| (e + 1) * 16 <= i < 128
        implies (#[trigger] s.fifos[i]) == before.fifos[i] && s.delivered[i] == before.delivered[i] by {
        assert(s_e.fifos[i] == before.fifos[i]);
    }
}

// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
#[verifier::spinoff_prover]
fn endpoint_reinit<T: Tables>(tables: &T, state: &mut ArchState, p: u8)
    ensures
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        super::plan::arch_frame(*final(state), *old(state)),
        // A-P6 for a Partition's stop or restart (audit finding 14): every
        // Endpoint with a role of the Partition has its channels emptied,
        // its latches cleared, and its other Partitions' roles told; no
        // other Endpoint's channel changes.
        forall|e: int| 0 <= e < MAX_ENDPOINTS && e < spec_endpoint_count_of(tables)
            ==> #[trigger] reinit_done(tables, *final(state), *old(state), e, p as int),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
{
    let ghost before = *state;
    let n = tables.endpoint_count();
    let mut e: usize = 0;
    while e < n && e < MAX_ENDPOINTS
        invariant e <= MAX_ENDPOINTS, n as int == spec_endpoint_count_of(tables),
            state.last_switch == old(state).last_switch,
            super::plan::arch_frame(*state, *old(state)),
            forall|f: int| 0 <= f < e ==> #[trigger] reinit_done(tables, *state, before, f, p as int),
            forall|i: int| e as int * 16 <= i < MAX_CHANNELS
                ==> (#[trigger] state.fifos[i]) == before.fifos[i] && state.delivered[i] == before.delivered[i],
            fifos_kept(before, *state),
            floors_kept(before, *state),
        decreases MAX_ENDPOINTS - e,
    {
        let ghost s_e = *state;
        proof {
            assert(MAX_CHANNELS == 128 && MAX_ROLE_SLOTS == 32) by (compute);
            assert forall|i: int| e as int * 16 <= i < 128
                implies (#[trigger] s_e.fifos[i]) == before.fifos[i] && s_e.delivered[i] == before.delivered[i] by {
                assert(state.fifos[i] == before.fifos[i]);
            }
        }
        let cfg = tables.endpoint(e);
        if partition_in(&cfg, p) {
            clear_channels(state, e);
            let ghost s_c = *state;
            // Every role of another Partition is marked (task 21.7: all
            // roles of a multiparty Endpoint start over together).
            let mut r: usize = 0;
            while r < MAX_ROLES
                invariant r <= MAX_ROLES, e < MAX_ENDPOINTS,
            state.last_switch == old(state).last_switch,
                    super::plan::arch_frame(*state, *old(state)),
                    state.fifos == s_c.fifos, state.delivered == s_c.delivered,
                    forall|i: int| 0 <= i < MAX_ROLE_SLOTS && s_c.peer_changed[i] ==> #[trigger] state.peer_changed[i],
                    forall|q: int| 0 <= q < r && q < cfg.roles as int && cfg.partitions[q] as int != p as int
                        ==> #[trigger] state.peer_changed[e as int * 4 + q],
                decreases MAX_ROLES - r,
            {
                if (r as u8) < cfg.roles && cfg.partitions[r] != p {
                    state.peer_changed[role_slot(e, r)] = true;
                }
                r += 1;
            }
            proof {
                assert(endpoint_cleared(s_c, e as int));
                assert forall|i: int| e as int * 16 <= i < e as int * 16 + 16
                    implies (#[trigger] state.fifos[i]) == crate::logic::endpoint::Fifo::empty_spec() && !state.delivered[i] by {
                    assert(s_c.fifos[i] == crate::logic::endpoint::Fifo::empty_spec());
                }
                assert(endpoint_cleared(*state, e as int));
                assert(peers_told(*state, cfg, e as int, p as int));
            }
        }
        proof {
            assert(MAX_CHANNELS == 128 && MAX_ROLE_SLOTS == 32) by (compute);
            lemma_reinit_round(tables, before, s_e, *state, e as int, p as int);
            lemma_fifos_kept_trans(before, s_e, *state);
        }
        e += 1;
    }
}

/// 2026-12-03 (the audit's finding: the channels' index state had no
/// invariant across entries, so every statement of a send or a receive
/// was over `channel_before`, which is the empty channel when the state
/// fails its check, and the reset of such a state was not shown dead).
/// Every channel of an Endpoint of the tables has an index state that is
/// well-formed for that Endpoint's capacity, or is empty.
pub open spec fn fifos_wf<T: Tables>(tables: &T, s: ArchState) -> bool {
    forall|c: int| 0 <= c < MAX_CHANNELS ==> fifo_ok(tables, #[trigger] s.fifos[c], c)
}

/// One channel of `fifos_wf`.
pub open spec fn fifo_ok<T: Tables>(tables: &T, f: crate::logic::endpoint::Fifo, c: int) -> bool {
    f == crate::logic::endpoint::Fifo::empty_spec() || f.wf(spec_endpoint_of(tables, c / 16).capacity as int)
}

/// Every channel's index state is as it was, or empty: what every entry
/// that neither sends nor receives leaves (a re-initialization empties).
pub open spec fn fifos_kept(a: ArchState, b: ArchState) -> bool {
    forall|c: int| 0 <= c < MAX_CHANNELS ==> (#[trigger] b.fifos[c]) == a.fifos[c] || b.fifos[c] == crate::logic::endpoint::Fifo::empty_spec()
}

/// The Partition stack floors (R16.5, R7.5; the audit of 2026-12-03): the
/// floor of each of the first `np` Partitions lies inside that Partition's
/// stack region, and the floor a record of a Job in progress will restore
/// (`floor_before`, the floor its dispatch found) lies inside the region
/// of the Job's Partition with room for the frame that dispatch wrote
/// below it. So the floor an unwind restores is inside the region, and so
/// is every floor a later dispatch plans a frame under.
///
/// What it does not say: that the floor is the lowest live stack pointer
/// of the Partition. A dispatch takes the preempted Job's stack pointer as
/// the floor after checking only that it lies in the region
/// (`psp_in_stack`); a Job that moves its stack pointer above the frames of
/// the Jobs it preempted, in its own Partition, is not excluded by the
/// records (a Partition is not protected from itself).
pub open spec fn floors_at<T: Tables>(tables: &T, s: ArchState, np: int) -> bool {
    &&& forall|p: int| 0 <= p < np && p < MAX_FLOORS ==> floor_in(tables, p, #[trigger] s.floor[p] as int)
    &&& forall|l: int| 0 <= l < 8 ==> record_floor_ok(tables, #[trigger] s.levels[l])
}

/// `v` lies in the stack region of Partition `p`, its top included (an
/// empty stack).
pub open spec fn floor_in<T: Tables>(tables: &T, p: int, v: int) -> bool {
    spec_stack_bottom_of(tables, p) <= v <= spec_stack_top_of(tables, p)
}

/// The record of a Job in progress holds a floor inside its Partition's
/// stack region, with a frame's room below it.
pub open spec fn record_floor_ok<T: Tables>(tables: &T, r: LevelRecord) -> bool {
    r.active && (r.partition as int) < MAX_FLOORS ==> {
        &&& spec_stack_bottom_of(tables, r.partition as int) + super::plan::FRAME_BYTES <= r.floor_before
        &&& r.floor_before as int <= spec_stack_top_of(tables, r.partition as int)
    }
}

/// The floors and the level records are as they were.
pub open spec fn floors_kept(a: ArchState, b: ArchState) -> bool {
    b.floor == a.floor && b.levels == a.levels
}

/// Each of the first `np` Partitions' stack regions has its bottom at or
/// below its top (the Config_Checker's placement check).
pub open spec fn stacks_ordered<T: Tables>(tables: &T, np: int) -> bool {
    forall|p: int| 0 <= p < np && p < MAX_FLOORS ==> #[trigger] spec_stack_bottom_of(tables, p) <= spec_stack_top_of(tables, p)
}

/// `floors_at` reads the floors and the level records only.
pub proof fn lemma_floors_frame<T: Tables>(tables: &T, a: ArchState, b: ArchState)
    requires floors_kept(a, b),
    ensures forall|np: int| #[trigger] floors_at(tables, a, np) ==> floors_at(tables, b, np),
{
}

/// No level record is of a Job in progress (opaque for the boot's proof).
#[verifier::opaque]
pub open spec fn levels_idle(levels: [LevelRecord; 8]) -> bool {
    forall|l: int| 0 <= l < 8 ==> !(#[trigger] levels[l]).active
}

pub proof fn lemma_levels_idle(levels: [LevelRecord; 8])
    requires forall|l: int| 0 <= l < 8 ==> !(#[trigger] levels[l]).active,
    ensures levels_idle(levels),
{
    reveal(levels_idle);
}

/// The first `n` floors are the tops of their Partitions' stack regions
/// (opaque for the boot's proof).
#[verifier::opaque]
pub open spec fn floors_top<T: Tables>(tables: &T, f: [u32; 16], n: int) -> bool {
    forall|q: int| 0 <= q < n && q < MAX_FLOORS ==> (#[trigger] f[q]) as int == spec_stack_top_of(tables, q)
}

pub proof fn lemma_floors_top_zero<T: Tables>(tables: &T, f: [u32; 16])
    ensures floors_top(tables, f, 0),
{
    reveal(floors_top);
}

pub proof fn lemma_floors_top_step<T: Tables>(tables: &T, f0: [u32; 16], f1: [u32; 16], p: int)
    requires
        floors_top(tables, f0, p),
        0 <= p < MAX_FLOORS,
        f1[p] as int == spec_stack_top_of(tables, p),
        forall|q: int| 0 <= q < MAX_FLOORS && q != p ==> (#[trigger] f1[q]) == f0[q],
    ensures floors_top(tables, f1, p + 1),
{
    reveal(floors_top);
    assert forall|q: int| 0 <= q < p + 1 && q < MAX_FLOORS implies (#[trigger] f1[q]) as int == spec_stack_top_of(tables, q) by {
        if q < p {
            assert(f0[q] as int == spec_stack_top_of(tables, q));
        }
    }
}

/// What the boot leaves is `floors_at`, kept opaque for the boot's own
/// proof (`boot_floors`).
pub proof fn lemma_boot_floors<T: Tables>(tables: &T, s: ArchState, np: int, p: int)
    requires
        floors_top(tables, s.floor, p),
        p >= np || p >= MAX_FLOORS,
        levels_idle(s.levels),
    ensures boot_floors(tables, s, np),
{
    reveal(boot_floors);
    reveal(floors_top);
    reveal(levels_idle);
    assert forall|q: int| 0 <= q < np && q < MAX_FLOORS && stacks_ordered(tables, np) implies floor_in(tables, q, #[trigger] s.floor[q] as int) by {
        assert(s.floor[q] as int == spec_stack_top_of(tables, q));
        assert(spec_stack_bottom_of(tables, q) <= spec_stack_top_of(tables, q));
    }
}

/// `floors_at` of a configuration whose stack regions are ordered.
#[verifier::opaque]
pub open spec fn boot_floors<T: Tables>(tables: &T, s: ArchState, np: int) -> bool {
    stacks_ordered(tables, np) ==> floors_at(tables, s, np)
}

/// `boot_floors` reads the floors and the level records only.
pub proof fn lemma_boot_floors_kept<T: Tables>(tables: &T, a: ArchState, b: ArchState, np: int, nq: int)
    requires boot_floors(tables, a, np), floors_kept(a, b), np == nq,
    ensures stacks_ordered(tables, nq) ==> floors_at(tables, b, nq),
{
    reveal(boot_floors);
}

/// The state at reset (`ArchState::new`: every channel empty) has
/// `fifos_wf`, for any tables.
pub proof fn lemma_new_fifos_wf<T: Tables>(tables: &T, s: ArchState)
    requires forall|i: int| 0 <= i < MAX_CHANNELS ==> (#[trigger] s.fifos[i]).head == 0 && s.fifos[i].count == 0,
    ensures fifos_wf(tables, s),
{
    assert forall|c: int| 0 <= c < MAX_CHANNELS implies fifo_ok(tables, #[trigger] s.fifos[c], c) by {
        assert(s.fifos[c] == crate::logic::endpoint::Fifo::empty_spec());
    }
}

pub proof fn lemma_fifos_kept_trans(a: ArchState, b: ArchState, c: ArchState)
    requires fifos_kept(a, b), fifos_kept(b, c),
    ensures fifos_kept(a, c),
{
    assert forall|i: int| 0 <= i < MAX_CHANNELS implies (#[trigger] c.fifos[i]) == a.fifos[i] || c.fifos[i] == crate::logic::endpoint::Fifo::empty_spec() by {
        assert(b.fifos[i] == a.fifos[i] || b.fifos[i] == crate::logic::endpoint::Fifo::empty_spec());
    }
}

/// With `fifos_wf`, the channel an operation finds is the channel in
/// memory: `channel_before` changes nothing, and the reset of a state
/// that fails its check is not taken.
pub proof fn lemma_channel_before_wf<T: Tables>(tables: &T, s: ArchState, c: int)
    requires fifos_wf(tables, s), 0 <= c < MAX_CHANNELS,
    ensures channel_before(s.fifos[c], spec_endpoint_of(tables, c / 16).capacity as int) == s.fifos[c],
{
}

/// The channel a send or receive operates on, as the specification of
/// the Protocol model sees it: the well-formed index state, or the empty
/// channel when the state in RAM fails its invariant (no Kernel path
/// produces that; the cores reset it rather than trust it).
pub open spec fn channel_before(f: crate::logic::endpoint::Fifo, cap: int) -> crate::logic::endpoint::Fifo {
    if f.wf(cap) { f } else { crate::logic::endpoint::Fifo::empty_spec() }
}

/// A send's channel step (task 21.6, goal 3 of the R41.3 link): the next
/// free slot of channel `ch` is appended to its view (the model's
/// `succ` for a send: `chans[ch].push(label)`, the label being the first
/// word the Kernel then copies into the slot), or nothing changes when
/// the channel is full (R40.5; the model's sends never meet a full
/// channel, `progress::within_capacity`). No other channel and no
/// peer-state flag changes.
fn channel_push(state: &mut ArchState, ch: usize, cap: u8) -> (slot: Option<u8>)
    requires ch < MAX_CHANNELS, cap >= 1,
    ensures
        final(state).fifos[ch as int].wf(cap as int),
        channel_before(old(state).fifos[ch as int], cap as int).wf(cap as int),
        slot.is_some() ==> channel_before(old(state).fifos[ch as int], cap as int).count < cap
            && final(state).fifos[ch as int].view(cap as int) == channel_before(old(state).fifos[ch as int], cap as int).view(cap as int).push(slot.unwrap() as int)
            && slot.unwrap() as int == (channel_before(old(state).fifos[ch as int], cap as int).head as int + channel_before(old(state).fifos[ch as int], cap as int).count as int) % (cap as int),
        slot.is_none() ==> channel_before(old(state).fifos[ch as int], cap as int).count == cap
            && final(state).fifos[ch as int] == channel_before(old(state).fifos[ch as int], cap as int),
        forall|c: int| 0 <= c < MAX_CHANNELS && c != ch ==> final(state).fifos[c] == old(state).fifos[c],
        final(state).peer_changed == old(state).peer_changed,
        super::plan::arch_frame(*final(state), *old(state)),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        floors_kept(*old(state), *final(state)),
        final(state).last_switch == old(state).last_switch,
{
    if !state.fifos[ch].is_wf(cap) {
        state.fifos[ch].clear();
    }
    state.fifos[ch].push(cap)
}

/// A receive's channel step: the oldest slot of channel `ch` is removed
/// from the front of its view (the model's `succ` for a receive:
/// `chans[ch].drop_first()`), or nothing changes when the channel is
/// empty (R40.4; the model's receive is then not enabled). No other
/// channel and no peer-state flag changes.
fn channel_pop(state: &mut ArchState, ch: usize, cap: u8) -> (slot: Option<u8>)
    requires ch < MAX_CHANNELS, cap >= 1,
    ensures
        final(state).fifos[ch as int].wf(cap as int),
        channel_before(old(state).fifos[ch as int], cap as int).wf(cap as int),
        slot.is_some() ==> channel_before(old(state).fifos[ch as int], cap as int).count > 0
            && final(state).fifos[ch as int].view(cap as int) == channel_before(old(state).fifos[ch as int], cap as int).view(cap as int).drop_first()
            && slot.unwrap() as int == channel_before(old(state).fifos[ch as int], cap as int).view(cap as int)[0],
        slot.is_none() ==> channel_before(old(state).fifos[ch as int], cap as int).count == 0
            && final(state).fifos[ch as int] == channel_before(old(state).fifos[ch as int], cap as int),
        forall|c: int| 0 <= c < MAX_CHANNELS && c != ch ==> final(state).fifos[c] == old(state).fifos[c],
        final(state).peer_changed == old(state).peer_changed,
        // 2026-12-04: nor a delivery mark.
        final(state).delivered == old(state).delivered,
        super::plan::arch_frame(*final(state), *old(state)),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        floors_kept(*old(state), *final(state)),
        final(state).last_switch == old(state).last_switch,
{
    if !state.fifos[ch].is_wf(cap) {
        state.fifos[ch].clear();
    }
    let ghost before = state.fifos[ch as int];
    let slot = state.fifos[ch].pop(cap);
    proof {
        if slot.is_some() {
            assert(before.view(cap as int)[0] == (before.head as int + 0) % (cap as int));
            assert((before.head as int) % (cap as int) == before.head as int) by (nonlinear_arith)
                requires 0 <= before.head as int, (before.head as int) < cap as int;
        }
    }
    slot
}

/// Re-initializes one Endpoint after a rejected message (task 21.6,
/// 2026-11-08; the A-P7 assumption of the R41.3 proof made a Kernel
/// rule): both channels are emptied and both roles are marked, so that
/// each role's next operation reports the peer-state change and returns
/// the role to the Protocol's initial state (R42.3). The rejected message
/// was consumed without a Protocol step; after this the Endpoint is in the
/// initial configuration, which the proof covers, whatever the sending
/// Partition's fault response.
fn endpoint_reinit_one(state: &mut ArchState, e: usize)
    requires e < MAX_ENDPOINTS,
    ensures
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        // The Endpoint's channels (indices `e * 16 .. (e + 1) * 16`) are
        // empty, its roles' flags set, everything else unchanged.
        forall|i: int| e as int * (MAX_ROLES * MAX_ROLES) as int <= i < (e as int + 1) * (MAX_ROLES * MAX_ROLES) as int ==> #[trigger] final(state).fifos[i] == crate::logic::endpoint::Fifo::empty_spec(),
        forall|i: int| e as int * MAX_ROLES as int <= i < (e as int + 1) * MAX_ROLES as int ==> #[trigger] final(state).peer_changed[i],
        forall|i: int| 0 <= i < MAX_CHANNELS && !(e as int * (MAX_ROLES * MAX_ROLES) as int <= i < (e as int + 1) * (MAX_ROLES * MAX_ROLES) as int) ==> #[trigger] final(state).fifos[i] == old(state).fifos[i],
        forall|i: int| 0 <= i < MAX_ROLE_SLOTS && !(e as int * MAX_ROLES as int <= i < (e as int + 1) * MAX_ROLES as int) ==> #[trigger] final(state).peer_changed[i] == old(state).peer_changed[i],
        // R42.4 (audit finding 2): the Endpoint's delivery latches are clear, the others unchanged.
        forall|i: int| e as int * (MAX_ROLES * MAX_ROLES) as int <= i < (e as int + 1) * (MAX_ROLES * MAX_ROLES) as int ==> !(#[trigger] final(state).delivered[i]),
        forall|i: int| 0 <= i < MAX_CHANNELS && !(e as int * (MAX_ROLES * MAX_ROLES) as int <= i < (e as int + 1) * (MAX_ROLES * MAX_ROLES) as int) ==> #[trigger] final(state).delivered[i] == old(state).delivered[i],
        super::plan::arch_frame(*final(state), *old(state)),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
{
    let ghost before = *state;
    assert(e * (MAX_ROLES * MAX_ROLES) <= (MAX_ENDPOINTS - 1) * (MAX_ROLES * MAX_ROLES)) by (nonlinear_arith)
        requires e < MAX_ENDPOINTS;
    assert(e * MAX_ROLES <= (MAX_ENDPOINTS - 1) * MAX_ROLES) by (nonlinear_arith)
        requires e < MAX_ENDPOINTS;
    let base = e * (MAX_ROLES * MAX_ROLES);
    let mut c: usize = 0;
    while c < MAX_ROLES * MAX_ROLES
        invariant
            c <= MAX_ROLES * MAX_ROLES, e < MAX_ENDPOINTS, base == e * (MAX_ROLES * MAX_ROLES), base <= (MAX_ENDPOINTS - 1) * (MAX_ROLES * MAX_ROLES),
            forall|i: int| base as int <= i < base as int + c ==> #[trigger] state.fifos[i] == crate::logic::endpoint::Fifo::empty_spec(),
            forall|i: int| 0 <= i < MAX_CHANNELS && !(base as int <= i < base as int + c) ==> #[trigger] state.fifos[i] == before.fifos[i],
            forall|i: int| base as int <= i < base as int + c ==> !(#[trigger] state.delivered[i]),
            forall|i: int| 0 <= i < MAX_CHANNELS && !(base as int <= i < base as int + c) ==> #[trigger] state.delivered[i] == before.delivered[i],
            state.peer_changed == before.peer_changed,
            super::plan::arch_frame(*state, before),
        decreases MAX_ROLES * MAX_ROLES - c,
    {
        state.fifos[base + c].clear();
        state.delivered[base + c] = false;
        c += 1;
    }
    let rbase = e * MAX_ROLES;
    let mut r: usize = 0;
    while r < MAX_ROLES
        invariant
            r <= MAX_ROLES, e < MAX_ENDPOINTS, base == e * (MAX_ROLES * MAX_ROLES), rbase == e * MAX_ROLES, rbase <= (MAX_ENDPOINTS - 1) * MAX_ROLES, base <= (MAX_ENDPOINTS - 1) * (MAX_ROLES * MAX_ROLES),
            forall|i: int| base as int <= i < base as int + (MAX_ROLES * MAX_ROLES) as int ==> #[trigger] state.fifos[i] == crate::logic::endpoint::Fifo::empty_spec(),
            forall|i: int| 0 <= i < MAX_CHANNELS && !(base as int <= i < base as int + (MAX_ROLES * MAX_ROLES) as int) ==> #[trigger] state.fifos[i] == before.fifos[i],
            forall|i: int| base as int <= i < base as int + (MAX_ROLES * MAX_ROLES) as int ==> !(#[trigger] state.delivered[i]),
            forall|i: int| 0 <= i < MAX_CHANNELS && !(base as int <= i < base as int + (MAX_ROLES * MAX_ROLES) as int) ==> #[trigger] state.delivered[i] == before.delivered[i],
            forall|i: int| rbase as int <= i < rbase as int + r ==> #[trigger] state.peer_changed[i],
            forall|i: int| 0 <= i < MAX_ROLE_SLOTS && !(rbase as int <= i < rbase as int + r) ==> #[trigger] state.peer_changed[i] == before.peer_changed[i],
            super::plan::arch_frame(*state, before),
        decreases MAX_ROLES - r,
    {
        state.peer_changed[rbase + r] = true;
        r += 1;
    }
}

/// The Endpoint_Library's reports (`SVC_VIOLATION`; tasks 21.3 and 21.4).
/// `arg` = 2 | e << 8 | role << 16: a Protocol violation of role `role` of
/// Endpoint `e` (R41.2), recorded with no response and the Endpoint
/// re-initialized. `arg` = 1 | e << 8 | role << 16: a message that role
/// `role` of Endpoint `e`, bound to the executing Task, received and its
/// validation function rejected (R42.4): the fault of the sending
/// Partition, recorded against the sending Task, whose Partition receives
/// its fault response, and the Endpoint re-initialized (`endpoint_reinit_one`,
/// task 21.6). A report naming a role the executing Task is not bound to,
/// or an unknown form, is API misuse of the caller.
fn violation_core<K: KernelOps, T: Tables>(k: &mut K, tables: &T, state: &mut ArchState, arg: u32)
    requires old(k).inv(),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
        // What is recorded for the report word (2026-11-26, `svc_abi`).
        super::svc_abi::report_served(old(k), final(k), tables, *old(state), *final(state), arg),
{
    let t = match k.top() {
        Some(t) => t,
        None => return,
    };
    // Task 21.7, the review's finding 14(f): `arg` = 2 | e << 8 | role << 16
    // reports a Protocol violation of role `role` of Endpoint `e` (a role
    // value dropped mid-Protocol, an unexpected label, a slot left empty;
    // R41.2): recorded against the executing Task with no response, and the
    // Endpoint re-initialized, so that every role starts the Protocol over
    // (A-P6) instead of one role staying blocked for ever.
    if arg & 0xFF == 2 {
        let e = ((arg >> 8) & 0xFF) as usize;
        let role = ((arg >> 16) & 0xF) as usize;
        if (arg >> 20) != 0 || e >= tables.endpoint_count() || e >= MAX_ENDPOINTS || role >= MAX_ROLES {
            k.fault(EV_API_MISUSE, false);
            return;
        }
        let cfg = tables.endpoint(e);
        if (role as u8) >= cfg.roles || cfg.tasks[role] != t {
            k.fault(EV_API_MISUSE, false);
            return;
        }
        k.record_event(EV_PROTOCOL_VIOLATION, t);
        endpoint_reinit_one(state, e);
        return;
    }
    // Task 21.7: `arg` = 1 | e << 8 | role << 16 | from << 20, `from` the
    // role that sent the rejected message.
    let e = ((arg >> 8) & 0xFF) as usize;
    let role = ((arg >> 16) & 0xF) as usize;
    let from = ((arg >> 20) & 0xF) as usize;
    if arg & 0xFF != 1 || (arg >> 24) != 0 || e >= tables.endpoint_count() || e >= MAX_ENDPOINTS || role >= MAX_ROLES || from >= MAX_ROLES {
        k.fault(EV_API_MISUSE, false);
        return;
    }
    let cfg = tables.endpoint(e);
    if (role as u8) >= cfg.roles || (from as u8) >= cfg.roles || from == role || cfg.tasks[role] != t {
        k.fault(EV_API_MISUSE, false);
        return;
    }
    rejection_core(k, state, &cfg, e, role, from);
}

/// R42.4 (audit finding 2, 2026-11-13): whether the Kernel accepts a
/// rejection report of role `role` of Endpoint `e` against role `from`: the
/// role declares a validation function for what it receives from `from`
/// over an upward Criticality_Level edge, and a message of that channel was
/// delivered to it since the Endpoint's last re-initialization.
pub open spec fn spec_rejection_permitted(cfg: EndpointCfg, state: ArchState, e: int, role: int, from: int) -> bool {
    cfg.validates[role][from] && state.delivered[spec_channel_index(e, from, role)]
}

/// R14.9, R42.4 (the audit of 2026-12-22, H6): whether a rejection report
/// of role `role` of Endpoint `e` against role `from` is void: the role
/// validates what it receives from `from`, no delivery is latched, and the
/// role's peer-state flag is set. The Endpoint was then re-initialized
/// since the role's last operation on it (a Partition with a role of it
/// was stopped or restarted, a role reported a Protocol violation, or a
/// message was rejected), and that cleared the latch of a message the role
/// may still have been validating. The report is of a session of the
/// Endpoint that is over, and the role has not been told yet (R42.3: its
/// next operation reports the change).
pub open spec fn spec_rejection_void(cfg: EndpointCfg, state: ArchState, e: int, role: int, from: int) -> bool {
    cfg.validates[role][from] && !state.delivered[spec_channel_index(e, from, role)] && state.peer_changed[e * MAX_ROLES as int + role]
}

/// The rejected-message report of a role bound to the executing Task
/// (R42.4). Permitted (`spec_rejection_permitted`): the fault of the sending
/// Partition, recorded against the sending Task, and the Endpoint
/// re-initialized, its delivery latches with it, so that one delivery
/// permits one report. Not permitted (no validated upward edge from `from`,
/// or nothing delivered): no Endpoint or latch state changes, and the
/// report is API misuse of the caller, unless it is void
/// (`spec_rejection_void`: the Endpoint was re-initialized under a role
/// that had a message to validate), in which case nothing changes at all.
/// Until 2026-11-13 the report was accepted from any
/// role bound to the caller, so that a Partition of lower Criticality_Level
/// could impose a higher one's fault response with one call. Until
/// 2026-12-28 a void report was API misuse of the caller: a Partition that
/// faulted, or a role that reported a Protocol violation, while a role of
/// a higher Partition validated a message got that Partition its own fault
/// response for the report R42.4 asks of it (the audit of 2026-12-22, H6).
fn rejection_core<K: KernelOps>(k: &mut K, state: &mut ArchState, cfg: &EndpointCfg, e: usize, role: usize, from: usize)
    requires old(k).inv(), e < MAX_ENDPOINTS, role < MAX_ROLES, from < MAX_ROLES,
    ensures
        // 2026-12-03: every Endpoint channel's index state is as it was, or empty (`fifos_kept`).
        fifos_kept(*old(state), *final(state)),
        floors_kept(*old(state), *final(state)),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        !spec_rejection_permitted(*cfg, *old(state), e as int, role as int, from as int) ==> *final(state) == *old(state),
        spec_rejection_permitted(*cfg, *old(state), e as int, role as int, from as int) ==>
            forall|i: int| e as int * (MAX_ROLES * MAX_ROLES) as int <= i < (e as int + 1) * (MAX_ROLES * MAX_ROLES) as int ==> !(#[trigger] final(state).delivered[i]),
        // 2026-11-26: a report the Kernel does not permit is API misuse of
        // the caller on the state found; a permitted one re-initializes
        // the Endpoint.
        !spec_rejection_permitted(*cfg, *old(state), e as int, role as int, from as int) && !spec_rejection_void(*cfg, *old(state), e as int, role as int, from as int)
            ==> final(k).spec_fault_of(old(k), EV_API_MISUSE, false),
        // H6 (2026-12-28): a void report changes nothing: no fault of the
        // caller, none of the sending Partition, no record.
        spec_rejection_void(*cfg, *old(state), e as int, role as int, from as int) ==> *final(k) == *old(k),
        spec_rejection_permitted(*cfg, *old(state), e as int, role as int, from as int) ==> super::svc_abi::endpoint_restarted(*old(state), *final(state), e as int),
        // R42.4 (2026-12-03): a permitted report is a fault of the sending
        // role's Task: `EV_MESSAGE_REJECTED` recorded against it and its
        // Partition, and that Partition's fault response applied.
        spec_rejection_permitted(*cfg, *old(state), e as int, role as int, from as int) && (cfg.tasks[from as int] as int) < old(k).task_count_spec()
            ==> final(k).spec_fault_of_task(old(k), EV_MESSAGE_REJECTED, cfg.tasks[from as int] as int),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
{
    let ch = channel_index(e, from, role);
    if !cfg.validates[role][from] {
        k.fault(EV_API_MISUSE, false);
        return;
    }
    if !state.delivered[ch] {
        // H6: the Endpoint was re-initialized since this role's last
        // operation, so the latch of what it was validating is gone with
        // the session. Nothing is done; the role's next operation reports
        // the peer-state change.
        if state.peer_changed[role_slot(e, role)] {
            return;
        }
        k.fault(EV_API_MISUSE, false);
        return;
    }
    k.fault_of(EV_MESSAGE_REJECTED, cfg.tasks[from]);
    endpoint_reinit_one(state, e);
}

/// The checks shared by both Endpoint services (task 21.2): the Endpoint
/// exists, the role is one of its two, the executing Job is the role's
/// Task, the length is the Endpoint's payload, and the message lies
/// word-aligned in the Partition's own RAM (R42.2; the Kernel copies under
/// its own view and must never reach beyond the caller's memory). Returns
/// the Endpoint index, the role, and its configuration.
fn endpoint_args<K: KernelOps, T: Tables>(k: &K, tables: &T, arg: u32, ptr: u32, len: u32) -> (r: Option<(usize, usize, usize, EndpointCfg)>)
    requires k.inv(),
    ensures r.is_some() ==> r.unwrap().0 < MAX_ENDPOINTS && r.unwrap().1 < MAX_ROLES && r.unwrap().2 < MAX_ROLES && r.unwrap().1 != r.unwrap().2
        && (r.unwrap().1 as int) < r.unwrap().3.roles as int && (r.unwrap().2 as int) < r.unwrap().3.roles as int && r.unwrap().3.roles as int <= MAX_ROLES as int
        && r.unwrap().3.capacity >= 1 && r.unwrap().3.payload >= 4 && r.unwrap().3.payload % 4 == 0
        && r.unwrap().0 as int == (arg & 0xFF) as int && r.unwrap().1 as int == ((arg >> 8) & 0xF) as int && r.unwrap().2 as int == ((arg >> 12) & 0xF) as int
        && r.unwrap().3 == spec_endpoint_of(tables, (arg & 0xFF) as int)
        && (r.unwrap().0 as int) < spec_endpoint_count_of(tables)
        // R42.2 (audit finding 13): the message is word-aligned, of the
        // Endpoint's payload length, and inside the RAM interval of the
        // Partition of the role, which is the executing Job's Task's.
        && ptr % 4 == 0 && len == r.unwrap().3.payload as u32
        && (r.unwrap().3.partitions[r.unwrap().1 as int] as int) < k.partition_count_spec()
        && k.message_permitted_spec(r.unwrap().3.partitions[r.unwrap().1 as int] as int, ptr as int, len as int)
        && crate::arch::bound::top_task(k) == r.unwrap().3.tasks[r.unwrap().1 as int] as int,
{
    // Task 21.7: `arg` = e | role << 8 | peer << 12 (the role performing
    // the operation, and the role it sends to or receives from).
    let e = (arg & 0xFF) as usize;
    let role = ((arg >> 8) & 0xF) as usize;
    let peer = ((arg >> 12) & 0xF) as usize;
    if (arg >> 16) != 0 || e >= tables.endpoint_count() || e >= MAX_ENDPOINTS || role >= MAX_ROLES || peer >= MAX_ROLES || role == peer {
        return None;
    }
    let cfg = tables.endpoint(e);
    if (cfg.roles as usize) > MAX_ROLES || (role as u8) >= cfg.roles || (peer as u8) >= cfg.roles {
        return None;
    }
    let ok = match k.top() {
        Some(t) => {
            t == cfg.tasks[role]
                && cfg.capacity >= 1
                && cfg.payload >= 4
                && cfg.payload % 4 == 0
                && len == cfg.payload as u32
                && ptr % 4 == 0
                && k.message_permitted(cfg.partitions[role], ptr, len)
        }
        None => false,
    };
    if ok { Some((e, role, peer, cfg)) } else { None }
}

/// The Kernel storage address of slot `slot` of channel `d` of `cfg`, when
/// the slot's bytes lie inside the Endpoint storage; `None` otherwise (a
/// Generated_Config the Generator never emits: the backstop is a refusal).
/// `[a, a + len)` lies inside the Kernel-owned Endpoint storage (R16.1).
pub open spec fn storage_permitted<T: Tables>(tables: &T, a: int, len: int) -> bool {
    spec_storage_base_of(tables) <= a && a + len <= spec_storage_base_of(tables) + spec_storage_len_of(tables)
}

/// The copy of a message into the Endpoint storage, confined (R42.2, DD-09;
/// audit finding 13): the source lies in the RAM interval of Partition `p`
/// and the destination inside the Endpoint storage. The cores copy in
/// through this function only.
fn copy_in_checked<K: KernelOps, A: KernelArch, T: Tables>(k: &K, hw: &mut A, tables: &T, Ghost(p): Ghost<int>, dst: u32, src: u32, len: u32) -> (first: u32)
    requires
        k.inv(), 0 <= p < k.partition_count_spec(), src % 4 == 0,
        k.message_permitted_spec(p, src as int, len as int),
        storage_permitted(tables, dst as int, len as int),
    ensures final(hw).hw() == (HwModel { store: old(hw).hw().store.insert(dst as int, first as int), mem: final(hw).hw().mem, ..old(hw).hw() }),
        first as int == final(hw).hw().mem[dst as int],
        copied(old(hw).hw().mem, final(hw).hw().mem, dst as int, src as int, len as int),
{
    hw.copy_in(dst, src, len)
}

/// The copy of a message out of the Endpoint storage, confined as
/// `copy_in_checked`: the destination lies in the RAM interval of Partition
/// `p` and the source inside the Endpoint storage.
fn copy_out_checked<K: KernelOps, A: KernelArch, T: Tables>(k: &K, hw: &mut A, tables: &T, Ghost(p): Ghost<int>, dst: u32, src: u32, len: u32) -> (first: u32)
    requires
        k.inv(), 0 <= p < k.partition_count_spec(), dst % 4 == 0,
        k.message_permitted_spec(p, dst as int, len as int),
        storage_permitted(tables, src as int, len as int),
    ensures
        final(hw).hw() == (HwModel { mem: final(hw).hw().mem, ..old(hw).hw() }),
        old(hw).hw().store.contains_key(src as int) ==> first as int == old(hw).hw().store[src as int],
        first as int == old(hw).hw().mem[src as int],
        copied(old(hw).hw().mem, final(hw).hw().mem, dst as int, src as int, len as int),
{
    hw.copy_out(dst, src, len)
}

/// The address of slot `slot` of channel `d` of an Endpoint (A-P2).
pub open spec fn slot_addr(base: int, cfg: EndpointCfg, d: int, slot: int) -> int {
    base + cfg.storage as int + (d * cfg.capacity as int + slot) * cfg.payload as int
}

/// The labels in transit on a channel: the stored first word of each
/// occupied slot, oldest first (the model's channel of R41.3, A-P2).
pub open spec fn channel_labels(h: HwModel, base: int, cfg: EndpointCfg, d: int, f: crate::logic::endpoint::Fifo) -> Seq<int> {
    f.view(cfg.capacity as int).map(|i: int, slot: int| h.store[slot_addr(base, cfg, d, slot)])
}

/// Distinct slots of a channel have distinct addresses (the payload is at
/// least a word).
proof fn lemma_slot_addr_distinct(base: int, cfg: EndpointCfg, d: int, s1: int, s2: int)
    requires cfg.payload >= 1, 0 <= s1, 0 <= s2, s1 != s2,
    ensures slot_addr(base, cfg, d, s1) != slot_addr(base, cfg, d, s2),
{
    assert((d * cfg.capacity as int + s1) * cfg.payload as int != (d * cfg.capacity as int + s2) * cfg.payload as int) by (nonlinear_arith)
        requires cfg.payload >= 1, s1 != s2;
}

/// The bytes of an Endpoint's slots: all `roles * roles` channels of
/// `capacity` slots of `payload` bytes (`endpoint_placed`).
pub open spec fn endpoint_span(cfg: EndpointCfg) -> int {
    (cfg.roles as int * cfg.roles as int) * cfg.capacity as int * cfg.payload as int
}

/// 2026-12-04 (the audit's finding: nothing said two Endpoints' storage
/// ranges are apart): no two Endpoints of the tables share a byte of the
/// storage. As `storage_placed`, a fact of the linked configuration that
/// no Kernel code tests: the Config_Checker establishes it of each binary
/// (`image_v::storage_apart_ok`), and the Generator lays the ranges out
/// as a running sum (`derives_v::lemma_storage_disjoint`).
pub open spec fn storage_apart<T: Tables>(tables: &T) -> bool {
    forall|a: int, b: int| 0 <= a < spec_endpoint_count_of(tables) && 0 <= b < spec_endpoint_count_of(tables) && a != b
        ==> ranges_apart(#[trigger] spec_endpoint_of(tables, a), #[trigger] spec_endpoint_of(tables, b))
}

pub open spec fn ranges_apart(x: EndpointCfg, y: EndpointCfg) -> bool {
    x.storage as int + endpoint_span(x) <= y.storage as int || y.storage as int + endpoint_span(y) <= x.storage as int
}

/// A slot of a channel of an Endpoint lies inside the Endpoint's range.
pub proof fn lemma_slot_in_span(base: int, cfg: EndpointCfg, d: int, slot: int)
    requires 0 <= d < cfg.roles as int * cfg.roles as int, 0 <= slot < cfg.capacity,
    ensures
        base + cfg.storage as int <= slot_addr(base, cfg, d, slot),
        slot_addr(base, cfg, d, slot) + cfg.payload as int <= base + cfg.storage as int + endpoint_span(cfg),
{
    let n = cfg.roles as int * cfg.roles as int;
    let c = cfg.capacity as int;
    let w = cfg.payload as int;
    assert(d * c + slot + 1 <= n * c) by (nonlinear_arith)
        requires 0 <= d < n, 0 <= slot < c;
    assert(d * c + slot >= 0) by (nonlinear_arith)
        requires 0 <= d, 0 <= slot, c >= 0;
    assert((d * c + slot) * w >= 0) by (nonlinear_arith)
        requires d * c + slot >= 0, w >= 0;
    assert((d * c + slot) * w + w <= (n * c) * w) by (nonlinear_arith)
        requires d * c + slot + 1 <= n * c, w >= 0;
    assert((n * c) * w == n * c * w);
}

/// Slots of two Endpoints whose ranges are apart share no byte.
pub proof fn lemma_slots_apart(base: int, x: EndpointCfg, d1: int, s1: int, y: EndpointCfg, d2: int, s2: int)
    requires
        ranges_apart(x, y),
        0 <= d1 < x.roles as int * x.roles as int, 0 <= s1 < x.capacity,
        0 <= d2 < y.roles as int * y.roles as int, 0 <= s2 < y.capacity,
    ensures
        slot_addr(base, x, d1, s1) + x.payload as int <= slot_addr(base, y, d2, s2)
            || slot_addr(base, y, d2, s2) + y.payload as int <= slot_addr(base, x, d1, s1),
{
    lemma_slot_in_span(base, x, d1, s1);
    lemma_slot_in_span(base, y, d2, s2);
}

/// Two slots of one Endpoint, of different channels or different slot
/// numbers, share no byte.
pub proof fn lemma_slots_apart_within(base: int, cfg: EndpointCfg, d1: int, s1: int, d2: int, s2: int)
    requires
        0 <= d1, 0 <= s1 < cfg.capacity, 0 <= d2, 0 <= s2 < cfg.capacity,
        d1 != d2 || s1 != s2,
    ensures
        slot_addr(base, cfg, d1, s1) + cfg.payload as int <= slot_addr(base, cfg, d2, s2)
            || slot_addr(base, cfg, d2, s2) + cfg.payload as int <= slot_addr(base, cfg, d1, s1),
{
    let c = cfg.capacity as int;
    let w = cfg.payload as int;
    let i = d1 * c + s1;
    let j = d2 * c + s2;
    if d1 < d2 {
        assert(d2 * c >= d1 * c + c) by (nonlinear_arith) requires d1 + 1 <= d2, c >= 0;
    } else if d2 < d1 {
        assert(d1 * c >= d2 * c + c) by (nonlinear_arith) requires d2 + 1 <= d1, c >= 0;
    }
    assert(i != j);
    if i < j {
        assert(i * w + w <= j * w) by (nonlinear_arith) requires i + 1 <= j, w >= 0;
    } else {
        assert(j * w + w <= i * w) by (nonlinear_arith) requires j + 1 <= i, w >= 0;
    }
}

/// **A message stored through one channel leaves every other channel's
/// messages** (R39.2, R16.1): a store into slot `s1` of channel `d1` of
/// Endpoint `x` leaves the labels in transit on channel `d2` of Endpoint
/// `y` as they were, when the two Endpoints' ranges are apart, or when
/// they are one Endpoint and the channels differ.
pub proof fn lemma_store_keeps_other_channel(h0: HwModel, h1: HwModel, base: int, x: EndpointCfg, d1: int, s1: int, v: int,
    y: EndpointCfg, d2: int, f: crate::logic::endpoint::Fifo)
    requires
        h1.store == h0.store.insert(slot_addr(base, x, d1, s1), v),
        0 <= d1 < x.roles as int * x.roles as int, 0 <= s1 < x.capacity,
        0 <= d2 < y.roles as int * y.roles as int, f.wf(y.capacity as int),
        x.payload >= 1, y.payload >= 1,
        ranges_apart(x, y) || (x == y && d1 != d2),
    ensures channel_labels(h1, base, y, d2, f) == channel_labels(h0, base, y, d2, f),
{
    let cap = y.capacity as int;
    assert forall|i: int| 0 <= i < f.view(cap).len() implies
        h1.store[slot_addr(base, y, d2, #[trigger] f.view(cap)[i])] == h0.store[slot_addr(base, y, d2, f.view(cap)[i])] by {
        let s2 = f.view(cap)[i];
        assert(0 <= s2 < cap) by {
            assert(s2 == (f.head as int + i) % cap);
        }
        if ranges_apart(x, y) {
            lemma_slots_apart(base, x, d1, s1, y, d2, s2);
        } else {
            lemma_slots_apart_within(base, x, d1, s1, d2, s2);
        }
    }
    assert(channel_labels(h1, base, y, d2, f) =~= channel_labels(h0, base, y, d2, f));
}

/// The next free slot of a channel is none of the occupied ones.
proof fn lemma_next_slot_fresh(f: crate::logic::endpoint::Fifo, cap: int)
    requires f.wf(cap), (f.count as int) < cap,
    ensures forall|i: int| 0 <= i < f.count ==> #[trigger] f.view(cap)[i] != (f.head as int + f.count as int) % cap,
{
    assert forall|i: int| 0 <= i < f.count implies #[trigger] f.view(cap)[i] != (f.head as int + f.count as int) % cap by {
        let h = f.head as int;
        let c = f.count as int;
        assert(f.view(cap)[i] == (h + i) % cap);
        assert((h + i) % cap != (h + c) % cap) by (nonlinear_arith)
            requires 0 <= i < c, c < cap, 0 <= h < cap;
    }
}

fn endpoint_slot<T: Tables>(tables: &T, cfg: &EndpointCfg, d: usize, slot: u8) -> (a: Option<u32>)
    requires d < MAX_ROLES * MAX_ROLES,
    ensures a is Some ==> a.unwrap() as int == slot_addr(spec_storage_base_of(tables), *cfg, d as int, slot as int),
        // Audit finding 13: the slot's bytes lie inside the Endpoint storage.
        a is Some ==> storage_permitted(tables, a.unwrap() as int, cfg.payload as int),
        // 2026-11-21: and end inside the address space.
        a is Some ==> a.unwrap() as int + cfg.payload as int <= 0xFFFF_FFFF,
{
    let (base, total) = tables.endpoint_storage();
    let payload = cfg.payload as u64;
    let capacity = cfg.capacity as u64;
    let slot64 = slot as u64;
    let d64 = d as u64;
    // Every product below is of an 8-bit by a 16-bit quantity: under 2^24;
    // the channel count per Endpoint is at most 16 (task 21.7).
    assert(capacity * payload <= 255 * 65535) by (nonlinear_arith)
        requires capacity <= 255, payload <= 65535;
    assert(slot64 * payload <= 255 * 65535) by (nonlinear_arith)
        requires slot64 <= 255, payload <= 65535;
    let per_channel: u64 = capacity * payload;
    assert(d64 * per_channel <= 16 * 255 * 65535) by (nonlinear_arith)
        requires d64 < 16, per_channel <= 255 * 65535;
    let channel_off: u64 = d64 * per_channel;
    let off: u64 = cfg.storage as u64 + channel_off + slot64 * payload;
    proof {
        assert((d64 as int) * ((capacity as int) * (payload as int)) + (slot64 as int) * (payload as int) == ((d64 as int) * (capacity as int) + slot64 as int) * (payload as int)) by (nonlinear_arith);
    }
    if off + payload <= total as u64 && base as u64 + off + payload <= 0xFFFF_FFFF {
        Some((base as u64 + off) as u32)
    } else {
        None
    }
}

/// What one supervisor call leaves of the exception masking (R40.6,
/// 2026-11-22). The call's handler runs at the Kernel level, the most
/// urgent configurable level, without PRIMASK: `boot_core` programs SVCall,
/// the fault handlers, the time base and every intake line at
/// `encode_level(0)` with no sub-priority bits (`booted`), and every
/// dispatch line below it (`boot_vector_ok`). The service changes neither
/// of the two boot settings that make that so, and it neither sets nor
/// clears PRIMASK at any point: `primask_cleared` is set by
/// `Action::PrimaskClear` only and never reset, so its being unchanged
/// excludes a clear followed by a set. While the handler is active no
/// configurable exception is taken
/// (`hw_model::lemma_kernel_level_not_preempted`), so a send, a receive,
/// or any other service is one uninterrupted Kernel entry; NMI and
/// HardFault, the two levels above, are Kernel handlers that end in the
/// safe state (R14.4).
pub open spec fn mask_untouched(h0: HwModel, h1: HwModel) -> bool {
    &&& h1.primask == h0.primask
    &&& h1.primask_cleared == h0.primask_cleared
    &&& h1.kernel_exceptions_level0 == h0.kernel_exceptions_level0
    &&& h1.prigroup_all_preempt == h0.prigroup_all_preempt
}

/// R40.6 (2026-11-22) on the Kernel's hardware model: with the boot
/// settings in force and the supervisor call's handler active (its group
/// priority is the Kernel level's, which is what the two settings mean),
/// the NVIC selects no pending configurable exception, whatever BASEPRI
/// and PRIMASK are and whatever else is active.
pub proof fn theorem_svc_not_preempted(h: HwModel, active: Set<int>, pending: Set<int>, n: int)
    requires
        h.kernel_exceptions_level0 && h.prigroup_all_preempt,
        active.contains(hw_model::group_priority(0)),
        forall|g: int| active.contains(g) ==> g >= hw_model::group_priority(0),
        // Configurable exceptions: their priority fields are unsigned.
        forall|m: int| pending.contains(m) ==> h.priority.contains_key(m) && h.priority[m] >= 0,
    ensures
        !hw_model::nvic_selects(pending, |m: int| h.priority[m], hw_model::execution_priority(active, h.basepri, h.primask), n),
{
    hw_model::lemma_kernel_level_not_preempted(active, h.basepri, h.primask, pending, |m: int| h.priority[m], n);
}

/// The send service (task 21.2; R40.4, R40.5, R42.2): takes the next free
/// slot of the role's outgoing channel, copies the message from the
/// Partition into it, and, when the arriving message is the receiving
/// Task's Release_Source, raises the Release attributed to the sending
/// Partition (R40.3; MIT enforcement may discard the event, never the
/// message, R10.8). A full channel returns `ENDPOINT_FULL` with the event
/// recorded against the sender (R40.5); misuse is a fault of the Partition.
/// The whole operation runs inside the SVC at the Kernel level, which no
/// configurable exception preempts, so no Job end can interrupt it (R40.6;
/// `mask_untouched`, `theorem_svc_not_preempted`).
/// An accepted send's effect on its channel (A-P2): the decoded Endpoint,
/// role, and peer of `arg`; the channel's slots gain the next free slot
/// and its label sequence gains the stored first word.
pub open spec fn send_labels_ok<T: Tables>(tables: &T, s0: ArchState, s1: ArchState, h0: HwModel, h1: HwModel, arg: u32) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let peer = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    let ch = spec_channel_index(e, role, peer);
    let d = role * cfg.roles as int + peer;
    let cap = cfg.capacity as int;
    let before = channel_before(s0.fifos[ch], cap);
    &&& (before.count as int) < cap
    &&& exists|slot: int| #![auto] 0 <= slot < cap
        && s1.fifos[ch].view(cap) == before.view(cap).push(slot)
        && channel_labels(h1, base, cfg, d, s1.fifos[ch]) == channel_labels(h0, base, cfg, d, before).push(h1.store[slot_addr(base, cfg, d, slot)])
        && h1.store == h0.store.insert(slot_addr(base, cfg, d, slot), h1.store[slot_addr(base, cfg, d, slot)])
}

/// An accepted receive's effect on its channel (A-P2): the oldest slot
/// and the oldest label leave, and the oldest label is the first word
/// delivered (when the slot was written by a send, which every occupied
/// slot was).
pub open spec fn recv_labels_ok<T: Tables>(tables: &T, s0: ArchState, s1: ArchState, h0: HwModel, h1: HwModel, arg: u32, delivered: int) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let from = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    let ch = spec_channel_index(e, from, role);
    let d = from * cfg.roles as int + role;
    let cap = cfg.capacity as int;
    let before = channel_before(s0.fifos[ch], cap);
    &&& (before.count as int) > 0
    // Everything of the model but the memory is as it was (until
    // 2026-11-21 `h1 == h0`: the model had no memory, and a receive
    // writes the message into the Partition's).
    &&& h1 == (HwModel { mem: h1.mem, ..h0 })
    &&& s1.fifos[ch].view(cap) == before.view(cap).drop_first()
    &&& channel_labels(h1, base, cfg, d, s1.fifos[ch]) == channel_labels(h0, base, cfg, d, before).drop_first()
    &&& (h0.store.contains_key(slot_addr(base, cfg, d, before.view(cap)[0])) ==> delivered == channel_labels(h0, base, cfg, d, before)[0])
}

/// The label sequence after a push: the old labels, then the stored word.
proof fn lemma_send_labels(base: int, cfg: EndpointCfg, d: int, before: crate::logic::endpoint::Fifo, after: crate::logic::endpoint::Fifo, slot: int, h0: HwModel, h1: HwModel, first: int)
    requires
        cfg.payload >= 1, before.wf(cfg.capacity as int), (before.count as int) < cfg.capacity as int,
        after.view(cfg.capacity as int) == before.view(cfg.capacity as int).push(slot),
        slot == (before.head as int + before.count as int) % cfg.capacity as int,
        h1.store == h0.store.insert(slot_addr(base, cfg, d, slot), first),
    ensures
        channel_labels(h1, base, cfg, d, after) == channel_labels(h0, base, cfg, d, before).push(h1.store[slot_addr(base, cfg, d, slot)]),
        h1.store == h0.store.insert(slot_addr(base, cfg, d, slot), h1.store[slot_addr(base, cfg, d, slot)]),
{
    let cap = cfg.capacity as int;
    lemma_next_slot_fresh(before, cap);
    let la = channel_labels(h1, base, cfg, d, after);
    let lb = channel_labels(h0, base, cfg, d, before);
    assert forall|i: int| 0 <= i < before.count implies la[i] == lb[i] by {
        let s = before.view(cap)[i];
        lemma_slot_addr_distinct(base, cfg, d, s, slot);
    }
    assert(la =~= lb.push(h1.store[slot_addr(base, cfg, d, slot)]));
}

/// The label sequence after a pop: the old labels without the first.
proof fn lemma_recv_labels(base: int, cfg: EndpointCfg, d: int, before: crate::logic::endpoint::Fifo, after: crate::logic::endpoint::Fifo, slot: int, h: HwModel, first: int)
    requires
        (before.count as int) > 0,
        after.view(cfg.capacity as int) == before.view(cfg.capacity as int).drop_first(),
        slot == before.view(cfg.capacity as int)[0],
        h.store.contains_key(slot_addr(base, cfg, d, slot)) ==> first == h.store[slot_addr(base, cfg, d, slot)],
    ensures
        channel_labels(h, base, cfg, d, after) == channel_labels(h, base, cfg, d, before).drop_first(),
        h.store.contains_key(slot_addr(base, cfg, d, before.view(cfg.capacity as int)[0])) ==> first == channel_labels(h, base, cfg, d, before)[0],
{
    let cap = cfg.capacity as int;
    assert(channel_labels(h, base, cfg, d, after) =~= channel_labels(h, base, cfg, d, before).drop_first());
}

/// R40.3 with R10.5 and R10.8 (2026-11-22): what an accepted send does to
/// the Kernel's state. When the arriving message is the receiving role's
/// Task's Release_Source (the Endpoint's `release` flag of that role), it
/// is that Task's one Release_Source event, attributed to the sending
/// role's Partition, a threshold response being for the sending Job
/// (DD-10): `KernelOps::spec_intake_of`, the outcome the Kernel logic
/// proves of its intake, whichever it is (accepted, deferred or discarded;
/// the message stays in the channel either way, `send_message_ok`).
/// Otherwise the Kernel's state is left as it was.
pub open spec fn send_release<K: KernelOps, T: Tables>(k0: &K, k1: &K, tables: &T, arg: u32) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let peer = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    &&& cfg.release[peer] ==> exists|now: u64| #[trigger] k1.spec_intake_of(k0, cfg.tasks[peer] as int, cfg.partitions[role] as int,
            send_offender(k0, cfg.tasks[peer] as int), now)
    &&& !cfg.release[peer] ==> *k1 == *k0
}

/// DD-10: the Task a threshold response of a send's Release is for: the
/// executing Job's, which is the sender's (`endpoint_args`).
pub open spec fn send_offender<K: KernelOps>(k0: &K, receiver: int) -> int {
    if k0.spec_depth() == 0 { receiver } else { crate::arch::bound::top_task(k0) }
}

fn endpoint_send_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, arg: u32, ptr: u32, len: u32) -> (code: u32)
    requires old(k).inv(),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        // 2026-11-26: the service pends no vector.
        final(hw).hw().pending == old(hw).hw().pending,
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        // A-P2 (2026-11-09): an accepted send appends the message's first
        // word, its label, to the channel's label sequence.
        code == ENDPOINT_OK ==> send_labels_ok(tables, *old(state), *final(state), old(hw).hw(), final(hw).hw(), arg),
        // R40.4, R40.6, R39.4 (2026-11-16): a send that is not accepted
        // leaves every channel as it was (as `channel_before` reads it) and
        // writes nothing into the Endpoint storage.
        code != ENDPOINT_OK ==> final(hw).hw().store == old(hw).hw().store,
        code != ENDPOINT_OK ==> forall|c: int| 0 <= c < MAX_CHANNELS ==> #[trigger] final(state).fifos[c] == old(state).fifos[c]
            || final(state).fifos[c] == channel_before(old(state).fifos[c], spec_endpoint_of(tables, (arg & 0xFF) as int).capacity as int),
        // R40.5 (2026-11-16): a full buffer is reported: the log's newest
        // event is the buffer-bound violation, against the executing Job's
        // Task (the sender, `endpoint_args`) and that Task's Partition.
        code == ENDPOINT_FULL && old(k).spec_depth() > 0 ==> final(k).spec_last_event()
            == (EV_ENDPOINT_FULL as int, crate::arch::bound::top_task(old(k)), old(k).spec_part()[crate::arch::bound::top_task(old(k))]),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
        // R40.3, R10.5 (2026-11-22): the Release an accepted send causes is
        // the receiving Task's Release_Source event, and nothing else is
        // done to the Kernel's state.
        code == ENDPOINT_OK ==> send_release(old(k), final(k), tables, arg),
        // R39.4, R40.3 (2026-11-21): an accepted send appends the whole
        // message, every word of it as it stood in the sender's memory,
        // to the channel's messages (`send_message_ok`, under its premise).
        code == ENDPOINT_OK ==> send_message_ok(tables, *old(state), *final(state), old(hw).hw(), final(hw).hw(), arg, ptr as int),
        // And its premise is a fact of the configuration (2026-11-21):
        // under `storage_placed` it holds of every accepted send.
        code == ENDPOINT_OK && storage_placed(old(k), tables) ==> send_premise(tables, arg, ptr as int),
        // A-P6, R42.3 (2026-11-21): the peer-state flag of the role. An
        // operation that reports it found it set, clears that one flag and
        // changes nothing else: no channel, no stored word, nothing of the
        // Kernel. An operation that goes ahead (any result but the report
        // and a refusal) found the flag clear, so no message is sent or
        // received by a role that has not been told. And the flags stay as
        // they are until reported.
        code == ENDPOINT_PEER ==> old(state).peer_changed[spec_role_slot(arg)] && !final(state).peer_changed[spec_role_slot(arg)]
            && (forall|i: int| 0 <= i < MAX_ROLE_SLOTS && i != spec_role_slot(arg) ==> #[trigger] final(state).peer_changed[i] == old(state).peer_changed[i])
            && final(state).fifos == old(state).fifos && final(state).delivered == old(state).delivered
            && *final(k) == *old(k) && final(hw).hw() == old(hw).hw(),
        code != ENDPOINT_PEER && code != ENDPOINT_REFUSED ==> 0 <= spec_role_slot(arg) < MAX_ROLE_SLOTS && !old(state).peer_changed[spec_role_slot(arg)],
        code != ENDPOINT_PEER ==> final(state).peer_changed == old(state).peer_changed,
{
    let (e, role, peer, cfg) = match endpoint_args(k, tables, arg, ptr, len) {
        Some(a) => a,
        None => {
            k.fault(EV_API_MISUSE, false);
            return ENDPOINT_REFUSED;
        }
    };
    proof {
        if storage_placed(&*k, tables) {
            lemma_placed_premise(&*k, tables, e as int, role as int, peer as int, cfg.partitions[role as int] as int, ptr as int);
        }
    }
    let rs = role_slot(e, role);
    if state.peer_changed[rs] {
        state.peer_changed[rs] = false;
        return ENDPOINT_PEER;
    }
    // The channel from `role` to `peer` (task 21.7): its storage is the
    // dense channel `role * roles + peer` of the Endpoint.
    let ch = channel_index(e, role, peer);
    // The channel as it is, to put back should the send be refused after
    // the slot is taken (2026-11-16: that path returned with the slot
    // counted and nothing copied into it, a message that was never sent;
    // found when "a send that is not accepted leaves every channel as it
    // was" was stated as a postcondition).
    let saved = state.fifos[ch];
    let slot = match channel_push(state, ch, cfg.capacity) {
        Some(s) => s,
        None => {
            let t = cfg.tasks[role];
            proof {
                // The sender is the executing Job's Task, one of the
                // configuration's (`endpoint_args`).
                k.lemma_stack_rising();
            }
            k.record_event(EV_ENDPOINT_FULL, t);
            return ENDPOINT_FULL;
        }
    };
    assert(role * (cfg.roles as usize) <= (MAX_ROLES - 1) * MAX_ROLES) by (nonlinear_arith)
        requires role < MAX_ROLES, (cfg.roles as usize) <= MAX_ROLES;
    let d = role * (cfg.roles as usize) + peer;
    let ghost fifo_after = state.fifos[ch as int];
    let ghost before = channel_before(old(state).fifos[ch as int], cfg.capacity as int);
    match endpoint_slot(tables, &cfg, d, slot) {
        Some(dst) => {
            let first = copy_in_checked(k, hw, tables, ghost_partition(&cfg, role), dst, ptr, len);
            proof {
                let base = spec_storage_base_of(tables);
                let cap = cfg.capacity as int;
                lemma_send_labels(base, cfg, d as int, before, fifo_after, slot as int, old(hw).hw(), hw.hw(), first as int);
                let sl0 = slot as int;
                assert(0 <= sl0 && sl0 < cap) by (nonlinear_arith)
                    requires sl0 == (before.head as int + before.count as int) % cap, cap >= 1;
                assert(spec_channel_index(e as int, role as int, peer as int) == ch as int);
                if message_premise(tables, e as int, d as int, ptr as int, cfg.payload as int) {
                    lemma_slot_in_channel(base, cfg, d as int, sl0);
                    lemma_send_messages(base, cfg, d as int, before, fifo_after, sl0, old(hw).hw().mem, hw.hw().mem, ptr as int);
                    assert(hw.hw().store[slot_addr(base, cfg, d as int, sl0)] == mem_word(old(hw).hw().mem, ptr as int, 0)) by {
                        assert(mem_word(hw.hw().mem, dst as int, 0) == mem_word(old(hw).hw().mem, ptr as int, 0));
                    }
                }
                assert(send_message_ok(tables, *old(state), *state, old(hw).hw(), hw.hw(), arg, ptr as int)) by {
                    let sl = slot as int;
                    assert(message_premise(tables, e as int, d as int, ptr as int, cfg.payload as int) ==>
                        0 <= sl && sl < cap
                        && state.fifos[ch as int].view(cap) == before.view(cap).push(sl)
                        && channel_messages(hw.hw().mem, base, cfg, d as int, state.fifos[ch as int]) == channel_messages(old(hw).hw().mem, base, cfg, d as int, before).push(message_at(old(hw).hw().mem, ptr as int, cfg.payload as int))
                        && hw.hw().store[slot_addr(base, cfg, d as int, sl)] == mem_word(old(hw).hw().mem, ptr as int, 0));
                }
                assert(send_labels_ok(tables, *old(state), *state, old(hw).hw(), hw.hw(), arg)) by {
                    let sl = slot as int;
                    assert(0 <= sl && sl < cap
                        && state.fifos[ch as int].view(cap) == before.view(cap).push(sl)
                        && channel_labels(hw.hw(), base, cfg, d as int, state.fifos[ch as int]) == channel_labels(old(hw).hw(), base, cfg, d as int, before).push(hw.hw().store[slot_addr(base, cfg, d as int, sl)])
                        && hw.hw().store == old(hw).hw().store.insert(slot_addr(base, cfg, d as int, sl), hw.hw().store[slot_addr(base, cfg, d as int, sl)]));
                }
            }
        }
        None => {
            state.fifos[ch] = saved;
            k.fault(EV_API_MISUSE, false);
            return ENDPOINT_REFUSED;
        }
    }
    proof {
        assert(*k == *old(k));
        k.lemma_stack_rising();
    }
    if cfg.release[peer] {
        let now = hw.now();
        // DD-10 (audit finding 11): a threshold response is for the sending Job.
        let offender = match k.top() {
            Some(t) => t,
            None => cfg.tasks[peer],
        };
        k.intake(cfg.tasks[peer], cfg.partitions[role], now, offender);
        proof {
            let off = if old(k).spec_depth() == 0 { cfg.tasks[peer as int] as int } else { crate::arch::bound::top_task(old(k)) };
            assert(offender as int == off);
            assert(k.spec_intake_of(old(k), cfg.tasks[peer as int] as int, cfg.partitions[role as int] as int, off, now));
            assert(e as int == (arg & 0xFF) as int && role as int == ((arg >> 8) & 0xF) as int && peer as int == ((arg >> 12) & 0xF) as int);
            assert(cfg == spec_endpoint_of(tables, (arg & 0xFF) as int));
            let ps = ((arg >> 12) & 0xF) as int;
            let rs = ((arg >> 8) & 0xF) as int;
            let cs = spec_endpoint_of(tables, (arg & 0xFF) as int);
            assert(cs.release[ps]);
            let offs = if old(k).spec_depth() == 0 { cs.tasks[ps] as int } else { crate::arch::bound::top_task(old(k)) };
            assert(offs == off);
            assert(offs == send_offender(old(k), cs.tasks[ps] as int));
            assert(k.spec_intake_of(old(k), cs.tasks[ps] as int, cs.partitions[rs] as int, send_offender(old(k), cs.tasks[ps] as int), now));
            assert(send_release(old(k), k, tables, arg));
        }
    } else {
        proof {
            assert(e as int == (arg & 0xFF) as int && role as int == ((arg >> 8) & 0xF) as int && peer as int == ((arg >> 12) & 0xF) as int);
            assert(cfg == spec_endpoint_of(tables, (arg & 0xFF) as int));
            assert(send_release(old(k), k, tables, arg));
        }
    }
    ENDPOINT_OK
}

/// The receive service (task 21.2; R40.4, R42.2): takes the oldest message
/// of the role's incoming channel, the other role's outgoing one, and
/// copies it into the Partition; an empty channel returns `ENDPOINT_EMPTY`.
// 2026-12-04: with the clause on a refused receive the default budget no
// longer suffices.
#[verifier::rlimit(40)]
#[verifier::spinoff_prover]
fn endpoint_recv_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, arg: u32, ptr: u32, len: u32) -> (r: (u32, Ghost<int>))
    requires old(k).inv(),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(), super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        // 2026-11-26: the service pends no vector.
        final(hw).hw().pending == old(hw).hw().pending,
        // A receive that is not refused leaves the Kernel's stack as it was.
        r.0 != ENDPOINT_REFUSED ==> final(k).spec_depth() == old(k).spec_depth(),
        // 2026-11-15: and the Kernel's state with it.
        r.0 != ENDPOINT_REFUSED ==> *final(k) == *old(k),
        final(hw).hw().basepri == old(hw).hw().basepri, final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared && final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed && final(hw).hw().kernel_exceptions_level0 == old(hw).hw().kernel_exceptions_level0 && final(hw).hw().prigroup_all_preempt == old(hw).hw().prigroup_all_preempt,
        // A-P2 (2026-11-09): an accepted receive takes the oldest label of
        // the channel's label sequence and delivers that word first.
        r.0 == ENDPOINT_OK ==> recv_labels_ok(tables, *old(state), *final(state), old(hw).hw(), final(hw).hw(), arg, r.1@),
        // HW-13 (2026-11-15): the charge point of the executing Job's cycle segment is not moved.
        final(state).last_switch == old(state).last_switch,
        // R39.4, R40.4 (2026-11-21): an accepted receive delivers the
        // whole of the channel's oldest message into the receiver's memory
        // and leaves the others as they were (`recv_message_ok`).
        r.0 == ENDPOINT_OK ==> recv_message_ok(tables, *old(state), *final(state), old(hw).hw(), final(hw).hw(), arg, ptr as int),
        // As for a send: under `storage_placed` the premise holds of every
        // accepted receive.
        r.0 == ENDPOINT_OK && storage_placed(old(k), tables) ==> recv_premise(tables, arg, ptr as int),
        // A-P6, R42.3 (2026-11-21): the peer-state flag of the role. An
        // operation that reports it found it set, clears that one flag and
        // changes nothing else: no channel, no stored word, nothing of the
        // Kernel. An operation that goes ahead (any result but the report
        // and a refusal) found the flag clear, so no message is sent or
        // received by a role that has not been told. And the flags stay as
        // they are until reported.
        r.0 == ENDPOINT_PEER ==> old(state).peer_changed[spec_role_slot(arg)] && !final(state).peer_changed[spec_role_slot(arg)]
            && (forall|i: int| 0 <= i < MAX_ROLE_SLOTS && i != spec_role_slot(arg) ==> #[trigger] final(state).peer_changed[i] == old(state).peer_changed[i])
            && final(state).fifos == old(state).fifos && final(state).delivered == old(state).delivered
            && *final(k) == *old(k) && final(hw).hw() == old(hw).hw(),
        r.0 != ENDPOINT_PEER && r.0 != ENDPOINT_REFUSED ==> 0 <= spec_role_slot(arg) < MAX_ROLE_SLOTS && !old(state).peer_changed[spec_role_slot(arg)],
        r.0 != ENDPOINT_PEER ==> final(state).peer_changed == old(state).peer_changed,
        // 2026-12-04 (the audit's low finding): a receive that is refused
        // leaves every channel as it was, as a refused send does. Until
        // this date a refusal after the oldest slot was taken (a slot
        // outside the Endpoint storage, which the Config_Checker's placement
        // check excludes) lost that message.
        r.0 == ENDPOINT_REFUSED ==> (forall|c: int| 0 <= c < MAX_CHANNELS ==> #[trigger] final(state).fifos[c] == old(state).fifos[c]) && final(state).delivered == old(state).delivered,
{
    let (e, role, from, cfg) = match endpoint_args(k, tables, arg, ptr, len) {
        Some(a) => a,
        None => {
            k.fault(EV_API_MISUSE, false);
            return (ENDPOINT_REFUSED, ghost_int(0));
        }
    };
    proof {
        if storage_placed(&*k, tables) {
            lemma_placed_premise(&*k, tables, e as int, from as int, role as int, cfg.partitions[role as int] as int, ptr as int);
        }
    }
    let rs = role_slot(e, role);
    if state.peer_changed[rs] {
        state.peer_changed[rs] = false;
        return (ENDPOINT_PEER, ghost_int(0));
    }
    // The channel from `from` to `role` (task 21.7).
    let ch = channel_index(e, from, role);
    let saved = state.fifos[ch];
    let slot = match channel_pop(state, ch, cfg.capacity) {
        Some(s) => s,
        None => return (ENDPOINT_EMPTY, ghost_int(0)),
    };
    assert(from * (cfg.roles as usize) <= (MAX_ROLES - 1) * MAX_ROLES) by (nonlinear_arith)
        requires from < MAX_ROLES, (cfg.roles as usize) <= MAX_ROLES;
    let d = from * (cfg.roles as usize) + role;
    let ghost fifo_after = state.fifos[ch as int];
    let ghost before = channel_before(old(state).fifos[ch as int], cfg.capacity as int);
    match endpoint_slot(tables, &cfg, d, slot) {
        Some(src) => {
            let first = copy_out_checked(k, hw, tables, ghost_partition(&cfg, role), ptr, src, len);
            // R42.4 (audit finding 2): a delivery over a validated upward
            // edge permits one rejection report of this role against `from`.
            if cfg.validates[role][from] {
                state.delivered[ch] = true;
            }
            proof {
                let base = spec_storage_base_of(tables);
                lemma_recv_labels(base, cfg, d as int, before, fifo_after, slot as int, hw.hw(), first as int);
                assert(spec_channel_index(e as int, from as int, role as int) == ch as int);
                assert(recv_labels_ok(tables, *old(state), *state, old(hw).hw(), hw.hw(), arg, first as int));
                if message_premise(tables, e as int, d as int, ptr as int, cfg.payload as int) {
                    lemma_slot_in_channel(base, cfg, d as int, slot as int);
                    lemma_recv_messages(base, cfg, d as int, before, fifo_after, old(hw).hw().mem, hw.hw().mem, ptr as int);
                }
                assert(recv_message_ok(tables, *old(state), *state, old(hw).hw(), hw.hw(), arg, ptr as int));
            }
            (ENDPOINT_OK, ghost_int(first))
        }
        None => {
            let ghost popped = *state;
            state.fifos[ch] = saved;
            proof {
                assert(saved == old(state).fifos[ch as int]);
                assert forall|c: int| 0 <= c < MAX_CHANNELS implies #[trigger] state.fifos[c] == old(state).fifos[c] by {
                    if c != ch as int {
                        assert(state.fifos[c] == popped.fifos[c]);
                    }
                }
            }
            k.fault(EV_API_MISUSE, false);
            (ENDPOINT_REFUSED, ghost_int(0))
        }
    }
}

/// Instant 0: enables Releases (PR-34) and the compare of the first event,
/// under PRIMASK. Returns whether the Kernel entered the safe state (the
/// shell then enters `System::safe_state` with PRIMASK still set).
pub fn start_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState) -> (safe: bool)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(), final(k).task_count_spec() == old(k).task_count_spec(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), safe),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        !safe ==> basepri_matches(final(k), final(hw)) && !final(hw).hw().primask,
        arch_inv(final(k), *final(state), 0),
        records_same(*final(state), *old(state)),
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
        // The audit's low finding 22 (2026-12-06): the first stretch a
        // charge point charges begins at a reading of the cycle counter
        // taken here.
        exists|h: A, c: u32| #[trigger] h.cycle_reading(c) && final(state).last_switch == c,
        // Audit of 2026-12-22 (M6): the time base, which the shell started, is left running.
        final(hw).hw().timebase_running == old(hw).hw().timebase_running,
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    hw.apply(Action::PrimaskSet);
    state.last_switch = hw.cycles();
    let ghost h_read = *hw;
    assert(h_read.cycle_reading(state.last_switch));
    k.start();
    let ghost ha = hw.hw();
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, 0);
    }
    hw.apply(Action::Trace(TR_START, 0));
    if !safe {
        hw.apply(Action::PrimaskClear);
    }
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    safe
}

/// R16.5 (the audit's findings 8 and 9, and its contested findings A and
/// D; 2026-11-13): whether the exception frame at the process stack pointer
/// `psp` a Kernel entry was taken with lies inside the stack region of the
/// Partition whose Job was executing. Kernel_Arch reads and writes through
/// `psp` (the SVC's arguments, results and instruction; the faulting PC) and
/// takes it as the Partition's stack floor (a dispatch) only after this
/// check. A pointer the check refuses belongs to a Job that moved its stack
/// pointer out of its stack, or whose exception entry could not stack (a
/// full stack: the stacking fault is pending behind this entry).
pub open spec fn spec_psp_in_stack<T: Tables>(tables: &T, p: int, psp: int) -> bool {
    super::plan::spec_frame_in_stack(psp, spec_stack_bottom_of(tables, p), spec_stack_top_of(tables, p))
}

pub fn psp_in_stack<T: Tables>(tables: &T, state: &ArchState, psp: u32) -> (ok: bool)
    ensures ok ==> state.current_partition != 0xFF && spec_psp_in_stack(tables, state.current_partition as int, psp as int),
        !ok && state.current_partition != 0xFF ==> !spec_psp_in_stack(tables, state.current_partition as int, psp as int),
{
    let p = state.current_partition;
    if p == 0xFF {
        return false;
    }
    frame_in_stack(psp, tables.stack_bottom(p), tables.stack_top(p))
}

/// Audit finding 4 (2026-11-13): a Kernel entry other than the SVC handler
/// that ended a Job (fewer Jobs in progress than `depth_before`, the depth
/// at its start) drops a pending SVCall, which can only be the ended
/// executing Job's. Until the shells' decisions moved into the cores (the
/// same date, later) this was a function of `arch::cm4`'s shells.
///
/// Audit of 2026-12-03 (measured on the nRF52840 the same day,
/// docs/hil/findings/stack_probe_spin_2026-12-03_before.txt): it also
/// discards the faults pending behind the entry, as the SVC's stack check
/// does. When an exception entry cannot stack its frame on the Job's
/// stack, the processor enters one handler and leaves a fault pending
/// (MemManage behind an interrupt's or a fault's handler, or the Job's own
/// UsageFault or BusFault behind MemManage's: audit of 2026-12-22, H3); if
/// the handler ends the Job, the fault was then taken on the context
/// resumed, another Partition's Job or the Kernel (R16.4, R14.3).
#[inline(always)]
pub fn svc_of_ended_job_core<K: KernelOps, A: KernelArch>(k: &K, hw: &mut A, depth_before: usize)
    ensures
        final(hw).hw() == old(hw).hw(),
        k.spec_depth() < depth_before as int ==> final(hw).svc_dropped() && final(hw).stacking_discarded(),
        k.spec_depth() >= depth_before as int ==> final(hw).svc_dropped() == old(hw).svc_dropped()
            && final(hw).stacking_discarded() == old(hw).stacking_discarded(),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
{
    if k.depth() < depth_before {
        hw.svc_clear_pending();
        hw.stacking_fault_discard();
    }
}

/// The SVC handler's stack check (R16.5; the audit's findings 8 and 9 and
/// contested finding D), before anything is read or written through the
/// process stack pointer `psp`, the SVC instruction's number included.
/// `None`: the SVC was not issued by a Job on its process stack
/// (EXC_RETURN bit 2 clear: the frame is on the main stack; or no Job
/// executes), or its frame lies inside the stack region of the executing
/// Job's Partition; the SVC is served and nothing has changed. Otherwise
/// the Job has a stack violation: the Partition's fault response is
/// applied, the stacking fault pending behind this handler is discarded,
/// and the plan unwinds the ended Job.
pub fn svc_check_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, psp: u32, exc_return: u32,
) -> (r: Option<(ReturnPlan, bool)>)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-12-04: when the check reports, from what it was called with
        // alone (the shell takes its reading of the time base only then).
        r is Some <==> exc_return & 4 != 0 && old(state).current_partition != 0xFF
            && !spec_psp_in_stack(tables, old(state).current_partition as int, psp as int),
        // A1 across entries (R7, 2026-11-21): the run theorem's step, for
        // the check that passes (nothing written) and the one that reports.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r is Some && r.unwrap().1),
        r is None ==> *final(k) == *old(k) && *final(state) == *old(state) && final(hw).hw() == old(hw).hw(),
        // A frame on the process stack is read only inside the stack region
        // of the executing Job's Partition.
        r is None && exc_return & 4 != 0 && old(state).current_partition != 0xFF
            ==> spec_psp_in_stack(tables, old(state).current_partition as int, psp as int),
        r is Some ==> kentry_rel(final(k), *old(state), *final(state), r.unwrap().0 as int)
            && final(hw).hw().view == old(hw).hw().view
            && final(hw).stacking_discarded(),
        r is Some && r.unwrap().1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): a reported stack violation ends with BASEPRI
        // rewritten from the Kernel's state after the response.
        r is Some && !r.unwrap().1 ==> basepri_matches(final(k), final(hw)),
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    if exc_return & 4 == 0 || state.current_partition == 0xFF || psp_in_stack(tables, state, psp) {
        proof {
            lemma_pends_none(k, tables, old(hw).hw(), hw.hw(), no_others());
        }
        return None;
    }
    let (hop, safe) = stack_violation_core(k, hw, tables, state, EXECUTING_JOB);
    hw.stacking_fault_discard();
    proof {
        lemma_pends_within(k, tables, old(hw).hw(), old(hw).hw(), hw.hw(), hw.hw(), no_others(), no_others());
    }
    Some((hop, safe))
}

/// Whether the stacked PC of a faulting context may be read for the fault
/// record (R14.3; the audit's contested finding A): the frame at `frame`
/// was stacked (no CFSR.MSTKERR, bit 4: the fault is not this entry's own
/// stacking failure) and, on the process stack, lies inside the stack
/// region of the executing Job's Partition.
pub fn fault_frame_readable<T: Tables>(tables: &T, state: &ArchState, cfsr: u32, frame: u32, exc_return: u32) -> (ok: bool)
    ensures
        ok ==> cfsr & 0x10 == 0,
        ok && exc_return & 4 != 0 ==> state.current_partition != 0xFF
            && spec_psp_in_stack(tables, state.current_partition as int, frame as int),
{
    if cfsr & 0x10 != 0 {
        return false;
    }
    if exc_return & 4 != 0 {
        return psp_in_stack(tables, state, frame);
    }
    true
}

/// The response to a process stack pointer outside the Partition's stack
/// region: a stack violation of the executing Job's Partition (R16.5,
/// R14.3; a Kernel fault when no Job executes), recorded and answered with
/// the Partition's fault response, and the unwind plan of the Job that
/// response ended. Nothing is read or written through the pointer.
///
/// `of` is `EXECUTING_JOB` for that case. Otherwise it is a Task (the
/// chain case of the audit's finding of 2026-12-03, closed 2026-12-04): a
/// dispatch of Task `of` into a Partition P whose stack has no room left
/// for the new Job's frame, when the Job that used it up is not the one
/// this entry preempted (a Job of P left its stack pointer within a frame
/// of the bottom of P's stack region, a Job of another Partition preempted
/// it, and now a Task of P is to be dispatched: P's floor is that low
/// pointer). It is a stack violation of P, recorded against `of` and
/// answered with P's fault response whether or not a Job of P is executing
/// (`KernelOps::fault_of`), not a Kernel fault into the safe state, which
/// stopped every Partition for one Partition's stack exhaustion. The ended
/// Jobs of P keep their part of P's stack until their unwinds restore the
/// floor, as every ended Job below the top does; a Release of P made
/// before then meets this response again.
pub fn stack_violation_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, of: u8) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(), final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        !r.1 ==> basepri_matches(final(k), final(hw)),
        r.1 ==> final(hw).hw().basepri == 0,
        super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        ended_plan(final(k), old(k), *final(state), r.0 as int),
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    hw.apply(Action::Trace(TR_INVALID, 2));
    let depth_before = k.depth();
    if of == EXECUTING_JOB {
        k.fault(EV_STACK_VIOLATION, false);
    } else {
        k.fault_of(EV_STACK_VIOLATION, of);
    }
    let ghost ha = hw.hw();
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    let hop = end_plan_core(k, state, depth_before, gk0, gs0);
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, hop as int);
    }
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    (hop, safe)
}

/// The record of level `l` is the one of the Job at position `i` of the
/// Kernel's preemption stack: active, for that Task, and naming the Task
/// below it as the Job it preempted (0xFF at the bottom).
pub open spec fn record_at<K: KernelOps>(k: &K, state: ArchState, i: int, l: int) -> bool {
    &&& state.levels[l].active
    &&& state.levels[l].task as int == k.spec_stack(i)
    &&& state.levels[l].previous_task as int == (if i == 0 { 0xFF } else { k.spec_stack(i - 1) })
}

/// Kernel_Arch's level records correspond one to one to the Kernel's
/// preemption stack: every Job in progress has its record, and every active
/// record is the record of a Job in progress (none for a Job the Kernel no
/// longer holds). The order is the stack's: Priorities rise strictly along
/// it (`Sched::inv`) and a record's index is its Task's Priority.
///
/// Established as an invariant of the entry cores on 2026-11-13 (the review
/// of the audit fixes): `arch_inv` below is required and ensured by every
/// entry core, and `lemma_arch_matches` derives this predicate from it
/// whenever no unwind is owed. Inside a Kernel entry, from a transition that
/// ends Jobs to the unwinds that follow, the records run ahead of the stack;
/// `arch_inv` states that intermediate form with the stubs' unwind plans.
pub open spec fn arch_matches<K: KernelOps>(k: &K, state: ArchState) -> bool {
    &&& forall|i: int| 0 <= i < k.spec_depth() ==> #[trigger] has_record(k, state, i)
    &&& forall|l: int| 0 <= l < 8 && state.levels[l].active ==> #[trigger] is_held(k, state, l)
}

/// The Job at position `i` of the Kernel's stack has its level record.
pub open spec fn has_record<K: KernelOps>(k: &K, state: ArchState, i: int) -> bool {
    exists|l: int| 0 <= l < 8 && #[trigger] record_at(k, state, i, l)
}

/// The record of level `l` is the record of a Job the Kernel holds.
pub open spec fn is_held<K: KernelOps>(k: &K, state: ArchState, l: int) -> bool {
    exists|i: int| 0 <= i < k.spec_depth() && #[trigger] record_at(k, state, i, l)
}

/// The ghost chain's entry `i` and its level record: the record at level
/// `chain_levels[i]` is active, of Task `chain[i]`, names the entry below as
/// the Job it preempted (0xFF at the bottom), carries a dispatch vector's
/// exception number, and sits at the level of its Task's Priority.
pub open spec fn link_ok<K: KernelOps>(k: &K, state: ArchState, i: int) -> bool {
    let c = state.chain@;
    let l = state.chain_levels@[i];
    &&& 1 <= l < 8
    &&& 0 <= c[i] < 0xFF
    &&& l == k.spec_prio()[c[i]]
    &&& state.levels[l].active
    &&& state.levels[l].task as int == c[i]
    &&& state.levels[l].previous_task as int == (if i == 0 { 0xFF } else { c[i - 1] })
    &&& state.levels[l].exception_number != 0
    &&& state.levels[l].exception_number <= 0x1FF
    // The record's Partition is its Task's, and the Partition it names as
    // preempted is the Partition of the entry below (none at the bottom).
    &&& state.levels[l].partition as int == k.spec_part()[c[i]]
    &&& state.levels[l].partition != 0xFF
    &&& state.levels[l].previous_partition as int == (if i == 0 { 0xFF } else { k.spec_part()[c[i - 1]] })
}

/// Level `l` is the level of an entry of the ghost chain.
pub open spec fn in_chain(state: ArchState, l: int) -> bool {
    exists|i: int| 0 <= i < state.chain_levels@.len() && (#[trigger] state.chain_levels@[i]) == l
}

/// The ghost chain (`ArchState::chain`, the Tasks of the Jobs dispatched and
/// not yet unwound, in dispatch order, with their levels) describes the
/// level records exactly, and the Kernel's preemption stack is a prefix of
/// it: the entries beyond the stack's depth are the Jobs the Kernel has
/// ended and Kernel_Arch has not yet unwound. Opaque: the entry cores use
/// it through the lemmas below.
#[verifier::opaque]
pub open spec fn chain_ok<K: KernelOps>(k: &K, state: ArchState) -> bool {
    let c = state.chain@;
    let cl = state.chain_levels@;
    &&& c.len() == cl.len()
    &&& k.spec_depth() <= c.len()
    &&& forall|i: int| #![trigger c[i]] #![trigger k.spec_stack(i)] 0 <= i < k.spec_depth() ==> c[i] == k.spec_stack(i)
    &&& forall|i: int| 0 <= i < c.len() ==> #[trigger] link_ok(k, state, i)
    &&& forall|i: int, j: int| 0 <= i < j < cl.len() ==> #[trigger] cl[i] < #[trigger] cl[j]
    &&& forall|l: int| 0 <= l < 8 && state.levels[l].active ==> #[trigger] in_chain(state, l)
    // The Partition Kernel_Arch takes as executing is the Partition of the
    // last Job dispatched and not yet unwound, or none.
    &&& state.current_partition as int == (if c.len() == 0 { 0xFF } else { k.spec_part()[c.last()] })
}

/// The exception number of the last chain entry's level record: the level
/// an unwind takes next.
pub open spec fn top_exc(state: ArchState) -> int {
    state.levels[state.chain_levels@.last()].exception_number as int
}

/// The invariant of the entry cores (the review of the audit fixes,
/// 2026-11-13). `hop` is the unwind plan the core hands its stub: 0 between
/// Kernel entries. The chain is exact (`chain_ok`); it is longer than the
/// Kernel's stack exactly while an unwind is planned (`hop`) or owed
/// (`pending_unwind`, 5.8a), and the planned or owed exception number is
/// that of the topmost record, which is the next one to unwind.
pub open spec fn arch_inv<K: KernelOps>(k: &K, state: ArchState, hop: int) -> bool {
    let m = state.chain@.len() as int;
    let d = k.spec_depth();
    &&& chain_ok(k, state)
    &&& hop != 0 ==> m > d && hop == top_exc(state)
    &&& hop == 0 ==> (m > d <==> state.pending_unwind != 0)
    &&& state.pending_unwind != 0 ==> m > d && state.pending_unwind as int == top_exc(state)
}

/// An observation of the time base (`observe_core`) keeps the entry cores'
/// invariant: it reads nothing the observation changes.
pub proof fn lemma_arch_inv_observed<K: KernelOps>(k0: &K, k1: &K, state: ArchState, hop: int)
    requires k1.spec_observed(k0), arch_inv(k0, state, hop),
    ensures arch_inv(k1, state, hop),
{
    k1.lemma_observed(k0);
    reveal(chain_ok);
    assert forall|i: int| 0 <= i < state.chain@.len() implies #[trigger] link_ok(k1, state, i) by {
        assert(link_ok(k0, state, i));
    }
}

/// The level records and the ghost chain of `a` are those of `b` (the owed
/// unwind may differ): what an entry that neither dispatches nor unwinds
/// leaves of them.
pub open spec fn records_same(a: ArchState, b: ArchState) -> bool {
    &&& a.levels == b.levels
    &&& a.current_partition == b.current_partition
    &&& a.chain@ == b.chain@
    &&& a.chain_levels@ == b.chain_levels@
}

/// What a Kernel entry that neither dispatches nor unwinds hands its stub
/// (the SVC, fault and timer handlers; `arch::cm4::stub_model`): the
/// invariant with its plan, and the records as they were.
pub open spec fn kentry_rel<K: KernelOps>(k1: &K, s0: ArchState, s1: ArchState, hop: int) -> bool {
    &&& arch_inv(k1, s1, hop)
    &&& records_same(s1, s0)
}

/// A dispatch added one entry to the chain, wrote that entry's level record
/// with the EXC_RETURN value of the entry (`exc_return`), and left every
/// other record alone.
pub open spec fn dispatched(s0: ArchState, s1: ArchState, exc_return: int) -> bool {
    let level = s1.chain_levels@.last();
    &&& s1.chain@.len() == s0.chain@.len() + 1
    &&& s1.chain@.drop_last() == s0.chain@
    &&& s1.chain_levels@.drop_last() == s0.chain_levels@
    &&& 0 <= level < 8
    &&& forall|l: int| 0 <= l < 8 && l != level ==> s1.levels[l] == s0.levels[l]
    &&& s1.levels[level].exc_return as int == exc_return
}

/// What `irq_entry_core` hands the dispatch stub when it does not enter the
/// safe state (`arch::cm4::stub_model`).
pub open spec fn irq_rel<K: KernelOps>(k1: &K, s0: ArchState, s1: ArchState, exc_return: u32, plan: DispatchPlan) -> bool {
    &&& arch_inv(k1, s1, plan.hop as int)
    &&& plan.psp == 0 ==> records_same(s1, s0)
    &&& plan.psp != 0 ==> plan.hop == 0 && dispatched(s0, s1, exc_return as int)
            && plan.control == CONTROL_JOB && plan.exc_return == EXC_RETURN_THREAD_PSP
    // An entry taken from Handler mode (at a dispatch stub's entry
    // instruction, 5.8a) neither dispatches nor unwinds.
    &&& WINDOW_DEFER && exc_return & 0x8 == 0 ==> plan.psp == 0 && plan.hop == 0
}

/// The unwind of the topmost record removed the chain's last entry, changed
/// no other record, and returns that record's preempted context.
pub open spec fn unwound(s0: ArchState, s1: ArchState, psp: u32, control: u32, exc_return: u32) -> bool {
    let top = s0.chain_levels@.last();
    &&& s1.chain@ == s0.chain@.drop_last()
    &&& s1.chain_levels@ == s0.chain_levels@.drop_last()
    &&& forall|l: int| 0 <= l < 8 && l != top ==> s1.levels[l] == s0.levels[l]
    &&& psp == s0.levels[top].psp
    &&& control == s0.levels[top].control
    &&& exc_return == s0.levels[top].exc_return
}

/// What `epilogue_core` hands `rsk_unwind` when it does not enter the safe
/// state (`arch::cm4::stub_model`).
pub open spec fn epi_rel<K: KernelOps>(k1: &K, s0: ArchState, s1: ArchState, r: (u32, u32, u32, ReturnPlan)) -> bool {
    &&& arch_inv(k1, s1, r.3 as int)
    &&& unwound(s0, s1, r.0, r.1, r.2)
    &&& r.3 == 0 ==> s1.pending_unwind == 0 && arch_matches(k1, s1)
}

/// A planned unwind names an exception number: non-zero and within the
/// nine bits of IPSR, so that `epilogue_core`'s mask leaves it as it is.
pub proof fn lemma_plan_number<K: KernelOps>(k: &K, state: ArchState, hop: int)
    requires k.inv(), arch_inv(k, state, hop), hop != 0,
    ensures 0 < hop <= 0x1FF, ((hop as u32) & 0x1FF) as int == hop, state.chain@.len() > 0,
{
    reveal(chain_ok);
    k.lemma_stack_rising();
    assert(link_ok(k, state, state.chain@.len() - 1));
    let h = hop as u32;
    assert(h <= 0x1FF ==> h & 0x1FF == h) by (bit_vector);
}

/// A chain entry below the last has another level than the last's.
pub proof fn lemma_level_below_top<K: KernelOps>(k: &K, state: ArchState, i: int)
    requires chain_ok(k, state), 0 <= i < state.chain_levels@.len() - 1,
    ensures state.chain_levels@[i] != state.chain_levels@.last(), state.chain@.len() == state.chain_levels@.len(),
{
    reveal(chain_ok);
    assert(state.chain_levels@[i] < state.chain_levels@[state.chain_levels@.len() - 1]);
}

/// The MPU view loaded is the view of the Partition Kernel_Arch takes as
/// executing, while a Job is dispatched and not yet unwound (A6; the idle
/// activity runs privileged under the background map, whatever view stays
/// loaded).
pub open spec fn view_matches<A: KernelArch>(state: ArchState, hw: &A) -> bool {
    state.chain@.len() > 0 ==> hw.hw().view == Some(state.current_partition as int)
}

/// With nothing owed, the Partition Kernel_Arch takes as executing and the
/// MPU view loaded are those of the Kernel's executing Job; with no Job in
/// progress Kernel_Arch takes none as executing (2026-11-13).
pub proof fn lemma_executing_partition<K: KernelOps, A: KernelArch>(k: &K, state: ArchState, hw: &A)
    requires k.inv(), arch_inv(k, state, 0), state.pending_unwind == 0, view_matches(state, hw),
    ensures
        k.spec_depth() == 0 ==> state.current_partition == 0xFF,
        k.spec_depth() > 0 ==> state.current_partition as int == k.spec_part()[crate::arch::bound::top_task(k)]
            && state.current_partition != 0xFF
            && hw.hw().view == Some(k.spec_part()[crate::arch::bound::top_task(k)]),
{
    reveal(chain_ok);
    k.lemma_stack_rising();
    if k.spec_depth() > 0 {
        let m = state.chain@.len() as int;
        assert(link_ok(k, state, m - 1));
        assert(state.chain@[m - 1] == k.spec_stack(m - 1));
    }
}

/// The plan of a Kernel entry that dispatched nothing: the topmost record's
/// exception number when the entry ended a Job, else 0.
pub open spec fn ended_plan<K: KernelOps>(k: &K, k0: &K, state: ArchState, hop: int) -> bool {
    if k.spec_depth() < k0.spec_depth() { hop != 0 && hop == top_exc(state) } else { hop == 0 }
}

/// Kernel_Arch's state at boot: no level record active, nothing owed.
pub open spec fn arch_fresh(state: ArchState) -> bool {
    &&& forall|l: int| 0 <= l < 8 ==> !(#[trigger] state.levels[l]).active
    &&& state.chain@.len() == 0
    &&& state.chain_levels@.len() == 0
    &&& state.pending_unwind == 0
    &&& state.current_partition == 0xFF
}

/// With no Job in progress, the boot state satisfies the invariant.
pub proof fn lemma_fresh<K: KernelOps>(k: &K, state: ArchState)
    requires k.spec_depth() == 0, arch_fresh(state),
    ensures arch_inv(k, state, 0),
{
    reveal(chain_ok);
}

/// The chain is at least as long as the Kernel's stack.
pub proof fn lemma_chain_len<K: KernelOps>(k: &K, state: ArchState)
    requires chain_ok(k, state),
    ensures k.spec_depth() <= state.chain@.len(), state.chain@.len() == state.chain_levels@.len(),
{
    reveal(chain_ok);
}

/// Chain entry `i` and its level record.
pub proof fn lemma_link<K: KernelOps>(k: &K, state: ArchState, i: int)
    requires chain_ok(k, state), 0 <= i < state.chain@.len(),
    ensures link_ok(k, state, i), k.spec_depth() <= state.chain@.len(), state.chain@.len() == state.chain_levels@.len(),
{
    reveal(chain_ok);
}

/// Chain entry `i` below the Kernel's depth is the stack's entry `i`.
pub proof fn lemma_on_stack<K: KernelOps>(k: &K, state: ArchState, i: int)
    requires chain_ok(k, state), 0 <= i < k.spec_depth(),
    ensures i < state.chain@.len(), state.chain@[i] == k.spec_stack(i),
{
    reveal(chain_ok);
}

/// `chain_ok` depends on the records, the chain and the Kernel's stack only,
/// and survives Jobs ending.
pub proof fn lemma_chain_frame<K: KernelOps>(k: &K, k0: &K, state: ArchState, s0: ArchState)
    requires
        chain_ok(k0, s0),
        crate::arch::bound::stack_prefix(k, k0),
        state.levels == s0.levels, state.chain@ == s0.chain@, state.chain_levels@ == s0.chain_levels@,
        state.current_partition == s0.current_partition,
    ensures chain_ok(k, state),
{
    reveal(chain_ok);
    assert forall|i: int| 0 <= i < state.chain@.len() implies #[trigger] link_ok(k, state, i) by {
        assert(link_ok(k0, s0, i));
    }
    assert forall|l: int| 0 <= l < 8 && state.levels[l].active implies #[trigger] in_chain(state, l) by {
        assert(in_chain(s0, l));
    }
}

/// The greatest active level (`top_active`) is the last chain entry's.
pub proof fn lemma_top_active<K: KernelOps>(k: &K, state: ArchState, level: int)
    requires
        chain_ok(k, state), state.chain@.len() > 0, 0 <= level < 8,
        level != 0 ==> state.levels[level].active,
        forall|i: int| level < i < 8 ==> !state.levels[i].active,
    ensures level == state.chain_levels@.last(), level != 0,
{
    reveal(chain_ok);
    let cl = state.chain_levels@;
    let m = cl.len() as int;
    assert(link_ok(k, state, m - 1));
    assert(cl[m - 1] <= level);
    assert(in_chain(state, level));
    let i = choose|i: int| 0 <= i < cl.len() && (#[trigger] cl[i]) == level;
    if i < m - 1 {
        assert(cl[i] < cl[m - 1]);
    }
}

/// A Kernel entry that leaves the records alone, ends Jobs from the top of
/// the stack only, and plans by `ended_plan` keeps the invariant.
pub proof fn lemma_kernel_entry<K: KernelOps>(k: &K, k0: &K, state: ArchState, s0: ArchState, hop: int)
    requires
        arch_inv(k0, s0, 0),
        crate::arch::bound::stack_prefix(k, k0),
        super::plan::arch_frame(state, s0),
        ended_plan(k, k0, state, hop),
    ensures arch_inv(k, state, hop),
{
    reveal(chain_ok);
    lemma_chain_frame(k, k0, state, s0);
}

/// With no unwind planned or owed, the invariant is the one-to-one
/// correspondence of the level records and the Kernel's preemption stack.
pub proof fn lemma_arch_matches<K: KernelOps>(k: &K, state: ArchState)
    requires arch_inv(k, state, 0), state.pending_unwind == 0,
    ensures arch_matches(k, state),
{
    reveal(chain_ok);
    assert forall|i: int| 0 <= i < k.spec_depth() implies #[trigger] has_record(k, state, i) by {
        assert(link_ok(k, state, i));
        assert(state.chain@[i] == k.spec_stack(i));
        if i > 0 {
            assert(state.chain@[i - 1] == k.spec_stack(i - 1));
        }
        assert(record_at(k, state, i, state.chain_levels@[i]));
    }
    assert forall|l: int| 0 <= l < 8 && state.levels[l].active implies #[trigger] is_held(k, state, l) by {
        assert(in_chain(state, l));
        let i = choose|i: int| 0 <= i < state.chain_levels@.len() && (#[trigger] state.chain_levels@[i]) == l;
        assert(link_ok(k, state, i));
        assert(state.chain@[i] == k.spec_stack(i));
        if i > 0 {
            assert(state.chain@[i - 1] == k.spec_stack(i - 1));
        }
        assert(record_at(k, state, i, l));
    }
}

/// A dispatch from a state with nothing to unwind: the chain and the
/// records gain the dispatched Job's entry, above every other.
pub proof fn lemma_push<K: KernelOps>(k: &K, k0: &K, state: ArchState, s0: ArchState, t: int, level: int)
    requires
        k.inv(), chain_ok(k0, s0), s0.chain@.len() == k0.spec_depth(),
        k.spec_prio() == k0.spec_prio(),
        k.spec_depth() == k0.spec_depth() + 1,
        forall|i: int| 0 <= i < k0.spec_depth() ==> k.spec_stack(i) == k0.spec_stack(i),
        k.spec_stack(k0.spec_depth()) == t,
        1 <= level < 8, level == k.spec_prio()[t],
        state.chain@ == s0.chain@.push(t), state.chain_levels@ == s0.chain_levels@.push(level),
        forall|l: int| 0 <= l < 8 && l != level ==> state.levels[l] == s0.levels[l],
        state.levels[level].active, state.levels[level].task as int == t,
        state.levels[level].previous_task as int == crate::arch::bound::top_task(k0),
        state.levels[level].exception_number != 0, state.levels[level].exception_number <= 0x1FF,
        k.spec_part() == k0.spec_part(),
        state.levels[level].partition as int == k.spec_part()[t], state.levels[level].partition != 0xFF,
        state.levels[level].previous_partition == s0.current_partition,
        state.current_partition == state.levels[level].partition,
    ensures chain_ok(k, state), state.chain@.len() == k.spec_depth(),
{
    reveal(chain_ok);
    let m = s0.chain@.len() as int;
    let cl0 = s0.chain_levels@;
    k.lemma_stack_rising();
    assert(0 <= k.spec_stack(m) < k.task_count_spec());
    // The new level is above every chain entry's.
    assert forall|i: int| 0 <= i < m implies (#[trigger] cl0[i]) < level by {
        assert(link_ok(k0, s0, m - 1));
        assert(s0.chain@[m - 1] == k0.spec_stack(m - 1));
        assert(k.spec_prio()[k.spec_stack(m - 1)] < k.spec_prio()[k.spec_stack(m)]);
        if i < m - 1 {
            assert(cl0[i] < cl0[m - 1]);
        }
    }
    assert forall|i: int| 0 <= i < state.chain@.len() implies #[trigger] link_ok(k, state, i) by {
        if i < m {
            assert(link_ok(k0, s0, i));
            assert(cl0[i] < level);
        }
    }
    assert forall|i: int, j: int| 0 <= i < j < state.chain_levels@.len()
        implies (#[trigger] state.chain_levels@[i]) < (#[trigger] state.chain_levels@[j]) by {
        if j < m {
            assert(cl0[i] < cl0[j]);
        } else {
            assert(cl0[i] < level);
        }
    }
    assert forall|l: int| 0 <= l < 8 && state.levels[l].active implies #[trigger] in_chain(state, l) by {
        if l == level {
            assert(state.chain_levels@[m] == l);
        } else {
            assert(in_chain(s0, l));
            let i = choose|i: int| 0 <= i < cl0.len() && (#[trigger] cl0[i]) == l;
            assert(state.chain_levels@[i] == l);
        }
    }
    assert forall|i: int| #![trigger state.chain@[i]] #![trigger k.spec_stack(i)] 0 <= i < k.spec_depth() implies state.chain@[i] == k.spec_stack(i) by {
        if i < m {
            assert(s0.chain@[i] == k0.spec_stack(i));
        }
    }
}

/// An unwind of the topmost record: the chain loses its last entry.
pub proof fn lemma_pop<K: KernelOps>(k: &K, state: ArchState, s0: ArchState)
    requires
        k.inv(), chain_ok(k, s0), s0.chain@.len() > k.spec_depth(),
        state.chain@ == s0.chain@.drop_last(), state.chain_levels@ == s0.chain_levels@.drop_last(),
        forall|l: int| 0 <= l < 8 && l != s0.chain_levels@.last() ==> state.levels[l] == s0.levels[l],
        !state.levels[s0.chain_levels@.last()].active,
        state.current_partition == s0.levels[s0.chain_levels@.last()].previous_partition,
    ensures chain_ok(k, state),
{
    reveal(chain_ok);
    let m = s0.chain@.len() as int;
    let cl0 = s0.chain_levels@;
    k.lemma_stack_rising();
    assert(m == cl0.len());
    assert(state.chain@.len() == m - 1);
    assert(state.chain_levels@.len() == m - 1);
    assert(link_ok(k, s0, m - 1));
    if m - 1 > 0 {
        assert(state.chain@.last() == s0.chain@[m - 2]);
    }
    assert forall|i: int| 0 <= i < state.chain@.len() implies #[trigger] link_ok(k, state, i) by {
        assert(link_ok(k, s0, i));
        assert(cl0[i] < cl0[m - 1]);
    }
    assert forall|i: int, j: int| 0 <= i < j < state.chain_levels@.len()
        implies (#[trigger] state.chain_levels@[i]) < (#[trigger] state.chain_levels@[j]) by {
        assert(cl0[i] < cl0[j]);
    }
    assert forall|l: int| 0 <= l < 8 && state.levels[l].active implies #[trigger] in_chain(state, l) by {
        assert(in_chain(s0, l));
        let i = choose|i: int| 0 <= i < cl0.len() && (#[trigger] cl0[i]) == l;
        assert(state.chain_levels@[i] == l);
    }
    assert forall|i: int| #![trigger state.chain@[i]] #![trigger k.spec_stack(i)] 0 <= i < k.spec_depth() implies state.chain@[i] == k.spec_stack(i) by {
        assert(s0.chain@[i] == k.spec_stack(i));
    }
}

/// Two chain entries name different Tasks (their levels differ, and a level
/// is its Task's Priority).
pub proof fn lemma_chain_distinct<K: KernelOps>(k: &K, state: ArchState, i: int, j: int)
    requires chain_ok(k, state), 0 <= i < j < state.chain@.len(),
    ensures state.chain@[i] != state.chain@[j],
{
    reveal(chain_ok);
    assert(link_ok(k, state, i));
    assert(link_ok(k, state, j));
    assert(state.chain_levels@[i] < state.chain_levels@[j]);
}

/// After a transition that may have ended Jobs (`depth_before` is the
/// Kernel's depth before it): the unwind plan naming the exception number of
/// the topmost active level record, or 0 when no Job ended. `k0` and `s0`
/// are the Kernel and Kernel_Arch states at the entry.
fn end_plan_core<K: KernelOps>(k: &K, state: &ArchState, depth_before: usize, Ghost(k0): Ghost<K>, Ghost(s0): Ghost<ArchState>) -> (hop: ReturnPlan)
    requires
        k.inv(), chain_ok(&k0, s0),
        crate::arch::bound::stack_prefix(k, &k0),
        super::plan::arch_frame(*state, s0),
        depth_before as int == k0.spec_depth(),
    ensures chain_ok(k, *state), ended_plan(k, &k0, *state, hop as int),
{
    proof {
        lemma_chain_frame(k, &k0, *state, s0);
    }
    if k.depth() < depth_before {
        let level = top_active(&state.levels);
        proof {
            lemma_chain_len(&k0, s0);
            lemma_top_active(k, *state, level as int);
            lemma_link(k, *state, state.chain@.len() - 1);
        }
        state.levels[level].exception_number as u32
    } else {
        0
    }
}

/// The dispatch of Task `t` from the stub of exception number `n`, with
/// nothing owed and the Task found eligible: decides what can refuse the
/// dispatch, starts the Job in the Kernel, writes its level record and its
/// initial frame, loads its Partition's view, and plans the return to it.
/// Without a dispatch (a refusal: the safe state) the records are untouched.
#[inline(always)]
fn dispatch_job_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState,
    n: u16, t: u8, psp: u32, control: u32, exc_return: u32,
) -> (r: (DispatchPlan, bool))
    requires
        old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0), old(state).pending_unwind == 0,
        n != 0, n <= 0x1FF, (t as int) < old(k).task_count_spec(),
        // 2026-12-04: the caller has checked the preempted Job's stack
        // pointer (`dispatch_vector_core`), which this dispatch takes as
        // its Partition's floor.
        old(state).current_partition != 0xFF && (exc_return & 0xC) == 0xC
            ==> spec_psp_in_stack(tables, old(state).current_partition as int, psp as int),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        r.0.psp != 0 ==> r.0.control == CONTROL_JOB && r.0.exc_return == EXC_RETURN_THREAD_PSP
            && r.0.psp % 8 == 0 && r.0.hop == 0 && !r.1
            && final(hw).hw().view.is_some() && basepri_matches(final(k), final(hw))
            && view_matches(*final(state), final(hw))
            && arch_inv(final(k), *final(state), 0)
            && dispatched(*old(state), *final(state), exc_return as int),
        // R11.7, R11.1 (2026-11-17): the floating-point access requested
        // for the dispatched Job is its Task's declaration.
        // (Audit of 2026-12-20, low; reworded 2026-12-22.) What is proven
        // is the value of the model's flag `HwModel::fpu_access`: the
        // request made at this point is the Task's declaration. The flag
        // has no register: `hw::fpu_set_access` writes nothing and CPACR
        // grants the coprocessors to every Job (`fpu_configure_eager`). That
        // a Task not declared FPU-using executes no floating-point
        // instruction is the Link_Checker's scan of its code (PR-31), and
        // that its registers are kept from another Job's is the frame with
        // the floating-point state stacked at every exception entry
        // (R11.2, HW-10); neither is this clause.
        r.0.psp != 0 ==> final(hw).hw().fpu_access == old(k).spec_fpu()[t as int],
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): with or without a dispatch, the entry ends with
        // BASEPRI rewritten from the Kernel's state (a refusal is a Kernel
        // fault, applied before the return).
        !r.1 ==> basepri_matches(final(k), final(hw)),
        r.0.psp != 0 ==> final(k).spec_depth() == old(k).spec_depth() + 1
            && exists|l: int| 0 <= l < 8 && #[trigger] final(state).levels[l].active
                && final(state).levels[l].task as int == crate::arch::bound::top_task(final(k))
                && final(state).levels[l].previous_task as int == crate::arch::bound::top_task(old(k)),
        final(k).spec_depth() >= old(k).spec_depth(),
        // A refusal: nothing of the records or the view changes.
        r.0.psp == 0 ==> r.0.hop == 0 && kentry_rel(final(k), *old(state), *final(state), 0)
            && final(state).pending_unwind == 0
            && final(hw).hw().view == old(hw).hw().view,
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A6 at the return to a Job (2026-11-26): the view loaded is the view
        // of the dispatched Job's Partition, the Job the Kernel now executes.
        r.0.psp != 0 ==> final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        // A4 at the entries (2026-11-26): no vector is pended but the
        // selection's and, from Thread mode, this vector again (`own_vector`).
        !r.1 ==> pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), own_vector(n as int, exc_return)),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let no_change = DispatchPlan { psp: 0, control, exc_return, hop: 0 };
    let preempted = charge_point(hw, state);
    let previous_partition = state.current_partition;
    if previous_partition != 0xFF && (previous_partition as usize) < MAX_FLOORS && (exc_return & 0xC) == 0xC {
        // The preempted context is a Job in Thread mode on the PSP:
        // its live stack pointer (below its stacked frame, HW-06)
        // is the floor of its Partition's stack from here on.
        state.floor[previous_partition as usize] = psp;
    }
    // The Job whose context this dispatch preempts (lead 2.1).
    let previous_task = match k.top() {
        Some(u) => u,
        None => 0xFF,
    };
    // Everything that can refuse the dispatch is decided before the
    // Kernel starts the Job, so that a Job the Kernel holds always
    // has its level record (the review of the audit fixes,
    // 2026-11-13: until then a refusal after `Kernel::dispatch` left
    // a Job in progress without a record on the way to the safe
    // state).
    let info = k.job_info(t);
    let level = info.priority as usize;
    if (info.partition as usize) >= MAX_FLOORS {
        // More Partitions than `ArchState` keeps floors for: a
        // configuration the Generator rejects and `Bound::validate`
        // refuses at boot (`MAX_PARTITIONS`, since 2026-12-04); the
        // backstop is a Kernel fault into the safe state.
        k.fault(EV_HARDFAULT, true);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
            lemma_pends_applied_kept(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (no_change, safe);
    }
    let floor_before = state.floor[info.partition as usize];
    // The frame is 8-byte aligned and inside the Partition's stack
    // region (`plan_frame`); the Link_Checker's stack bound (R37.2)
    // excludes the overflow case, and the backstop is a Kernel fault
    // into the safe state (R16.5).
    // A frame address of 0 is the plan's "no dispatch" (the stub tests
    // it), so it is refused like an overflow: no stack lies at
    // address 0 on a Target, and the stub and the Kernel can then
    // never disagree on whether a Job was started.
    let frame = match plan_frame(floor_before, tables.stack_bottom(info.partition), tables.stack_top(info.partition)) {
        Some(frame) => frame,
        None => 0,
    };
    if frame == 0 {
        k.fault(EV_HARDFAULT, true);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
            lemma_pends_applied_kept(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (no_change, safe);
    }
    let depth_before = k.depth();
    k.dispatch(t, preempted);
    if k.depth() == depth_before {
        // The Kernel refused the dispatch of a Task it found eligible
        // (before instant 0): nothing to record or to return to.
        k.fault(EV_HARDFAULT, true);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
            lemma_pends_applied_kept(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (no_change, safe);
    }
    let ghost s1 = *state;
    state.levels[level] = LevelRecord {
        exception_number: n,
        task: t,
        partition: info.partition,
        psp,
        control,
        exc_return,
        floor_before,
        previous_partition,
        previous_task,
        active: true,
    };
    state.floor[info.partition as usize] = frame;
    hw.apply(Action::WriteFrame(frame, tables.task_entry_address(t)));
    let view = *k.partition_view(info.partition);
    hw.apply(Action::LoadView(info.partition, view));
    state.current_partition = info.partition;
    // The ghost chain gains the dispatched Job's entry.
    state.chain = ghost_seq_push_u8(&state.chain, t);
    state.chain_levels = ghost_seq_push_usize(&state.chain_levels, level);
    proof {
        // Reached with no unwind owed (an owed one was consumed or
        // the vector deferred above), so the chain was the stack.
        assert(s0.pending_unwind == 0);
        lemma_chain_len(&k0, s0);
        assert(s0.chain@.len() == k0.spec_depth());
        lemma_chain_frame(&k0, &k0, s1, s0);
        lemma_push(k, &k0, *state, s1, t as int, level as int);
    }
    // The dispatched Job is the executing one, so its level or the
    // System_Ceiling is `basepri_now` (A1).
    hw.apply(Action::SetBasepri(k.basepri_now()));
    match k.next_compare() {
        Some(at) => arm_compare(hw, at),
        None => {}
    }
    hw.apply(Action::FpuAccess(info.fpu));
    // The frame is 8-byte aligned (`plan_frame`); the Task index
    // rides in its low bits for the trace.
    hw.apply(Action::Trace(TR_DISPATCH, frame | (t as u32 & 7)));
    proof {
        // The record written above is the dispatched Job's.
        assert(k.spec_depth() == old(k).spec_depth() + 1);
        assert(crate::arch::bound::top_task(k) == t as int);
        assert(state.levels[level as int].active && state.levels[level as int].task as int == crate::arch::bound::top_task(k)
            && state.levels[level as int].previous_task as int == crate::arch::bound::top_task(old(k)));
        assert(state.chain@.drop_last() =~= s0.chain@);
        assert(state.chain_levels@.drop_last() =~= s0.chain_levels@);
        assert(state.chain_levels@.last() == level as int);
        assert(dispatched(s0, *state, exc_return as int));
        lemma_pends_kept(k, tables, old(hw).hw(), hw.hw(), own_vector(n as int, exc_return));
    }
    (DispatchPlan { psp: frame, control: CONTROL_JOB, exc_return: EXC_RETURN_THREAD_PSP, hop: 0 }, false)
}

/// A dispatch vector's entry (the `Binding::Dispatch` arm of
/// `irq_entry_core`): an owed unwind is consumed, a vector taken at another
/// stub's entry instruction is deferred (5.8a), a stale pending bit or a
/// stack violation dispatches nothing, and otherwise the Job is dispatched
/// (`dispatch_job_core`).
#[inline(always)]
fn dispatch_vector_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState,
    n: u16, t: u8, psp: u32, control: u32, exc_return: u32,
) -> (r: (DispatchPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0), view_matches(*old(state), old(hw)), n <= 0x1FF,
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending (kept by an entry that changes nothing).
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        r.1 ==> final(hw).hw().basepri == 0,
        !r.1 ==> view_matches(*final(state), final(hw)),
        !r.1 ==> arch_inv(final(k), *final(state), r.0.hop as int),
        !r.1 && r.0.psp == 0 ==> records_same(*final(state), *old(state)),
        r.0.psp != 0 ==> r.0.control == CONTROL_JOB && r.0.exc_return == EXC_RETURN_THREAD_PSP
            && r.0.psp % 8 == 0 && r.0.hop == 0 && !r.1
            && final(hw).hw().view.is_some() && basepri_matches(final(k), final(hw))
            && dispatched(*old(state), *final(state), exc_return as int),
        // A1 (R7, 2026-11-21): a vector that does not dispatch (owed an unwind,
        // deferred, stale) changes neither BASEPRI nor the Kernel's state; one
        // that reports a stack violation rewrites it after the response.
        !r.1 && basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        r.0.psp != 0 ==> final(k).spec_depth() == old(k).spec_depth() + 1
            && exists|l: int| 0 <= l < 8 && #[trigger] final(state).levels[l].active
                && final(state).levels[l].task as int == crate::arch::bound::top_task(final(k))
                && final(state).levels[l].previous_task as int == crate::arch::bound::top_task(old(k)),
        // Taken from Handler mode, the vector neither dispatches nor unwinds.
        WINDOW_DEFER && exc_return & 0x8 == 0 && !r.1 ==> r.0.psp == 0 && r.0.hop == 0,
        // An owed unwind is consumed or kept, never replaced (finding 6).
        old(state).pending_unwind != 0 ==> final(state).pending_unwind == old(state).pending_unwind || final(state).pending_unwind == 0,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A6 at the return to a Job (2026-11-26): the view loaded is the view
        // of the dispatched Job's Partition, the Job the Kernel now executes.
        r.0.psp != 0 ==> final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        // A4 at the entries (2026-11-26): no vector is pended but the
        // selection's and, from Thread mode, this vector again (`own_vector`).
        !r.1 ==> pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), own_vector(n as int, exc_return)),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let no_change = DispatchPlan { psp: 0, control, exc_return, hop: 0 };
    // The unwind a Kernel-level entry owed while this stub sat at
    // its entry instruction (below): this stub has pushed its record
    // over the ended Job's, so it pops its own and unwinds that one
    // (`hop`), and re-pends its vector to be taken again from the
    // resumed context, where it dispatches.
    if WINDOW_DEFER && exc_return & 0x8 != 0 && state.pending_unwind != 0 {
        let h = state.pending_unwind;
        state.pending_unwind = 0;
        hw.apply(Action::Pend(n));
        proof {
            lemma_chain_frame(k, &k0, *state, s0);
            lemma_pends_none(k, tables, old(hw).hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (DispatchPlan { psp: 0, control, exc_return, hop: h }, false);
    }
    // A dispatch vector taken while another handler is active: the
    // preempted context is a handler (EXC_RETURN bit 3 clear), which
    // can only be a dispatch stub of a lower level at its entry
    // instruction, before its `cpsid i` (every other handler runs at
    // the Kernel level, above every dispatch vector, and the return
    // window is closed by FAULTMASK). A dispatch from here would
    // return to Thread mode with that exception still active, which
    // DD-01's invariant forbids and the processor refuses with
    // NONBASETHRDENA clear (UFSR.INVPC: the finding of 2026-11-06,
    // Verification_Plan 5.8a). The vector is deferred: disabled in
    // the NVIC and recorded, so that the preempted stub runs its own
    // entry under PRIMASK, re-enables and re-pends it (above), and
    // returns, after which the NVIC takes it from Thread mode. A
    // re-pend without the disable is a livelock (the witness run of
    // 2026-11-07: the vector is taken again before the stub's next
    // instruction). The backstop, with every slot taken, is a Kernel
    // fault into the safe state (R16.5).
    if WINDOW_DEFER && exc_return & 0x8 == 0 {
        hw.apply(Action::Trace(TR_WINDOW, n as u32));
        hw.apply(Action::Disable(n));
        let mut slot: usize = 8;
        let mut i: usize = 0;
        while i < 8
            invariant i <= 8, slot <= 8, super::plan::arch_frame(*state, s0),
            decreases 8 - i,
        {
            if slot == 8 && (state.deferred[i] == 0 || state.deferred[i] == n) {
                slot = i;
            }
            i += 1;
        }
        if slot < 8 {
            state.deferred[slot] = n;
            proof {
                lemma_kernel_entry(k, &k0, *state, s0, 0);
                lemma_pends_kept(k, tables, old(hw).hw(), hw.hw(), own_vector(n as int, exc_return));
            }
            return (no_change, false);
        }
        k.fault(EV_HARDFAULT, true);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
            lemma_pends_applied_kept(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (no_change, safe);
    }
    if n == 0 || !k.eligible(t) {
        // A stale pending bit (the Job was suppressed after it was
        // pended): nothing to dispatch (A4). Exception number 0 is
        // Thread mode, never an entry: a level record's exception
        // number is not 0, which is how an unwind plan names it.
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
            lemma_pends_kept(k, tables, old(hw).hw(), hw.hw(), own_vector(n as int, exc_return));
        }
        return (no_change, false);
    }
    // R16.5 (the audit's finding 8): the preempted Job's stack pointer
    // becomes its Partition's stack floor, below which this
    // dispatch writes a frame, only when its frame lies inside the
    // Partition's stack region. Otherwise the Job has a stack
    // violation, nothing is dispatched from this entry, and the
    // vector is pended again for the context the response resumes.
    //
    // 2026-12-03 (the audit's finding on a frame that does not fit): the
    // same holds when the pointer is inside the region and the dispatched
    // Task is of the preempted Job's own Partition, with no room left
    // below the pointer for the new Job's frame (`plan_frame` refuses):
    // the preempted Job has used its Partition's stack up. Until this date
    // that case went on to `dispatch_job_core`, whose refusal is a Kernel
    // fault into the safe state: one Partition's stack exhaustion stopped
    // every Partition. A frame refused for a Partition other than the
    // preempted Job's (its floor left low by a Job further down the
    // stack) is still that backstop.
    let violation = if state.current_partition != 0xFF && (exc_return & 0xC) == 0xC {
        if !psp_in_stack(tables, state, psp) {
            true
        } else {
            let info = k.job_info(t);
            info.partition == state.current_partition
                && match plan_frame(psp, tables.stack_bottom(info.partition), tables.stack_top(info.partition)) {
                    Some(f) => f == 0,
                    None => true,
                }
        }
    } else {
        false
    };
    if violation {
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
        }
        let depth_before = k.depth();
        let (hop, safe) = stack_violation_core(k, hw, tables, state, EXECUTING_JOB);
        let ghost hs = hw.hw();
        hw.apply(Action::Pend(n));
        svc_of_ended_job_core(k, hw, depth_before);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, hop as int);
            assert((exc_return & 0xC) == 0xC ==> exc_return & 0x8 != 0) by (bit_vector);
            lemma_pends_within(k, tables, old(hw).hw(), old(hw).hw(), hs, hw.hw(), no_others(), own_vector(n as int, exc_return));
        }
        return (DispatchPlan { psp: 0, control, exc_return, hop }, safe);
    }
    // 2026-12-04 (the chain case of the same finding): the frame is
    // refused for a Partition whose floor a Job further down the stack
    // left low. `dispatch_job_core` would take the preempted Job's pointer
    // as its own Partition's floor and then find no room under the floor of
    // the dispatched Task's Partition, which was a Kernel fault into the
    // safe state. It is that Partition's stack violation
    // (`stack_violation_core` for the Task); the vector is pended again for the context
    // the response leaves, as above.
    if floor_exhausted(k, tables, state, t, exc_return) {
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, 0);
        }
        let depth_before = k.depth();
        let (hop, safe) = stack_violation_core(k, hw, tables, state, t);
        let ghost hs = hw.hw();
        hw.apply(Action::Pend(n));
        svc_of_ended_job_core(k, hw, depth_before);
        proof {
            lemma_kernel_entry(k, &k0, *state, s0, hop as int);
            assert((exc_return & 0xC) == 0xC ==> exc_return & 0x8 != 0) by (bit_vector);
            lemma_pends_within(k, tables, old(hw).hw(), old(hw).hw(), hs, hw.hw(), no_others(), own_vector(n as int, exc_return));
        }
        return (DispatchPlan { psp: 0, control, exc_return, hop }, safe);
    }
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, 0);
    }
    dispatch_job_core(k, hw, tables, state, n, t, psp, control, exc_return)
}

/// Whether the stack floor of Task `t`'s Partition leaves no room for a
/// new Job's frame, when that floor is not the pointer of the Job this
/// entry preempts (which `dispatch_vector_core` judges before): the chain
/// case of a stack exhaustion. A function of its own so that the dispatch
/// core's body stays small enough for the Lean proofs that split it.
fn floor_exhausted<K: KernelOps, T: Tables>(k: &K, tables: &T, state: &ArchState, t: u8, exc_return: u32) -> (r: bool)
    requires k.inv(), tables_wf(tables, k.task_count_spec()),
{
    let info = k.job_info(t);
    (info.partition as usize) < MAX_FLOORS
        && !(state.current_partition == info.partition && (exc_return & 0xC) == 0xC)
        && match plan_frame(state.floor[info.partition as usize], tables.stack_bottom(info.partition), tables.stack_top(info.partition)) {
            Some(f) => f == 0,
            None => true,
        }
}

/// What `apply_core` leaves of the Kernel's state it starts from: the Jobs
/// in progress, the Tasks' Priorities and Partitions, the two levels BASEPRI
/// is computed from, and whether the Kernel is in the safe state.
pub open spec fn applied_from<K: KernelOps>(k1: &K, b: &K) -> bool {
    &&& k1.spec_depth() == b.spec_depth()
    &&& forall|i: int| 0 <= i < b.spec_depth() ==> k1.spec_stack(i) == b.spec_stack(i)
    &&& k1.spec_prio() == b.spec_prio() && k1.spec_part() == b.spec_part()
    &&& k1.top_level() == b.top_level() && k1.ceiling_level() == b.ceiling_level()
    &&& k1.spec_safe() == b.spec_safe()
}

/// The interrupted Job's stack pointer is outside its stack region
/// (R16.5): the one thing an intake entry does to the Kernel's state
/// before the event is taken in.
pub open spec fn intake_stack_violation<T: Tables>(tables: &T, s0: ArchState, psp: u32, exc_return: u32) -> bool {
    s0.current_partition != 0xFF && (exc_return & 0xC) == 0xC && !spec_psp_in_stack(tables, s0.current_partition as int, psp as int)
}

/// R10.5, R10.1 to R10.3 at the interrupt's entry (2026-11-22): the entry
/// of an intake vector is the Release_Source event of the Task the vector
/// is bound to, attributed to the Partition the binding names, a threshold
/// response being for that Task (DD-10): `KernelOps::spec_intake_of`, the
/// outcome the Kernel logic proves of its intake. It is taken on the
/// state the entry found, unless the interrupted Job's stack pointer was
/// out of its region, in which case that fault is reported first; and what
/// the entry returns is that outcome after `apply_core`, which changes
/// none of what `applied_from` lists.
pub open spec fn intake_entry<K: KernelOps>(k0: &K, k1: &K, task: int, partition: int, violation: bool) -> bool {
    exists|a: K, b: K, now: u64| #[trigger] b.spec_intake_of(&a, task, partition, task, now)
        && (!violation ==> a == *k0) && applied_from(k1, &b)
}

/// An intake vector's entry (the `Binding::Intake` arm of
/// `irq_entry_core`, DD-06): the source's vector is disabled, a stack
/// violation of the interrupted Job is reported (R16.5, the audit's finding
/// 8), the event is taken in, and the plan unwinds a Job the responses ended.
#[inline(always)]
fn intake_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState,
    n: u16, task: u8, partition: u8, psp: u32, exc_return: u32,
) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): the entry ends with BASEPRI rewritten from the
        // Kernel's state after its transition.
        !r.1 ==> basepri_matches(final(k), final(hw)),
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        final(state).pending_unwind == old(state).pending_unwind,
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        // R10.5 (2026-11-22): the entry is that Task's Release_Source event.
        intake_entry(old(k), final(k), task as int, partition as int, intake_stack_violation(tables, *old(state), psp, exc_return)),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    let now = hw.now();
    hw.apply(Action::Disable(n));
    let depth_before = k.depth();
    // R16.5 (the audit's finding 8): an intake taken from a Job whose
    // stack pointer is outside its stack region reports the violation; the
    // event is then taken in as usual, and the plan unwinds the Job the
    // response ended.
    if state.current_partition != 0xFF && (exc_return & 0xC) == 0xC && !psp_in_stack(tables, state, psp) {
        hw.apply(Action::Trace(TR_INVALID, 2));
        k.fault(EV_STACK_VIOLATION, false);
    }
    let ghost ha = hw.hw();
    let ghost ka = *k;
    k.intake(task, partition, now, task);
    let ghost kb = *k;
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    let ghost kc = *k;
    let hop = end_plan_core(k, state, depth_before, gk0, gs0);
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, hop as int);
    }
    svc_of_ended_job_core(k, hw, depth_before);
    proof {
        assert(*k == kc);
        assert(kb.spec_intake_of(&ka, task as int, partition as int, task as int, now));
        assert(applied_from(k, &kb));
    }
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    (hop, safe)
}

/// The entry of a vector with no binding (R19.5): the line is disabled and
/// the event is a Kernel fault.
#[inline(always)]
fn unbound_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, n: u16) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): the entry ends with BASEPRI rewritten from the
        // Kernel's state after its transition.
        !r.1 ==> basepri_matches(final(k), final(hw)),
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        final(state).pending_unwind == old(state).pending_unwind,
        final(hw).hw().view == old(hw).hw().view,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    hw.apply(Action::Disable(n));
    let depth_before = k.depth();
    k.fault(EV_UNBOUND_IRQ, true);
    let ghost ha = hw.hw();
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    let hop = end_plan_core(k, state, depth_before, gk0, gs0);
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, hop as int);
    }
    svc_of_ended_job_core(k, hw, depth_before);
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    (hop, safe)
}

/// The Rust half of the dispatch stub, with PRIMASK held. Returns the plan
/// and whether the Kernel entered the safe state.
// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
// 2026-12-04: with the stack floors' clause (`floors_at`) the proof no
// longer fits the default limit.
#[verifier::rlimit(60)]
#[verifier::spinoff_prover]
pub fn irq_entry_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState,
    ipsr: u32, psp: u32, control: u32, exc_return: u32,
) -> (r: (DispatchPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0), view_matches(*old(state), old(hw)),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r.1),
        // 2026-11-15: no Budget event is left armed with a dispatch pending (kept by an entry that changes nothing).
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        // The MPU view loaded is the view of the Partition of the last Job
        // dispatched and not yet unwound (A6).
        !r.1 ==> view_matches(*final(state), final(hw)),
        // The invariant of the entry cores, with the plan handed to the stub,
        // and what the stub's proof needs of the records (`irq_rel`).
        !r.1 ==> arch_inv(final(k), *final(state), r.0.hop as int),
        !r.1 ==> irq_rel(final(k), *old(state), *final(state), exc_return, r.0),
        // A dispatch (a non-zero frame address) returns to unprivileged
        // Thread mode on the PSP (A5), on an 8-byte-aligned frame (HW-06),
        // with the Job's Partition view loaded (A6) and BASEPRI at the
        // Job's level or the System_Ceiling (A1).
        r.0.psp != 0 ==> r.0.control == CONTROL_JOB && r.0.exc_return == EXC_RETURN_THREAD_PSP
            && r.0.psp % 8 == 0 && r.0.hop == 0 && !r.1
            && final(hw).hw().view.is_some() && basepri_matches(final(k), final(hw)),
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): whatever the vector, BASEPRI stays the value
        // the Kernel's state calls for: a dispatch, an intake, the timer and
        // an unbound vector rewrite it after their transition; a Kernel
        // vector other than the timer changes neither.
        !r.1 && basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        // A dispatch puts its Job on the Kernel's stack and writes that Job's
        // level record, active and naming the Job it preempted (the review of
        // the audit fixes, 2026-11-13: the link the unwind's chain follows).
        r.0.psp != 0 ==> final(k).spec_depth() == old(k).spec_depth() + 1
            && exists|l: int| 0 <= l < 8 && #[trigger] final(state).levels[l].active
                && final(state).levels[l].task as int == crate::arch::bound::top_task(final(k))
                && final(state).levels[l].previous_task as int == crate::arch::bound::top_task(old(k)),
        // An owed unwind is consumed or kept, never replaced (finding 6).
        old(state).pending_unwind != 0 ==> final(state).pending_unwind == old(state).pending_unwind || final(state).pending_unwind == 0,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        // R10.5 (2026-11-22): the entry of an intake vector is the
        // Release_Source event of the Task the vector is bound to.
        match spec_binding_of(tables, (ipsr & 0x1FF) as int) {
            Binding::Intake { task, partition } => intake_entry(old(k), final(k), task as int, partition as int,
                intake_stack_violation(tables, *old(state), psp, exc_return)),
            _ => true,
        },        // R9, ORQ-31 (2026-11-22): only the time-base entry feeds the watchdog.
        // A dispatch, an intake and an unbound vector leave it as it was.
        !(spec_binding_of(tables, (ipsr & 0x1FF) as int) is Kernel) ==> final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A6 at the return to a Job (2026-11-26): the view loaded is the view
        // of the dispatched Job's Partition, the Job the Kernel now executes.
        r.0.psp != 0 ==> final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        // A4 at the entries (2026-11-26): no vector is pended but the
        // selection's and, by an entry taken from Thread mode, a dispatch
        // vector's own and the deferred ones (`irq_others`).
        !r.1 ==> pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), irq_others(tables, *old(state), (ipsr & 0x1FF) as int, exc_return)),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let no_change = DispatchPlan { psp: 0, control, exc_return, hop: 0 };
    let n = (ipsr & 0x1FF) as u16;
    hw.apply(Action::Trace(TR_IRQ, n as u32));
    // The vectors deferred from a dispatch stub's entry (5.8a) are
    // re-enabled, pending, by the entry that was preempted there, which is
    // the one taken from Thread mode (EXC_RETURN bit 3 set); PRIMASK holds
    // them until its return, after which the NVIC takes them from the base
    // level in priority order.
    if WINDOW_DEFER && exc_return & 0x8 != 0 {
        let ghost h0 = hw.hw();
        let mut i: usize = 0;
        while i < 8
            invariant
                k.inv(), i <= 8, old(k).spec_deadline_owned() ==> k.spec_deadline_owned(),
                super::plan::arch_frame(*state, s0),
                floors_kept(s0, *state),
                hw.hw().basepri == h0.basepri, hw.hw().view == h0.view, hw.hw().primask == h0.primask && hw.hw().primask_cleared == h0.primask_cleared && hw.hw().watchdog_fed == h0.watchdog_fed && hw.hw().kernel_exceptions_level0 == h0.kernel_exceptions_level0 && hw.hw().prigroup_all_preempt == h0.prigroup_all_preempt,
                forall|j: int| i <= j < 8 ==> state.deferred[j] == s0.deferred[j],
                forall|v: int| #[trigger] hw.hw().pending.contains(v) ==> h0.pending.contains(v) || deferred_vector(s0, v),
            decreases 8 - i,
        {
            let v = state.deferred[i];
            if v != 0 {
                proof {
                    assert(s0.deferred[i as int] == v);
                    assert(deferred_vector(s0, v as int));
                }
                hw.apply(Action::Enable(v));
                hw.apply(Action::Pend(v));
                state.deferred[i] = 0;
            }
            i += 1;
        }
    }
    proof {
        lemma_floors_frame(tables, s0, *state);
    }
    let ghost hp = hw.hw();
    let ghost others = irq_others(tables, s0, n as int, exc_return);
    proof {
        assert(ipsr & 0x1FF <= 0x1FF) by (bit_vector);
        assert(n as int == (ipsr & 0x1FF) as int);
    }
    let r: (DispatchPlan, bool) = match tables.binding(n) {
        Binding::Dispatch(t) => {
            proof {
                assert(ipsr & 0x1FF <= 0x1FF) by (bit_vector);
                lemma_kernel_entry(k, &k0, *state, s0, 0);
            }
            dispatch_vector_core(k, hw, tables, state, n, t, psp, control, exc_return)
        }
        Binding::Intake { task, partition } => {
            proof {
                assert(ipsr & 0x1FF <= 0x1FF) by (bit_vector);
                assert(state.current_partition == s0.current_partition);
                assert(*k == k0);
                lemma_kernel_entry(k, &k0, *state, s0, 0);
            }
            let (hop, safe) = intake_core(k, hw, tables, state, n, task, partition, psp, exc_return);
            proof {
                assert(intake_entry(&k0, k, task as int, partition as int, intake_stack_violation(tables, s0, psp, exc_return)));
            }
            (DispatchPlan { psp: 0, control, exc_return, hop }, safe)
        }
        Binding::Kernel => {
            if n == tables.timer_vector() {
                proof {
                    lemma_kernel_entry(k, &k0, *state, s0, 0);
                }
                let (hop, safe) = timer_core(k, hw, tables, state);
                proof {
                    lemma_kernel_entry(k, &k0, *state, s0, hop as int);
                }
                (DispatchPlan { psp: 0, control, exc_return, hop }, safe)
            } else {
                // Audit of 2026-12-20 (low): a Kernel-bound vector other
                // than the time base's. Nothing is done for it and its
                // source is not acknowledged, so a level-triggered source
                // on such a line would re-enter at the Kernel level without
                // end. Not reachable with a generated table: the Generator
                // binds `Binding::Kernel` to the time base's vector alone
                // (rsk-gen `emit.rs`). No clause of `tables_wf` states it
                // (that predicate is what the boot check `vectors_ok`
                // establishes, so a clause would be a check added to the
                // boot). It is proven of the generated tables instead, in
                // Lean, for each of the fourteen table translations:
                // `binding_kernel_timer` and `tables_kernel_timer`
                // (`Tab/<Configuration>/`), and `P18.irq_kernel_calls`
                // (`Sched/KernelVector.lean`): with such tables this
                // function takes the branch above. For a configuration
                // with no translation it is the Generator's construction.
                proof {
                    lemma_kernel_entry(k, &k0, *state, s0, 0);
                    lemma_pends_same(k, tables, hp, hw.hw());
                }
                (no_change, false)
            }
        }
        Binding::Unbound => {
            proof {
                lemma_kernel_entry(k, &k0, *state, s0, 0);
            }
            let (hop, safe) = unbound_core(k, hw, tables, state, n);
            (DispatchPlan { psp: 0, control, exc_return, hop }, safe)
        }
    };
    proof {
        if !r.1 {
            assert(forall|v: int| #[trigger] hp.pending.contains(v) ==> old(hw).hw().pending.contains(v) || others.contains(v));
            if spec_binding_of(tables, n as int) is Dispatch {
                lemma_pends_within(k, tables, old(hw).hw(), hp, hw.hw(), hw.hw(), own_vector(n as int, exc_return), others);
            } else {
                lemma_pends_within(k, tables, old(hw).hw(), hp, hw.hw(), hw.hw(), no_others(), others);
            }
        }
    }
    // A Kernel-level entry that ended a Job while a dispatch stub was at its
    // entry instruction (EXC_RETURN bit 3 clear: that stub is active and
    // has pushed nothing yet) cannot unwind from here: the MSP top is this
    // entry's own frame, not the ended Job's level record, which lies
    // below the preempted stub's pushes to come. The unwind is owed to that
    // stub (above), which performs it after its own pushes.
    if WINDOW_DEFER && r.0.psp == 0 && r.0.hop != 0 && exc_return & 0x8 == 0 && !r.1 {
        hw.apply(Action::Trace(TR_WINDOW, 0x10000 | r.0.hop));
        // Audit finding 6 (2026-11-13): a second Kernel-level entry in the
        // same window (tail-chained before the stub's `cpsid i`) that ends
        // the Job the first one resumed owes a deeper level's unwind. The
        // first owed level is the topmost record and stays the one the stub
        // unwinds; the deeper one follows from it by `epilogue_core`'s chain
        // (`LevelRecord::previous_task`: the Job that level preempted is no
        // longer the executing Job). Until this date the second entry
        // overwrote the slot and the stub unwound the deeper level over the
        // topmost record.
        let ghost s2 = *state;
        if state.pending_unwind == 0 {
            state.pending_unwind = r.0.hop;
        }
        proof {
            lemma_chain_frame(k, k, *state, s2);
        }
        return (DispatchPlan { psp: 0, control, exc_return, hop: 0 }, false);
    }
    r
}

/// The Kernel-level timer handler body. Returns the unwind plan when the
/// executing Job was ended by a response, and the safe-state flag.
// Not inlined (2026-11-27): the conformance suite's link mutations
// (conf-PR-31-lk, conf-PR-35-lk) alter this function by its symbol, and
// since the shells became generic functions (2026-11-26) the compiler
// folded it into its one caller.
#[inline(never)]
pub fn timer_core<K: KernelOps, A: KernelArch, T: Tables>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r.1),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        !r.1 ==> basepri_matches(final(k), final(hw)),
        r.1 ==> final(hw).hw().basepri == 0,
        // Every time-base event feeds the watchdog (ORQ-31).
        final(hw).hw().watchdog_fed,
        super::plan::arch_frame(*final(state), *old(state)), crate::arch::bound::stack_prefix(final(k), old(k)),
        ended_plan(final(k), old(k), *final(state), r.0 as int),
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    hw.apply(Action::TimebaseAck);
    let now = hw.now();
    hw.apply(Action::Trace(TR_TICK, now as u32));
    let running = charge_point(hw, state);
    let depth_before = k.depth();
    k.timer_event(now, running);
    let ghost ha = hw.hw();
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    let hop = end_plan_core(k, state, depth_before, gk0, gs0);
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, hop as int);
    }
    // Fed last: a handler that did not complete does not feed (ORQ-31).
    hw.apply(Action::WatchdogFeed);
    svc_of_ended_job_core(k, hw, depth_before);
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    (hop, safe)
}

/// The services of the SVC handler other than lock, unlock and the
/// clock: EasyDMA, raise, the Endpoint operations, the violation report,
/// the job end, and the panic. Each reads the Kernel's depth before the
/// service, so that the plan unwinds a Job the service's response ended.
#[inline(always)]
fn svc_service_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, frame: &mut [u32; 8], number: u8,
) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
        number != SVC_LOCK && number != SVC_UNLOCK,
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // 2026-11-15: no Budget event is left armed with a dispatch pending (kept by an entry that changes nothing).
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): BASEPRI stays the value the Kernel's state calls
        // for. Every service that changes the state rewrites it (`apply_core`);
        // the ones that leave it (an accepted EasyDMA request, a receive that is
        // not refused, the clock, a stale request) leave the state too.
        !r.1 && basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        crate::arch::bound::stack_prefix(final(k), old(k)),
        super::plan::arch_frame(*final(state), *old(state)),
        ended_plan(final(k), old(k), *final(state), r.0 as int),
        final(hw).hw().view == old(hw).hw().view,
        // R40.6 (2026-11-22): PRIMASK is not cleared at any point.
        mask_untouched(old(hw).hw(), final(hw).hw()),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // HW-13 (2026-11-15): only the Job-end service takes a charge point.
        number != SVC_JOB_END ==> final(state).last_switch == old(state).last_switch,
        // The reply (2026-11-26, `svc_abi`): word 0 of the frame is the
        // service's result for the request in words 0 to 2, under the
        // service's own contract.
        super::svc_abi::svc_served(old(k), tables, *old(state), old(hw).hw(), number, old(frame)[0], old(frame)[1], old(frame)[2], final(frame)[0]),
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    if number == SVC_DMA {
        // The executing Job is read before the request, as for the panic
        // SVC below: a refusal applies the Partition's fault response
        // (R17.2), and when that response ends the Job the end plan must
        // unwind its level. Read after the refusal, the plan was 0 and the
        // stub returned into the ended Job, which ran on with the Kernel
        // holding no Job for it (the HIL isolation suite's first refused
        // request, 2026-11-02, task 7.4: the next SVC was served with no
        // executing Job and the Kernel entered the safe state).
        // Bit 31 of r0 selects the register write of DD-08 (channel in the
        // low byte, r1 the register offset, r2 the value; task 19.2).
        let depth_before = k.depth();
        let ok = if frame[0] & 0x8000_0000 != 0 {
            dma_write_core(k, hw, tables, (frame[0] & 0xFF) as usize, frame[1], frame[2])
        } else {
            dma_request_core(k, hw, tables, frame[0] as usize, frame[1], frame[2])
        };
        frame[0] = if ok { 0 } else { 1 };
        if ok {
            proof {
                lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
            }
            (0, false)
        } else {
            let ghost ha = hw.hw();
            let safe = apply_core(k, hw, tables, state);
            let hop = end_plan_core(k, state, depth_before, gk0, gs0);
            proof {
                lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
            }
            (hop, safe)
        }
    } else if number == SVC_DMA_DISARM {
        // As for the EasyDMA request: the executing Job is read before the
        // service, whose refusal applies the fault response.
        let depth_before = k.depth();
        let ok = dma_disarm_core(k, hw, tables, frame[0] as usize);
        frame[0] = if ok { 0 } else { 1 };
        if ok {
            proof {
                lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
            }
            (0, false)
        } else {
            let ghost ha = hw.hw();
            let safe = apply_core(k, hw, tables, state);
            let hop = end_plan_core(k, state, depth_before, gk0, gs0);
            proof {
                lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
            }
            (hop, safe)
        }
    } else if number == SVC_RAISE {
        // As for the EasyDMA request: the executing Job is read before the
        // raise, whose refusal applies the fault response (the same defect
        // by inspection, fixed with it; never reached on the bench, since
        // the demo's raises are all accepted).
        let depth_before = k.depth();
        let ok = raise_core(k, hw, tables, frame[0] as usize);
        frame[0] = if ok { 0 } else { 1 };
        // The released Task is pended if eligible; a refusal applied the
        // Partition's fault response, which may have ended the Job.
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        let hop = end_plan_core(k, state, depth_before, gk0, gs0);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (hop, safe)
    } else if number == SVC_VIOLATION {
        // Task 21.3 (R41.2): the Endpoint_Library's report of a Protocol
        // violation, recorded against the executing Task; a Job that ends
        // without storing its role state is reported by its wrapper after
        // the body, still inside the Job. Task 21.4 (R42.4): the report of
        // a rejected message, a fault of the sending Partition whose
        // response may stop or restart it (never the executing Job's own
        // Partition unless the sender is its own), hence the plan.
        let depth_before = k.depth();
        violation_core(k, tables, state, frame[0]);
        proof {
            let ghost km = *k;
            assert(super::svc_abi::report_served(&k0, &km, tables, s0, *state, old(frame)[0]));
        }
        frame[0] = 0;
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        let hop = end_plan_core(k, state, depth_before, gk0, gs0);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (hop, safe)
    } else if number == SVC_SEND || number == SVC_RECV {
        // Task 21.2: as for the raise, the executing Job is read before the
        // service; a refusal applies the fault response, and a send may
        // release the receiving Task or, through the MIT policy's response
        // to the sending Partition, end the Job.
        let depth_before = k.depth();
        let code = if number == SVC_SEND {
            endpoint_send_core(k, hw, tables, state, frame[0], frame[1], frame[2])
        } else {
            endpoint_recv_core(k, hw, tables, state, frame[0], frame[1], frame[2]).0
        };
        proof {
            let ghost km = *k;
            if number == SVC_SEND {
                assert(super::svc_abi::send_served(&k0, &km, tables, s0, *state, old(hw).hw(), hw.hw(), old(frame)[0], old(frame)[1], code));
            } else {
                assert(super::svc_abi::recv_served(&k0, &km, tables, s0, *state, old(hw).hw(), hw.hw(), old(frame)[0], old(frame)[1], code));
            }
        }
        frame[0] = code;
        if number == SVC_RECV && code != ENDPOINT_REFUSED {
            proof {
                lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
            }
            (0, false)
        } else {
            let ghost ha = hw.hw();
            let safe = apply_core(k, hw, tables, state);
            let hop = end_plan_core(k, state, depth_before, gk0, gs0);
            proof {
                lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
            }
            (hop, safe)
        }
    } else if number == SVC_JOB_END {
        let elapsed = charge_point(hw, state);
        let depth_before = k.depth();
        k.job_return(elapsed);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        let hop = end_plan_core(k, state, depth_before, gk0, gs0);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (hop, safe)
    } else {
        // SVC_PANIC and anything else: a fault of the executing Job's
        // Partition (PR-19, R14.2). The executing Job is read before the
        // response so that the end plan unwinds its level when the
        // response ended it (fi-PR-19, 2026-10-23: read after it, the plan
        // was 0, the stub returned into the ended Job, and the next
        // dispatch took a UsageFault).
        let depth_before = k.depth();
        k.fault(EV_PANIC, false);
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        let hop = end_plan_core(k, state, depth_before, gk0, gs0);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (hop, safe)
    }
}

/// The Rust half of the SVC handler: `frame` is the caller's exception
/// frame (R0-R3 at words 0 to 3, PC at word 6); `number` the SVC number
/// the shell read from the instruction. Lock and unlock leave BASEPRI at
/// the executing Job's level or the (new) System_Ceiling (A1).
/// Both end with `apply_core` (the lock since 2026-12-29), so both settle
/// the executing Job's Budget event for the selection they leave.
// Checked in a solver instance of its own: in the context shared with the
// functions before it the proof ran out of the default resource limit
// (2026-11-13); alone it passes well inside it.
#[verifier::spinoff_prover]
pub fn svc_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, frame: &mut [u32; 8], number: u8,
) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r.1),
        // 2026-11-15: no Budget event is left armed with a dispatch pending (kept by an entry that changes nothing).
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        number == SVC_LOCK || number == SVC_UNLOCK ==> !r.1 ==> basepri_matches(final(k), final(hw)),
        // R18.2 (2026-12-29; the audit of 2026-12-22, H4): a lock or an
        // unlock leaves the executing Job's Budget event armed whenever it
        // leaves no Task admitted, whatever the entry before it had left.
        number == SVC_LOCK || number == SVC_UNLOCK ==> final(k).spec_budget_covered(),
        r.1 ==> final(hw).hw().basepri == 0,
        // A1 (R7, 2026-11-21): BASEPRI stays the value the Kernel's state calls
        // for. Every service that changes the state rewrites it (`apply_core`);
        // the ones that leave it (an accepted EasyDMA request, a receive that is
        // not refused, the clock, a stale request) leave the state too.
        !r.1 && basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        // R40.6 (2026-11-22): no service touches PRIMASK or the Kernel
        // level's settings at any point of the call.
        mask_untouched(old(hw).hw(), final(hw).hw()),
        // R9, ORQ-31 (2026-11-22): only the time-base entry feeds the watchdog.
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // HW-13 (2026-11-15; Verification_Plan 7.3): the executing Job's cycle
        // segment runs through its own lock, unlock, time-base, Endpoint,
        // Release_Signal and EasyDMA calls: no charge point is taken and the
        // segment's start is not moved, so the Kernel's time in the call is
        // charged to the Job's Budget at its next charge point.
        number != SVC_JOB_END ==> final(state).last_switch == old(state).last_switch,
        // The reply (2026-11-26, `svc_abi`): what the handler leaves in
        // word 0 of the frame, by service, for the request it found there.
        super::svc_abi::svc_served(old(k), tables, *old(state), old(hw).hw(), number, old(frame)[0], old(frame)[1], old(frame)[2], final(frame)[0]),
        // The clock (2026-11-26): words 0 and 1 are the two halves of one
        // reading of the time base.
        number == SVC_NOW ==> super::svc_abi::now_served(final(hw), final(frame)[0], final(frame)[1]),
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    hw.apply(Action::Trace(TR_SVC, number as u32));
    // A late-arriving SVC of a Job that a higher-priority Kernel entry ended
    // during the SVC's exception entry (the shell reads `SVC_STALE` for the
    // resumed frame's instruction; task 7.5): the request died with its
    // Job, nothing is served.
    let r: (ReturnPlan, bool) = if number == SVC_STALE {
        proof {
            lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
        }
        (0, false)
    } else if number == SVC_LOCK {
        let ok = k.svc_lock(frame[0] as u8);
        frame[0] = if ok { 1 } else { 0 };
        // 2026-12-29 (audit of 2026-12-22, H4; R18.2): the lock is applied
        // as the unlock is. Until then only BASEPRI was written here, and
        // a lock served right behind the entry that had admitted a higher
        // Task (the interrupt taken between the `svc` instruction and its
        // handler) masked that Task again with the Job's Budget event
        // disarmed for its dispatch: the Job went on in its
        // Critical_Section with no Budget event. `settle` arms the event
        // again when the lock leaves no Task admitted.
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (0, safe)
    } else if number == SVC_UNLOCK {
        let ok = k.svc_unlock(frame[0] as u8);
        frame[0] = if ok { 1 } else { 0 };
        let ghost ha = hw.hw();
        let safe = apply_core(k, hw, tables, state);
        proof {
            lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hw.hw(), hw.hw());
        }
        (0, safe)
    } else if number == SVC_NOW {
        proof {
            lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
        }
        let now = hw.now();
        frame[0] = now as u32;
        frame[1] = (now >> 32) as u32;
        (0, false)
    } else {
        svc_service_core(k, hw, tables, state, frame, number)
    };
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, r.0 as int);
    }
    r
}

/// The Rust half of the unwind of one level, named by its exception
/// number `n`: restores the preempted context recorded for the level and
/// returns (PSP, CONTROL, EXC_RETURN, next), where `next` names one more
/// level to unwind when the resumed Job was killed, else 0; and the
/// safe-state flag. BASEPRI ends at the resumed Job's level or the
/// System_Ceiling (A1), and the resumed Job's Partition view is loaded (A6).
// Near Z3's default resource limit since `HwModel` gained the watchdog
// fields (task 5.3), and over 20 since `ArchState` gained the deferred
// vectors (5.8a, 2026-11-07); the limit is raised rather than the proof split.
#[verifier::rlimit(80)]
// Checked in a solver instance of its own (2026-11-13): in the context
// shared with the functions before it the proof was not stable against
// unrelated changes; alone it passes inside the default resource limit.
#[verifier::spinoff_prover]
pub fn epilogue_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, n: u32,
) -> (r: ((u32, u32, u32, ReturnPlan), bool))
    requires
        old(k).inv(), tables_wf(tables, old(k).task_count_spec()),
        // The stub passes the plan it was handed: a non-zero exception
        // number, with the invariant in the form that plan left.
        (n & 0x1FF) != 0, arch_inv(old(k), *old(state), (n & 0x1FF) as int),
        view_matches(*old(state), old(hw)),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r.1),
        // 2026-11-15: no Budget event is left armed with a dispatch pending (kept by an entry that changes nothing).
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        // The MPU view loaded is the resumed Job's Partition's (A6).
        !r.1 ==> view_matches(*final(state), final(hw)),
        !r.1 ==> basepri_matches(final(k), final(hw)),
        r.1 ==> final(hw).hw().basepri == 0,
        // The invariant of the entry cores, with the next level to unwind,
        // and the preempted context of the record unwound (`epi_rel`).
        !r.1 ==> arch_inv(final(k), *final(state), r.0.3 as int),
        !r.1 ==> epi_rel(final(k), *old(state), *final(state), r.0),
        // The audit's low finding 22 (2026-12-06): the stretch the next
        // charge point charges to the resumed Job begins at a reading of
        // the cycle counter taken in this unwind (the cycles before it
        // were the Kernel's own).
        !r.1 ==> exists|h: A, c: u32| #[trigger] h.cycle_reading(c) && final(state).last_switch == c,
        // The unwind stops (no further level named, no safe state) only at
        // the context of the Kernel's executing Job: the Job that the
        // unwound level's record names as preempted is the top of the
        // Kernel's stack, or the record names none and the stack is empty
        // (the audit's lead 2.1; the review of its fix, 2026-11-13). The
        // level unwound is the topmost one, the last entry of the chain;
        // with nothing owed the records then match the stack.
        r.0.3 == 0 && !r.1 ==> crate::arch::bound::top_task(final(k))
                == old(state).levels[old(state).chain_levels@.last()].previous_task as int
            && final(state).pending_unwind == 0
            && arch_matches(final(k), *final(state)),
        // R11.7, R11.1 (2026-11-21): the floating-point access requested
        // for the Job the unwind resumes is its Task's declaration, as for
        // a dispatched Job (`dispatch_job_core`, whose note on what the
        // flag is applies here): restored with the view, from the same
        // table.
        r.0.3 == 0 && !r.1 && final(k).spec_depth() > 0
            ==> final(hw).hw().fpu_access == final(k).spec_fpu()[crate::arch::bound::top_task(final(k))],
        // The unwound level's record is no longer active; no other record changes.
        forall|l: int| 0 <= l < 8 ==> #[trigger] final(state).levels[l].task == old(state).levels[l].task
            && final(state).levels[l].previous_task == old(state).levels[l].previous_task
            && (final(state).levels[l].active ==> old(state).levels[l].active),
        // R9, ORQ-31 (2026-11-22): only the time-base entry feeds the watchdog.
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A6 at the return to a Job (2026-11-26): when the unwind stops at a
        // Job, the view loaded is the view of that Job's Partition, the Job
        // the Kernel executes (`lemma_executing_partition`).
        r.0.3 == 0 && !r.1 && final(k).spec_depth() > 0
            ==> final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        !r.1 ==> pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost n_arg = n;
    let ghost s0 = *old(state);
    let ghost m = s0.chain@.len() as int;
    proof {
        assert(n & 0x1FF <= 0x1FF) by (bit_vector);
    }
    let n = (n & 0x1FF) as u16;
    hw.apply(Action::Trace(TR_EPILOGUE, n as u32));
    // The level unwound is the topmost active one: the last Job dispatched
    // and not yet unwound, whose frame is the top of the main stack.
    let level = top_active(&state.levels);
    proof {
        k.lemma_stack_rising();
        lemma_chain_len(k, *state);
        lemma_top_active(k, *state, level as int);
        lemma_link(k, *state, m - 1);
    }
    let rec = state.levels[level];
    if level == 0 || rec.exception_number != n {
        // The plan names another level than the topmost record's, or no
        // record is active: the stub and the records disagree. A Kernel
        // fault (excluded by `arch_inv`; the check costs one comparison).
        k.fault(EV_HARDFAULT, true);
        let _ = apply_core(k, hw, tables, state);
        hw.apply(Action::SetBasepri(0));
        return ((rec.psp, rec.control, rec.exc_return, 0), true);
    }
    // The level is unwound: its record is no longer of a Job in progress,
    // and nothing is owed to a stub any more.
    let mut ended = rec;
    ended.active = false;
    state.levels[level] = ended;
    state.chain = ghost_seq_drop_last(&state.chain);
    state.chain_levels = ghost_seq_drop_last(&state.chain_levels);
    state.pending_unwind = 0;
    if (rec.partition as usize) < MAX_FLOORS {
        state.floor[rec.partition as usize] = rec.floor_before;
    }
    state.last_switch = hw.cycles();
    let ghost h_read = *hw;
    assert(h_read.cycle_reading(state.last_switch));
    // Restore the preempted Job's view.
    if rec.previous_partition != 0xFF {
        let view = *k.partition_view(rec.previous_partition);
        hw.apply(Action::LoadView(rec.previous_partition, view));
        let d = k.depth();
        let idx = if d == 0 { 0 } else { d - 1 };
        hw.apply(Action::FpuAccess(k.job_info(k.stack_at(idx)).fpu));
    }
    state.current_partition = rec.previous_partition;
    let ghost s1 = *state;
    proof {
        lemma_pop(k, s1, s0);
        lemma_chain_len(k, s1);
        if m - 1 > 0 {
            lemma_link(k, s1, m - 2);
        }
    }
    // The audit's lead 2.1 (2026-11-13): the context this level preempted
    // is resumed only while its Job is still the executing Job. One Kernel
    // entry can end two Jobs outright (the Kani witness
    // `one_timer_event_ends_two_jobs_when_the_resumed_job_crossed_its_budget_at_a_preemption`:
    // a Budget event ends the executing Job, the resumed Job's Budget event
    // is armed with no remainder and served in the same pass); the Job this
    // level preempted is then no longer the top, and its level is unwound
    // as well. Until this date the unwind returned into that Job's context,
    // which ran on with the Kernel holding no Job for it.
    let resumed_ended = rec.previous_task != 0xFF && match k.top() {
        Some(t) => t != rec.previous_task,
        None => true,
    };
    if resumed_ended {
        let l = k.job_info(rec.previous_task).priority as usize;
        let next = state.levels[l].exception_number as u32;
        proof {
            // The chain is still longer than the stack: were it the stack,
            // the preempted Job would be the executing one.
            if m - 1 == k.spec_depth() && m - 1 > 0 {
                lemma_on_stack(k, s1, m - 2);
            }
            assert(m - 1 > k.spec_depth());
            assert(l as int == s1.chain_levels@[m - 2]);
        }
        if next == 0 {
            // No record names the level of the Job this level preempted:
            // the records and the Kernel's stack disagree. A Kernel fault.
            k.fault(EV_HARDFAULT, true);
            let _ = apply_core(k, hw, tables, state);
            hw.apply(Action::SetBasepri(0));
            return ((rec.psp, rec.control, rec.exc_return, 0), true);
        }
        hw.apply(Action::SetBasepri(k.basepri_now()));
        proof {
            lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
        }
        return ((rec.psp, rec.control, rec.exc_return, next), false);
    }
    proof {
        // The chain is the stack again: were it longer, the Job this level
        // preempted (the chain's last entry) would differ from the executing
        // one, a lower entry of the same chain.
        if m - 1 > k.spec_depth() {
            if k.spec_depth() > 0 {
                lemma_on_stack(k, s1, k.spec_depth() - 1);
                lemma_chain_distinct(k, s1, k.spec_depth() - 1, m - 2);
            }
        }
        assert(m - 1 == k.spec_depth());
        if m - 1 > 0 {
            lemma_on_stack(k, s1, m - 2);
        }
    }
    if rec.previous_task == 0xFF && k.depth() != 0 {
        // The record says this level preempted the idle activity, and the
        // Kernel holds a Job: the records and the stack disagree.
        k.fault(EV_HARDFAULT, true);
        let _ = apply_core(k, hw, tables, state);
        hw.apply(Action::SetBasepri(0));
        return ((rec.psp, rec.control, rec.exc_return, 0), true);
    }
    // A killed resumed Job ends now and its level is unwound as well.
    match k.top() {
        Some(t) => {
            if k.is_killed(t) {
                let ghost k1 = *k;
                k.job_return(0);
                let ghost ha = hw.hw();
                let safe = apply_core(k, hw, tables, state);
                let ghost hb = hw.hw();
                let l = k.job_info(t).priority as usize;
                let next = state.levels[l].exception_number as u32;
                proof {
                    lemma_chain_frame(k, &k1, *state, s1);
                    lemma_link(k, *state, m - 2);
                    assert(l as int == state.chain_levels@[m - 2]);
                }
                if next == 0 {
                    // As above: no record for the killed Job's level.
                    k.fault(EV_HARDFAULT, true);
                    let _ = apply_core(k, hw, tables, state);
                    hw.apply(Action::SetBasepri(0));
                    return ((rec.psp, rec.control, rec.exc_return, 0), true);
                }
                proof {
                    lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
                }
                return ((rec.psp, rec.control, rec.exc_return, next), safe);
            }
        }
        None => {}
    }
    hw.apply(Action::SetBasepri(k.basepri_now()));
    proof {
        // The level unwound is the witness: its record named the Job that is
        // now the Kernel's executing Job, or none with the stack empty.
        assert(s0.levels[level as int] == rec);
        assert(crate::arch::bound::top_task(k) == rec.previous_task as int);
        assert(arch_inv(k, *state, 0));
        lemma_arch_matches(k, *state);
        lemma_pends_same(k, tables, old(hw).hw(), hw.hw());
        lemma_executing_partition(k, *state, hw);
    }
    ((rec.psp, rec.control, rec.exc_return, 0), false)
}

/// R14.3, R14.6 at the fault handlers' entry (2026-11-22): see `fault_core`.
pub open spec fn fault_entry<K: KernelOps>(k0: &K, k1: &K, kind: u8, in_kernel: bool) -> bool {
    let kernel = fault_is_kernels(k0, kind, in_kernel);
    exists|b: K| #[trigger] b.spec_fault_of(k0, kind, kernel) && applied_from(k1, &b)
}

/// R14.3, R14.4: the faults attributed to the Kernel.
pub open spec fn fault_is_kernels<K: KernelOps>(k0: &K, kind: u8, in_kernel: bool) -> bool {
    in_kernel || kind == EV_HARDFAULT || k0.spec_depth() == 0
}

/// Fault handlers (R14.3): a fault while a Job executes is attributed to
/// its Partition, a fault at the Kernel level or with PRIMASK held, or any
/// HardFault, to the Kernel.
pub fn fault_core<K: KernelOps, A: KernelArch, T: Tables>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, kind: u8, in_kernel: bool,
) -> (r: (ReturnPlan, bool))
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed (`fifos_wf`).
        fifos_wf(tables, *old(state)) ==> fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] floors_at(tables, *old(state), np) ==> floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        // A1 across entries (R7, 2026-11-21): the run theorem's step.
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), r.1),
        // 2026-11-15: no Budget event is left armed with a dispatch pending.
        final(k).spec_dispatch_guard(),
        !r.1 ==> basepri_matches(final(k), final(hw)),
        r.1 ==> final(hw).hw().basepri == 0,
        kentry_rel(final(k), *old(state), *final(state), r.0 as int),
        // A fault taken from Handler mode or with PRIMASK held is the
        // Kernel's: it ends no Job and plans no unwind.
        in_kernel ==> r.0 == 0,
        // R14.4, R11.5: such a fault, any HardFault, and a fault with no
        // Job executing end in the system safe state. Under eager stacking
        // (DD-04) the Kernel's own floating-point context preservation, the
        // stubs' save and restore of S16 to S31, runs in Handler mode, so a
        // fault during it is one of these; an overflow of a Partition's
        // stack while the hardware stacks S0 to S15 at an exception entry
        // is taken from the Job's context and is its Partition's.
        in_kernel || kind == EV_HARDFAULT || old(k).spec_depth() == 0 ==> r.1,
        // The MPU view is left as it was (A6).
        final(hw).hw().view == old(hw).hw().view,
        // Audit finding 4: an entry that ended a Job dropped a pending SVCall.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Audit of 2026-12-03: and discarded a stacking fault pending behind it.
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).stacking_discarded(),
        // R14.3, R14.6 (2026-11-22): the entry is that fault on the state it
        // found: attributed to the Kernel exactly when the stub reports the
        // Kernel's context (`in_kernel`: Handler mode or PRIMASK held,
        // `stub_model::theorem_memmanage_stub`, `theorem_fault_stub`), the
        // fault is a HardFault, or no Job executes; otherwise recorded
        // against the executing Job's Task and its Partition
        // (`KernelOps::spec_fault_of`). What the entry returns is that
        // outcome after `apply_core` (`applied_from`).
        fault_entry(old(k), final(k), kind, in_kernel),
        // R9, ORQ-31 (2026-11-22): only the time-base entry feeds the watchdog.
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        // A4 at the entries (2026-11-26): no vector is pended but the selection's.
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    let ghost k0 = *old(k);
    let ghost s0 = *old(state);
    let gk0 = ghost_snap(k);
    let gs0 = ghost_snap(state);
    hw.apply(Action::Trace(TR_FAULT, kind as u32));
    let kernel = in_kernel || kind == EV_HARDFAULT || no_job_in_progress(k);
    let depth_before = k.depth();
    k.fault(kind, kernel);
    let ghost kb = *k;
    proof {
        assert(kernel == fault_is_kernels(&k0, kind, in_kernel));
        assert(kb.spec_fault_of(&k0, kind, kernel));
    }
    let ghost ha = hw.hw();
    let safe = apply_core(k, hw, tables, state);
    let ghost hb = hw.hw();
    let ghost kc = *k;
    proof {
        assert(applied_from(&kc, &kb));
    }
    let hop = end_plan_core(k, state, depth_before, gk0, gs0);
    proof {
        lemma_kernel_entry(k, &k0, *state, s0, hop as int);
    }
    svc_of_ended_job_core(k, hw, depth_before);
    proof {
        assert(*k == kc);
    }
    proof {
        lemma_pends_applied_only(k, tables, old(hw).hw(), ha, hb, hw.hw());
    }
    (hop, safe)
}

/// The acceptance rule of a Release_Signal raise (R10.5, R10.7, PR-06):
/// a Job executes, the signal is one of the table, it is declared by the
/// executing Job's Partition, and it is bound to a Task of the
/// configuration. (Kept at the end of the file: declared beside
/// `raise_core`, it changed the solver's search enough to lose
/// `lemma_reinit_round`, a proof that has nothing to do with it.)
pub open spec fn raise_accepts<K: KernelOps, T: Tables>(k: &K, tables: &T, i: int) -> bool {
    &&& 0 <= i < spec_signal_count_of(tables)
    &&& k.spec_depth() > 0
    &&& k.spec_part()[crate::arch::bound::top_task(k)] == spec_signal_of(tables, i).partition as int
    &&& (spec_signal_of(tables, i).task as int) < k.task_count_spec()
}

/// The premise of `ArchState::extend` (R9.5; 2026-11-21) as the Target
/// enforces it: the watchdog is started at boot (`boot_core`) and fed only
/// at the end of a time-base entry (`timer_core`), which is also where the
/// counter is read; its timeout is `WATCHDOG_HOUSEKEEPING_PERIODS`
/// housekeeping periods of the time base (`watchdog_reload`). So in a
/// system that keeps running, two consecutive readings of the counter in
/// time-base entries are less than that timeout apart, or the Target has
/// been reset. The timeout is below a five-hundredth of the counter's
/// period, so such readings are always less than one period apart. What
/// stays assumed: that the watchdog fires as loaded (nRF52840 WDT; the
/// rig's boot-check suite runs a case that is never fed and resets).
pub proof fn lemma_watchdog_timeout_within_a_counter_period()
    ensures
        (HOUSEKEEPING_PERIOD as int) * (WATCHDOG_HOUSEKEEPING_PERIODS as int) * 500 < super::plan::counter_period(),
{
}

/// The largest Endpoint payload the Generator accepts (PR-14, task 21.2).
pub const MAX_MESSAGE_BYTES: u32 = 65_532;

/// Word `j` of the words that start at address `a` of a memory.
pub open spec fn mem_word(m: Map<int, int>, a: int, j: int) -> int {
    m[a + 4 * j]
}

/// When the Endpoint message copy copies `len` bytes from `src` to `dst`
/// in full (2026-11-21): both ranges word-aligned, a whole number of words
/// of at most `MAX_MESSAGE_BYTES`, neither range past the end of the
/// address space, and the two ranges disjoint.
pub open spec fn copy_ok(dst: int, src: int, len: int) -> bool {
    &&& len % 4 == 0 && dst % 4 == 0 && src % 4 == 0
    &&& dst + len <= 0xFFFF_FFFF && src + len <= 0xFFFF_FFFF
    &&& len <= MAX_MESSAGE_BYTES
    &&& (dst + len <= src || src + len <= dst)
}

/// What the Endpoint message copy does to the memory, `m0` before and
/// `m1` after: no word outside the destination range changes, and under
/// `copy_ok` every word of the destination is the source's word before.
/// The most words one re-initialization zeroes (PR-16): the bound of the
/// reset handler's walk (`rsk-entry`, `RAM_WORDS`), 256 KiB.
pub const REINIT_WORDS: u32 = 65_536;

/// What `Cm4Hw::zero_words(start, end)` leaves of the memory `m0` in `m1`
/// (R14.5, 2026-12-05): every word that differs is an aligned word of
/// `start..end` and is zero, and when the range is one of whole words no
/// longer than `REINIT_WORDS`, each of its words is zero.
pub open spec fn zeroed(m0: Map<int, int>, m1: Map<int, int>, start: int, end: int) -> bool {
    &&& forall|x: int| #[trigger] m1[x] != m0[x] ==> start <= x < end && x % 4 == 0 && m1[x] == 0
    &&& (start % 4 == 0 && end % 4 == 0 && start <= end && end - start <= 4 * REINIT_WORDS)
        ==> forall|x: int| start <= x < end && x % 4 == 0 ==> #[trigger] m1[x] == 0
}

/// The most entries of an initialization table the reset handler walks
/// (PR-16): one `.bss` or `.data` range per Partition plus the Kernel's
/// and the shared region's.
pub const IMAGE_RANGES: u32 = 16;

/// Entry `i` of the linker's zero table (`data` false, `__rsk_bss_table`)
/// or copy table (`data` true, `__rsk_data_table`) as `(start, end, load)`
/// (2026-12-06). Uninterpreted: the tables are the binary's, read by the
/// trusted leaf `Cm4Hw::image_entry`; the Config_Checker compares them with
/// the layout (`init_table_check`, `check_data_table`).
pub uninterp spec fn spec_image_entry(data: bool, i: int) -> (u32, u32, u32);

/// An entry that ends a table: `start` and `end` both zero.
pub open spec fn image_end(e: (u32, u32, u32)) -> bool {
    e.0 == 0 && e.1 == 0
}

/// Entry `k` is one the reset handler's walk reaches: among the first
/// `IMAGE_RANGES` and before the table's end.
pub open spec fn image_live(data: bool, k: int) -> bool {
    0 <= k < IMAGE_RANGES && image_upto(data, k + 1)
}

/// `x` is an aligned word of the range of an entry the walk reaches.
pub open spec fn in_live_range(data: bool, x: int) -> bool {
    exists|k: int| #[trigger] image_live(data, k) && spec_image_entry(data, k).0 <= x < spec_image_entry(data, k).1 && x % 4 == 0
}

/// A range of whole words no longer than `REINIT_WORDS`.
pub open spec fn range_whole(start: int, end: int) -> bool {
    start % 4 == 0 && end % 4 == 0 && start <= end && end - start <= 4 * REINIT_WORDS
}

/// What the reset handler's zero walk leaves of the memory `m0` in `m1`
/// (R12.4; the audit's low finding 29, 2026-12-06): every word that
/// differs is zero and is an aligned word of a range the walk reaches,
/// and every such range of whole words is zero throughout.
pub open spec fn zero_walked(m0: Map<int, int>, m1: Map<int, int>) -> bool {
    &&& forall|x: int| #[trigger] m1[x] != m0[x] ==> m1[x] == 0 && in_live_range(false, x)
    &&& forall|k: int, x: int| #[trigger] image_live(false, k) && range_whole(spec_image_entry(false, k).0 as int, spec_image_entry(false, k).1 as int)
            && spec_image_entry(false, k).0 <= x < spec_image_entry(false, k).1 && x % 4 == 0 ==> #[trigger] m1[x] == 0
}

/// What `Cm4Hw::fill_words(start, end, load, true)` leaves of `m0` in `m1`:
/// every word that differs is an aligned word of `start..end`, and when
/// the range is one of whole words, the source is word-aligned, does not
/// pass the end of the address space and shares no byte with the range,
/// each word of the range is the source's word before.
pub open spec fn loaded(m0: Map<int, int>, m1: Map<int, int>, start: int, end: int, load: int) -> bool {
    &&& forall|x: int| #[trigger] m1[x] != m0[x] ==> start <= x < end && x % 4 == 0
    &&& load_ok(start, end, load) ==> forall|j: int| 0 <= j < (end - start) / 4 ==> #[trigger] mem_word(m1, start, j) == mem_word(m0, load, j)
}

pub open spec fn load_ok(start: int, end: int, load: int) -> bool {
    &&& range_whole(start, end) && load % 4 == 0
    &&& load + (end - start) <= 0xFFFF_FFFF
    &&& (end <= load || load + (end - start) <= start)
}

/// What the reset handler's copy walk leaves of `m0` in `m1` (R12.4;
/// 2026-12-06): every word that differs is an aligned word of a range the
/// walk reaches, and a table of one entry (the Generator's: the Kernel's
/// initialized data, `check_data_table`) leaves that entry's range holding
/// its load image (`loaded`).
pub open spec fn data_walked(m0: Map<int, int>, m1: Map<int, int>) -> bool {
    &&& forall|x: int| #[trigger] m1[x] != m0[x] ==> in_live_range(true, x)
    &&& (!image_end(spec_image_entry(true, 0)) && image_end(spec_image_entry(true, 1)))
        ==> loaded(m0, m1, spec_image_entry(true, 0).0 as int, spec_image_entry(true, 0).1 as int, spec_image_entry(true, 0).2 as int)
}

/// The first `i` entries of a table are before its end. Opaque: the
/// walks use it through the three lemmas below, never the quantifier (in
/// their bodies it sent the prover into a loop of instantiations).
#[verifier::opaque]
pub open spec fn image_upto(data: bool, i: int) -> bool {
    forall|j: int| 0 <= j < i ==> !image_end(#[trigger] spec_image_entry(data, j))
}

pub proof fn lemma_upto_zero(data: bool)
    ensures image_upto(data, 0),
{
    reveal(image_upto);
}

pub proof fn lemma_upto_step(data: bool, i: int)
    requires image_upto(data, i), !image_end(spec_image_entry(data, i)),
    ensures image_upto(data, i + 1),
{
    reveal(image_upto);
}

pub proof fn lemma_upto_at(data: bool, i: int, j: int)
    requires image_upto(data, i), 0 <= j < i,
    ensures !image_end(spec_image_entry(data, j)),
{
    reveal(image_upto);
}

/// The zero walk's loop invariant after `i` entries: `zero_walked` with
/// the ranges of the first `i` entries zeroed.
#[verifier::opaque]
pub open spec fn zero_inv(m0: Map<int, int>, m: Map<int, int>, i: int) -> bool {
    &&& forall|x: int| #[trigger] m[x] != m0[x] ==> m[x] == 0 && in_live_range(false, x)
    &&& forall|k: int, x: int| 0 <= k < i && range_whole(#[trigger] spec_image_entry(false, k).0 as int, spec_image_entry(false, k).1 as int)
            && spec_image_entry(false, k).0 <= x < spec_image_entry(false, k).1 && x % 4 == 0 ==> #[trigger] m[x] == 0
}

proof fn lemma_zero_start(m0: Map<int, int>)
    ensures zero_inv(m0, m0, 0),
{
    reveal(zero_inv);
}

proof fn lemma_zero_step(m0: Map<int, int>, ma: Map<int, int>, mb: Map<int, int>, i: int)
    requires
        0 <= i < IMAGE_RANGES,
        zero_inv(m0, ma, i),
        image_upto(false, i + 1),
        zeroed(ma, mb, spec_image_entry(false, i).0 as int, spec_image_entry(false, i).1 as int),
    ensures zero_inv(m0, mb, i + 1),
{
    reveal(zero_inv);
    let e = spec_image_entry(false, i);
    assert(image_live(false, i));
    assert forall|x: int| #[trigger] mb[x] != m0[x] implies mb[x] == 0 && in_live_range(false, x) by {
        if mb[x] != ma[x] {
            assert(e.0 <= x < e.1 && x % 4 == 0 && mb[x] == 0);
        } else {
            assert(ma[x] != m0[x]);
        }
    }
    assert forall|k: int, x: int| 0 <= k < i + 1 && range_whole(#[trigger] spec_image_entry(false, k).0 as int, spec_image_entry(false, k).1 as int)
        && spec_image_entry(false, k).0 <= x < spec_image_entry(false, k).1 && x % 4 == 0 implies #[trigger] mb[x] == 0 by {
        if k < i {
            assert(ma[x] == 0);
            if mb[x] != ma[x] {
            }
        }
    }
}

proof fn lemma_zero_end(m0: Map<int, int>, m: Map<int, int>, i: int)
    requires
        0 <= i <= IMAGE_RANGES,
        zero_inv(m0, m, i),
        i == IMAGE_RANGES || image_end(spec_image_entry(false, i)),
    ensures zero_walked(m0, m),
{
    reveal(zero_inv);
    assert forall|k: int, x: int| #[trigger] image_live(false, k) && range_whole(spec_image_entry(false, k).0 as int, spec_image_entry(false, k).1 as int)
        && spec_image_entry(false, k).0 <= x < spec_image_entry(false, k).1 && x % 4 == 0 implies #[trigger] m[x] == 0 by {
        if k >= i {
            lemma_upto_at(false, k + 1, i);
        }
    }
}

/// The copy walk's loop invariant after `i` entries.
#[verifier::opaque]
pub open spec fn data_inv(m0: Map<int, int>, m: Map<int, int>, i: int) -> bool {
    &&& forall|x: int| #[trigger] m[x] != m0[x] ==> in_live_range(true, x)
    &&& i == 0 ==> m == m0
    &&& i == 1 ==> loaded(m0, m, spec_image_entry(true, 0).0 as int, spec_image_entry(true, 0).1 as int, spec_image_entry(true, 0).2 as int)
}

proof fn lemma_data_start(m0: Map<int, int>)
    ensures data_inv(m0, m0, 0),
{
    reveal(data_inv);
}

proof fn lemma_data_step(m0: Map<int, int>, ma: Map<int, int>, mb: Map<int, int>, i: int)
    requires
        0 <= i < IMAGE_RANGES,
        data_inv(m0, ma, i),
        image_upto(true, i + 1),
        loaded(ma, mb, spec_image_entry(true, i).0 as int, spec_image_entry(true, i).1 as int, spec_image_entry(true, i).2 as int),
    ensures data_inv(m0, mb, i + 1),
{
    reveal(data_inv);
    let e = spec_image_entry(true, i);
    assert(image_live(true, i));
    assert forall|x: int| #[trigger] mb[x] != m0[x] implies in_live_range(true, x) by {
        if mb[x] != ma[x] {
            assert(e.0 <= x < e.1 && x % 4 == 0);
        } else {
            assert(ma[x] != m0[x]);
        }
    }
}

proof fn lemma_data_end(m0: Map<int, int>, m: Map<int, int>, i: int)
    requires
        0 <= i <= IMAGE_RANGES,
        data_inv(m0, m, i),
        image_upto(true, i),
        i == IMAGE_RANGES || image_end(spec_image_entry(true, i)),
    ensures data_walked(m0, m),
{
    reveal(data_inv);
    if !image_end(spec_image_entry(true, 0)) && image_end(spec_image_entry(true, 1)) {
        if i >= 2 {
            lemma_upto_at(true, i, 1);
        }
        assert(i == 1);
    }
}

pub open spec fn copied(m0: Map<int, int>, m1: Map<int, int>, dst: int, src: int, len: int) -> bool {
    &&& copy_ok(dst, src, len) ==> forall|j: int| 0 <= j < len / 4 ==> #[trigger] mem_word(m1, dst, j) == mem_word(m0, src, j)
    &&& forall|a: int| !(dst <= a < dst + len) ==> #[trigger] m1[a] == m0[a]
}

/// The peer-state flag an Endpoint operation's argument names: the
/// Endpoint's index and the role performing the operation (`role_slot`).
pub open spec fn spec_role_slot(arg: u32) -> int {
    (arg & 0xFF) as int * MAX_ROLES as int + ((arg >> 8) & 0xF) as int
}

/// The `len / 4` words of a message at `ptr` in a memory.
pub open spec fn message_at(m: Map<int, int>, ptr: int, len: int) -> Seq<int> {
    Seq::new((len / 4) as nat, |j: int| mem_word(m, ptr, j))
}

/// The messages in transit on a channel: every word of each occupied
/// slot, oldest first (R39.4; 2026-11-21). `channel_labels` is the first
/// word of each.
pub open spec fn channel_messages(m: Map<int, int>, base: int, cfg: EndpointCfg, d: int, f: crate::logic::endpoint::Fifo) -> Seq<Seq<int>> {
    f.view(cfg.capacity as int).map(|i: int, slot: int| message_at(m, slot_addr(base, cfg, d, slot), cfg.payload as int))
}

/// What the message statements take as given of the generated
/// configuration and the caller's buffer (2026-11-21): the Endpoint
/// storage and the Endpoint's offset in it are word-aligned, the buffer
/// ends inside the address space, and the buffer lies outside the slots of
/// the channel. The storage is a static of words in the Kernel's RAM and a
/// Partition's buffer lies in that Partition's RAM (`message_permitted`),
/// which R16.1 keeps apart; no executable check in the cores states it.
pub open spec fn message_premise<T: Tables>(tables: &T, e: int, d: int, ptr: int, len: int) -> bool {
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    &&& base % 4 == 0 && cfg.storage as int % 4 == 0
    &&& ptr + len <= 0xFFFF_FFFF
    &&& (ptr + len <= slot_addr(base, cfg, d, 0) || slot_addr(base, cfg, d, cfg.capacity as int) <= ptr)
}

/// An Endpoint's slots lie in the Endpoint storage at a word-aligned offset:
/// all `roles * roles` channels of `capacity` slots of `payload` bytes.
pub open spec fn endpoint_placed(cfg: EndpointCfg, total: int) -> bool {
    &&& cfg.storage as int % 4 == 0
    &&& cfg.storage as int + (cfg.roles as int * cfg.roles as int) * cfg.capacity as int * cfg.payload as int <= total
}

/// R16.1 for the Endpoint storage, as a fact of the linked configuration
/// (2026-11-21): the storage starts at a word, every Endpoint's slots lie
/// inside it at a word-aligned offset, and no buffer a Partition may hand
/// to an Endpoint operation (`message_permitted`: a range of that
/// Partition's RAM interval) shares a byte with the storage or reaches the
/// last byte of the address space. No Kernel code tests it: the
/// Config_Checker establishes it of each binary from the storage's symbol
/// and the two images (`image_v::storage_placed_ok`; assumption A14 of the
/// Verification_Plan). Under it
/// `message_premise` holds of every operation `endpoint_args` admits
/// (`lemma_placed_premise`), so the message statements depend on the
/// configuration alone and on nothing of the call.
pub open spec fn storage_placed<K: KernelOps, T: Tables>(k: &K, tables: &T) -> bool {
    let base = spec_storage_base_of(tables);
    let total = spec_storage_len_of(tables);
    &&& base % 4 == 0
    &&& forall|e: int| 0 <= e < spec_endpoint_count_of(tables) ==> endpoint_placed(#[trigger] spec_endpoint_of(tables, e), total)
    &&& forall|p: int, ptr: int, len: int| 0 <= p < k.partition_count_spec() && #[trigger] k.message_permitted_spec(p, ptr, len)
        ==> ptr + len <= 0xFFFF_FFFF && (ptr + len <= base || base + total <= ptr)
}

/// R16.1 for R39 between two Kernel entries (2026-11-22): the Endpoint
/// storage keeps every word while a Job executes. `h1` is the hardware
/// state an entry left and `h2` the one the next entry finds; between them
/// a Job of Partition `p` ran unprivileged under its view, so a word
/// changed only if the MPU let it write one of the word's bytes
/// (`hw_model::job_writes_only`, HW-09). The storage lies in the Kernel's
/// RAM interval, which the Config_Checker checks of every binary
/// (`image_v::storage_in_kernel_ram_ok`), and no view grants a write
/// there (`hw_model::lemma_hw_partition_isolation`). So a message a send
/// stored is the message a later receive copies out, whatever Jobs ran in
/// between: `send_message_ok` and `recv_message_ok` speak of the same
/// words.
pub proof fn theorem_storage_kept_between_entries<T: Tables, const NP: usize>(
    tables: &T, layout: &crate::logic::mpu::Layout<NP>, p: int, vp: &crate::logic::mpu::View, h1: HwModel, h2: HwModel,
)
    requires
        layout.wf(), 0 <= p < NP, layout.is_view_of(p, vp),
        hw_model::job_writes_only(vp, h1.mem, h2.mem),
        // The storage lies in the Kernel's RAM.
        layout.kernel_ram.base as int <= spec_storage_base_of(tables),
        spec_storage_base_of(tables) + spec_storage_len_of(tables) <= layout.kernel_ram.end(),
    ensures
        forall|a: int| spec_storage_base_of(tables) <= a && a + 4 <= spec_storage_base_of(tables) + spec_storage_len_of(tables)
            ==> #[trigger] h2.mem[a] == h1.mem[a],
{
    assert forall|a: int| spec_storage_base_of(tables) <= a && a + 4 <= spec_storage_base_of(tables) + spec_storage_len_of(tables)
        implies #[trigger] h2.mem[a] == h1.mem[a] by {
        hw_model::lemma_kernel_ram_kept_between_entries(layout, p, vp, h1.mem, h2.mem, a);
    }
}

/// The premise of the message statements for the operation `arg` decodes:
/// a send by `role` to `peer` writes the channel `role * roles + peer`.
pub open spec fn send_premise<T: Tables>(tables: &T, arg: u32, ptr: int) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let peer = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    message_premise(tables, e, role * cfg.roles as int + peer, ptr, cfg.payload as int)
}

/// As `send_premise`: a receive by `role` from `from` reads the channel
/// `from * roles + role`.
pub open spec fn recv_premise<T: Tables>(tables: &T, arg: u32, ptr: int) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let from = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    message_premise(tables, e, from * cfg.roles as int + role, ptr, cfg.payload as int)
}

/// Under `storage_placed` the premise holds of every buffer a Partition
/// may hand over and every channel of an Endpoint of the table.
proof fn lemma_placed_premise<K: KernelOps, T: Tables>(k: &K, tables: &T, e: int, a: int, b: int, p: int, ptr: int)
    requires
        storage_placed(k, tables), 0 <= e < spec_endpoint_count_of(tables),
        0 <= a < spec_endpoint_of(tables, e).roles as int, 0 <= b < spec_endpoint_of(tables, e).roles as int,
        0 <= p < k.partition_count_spec(),
        k.message_permitted_spec(p, ptr, spec_endpoint_of(tables, e).payload as int),
    ensures message_premise(tables, e, a * spec_endpoint_of(tables, e).roles as int + b, ptr, spec_endpoint_of(tables, e).payload as int),
{
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    let total = spec_storage_len_of(tables);
    let n = cfg.roles as int;
    let cap = cfg.capacity as int;
    let pl = cfg.payload as int;
    let d = a * n + b;
    assert(endpoint_placed(cfg, total));
    assert(0 <= d && d + 1 <= n * n) by (nonlinear_arith)
        requires 0 <= a < n, 0 <= b < n, d == a * n + b;
    assert((d * cap + 0) * pl == d * (cap * pl) && (d * cap + cap) * pl == (d + 1) * (cap * pl)) by (nonlinear_arith);
    assert(0 <= d * (cap * pl) && (d + 1) * (cap * pl) <= (n * n) * cap * pl) by (nonlinear_arith)
        requires 0 <= d, d + 1 <= n * n, 0 <= cap, 0 <= pl;
    assert(slot_addr(base, cfg, d, 0) >= base);
    assert(slot_addr(base, cfg, d, cap) <= base + total);
}

/// An accepted send's effect on its channel's messages (R39.4, R40.3):
/// the channel gains, as its newest message, every word of the message as
/// it stood at `ptr` before the operation, the messages before it are as
/// they were, and the label recorded for the slot is that message's first
/// word.
pub open spec fn send_message_ok<T: Tables>(tables: &T, s0: ArchState, s1: ArchState, h0: HwModel, h1: HwModel, arg: u32, ptr: int) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let peer = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    let ch = spec_channel_index(e, role, peer);
    let d = role * cfg.roles as int + peer;
    let cap = cfg.capacity as int;
    let before = channel_before(s0.fifos[ch], cap);
    message_premise(tables, e, d, ptr, cfg.payload as int) ==>
        exists|slot: int| #![auto] 0 <= slot < cap
            && s1.fifos[ch].view(cap) == before.view(cap).push(slot)
            && channel_messages(h1.mem, base, cfg, d, s1.fifos[ch]) == channel_messages(h0.mem, base, cfg, d, before).push(message_at(h0.mem, ptr, cfg.payload as int))
            && h1.store[slot_addr(base, cfg, d, slot)] == mem_word(h0.mem, ptr, 0)
}

/// An accepted receive's effect on its channel's messages (R39.4, R40.4):
/// no word outside the receiver's buffer changes, the buffer then holds
/// every word of the channel's oldest message, and the channel's other
/// messages are as they were, in order.
pub open spec fn recv_message_ok<T: Tables>(tables: &T, s0: ArchState, s1: ArchState, h0: HwModel, h1: HwModel, arg: u32, ptr: int) -> bool {
    let e = (arg & 0xFF) as int;
    let role = ((arg >> 8) & 0xF) as int;
    let from = ((arg >> 12) & 0xF) as int;
    let cfg = spec_endpoint_of(tables, e);
    let base = spec_storage_base_of(tables);
    let ch = spec_channel_index(e, from, role);
    let d = from * cfg.roles as int + role;
    let cap = cfg.capacity as int;
    let before = channel_before(s0.fifos[ch], cap);
    &&& forall|a: int| !(ptr <= a < ptr + cfg.payload as int) ==> #[trigger] h1.mem[a] == h0.mem[a]
    &&& message_premise(tables, e, d, ptr, cfg.payload as int) ==> {
        &&& message_at(h1.mem, ptr, cfg.payload as int) == channel_messages(h0.mem, base, cfg, d, before)[0]
        &&& channel_messages(h1.mem, base, cfg, d, s1.fifos[ch]) == channel_messages(h0.mem, base, cfg, d, before).drop_first()
    }
}

/// A slot of a channel lies inside the channel's slots, and its address
/// is word-aligned when the storage and the payload are.
proof fn lemma_slot_in_channel(base: int, cfg: EndpointCfg, d: int, slot: int)
    requires 0 <= slot < cfg.capacity as int, cfg.payload >= 4, cfg.payload % 4 == 0,
    ensures
        slot_addr(base, cfg, d, 0) <= slot_addr(base, cfg, d, slot),
        slot_addr(base, cfg, d, slot) + cfg.payload as int <= slot_addr(base, cfg, d, cfg.capacity as int),
        base % 4 == 0 && cfg.storage as int % 4 == 0 ==> slot_addr(base, cfg, d, slot) % 4 == 0,
{
    let pl = cfg.payload as int;
    let cap = cfg.capacity as int;
    let q = pl / 4;
    assert((d * cap + slot) * pl == (d * cap) * pl + slot * pl) by (nonlinear_arith);
    assert((d * cap + cap) * pl == (d * cap) * pl + cap * pl) by (nonlinear_arith);
    assert((d * cap + 0) * pl == (d * cap) * pl) by (nonlinear_arith);
    assert(0 <= slot * pl && slot * pl + pl <= cap * pl) by (nonlinear_arith)
        requires 0 <= slot < cap, pl >= 4;
    assert((d * cap + slot) * pl == 4 * ((d * cap + slot) * q)) by (nonlinear_arith)
        requires pl == 4 * q;
}

/// Two distinct slots of a channel do not share a byte.
proof fn lemma_slot_ranges_apart(base: int, cfg: EndpointCfg, d: int, s1: int, s2: int)
    requires cfg.payload >= 1, s1 != s2,
    ensures slot_addr(base, cfg, d, s1) + cfg.payload as int <= slot_addr(base, cfg, d, s2)
        || slot_addr(base, cfg, d, s2) + cfg.payload as int <= slot_addr(base, cfg, d, s1),
{
    let pl = cfg.payload as int;
    let x = d * cfg.capacity as int;
    assert((x + s1) * pl + pl <= (x + s2) * pl || (x + s2) * pl + pl <= (x + s1) * pl) by (nonlinear_arith)
        requires pl >= 1, s1 != s2;
}

/// The messages after a push: the old messages, then the copied one.
proof fn lemma_send_messages(base: int, cfg: EndpointCfg, d: int, before: crate::logic::endpoint::Fifo, after: crate::logic::endpoint::Fifo, slot: int, m0: Map<int, int>, m1: Map<int, int>, ptr: int)
    requires
        cfg.payload >= 4, cfg.payload % 4 == 0, before.wf(cfg.capacity as int), (before.count as int) < cfg.capacity as int,
        after.view(cfg.capacity as int) == before.view(cfg.capacity as int).push(slot),
        slot == (before.head as int + before.count as int) % cfg.capacity as int,
        copy_ok(slot_addr(base, cfg, d, slot), ptr, cfg.payload as int),
        copied(m0, m1, slot_addr(base, cfg, d, slot), ptr, cfg.payload as int),
    ensures
        channel_messages(m1, base, cfg, d, after) == channel_messages(m0, base, cfg, d, before).push(message_at(m0, ptr, cfg.payload as int)),
{
    let cap = cfg.capacity as int;
    let pl = cfg.payload as int;
    let dst = slot_addr(base, cfg, d, slot);
    lemma_next_slot_fresh(before, cfg.capacity as int);
    let ma = channel_messages(m1, base, cfg, d, after);
    let mb = channel_messages(m0, base, cfg, d, before);
    assert forall|i: int| 0 <= i < before.count implies ma[i] == mb[i] by {
        let s = before.view(cap)[i];
        lemma_slot_ranges_apart(base, cfg, d, s, slot);
        let a = slot_addr(base, cfg, d, s);
        assert forall|j: int| 0 <= j < pl / 4 implies mem_word(m1, a, j) == mem_word(m0, a, j) by {
            assert(!(dst <= a + 4 * j < dst + pl));
            assert(m1[a + 4 * j] == m0[a + 4 * j]);
        }
        assert(message_at(m1, a, pl) =~= message_at(m0, a, pl));
    }
    assert(message_at(m1, dst, pl) =~= message_at(m0, ptr, pl));
    assert(ma =~= mb.push(message_at(m0, ptr, pl)));
}

/// The messages after a pop: the oldest is the one copied out, the rest
/// are as they were.
proof fn lemma_recv_messages(base: int, cfg: EndpointCfg, d: int, before: crate::logic::endpoint::Fifo, after: crate::logic::endpoint::Fifo, m0: Map<int, int>, m1: Map<int, int>, ptr: int)
    requires
        cfg.payload >= 4, cfg.payload % 4 == 0, before.wf(cfg.capacity as int), (before.count as int) > 0,
        after.view(cfg.capacity as int) == before.view(cfg.capacity as int).drop_first(),
        copy_ok(ptr, slot_addr(base, cfg, d, before.view(cfg.capacity as int)[0]), cfg.payload as int),
        copied(m0, m1, ptr, slot_addr(base, cfg, d, before.view(cfg.capacity as int)[0]), cfg.payload as int),
        ptr + cfg.payload as int <= slot_addr(base, cfg, d, 0) || slot_addr(base, cfg, d, cfg.capacity as int) <= ptr,
    ensures
        message_at(m1, ptr, cfg.payload as int) == channel_messages(m0, base, cfg, d, before)[0],
        channel_messages(m1, base, cfg, d, after) == channel_messages(m0, base, cfg, d, before).drop_first(),
{
    let cap = cfg.capacity as int;
    let pl = cfg.payload as int;
    let src = slot_addr(base, cfg, d, before.view(cap)[0]);
    let ma = channel_messages(m1, base, cfg, d, after);
    let mb = channel_messages(m0, base, cfg, d, before);
    assert(message_at(m1, ptr, pl) =~= message_at(m0, src, pl));
    assert forall|i: int| 0 <= i < before.count - 1 implies ma[i] == mb[i + 1] by {
        let s = before.view(cap)[i + 1];
        assert(s == (before.head as int + (i + 1)) % cap);
        assert(0 <= s < cap);
        lemma_slot_in_channel(base, cfg, d, s);
        let a = slot_addr(base, cfg, d, s);
        assert(after.view(cap)[i] == s);
        assert forall|j: int| 0 <= j < pl / 4 implies mem_word(m1, a, j) == mem_word(m0, a, j) by {
            assert(!(ptr <= a + 4 * j < ptr + pl));
            assert(m1[a + 4 * j] == m0[a + 4 * j]);
        }
        assert(message_at(m1, a, pl) =~= message_at(m0, a, pl));
    }
    assert(ma =~= mb.drop_first());
}

impl Cm4Hw {
    /// Trusted (UJ-056; docs/proof_assumptions.toml): one volatile read of
    /// a word of the SRAM, which is the memory model's word at `a`.
    #[verifier::external_body]
    #[inline(always)]
    fn ram_read(&self, a: u32) -> (w: u32)
        ensures w as int == self.model@.mem[a as int],
    {
        super::unsafe_module::hw::ram_word(a)
    }

    /// Trusted (UJ-056a): one volatile write of a word of the SRAM.
    #[verifier::external_body]
    #[inline(always)]
    fn ram_write(&mut self, a: u32, w: u32)
        ensures final(self).model@ == (HwModel { mem: old(self).model@.mem.insert(a as int, w as int), ..old(self).model@ }),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        super::unsafe_module::hw::set_ram_word(a, w)
    }

    /// Trusted (UJ-056, A-P2): `ram_read` of a word of the Endpoint
    /// storage, with what the label record says of it: the storage is
    /// Kernel-owned (R16.1) and `copy_in` its only writer, so a recorded
    /// word is the word read.
    #[verifier::external_body]
    #[inline(always)]
    fn read_label(&self, a: u32) -> (w: u32)
        ensures w as int == self.model@.mem[a as int],
            self.model@.store.contains_key(a as int) ==> w as int == self.model@.store[a as int],
    {
        super::unsafe_module::hw::ram_word(a)
    }

    /// The re-initialization of a Partition's RAM image (R14.5; the
    /// audit's low finding 29, 2026-12-05): the words of `start..end` are
    /// zeroed. Until this date the walk was a raw-pointer loop of the
    /// Kernel_Unsafe_Module, justified by review (UJ-041). Total for every
    /// argument: nothing is written unless both ends are word-aligned and
    /// `start <= end`. Every word that changes is an aligned word of the
    /// range and is zero afterwards, so nothing outside the range is
    /// written; and a range of at most `REINIT_WORDS` words is zeroed
    /// whole (`zeroed`). That the range handed in is the restarted
    /// Partition's own (entry `p + 1` of the linker's zero table, inside
    /// that Partition's RAM above its stack) is the Config_Checker's
    /// finding of each binary (`tables_v::init_table_check`).
    pub fn zero_words(&mut self, start: u32, end: u32)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            zeroed(old(self).model@.mem, final(self).model@.mem, start as int, end as int),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        // Since 2026-12-06 the loop is the one the reset handler's walks
        // run, with nothing read.
        self.fill_words(start, end, 0, false)
    }

    /// Trusted (UJ-041; docs/proof_assumptions.toml): one entry of the
    /// linker's zero or copy table, read and nothing written. The index is
    /// below `IMAGE_RANGES` (the precondition).
    #[verifier::external_body]
    #[inline(always)]
    fn image_entry(&self, data: bool, i: u32) -> (e: (u32, u32, u32))
        requires i < IMAGE_RANGES,
        ensures e == spec_image_entry(data, i as int),
    {
        super::unsafe_module::hw::image_entry(data, i)
    }

    /// The range of a Partition's re-initialization (R14.5; 2026-12-06):
    /// entry `p + 1` of the linker's zero table, zeroed (`zero_words`), or
    /// nothing written when the table ends before that entry or the entry
    /// is not among the `IMAGE_RANGES` walked. Until this date the search
    /// was a raw-pointer walk of the Kernel_Unsafe_Module (`init_range`,
    /// UJ-041); it reads through the leaf of the reset handler's walks now.
    pub fn reinit(&mut self, p: u8)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            image_live(false, p as int + 1)
                ==> zeroed(old(self).model@.mem, final(self).model@.mem, spec_image_entry(false, p as int + 1).0 as int, spec_image_entry(false, p as int + 1).1 as int),
            !image_live(false, p as int + 1) ==> final(self).model@.mem == old(self).model@.mem,
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        let mut i: u32 = 0;
        let mut e = self.image_entry(false, 0);
        proof {
            lemma_upto_zero(false);
        }
        while i < p as u32 + 1 && i + 1 < IMAGE_RANGES && !(e.0 == 0 && e.1 == 0)
            invariant
                i <= p as u32 + 1, i < IMAGE_RANGES,
                e == spec_image_entry(false, i as int),
                image_upto(false, i as int),
                self.model@ == old(self).model@,
                self.dropped == old(self).dropped, self.discarded == old(self).discarded,
            decreases IMAGE_RANGES - i,
        {
            proof {
                lemma_upto_step(false, i as int);
            }
            i += 1;
            e = self.image_entry(false, i);
        }
        if i == p as u32 + 1 && !(e.0 == 0 && e.1 == 0) {
            proof {
                lemma_upto_step(false, i as int);
            }
            self.zero_words(e.0, e.1);
        } else {
            proof {
                if image_live(false, p as int + 1) {
                    assert(p as int + 1 < IMAGE_RANGES);
                    assert(i as int <= p as int + 1);
                    assert(image_end(spec_image_entry(false, i as int)));
                    lemma_upto_at(false, p as int + 2, i as int);
                    assert(false);
                }
            }
        }
    }

    /// One range of the reset handler's walks (R12.4; the audit's low
    /// finding 29, 2026-12-06) and of a Partition's re-initialization: the
    /// words of `start..end` are zeroed (`data` false, `load` not used) or
    /// written from the words at `load` (`data` true). Total for every
    /// argument: nothing is written unless both ends are word-aligned and
    /// `start <= end`, and for a copy unless `load` is word-aligned and
    /// the source does not pass the end of the address space. Every word
    /// that changes is an aligned word of the range; a range of at most
    /// `REINIT_WORDS` words is zeroed whole (`zeroed`), or, sharing no
    /// byte with its source, then holds the source's words (`loaded`).
    pub fn fill_words(&mut self, start: u32, end: u32, load: u32, data: bool)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            data ==> loaded(old(self).model@.mem, final(self).model@.mem, start as int, end as int, load as int),
            !data ==> zeroed(old(self).model@.mem, final(self).model@.mem, start as int, end as int),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        if start % 4 != 0 || end % 4 != 0 || start > end || (data && (load % 4 != 0 || end - start > u32::MAX - load)) {
            return;
        }
        let len: u32 = end - start;
        let ghost m0 = self.model@.mem;
        let mut i: u32 = 0;
        // The bound (PR-16): at most `REINIT_WORDS` words, the bound the
        // reset handler's walk has had.
        while i < len && i < 4 * REINIT_WORDS
            invariant
                start % 4 == 0, end % 4 == 0, start <= end, len == end - start,
                i % 4 == 0, i <= len, i <= 4 * REINIT_WORDS,
                data ==> load % 4 == 0 && load as int + len as int <= u32::MAX as int,
                self.model@ == (HwModel { mem: self.model@.mem, ..old(self).model@ }),
                m0 == old(self).model@.mem,
                self.dropped == old(self).dropped, self.discarded == old(self).discarded,
                forall|x: int| !(start as int <= x < start as int + i as int && x % 4 == 0) ==> #[trigger] self.model@.mem[x] == m0[x],
                !data ==> forall|x: int| start as int <= x < start as int + i as int && x % 4 == 0 ==> #[trigger] self.model@.mem[x] == 0,
                (data && (end as int <= load as int || load as int + len as int <= start as int))
                    ==> forall|j: int| 0 <= j < i as int / 4 ==> #[trigger] mem_word(self.model@.mem, start as int, j) == mem_word(m0, load as int, j),
            decreases len - i,
        {
            let ghost m1 = self.model@.mem;
            let w = if data { self.ram_read(load + i) } else { 0 };
            self.ram_write(start + i, w);
            proof {
                let m2 = self.model@.mem;
                if data && (end as int <= load as int || load as int + len as int <= start as int) {
                    assert(m1[load as int + i as int] == m0[load as int + i as int]);
                    assert forall|j: int| 0 <= j < (i as int + 4) / 4 implies #[trigger] mem_word(m2, start as int, j) == mem_word(m0, load as int, j) by {
                        if j < i as int / 4 {
                            assert(mem_word(m1, start as int, j) == mem_word(m0, load as int, j));
                        }
                    }
                }
            }
            i += 4;
        }
    }

    /// One of the reset handler's two walks (R12.4; the audit's low
    /// finding 29, 2026-12-06): each range of the linker's zero table
    /// (`data` false) or copy table (`data` true) up to the table's end,
    /// and no more than `IMAGE_RANGES` of them, through `fill_words`.
    /// Until this date two raw-pointer loops of `rsk-entry`'s `Reset`,
    /// justified by review (UJ-101). Proven: `zero_walked` of the zero
    /// walk, `data_walked` of the copy walk. Verified without loop
    /// isolation: with it the prover ran out of its limit.
    #[verifier::loop_isolation(false)]
    pub fn boot_walk(&mut self, data: bool)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            data ==> data_walked(old(self).model@.mem, final(self).model@.mem),
            !data ==> zero_walked(old(self).model@.mem, final(self).model@.mem),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        let ghost m0 = self.model@.mem;
        let ghost mut stop: int = 0;
        let mut i: u32 = 0;
        proof {
            lemma_zero_start(m0);
            lemma_data_start(m0);
            lemma_upto_zero(data);
        }
        while i < IMAGE_RANGES
            invariant
                0 <= stop <= IMAGE_RANGES,
                i == stop || (i == IMAGE_RANGES && image_end(spec_image_entry(data, stop))),
                image_upto(data, stop),
                self.model@ == (HwModel { mem: self.model@.mem, ..old(self).model@ }),
                m0 == old(self).model@.mem,
                self.dropped == old(self).dropped, self.discarded == old(self).discarded,
                data ==> data_inv(m0, self.model@.mem, stop),
                !data ==> zero_inv(m0, self.model@.mem, stop),
            decreases IMAGE_RANGES - i,
        {
            let e = self.image_entry(data, i);
            let ghost ma = self.model@.mem;
            if e.0 == 0 && e.1 == 0 {
                i = IMAGE_RANGES;
            } else {
                self.fill_words(e.0, e.1, e.2, data);
                proof {
                    lemma_upto_step(data, stop);
                    if data {
                        lemma_data_step(m0, ma, self.model@.mem, stop);
                    } else {
                        lemma_zero_step(m0, ma, self.model@.mem, stop);
                    }
                    stop = stop + 1;
                }
                i += 1;
            }
        }
        proof {
            if data {
                lemma_data_end(m0, self.model@.mem, stop);
            } else {
                lemma_zero_end(m0, self.model@.mem, stop);
            }
        }
    }

    /// **The memory image of the reset path (R12.4; the audit's low
    /// finding 29, 2026-12-06):** the zero walk, then the copy walk, as
    /// `rsk-entry`'s `Reset` ran them in two raw-pointer loops until this
    /// date. It uses no static of the Kernel (`Cm4Hw` holds none), so it
    /// may run before the image it writes exists.
    pub fn boot_image(&mut self)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            exists|mid: Map<int, int>| zero_walked(old(self).model@.mem, mid) && #[trigger] data_walked(mid, final(self).model@.mem),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        self.boot_walk(false);
        let ghost mid = self.model@.mem;
        self.boot_walk(true);
        assert(data_walked(mid, self.model@.mem));
    }

    /// The Endpoint message copy (task 21.2; DD-09, R42.2): `len` bytes
    /// from `src` to `dst` by words, proven for every length (2026-11-21;
    /// before, a bounded Kani check of an unverified loop). Total for
    /// every argument: nothing is copied unless both ranges are
    /// word-aligned, `len` is a multiple of 4, and neither range wraps the
    /// address space. Nothing outside the destination range is written,
    /// and for disjoint ranges of at most `MAX_MESSAGE_BYTES` the
    /// destination then holds the source's words (`copied`).
    pub fn copy_words(&mut self, dst: u32, src: u32, len: u32)
        ensures final(self).model@ == (HwModel { mem: final(self).model@.mem, ..old(self).model@ }),
            copied(old(self).model@.mem, final(self).model@.mem, dst as int, src as int, len as int),
            final(self).dropped == old(self).dropped, final(self).discarded == old(self).discarded,
    {
        if len % 4 != 0 || dst % 4 != 0 || src % 4 != 0 {
            return;
        }
        if len > u32::MAX - dst || len > u32::MAX - src {
            return;
        }
        let ghost m0 = self.model@.mem;
        let mut i: u32 = 0;
        // The bound (PR-16): a message is at most `MAX_MESSAGE_BYTES` (the
        // Generator's payload limit), so at most that many bytes are copied.
        while i < len && i < MAX_MESSAGE_BYTES
            invariant
                i % 4 == 0, i <= len, len % 4 == 0,
                dst as int + len as int <= u32::MAX as int, src as int + len as int <= u32::MAX as int,
                self.model@ == (HwModel { mem: self.model@.mem, ..old(self).model@ }),
                m0 == old(self).model@.mem,
                self.dropped == old(self).dropped, self.discarded == old(self).discarded,
                forall|a: int| !(dst as int <= a < dst as int + i as int) ==> #[trigger] self.model@.mem[a] == m0[a],
                (dst as int + len as int <= src as int || src as int + len as int <= dst as int)
                    ==> forall|j: int| 0 <= j < i as int / 4 ==> #[trigger] mem_word(self.model@.mem, dst as int, j) == mem_word(m0, src as int, j),
            decreases len - i,
        {
            let ghost m1 = self.model@.mem;
            let w = self.ram_read(src + i);
            self.ram_write(dst + i, w);
            proof {
                let m2 = self.model@.mem;
                if dst as int + len as int <= src as int || src as int + len as int <= dst as int {
                    assert(m1[src as int + i as int] == m0[src as int + i as int]);
                    assert forall|j: int| 0 <= j < (i as int + 4) / 4 implies #[trigger] mem_word(m2, dst as int, j) == mem_word(m0, src as int, j) by {
                        if j < i as int / 4 {
                            assert(mem_word(m1, dst as int, j) == mem_word(m0, src as int, j));
                        }
                    }
                }
            }
            i += 4;
        }
    }
}

} // verus!

