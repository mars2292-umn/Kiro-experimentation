//! rsk-entry: the vector table, the reset entry, the exception handlers,
//! and the panic handler (DD-11; task 5.1). The whole crate belongs to the
//! Kernel_Unsafe_Module (R6.3, PR-20) because binding vectors and the
//! reset path need link-level attributes and raw memory initialization.
//!
//! The crate binds the Kernel_Arch entry points to the system crate's
//! `System` type (`Sys`, a path dependency on the generated system crate
//! of the Application, selected by exactly one `app-*` cargo feature: the
//! P1 demo's `rsk_system` by default, the HIL_Rig's stimulus Application
//! with `app-hil-stimulus`, task 7.1, the PACEMAKER experiment's
//! Heart_Simulator with `app-heart-sim`, its PPI probe with
//! `app-ppi-probe`, its pulse generator with `app-pacemaker`). The Application never defines a
//! link-level symbol (R24.2).
//!
//! The linker script provides the memory initialization tables
//! (`__rsk_bss_table`, `__rsk_data_table`), which the reset path walks.
#![no_std]
#![allow(unsafe_code)]

use rsk_kernel::arch::cm4 as arch;
use rsk_kernel::arch::cm4::unsafe_module::{hw, stubs};
use rsk_kernel::arch::SystemTables;
#[cfg(feature = "app-p1-demo")]
use rsk_system::Sys;
#[cfg(feature = "app-hil-stimulus")]
use hil_stimulus_system::Sys;
#[cfg(feature = "app-heart-sim")]
use heart_sim_system::Sys;
#[cfg(feature = "app-ppi-probe")]
use ppi_probe_system::Sys;
#[cfg(feature = "app-pacemaker")]
use pacemaker_system::Sys;
#[cfg(any(
    all(feature = "app-p1-demo", feature = "app-hil-stimulus"),
    all(feature = "app-p1-demo", feature = "app-heart-sim"),
    all(feature = "app-p1-demo", feature = "app-ppi-probe"),
    all(feature = "app-p1-demo", feature = "app-pacemaker"),
    all(feature = "app-hil-stimulus", feature = "app-heart-sim"),
    all(feature = "app-hil-stimulus", feature = "app-ppi-probe"),
    all(feature = "app-hil-stimulus", feature = "app-pacemaker"),
    all(feature = "app-heart-sim", feature = "app-ppi-probe"),
    all(feature = "app-heart-sim", feature = "app-pacemaker"),
    all(feature = "app-ppi-probe", feature = "app-pacemaker")
))]
compile_error!("rsk-entry binds exactly one Application: enable one of `app-p1-demo`, `app-hil-stimulus`, `app-heart-sim`, `app-ppi-probe` and `app-pacemaker`");
#[cfg(not(any(feature = "app-p1-demo", feature = "app-hil-stimulus", feature = "app-heart-sim", feature = "app-ppi-probe", feature = "app-pacemaker")))]
compile_error!("rsk-entry binds exactly one Application: enable `app-p1-demo` (the default), `app-hil-stimulus`, `app-heart-sim`, `app-ppi-probe` or `app-pacemaker`");

/// A vector-table entry: a handler or a reserved word.
#[repr(C)]
#[derive(Clone, Copy)]
pub union Vector {
    handler: unsafe extern "C" fn(),
    reserved: u32,
}

/// The initial stack pointer is the first word of the table; the linker
/// script emits it. The reset vector follows.
#[link_section = ".vector_table.reset_vector"]
#[no_mangle]
pub static __RESET_VECTOR: unsafe extern "C" fn() -> ! = Reset;

/// The 14 system exceptions after Reset (Armv7-M ARM B1.5.2).
#[link_section = ".vector_table.exceptions"]
#[no_mangle]
pub static __EXCEPTIONS: [Vector; 14] = [
    Vector { handler: rsk_nmi_entry },          // 2 NMI
    Vector { handler: rsk_hardfault_entry },    // 3 HardFault
    Vector { handler: stubs::rsk_memmanage_entry }, // 4 MemManage
    Vector { handler: stubs::rsk_busfault_entry },  // 5 BusFault
    Vector { handler: stubs::rsk_usagefault_entry }, // 6 UsageFault
    Vector { reserved: 0 },
    Vector { reserved: 0 },
    Vector { reserved: 0 },
    Vector { reserved: 0 },
    Vector { handler: stubs::rsk_svc_entry },   // 11 SVCall
    Vector { handler: rsk_default_entry },      // 12 DebugMonitor
    Vector { reserved: 0 },
    Vector { handler: rsk_default_entry },      // 14 PendSV (unused)
    Vector { handler: rsk_default_entry },      // 15 SysTick (unused)
];

const fn interrupts() -> [Vector; Sys::IRQ_COUNT as usize] {
    [Vector { handler: stubs::rsk_irq_entry }; Sys::IRQ_COUNT as usize]
}

/// Every interrupt line goes through the shared stub, which reads IPSR and
/// consults the system crate's bindings (R19.5: unbound lines are
/// disabled and reported).
#[link_section = ".vector_table.interrupts"]
#[no_mangle]
pub static __INTERRUPTS: [Vector; Sys::IRQ_COUNT as usize] = interrupts();

/// The most ranges an initialization table holds: one `.bss` or `.data`
/// range per Partition plus the Kernel's and the shared region's (PR-16).
const MAX_RANGES: usize = 16;
/// The RAM of the Target in words (nRF52840: 256 KiB; PR-16).
const RAM_WORDS: usize = 65_536;

/// An entry of the linker-provided initialization tables.
#[repr(C)]
struct Range {
    start: u32,
    end: u32,
    load: u32,
}

extern "C" {
    /// `(start, end, 0)` triples of regions to zero, terminated by zeros.
    static __rsk_bss_table: Range;
    /// `(start, end, load)` triples of regions to copy from flash, terminated by zeros.
    static __rsk_data_table: Range;
}

/// The reset entry (R12.4): memory image, boot checks, Init, instant 0,
/// then the idle activity (R7.6, privileged Thread mode on the MSP, WFI).
// SAFETY (UJ-101): the tables come from the linker script of this build;
// each range lies in RAM that nothing else uses before Init, and each load
// range lies in flash.
#[no_mangle]
pub unsafe extern "C" fn Reset() -> ! {
    // A10 (2026-11-30): PRIMASK from the handler's first instruction, so
    // that what runs before `arch::reset_shell` (the memory image below, the
    // statics `arch::reset` fetches) cannot be interrupted whatever the
    // interrupt controller holds; `reset_shell` sets it again as its first
    // action and the start's last step clears it. The Link_Checker reads
    // the binary for it (R12.4: only the prologue's stack decrements come
    // before `cpsid i`).
    hw::primask_set();
    // PR-16: the tables have at most one range per Partition and Kernel
    // region (MAX_RANGES), and no range exceeds the RAM (RAM_WORDS words).
    let mut entry = &__rsk_bss_table as *const Range;
    let mut ranges = 0;
    while ((*entry).start != 0 || (*entry).end != 0) && ranges < MAX_RANGES {
        let mut a = (*entry).start as usize as *mut u32;
        let end = (*entry).end as usize as *mut u32;
        let mut words = 0;
        while a < end && words < RAM_WORDS {
            core::ptr::write_volatile(a, 0);
            a = a.add(1);
            words += 1;
        }
        entry = entry.add(1);
        ranges += 1;
    }
    let mut entry = &__rsk_data_table as *const Range;
    let mut ranges = 0;
    while ((*entry).start != 0 || (*entry).end != 0) && ranges < MAX_RANGES {
        let mut a = (*entry).start as usize as *mut u32;
        let end = (*entry).end as usize as *mut u32;
        let mut src = (*entry).load as usize as *const u32;
        let mut words = 0;
        while a < end && words < RAM_WORDS {
            core::ptr::write_volatile(a, core::ptr::read_volatile(src));
            a = a.add(1);
            src = src.add(1);
            words += 1;
        }
        entry = entry.add(1);
        ranges += 1;
    }
    // The HIL build's trace freeze (feature `trace-ram`): the events the
    // system crate declares as the run's own do not freeze the Kernel trace.
    #[cfg(feature = "app-p1-demo")]
    arch::trace_expect(rsk_system::TRACE_EXPECT.0, rsk_system::TRACE_EXPECT.1, rsk_system::TRACE_EXPECT.2);
    #[cfg(feature = "app-hil-stimulus")]
    arch::trace_expect(hil_stimulus_system::TRACE_EXPECT.0, hil_stimulus_system::TRACE_EXPECT.1, hil_stimulus_system::TRACE_EXPECT.2);
    #[cfg(feature = "app-heart-sim")]
    arch::trace_expect(heart_sim_system::TRACE_EXPECT.0, heart_sim_system::TRACE_EXPECT.1, heart_sim_system::TRACE_EXPECT.2);
    #[cfg(feature = "app-ppi-probe")]
    arch::trace_expect(ppi_probe_system::TRACE_EXPECT.0, ppi_probe_system::TRACE_EXPECT.1, ppi_probe_system::TRACE_EXPECT.2);
    #[cfg(feature = "app-pacemaker")]
    arch::trace_expect(pacemaker_system::TRACE_EXPECT.0, pacemaker_system::TRACE_EXPECT.1, pacemaker_system::TRACE_EXPECT.2);
    // Boot, then instant 0 only after a boot that passed; a failed boot
    // ends in `Sys::safe_state` (the verified order: `arch::reset_shell`).
    arch::reset::<Sys>();
    loop {
        hw::wait_for_interrupt();
    }
}

// SAFETY (UJ-102): the stub stores a pointer to four writable words on the
// MSP in `out` and reads them back after the call.
#[no_mangle]
pub unsafe extern "C" fn rsk_irq_entry_rust(ipsr: u32, psp: u32, control: u32, exc_return: u32, out: *mut [u32; 4]) {
    let plan = arch::irq_entry::<Sys>(ipsr, psp, control, exc_return);
    *out = [plan.psp, plan.control, plan.exc_return, plan.hop];
}

// SAFETY (UJ-103): `frame` is the exception frame the SVC handler located
// (HW-06), eight words on the caller's stack: the Kernel's main stack, or
// the process stack of a Job, where it is dereferenced only after
// `arch::svc_frame_check` found it inside the stack region of the Job's
// Partition (R16.5; since 2026-11-13, the audit's findings 8 and 9). A
// frame the check refuses is answered there as a stack violation and
// nothing is read or written through it.
#[no_mangle]
pub unsafe extern "C" fn rsk_svc_rust(frame: *mut [u32; 8], exc_return: u32) -> u32 {
    if let Some(plan) = arch::svc_frame_check::<Sys>(frame as usize as u32, exc_return) {
        return plan;
    }
    arch::svc::<Sys>(&mut *frame)
}

// SAFETY (UJ-104): as UJ-102; `level` is the exception number of the
// level `rsk_unwind` is unwinding.
#[no_mangle]
pub unsafe extern "C" fn rsk_epilogue_rust(level: u32, out: *mut [u32; 4]) {
    let (psp, control, exc_return, next) = arch::epilogue::<Sys>(level);
    *out = [psp, control, exc_return, next];
}

#[no_mangle]
pub extern "C" fn rsk_memmanage_rust(in_kernel: u32, frame: u32, exc_return: u32) -> u32 {
    arch::mem_manage::<Sys>(in_kernel != 0, frame, exc_return)
}

#[no_mangle]
pub extern "C" fn rsk_busfault_rust(in_kernel: u32) -> u32 {
    arch::bus_fault::<Sys>(in_kernel != 0)
}

#[no_mangle]
pub extern "C" fn rsk_usagefault_rust(in_kernel: u32) -> u32 {
    arch::usage_fault::<Sys>(in_kernel != 0)
}

/// HardFault: always a Kernel fault into the safe state (R14.3, R14.4).
// SAFETY (UJ-105): a plain handler that never returns.
#[no_mangle]
pub unsafe extern "C" fn rsk_hardfault_entry() {
    arch::hard_fault::<Sys>()
}

// SAFETY (UJ-106): as UJ-105.
#[no_mangle]
pub unsafe extern "C" fn rsk_nmi_entry() {
    arch::hard_fault::<Sys>()
}

/// Unused system exceptions (DebugMonitor, PendSV, SysTick): a Kernel fault.
// SAFETY (UJ-107): as UJ-105.
#[no_mangle]
pub unsafe extern "C" fn rsk_default_entry() {
    arch::hard_fault::<Sys>()
}

/// The single panic handler of a Flight_Build (PR-19, R14.1). It lives in
/// the shared code region because unprivileged Jobs execute it.
#[panic_handler]
#[link_section = ".text.rsk_shared.panic"]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // In Handler mode (IPSR != 0) the panic is the Kernel's; in Thread mode
    // it is the executing Job's. A Job may execute only this shared-region
    // code, so its path is the inlined panic SVC (SVC 5): the Kernel ends
    // the Job and never returns here (two-step return). Calling into
    // Kernel flash from a Job faulted with MemManage (fi-PR-19, 2026-10-23).
    let ipsr: u32 = ipsr();
    if ipsr == 0 {
        stubs::svc_panic();
        loop {}
    }
    arch::panic::<Sys>(true)
}

fn ipsr() -> u32 {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        let v: u32;
        // SAFETY (UJ-108): MRS IPSR has no memory effect.
        unsafe { core::arch::asm!("mrs {0}, ipsr", out(reg) v, options(nomem, nostack, preserves_flags)) };
        v
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        0
    }
}
