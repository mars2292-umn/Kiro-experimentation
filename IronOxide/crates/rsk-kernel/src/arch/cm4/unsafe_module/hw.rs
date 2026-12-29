//! Register access with trusted specifications (R44.5, R45.4). Each
//! function is one Hardware_Model step; on the Target it is a volatile
//! access, elsewhere the simulated register file of `sim` records it.
//!
//! Address constants: Armv7-M ARM B3.2 (system control block), B3.4
//! (NVIC), B3.5 (MPU), C1.8 (DWT); Cortex-M4 TRM 4.3 (ACTLR); nRF52840 PS
//! 6.30 (TIMER); CMSDK APB timer for the QEMU mps2-an386 board.

use crate::arch::cm4::plan::BootExpect;
use crate::logic::mpu::View;

/// Memory-mapped register addresses used by the Kernel. The Kani harness
/// `uj_001_mmio_addresses_valid` checks that every one lies in the system
/// control space or the peripheral region and is word aligned.
pub mod addr {
    // The registers the drivers of `arch::cm4::drivers` write are defined there.
    pub use crate::arch::cm4::drivers::addr::{ACTLR, NVIC_ISER, NVIC_ICER, NVIC_ISPR, NVIC_ICPR, NVIC_IPR, AIRCR, CCR, SHPR1, SHPR2, SHPR3, SHCSR, CFSR, CPACR, MPU_CTRL, DEMCR, FPCCR, FPDSCR, DWT_CTRL, DWT_CYCCNT, NRF_TIMER0, NVIC_LINES};
    pub const CPUID: u32 = 0xE000_ED00;
    pub const ICSR: u32 = 0xE000_ED04;
    /// HardFault status (Armv7-M ARM B3.2.16), read by `hard_fault` for the trace; in the
    /// register list since 2026-11-13 (audit finding 18: the read used a literal outside it).
    pub const HFSR: u32 = 0xE000_ED2C;
    /// MemManage Fault Address Register (valid when CFSR.MMARVALID).
    pub const MMFAR: u32 = 0xE000_ED34;
    pub const MPU_TYPE: u32 = 0xE000_ED90;
    // The three region registers of the MPU: RNR, RBAR and RASR (the
    // drivers' constants, as the list above).
    pub use crate::arch::cm4::drivers::mpu::{MPU_RASR, MPU_RBAR, MPU_RNR};
    /// Media and VFP Feature Register 0: non-zero when an FPU is present.
    pub const MVFR0: u32 = 0xE000_EF40;
    /// Debug Halting Control and Status: bit 0 C_DEBUGEN (a debugger is attached, ORQ-30).
    pub const DHCSR: u32 = 0xE000_EDF0;
    /// nRF52840 TIMER0 (PS 6.30).
    /// nRF52840 POWER.RESETREAS (PS 5.3.6): bit 1 DOG, a watchdog reset.
    pub const NRF_RESETREAS: u32 = 0x4000_0400;
    /// nRF52840 APPROTECT.DISABLE (PS 4.3, build codes with hardware access
    /// port protection): 0x5A keeps the debug port open until the next reset.
    pub const NRF_APPROTECT_DISABLE: u32 = 0x4000_0558;
    /// nRF52840 CLOCK.TASKS_HFCLKSTART (PS 6.5): starts the 64 MHz crystal oscillator.
    pub const NRF_HFCLKSTART: u32 = 0x4000_0000;
    /// nRF52840 CLOCK.EVENTS_HFCLKSTARTED (PS 6.5): the crystal oscillator is running and is the source.
    pub const NRF_HFCLKSTARTED: u32 = 0x4000_0100;
    /// nRF52840 CLOCK.HFCLKSTAT (PS 6.5): bit 0 SRC (1 = crystal), bit 16 STATE (running).
    pub const NRF_HFCLKSTAT: u32 = 0x4000_040C;
    /// nRF52840 NVMC.ICACHECNF (PS 6.17): bit 0 CACHEEN.
    pub const NRF_ICACHECNF: u32 = 0x4001_E540;
    /// nRF52840 WDT (PS 6.36), Kernel-owned (ORQ-31).
    pub const NRF_WDT: u32 = 0x4001_0000;
    /// nRF52840 PPI.CHEN (PS 6.19, offset 0x500): the channel enable register, read back
    /// by the boot check after the clear (bit 14; audit finding 3, 2026-11-13).
    pub const NRF_PPI_CHEN: u32 = 0x4001_F500;
    /// nRF52840 PPI.CHENCLR (PS 6.19, offset 0x508; 0x504 is CHENSET): Kernel-owned
    /// (DD-08), every channel cleared at boot. Until 2026-11-13 this constant was
    /// 0x4001_F504, CHENSET, and the boot write enabled all 32 channels.
    pub const NRF_PPI_CHENCLR: u32 = 0x4001_F508;
    /// QEMU mps2-an386 CMSDK APB timers.
    pub const CMSDK_TIMER0: u32 = 0x4000_0000;
    pub const CMSDK_TIMER1: u32 = 0x4000_1000;

    pub const ALL: &[u32] = &[
        ACTLR, NVIC_ISER, NVIC_ICER, NVIC_ISPR, NVIC_ICPR, NVIC_IPR, CPUID, ICSR, AIRCR, CCR, SHPR1, SHPR2, SHPR3,
        SHCSR, HFSR, CFSR, MMFAR, CPACR, MPU_TYPE, MPU_CTRL, MPU_RNR, MPU_RBAR, MPU_RASR, DEMCR, FPCCR, FPDSCR, DWT_CTRL,
        DWT_CYCCNT, MVFR0, DHCSR, NRF_TIMER0, NRF_RESETREAS, NRF_APPROTECT_DISABLE, NRF_HFCLKSTART, NRF_HFCLKSTARTED, NRF_HFCLKSTAT, NRF_ICACHECNF, NRF_WDT, NRF_PPI_CHEN, NRF_PPI_CHENCLR, CMSDK_TIMER0,
        CMSDK_TIMER1,
    ];

    /// Whether `a` is a word-aligned address in the system control space
    /// (0xE000_0000..0xE010_0000) or the peripheral region (0x4000_0000..0x6000_0000).
    pub const fn plausible(a: u32) -> bool {
        a % 4 == 0 && ((a >= 0xE000_0000 && a < 0xE010_0000) || (a >= 0x4000_0000 && a < 0x6000_0000))
    }

    /// The NVIC lines the Armv7-M register arrays can address (B3.4.6:
    /// ISER0 to ISER15, IPR0 to IPR123): the bound of `irq_of`.

    /// A word-aligned address of the peripheral region (0x4000_0000 to
    /// 0x6000_0000): where the Target's peripherals and the EasyDMA
    /// registers of the DMA table live.
    pub const fn peripheral(a: u32) -> bool {
        a % 4 == 0 && a >= 0x4000_0000 && a < 0x6000_0000
    }

    /// A word of the private peripheral bus the Kernel is written to
    /// access: an entry of `ALL`, or an NVIC array word for a line below
    /// `NVIC_LINES`. The precise form of UJ-001's precondition for the
    /// PPB: `plausible` admits every word of the PPB, this admits the
    /// Kernel's registers only.
    pub const fn ppb_known(a: u32) -> bool {
        let mut i = 0;
        while i < ALL.len() {
            if ALL[i] == a {
                return true;
            }
            i += 1;
        }
        let words = 4 * NVIC_LINES.div_ceil(32);
        a % 4 == 0
            && ((a >= NVIC_ISER && a < NVIC_ISER + words)
                || (a >= NVIC_ICER && a < NVIC_ICER + words)
                || (a >= NVIC_ISPR && a < NVIC_ISPR + words)
                || (a >= NVIC_ICPR && a < NVIC_ICPR + words)
                || (a >= NVIC_IPR && a < NVIC_IPR + NVIC_LINES))
    }

    /// The precondition of UJ-001 and UJ-002, every word access of
    /// `mmio_read` and `mmio_write`: a Kernel register of the PPB or a
    /// word of the peripheral region. Stated here once; the Kani stub
    /// KS-01 asserts it on every access a harness reaches, so every
    /// harness that runs a Kernel_Arch path checks the addresses that
    /// path computes (verification_plan.md 6.1).
    pub const fn kernel_access_ok(a: u32) -> bool {
        peripheral(a) || ppb_known(a)
    }

    /// The precondition of UJ-056, the word accesses of `copy_words`: a
    /// word of the SRAM (a Partition's RAM interval or the Kernel's Endpoint
    /// storage, both inside it; the cores check the intervals themselves).
    pub const fn ram_word(a: u32) -> bool {
        a % 4 == 0 && a >= 0x2000_0000 && a < 0x2100_0000
    }

    /// The precondition of UJ-009, the byte writes of `mmio_write_u8`: a
    /// byte of the NVIC_IPR array below `NVIC_LINES`.
    pub const fn kernel_byte_access_ok(a: u32) -> bool {
        a >= NVIC_IPR && a < NVIC_IPR + NVIC_LINES
    }
}

/// Reads a memory-mapped register. Precondition: `addr::kernel_access_ok(a)`
/// (UJ-001). Every address the Kernel computes is computed above this
/// function by code that Flight_Builds and the Kani harnesses share; only
/// the volatile instruction itself, in `raw`, differs between them.
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn mmio_read(a: u32) -> u32 {
    raw::read_word(a)
}

/// An entry of the linker-provided initialization tables (the layout of
/// `rsk-entry`'s `Range`): `(start, end, load)`.
#[cfg(all(target_arch = "arm", target_os = "none"))]
#[repr(C)]
struct InitRange {
    start: u32,
    end: u32,
    load: u32,
}

#[cfg(all(target_arch = "arm", target_os = "none"))]
extern "C" {
    /// `(start, end, 0)` triples of the RAM ranges zeroed at reset,
    /// terminated by zeros: the Kernel's first, then one per Partition in
    /// declaration order (the Generator's `link.x`, `.rsk.tables`).
    static __rsk_bss_table: InitRange;
    /// `(start, end, load)` triples of the RAM ranges copied from flash at
    /// reset, terminated by zeros (the Generator's `link.x`: one entry,
    /// the Kernel's initialized data).
    static __rsk_data_table: InitRange;
}

/// Entry `i` of the linker's zero table (`data` false) or copy table
/// (`data` true) as `(start, end, load)`: the one read behind
/// `Cm4Hw::image_entry`, whose callers (`boot_walk`, `reinit`) read entries in order
/// below `INIT_RANGES` (that function's precondition, proven of the walk)
/// and stop at the first with `start` and `end` zero, so that no entry
/// past a table's end is read. `(0, 0, 0)` on the host, where there is no
/// linked image.
#[cfg_attr(feature = "coverage", coverage(off))]
#[inline(always)]
pub fn image_entry(data: bool, i: u32) -> (u32, u32, u32) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-041): the tables are the linker's for this build,
        // read-only data in the Kernel's flash; the caller reads entries
        // in order up to the terminating zeros and no further than
        // `INIT_RANGES` (`Cm4Hw::image_entry`'s precondition), and nothing
        // is written.
        unsafe {
            let table = if data { &__rsk_data_table as *const InitRange } else { &__rsk_bss_table as *const InitRange };
            let entry = table.add(i as usize);
            ((*entry).start, (*entry).end, (*entry).load)
        }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        let _ = (data, i);
        (0, 0, 0)
    }
}

/// The memory image of the reset path (R12.4): `Cm4Hw::boot_image`, the
/// zero walk and the copy walk proven by Verus (2026-12-06). Called by
/// `rsk-entry`'s `Reset` after it has set PRIMASK and before anything
/// that reads a static. Not inlined: inlined, the compiler computed the
/// walk's receiver in `Reset` before the mask, which the Link_Checker
/// refuses (R12.4: only the prologue's stack decrements and moves into
/// registers come before `cpsid i`).
#[cfg_attr(feature = "coverage", coverage(off))]
#[inline(never)]
pub fn boot_image() {
    let mut hw = crate::arch::cm4::entry::Cm4Hw::new();
    hw.boot_image();
}

/// The most table entries walked and the most words zeroed (PR-16; the
/// bounds of `rsk-entry`'s reset path).
const INIT_RANGES: usize = 16;
#[cfg(feature = "coverage")]
const RAM_WORDS: usize = 65_536;

#[cfg(all(feature = "coverage", target_arch = "arm", target_os = "none"))]
extern "C" {
    /// `(start, end, 0)` triples of the coverage counter ranges, one per
    /// Partition, terminated by zeros (the Generator's `link.x`; task 19.2).
    static __rsk_cov_table: InitRange;
}

/// The coverage build (task 19.2, R34.4): zeroes every Partition's
/// coverage counters at instant 0, as the records are cleared, so that a
/// run's counts are its own and survive the reboot the probe's detach
/// causes (which never reaches instant 0). A Partition restart leaves the
/// counters alone (its range of the zero table is its image alone).
#[cfg(feature = "coverage")]
pub fn coverage_reset() {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-049): the table is the linker's for this build; each
        // range is a Partition's counters above its image, in its own RAM,
        // written here at instant 0 before any Job runs.
        unsafe {
            let mut entry = &__rsk_cov_table as *const InitRange;
            let mut i = 0;
            while i < INIT_RANGES {
                let (start, end) = ((*entry).start, (*entry).end);
                if start == 0 && end == 0 {
                    return;
                }
                let mut a = start as usize as *mut u32;
                let stop = end as usize as *mut u32;
                let mut words = 0;
                while a < stop && words < RAM_WORDS {
                    core::ptr::write_volatile(a, 0);
                    a = a.add(1);
                    words += 1;
                }
                entry = entry.add(1);
                i += 1;
            }
        }
    }
}

/// The coverage build's counter increment (task 19.2): rustc lowers every
/// `-C instrument-coverage` counter update to an atomic 64-bit add, which
/// the Cortex-M4 has no instruction for, so the compiler calls this
/// libcall. Placed in the shared code region (`.text.rsk_shared`), since
/// the Partitions' instrumented bodies call it under their MPU views. Not
/// atomic: a counter belongs to one function, and a lost increment under
/// preemption (two Tasks of a Partition in one shared helper) changes a
/// count, never whether a branch was taken, which is what the report
/// reads (R34.4). HIL builds only; never a Flight_Build function.
#[cfg(feature = "coverage")]
#[no_mangle]
#[link_section = ".text.rsk_shared"]
#[cfg_attr(feature = "coverage", coverage(off))]
pub extern "C" fn __atomic_fetch_add_8(counter: *mut u64, value: u64, _order: i32) -> u64 {
    // SAFETY (UJ-068): the pointer is the compiler's, to a counter of the
    // calling Partition's coverage range (`__rsk_cov_table`), aligned and
    // in that Partition's RAM; read and written once each.
    unsafe {
        let old = core::ptr::read_volatile(counter);
        core::ptr::write_volatile(counter, old.wrapping_add(value));
        old
    }
}

/// R14.5: re-initializes Partition `p`'s RAM image: its range of the
/// linker's zero table (entry `p + 1`; the Kernel's is entry 0) is zeroed.
/// The Generator places every Partition static (per-Task state, Resource
/// cells) in that range as `.bss`/`.data` with no load image, so every
/// static must be zero-initialized, which the generated cells are; a
/// Partition static with another initial value would have been wrong
/// since reset. Called from the Kernel level with every Job of the
/// Partition ended or killed, so nothing reads the range meanwhile.
pub fn partition_reinit(p: u8) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // Since 2026-12-05 (the audit's low finding 29) the zeroing loop
        // is `Cm4Hw::zero_words`, proven by Verus over the word leaf of
        // the message copy; since 2026-12-06 the search for the
        // Partition's entry of the zero table is proven too
        // (`Cm4Hw::reinit`), over the table read `image_entry`.
        let mut hw = crate::arch::cm4::entry::Cm4Hw::new();
        hw.reinit(p);
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::partition_reinit(p)
    }
}

/// Writes a memory-mapped register. Precondition: `addr::kernel_access_ok(a)`
/// (UJ-002); see `mmio_read`.
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn mmio_write(a: u32, v: u32) {
    raw::write_word(a, v)
}

use crate::arch::cm4::drivers;

use crate::arch::cm4::drivers::{Clock, Mmio};

/// Writes one byte of the NVIC_IPR array. Precondition:
/// `addr::kernel_byte_access_ok(a)` (UJ-009).
pub fn mmio_write_u8(a: u32, v: u8) {
    raw::write_byte(a, v)
}

/// The volatile accesses: the one leaf of the Kernel_Unsafe_Module's
/// register path that differs between a Flight_Build and the host, where
/// the Kani stub KS-01 (`sim`) stands in and asserts the preconditions
/// above. Nothing is computed here, so the harnesses that run the
/// register functions check the same addresses and values the Target
/// receives (R45.1; verification_plan.md 6.1).
mod raw {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn read_word(a: u32) -> u32 {
        // SAFETY (UJ-001): `a` satisfies `addr::kernel_access_ok` (a
        // Kernel register of the PPB or a word of the peripheral region:
        // word aligned, device memory with the semantics the
        // Hardware_Model gives it, HW-01 to HW-13), which the Kani stub
        // asserts on every access of the harnesses `uj_001_mmio_addresses_valid`
        // and `apply_every_action_is_total` (every `Action` of Kernel_Arch).
        unsafe { core::ptr::read_volatile(a as usize as *const u32) }
    }

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_word(a: u32, v: u32) {
        // SAFETY (UJ-002): as UJ-001, for writes.
        unsafe { core::ptr::write_volatile(a as usize as *mut u32, v) }
    }

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_byte(a: u32, v: u8) {
        // SAFETY (UJ-009): as UJ-001; `a` satisfies `addr::kernel_byte_access_ok`,
        // a byte of the NVIC_IPR array, which the Armv7-M ARM defines as
        // byte accessible (B3.4.6).
        unsafe { core::ptr::write_volatile(a as usize as *mut u8, v) }
    }

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn read_ram_word(a: u32) -> u32 {
        // SAFETY (UJ-056): `a` satisfies `addr::ram_word` (a word of the
        // SRAM), and the callers of `copy_words` pass only words of the
        // calling Partition's RAM interval (`message_permitted`) or of the
        // Kernel's Endpoint storage (`endpoint_slot`); the Kani stub asserts
        // the range on every access of `copy_words_is_total_and_in_bounds`.
        unsafe { core::ptr::read_volatile(a as usize as *const u32) }
    }

    #[cfg(all(target_arch = "arm", target_os = "none"))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_ram_word(a: u32, v: u32) {
        // SAFETY (UJ-056a): as UJ-056, for writes.
        unsafe { core::ptr::write_volatile(a as usize as *mut u32, v) }
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn read_ram_word(a: u32) -> u32 {
        super::super::sim::ram_read(a)
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_ram_word(a: u32, v: u32) {
        super::super::sim::ram_write(a, v)
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn read_word(a: u32) -> u32 {
        super::super::sim::read(a)
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_word(a: u32, v: u32) {
        super::super::sim::write(a, v)
    }

    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    #[cfg_attr(feature = "coverage", coverage(off))]
    pub fn write_byte(a: u32, v: u8) {
        super::super::sim::write_u8(a, v)
    }
}

// ------------------------------------------------------------- core regs

/// MSR BASEPRI (HW-03): privileged only; the Kernel calls it inside SVC.
pub fn write_basepri(v: u8) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-010): executed in Handler mode (privileged); the
        // instruction has no memory effect. `v` is an encoding of HW-01.
        unsafe { core::arch::asm!("msr BASEPRI, {0}", in(reg) v as u32, options(nomem, nostack, preserves_flags)) }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::set_basepri(v)
    }
}

pub fn read_basepri() -> u8 {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        let v: u32;
        // SAFETY (UJ-011): as UJ-010, a read.
        unsafe { core::arch::asm!("mrs {0}, BASEPRI", out(reg) v, options(nomem, nostack, preserves_flags)) }
        v as u8
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::basepri()
    }
}

/// CPSID I (HW-04).
pub fn primask_set() {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-012): privileged; no memory effect.
        unsafe { core::arch::asm!("cpsid i", options(nomem, nostack, preserves_flags)) }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::set_primask(true)
    }
}

/// CPSIE I.
pub fn primask_clear() {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-013): as UJ-012.
        unsafe { core::arch::asm!("cpsie i", options(nomem, nostack, preserves_flags)) }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::set_primask(false)
    }
}

/// DSB; ISB: the erratum 838869 workaround before exception returns and
/// the synchronization after MPU and CONTROL writes.
pub fn barrier() {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-014): barriers have no memory effect of their own.
        unsafe { core::arch::asm!("dsb", "isb", options(nostack, preserves_flags)) }
    }
}

/// WFI for the idle activity (R7.6).
pub fn wait_for_interrupt() {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-015): no memory effect.
        unsafe { core::arch::asm!("wfi", options(nomem, nostack, preserves_flags)) }
    }
}

// ----------------------------------------------------------------- NVIC

/// The NVIC line of exception number `n`, or `None` when `n` is a system
/// exception (below 16) or beyond the register arrays: such a number is
/// not in any binding table the Generator emits, and an NVIC function
/// given one does nothing rather than write the word its arithmetic
/// would reach (before 2026-11-06 the line was `n.saturating_sub(16)`,
/// so a number above the arrays would have reached the SCB).
pub use crate::arch::cm4::drivers::irq_of;

/// One word of the SRAM read for the Endpoint message copy: `raw`'s leaf
/// (UJ-056), the one access behind `Cm4Hw::ram_read`, whose contract is the
/// word of the memory model at that address (2026-11-21).
#[cfg_attr(feature = "coverage", coverage(off))]
#[inline(always)]
pub fn ram_word(a: u32) -> u32 {
    raw::read_ram_word(a)
}

/// One word of the SRAM written for the Endpoint message copy: `raw`'s
/// leaf (UJ-056a), the one access behind `Cm4Hw::ram_write`.
#[cfg_attr(feature = "coverage", coverage(off))]
#[inline(always)]
pub fn set_ram_word(a: u32, v: u32) {
    raw::write_ram_word(a, v)
}

/// The Endpoint message copy (task 21.2; DD-09, R42.2): `len` bytes from
/// `src` to `dst` by words. Since 2026-11-21 the loop is `Cm4Hw::copy_words`
/// (`entry.rs`), proven by Verus for every length over the two word leaves
/// above: total for every argument, nothing copied unless both ranges are
/// word-aligned, `len` is a multiple of 4 and neither range wraps the
/// address space, and with disjoint ranges the destination holds the
/// source's words. This name is kept for the Kani harness
/// `copy_words_is_total_and_in_bounds`, which runs the same function
/// against the simulator (R45.2), and for `Action::Copy`.
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn copy_words(dst: u32, src: u32, len: u32) {
    let mut hw = crate::arch::cm4::entry::Cm4Hw::new();
    hw.copy_words(dst, src, len);
}

/// The largest Endpoint payload the Generator accepts (PR-14, task 21.2).
pub use crate::arch::cm4::entry::MAX_MESSAGE_BYTES;

/// The Kernel-owned storage of every Endpoint channel (task 21.2; R39.2,
/// R40.1): one static of the generated system crate, sized by the
/// Generator, in the Kernel's RAM where no Partition view reaches it
/// (R16.1). Touched only by `copy_words` inside the send and receive SVCs,
/// at the Kernel level with PRIMASK held.
pub struct EndpointStorage<const N: usize>(core::cell::UnsafeCell<[u8; N]>);

// SAFETY (UJ-055): as UJ-003 for `ResourceCell`: the bytes are read and
// written only by Kernel-level code with PRIMASK held, one access at a
// time, through the address `base` hands to `copy_words`; no reference to
// the array is ever formed.
unsafe impl<const N: usize> Sync for EndpointStorage<N> {}

impl<const N: usize> EndpointStorage<N> {
    pub const fn new() -> EndpointStorage<N> {
        EndpointStorage(core::cell::UnsafeCell::new([0; N]))
    }

    /// The address of the first byte (a pointer-to-integer cast, no access).
    pub fn base(&self) -> u32 {
        self.0.get() as usize as u32
    }

    pub const fn len(&self) -> u32 {
        N as u32
    }
}

/// A message type an Endpoint may carry (R42.1; task 21.2): `Copy`, no
/// references, pointers, or interior mutability, and every bit pattern of
/// its size a valid value, so that bytes copied from another Partition are
/// a value of the type. Implemented for the integer and floating-point
/// primitives and arrays of them; the derive of task 21.4 extends it to
/// structures of them.
///
/// # Safety
/// An implementor promises the properties above; `message_from_words`
/// relies on them.
// SAFETY (UJ-057): the trait's contract, which the implementations below
// and the derive of task 21.4 discharge.
pub unsafe trait Plain: Copy {}
// SAFETY (UJ-057a): every bit pattern of a u8 is a valid value; no pointer.
unsafe impl Plain for u8 {}
// SAFETY (UJ-057b): as UJ-057a, u16.
unsafe impl Plain for u16 {}
// SAFETY (UJ-057c): as UJ-057a, u32.
unsafe impl Plain for u32 {}
// SAFETY (UJ-057d): as UJ-057a, u64.
unsafe impl Plain for u64 {}
// SAFETY (UJ-057e): as UJ-057a, i8.
unsafe impl Plain for i8 {}
// SAFETY (UJ-057f): as UJ-057a, i16.
unsafe impl Plain for i16 {}
// SAFETY (UJ-057g): as UJ-057a, i32.
unsafe impl Plain for i32 {}
// SAFETY (UJ-057h): as UJ-057a, i64.
unsafe impl Plain for i64 {}
// SAFETY (UJ-057i): every bit pattern of an f32 is a value (NaNs included); no pointer.
unsafe impl Plain for f32 {}
// SAFETY (UJ-057j): as UJ-057i, f64.
unsafe impl Plain for f64 {}
// SAFETY (UJ-057k): an array of values every bit pattern of which is valid
// is such a value, and holds no pointer.
unsafe impl<T: Plain, const N: usize> Plain for [T; N] {}

/// The word buffer an Endpoint operation hands to the Kernel (task 21.2):
/// `W` words, 8-byte aligned, so that any `Plain` message of at most
/// `4 * W` bytes and at most 8-byte alignment (every primitive and array
/// of them) is read from and written into it with one aligned access.
#[repr(C, align(8))]
pub struct Words<const W: usize>(pub [u32; W]);

impl<const W: usize> Words<W> {
    pub const fn zero() -> Words<W> {
        Words([0; W])
    }

    /// The message type `T` fits the buffer: checked once per
    /// instantiation at compile time by the `rsk` API (R38.1), beside the
    /// Generator's assertion on the declared payload.
    pub const fn fits<T>() -> bool {
        core::mem::size_of::<T>() <= 4 * W && core::mem::align_of::<T>() <= 8
    }
}

/// The message as the word buffer of a send (task 21.2): the value's
/// bytes at the start, the rest zero. An instantiation whose `T` does not
/// fit the buffer does not compile (the `const` assertion, R38.1).
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn message_to_words<T: Plain, const W: usize>(m: &T) -> Words<W> {
    const { assert!(Words::<W>::fits::<T>(), "the message type exceeds the word buffer or is more than 8-byte aligned (R38.1)") };
    let mut words = Words::<W>::zero();
    // SAFETY (UJ-058): `words` is a live, 8-byte-aligned buffer of `4 * W`
    // bytes and `T` is at most that size and alignment (`fits`, asserted at
    // compile time above), so the pointer is valid and aligned for one `T`;
    // `T` is `Copy` (`Plain`), so the value is written by bits.
    unsafe { core::ptr::write_volatile(words.0.as_mut_ptr() as *mut T, *m) };
    words
}

/// The message the receive SVC wrote into the word buffer (task 21.2):
/// `T` read from the buffer's first `size_of::<T>()` bytes, every bit
/// pattern of which is a value of `T` (`Plain`). An instantiation whose
/// `T` does not fit the buffer does not compile.
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn message_from_words<T: Plain, const W: usize>(words: &Words<W>) -> T {
    const { assert!(Words::<W>::fits::<T>(), "the message type exceeds the word buffer or is more than 8-byte aligned (R38.1)") };
    // SAFETY (UJ-059): `words` is a live, 8-byte-aligned buffer of `4 * W`
    // bytes and `T` is at most that size and alignment (`fits`, asserted at
    // compile time above), so the pointer is valid and aligned for one `T`;
    // every bit pattern of `T` is a value (`Plain`), so the read yields a
    // valid `T`.
    unsafe { core::ptr::read_volatile(words.0.as_ptr() as *const T) }
}

/// ICSR.VECTPENDING: the exception number of the highest-priority pending
/// enabled exception, 0 for none (the masked-span record, HIL builds).
pub fn vectpending() -> u16 {
    ((mmio_read(addr::ICSR) >> 12) & 0x1FF) as u16
}

pub fn nvic_enable(n: u16) {
    drivers::nvic_enable(&mut Mmio::new(), n)
}

pub fn nvic_disable(n: u16) {
    drivers::nvic_disable(&mut Mmio::new(), n)
}

pub fn nvic_set_pending(n: u16) {
    drivers::nvic_set_pending(&mut Mmio::new(), n)
}

pub fn nvic_clear_pending(n: u16) {
    drivers::nvic_clear_pending(&mut Mmio::new(), n)
}

pub fn nvic_set_priority(n: u16, encoded: u8) {
    drivers::nvic_set_priority(&mut Mmio::new(), n, encoded)
}

/// AIRCR.PRIGROUP = 4: with 3 implemented bits (7:5) every bit is a group
/// bit (HW-01). VECTKEY 0x05FA is required for the write.
pub fn set_prigroup_all_preempt() {
    drivers::set_prigroup_all_preempt(&mut Mmio::new());
}

/// CCR.NONBASETHRDENA (HW-07). The Kernel keeps it 0: no Job executes
/// with an exception active (DD-01 as revised by the P1 spike).
pub fn set_nonbasethrdena(on: bool) {
    drivers::set_nonbasethrdena(&mut Mmio::new(), on);
}

/// ACTLR.DISDEFWBUF (HW-11, DD-12).
pub fn set_disdefwbuf(on: bool) {
    drivers::set_disdefwbuf(&mut Mmio::new(), on);
}

/// MemManage, BusFault, UsageFault, and SVCall at the Kernel level (priority
/// 0) and enabled (SHCSR bits 16 to 18).
pub fn set_kernel_exception_priorities() {
    drivers::set_kernel_exception_priorities(&mut Mmio::new());
}

/// Clears a pending SVCall (SHCSR.SVCALLPENDED, bit 15; Armv7-M B3.2.13).
/// Called by the timer, interrupt, and fault shells when their entry ended
/// the executing Job (audit finding 4, 2026-11-13): only a Job executes
/// `SVC`, so an SVCall still pending then is the ended Job's, its request
/// died with it, and left pending it tail-chains onto the resumed context.
/// The `SVC_STALE` guard recognises that entry only when the resumed
/// context is not itself parked behind an `SVC` instruction; a Job resumed
/// at its own SVC's return had the service run a second time.
///
/// The read and the write are `drivers::svc_clear_pending` on the
/// memory-mapped registers since 2026-12-02.
#[inline(always)]
pub fn svc_clear_pending() {
    drivers::svc_clear_pending(&mut Mmio::new());
}

/// Discards the faults pending behind a Kernel entry that has ended the
/// Job that raised them (the audit's finding 9, 2026-11-13; the audit of
/// 2026-12-22, H3). When an exception entry cannot stack its frame on the
/// Job's stack, the processor enters one handler and leaves a fault
/// pending, both being at the Kernel level: MemManage behind the SVC's, an
/// interrupt's or a fault's handler, or the Job's own UsageFault or
/// BusFault behind MemManage's. The handler entered has answered for the
/// Job and ended it, so a pending UsageFault, MemManage and BusFault (SHCSR
/// bits 12 to 14) and the fault status (CFSR) are cleared; left pending,
/// the fault would be taken on the context the response resumed and
/// attributed a second time, to the wrong Job or to the Kernel.
///
/// The accesses are `drivers::stacking_fault_discard` on the memory-mapped
/// registers since 2026-12-02.
#[inline(always)]
pub fn stacking_fault_discard() {
    drivers::stacking_fault_discard(&mut Mmio::new());
}

/// The configurable fault status and the MemManage fault address, for the
/// HIL trace (R14.3 diagnosis; `trace` builds only read them).
pub fn fault_status() -> (u32, u32) {
    (mmio_read(addr::CFSR), mmio_read(addr::MMFAR))
}

/// The safe state's idle step (ORQ-31): the Kernel-owned watchdog is fed,
/// then the core waits out the feed interval (`safe_state_wait`: a busy
/// wait, no sleep; see there). The Profile_Lint accepts
/// `loop { safe_state_idle() }` beside the idle loop as the two unbounded
/// loops (PR-16); the QEMU board has no watchdog.
pub fn safe_state_idle() {
    #[cfg(all(not(feature = "board-qemu-mps2"), feature = "boot-mutation"))]
    if super::boot_mutation() == crate::arch::cm4::MUT_WATCHDOG {
        safe_state_wait::<SAFE_STATE_FEED_POLLS>(SAFE_STATE_FEED_CYCLES);
        return;
    }
    #[cfg(not(feature = "board-qemu-mps2"))]
    watchdog_feed();
    safe_state_wait::<SAFE_STATE_FEED_POLLS>(SAFE_STATE_FEED_CYCLES);
}

/// The boot-check suite's watchdog case (task 7.2; revised 2026-11-13):
/// with the watchdog never fed, a safe state reached while it runs waits
/// for its reset and reports nothing, so that the one report of the case is
/// the next boot's, which fails the watchdog check. The watchdog cannot be
/// reconfigured once it runs and survives a soft reset; since the safe
/// state keeps it fed (the audit's contested finding B) it is still running
/// with the previous image's half-second reload when this case boots, the
/// case's 50 ms reload is not taken, and the reset lands after the 200 ms
/// run instead of inside it. Until that date every image's safe state ended
/// in a watchdog reset, which stopped the watchdog for the next one.
#[cfg(feature = "boot-mutation")]
pub fn watchdog_case_hold() {
    #[cfg(not(feature = "board-qemu-mps2"))]
    if super::boot_mutation() == crate::arch::cm4::MUT_WATCHDOG && mmio_read(addr::NRF_WDT + wdt::RUNSTATUS) & 1 != 0 {
        loop {
            safe_state_idle();
        }
    }
}

/// The safe state's feed interval in CPU cycles (2^21: 32.8 ms at 64 MHz),
/// far inside the watchdog's reload (`entry::watchdog_reload`: half a
/// second on the nRF52840).
pub const SAFE_STATE_FEED_CYCLES: u32 = 1 << 21;
/// The polls of the cycle counter per feed interval at most, so that the
/// wait ends when the counter does not advance (DEMCR.TRCENA cleared by a
/// detaching probe, a board without a cycle counter): at
/// `SAFE_STATE_POLL_CYCLES_MAX` cycles a poll, 2^24 cycles (262 ms at
/// 64 MHz), still inside the reload.
pub const SAFE_STATE_FEED_POLLS: u32 = 1 << 20;
/// An upper bound of the cycles of one poll of `safe_state_wait` (a
/// volatile read, a subtraction, two compares, an increment and a branch
/// with the flash's wait states: about ten).
pub const SAFE_STATE_POLL_CYCLES_MAX: u32 = 16;

/// A busy wait of `cycles` CPU cycles by the DWT cycle counter, and of
/// `POLLS` polls at most. The safe state waits here between two watchdog
/// feeds (audit, contested finding B, 2026-11-13). Until this date the
/// loop was `watchdog_feed(); wfi`: the safe state is entered from a
/// Kernel-level handler on every run-time path, no configurable exception
/// outranks that level, so nothing woke the core, the watchdog was not fed
/// again, and it reset the Target, the next boot then reporting a watchdog
/// reset in place of the run's own events. A busy wait needs no wake event.
pub fn safe_state_wait<const POLLS: u32>(cycles: u32) {
    let start = dwt_cyccnt();
    let mut i: u32 = 0;
    // PR-16: at most `POLLS` iterations, a constant of every call.
    while i < POLLS && dwt_cyccnt().wrapping_sub(start) < cycles {
        i += 1;
    }
}

/// Clears the configurable fault status (write one to clear).
pub fn clear_fault_status() {
    let v = mmio_read(addr::CFSR);
    mmio_write(addr::CFSR, v);
}

// ------------------------------------------------------------------ FPU

/// Eager stacking (HW-10, DD-04): FPCCR.ASPEN = 1, LSPEN = 0; FPDSCR
/// default (round to nearest, no flush-to-zero, no default NaN); CP10 and
/// CP11 enabled for every privilege level.
///
/// ORQ-16 finding (QEMU dispatch spike, 2026-10-08): on
/// `thumbv7em-none-eabihf` LLVM emits VFP loads and stores (`vldr`, `vstr`,
/// `vmov`) for 64-bit data moves in Kernel code; with the coprocessor
/// disabled the first timer tick faulted with UsageFault NOCP. The
/// coprocessor therefore stays enabled while the Kernel runs, and PR-31 is
/// enforced for FPU-free Tasks by the Link_Checker's instruction scan (its
/// Profile enforcement is MC and LK, not RT). R6.6 and PR-31 (Profile 0.4,
/// 2026-10-22) allow these data-movement instructions in Kernel code and
/// forbid arithmetic, comparison, conversion, and FPSCR writes
/// (verification_plan.md 5.7).
pub fn fpu_configure_eager(flush_to_zero: bool) {
    drivers::fpu_configure_eager(&mut Mmio::new(), flush_to_zero);
    barrier();
}

/// Per-Job coprocessor access: kept enabled (see `fpu_configure_eager`),
/// so this writes nothing. The contracts on `HwModel::fpu_access`
/// (`dispatch_job_core`, `epilogue_core`) state the request, not an
/// enforcement by the processor: which Tasks execute floating-point
/// instructions is checked in their code by the Link_Checker (PR-31, LK).
/// (Audit of 2026-12-20, low: until 2026-12-22 the text here said the flag
/// was recorded for the Link_Checker, which reads the binary and the
/// declaration, not this call.)
pub fn fpu_set_access(_on: bool) {}

// ------------------------------------------------------------------ MPU

/// The encodings of a region into MPU_RASR and MPU_RBAR (B3.5.8, B3.5.9):
/// register drivers (`drivers::mpu`) since 2026-12-15, with their
/// contracts proven there.
pub use crate::arch::cm4::drivers::mpu::{rasr_encode, rbar_encode};

/// Loads a Partition view into the eight regions (DD-07): the driver
/// (`drivers::mpu::mpu_load`, with the reason each region is disabled
/// before it is rebased) on the Target's registers, then the barrier.
///
/// Proven of the driver: here (Verus), the register file it leaves, write
/// by write; in Lean (`proofs/aeneas/lean/Sched/MpuHw.lean`), that each region
/// register pair then decodes to the view's region of that number.
pub fn mpu_load(view: &View) {
    drivers::mpu::mpu_load(&mut Mmio::new(), view);
    barrier();
}

/// MPU_CTRL = PRIVDEFENA | ENABLE: the Kernel runs on the background map,
/// Jobs only see their regions (B3.5.7).
pub fn mpu_enable_background() {
    drivers::mpu_enable_background(&mut Mmio::new());
    barrier();
}

// ------------------------------------------------------------------ DWT

pub fn dwt_enable() {
    drivers::dwt_enable(&mut Mmio::new());
}

/// DWT_CYCCNT (HW-13).
pub fn dwt_cyccnt() -> u32 {
    mmio_read(addr::DWT_CYCCNT)
}

// ------------------------------------------------------------- boot checks

/// R12.1: core revision, MPU region count, DWT presence, priority bits
/// (`expected_bits`: 3 on the nRF52840, ASM-03; a board declares what it
/// implements, and at least 3 are needed for the DD-02 map). Returns a
/// bit set of the failed checks (R12.2: the identifier of the failed check
/// is kept in the event log): bit 0 implementer, bit 1 part number, bit 2
/// MPU regions, bit 3 DWT, bit 4 priority bits, bit 8 CPUID variant and
/// revision (ASM-01), bit 9 PRIGROUP (ASM-03: the reset value, every
/// priority bit a preemption bit), bit 10 the high-frequency clock source
/// (ASM-05), bit 11 the instruction cache enabled (ASM-04), bit 12 the FPU
/// absent while a Task uses it; bits 5 to 7 and 13 are set by the caller
/// (`arch::cm4::entry::boot_core`): the `CONFIG` checksum of R12.3, the
/// interrupt-line count, a watchdog reset, the `LAYOUT` checksum. The clock and cache
/// checks read nRF52840 registers and are skipped on the QEMU board,
/// which has neither (TBR-23).
pub fn boot_checks(expect: &BootExpect) -> u32 {
    let cpuid = mmio_read(addr::CPUID);
    let mut failed = 0u32;
    if (cpuid >> 24) != 0x41 {
        failed |= 1 << 0;
    }
    if (cpuid >> 4) & 0xFFF != 0xC24 {
        failed |= 1 << 1;
    }
    if (mmio_read(addr::MPU_TYPE) >> 8) & 0xFF != 8 {
        failed |= 1 << 2;
    }
    // The DWT is readable only with DEMCR.TRCENA set (Armv7-M ARM C1.6.5);
    // `dwt_enable` sets it a step later, and a probe may have left it
    // either way (seen on the HIL_Rig, 2026-11-02: NOCYCCNT read as set
    // after a probe detach cleared TRCENA), so the check sets it first.
    let demcr = mmio_read(addr::DEMCR);
    mmio_write(addr::DEMCR, demcr | (1 << 24));
    if (mmio_read(addr::DWT_CTRL) >> 25) & 1 != 0 {
        failed |= 1 << 3;
    }
    let bits = priority_bits_implemented();
    if bits != expect.priority_bits || bits < 3 {
        failed |= 1 << 4;
    }
    if cpuid != expect.cpuid {
        failed |= 1 << 8;
    }
    if (mmio_read(addr::AIRCR) >> 8) & 0x7 != 0 {
        failed |= 1 << 9;
    }
    // HIL builds keep the debug port open across resets (feature
    // `debug-port`): the first write of the boot, before anything that can
    // reset the chip (the watchdog, a fault response).
    #[cfg(all(not(feature = "board-qemu-mps2"), feature = "debug-port"))]
    mmio_write(addr::NRF_APPROTECT_DISABLE, 0x5A);
    #[cfg(not(feature = "board-qemu-mps2"))]
    {
        // The crystal oscillator is the Kernel's to start (DD-05: the time
        // base and the CPU run from it); after reset the chip runs on the
        // RC oscillator, whose HFCLKSTAT.STATE already reads "running".
        // Started here, before the check that follows, and waited for on
        // EVENTS_HFCLKSTARTED (set once the crystal is the source) over a
        // bounded number of polls (the crystal settles in well under a
        // millisecond; PR-16). Seen on the DK on 2026-10-29: waiting on
        // STATE alone let the check run before the source switched.
        if mmio_read(addr::NRF_HFCLKSTAT) & 1 == 0 {
            mmio_write(addr::NRF_HFCLKSTARTED, 0);
            mmio_write(addr::NRF_HFCLKSTART, 1);
            let mut polls: u32 = 0;
            while polls < 1_000_000 && mmio_read(addr::NRF_HFCLKSTARTED) == 0 {
                polls += 1;
            }
        }
        let hf = mmio_read(addr::NRF_HFCLKSTAT);
        let running = (hf >> 16) & 1 == 1;
        let xtal = hf & 1 == 1;
        if !running || xtal != expect.hfclk_xtal {
            failed |= 1 << 10;
        }
        if mmio_read(addr::NRF_ICACHECNF) & 1 != 0 {
            failed |= 1 << 11;
        }
        // DD-08: PPI is Kernel-owned and `boot_core` cleared every channel
        // before these checks; a channel still enabled is a failed check.
        if mmio_read(addr::NRF_PPI_CHEN) != 0 {
            failed |= 1 << 14;
        }
    }
    if expect.fpu_needed && mmio_read(addr::MVFR0) == 0 {
        failed |= 1 << 12;
    }
    // R12.1 (2026-12-03): the context-preservation settings of R11.2, read
    // back after `boot_core` wrote them (its first action): automatic state
    // preservation on (ASPEN, bit 31), lazy stacking off (LSPEN, bit 30;
    // DD-04, erratum 776924). Until this date nothing read them.
    // The boot-check suite's case for this check (2026-12-04): lazy
    // stacking switched on after `boot_core` wrote the settings, as a
    // write the boot did not make would leave it.
    #[cfg(feature = "boot-mutation")]
    if super::boot_mutation() == crate::arch::cm4::MUT_FPCCR {
        mmio_write(addr::FPCCR, mmio_read(addr::FPCCR) | (1 << 30));
    }
    if expect.fpu_needed && (mmio_read(addr::FPCCR) >> 30) != 0b10 {
        failed |= 1 << 17;
    }
    failed
}

/// Boot information for the event log (R12.2 context, ORQ-30, ORQ-31):
/// bit 0 a debugger is attached (DHCSR.C_DEBUGEN), bit 1 the reset was a
/// watchdog reset (nRF52840 RESETREAS.DOG, cleared here so that the next
/// reset reports its own reason). The QEMU board has no RESETREAS.
pub fn boot_info() -> u32 {
    let mut info = 0u32;
    if mmio_read(addr::DHCSR) & 1 != 0 {
        info |= BOOT_INFO_DEBUGGER;
    }
    #[cfg(not(feature = "board-qemu-mps2"))]
    {
        // nRF52840 anomaly 136 (task 3.4): after a pin reset, bits other
        // than RESETPIN may be set too; they are then ignored, and the
        // register is cleared in every case so that the next reset reports
        // its own reason.
        let reasons = mmio_read(addr::NRF_RESETREAS);
        if reasons & 1 == 0 && reasons & (1 << 1) != 0 {
            info |= BOOT_INFO_WATCHDOG_RESET;
        }
        // RESETREAS.LOCKUP (bit 3; 2026-12-03): the core locked up, which
        // is what an overflow of the Kernel's main stack ends in (R16.5:
        // the stack is at the bottom of RAM, the first access below it
        // faults, and no handler can be entered on that stack).
        if reasons & 1 == 0 && reasons & (1 << 3) != 0 {
            info |= BOOT_INFO_LOCKUP_RESET;
        }
        if reasons != 0 {
            mmio_write(addr::NRF_RESETREAS, reasons);
        }
    }
    info
}

pub const BOOT_INFO_DEBUGGER: u32 = 1;
pub const BOOT_INFO_WATCHDOG_RESET: u32 = 2;
pub const BOOT_INFO_LOCKUP_RESET: u32 = 4;

// -------------------------------------------------------------- watchdog

/// nRF52840 WDT register offsets (PS 6.36).
pub mod wdt {
    pub const TASKS_START: u32 = 0x000;
    pub const CRV: u32 = 0x504;
    pub const RREN: u32 = 0x508;
    pub const CONFIG: u32 = 0x50C;
    /// RUNSTATUS (bit 0: the watchdog is running).
    pub const RUNSTATUS: u32 = 0x400;
    pub const RR0: u32 = 0x600;
    /// The reload request value.
    pub const RELOAD: u32 = 0x6E52_4635;
    /// CONFIG: keep running in sleep (bit 0), pause while halted by a
    /// debugger (bit 3 clear).
    pub const CONFIG_VALUE: u32 = 1;
}

/// Starts the Kernel-owned watchdog (ORQ-31) with `reload` ticks of its
/// 32.768 kHz clock, one reload register. Once started it runs until
/// reset; `watchdog_feed` from the time-base handler keeps it quiet, so a
/// Kernel hang that stops the handler resets the Target. The QEMU board
/// has no WDT: the writes go to unmapped peripheral space and are
/// ignored (TBR-23).
pub fn watchdog_start(reload: u32) {
    let w = addr::NRF_WDT;
    mmio_write(w + wdt::CRV, reload);
    mmio_write(w + wdt::RREN, 1);
    mmio_write(w + wdt::CONFIG, wdt::CONFIG_VALUE);
    mmio_write(w + wdt::TASKS_START, 1);
}

/// Feeds the watchdog (reload request on RR[0]).
pub fn watchdog_feed() {
    mmio_write(addr::NRF_WDT + wdt::RR0, wdt::RELOAD);
}

// ------------------------------------------------------------- EasyDMA (DD-08)

/// Writes an EasyDMA pointer register and, when `cnt_reg` is non-zero, the
/// count register (R17.1; the caller, `dma_request_core`, has validated the
/// buffer). The register addresses come from Generated_Config's DMA table;
/// an address outside the peripheral region is refused here as defence in
/// depth (UJ-002: every address written satisfies `kernel_access_ok`;
/// `plausible` was the guard before 2026-11-06, which admitted a word of
/// the PPB, where no EasyDMA register is).
pub fn dma_program(ptr_reg: u32, ptr: u32, cnt_reg: u32, len: u32) {
    if addr::peripheral(ptr_reg) {
        mmio_write(ptr_reg, ptr);
    }
    if cnt_reg != 0 && addr::peripheral(cnt_reg) {
        mmio_write(cnt_reg, len);
    }
}

/// The Δ_stamp probe of HIL builds (Table 13-1; 2026-11-06): PPI channel
/// 15 routes GPIOTE's IN[0] event (the stimulus edge that releases
/// `pulse`) to TIMER0's CAPTURE[3] task, so that the time base latches
/// the edge's instant in hardware; the intake handler reads CC[3] and
/// records the lag to its own timestamp. Kernel-owned PPI and TIMER0 (DD-08,
/// DD-05); the channel is set after the boot's clearing of every channel.
///
/// Audit of 2026-12-20 (low): the probe takes channel 15 only when the
/// configuration left it free. The boot writes the declared channels
/// before this runs (`ppi_boot`, channels 0 to n - 1, each enabled); a
/// configuration that declares sixteen or more has channel 15 enabled
/// here, and the probe then writes nothing, so that a HIL build routes
/// what the Flight_Build routes (no stamp is latched in such a build:
/// CC[3] stays 0). Until 2026-12-22 the declared channel was overwritten.
/// CHENSET reads as the enabled channels (nRF52840 PS 6.16).
#[cfg(all(feature = "trace-ram", not(feature = "board-qemu-mps2")))]
pub fn stamp_probe_init() {
    const PPI: u32 = 0x4001_F000;
    const CHENSET: u32 = 0x504;
    const CH15_EEP: u32 = 0x510 + 15 * 8;
    const CH15_TEP: u32 = 0x514 + 15 * 8;
    const GPIOTE_EVENTS_IN0: u32 = 0x4000_6100;
    const TIMER0_TASKS_CAPTURE3: u32 = 0x04C;
    if mmio_read(PPI + CHENSET) & (1 << 15) != 0 {
        return;
    }
    mmio_write(PPI + CH15_EEP, GPIOTE_EVENTS_IN0);
    mmio_write(PPI + CH15_TEP, addr::NRF_TIMER0 + TIMER0_TASKS_CAPTURE3);
    mmio_write(PPI + CHENSET, 1 << 15);
}

/// The time-base instant the probe latched at the last stimulus edge
/// (TIMER0 CC[3]; 0 before any edge).
#[cfg(all(feature = "trace-ram", not(feature = "board-qemu-mps2")))]
pub fn stamp_capture() -> u32 {
    mmio_read(addr::NRF_TIMER0 + 0x54C)
}

#[cfg(all(feature = "trace-ram", feature = "board-qemu-mps2"))]
pub fn stamp_probe_init() {}

#[cfg(all(feature = "trace-ram", feature = "board-qemu-mps2"))]
pub fn stamp_capture() -> u32 {
    0
}

/// The stack pointers, for the UsageFault diagnostic of HIL builds (the
/// INVPC finding of 2026-11-06, Verification_Plan section 13).
#[cfg(feature = "trace-ram")]
pub fn stack_pointers() -> (u32, u32) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        let (psp, msp): (u32, u32);
        // SAFETY (UJ-069): two register reads with no side effect.
        unsafe { core::arch::asm!("mrs {0}, psp", "mrs {1}, msp", out(reg) psp, out(reg) msp, options(nomem, nostack, preserves_flags)) };
        (psp, msp)
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        (0, 0)
    }
}

/// Triggers a stop task (R17.6).
pub fn dma_stop(reg: u32) {
    if addr::peripheral(reg) {
        mmio_write(reg, 1);
    }
}

/// The Kernel-mediated write of one register of an EasyDMA-capable
/// peripheral (DD-08; `dma_write_core` has validated the register and the
/// caller's ownership, task 19.2); an address outside the peripheral
/// region is refused here as for `dma_program`.
pub fn dma_write(reg: u32, value: u32) {
    if addr::peripheral(reg) {
        mmio_write(reg, value);
    }
}

/// Clears a list-mode register (DD-08: list mode forbidden).
pub fn dma_list_off(reg: u32) {
    if addr::peripheral(reg) {
        mmio_write(reg, 0);
    }
}

/// Disables every PPI channel (DD-08: PPI is Kernel-owned; no Partition
/// routes events). The QEMU board has no PPI.
pub fn ppi_disable_all() {
    #[cfg(not(feature = "board-qemu-mps2"))]
    mmio_write(addr::NRF_PPI_CHENCLR, 0xFFFF_FFFF);
}

/// The declared PPI channels (docs/pacemaker PM33.3, PM33.4): the verified
/// `ppi::ppi_boot` on the memory-mapped registers. Called once, by the
/// boot shell.
#[cfg(not(feature = "board-qemu-mps2"))]
pub fn ppi_boot(table: &[[u32; 3]], tables_sum: u32, recorded: u32) -> bool {
    crate::arch::cm4::ppi::ppi_boot(&mut Mmio::new(), table, tables_sum, recorded)
}

/// The QEMU board has no PPI: a configuration with channels does not boot
/// (the Generator declares none for this Target).
#[cfg(feature = "board-qemu-mps2")]
pub fn ppi_boot(table: &[[u32; 3]], _tables_sum: u32, _recorded: u32) -> bool {
    table.is_empty()
}

// ------------------------------------------- Partition peripheral access

/// A Partition's read of one of its peripheral registers (through the
/// `rsk` API). Inlined into the Partition's code, so it executes from the
/// Partition's region under its MPU view: an address outside the
/// Partition's windows is a MemManage fault of that Partition (R16.4),
/// which is the isolation argument.
#[inline(always)]
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn peripheral_read(a: u32) -> u32 {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-036): a volatile word read of an address the MPU view
        // of the executing Partition either permits (an owned peripheral
        // window, strongly-ordered device memory) or faults on; the fault is
        // attributed to the Partition (R14.3). No Rust memory is involved.
        unsafe { core::ptr::read_volatile(a as usize as *const u32) }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::partition_read(a)
    }
}

/// A Partition's write of one of its peripheral registers (see `peripheral_read`).
#[inline(always)]
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn peripheral_write(a: u32, v: u32) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        // SAFETY (UJ-037): as UJ-036, for a volatile word write; EasyDMA
        // peripherals' windows are read-only, so their pointer registers
        // cannot be reached this way (DD-08).
        unsafe { core::ptr::write_volatile(a as usize as *mut u32, v) }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::partition_write(a, v)
    }
}

/// The number of implemented NVIC priority bits, by writing 0xFF to an
/// IPR entry and reading back (ASM-03).
pub fn priority_bits_implemented() -> u8 {
    let saved = mmio_read(addr::NVIC_IPR);
    mmio_write(addr::NVIC_IPR, saved | 0xFF);
    let v = mmio_read(addr::NVIC_IPR) & 0xFF;
    mmio_write(addr::NVIC_IPR, saved);
    (v as u8).count_ones() as u8
}

// -------------------------------------------------------------- time base

#[cfg(feature = "board-qemu-mps2")]
mod timebase {
    //! CMSDK APB timers of the QEMU mps2-an386: TIMER0 free-running for
    //! `now`, TIMER1 one-shot with interrupt for the compare (both
    //! down-counters at 25 MHz; CTRL bit0 enable, bit3 IRQ enable).
    use super::{addr, mmio_read, mmio_write};
    pub const CTRL: u32 = 0x0;
    pub const VALUE: u32 = 0x4;
    pub const RELOAD: u32 = 0x8;
    pub const INTCLEAR: u32 = 0xC;

    pub fn init() {
        mmio_write(addr::CMSDK_TIMER0 + CTRL, 0);
        mmio_write(addr::CMSDK_TIMER0 + RELOAD, 0xFFFF_FFFF);
        mmio_write(addr::CMSDK_TIMER0 + VALUE, 0xFFFF_FFFF);
        mmio_write(addr::CMSDK_TIMER0 + CTRL, 1);
        mmio_write(addr::CMSDK_TIMER1 + CTRL, 0);
    }

    /// Elapsed ticks since init, extended to 64 bits by counting wraps.
    pub fn now() -> u64 {
        let low = 0xFFFF_FFFFu32.wrapping_sub(mmio_read(addr::CMSDK_TIMER0 + VALUE));
        super::super::extend(low)
    }

    pub fn arm(at: u64) {
        let n = now();
        let distance = at.saturating_sub(n).clamp(2, 0xFFFF_FFFE) as u32;
        mmio_write(addr::CMSDK_TIMER1 + CTRL, 0);
        mmio_write(addr::CMSDK_TIMER1 + RELOAD, distance);
        mmio_write(addr::CMSDK_TIMER1 + VALUE, distance);
        mmio_write(addr::CMSDK_TIMER1 + CTRL, 0b1001);
    }

    pub fn ack() {
        mmio_write(addr::CMSDK_TIMER1 + INTCLEAR, 1);
        mmio_write(addr::CMSDK_TIMER1 + CTRL, 0);
    }

    /// TIMER1's interrupt line (mps2-an386 IRQ 9).
    const TIMER1_VECTOR: u16 = 16 + 9;

    /// Cancels the one-shot that is running or has fired (2026-11-15: the
    /// Budget event it was armed for is disarmed, Verification_Plan 7.3):
    /// the timer is stopped, its interrupt cleared at the timer and in the
    /// NVIC.
    pub fn cancel() {
        ack();
        super::nvic_clear_pending(TIMER1_VECTOR);
    }

    /// `cancel`, then the one-shot for `at`; an instant already reached
    /// fires after the least distance.
    pub fn rearm(at: u64) {
        cancel();
        arm(at);
    }
}

#[cfg(not(feature = "board-qemu-mps2"))]
mod timebase {
    //! nRF52840 TIMER0 (PS 6.30): 32-bit mode at 16 MHz (prescaler 0),
    //! CC[0] for the compare event, CAPTURE[1]/CC[1] to read the counter.
    use super::{addr, mmio_write, Clock, Mmio};
    use crate::arch::cm4::drivers::timer0;
    const TASKS_START: u32 = 0x000;
    const TASKS_STOP: u32 = 0x004;
    const TASKS_CLEAR: u32 = 0x00C;
    const INTENCLR: u32 = 0x308;
    const MODE: u32 = 0x504;
    const BITMODE: u32 = 0x508;
    const PRESCALER: u32 = 0x510;

    pub fn init() {
        let t = addr::NRF_TIMER0;
        mmio_write(t + TASKS_STOP, 1);
        mmio_write(t + MODE, 0);
        mmio_write(t + BITMODE, 3);
        mmio_write(t + PRESCALER, 0);
        mmio_write(t + INTENCLR, 0xFFFF_FFFF);
        mmio_write(t + TASKS_CLEAR, 1);
        mmio_write(t + TASKS_START, 1);
    }

    pub fn now() -> u64 {
        timer0::now(&mut Mmio::new(), &mut Clock::new())
    }

    /// `timer0::arm`; on the rig the capture after the write is recorded
    /// (the distance the hardware is left with, HW-12, ASM-19).
    pub fn arm(at: u64) {
        let post = timer0::arm(&mut Mmio::new(), &mut Clock::new(), at);
        #[cfg(feature = "trace-ram")]
        super::super::stats_arm(at, post);
        let _ = post;
    }

    pub fn ack() {
        timer0::ack(&mut Mmio::new())
    }

    pub fn cancel() {
        timer0::cancel(&mut Mmio::new())
    }

    /// `timer0::rearm`, recorded on the rig as `arm`.
    pub fn rearm(at: u64) {
        let post = timer0::rearm(&mut Mmio::new(), &mut Clock::new(), at);
        #[cfg(feature = "trace-ram")]
        super::super::stats_arm(at, post);
        let _ = post;
    }
}

pub fn timebase_init() {
    timebase::init();
    #[cfg(feature = "trace-pins")]
    trace_pins::init();
}

/// CPU cycles per time-base tick (the Target table: 64 MHz over 16 MHz on
/// the nRF52840; the QEMU board's 25 MHz timer runs at the CPU clock): the
/// proof core's value for the Target (one definition since 2026-11-30).
pub const CYCLES_PER_TICK: u32 = crate::logic::kernel::CYCLES_PER_TICK as u32;

/// Trace pins (feature `trace-pins`, HIL builds on the nRF52840-DK only):
/// the executing Task's index on P1.11 to P1.13 (7 = none), and P1.14
/// high while a Kernel handler runs; the HIL_Rig's analyzer reads them on
/// D1 to D4 (`hil-rig.toml`). Two register writes per transition.
#[cfg(feature = "trace-pins")]
pub mod trace_pins {
    use super::{mmio_read, mmio_write};
    const P1: u32 = 0x5000_0300;
    const OUTSET: u32 = P1 + 0x508;
    const OUTCLR: u32 = P1 + 0x50C;
    const PIN_CNF: u32 = P1 + 0x700;
    const ID_SHIFT: u32 = 11;
    const ID_MASK: u32 = 0b111 << ID_SHIFT;
    const KERNEL: u32 = 1 << 14;

    pub fn init() {
        #[cfg(not(feature = "board-qemu-mps2"))]
        {
            let mut p = 11;
            while p <= 14 {
                mmio_write(PIN_CNF + 4 * p, 0b11);
                p += 1;
            }
            mmio_write(OUTSET, ID_MASK);
            mmio_write(OUTCLR, KERNEL);
        }
    }

    /// A Kernel handler runs.
    pub fn kernel_enter() {
        #[cfg(not(feature = "board-qemu-mps2"))]
        mmio_write(OUTSET, KERNEL);
    }

    /// The handler returns to `task` (`None`: the idle activity).
    pub fn running(task: Option<u8>) {
        #[cfg(not(feature = "board-qemu-mps2"))]
        {
            let id = match task {
                Some(t) if t < 7 => t as u32,
                _ => 7,
            };
            let bits = id << ID_SHIFT;
            mmio_write(OUTCLR, (ID_MASK & !bits) | KERNEL);
            if bits != 0 {
                mmio_write(OUTSET, bits);
            }
        }
        #[cfg(feature = "board-qemu-mps2")]
        let _ = task;
    }

    #[allow(dead_code)]
    fn _unused() -> u32 {
        mmio_read(OUTSET)
    }
}

pub fn timebase_now() -> u64 {
    timebase::now()
}

pub fn timebase_arm(at: u64) {
    timebase::arm(at);
}

pub fn timebase_ack() {
    timebase::ack();
}

pub fn timebase_rearm(at: u64) {
    timebase::rearm(at);
}

pub fn timebase_cancel() {
    timebase::cancel();
}

// ---------------------------------------------------------- semihosting

/// Semihosting SYS_WRITE0 (QEMU `-semihosting`, HIL probe console).
/// Inlined so that unprivileged callers execute it from their own region.
#[inline(always)]
#[cfg_attr(feature = "coverage", coverage(off))]
pub fn semihosting_write(s: &[u8]) {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        let mut buf = [0u8; 128];
        let n = s.len().min(127);
        buf[..n].copy_from_slice(&s[..n]);
        buf[n] = 0;
        // SAFETY (UJ-016): `bkpt 0xAB` is the semihosting call; r1 points
        // at a NUL-terminated buffer that outlives the call.
        unsafe {
            core::arch::asm!("bkpt #0xAB", inout("r0") 0x04u32 => _, in("r1") buf.as_ptr(), options(nostack, preserves_flags))
        }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::console(s);
    }
}

/// Whether a debugger is attached (DHCSR.C_DEBUGEN, ORQ-30), for
/// privileged callers (the PPB is privileged-only). On the QEMU board the
/// bit stays clear while semihosting works regardless, so there the
/// answer is always "yes". A board without a debugger must not execute a
/// semihosting breakpoint: it escalates to HardFault, and the watchdog
/// reset that follows would run the Application again every operating
/// duration (seen on the HIL_Rig, 2026-11-01: the target restarted every
/// 200 ms after probe-rs detached, and the next attach found the
/// watchdog-reset boot check failed, as ORQ-31 specifies).
pub fn debugger_attached() -> bool {
    #[cfg(feature = "board-qemu-mps2")]
    {
        true
    }
    #[cfg(not(feature = "board-qemu-mps2"))]
    {
        mmio_read(addr::DHCSR) & 1 != 0
    }
}

/// Semihosting SYS_EXIT_EXTENDED: ends the QEMU run with `code`. On a
/// board the probe resumes the core afterwards; the loop that follows then
/// keeps the Kernel-owned watchdog fed, so the reported safe state is a
/// stable state and not a reset every half second that the next boot would
/// log as a watchdog reset (seen on the DK, 2026-10-29). A hung Kernel
/// never reaches this loop, which is what the watchdog is for (ORQ-31).
/// Without a debugger the breakpoint is skipped (see `debugger_attached`)
/// and the loop is entered directly.
pub fn semihosting_exit(code: u32) -> ! {
    #[cfg(all(target_arch = "arm", target_os = "none"))]
    {
        if debugger_attached() {
            let block: [u32; 2] = [0x20026, code];
            // SAFETY (UJ-017): as UJ-016; the call returns only when a debugger
            // resumes the core, into the loop below.
            unsafe {
                core::arch::asm!("bkpt #0xAB", inout("r0") 0x20u32 => _, in("r1") block.as_ptr(), options(nostack, preserves_flags));
            }
        }
        loop {
            safe_state_idle();
        }
    }
    #[cfg(not(all(target_arch = "arm", target_os = "none")))]
    {
        super::sim::exit(code)
    }
}
