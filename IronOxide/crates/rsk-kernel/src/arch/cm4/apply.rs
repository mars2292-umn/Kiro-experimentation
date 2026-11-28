//! `Cm4Hw::apply` as a function of a register file and of the operations
//! that are not register drivers (2026-11-27).
//!
//! `KernelArch::apply` performs one `Action`. On the Target each action
//! is one register driver of `drivers.rs` on the memory-mapped registers,
//! or one function of the Kernel_Unsafe_Module that is no driver (a
//! system-register instruction, the barriers, the time base of the board,
//! the MPU load, the EasyDMA and watchdog writes, the trace). Until this
//! date the choice was a `match` inside the trusted body of
//! `Cm4Hw::apply`, which neither prover read. It is `apply_on` here: the
//! same `match`, over any register file (`drivers::Regs`) and any
//! implementation of the other operations (`Leaves`), so that Aeneas
//! translates it and Lean proves the `KernelArch` contract of it on the
//! register model the drivers are proven against
//! (`proofs/aeneas/lean/Sched/ApplyHw.lean`). `Cm4Hw::apply` is
//! `apply_on` on `Mmio` and `Target`.
//!
//! Not inside `verus!`: Verus takes `Cm4Hw::apply`'s contract as given
//! (docs/proof_assumptions.toml), as before; nothing here adds to or takes
//! from what it trusts. No `unsafe`.
#![forbid(unsafe_code)]

use super::drivers::{self, Regs};
use super::entry::Action;
use crate::logic::mpu::View;

/// The operations of `apply` that are not register drivers: each is one
/// function of the Kernel_Unsafe_Module on the Target (`Target`).
pub trait Leaves {
    /// MSR BASEPRI (HW-03).
    fn write_basepri(&mut self, v: u8);
    /// CPSID I and CPSIE I (HW-04).
    fn primask_set(&mut self);
    fn primask_clear(&mut self);
    /// DSB; ISB.
    fn barrier(&mut self);
    /// The board's time base (DD-05, HW-12).
    fn timebase_arm(&mut self, at: u64);
    fn timebase_rearm(&mut self, at: u64);
    fn timebase_cancel(&mut self);
    fn timebase_ack(&mut self);
    fn timebase_init(&mut self);
    /// The eight MPU regions of a Partition view (DD-07).
    fn mpu_load(&mut self, view: &View);
    /// Per-Job coprocessor access.
    fn fpu_set_access(&mut self, on: bool);
    /// The initial exception frame of a Job.
    fn write_frame(&mut self, frame: u32, entry: u32);
    fn clear_fault_status(&mut self);
    /// The EasyDMA registers (DD-08).
    fn dma_program(&mut self, ptr_reg: u32, ptr: u32, cnt_reg: u32, len: u32);
    fn dma_stop(&mut self, reg: u32);
    fn dma_list_off(&mut self, reg: u32);
    fn dma_write(&mut self, reg: u32, value: u32);
    fn ppi_disable_all(&mut self);
    fn partition_reinit(&mut self, p: u8);
    fn watchdog_start(&mut self, reload: u32);
    fn watchdog_feed(&mut self);
    fn copy_words(&mut self, dst: u32, src: u32, len: u32);
    fn trace(&mut self, tag: u8, v: u32);
}

/// One action: the register driver or the operation it names.
#[inline(always)]
pub fn apply_on<R: Regs, L: Leaves>(r: &mut R, l: &mut L, a: Action) {
    match a {
        Action::SetBasepri(v) => l.write_basepri(v),
        Action::Pend(n) => drivers::nvic_set_pending(r, n),
        Action::Enable(n) => drivers::nvic_enable(r, n),
        Action::Disable(n) => drivers::nvic_disable(r, n),
        Action::SetPriority(n, p) => drivers::nvic_set_priority(r, n, p),
        Action::ArmCompare(at) => l.timebase_arm(at),
        Action::RearmCompare(at) => l.timebase_rearm(at),
        Action::CancelCompare => l.timebase_cancel(),
        Action::TimebaseAck => l.timebase_ack(),
        Action::TimebaseInit => l.timebase_init(),
        Action::DwtEnable => drivers::dwt_enable(r),
        Action::LoadView(_, view) => l.mpu_load(&view),
        Action::FpuAccess(on) => l.fpu_set_access(on),
        Action::WriteFrame(frame, entry) => l.write_frame(frame, entry),
        Action::PrimaskSet => l.primask_set(),
        Action::PrimaskClear => l.primask_clear(),
        Action::PrigroupAllPreempt => drivers::set_prigroup_all_preempt(r),
        Action::Nonbasethrdena(on) => drivers::set_nonbasethrdena(r, on),
        Action::Disdefwbuf(on) => drivers::set_disdefwbuf(r, on),
        Action::FpuEager(fz) => {
            drivers::fpu_configure_eager(r, fz);
            l.barrier()
        }
        Action::KernelExceptionPriorities => drivers::set_kernel_exception_priorities(r),
        Action::MpuEnableBackground => {
            drivers::mpu_enable_background(r);
            l.barrier()
        }
        Action::ClearFaultStatus => l.clear_fault_status(),
        Action::ClearPending(n) => drivers::nvic_clear_pending(r, n),
        Action::DmaProgram(ptr_reg, ptr, cnt_reg, len) => l.dma_program(ptr_reg, ptr, cnt_reg, len),
        Action::DmaStop(reg) => l.dma_stop(reg),
        Action::DmaListOff(reg) => l.dma_list_off(reg),
        // A shortcut register is cleared as a list register is: one write
        // of 0.
        Action::DmaShortsOff(reg) => l.dma_list_off(reg),
        Action::DmaWrite(reg, value) => l.dma_write(reg, value),
        Action::PpiDisableAll => l.ppi_disable_all(),
        Action::ReinitPartition(p) => l.partition_reinit(p),
        Action::WatchdogStart(reload) => l.watchdog_start(reload),
        Action::WatchdogFeed => l.watchdog_feed(),
        Action::Copy(dst, src, len) => l.copy_words(dst, src, len),
        Action::Trace(tag, v) => l.trace(tag, v),
    }
}

/// The Target's operations: the functions of the Kernel_Unsafe_Module
/// `Cm4Hw::apply` called for these actions before 2026-11-27, with the
/// records and the test variants it wrapped around them.
pub struct Target;

impl Leaves for Target {
    #[inline(always)]
    fn write_basepri(&mut self, v: u8) {
        super::unsafe_module::hw::write_basepri(v)
    }

    #[inline(always)]
    fn primask_set(&mut self) {
        super::unsafe_module::hw::primask_set()
    }

    #[inline(always)]
    fn primask_clear(&mut self) {
        super::unsafe_module::hw::primask_clear()
    }

    #[inline(always)]
    fn barrier(&mut self) {
        super::unsafe_module::hw::barrier()
    }

    #[inline(always)]
    fn timebase_arm(&mut self, at: u64) {
        super::unsafe_module::hw::timebase_arm(at)
    }

    #[inline(always)]
    fn timebase_rearm(&mut self, at: u64) {
        super::unsafe_module::hw::timebase_rearm(at)
    }

    #[inline(always)]
    fn timebase_cancel(&mut self) {
        super::unsafe_module::hw::timebase_cancel()
    }

    #[inline(always)]
    fn timebase_ack(&mut self) {
        super::unsafe_module::hw::timebase_ack()
    }

    #[inline(always)]
    fn timebase_init(&mut self) {
        super::unsafe_module::hw::timebase_init()
    }

    #[inline(always)]
    fn mpu_load(&mut self, view: &View) {
        use super::unsafe_module::hw;
        // Δ_view (R13.6, task 19.3): the view load's own cycles, inside
        // Δ_dispatch, recorded apart for review (HIL builds).
        #[cfg(feature = "trace-ram")]
        let start = hw::dwt_cyccnt();
        hw::mpu_load(view);
        #[cfg(feature = "trace-ram")]
        super::unsafe_module::stats_entry(super::unsafe_module::ENTRY_VIEW, hw::dwt_cyccnt().wrapping_sub(start));
    }

    #[inline(always)]
    fn fpu_set_access(&mut self, on: bool) {
        super::unsafe_module::hw::fpu_set_access(on)
    }

    #[inline(always)]
    fn write_frame(&mut self, frame: u32, entry: u32) {
        super::unsafe_module::build_frame(
            frame,
            entry,
            super::unsafe_module::stubs::job_end_trampoline as *const () as usize as u32,
        )
    }

    #[inline(always)]
    fn clear_fault_status(&mut self) {
        super::unsafe_module::hw::clear_fault_status()
    }

    #[inline(always)]
    fn dma_program(&mut self, ptr_reg: u32, ptr: u32, cnt_reg: u32, len: u32) {
        super::unsafe_module::hw::dma_program(ptr_reg, ptr, cnt_reg, len)
    }

    #[inline(always)]
    fn dma_stop(&mut self, reg: u32) {
        // Traced and recorded (HIL builds) so that the rig can see the
        // stop precede the Partition's re-initialization (R17.6, task
        // 7.4).
        super::trace(b"dmastop", reg);
        #[cfg(feature = "trace-ram")]
        super::unsafe_module::action_push(1, reg);
        super::unsafe_module::hw::dma_stop(reg)
    }

    #[inline(always)]
    fn dma_list_off(&mut self, reg: u32) {
        super::unsafe_module::hw::dma_list_off(reg)
    }

    #[inline(always)]
    fn dma_write(&mut self, reg: u32, value: u32) {
        super::unsafe_module::hw::dma_write(reg, value)
    }

    #[inline(always)]
    fn ppi_disable_all(&mut self) {
        super::unsafe_module::hw::ppi_disable_all()
    }

    #[inline(always)]
    fn partition_reinit(&mut self, p: u8) {
        super::trace(b"reinit", p as u32);
        #[cfg(feature = "trace-ram")]
        super::unsafe_module::action_push(2, p as u32);
        super::unsafe_module::hw::partition_reinit(p)
    }

    #[inline(always)]
    fn watchdog_start(&mut self, reload: u32) {
        // The boot-check suite's watchdog case (task 7.2): a 50 ms reload,
        // never fed, so that the reset lands inside the run and the next
        // boot fails the watchdog check.
        #[cfg(feature = "boot-mutation")]
        let reload = if super::unsafe_module::boot_mutation() == super::MUT_WATCHDOG { 1639 } else { reload };
        super::unsafe_module::hw::watchdog_start(reload)
    }

    #[inline(always)]
    fn watchdog_feed(&mut self) {
        // The boot-check suite's watchdog case (task 7.2): never fed, so
        // that the reset's next boot fails the watchdog check.
        #[cfg(feature = "boot-mutation")]
        if super::unsafe_module::boot_mutation() == super::MUT_WATCHDOG {
            return;
        }
        super::unsafe_module::hw::watchdog_feed()
    }

    #[inline(always)]
    fn copy_words(&mut self, dst: u32, src: u32, len: u32) {
        super::unsafe_module::hw::copy_words(dst, src, len)
    }

    #[inline(always)]
    fn trace(&mut self, tag: u8, v: u32) {
        // A window entry of 5.8a goes to the actions record too (kind 3,
        // the vector): the trace ring holds the last 512 entries only, the
        // record survives the run.
        #[cfg(feature = "trace-ram")]
        if tag == super::entry::TR_WINDOW {
            super::unsafe_module::action_push(3, v);
        }
        super::trace(super::trace_tag(tag), v)
    }
}
