//! Kernel_Arch for the Cortex-M4F (DD-01, DD-02, DD-04, DD-07, DD-12; task
//! 5.1): the priority map, the dispatch of unprivileged Thread-mode Jobs
//! through their interrupt vectors, the SVC services, the unwind that
//! ends a Job, the timer and intake handlers, and the fault handlers.
//! Register access and assembly live in [`unsafe_module`]; everything here
//! is safe Rust that plans the hardware actions.
//!
//! Dispatch (DD-01, as revised by the P1 spike of 2026-10-08). Each Task
//! owns an interrupt vector whose NVIC priority encodes the Task's
//! Priority (HW-01). After every Kernel transition, `apply` writes
//! BASEPRI and pends the vector of the Job that the verified
//! `Kernel::select` chooses; NVIC arbitration then takes exactly that
//! vector, whatever other dispatch vectors are pending (HW-05;
//! `hw_model::lemma_dispatch_takes_iff_eligible`,
//! `lemma_dispatch_selects_srp_choice`,
//! `lemma_dispatch_idle_when_none_eligible`). Those lemmas assume what
//! this module does: BASEPRI is [`basepri_for`] of the executing Job's
//! Priority and the System_Ceiling, PRIMASK is clear in Thread mode,
//! [`boot`] programs each vector's priority with [`encode_level`], and a
//! stale pending bit is rejected at entry (below). The vector's handler is the
//! shared dispatch stub (`unsafe_module::stubs::rsk_irq_entry`): it holds
//! PRIMASK, pushes R3-R11 and LR (and S16-S31 of a floating-point
//! context) on the MSP, and calls [`irq_entry`], which charges the
//! preempted Job, records the preempted context in the level record,
//! applies the Kernel transition, loads the Partition's MPU view, and
//! prepares the new Job's initial exception frame on the Partition stack.
//! The stub then returns to unprivileged Thread mode on the PSP. The
//! exception return deactivates the vector (an exception return always
//! deactivates the returning exception, HW-07), so while a Job executes no
//! exception is active, and the Job's level is enforced by BASEPRI: the
//! Kernel keeps BASEPRI at the level of the executing Job or the
//! System_Ceiling, whichever is higher (HW-03), which masks every dispatch
//! vector that the SRP start condition excludes and never the Kernel level
//! (`hw_model::lemma_kernel_level_taken_in_every_state` for the model,
//! `unsafe_module::kani::uj_010_basepri_never_masks_kernel_level` for the
//! values this module computes). A
//! stale pending bit (a Job suppressed after it was pended) is rejected at
//! entry by `eligible`.
//!
//! Job end (the unwind). A Job returns into the trampoline, which executes
//! the job-end SVC. The SVC handler (Kernel level) applies `job_return`
//! and names the ended Job's level; the handler's assembly pops its own
//! pushes and enters `rsk_unwind`, which calls [`epilogue`] for the level:
//! it restores the preempted context from the level record (PSP, CONTROL,
//! EXC_RETURN, the Partition view, BASEPRI); the assembly pops the
//! R3-R11/LR record that the dispatch stub left on the MSP and performs the
//! exception return with the preempted context's EXC_RETURN, which resumes
//! it. When the resumed Job was killed by the Health_Monitor, `epilogue`
//! ends it too and the unwind continues one level further down. The same
//! mechanism serves the timer, intake and fault handlers when a response
//! ends the executing Job.
//!
//! Stacks. Each Partition has one stack region at the bottom of its RAM;
//! the Jobs of a Partition nest last-in, first-out on it, so a Job's
//! initial frame goes below the live stack pointer of the deepest Job of
//! its Partition in progress (`floor`, updated from the preempted PSP at
//! every dispatch). The Kernel runs on the MSP in Kernel RAM.
// An ancestor of the Kernel_Unsafe_Module: `forbid` would propagate into it,
// so this module denies `unsafe_code` and contains none (R6.3).
#![deny(unsafe_code)]

pub mod apply;
#[cfg(test)]
mod chain_test;
pub mod drivers;
pub mod entry;
pub mod ghostv;
pub mod plan;
pub mod ppi;
#[cfg(verus_keep_ghost)]
pub mod stub_model;
pub mod svc_abi;
pub mod unsafe_module;

use core::marker::PhantomData;
use vstd::prelude::*;

pub use entry::{
    Action, Binding, Cm4Hw, DispatchPlan, HwModel, KernelArch, PendRead, ReturnPlan, Tables, CONTROL_JOB, EXC_RETURN_HANDLER_MSP,
    EXC_RETURN_THREAD_MSP, EXC_RETURN_THREAD_PSP, SVC_JOB_END, SVC_LOCK, SVC_NOW, SVC_PANIC, SVC_UNLOCK, XPSR_THUMB,
};
pub use plan::{compare_target, plan_frame, top_active, ArchState, EndpointCfg, LevelRecord, FRAME_BYTES, MAX_INSTANT, MAX_ENDPOINTS};
pub use unsafe_module::KernelCell;

use crate::arch::{BudgetNext, KernelOps, System, SystemTables};
#[cfg(verus_keep_ghost)]
use entry::{
    a1_step, arch_inv, arch_matches, basepri_matches, boot_vector_ok, booted, epi_rel, fault_entry, intake_entry,
    intake_stack_violation, irq_others, irq_rel, kentry_rel, mask_untouched, no_others, pends_only, records_same,
    slots_step, spec_binding_of, spec_irq_count_of, spec_psp_in_stack, tables_wf, view_matches,
};
use crate::logic::log::{EV_BUSFAULT, EV_HARDFAULT, EV_MEMMANAGE, EV_PANIC, EV_USAGEFAULT};
use unsafe_module::hw;

/// Trace one entry point with a tag and a value (feature `trace`: the
/// semihosting console; feature `trace-ram`: the RAM ring the HIL_Rig
/// reads, as `tag << 24 | value & 0xFF_FFFF` with the time base).
#[inline(always)]
fn trace(tag: &[u8], v: u32) {
    #[cfg(feature = "trace-ram")]
    {
        let id = match tag {
            b"boot" => entry::TR_BOOT,
            b"invalid" => entry::TR_INVALID,
            b"bootfail" => entry::TR_BOOTFAIL,
            b"booted" => entry::TR_BOOTED,
            b"start" => entry::TR_START,
            b"irq" => entry::TR_IRQ,
            b"dispatch" => entry::TR_DISPATCH,
            b"tick" => entry::TR_TICK,
            b"svc" => entry::TR_SVC,
            b"epilogue" => entry::TR_EPILOGUE,
            b"fault" => entry::TR_FAULT,
            b"arm" => entry::TR_ARM,
            b"window" => entry::TR_WINDOW,
            b"cfsr" => 13,
            b"pc" => 14,
            b"dmastop" => 15,
            b"reinit" => 16,
            _ => 0,
        };
        // `now()` calls are the Tasks' busy loops: thousands per run, which
        // would flood the ring; the other SVCs and every other entry are kept.
        // Feature `record-only` (task 19.2, R34.7): the records without the
        // trace ring, to measure what the ring costs.
        #[cfg(not(feature = "record-only"))]
        if !(id == entry::TR_SVC && v == entry::SVC_NOW as u32) {
            unsafe_module::trace_ram_push((id as u32) << 24 | (v & 0x00FF_FFFF), hw::timebase_now());
        }
        #[cfg(feature = "record-only")]
        let _ = (id, v);
    }
    #[cfg(feature = "trace")]
    {
        let mut buf = [0u8; 24];
        let mut n = 0;
        buf[n] = b'[';
        n += 1;
        let mut t = 0;
        while t < tag.len() && t < 12 {
            buf[n] = tag[t];
            n += 1;
            t += 1;
        }
        buf[n] = b':';
        n += 1;
        let hex = b"0123456789abcdef";
        let mut i = 0;
        while i < 8 {
            buf[n] = hex[((v >> (28 - 4 * i)) & 0xF) as usize];
            n += 1;
            i += 1;
        }
        buf[n] = b']';
        n += 1;
        hw::semihosting_write(&buf[..n]);
    }
    #[cfg(not(any(feature = "trace", feature = "trace-ram")))]
    {
        let _ = (tag, v);
    }
}

/// The trace tag of an `Action::Trace`.
fn trace_tag(tag: u8) -> &'static [u8] {
    match tag {
        entry::TR_BOOT => b"boot",
        entry::TR_INVALID => b"invalid",
        entry::TR_BOOTFAIL => b"bootfail",
        entry::TR_BOOTED => b"booted",
        entry::TR_START => b"start",
        entry::TR_IRQ => b"irq",
        entry::TR_DISPATCH => b"dispatch",
        entry::TR_TICK => b"tick",
        entry::TR_SVC => b"svc",
        entry::TR_EPILOGUE => b"epilogue",
        entry::TR_FAULT => b"fault",
        entry::TR_ARM => b"arm",
        entry::TR_WINDOW => b"window",
        _ => b"?",
    }
}

/// The priority encodings (HW-01, HW-03): proven against the
/// Hardware_Model in `arch::bound`.
pub use crate::arch::bound::{basepri_for, basepri_for_ceiling, encode_level};

/// The `System` trait of the generated system crate, seen as the
/// `Tables` the verified cores consume.
struct SysTables<S: SystemTables>(PhantomData<S>);

impl<S: SystemTables> Tables for SysTables<S> {
    fn binding(&self, n: u16) -> Binding {
        S::binding(n)
    }
    fn dispatch_vector(&self, t: u8) -> u16 {
        S::dispatch_vector(t)
    }
    fn intake_vector(&self, t: u8) -> Option<u16> {
        S::intake_vector(t)
    }
    fn stack_top(&self, p: u8) -> u32 {
        S::stack_top(p)
    }
    fn stack_bottom(&self, p: u8) -> u32 {
        S::stack_bottom(p)
    }
    fn task_entry_address(&self, t: u8) -> u32 {
        S::task_entry_address(t)
    }
    fn irq_count(&self) -> u16 {
        #[cfg(feature = "boot-mutation")]
        if unsafe_module::boot_mutation() == MUT_IRQ_COUNT {
            return 600;
        }
        S::IRQ_COUNT
    }
    fn config_checksum(&self) -> u32 {
        #[cfg(feature = "boot-mutation")]
        if unsafe_module::boot_mutation() == MUT_CONFIG_CHECKSUM {
            return S::CONFIG_CHECKSUM ^ 1;
        }
        S::CONFIG_CHECKSUM
    }
    fn layout_checksum(&self) -> u32 {
        #[cfg(feature = "boot-mutation")]
        if unsafe_module::boot_mutation() == MUT_LAYOUT_CHECKSUM {
            return S::LAYOUT_CHECKSUM ^ 1;
        }
        S::LAYOUT_CHECKSUM
    }
    fn timer_vector(&self) -> u16 {
        S::TIMER_VECTOR
    }
    fn priority_bits(&self) -> u8 {
        S::PRIORITY_BITS
    }
    fn boot_expect(&self) -> plan::BootExpect {
        #[allow(unused_mut)]
        let mut e = plan::BootExpect { priority_bits: S::PRIORITY_BITS, cpuid: S::CPUID, hfclk_xtal: S::HFCLK_XTAL, fpu_needed: S::FPU_NEEDED };
        #[cfg(feature = "boot-mutation")]
        match unsafe_module::boot_mutation() {
            MUT_CPUID => e.cpuid ^= 1,
            MUT_PRIORITY_BITS => e.priority_bits = 8,
            MUT_HFCLK => e.hfclk_xtal = !e.hfclk_xtal,
            _ => {}
        }
        e
    }
    fn tick_hz(&self) -> u64 {
        S::TICK_HZ
    }
    fn fp_flush_to_zero(&self) -> bool {
        S::FP_FLUSH_TO_ZERO
    }
    fn dma_count(&self) -> usize {
        S::DMA_COUNT
    }
    fn dma(&self, i: usize) -> plan::DmaCfg {
        S::dma(i)
    }
    fn signal_count(&self) -> usize {
        S::SIGNAL_COUNT
    }
    fn signal(&self, i: usize) -> plan::SignalCfg {
        S::signal(i)
    }
    fn endpoint_count(&self) -> usize {
        S::ENDPOINT_COUNT
    }
    fn endpoint(&self, i: usize) -> plan::EndpointCfg {
        S::endpoint(i)
    }
    fn endpoint_storage(&self) -> (u32, u32) {
        S::endpoint_storage()
    }
}

// The shells (2026-11-26). Each entry point of Kernel_Arch is two
// functions. The outer one (`boot`, `start`, `reset`, `irq_entry`,
// `svc_frame_check`, `svc`, `epilogue`, `fault`) is the only Kernel_Arch
// code outside `verus!` besides the Kernel_Unsafe_Module and the tables'
// adapter: it fetches the Kernel, the hardware, the tables, and the
// Kernel_Arch state from the statics and hands them, with the stub's
// arguments, to the inner one. The inner one (`*_shell`) is verified: it
// calls its core once with those arguments, enters the system safe state
// when the core says so, and returns the core's plan, so that what the
// core ensures is what the shell ensures of every call that returns. The
// instrumentation of the HIL builds (features `trace-ram`, `trace-pins`,
// `coverage`, `hw-dt`, `boot-mutation`) stands inside the inner functions
// under its `cfg`; the proof is of the build without those features.

verus! {

/// What a shell needs of the system crate besides the tables (`System`,
/// adapted by `SysEnv`): the system safe state and the PPI channels'
/// boot write. Trusted of an implementation: that the two safe-state
/// functions do not return (`System::safe_state` has the type `!`).
pub trait ShellEnv {
    /// The system safe state (R14.4), through the boot-check build's
    /// watchdog hold: never returned from.
    fn enter_safe_state(&self)
        ensures false;
    /// The system safe state as the reset path enters it after a failed
    /// boot (`System::safe_state` itself): never returned from.
    fn enter_boot_safe_state(&self)
        ensures false;
    /// docs/pacemaker PM33.3, PM33.4: writes the declared PPI channels when
    /// the checksum over the tables and the channel table is the recorded
    /// one; `false` when it is not (nothing written).
    fn ppi_boot(&self, config_checksum: u32) -> bool;
}

/// The Kernel as a handler of last resort may use it (R14.4; 2026-11-29):
/// one operation, the record of a Kernel fault, and nothing else. The
/// handlers of last resort (`hard_fault`: the HardFault, the NMI and the
/// unused system exceptions; `panic` for a panic in Kernel code) run on
/// whatever state the Kernel is in, of which no invariant is known: in the
/// middle of an update, when the fault was taken inside a Kernel section,
/// or as the reset left it, before Init. Trusted of an implementation:
/// that the operation is `Bound::last_resort(kind)` (`SysLast`): the log's
/// indices put in range, then `Kernel::fault(kind, true)`; and, since
/// 2026-12-06, before it one reading of the time base handed to
/// `Kernel::observe_last` (`Bound::last_instant`), so that the fault's
/// event carries the handler's instant and not that of the entry before
/// it. That function asks nothing of the state and is proven by Verus: the
/// instant moves forward by the reading when the reading is ahead of it by
/// no more than 2^32 ticks, and is kept otherwise (the reading is the
/// time base's extension applied to a state of which nothing is known, so
/// a reading behind the instant or far ahead of it is not believed);
/// nothing else of the Kernel changes. `last_resort` returns from
/// every state (since 2026-11-30, when the repair was added; until then
/// from every state whose log indices were in range, which was by
/// inspection of `Log::push`): `Sched/FaultTotal.lean` `last_resort_total`
/// and the Kani harness `the_last_resort_is_total_from_any_state`. The
/// contract of `fault` asks for the invariant and so it cannot be called
/// here under the proof.
pub trait LastResort {
    fn kernel_fault(&mut self, kind: u8);
    /// The panic supervisor call of a Job (`stubs::svc_panic`, issued in
    /// unprivileged Thread mode): the Kernel ends the Job and does not
    /// return here. Trusted of an implementation: that it does not return.
    fn job_panic(&self)
        ensures false;
}

/// **The handlers of last resort after their diagnostics (R14.4;
/// 2026-11-29).** The Kernel fault is recorded and the system safe state
/// entered: the function does not return. It has the Kernel's state
/// through `LastResort` alone, so it reads nothing of it and runs no other
/// Kernel function on it: until this date `panic` ran `entry::apply_core`
/// (the selection, BASEPRI, the compare, a dispatch vector's pending bit)
/// on that state, which that function's contract does not allow and which
/// the safe state has no use for.
#[inline(always)]
pub fn last_resort_shell<L: LastResort, E: ShellEnv>(k: &mut L, kind: u8, env: &E)
    ensures false,
{
    k.kernel_fault(kind);
    env.enter_safe_state();
}

/// **The panic handler's body (PR-19, R14.2; 2026-11-29).** A panic in a
/// Job is reported through the panic supervisor call, which does not
/// return; one in Kernel code is a Kernel fault: `last_resort_shell`, as
/// for a HardFault. Nothing else is done with the Kernel.
#[inline(always)]
pub fn panic_shell<L: LastResort, E: ShellEnv>(k: &mut L, in_kernel: bool, env: &E)
    ensures false,
{
    if !in_kernel {
        k.job_panic();
    }
    last_resort_shell(k, EV_PANIC, env);
}

} // verus!

/// The Kernel of the generated system crate as the `LastResort` of the
/// handlers of last resort: the handler's reading of the time base
/// (`KernelLast::last_instant`), then `KernelLast::last_resort(kind)`.
struct SysLast<S: System>(PhantomData<S>);

impl<S: System> LastResort for SysLast<S> {
    #[inline(always)]
    fn kernel_fault(&mut self, kind: u8) {
        // 2026-12-06: the handler's own reading first, so that the event
        // carries its instant (`Kernel::observe_last`).
        let reading = entry::KernelArch::now(&Cm4Hw::new());
        crate::arch::bound::KernelLast::last_instant(S::kernel().get(), reading);
        crate::arch::bound::KernelLast::last_resort(S::kernel().get(), kind)
    }
    #[inline(always)]
    fn job_panic(&self) {
        // Unprivileged: report through the SVC; the Kernel ends the Job and
        // never returns here (two-step return), so the loop is unreachable.
        unsafe_module::stubs::svc_panic();
        loop {}
    }
}

/// The `System` of the generated system crate as the shells' `ShellEnv`.
struct SysEnv<S: System>(PhantomData<S>);

impl<S: System> ShellEnv for SysEnv<S> {
    #[inline(always)]
    fn enter_safe_state(&self) {
        safe_state::<S>()
    }
    #[inline(always)]
    fn enter_boot_safe_state(&self) {
        S::safe_state()
    }
    #[inline(always)]
    fn ppi_boot(&self, config_checksum: u32) -> bool {
        unsafe_module::hw::ppi_boot(S::PPI, config_checksum, S::PPI_CHECKSUM)
    }
}

/// Boot (R12.4): `false` when a boot check fails (R12.1, R12.2); the caller
/// enters the safe state.
/// The boot-check suite's mutations (feature `boot-mutation`, HIL builds
/// only; task 7.2, R12.6), selected by the word the rig writes into
/// `BOOT_MUTATION` before the run. Each makes exactly one check fail:
/// a recorded value that differs from the Target's (the CPUID, the
/// priority bits, the clock source, the two checksums, the interrupt-line
/// count), a table corrupted in memory (a Task's Budget in the Kernel's
/// `Config` copy, so the computed checksum differs from the recorded
/// one), a register state the check rejects (PRIGROUP, the instruction
/// cache enabled before the check), and the watchdog never fed (the
/// reset's next boot fails the watchdog check).
#[cfg(feature = "boot-mutation")]
pub const MUT_CPUID: u32 = 1;
#[cfg(feature = "boot-mutation")]
pub const MUT_PRIORITY_BITS: u32 = 2;
#[cfg(feature = "boot-mutation")]
pub const MUT_HFCLK: u32 = 3;
#[cfg(feature = "boot-mutation")]
pub const MUT_PRIGROUP: u32 = 4;
#[cfg(feature = "boot-mutation")]
pub const MUT_ICACHE: u32 = 5;
#[cfg(feature = "boot-mutation")]
pub const MUT_CONFIG_CHECKSUM: u32 = 6;
#[cfg(feature = "boot-mutation")]
pub const MUT_CONFIG_TABLE: u32 = 7;
#[cfg(feature = "boot-mutation")]
pub const MUT_LAYOUT_CHECKSUM: u32 = 8;
#[cfg(feature = "boot-mutation")]
pub const MUT_IRQ_COUNT: u32 = 9;
#[cfg(feature = "boot-mutation")]
pub const MUT_WATCHDOG: u32 = 10;
/// The floating-point context-preservation settings changed after the boot
/// wrote them (lazy stacking on): the read-back check of R12.1 fails
/// (2026-12-04).
#[cfg(feature = "boot-mutation")]
pub const MUT_FPCCR: u32 = 11;
/// The main stack overflowed below the Kernel's RAM before the checks
/// (2026-12-04): the push faults and the core locks up; nothing is
/// reported and no static of the Kernel is written.
#[cfg(feature = "boot-mutation")]
pub const MUT_MAIN_STACK: u32 = 12;

/// Applies the mutations that act before the checks: the register states
/// and the table corruption.
#[cfg(feature = "boot-mutation")]
fn boot_mutation<S: System>(k: &mut S::K) {
    match unsafe_module::boot_mutation() {
        MUT_PRIGROUP => {
            // AIRCR.PRIGROUP = 5 (VECTKEY 0x05FA): not the reset value the check requires.
            let v = hw::mmio_read(unsafe_module::hw::addr::AIRCR) & 0x0000_F8FF;
            hw::mmio_write(unsafe_module::hw::addr::AIRCR, (0x05FA << 16) | v | (5 << 8));
        }
        MUT_ICACHE => {
            #[cfg(not(feature = "board-qemu-mps2"))]
            hw::mmio_write(unsafe_module::hw::addr::NRF_ICACHECNF, 1);
        }
        MUT_CONFIG_TABLE => k.corrupt_config_for_test(),
        // 2026-12-04: the main stack overflows below the Kernel's RAM.
        MUT_MAIN_STACK => unsafe_module::overflow_main_stack(0x2000_0000),
        _ => {}
    }
}

/// The reset path's Kernel part (R12.4): boot, and instant 0 only after a
/// boot that passed every check; a failed boot ends in the system safe
/// state (R12.2). `reset_shell` is the verified order.
pub fn reset<S: System>() {
    let k = S::kernel().get();
    let mut hw = Cm4Hw::new();
    #[cfg(feature = "hw-dt")]
    unsafe_module::dt::early();
    #[cfg(feature = "boot-mutation")]
    boot_mutation::<S>(k);
    reset_shell(k, &mut hw, &SysTables::<S>(PhantomData), unsafe_module::arch_state(), &SysEnv::<S>(PhantomData))
}

verus! {

/// `boot` after the statics are fetched: `boot_core`, then the PPI
/// channels' write, whose refusal is a failed boot check like the core's
/// own. What `boot_core` ensures of a boot that passed holds of this one;
/// a boot that failed left the Kernel in its safe state or untouched.
/// (`boot_core`'s statement that a failed boot enabled no interrupt and
/// started no time base is the core's alone: a refusal of the PPI write
/// comes after the core programmed the vectors.)
#[inline(always)]
pub fn boot_shell<K: KernelOps, A: KernelArch, T: Tables, E: ShellEnv>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, env: &E) -> (ok: bool)
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        // 2026-12-04: a boot that passes leaves the Partition stack floors
        // inside their regions and no record of a Job in progress.
        ok && entry::stacks_ordered(tables, final(k).partition_count_spec()) ==> entry::floors_at(tables, *final(state), final(k).partition_count_spec()),
        ok ==> final(k).inv(),
        ok ==> final(k).spec_deadline_owned(),
        ok ==> booted(final(hw).hw()),
        // Audit of 2026-12-22 (M6): the boot starts no time base, whether it
        // passes or fails, the refusal of the PPI write included.
        final(hw).hw().timebase_running == old(hw).hw().timebase_running,
        ok ==> final(state).booted,
        ok ==> arch_inv(final(k), *final(state), 0),
        ok ==> view_matches(*final(state), final(hw)),
        ok ==> tables_wf(tables, final(k).task_count_spec()),
        ok ==> forall|v: int| 16 <= v < 16 + spec_irq_count_of(tables) ==> #[trigger] boot_vector_ok(final(k), tables, final(hw).hw(), v),
        !ok ==> final(k).spec_safe() || *final(k) == *old(k),
        // 2026-11-29: the boot neither sets nor clears PRIMASK at any point
        // (`primask_cleared` is set by `Action::PrimaskClear` only and
        // never reset), whether it passes or fails.
        final(hw).hw().primask == old(hw).hw().primask && final(hw).hw().primask_cleared == old(hw).hw().primask_cleared,
{
    let mut ok = entry::boot_core(k, hw, tables, state);
    let ghost kb = *k;
    // docs/pacemaker PM33.3, PM33.4: the declared PPI channels, written once
    // here, after the boot checks (which read the enable register as zero)
    // and before any Task is released, and only if the configuration
    // checksum over the tables and the channel table in memory is the
    // recorded one. Without channels nothing is read or written.
    if ok && !env.ppi_boot(k.config_checksum()) {
        hw.apply(Action::Trace(entry::TR_BOOTFAIL, entry::BOOT_FAIL_CHECKSUM));
        k.boot_failed(entry::BOOT_FAIL_CHECKSUM);
        ok = false;
    }
    mirror_events(k);
    proof {
        k.lemma_partition_count(&kb);
    }
    ok
}

/// **The order of the boot (R12.2, R12.4, A11; 2026-11-26).** The reset
/// path's Kernel part: `boot_shell` (in `boot_core`: the tables validated,
/// then the Kernel initialized, then the checks), and `start_shell` only
/// when the boot passed; a boot that failed ends in the system safe state
/// and instant 0 is not reached. `start_core` requires what only a boot
/// that passed establishes (the invariant, the vector tables' agreement,
/// the entry cores' invariant), so a path to it around the boot, or past a
/// failed one, does not verify. The function returns only with the system
/// started and outside the safe state, in the state every entry core
/// requires.
///
/// **The reset path runs masked (A10; 2026-11-29).** PRIMASK is set by the
/// function's first action, before the boot touches the Kernel's state or
/// enables an interrupt line, and the boot does not clear it
/// (`boot_masked` at the call of the start, whether the boot passed or
/// not): no exception of configurable priority is taken between the reset
/// and instant 0, and a boot that failed enters the system safe state
/// with PRIMASK set. The start sets PRIMASK again and clears it by its
/// last action (`start_core`; `Sched/NoReentry.lean` `reset_bracket`
/// states the whole path on the extracted functions). Until this date the
/// boot ran with PRIMASK as the reset left it, clear, and enabled the
/// lines: that none was taken before the start's own set rested on no
/// line being pending after a reset.
#[inline(always)]
pub fn reset_shell<K: KernelOps, A: KernelArch, T: Tables, E: ShellEnv>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, env: &E)
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        // 2026-12-04: the reset path leaves the Partition stack floors inside
        // their regions and no record of a Job in progress but those the
        // start's dispatch writes (`entry::floors_at`), for a configuration
        // whose stack regions are ordered.
        entry::stacks_ordered(tables, final(k).partition_count_spec()) ==> entry::floors_at(tables, *final(state), final(k).partition_count_spec()),
        final(k).inv(),
        tables_wf(tables, final(k).task_count_spec()),
        arch_inv(final(k), *final(state), 0),
        view_matches(*final(state), final(hw)),
        final(k).spec_dispatch_guard(),
        final(k).spec_deadline_owned(),
        basepri_matches(final(k), final(hw)),
        !final(hw).hw().primask,
        // Audit of 2026-12-22 (M6): the reset path that returns has started the time base.
        final(hw).hw().timebase_running,
{
    hw.apply(Action::PrimaskSet);
    let ok = boot_shell(k, hw, tables, state, env);
    if !ok {
        env.enter_boot_safe_state();
    }
    proof {
        assert(boot_masked(old(hw).hw(), hw.hw()));
    }
    let ghost kb = *k;
    start_shell(k, hw, tables, state, env);
    proof {
        k.lemma_partition_count(&kb);
    }
}

/// The hardware `h` on the reset path, which began at `h0`: PRIMASK is set
/// and no action has cleared it since the path began.
pub open spec fn boot_masked(h0: HwModel, h: HwModel) -> bool {
    h.primask && h.primask_cleared == h0.primask_cleared
}

} // verus!

/// Feature `trace-ram`: the events the HIL_Rig's trace freeze treats as
/// expected (`unsafe_module::events_expect`): kinds in `kinds` (bit k =
/// kind k) of Task `task` (0xFF: any). Called by the entry crate before
/// `boot`; a no-op without the feature.
pub fn trace_expect(kinds: u32, task: u8, forbidden_partitions: u32) {
    #[cfg(feature = "trace-ram")]
    unsafe_module::events_expect(kinds, task, forbidden_partitions);
    #[cfg(not(feature = "trace-ram"))]
    let _ = (kinds, task, forbidden_partitions);
}

verus! {

/// Feature `trace-ram`: copies the events the Kernel logic pushed during
/// this entry (the ones numbered from the mirror's seen sequence number
/// to the log's) into the event mirror, which freezes the trace ring at
/// the first unexpected one. Called after every `*_core` call.
#[inline(always)]
fn mirror_events<K: KernelOps>(k: &K) {
    #[cfg(feature = "trace-ram")]
    mirror_events_ram(k);
    #[cfg(not(feature = "trace-ram"))]
    let _ = k;
}

} // verus!

/// `mirror_events` in the HIL build (feature `trace-ram`).
#[cfg(feature = "trace-ram")]
#[inline(always)]
fn mirror_events_ram<K: KernelOps>(k: &K) {
    let seq = k.log_seq();
    let new = seq.wrapping_sub(unsafe_module::events_seen_seq()) as usize;
    if new == 0 {
        return;
    }
    let len = k.log_len();
    // More new events than the log holds: the oldest are lost to the
    // mirror too (R14.7 counts them). The loop is bounded by the log's
    // capacity (PR-16).
    let new = if new > len { len } else { new };
    let mut i = len - new;
    let mut copied = 0;
    while i < len && copied < unsafe_module::EVENTS_PER_ENTRY {
        unsafe_module::events_push(
            seq.wrapping_sub((len - i) as u32),
            k.log_kind(i),
            k.log_task(i),
            k.log_partition(i),
            k.log_instant(i),
            k.log_detail(i),
        );
        i += 1;
        copied += 1;
    }
}

/// Feature `trace-ram`, task 19.3: the kinds of the events the Kernel
/// logic pushed since `seq_before`, as a bit set (bit k = kind k).
#[cfg(feature = "trace-ram")]
fn pushed_kinds<K: KernelOps>(k: &K, seq_before: u32) -> u32 {
    let seq = k.log_seq();
    let new = seq.wrapping_sub(seq_before) as usize;
    let len = k.log_len();
    let new = if new > len { len } else { new };
    let mut bits = 0u32;
    let mut i = len - new;
    // Bounded by the log's capacity (PR-16), as `mirror_events` is.
    let mut seen = 0;
    while i < len && seen < unsafe_module::EVENTS_PER_ENTRY {
        let kind = k.log_kind(i);
        if kind < 32 {
            bits |= 1 << kind;
        }
        i += 1;
        seen += 1;
    }
    bits
}

/// Feature `trace-ram`, task 19.3: records a Kernel entry of `kind` that
/// began at `start` (DWT cycles) and, when the entry applied a response,
/// the response's kinds too (Table 13-1: Δ_restart, Δ_stop, Δ_enforce).
#[cfg(feature = "trace-ram")]
fn entry_record<K: KernelOps>(k: &K, kind: u8, start: u32, seq_before: u32) -> u32 {
    let cycles = hw::dwt_cyccnt().wrapping_sub(start);
    unsafe_module::stats_entry(kind, cycles);
    let pushed = pushed_kinds(k, seq_before);
    let mut what = kind as u32;
    if pushed & (1 << crate::logic::log::EV_PARTITION_RESTART) != 0 {
        unsafe_module::stats_entry(unsafe_module::ENTRY_RESTART, cycles);
        what |= SPAN_RESTART;
    }
    if pushed & (1 << crate::logic::log::EV_PARTITION_STOP) != 0 {
        unsafe_module::stats_entry(unsafe_module::ENTRY_STOP, cycles);
        what |= SPAN_STOP;
    }
    if pushed & (1 << crate::logic::log::EV_OVERRUN) != 0 {
        unsafe_module::stats_entry(unsafe_module::ENTRY_ENFORCE, cycles);
        what |= SPAN_ENFORCE;
    }
    what
}

/// The descriptor of one entry in the masked span's composition (11.13):
/// bits 0-7 the entry's kind (`ENTRY_*`), then what it did and why the
/// span stayed open after it; bits 16-24 the highest pending exception at
/// its return (0: none).
#[cfg(feature = "trace-ram")]
const SPAN_STARTED: u32 = 1 << 8;
#[cfg(feature = "trace-ram")]
const SPAN_UNWIND: u32 = 1 << 9;
#[cfg(feature = "trace-ram")]
const SPAN_PENDING: u32 = 1 << 10;
#[cfg(feature = "trace-ram")]
const SPAN_RESTART: u32 = 1 << 11;
#[cfg(feature = "trace-ram")]
const SPAN_STOP: u32 = 1 << 12;
#[cfg(feature = "trace-ram")]
const SPAN_ENFORCE: u32 = 1 << 13;

verus! {

/// `start` after the statics are fetched: the time base's start,
/// `start_core`, and the safe state when it says so. Returns only outside
/// the safe state, with what `start_core` ensures.
///
/// Audit of 2026-12-22 (M6): the time base is started here, as the last
/// step before `start_core`, and no longer in the boot. Instant 0 is the
/// counter's start; `start_core` enables Releases and arms the compare
/// for the first event, an offset-0 Release among them, which is due at
/// once and made by the first timer entry after the start's PRIMASK
/// clear. Nothing reads the counter before this point.
#[inline(always)]
pub fn start_shell<K: KernelOps, A: KernelArch, T: Tables, E: ShellEnv>(k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, env: &E)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(), final(k).task_count_spec() == old(k).task_count_spec(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        final(k).spec_dispatch_guard(),
        basepri_matches(final(k), final(hw)) && !final(hw).hw().primask,
        arch_inv(final(k), *final(state), 0),
        records_same(*final(state), *old(state)),
        final(hw).hw().view == old(hw).hw().view,
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
        final(hw).hw().timebase_running,
{
    // The records are a run's own: cleared at instant 0, which the reboot
    // the board takes when the probe detaches (a failed boot check into
    // the safe state) never reaches, so the records of the run survive it.
    #[cfg(feature = "trace-ram")]
    unsafe_module::stats_reset();
    #[cfg(feature = "trace-ram")]
    unsafe_module::stats_calibrate();
    // The Δ_stamp probe (Table 13-1): the stimulus edge latched by the time base.
    #[cfg(feature = "trace-ram")]
    unsafe_module::hw::stamp_probe_init();
    #[cfg(feature = "trace-ram")]
    unsafe_module::events_reset();
    #[cfg(feature = "trace-ram")]
    unsafe_module::faults_reset();
    #[cfg(feature = "trace-ram")]
    unsafe_module::actions_reset();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_reset();
    #[cfg(feature = "trace-ram")]
    unsafe_module::hold_reset();
    // The coverage build (task 19.2): the Partitions' counters are a run's own.
    #[cfg(feature = "coverage")]
    unsafe_module::hw::coverage_reset();
    // The HIL differential tests' late phase (task 3.3): the Kernel's
    // configuration read back and the time base's compare rule, before
    // instant 0.
    #[cfg(feature = "hw-dt")]
    unsafe_module::dt::late();
    // Instant 0 (audit of 2026-12-22, M6).
    hw.apply(Action::TimebaseInit);
    let ghost hi = hw.hw();
    assert(hi.pending == old(hw).hw().pending && hi.enabled == old(hw).hw().enabled && hi.view == old(hw).hw().view);
    let safe = entry::start_core(k, hw, tables, state);
    proof {
        reveal(entry::pends_only);
        assert(pends_only(k, tables, hi, hw.hw(), no_others()));
        assert forall|v: int| #[trigger] hw.hw().pending.contains(v) && !old(hw).hw().pending.contains(v) implies entry::selected_vector(k, tables, v) || no_others().contains(v) by {
            assert(!hi.pending.contains(v));
        }
    }
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
}

} // verus!

/// The Rust half of the dispatch stub, with PRIMASK held.
pub fn irq_entry<S: System>(ipsr: u32, psp: u32, control: u32, exc_return: u32) -> DispatchPlan {
    // The HIL differential tests' probe vectors (task 3.3): served before
    // any Kernel logic while a test phase is in progress.
    #[cfg(feature = "hw-dt")]
    if let Some(plan) = unsafe_module::dt::irq(ipsr, control) {
        return plan;
    }
    irq_entry_shell(
        S::kernel().get(), &mut Cm4Hw::new(), &SysTables::<S>(PhantomData), unsafe_module::arch_state(),
        ipsr, psp, control, exc_return, &SysEnv::<S>(PhantomData),
    )
}

verus! {

/// `irq_entry` after the statics are fetched: `irq_entry_core` with the
/// stub's four arguments, the safe state when the core says so, and the
/// core's plan. What the core ensures of an entry that does not end in the
/// safe state holds of every call that returns.
#[inline(always)]
pub fn irq_entry_shell<K: BudgetNext, A: PendRead, T: Tables, E: ShellEnv>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState,
    ipsr: u32, psp: u32, control: u32, exc_return: u32, env: &E,
) -> (plan: DispatchPlan)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0), view_matches(*old(state), old(hw)),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        view_matches(*final(state), final(hw)),
        arch_inv(final(k), *final(state), plan.hop as int),
        irq_rel(final(k), *old(state), *final(state), exc_return, plan),
        plan.psp != 0 ==> plan.control == CONTROL_JOB && plan.exc_return == EXC_RETURN_THREAD_PSP
            && plan.psp % 8 == 0 && plan.hop == 0
            && final(hw).hw().view.is_some() && basepri_matches(final(k), final(hw)),
        plan.psp != 0 ==> final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        old(state).pending_unwind != 0 ==> final(state).pending_unwind == old(state).pending_unwind || final(state).pending_unwind == 0,
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        match spec_binding_of(tables, (ipsr & 0x1FF) as int) {
            // Restated 2026-12-03: of the state the entry's observation
            // of the time base left (`observe_core`), where it was of the
            // state the entry found.
            Binding::Intake { task, partition } => exists|m: K| #[trigger] m.spec_observed(old(k)) && intake_entry(&m, final(k), task as int, partition as int,
                intake_stack_violation(tables, *old(state), psp, exc_return)),
            _ => true,
        },
        !(spec_binding_of(tables, (ipsr & 0x1FF) as int) is Kernel) ==> final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), irq_others(tables, *old(state), (ipsr & 0x1FF) as int, exc_return)),
{
    pins_enter();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_enter();
    // The time-base vector is served here (`Binding::Kernel`), so the
    // release-timing record of R9.10 is taken around this call.
    #[cfg(feature = "trace-ram")]
    let (entry_now, entry_cycles, due_before) = (hw::timebase_now(), hw::dwt_cyccnt(), releases_due(k));
    #[cfg(feature = "trace-ram")]
    let (seq_before, top_before) = (k.log_seq(), k.top());
    #[cfg(feature = "trace-ram")]
    let mut span_what = 0u32;
    // 2026-12-03 (R18.2): the entry's reading of the time base, before
    // its core (`entry::observe_core`): a Budget event armed in this
    // entry is armed from this reading.
    let ghost k_in = *k;
    entry::observe_core(k, hw);
    let ghost k_obs = *k;
    proof {
        k_obs.lemma_observed(&k_in);
        entry::lemma_arch_inv_observed(&k_in, &k_obs, *state, 0);
    }
    let (plan, safe) = entry::irq_entry_core(k, hw, tables, state, ipsr, psp, control, exc_return);
    // 2026-12-16: the Budget event's compare waits for a dispatch vector
    // that is taken first (`entry::hold_core`).
    if !safe {
        proof {
            k.lemma_task_count(&k_in);
            assert(ipsr & 0x1FF <= 0x1FF) by (bit_vector);
        }
        let ghost hc = hw.hw();
        let nested = exc_return & 0x8 == 0;
        // A dispatch vector's entry that dispatched nothing armed no
        // compare of its own.
        let rearm = plan.psp == 0 && match tables.binding((ipsr & 0x1FF) as u16) {
            Binding::Dispatch(_) => true,
            _ => false,
        };
        entry::hold_core(k, hw, tables, nested, rearm);
        proof {
            entry::lemma_pends_held(k, tables, old(hw).hw(), hc, hw.hw(), irq_others(tables, *old(state), (ipsr & 0x1FF) as int, exc_return));
        }
    }
    #[cfg(feature = "trace-ram")]
    {
        // R19.3: the cycles of this intake handler run, attributed to the
        // source's Task (the record the storm test reads).
        let binding = tables.binding((ipsr & 0x1FF) as u16);
        if let crate::arch::Binding::Intake { task, .. } = binding {
            unsafe_module::stats_intake(task, hw::dwt_cyccnt().wrapping_sub(entry_cycles));
            // Δ_stamp: from the edge the probe latched to this entry's timestamp.
            unsafe_module::stats_stamp(task, hw::stamp_capture(), entry_now as u32, top_before.is_none(), entry_cycles);
        }
        // Task 19.3: the entry's cycles by kind, and the Job it interrupted.
        let kind = match binding {
            crate::arch::Binding::Dispatch(_) => unsafe_module::ENTRY_DISPATCH,
            crate::arch::Binding::Intake { .. } => unsafe_module::ENTRY_INTAKE,
            _ => unsafe_module::ENTRY_TIMER,
        };
        let interrupting_cycles = hw::dwt_cyccnt().wrapping_sub(entry_cycles);
        span_what = entry_record(k, kind, entry_cycles, seq_before) | if plan.psp != 0 { SPAN_STARTED } else { 0 };
        if let Some(t) = top_before {
            unsafe_module::stats_interrupted(t, kind, interrupting_cycles);
            // An entry that returns to the Job it interrupted, with no
            // dispatch and no unwind, is charged to that Job in full.
            if plan.psp == 0 && plan.hop == 0 && k.top() == Some(t) {
                unsafe_module::stats_quiet(t, interrupting_cycles);
            }
        }
        // A dispatch begins a Job of the Task now on top.
        if plan.psp != 0 {
            if let Some(t) = k.top() {
                unsafe_module::stats_job_start(t);
            }
        }
    }
    #[cfg(feature = "trace-ram")]
    releases_record(k, entry_now, entry_cycles, &due_before);
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
    #[cfg(feature = "trace-ram")]
    span_close(k, tables, if plan.psp != 0 { unsafe_module::ENTRY_DISPATCH } else { unsafe_module::ENTRY_TIMER }, plan.hop != 0, span_what);
    pins_running(k.top());
    plan
}

} // verus!

/// Feature `trace-ram`, R9.10: the due instant of every Task's current
/// Release and the index of its next periodic Release at an entry of the
/// dispatch stub (`irq_entry_shell`).
#[cfg(feature = "trace-ram")]
#[inline(always)]
fn releases_due<K: KernelOps>(k: &K) -> [(u64, u64); unsafe_module::STATS_TASKS] {
    let mut due = [(u64::MAX, u64::MAX); unsafe_module::STATS_TASKS];
    let mut t = 0;
    while t < k.task_count() && t < unsafe_module::STATS_TASKS {
        let info = k.release_info(t as u8);
        due[t] = (info.1, info.4);
        t += 1;
    }
    due
}

/// Feature `trace-ram`, R9.10: every periodic Release this tick made
/// effective (its due instant or the index of its next Release moved; the
/// Release may already be consumed by a dispatch pended in the same
/// tick), with the lag from its nominal instant (now - due at entry, in
/// cycles) plus the handler's own cycles. Until the audit of 2026-12-22
/// (M6) only the due instant was compared, and the first Release of a
/// Task with offset 0, due at the value the due instant starts with, was
/// in no record.
#[cfg(feature = "trace-ram")]
#[inline(always)]
fn releases_record<K: KernelOps>(k: &K, entry_now: u64, entry_cycles: u32, due_before: &[(u64, u64); unsafe_module::STATS_TASKS]) {
    let handler_cycles = hw::dwt_cyccnt().wrapping_sub(entry_cycles);
    let mut t = 0;
    while t < k.task_count() && t < unsafe_module::STATS_TASKS {
        let (periodic, due, offset, period, index) = k.release_info(t as u8);
        if due != due_before[t].0 || index != due_before[t].1 {
            if periodic {
                let lag = (entry_now.saturating_sub(due) as u32).saturating_mul(hw::CYCLES_PER_TICK).saturating_add(handler_cycles);
                unsafe_module::stats_release(t as u8, due, offset, period, lag);
            }
        }
        t += 1;
    }
}

/// The masked-span record's close (11.13): the span stays open when the
/// return will not reach a context in which a Kernel-level interrupt is
/// taken: an unwind follows (`chained`), or the highest pending exception
/// is a Kernel-level one (a fault, the SVC, the time base, an intake), or
/// a dispatch vector the resumed BASEPRI admits (it tail-chains into its
/// stub under PRIMASK). A pending dispatch vector BASEPRI masks, or
/// nothing pending, closes it: the Job resumes and an intake is taken.
#[cfg(feature = "trace-ram")]
fn span_close<K: KernelOps, T: Tables>(k: &K, tables: &T, kind: u8, chained: bool, what: u32) {
    let v = hw::vectpending();
    let pending = v != 0
        && match tables.binding(v) {
            crate::arch::Binding::Dispatch(t) => {
                let b = k.basepri_now();
                b == 0 || encode_level(k.job_info(t).priority) < b
            }
            _ => true,
        };
    let what = what
        | if chained { SPAN_UNWIND } else { 0 }
        | if pending { SPAN_PENDING } else { 0 }
        | ((v as u32 & 0x1FF) << 16);
    unsafe_module::span_leave(kind, chained || pending, chained, what);
}

verus! {

/// Trace pins (feature `trace-pins`): a Kernel handler begins.
#[inline(always)]
fn pins_enter() {
    #[cfg(feature = "trace-pins")]
    hw::trace_pins::kernel_enter();
}

/// Trace pins: a Kernel handler returns to `task`.
#[inline(always)]
fn pins_running(task: Option<u8>) {
    #[cfg(feature = "trace-pins")]
    hw::trace_pins::running(task);
    #[cfg(not(feature = "trace-pins"))]
    let _ = task;
}

} // verus!

/// Enters the system safe state (R14.4). In a boot-check build under the
/// watchdog case the report is withheld while the watchdog runs
/// (`hw::watchdog_case_hold`).
fn safe_state<S: System>() -> ! {
    #[cfg(feature = "boot-mutation")]
    hw::watchdog_case_hold();
    S::safe_state()
}

/// R16.5 (the audit's findings 8 and 9 and contested finding D,
/// 2026-11-13): the stack check of an SVC, before anything is read or
/// written through the caller's frame at `psp`, the SVC instruction's number
/// included. The decision is `entry::svc_check_core`'s: `None` when the SVC
/// is to be served, otherwise the plan after the stack violation's response.
pub fn svc_frame_check<S: System>(psp: u32, exc_return: u32) -> Option<ReturnPlan> {
    svc_check_shell(S::kernel().get(), &mut Cm4Hw::new(), &SysTables::<S>(PhantomData), unsafe_module::arch_state(), psp, exc_return, &SysEnv::<S>(PhantomData))
}

verus! {

/// `svc_frame_check` after the statics are fetched: `svc_check_core` with
/// the stub's two arguments. `None`: the SVC is to be served and nothing
/// has changed (the frame, when on the process stack of an executing Job,
/// lies in its Partition's stack region). Otherwise the plan after the
/// stack violation's response, the safe state excepted.
#[inline(always)]
pub fn svc_check_shell<K: BudgetNext, A: PendRead, T: Tables, E: ShellEnv>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, psp: u32, exc_return: u32, env: &E,
) -> (r: Option<ReturnPlan>)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        r is None ==> *final(k) == *old(k) && *final(state) == *old(state) && final(hw).hw() == old(hw).hw(),
        r is None && exc_return & 4 != 0 && old(state).current_partition != 0xFF
            ==> spec_psp_in_stack(tables, old(state).current_partition as int, psp as int),
        r is Some ==> kentry_rel(final(k), *old(state), *final(state), r.unwrap() as int)
            && final(hw).hw().view == old(hw).hw().view
            && final(hw).stacking_discarded()
            && basepri_matches(final(k), final(hw)),
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    #[cfg(feature = "trace-ram")]
    let (start, seq_before) = (hw::dwt_cyccnt(), k.log_seq());
    // The check that passes changes nothing and takes no reading: decided
    // here as `svc_check_core` decides it (its contract says when it
    // reports).
    if exc_return & 4 == 0 || state.current_partition == 0xFF || entry::psp_in_stack(tables, state, psp) {
        proof {
            entry::lemma_pends_none(k, tables, old(hw).hw(), hw.hw(), no_others());
        }
        return None;
    }
    // R18.2 (2026-12-04, the rest of the audit's finding on a Budget event
    // armed from a stale reading): the check that reports is an entry that
    // can end the Job and resume the one below it, whose Budget event is
    // then armed. Its reading of the time base is taken before its core,
    // as every other entry's is (`entry::observe_core`).
    let ghost k_in = *k;
    entry::observe_core(k, hw);
    let ghost k_obs = *k;
    proof {
        k_obs.lemma_observed(&k_in);
        entry::lemma_arch_inv_observed(&k_in, &k_obs, *state, 0);
    }
    let (hop, safe) = match entry::svc_check_core(k, hw, tables, state, psp, exc_return) {
        Some(r) => r,
        None => return None,
    };
    // 2026-12-16: the Budget event's compare waits for a dispatch vector
    // that is taken first (`entry::hold_core`).
    if !safe {
        proof {
            k.lemma_task_count(&k_in);
        }
        let ghost hc = hw.hw();
        entry::hold_core(k, hw, tables, false, false);
        proof {
            entry::lemma_pends_held(k, tables, old(hw).hw(), hc, hw.hw(), no_others());
        }
    }
    pins_enter();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_enter();
    #[cfg(feature = "trace-ram")]
    let span_what = entry_record(k, unsafe_module::ENTRY_FAULT, start, seq_before);
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
    #[cfg(feature = "trace-ram")]
    span_close(k, tables, unsafe_module::ENTRY_FAULT, hop != 0, span_what);
    pins_running(k.top());
    Some(hop)
}

} // verus!

/// The stacked PC of a faulting context for the fault record (R14.3), or 0
/// when it cannot be read safely (`entry::fault_frame_readable`: the
/// audit's contested finding A).
fn fault_pc<S: System>(cfsr: u32, frame: u32, exc_return: u32) -> u32 {
    if !entry::fault_frame_readable(&SysTables::<S>(PhantomData), unsafe_module::arch_state(), cfsr, frame, exc_return) {
        return 0;
    }
    unsafe_module::frame_pc(frame)
}

/// The Rust half of the SVC handler: `frame` points at the caller's
/// exception frame (R0-R3 at offsets 0 to 12, PC at 24).
pub fn svc<S: System>(frame: &mut [u32; 8]) -> ReturnPlan {
    let number = unsafe_module::svc_number(frame[6]);
    // The HIL differential tests' probe SVCs (task 3.3).
    #[cfg(feature = "hw-dt")]
    if let Some(plan) = unsafe_module::dt::svc(number, frame) {
        return plan;
    }
    svc_shell(S::kernel().get(), &mut Cm4Hw::new(), &SysTables::<S>(PhantomData), unsafe_module::arch_state(), frame, number, &SysEnv::<S>(PhantomData))
}

verus! {

/// `svc` after the statics are fetched and the number is read from the
/// instruction: `svc_core` on the caller's frame with that number, the
/// safe state when the core says so, and the core's plan. What the core
/// ensures of a call that does not end in the safe state holds of every
/// call that returns: the reply in the frame among it (`svc_served`).
#[inline(always)]
pub fn svc_shell<K: BudgetNext, A: PendRead, T: Tables, E: ShellEnv>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, frame: &mut [u32; 8], number: u8, env: &E,
) -> (hop: ReturnPlan)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        number == SVC_LOCK || number == SVC_UNLOCK ==> basepri_matches(final(k), final(hw)),
        basepri_matches(old(k), old(hw)) ==> basepri_matches(final(k), final(hw)),
        kentry_rel(final(k), *old(state), *final(state), hop as int),
        final(hw).hw().view == old(hw).hw().view,
        mask_untouched(old(hw).hw(), final(hw).hw()),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        number != SVC_JOB_END ==> final(state).last_switch == old(state).last_switch,
        // Restated 2026-12-03: of the state the entry's observation of
        // the time base left (`observe_core`).
        exists|m: K| #[trigger] m.spec_observed(old(k)) && svc_abi::svc_served(&m, tables, *old(state), old(hw).hw(), number, old(frame)[0], old(frame)[1], old(frame)[2], final(frame)[0]),
        number == SVC_NOW ==> svc_abi::now_served(final(hw), final(frame)[0], final(frame)[1]),
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    pins_enter();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_enter();
    // A late-arriving SVC of a killed Job (found by the fault-injection
    // suite, task 7.5): a Job executes `SVC` and, during the exception
    // entry, a higher-priority Kernel exception (the time base) arrives and
    // is served first (late arrival, Armv7-M B1.5.11), kills the Job
    // (Budget overrun, END_JOB) and unwinds its level; the pending SVC
    // then tail-chains onto the resumed context, whose frame is not the
    // SVC's (the idle activity's return address follows a WFI). The number
    // read is then `SVC_STALE`, for which `svc_core` serves nothing: the
    // request died with its Job. Before this guard the handler read the
    // number from the resumed frame (48, the low byte of WFI) and the
    // Kernel's panic response took the Target to the safe state.
    #[cfg(feature = "trace-ram")]
    let stale = number == entry::SVC_STALE;
    // R18.8: the response time of the ending Job, from its Release's due
    // instant to now (the record the fault-injection suites read).
    #[cfg(feature = "trace-ram")]
    let ending = if number == entry::SVC_JOB_END { k.top().map(|t| (t, k.job_due(t))) } else { None };
    // Task 19.1: the execution charged to the executing Job so far, the
    // Budget account plus the cycles since the last charge point, at a lock
    // or unlock (the Resource is the call's argument, before the result
    // replaces it).
    #[cfg(feature = "trace-ram")]
    let section = if number == entry::SVC_LOCK || number == entry::SVC_UNLOCK { k.top().map(|t| (t, frame[0] as u8, consumed_now(k, t, state.last_switch))) } else { None };
    #[cfg(feature = "trace-ram")]
    let (start, seq_before) = (hw::dwt_cyccnt(), k.log_seq());
    #[cfg(feature = "trace-ram")]
    let mut span_what = unsafe_module::ENTRY_PANIC as u32;
    // 2026-12-03 (R18.2): the entry's reading of the time base, before
    // its core (`entry::observe_core`): a Budget event armed in this
    // entry is armed from this reading.
    let ghost k_in = *k;
    entry::observe_core(k, hw);
    let ghost k_obs = *k;
    proof {
        k_obs.lemma_observed(&k_in);
        entry::lemma_arch_inv_observed(&k_in, &k_obs, *state, 0);
    }
    let (hop, safe) = entry::svc_core(k, hw, tables, state, frame, number);
    // 2026-12-16: the Budget event's compare waits for a dispatch vector
    // that is taken first (`entry::hold_core`).
    if !safe {
        proof {
            k.lemma_task_count(&k_in);
        }
        let ghost hwc = *hw;
        let ghost hc = hw.hw();
        entry::hold_core(k, hw, tables, false, false);
        proof {
            if number == SVC_NOW {
                assert(svc_abi::now_served(&hwc, frame[0], frame[1]));
                let t = choose|t: u64| #[trigger] hwc.clock_reading(t) && frame[0] == t as u32 && frame[1] == (t >> 32) as u32;
                hw.lemma_clock_reading(&hwc, t);
                assert(hw.clock_reading(t));
            }
            entry::lemma_pends_held(k, tables, old(hw).hw(), hc, hw.hw(), no_others());
        }
    }
    #[cfg(feature = "trace-ram")]
    {
        let kind = match number {
            entry::SVC_LOCK => unsafe_module::ENTRY_LOCK,
            entry::SVC_UNLOCK => unsafe_module::ENTRY_UNLOCK,
            entry::SVC_JOB_END => unsafe_module::ENTRY_JOB_END,
            entry::SVC_NOW => unsafe_module::ENTRY_NOW,
            entry::SVC_RAISE => unsafe_module::ENTRY_RAISE,
            entry::SVC_DMA => unsafe_module::ENTRY_DMA,
            entry::SVC_DMA_DISARM => unsafe_module::ENTRY_DMA,
            entry::SVC_SEND => unsafe_module::ENTRY_SEND,
            entry::SVC_RECV => unsafe_module::ENTRY_RECV,
            // A violation report is a signal to the Health_Monitor, like a raise.
            entry::SVC_VIOLATION => unsafe_module::ENTRY_RAISE,
            _ => unsafe_module::ENTRY_PANIC,
        };
        // A stale call is an entry kind of its own (2026-12-04): it served
        // nothing, and its cycles are those of an entry that finds nothing
        // to do, charged with the response that ended the Job.
        span_what = entry_record(k, if stale { unsafe_module::ENTRY_STALE } else { kind }, start, seq_before);
    }
    #[cfg(feature = "trace-ram")]
    if let Some((t, due)) = ending {
        unsafe_module::stats_response(t, hw::timebase_now().saturating_sub(due));
        // The Job's execution, charged in full by `job_return`. A completion
        // above the Budget under a response that ends overrunning Jobs is
        // the diagnostic event of task 19.1: the trace freezes at it.
        let used = k.budget_used(t);
        let over = used > k.budget_of(t);
        unsafe_module::stats_exec(t, used, over);
        if over && !k.overrun_continues(t) {
            unsafe_module::events_push_diag(unsafe_module::EV_DIAG_EXEC_OVER, t, k.partition_of(t), hw::timebase_now(), used);
        }
    }
    #[cfg(feature = "trace-ram")]
    if let Some((t, r, at_entry)) = section {
        if frame[0] == 1 {
            if number == entry::SVC_LOCK {
                // From the lock's return: the lock's own work is not the
                // Critical_Section's.
                unsafe_module::stats_cs_open(t, r, consumed_now(k, t, state.last_switch));
            } else {
                unsafe_module::stats_cs_close(t, r, at_entry);
            }
        }
    }
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
    #[cfg(feature = "trace-ram")]
    span_close(k, tables, if stale { unsafe_module::ENTRY_STALE } else { unsafe_module::ENTRY_JOB_END }, hop != 0, span_what);
    pins_running(k.top());
    hop
}

} // verus!

/// The execution charged to the Job of `t` so far: the Budget account
/// plus the DWT cycles since the last charge point (task 19.1).
#[cfg(feature = "trace-ram")]
fn consumed_now<K: crate::arch::bound::KernelOps>(k: &K, t: u8, last_switch: u32) -> u32 {
    k.budget_used(t).wrapping_add(hw::dwt_cyccnt().wrapping_sub(last_switch))
}

/// The Rust half of the unwind of one level, named by its exception
/// number `n`: (PSP, CONTROL, EXC_RETURN, next), where `next` names one
/// more level to unwind when the resumed Job was killed, else 0.
pub fn epilogue<S: System>(n: u32) -> (u32, u32, u32, ReturnPlan) {
    epilogue_shell(S::kernel().get(), &mut Cm4Hw::new(), &SysTables::<S>(PhantomData), unsafe_module::arch_state(), n, &SysEnv::<S>(PhantomData))
}

verus! {

/// `epilogue` after the statics are fetched: `epilogue_core` for the level
/// the stub names, the safe state when the core says so, and the core's
/// result. What the core ensures of an unwind that does not end in the
/// safe state holds of every call that returns.
#[inline(always)]
pub fn epilogue_shell<K: BudgetNext, A: PendRead, T: Tables, E: ShellEnv>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, n: u32, env: &E,
) -> (r: (u32, u32, u32, ReturnPlan))
    requires
        old(k).inv(), tables_wf(tables, old(k).task_count_spec()),
        (n & 0x1FF) != 0, arch_inv(old(k), *old(state), (n & 0x1FF) as int),
        view_matches(*old(state), old(hw)),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        old(k).spec_dispatch_guard() ==> final(k).spec_dispatch_guard(),
        view_matches(*final(state), final(hw)),
        basepri_matches(final(k), final(hw)),
        arch_inv(final(k), *final(state), r.3 as int),
        epi_rel(final(k), *old(state), *final(state), r),
        r.3 == 0 ==> crate::arch::bound::top_task(final(k))
                == old(state).levels[old(state).chain_levels@.last()].previous_task as int
            && final(state).pending_unwind == 0
            && arch_matches(final(k), *final(state)),
        r.3 == 0 && final(k).spec_depth() > 0
            ==> final(hw).hw().fpu_access == final(k).spec_fpu()[crate::arch::bound::top_task(final(k))]
            && final(hw).hw().view == Some(final(k).spec_part()[crate::arch::bound::top_task(final(k))]),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    pins_enter();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_enter();
    #[cfg(feature = "trace-ram")]
    let (start, seq_before) = (hw::dwt_cyccnt(), k.log_seq());
    // 2026-12-03 (R18.2): the entry's reading of the time base, before
    // its core (`entry::observe_core`): a Budget event armed in this
    // entry is armed from this reading.
    let ghost k_in = *k;
    entry::observe_core(k, hw);
    let ghost k_obs = *k;
    proof {
        k_obs.lemma_observed(&k_in);
        entry::lemma_arch_inv_observed(&k_in, &k_obs, *state, (n & 0x1FF) as int);
    }
    let (r, safe) = entry::epilogue_core(k, hw, tables, state, n);
    // 2026-12-16: the Budget event's compare waits for a dispatch vector
    // that is taken first (`entry::hold_core`).
    if !safe {
        proof {
            k.lemma_task_count(&k_in);
        }
        let ghost hc = hw.hw();
        entry::hold_core(k, hw, tables, false, false);
        proof {
            entry::lemma_pends_held(k, tables, old(hw).hw(), hc, hw.hw(), no_others());
        }
    }
    #[cfg(feature = "trace-ram")]
    let span_what = entry_record(k, unsafe_module::ENTRY_EPILOGUE, start, seq_before);
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
    #[cfg(feature = "trace-ram")]
    span_close(k, tables, unsafe_module::ENTRY_EPILOGUE, r.3 != 0, span_what);
    pins_running(k.top());
    r
}

} // verus!

/// Fault handlers (R14.3).
pub fn fault<S: System>(kind: u8, in_kernel: bool) -> ReturnPlan {
    fault_shell(S::kernel().get(), &mut Cm4Hw::new(), &SysTables::<S>(PhantomData), unsafe_module::arch_state(), kind, in_kernel, &SysEnv::<S>(PhantomData))
}

verus! {

/// `fault` after the statics are fetched: `fault_core` with the stub's
/// arguments, the safe state when the core says so, and the core's plan.
/// A call that returns was the fault of an executing Job, attributed to
/// its Partition: a fault the stub reports as the Kernel's, a HardFault,
/// and a fault with no Job executing end in the safe state (R14.4).
#[inline(always)]
pub fn fault_shell<K: BudgetNext, A: PendRead, T: Tables, E: ShellEnv>(
    k: &mut K, hw: &mut A, tables: &T, state: &mut ArchState, kind: u8, in_kernel: bool, env: &E,
) -> (hop: ReturnPlan)
    requires old(k).inv(), tables_wf(tables, old(k).task_count_spec()), arch_inv(old(k), *old(state), 0),
    ensures
        // 2026-12-03: the Endpoint channels' index states stay well-formed.
        entry::fifos_wf(tables, *old(state)) ==> entry::fifos_wf(tables, *final(state)),
        forall|np: int| #[trigger] entry::floors_at(tables, *old(state), np) ==> entry::floors_at(tables, *final(state), np),
        slots_step(old(k), final(k)), old(k).spec_deadline_owned() ==> final(k).spec_deadline_owned(),
        final(k).inv(),
        a1_step(old(k), old(hw).hw(), final(k), final(hw).hw(), false),
        final(k).spec_dispatch_guard(),
        basepri_matches(final(k), final(hw)),
        kentry_rel(final(k), *old(state), *final(state), hop as int),
        !in_kernel && kind != EV_HARDFAULT && old(k).spec_depth() != 0,
        final(hw).hw().view == old(hw).hw().view,
        final(k).spec_depth() < old(k).spec_depth() ==> final(hw).svc_dropped(),
        // Restated 2026-12-03: of the state the entry's observation of
        // the time base left (`observe_core`).
        exists|m: K| #[trigger] m.spec_observed(old(k)) && fault_entry(&m, final(k), kind, in_kernel),
        final(hw).hw().watchdog_fed == old(hw).hw().watchdog_fed,
        pends_only(final(k), tables, old(hw).hw(), final(hw).hw(), no_others()),
{
    pins_enter();
    #[cfg(feature = "trace-ram")]
    unsafe_module::span_enter();
    #[cfg(feature = "trace-ram")]
    let (start, seq_before) = (hw::dwt_cyccnt(), k.log_seq());
    // 2026-12-03 (R18.2): the entry's reading of the time base, before
    // its core (`entry::observe_core`): a Budget event armed in this
    // entry is armed from this reading.
    let ghost k_in = *k;
    entry::observe_core(k, hw);
    let ghost k_obs = *k;
    proof {
        k_obs.lemma_observed(&k_in);
        entry::lemma_arch_inv_observed(&k_in, &k_obs, *state, 0);
    }
    let (hop, safe) = entry::fault_core(k, hw, tables, state, kind, in_kernel);
    // 2026-12-16: the Budget event's compare waits for a dispatch vector
    // that is taken first (`entry::hold_core`).
    if !safe {
        proof {
            k.lemma_task_count(&k_in);
        }
        let ghost hc = hw.hw();
        entry::hold_core(k, hw, tables, false, false);
        proof {
            entry::lemma_pends_held(k, tables, old(hw).hw(), hc, hw.hw(), no_others());
        }
    }
    #[cfg(feature = "trace-ram")]
    let span_what = entry_record(k, unsafe_module::ENTRY_FAULT, start, seq_before);
    mirror_events(k);
    if safe {
        env.enter_safe_state();
    }
    #[cfg(feature = "trace-ram")]
    span_close(k, tables, unsafe_module::ENTRY_FAULT, hop != 0, span_what);
    pins_running(k.top());
    hop
}

} // verus!

/// The first MemManage fault since boot (`ArchState::first_fault_*`): CFSR
/// with bit 31 set as the record mark, and the faulting address (MMFAR when
/// valid, else the stacked PC of the faulting context), for the HIL report
/// (R14.3 diagnosis; the event log keeps the kind, task, and instant).
pub fn first_memmanage() -> (u32, u32) {
    let state = unsafe_module::arch_state();
    (state.first_fault_cfsr, state.first_fault_addr)
}

pub fn mem_manage<S: System>(in_kernel: bool, frame: u32, exc_return: u32) -> ReturnPlan {
    {
        let (cfsr, mmfar) = hw::fault_status();
        let pc = fault_pc::<S>(cfsr, frame, exc_return);
        let state = unsafe_module::arch_state();
        if state.first_fault_cfsr == 0 {
            state.first_fault_cfsr = cfsr | 0x8000_0000;
            state.first_fault_addr = if cfsr & (1 << 7) != 0 { mmfar } else { pc };
        }
        trace(b"cfsr", cfsr);
        trace(b"pc", pc);
        #[cfg(feature = "trace-ram")]
        unsafe_module::fault_push(cfsr, if cfsr & (1 << 7) != 0 { mmfar } else { pc });
    }
    Cm4Hw::new().apply(Action::ClearFaultStatus);
    fault::<S>(EV_MEMMANAGE, in_kernel)
}

pub fn bus_fault<S: System>(in_kernel: bool) -> ReturnPlan {
    #[cfg(feature = "trace-ram")]
    {
        // BFAR (0xE000_ED38) when CFSR.BFARVALID (bit 15).
        let (cfsr, _) = hw::fault_status();
        let bfar = if cfsr & (1 << 15) != 0 { hw::mmio_read(0xE000_ED38) } else { 0 };
        unsafe_module::fault_push(cfsr, bfar);
    }
    Cm4Hw::new().apply(Action::ClearFaultStatus);
    fault::<S>(EV_BUSFAULT, in_kernel)
}

pub fn usage_fault<S: System>(in_kernel: bool) -> ReturnPlan {
    #[cfg(feature = "trace-ram")]
    {
        let (cfsr, _) = hw::fault_status();
        unsafe_module::fault_push(cfsr, 0);
        // The INVPC diagnostic (2026-11-06, Verification_Plan section 13):
        // the processor's exception state and the faulting frame, as
        // tagged entries of the fault record (`0xA1xx_xxxx`, the rig names
        // them): ICSR, SHCSR, CCR, NVIC_IABR0, PSP, MSP, and the stacked
        // xPSR, PC, and LR of the frame the return used (on the PSP when
        // the fault is a Job's, the MSP otherwise).
        let (psp, msp) = hw::stack_pointers();
        let frame = if in_kernel { msp } else { psp };
        let diag = |tag: u32, value: u32| unsafe_module::fault_push(0xA100_0000 | tag, value);
        diag(1, hw::mmio_read(unsafe_module::hw::addr::ICSR));
        diag(2, hw::mmio_read(unsafe_module::hw::addr::SHCSR));
        diag(3, hw::mmio_read(unsafe_module::hw::addr::CCR));
        diag(4, hw::mmio_read(0xE000_E300));
        diag(5, psp);
        diag(6, msp);
        // The audit's low finding 30 (2026-12-05): the three frame words
        // are read only where `fault_pc` would read the stacked PC (the
        // frame was stacked, and a Job's lies inside its Partition's stack
        // region), and not through `mmio_read`, whose addresses are
        // registers. A frame that cannot be read is recorded as tag 10.
        let exc_return = if in_kernel { 0 } else { 4 };
        if entry::fault_frame_readable(&SysTables::<S>(PhantomData), unsafe_module::arch_state(), cfsr, frame, exc_return) {
            let (xpsr, pc, lr) = unsafe_module::frame_diag(frame);
            diag(7, xpsr);
            diag(8, pc);
            diag(9, lr);
        } else {
            diag(10, frame);
        }
    }
    Cm4Hw::new().apply(Action::ClearFaultStatus);
    fault::<S>(EV_USAGEFAULT, in_kernel)
}

pub fn hard_fault<S: System>() -> ! {
    trace(b"hardfault", hw::mmio_read(unsafe_module::hw::addr::CFSR));
    trace(b"hfsr", hw::mmio_read(hw::addr::HFSR));
    trace(b"mmfar", hw::mmio_read(0xE000_ED34));
    last_resort::<S>(EV_HARDFAULT)
}

/// A handler of last resort after its diagnostics: `last_resort_shell` on
/// the system's Kernel and safe state.
#[inline(always)]
fn last_resort<S: System>(kind: u8) -> ! {
    last_resort_shell(&mut SysLast::<S>(PhantomData), kind, &SysEnv::<S>(PhantomData));
    // Not reached: the shell ends in `System::safe_state`, of type `!`.
    loop {}
}

/// The panic handler body (PR-19, R14.2): a panic in a Job is a fault of
/// its Partition; one in Kernel code is a Kernel fault. This function is
/// Kernel code (Kernel flash): the panic handler in the shared region
/// (rsk-entry) issues the panic SVC itself for a Job and calls here only
/// in Handler mode. Found by the fi-PR-19 fault injection of the
/// Profile_Conformance_Suite (2026-10-23): a Job's panic that reached this
/// function faulted with MemManage before the SVC.
pub fn panic<S: System>(in_kernel: bool) -> ! {
    // 2026-11-29: the Kernel fault and the safe state, as `hard_fault`
    // (`panic_shell`); `entry::apply_core` is no longer run here.
    panic_shell(&mut SysLast::<S>(PhantomData), in_kernel, &SysEnv::<S>(PhantomData));
    // Not reached: the shell ends in the panic SVC or in `System::safe_state`.
    loop {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicBool, Ordering};
    use unsafe_module::{hw, sim};

    /// The simulated register file is one static; tests that use it run
    /// one at a time (a spin lock: the Kernel crate links no `std`, R6.1).
    static SIM_BUSY: AtomicBool = AtomicBool::new(false);

    struct SimGuard;

    impl Drop for SimGuard {
        fn drop(&mut self) {
            SIM_BUSY.store(false, Ordering::Release);
        }
    }

    fn sim_lock() -> SimGuard {
        while SIM_BUSY.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
            core::hint::spin_loop();
        }
        SimGuard
    }

    fn expected_board() -> plan::BootExpect {
        plan::BootExpect { priority_bits: 3, cpuid: 0x410F_C241, hfclk_xtal: true, fpu_needed: true }
    }

    /// The simulated registers of an nRF52840-DK as the boot checks expect
    /// them (the simulator models 3 implemented priority bits).
    fn simulate_expected_board() {
        sim::reset();
        sim::write(hw::addr::CPUID, 0x410F_C241);
        sim::write(hw::addr::MPU_TYPE, 8 << 8);
        sim::write(hw::addr::DWT_CTRL, 0);
        sim::write(hw::addr::AIRCR, 0);
        sim::write(hw::addr::NRF_HFCLKSTAT, (1 << 16) | 1);
        sim::write(hw::addr::NRF_ICACHECNF, 0);
        sim::write(hw::addr::NRF_PPI_CHEN, 0);
        sim::write(hw::addr::MVFR0, 0x1011_0021);
        // The settings `boot_core` writes before the checks (ASPEN, not LSPEN).
        sim::write(hw::addr::FPCCR, 1 << 31);
    }

    /// A CRC-32 of a byte string, one bit at a time: independent of `Crc32`.
    fn reference_crc(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for b in bytes {
            crc ^= *b as u32;
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// Two channels: a compare of TIMER1 to a GPIOTE task, and a GPIOTE
    /// event to a capture of TIMER1 with a fork (the declaration of
    /// rsk-gen's test `pm33_4_the_channels_are_under_the_configuration_checksum`).
    const PPI_TABLE: [[u32; 3]; 2] = [[0x4000_9140, 0x4000_6030, 0], [0x4000_6100, 0x4000_9040, 0x4000_9008]];
    /// The image `rsk_gen::derive::ppi_bytes` gives for that declaration.
    #[rustfmt::skip]
    const PPI_IMAGE: [u8; 27] = [
        2,
        0, 0x40, 0x91, 0x00, 0x40, 0x30, 0x60, 0x00, 0x40, 0, 0, 0, 0,
        1, 0x00, 0x61, 0x00, 0x40, 0x40, 0x90, 0x00, 0x40, 0x08, 0x90, 0x00, 0x40,
    ];
    /// The checksum of the bytes `rsk` followed by that image; rsk-gen's
    /// test `pm33_4_the_kernel_continues_the_same_checksum` holds the same
    /// number, computed by the Generator's own CRC-32.
    const PPI_CHECKSUM_OF_RSK_AND_IMAGE: u32 = 0x32BA_FDD8;

    /// docs/pacemaker PM33.4: the checksum the Kernel computes over a
    /// finished CRC-32 of the tables and the channel table is the CRC-32 of
    /// the tables' bytes followed by the Generator's channel image.
    #[test]
    fn the_ppi_checksum_continues_the_configuration_checksum() {
        for tables in [&b""[..], b"rsk", &[0u8; 61], &[0xFF; 7]] {
            let mut all = [0u8; 128];
            all[..tables.len()].copy_from_slice(tables);
            all[tables.len()..tables.len() + PPI_IMAGE.len()].copy_from_slice(&PPI_IMAGE);
            let whole = reference_crc(&all[..tables.len() + PPI_IMAGE.len()]);
            assert_eq!(ppi::ppi_checksum(reference_crc(tables), &PPI_TABLE), whole);
        }
        assert_eq!(ppi::ppi_checksum(reference_crc(b"rsk"), &PPI_TABLE), PPI_CHECKSUM_OF_RSK_AND_IMAGE);
        // A changed register, a changed order and a dropped channel each change it.
        let sum = |t: &[[u32; 3]]| ppi::ppi_checksum(reference_crc(b"rsk"), t);
        assert_ne!(sum(&[[0x4000_9144, 0x4000_6030, 0], PPI_TABLE[1]]), sum(&PPI_TABLE));
        assert_ne!(sum(&[PPI_TABLE[1], PPI_TABLE[0]]), sum(&PPI_TABLE));
        assert_ne!(sum(&PPI_TABLE[..1]), sum(&PPI_TABLE));
    }

    /// docs/pacemaker PM33.3, PM33.4: the Init write on the register file.
    /// With the recorded checksum the channels' end-point registers and
    /// the enable bits of exactly those channels are written; with another
    /// checksum, or more rows than the PPI has channels, nothing is; with
    /// no channel nothing is read or written.
    #[test]
    #[cfg(not(feature = "board-qemu-mps2"))]
    fn ppi_boot_writes_the_channels_only_under_the_recorded_checksum() {
        let _sim = sim_lock();
        let tables = reference_crc(b"rsk");
        let recorded = ppi::ppi_checksum(tables, &PPI_TABLE);
        const CHENSET: u32 = 0x4001_F504;
        let registers = [0x4001_F510u32, 0x4001_F514, 0x4001_F910, 0x4001_F518, 0x4001_F51C, 0x4001_F914];

        simulate_expected_board();
        let before = sim::write_count();
        assert!(hw::ppi_boot(&[], tables, 0xDEAD_BEEF));
        assert_eq!(sim::write_count(), before, "no channel: no write");

        assert!(!hw::ppi_boot(&PPI_TABLE, tables, recorded ^ 1));
        assert!(!hw::ppi_boot(&PPI_TABLE, tables ^ 1, recorded));
        assert!(!hw::ppi_boot(&[[0x4000_9140, 0x4000_6030, 0]; 21], tables, ppi::ppi_checksum(tables, &[[0x4000_9140, 0x4000_6030, 0]; 20])));
        assert_eq!(sim::write_count(), before, "a wrong checksum or too many rows: no write");

        assert!(hw::ppi_boot(&PPI_TABLE, tables, recorded));
        assert_eq!(sim::write_count(), before + 7, "three registers per channel and the enable register");
        assert_eq!(registers.map(sim::read), [0x4000_9140, 0x4000_6030, 0, 0x4000_6100, 0x4000_9040, 0x4000_9008]);
        assert_eq!(sim::read(CHENSET), 0b11);
        // The disable-all register and the read-back register were not written.
        assert_eq!(sim::read(hw::addr::NRF_PPI_CHEN), 0);

        // All twenty channels: every enable bit of CH[0] to CH[19] and no other.
        simulate_expected_board();
        let full = [[0x4000_9140, 0x4000_6030, 0x4000_9008]; 20];
        assert!(hw::ppi_boot(&full, tables, ppi::ppi_checksum(tables, &full)));
        assert_eq!(sim::read(CHENSET), 0x000F_FFFF);
        assert_eq!(sim::read(0x4001_F510 + 8 * 19), 0x4000_9140);
        assert_eq!(sim::read(0x4001_F910 + 4 * 19), 0x4000_9008);
    }

    /// R12.1, task 5.2: every boot check passes on the expected board and
    /// each one alone fails with its own bit (host test of the boot logic;
    /// the HIL boot-check suite of task 7.2 repeats this on the Target).
    #[test]
    #[cfg(not(feature = "board-qemu-mps2"))]
    fn boot_checks_pass_on_the_expected_board_and_fail_one_bit_per_check() {
        let _sim = sim_lock();
        let expect = expected_board();
        simulate_expected_board();
        assert_eq!(hw::boot_checks(&expect), 0);

        simulate_expected_board();
        sim::write(hw::addr::CPUID, 0x410F_C240);
        assert_eq!(hw::boot_checks(&expect), 1 << 8, "core revision (ASM-01)");

        simulate_expected_board();
        sim::write(hw::addr::CPUID, 0x410F_C271);
        assert_eq!(hw::boot_checks(&expect), (1 << 1) | (1 << 8), "part number");

        simulate_expected_board();
        sim::write(hw::addr::MPU_TYPE, 0);
        assert_eq!(hw::boot_checks(&expect), 1 << 2, "MPU regions (ASM-02)");

        simulate_expected_board();
        sim::write(hw::addr::DWT_CTRL, 1 << 25);
        assert_eq!(hw::boot_checks(&expect), 1 << 3, "DWT cycle counter (ASM-06)");

        simulate_expected_board();
        assert_eq!(hw::boot_checks(&plan::BootExpect { priority_bits: 8, ..expect }), 1 << 4, "priority bits (ASM-03)");

        simulate_expected_board();
        sim::write(hw::addr::AIRCR, 5 << 8);
        assert_eq!(hw::boot_checks(&expect), 1 << 9, "PRIGROUP (ASM-03)");

        simulate_expected_board();
        sim::write(hw::addr::NRF_HFCLKSTAT, 1 << 16);
        assert_eq!(hw::boot_checks(&expect), 1 << 10, "HFCLK from the RC oscillator (ASM-05)");
        sim::write(hw::addr::NRF_HFCLKSTAT, 1);
        assert_eq!(hw::boot_checks(&expect), 1 << 10, "HFCLK not running (ASM-05)");

        simulate_expected_board();
        sim::write(hw::addr::NRF_ICACHECNF, 1);
        assert_eq!(hw::boot_checks(&expect), 1 << 11, "instruction cache enabled (ASM-04)");

        simulate_expected_board();
        sim::write(hw::addr::NRF_PPI_CHEN, 1 << 3);
        assert_eq!(hw::boot_checks(&expect), 1 << 14, "a PPI channel enabled after the boot clear (DD-08)");

        simulate_expected_board();
        sim::write(hw::addr::MVFR0, 0);
        assert_eq!(hw::boot_checks(&expect), 1 << 12, "FPU absent while a Task uses it");
        assert_eq!(hw::boot_checks(&plan::BootExpect { fpu_needed: false, ..expect }), 0, "no FPU needed");

        // R12.1 (2026-12-03): the context-preservation settings of R11.2.
        simulate_expected_board();
        sim::write(hw::addr::FPCCR, (1 << 31) | (1 << 30));
        assert_eq!(hw::boot_checks(&expect), 1 << 17, "lazy stacking left on (FPCCR.LSPEN)");
        sim::write(hw::addr::FPCCR, 0);
        assert_eq!(hw::boot_checks(&expect), 1 << 17, "automatic state preservation off (FPCCR.ASPEN)");
        assert_eq!(hw::boot_checks(&plan::BootExpect { fpu_needed: false, ..expect }), 0, "no FPU needed: the settings are not checked");
    }

    /// ORQ-30, ORQ-31, task 5.2: the debug state and a watchdog reset are
    /// reported, and the reset reason is cleared for the next boot (the
    /// simulator is a plain store, so the clear shows as the written bit).
    #[test]
    #[cfg(not(feature = "board-qemu-mps2"))]
    fn boot_info_reports_the_debugger_and_a_watchdog_reset_and_clears_the_reason() {
        let _sim = sim_lock();
        sim::reset();
        assert_eq!(hw::boot_info(), 0);
        sim::write(hw::addr::DHCSR, 1);
        assert_eq!(hw::boot_info(), hw::BOOT_INFO_DEBUGGER);
        sim::write(hw::addr::NRF_RESETREAS, (1 << 1) | (1 << 2));
        assert_eq!(hw::boot_info(), hw::BOOT_INFO_DEBUGGER | hw::BOOT_INFO_WATCHDOG_RESET);
        assert_eq!(sim::read(hw::addr::NRF_RESETREAS), (1 << 1) | (1 << 2), "every set bit was written to clear it");
        // nRF52840 anomaly 136 (task 3.4): with RESETPIN set the other bits
        // are not trusted; the register is still cleared.
        sim::write(hw::addr::NRF_RESETREAS, (1 << 1) | 1);
        assert_eq!(hw::boot_info(), hw::BOOT_INFO_DEBUGGER, "DOG beside RESETPIN is ignored (anomaly 136)");
        assert_eq!(sim::read(hw::addr::NRF_RESETREAS), (1 << 1) | 1);
        // R16.5 (2026-12-03): a reset by the core's lockup, the end of an
        // overflow of the Kernel's main stack; ignored beside RESETPIN.
        sim::write(hw::addr::NRF_RESETREAS, 1 << 3);
        assert_eq!(hw::boot_info(), hw::BOOT_INFO_DEBUGGER | hw::BOOT_INFO_LOCKUP_RESET);
        sim::write(hw::addr::NRF_RESETREAS, (1 << 3) | 1);
        assert_eq!(hw::boot_info(), hw::BOOT_INFO_DEBUGGER);
    }

    /// ORQ-31, task 5.3: the watchdog is started with the reload value,
    /// one reload register, running in sleep and paused under a debugger,
    /// and fed with the reload request.
    #[test]
    fn watchdog_start_and_feed_write_the_wdt_registers() {
        let _sim = sim_lock();
        sim::reset();
        hw::watchdog_start(16_384);
        let w = hw::addr::NRF_WDT;
        assert_eq!(sim::read(w + hw::wdt::CRV), 16_384);
        assert_eq!(sim::read(w + hw::wdt::RREN), 1);
        assert_eq!(sim::read(w + hw::wdt::CONFIG), 1);
        assert_eq!(sim::read(w + hw::wdt::TASKS_START), 1);
        hw::watchdog_feed();
        assert_eq!(sim::read(w + hw::wdt::RR0), hw::wdt::RELOAD);
    }

    /// The reload value covers four housekeeping periods of the time base
    /// (the handler runs at least once per period), saturating for slow
    /// or absent time bases.
    #[test]
    fn watchdog_reload_covers_four_housekeeping_periods() {
        assert_eq!(entry::watchdog_reload(16_000_000), 16_384);
        assert_eq!(entry::watchdog_reload(25_000_000), 10_485);
        assert_eq!(entry::watchdog_reload(0), u32::MAX);
        assert_eq!(entry::watchdog_reload(1), u32::MAX);
    }

    #[test]
    fn priority_encoding_matches_the_hardware_model() {
        assert_eq!(encode_level(0), 0);
        assert_eq!(encode_level(7), 1 << 5);
        assert_eq!(encode_level(1), 7 << 5);
        for a in 1..=7u8 {
            for b in 1..=7u8 {
                assert_eq!(a < b, encode_level(b) < encode_level(a));
            }
        }
        assert_eq!(basepri_for_ceiling(0), 0);
        assert_eq!(basepri_for_ceiling(5), encode_level(5));
    }

    /// Audit of 2026-12-20 (low): the reading of a pending bit follows the
    /// pends and the clears of its word. Until 2026-12-22 the simulated
    /// read of a set-pending register was the last word written to it:
    /// line 3 read as not pending after line 5 of the same word was
    /// pended, and as pending after its own clear.
    #[test]
    fn the_pending_bit_read_follows_the_pends_and_the_clears() {
        use entry::{KernelArch, PendRead};
        let _g = sim_lock();
        sim::reset();
        let mut cm4 = Cm4Hw::new();
        assert!(!cm4.pending(16 + 3));
        cm4.apply(Action::Pend(16 + 3));
        cm4.apply(Action::Pend(16 + 5));
        assert!(cm4.pending(16 + 3));
        assert!(cm4.pending(16 + 5));
        assert!(!cm4.pending(16 + 4));
        cm4.apply(Action::ClearPending(16 + 3));
        assert!(!cm4.pending(16 + 3));
        assert!(cm4.pending(16 + 5));
        // A line of another word, and a number that names no line.
        cm4.apply(Action::Pend(16 + 40));
        assert!(cm4.pending(16 + 40));
        assert!(!cm4.pending(16 + 8));
        assert!(!cm4.pending(3));
    }
}
