//! The simulated register file (R45.4; task 6.1): the Kani stubs and the
//! host-test doubles for the memory-mapped registers and the core
//! registers that `hw` accesses. Each simulated register behaves as the
//! Hardware_Model step says; `docs/kani_stubs.toml` lists them, and the HIL
//! differential tests of R49.3 validate each against the Target.
//!
//! The file is a fixed table of (address, value) cells, single threaded
//! (host tests and Kani run sequentially), with the last frame written by
//! `build_frame` and the console output of semihosting recorded for
//! assertions.

use core::cell::Cell;

const SLOTS: usize = 96;

struct Store {
    addrs: [Cell<u32>; SLOTS],
    values: [Cell<u32>; SLOTS],
    used: Cell<usize>,
    basepri: Cell<u8>,
    primask: Cell<bool>,
    frame_sp: Cell<u32>,
    frame: [Cell<u32>; 8],
    writes: Cell<u32>,
    exited: Cell<Option<u32>>,
    /// KS-11: the NVIC's enable and pending state per word of lines, as the
    /// set and clear registers leave it (write one to set, write one to
    /// clear; HW-05), and the time base's interrupt enable (INTENSET and
    /// INTENCLR of the nRF52840's TIMER0, PS 6.30).
    enabled: [Cell<u32>; NVIC_WORDS],
    pending: [Cell<u32>; NVIC_WORDS],
    timer_inten: Cell<u32>,
}

/// The words of NVIC lines the state covers (`hw::addr::NVIC_LINES` = 496).
pub const NVIC_WORDS: usize = 16;

// SAFETY (UJ-040): the simulated register file exists only in host and
// Kani builds, which are single threaded; no Flight_Build compiles it.
unsafe impl Sync for Store {}

const C: Cell<u32> = Cell::new(0);

static STORE: Store = Store {
    addrs: [C; SLOTS],
    values: [C; SLOTS],
    used: Cell::new(0),
    basepri: Cell::new(0),
    primask: Cell::new(false),
    frame_sp: Cell::new(0),
    frame: [C; 8],
    writes: Cell::new(0),
    exited: Cell::new(None),
    enabled: [C; NVIC_WORDS],
    pending: [C; NVIC_WORDS],
    timer_inten: Cell::new(0),
};

/// The word of NVIC lines a set or clear register at `a` addresses, when
/// `a` is one of the `NVIC_WORDS` registers from `base`.
fn nvic_word(a: u32, base: u32) -> Option<usize> {
    if a >= base && a < base + 4 * NVIC_WORDS as u32 && (a - base) % 4 == 0 {
        Some(((a - base) / 4) as usize)
    } else {
        None
    }
}

/// KS-11: the effect of a register write on the state the set and clear
/// registers stand for. The cells of KS-01 keep the last value written to
/// each register as before; this is what the hardware keeps.
fn track(a: u32, v: u32) {
    use super::hw::addr;
    if let Some(w) = nvic_word(a, addr::NVIC_ISER) {
        STORE.enabled[w].set(STORE.enabled[w].get() | v);
    } else if let Some(w) = nvic_word(a, addr::NVIC_ICER) {
        STORE.enabled[w].set(STORE.enabled[w].get() & !v);
    } else if let Some(w) = nvic_word(a, addr::NVIC_ISPR) {
        STORE.pending[w].set(STORE.pending[w].get() | v);
    } else if let Some(w) = nvic_word(a, addr::NVIC_ICPR) {
        STORE.pending[w].set(STORE.pending[w].get() & !v);
    } else if a == addr::NRF_TIMER0 + 0x304 {
        STORE.timer_inten.set(STORE.timer_inten.get() | v);
    } else if a == addr::NRF_TIMER0 + 0x308 {
        STORE.timer_inten.set(STORE.timer_inten.get() & !v);
    }
}

/// The enabled and the pending lines of word `w` (KS-11).
pub fn nvic_enabled(w: usize) -> u32 {
    STORE.enabled[w].get()
}

pub fn nvic_pending(w: usize) -> u32 {
    STORE.pending[w].get()
}

/// The time base's enabled interrupts (KS-11).
pub fn timer_inten() -> u32 {
    STORE.timer_inten.get()
}

/// Sets the state of KS-11 (a harness starts from any state).
pub fn seed_nvic(w: usize, enabled: u32, pending: u32) {
    STORE.enabled[w].set(enabled);
    STORE.pending[w].set(pending);
}

pub fn seed_timer_inten(v: u32) {
    STORE.timer_inten.set(v);
}

/// KS-12: sets the fault status as the processor does when it raises a
/// fault (a harness starts from any status; a write through `write` can
/// only clear bits of it).
pub fn seed_cfsr(v: u32) {
    let a = super::hw::addr::CFSR;
    match slot(a) {
        Some(i) => STORE.values[i].set(v),
        None => {
            let n = STORE.used.get();
            if n < SLOTS {
                STORE.addrs[n].set(a);
                STORE.values[n].set(v);
                STORE.used.set(n + 1);
            }
        }
    }
}

fn slot(a: u32) -> Option<usize> {
    let n = STORE.used.get();
    let mut i = 0;
    while i < n {
        if STORE.addrs[i].get() == a {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Resets every simulated register (host tests).
pub fn reset() {
    STORE.used.set(0);
    STORE.basepri.set(0);
    STORE.primask.set(false);
    STORE.frame_sp.set(0);
    STORE.writes.set(0);
    STORE.exited.set(None);
    let mut w = 0;
    while w < NVIC_WORDS {
        STORE.enabled[w].set(0);
        STORE.pending[w].set(0);
        w += 1;
    }
    STORE.timer_inten.set(0);
    // A plausible nRF52840 identity for the boot checks.
    write(super::hw::addr::CPUID, 0x410F_C241);
    write(super::hw::addr::MPU_TYPE, 8 << 8);
    write(super::hw::addr::DWT_CTRL, 0);
}

/// The host has no Partition image to zero (R14.5); the action is recorded
/// as a write so that tests see the Kernel acted.
pub fn partition_reinit(p: u8) {
    let _ = p;
    STORE.writes.set(STORE.writes.get().wrapping_add(1));
}

/// KS-01: the stub asserts the precondition of UJ-001 on every read, so a
/// harness that reaches an address the Kernel may not access fails.
///
/// Audit of 2026-12-20 (low): a set or clear register of the NVIC reads
/// as the state of KS-11 its writes act on (Armv7-M B3.4.4, B3.4.5: the
/// enabled lines for ISER and ICER, the pending lines for ISPR and ICPR).
/// Until 2026-12-22 it read as the last word written to that one address,
/// so a line pended before another of its word read as not pending and a
/// `ClearPending` was never seen (`drivers::nvic_is_pending`).
pub fn read(a: u32) -> u32 {
    use super::hw::addr;
    assert!(addr::kernel_access_ok(a), "mmio_read of an address outside the Kernel's registers (UJ-001)");
    if let Some(w) = nvic_word(a, addr::NVIC_ISER).or(nvic_word(a, addr::NVIC_ICER)) {
        return STORE.enabled[w].get();
    }
    if let Some(w) = nvic_word(a, addr::NVIC_ISPR).or(nvic_word(a, addr::NVIC_ICPR)) {
        return STORE.pending[w].get();
    }
    match slot(a) {
        Some(i) => STORE.values[i].get(),
        None => 0,
    }
}

/// A Partition's accesses (`hw::peripheral_read`, UJ-036): the MPU view,
/// not UJ-001's precondition, is their guard, so the stub asserts nothing.
pub fn partition_read(a: u32) -> u32 {
    match slot(a) {
        Some(i) => STORE.values[i].get(),
        None => 0,
    }
}

/// See `partition_read` (UJ-037).
pub fn partition_write(a: u32, v: u32) {
    STORE.writes.set(STORE.writes.get().wrapping_add(1));
    match slot(a) {
        Some(i) => STORE.values[i].set(v),
        None => {
            let n = STORE.used.get();
            if n < SLOTS {
                STORE.addrs[n].set(a);
                STORE.values[n].set(v);
                STORE.used.set(n + 1);
            }
        }
    }
}

/// The Endpoint copy's RAM words (UJ-056, task 21.2): the stub asserts
/// the SRAM-range precondition on every access and keeps the words.
pub fn ram_read(a: u32) -> u32 {
    assert!(super::hw::addr::ram_word(a), "a RAM word access outside the SRAM (UJ-056)");
    match slot(a) {
        Some(i) => STORE.values[i].get(),
        None => 0,
    }
}

pub fn ram_write(a: u32, v: u32) {
    assert!(super::hw::addr::ram_word(a), "a RAM word access outside the SRAM (UJ-056)");
    STORE.writes.set(STORE.writes.get().wrapping_add(1));
    match slot(a) {
        Some(i) => STORE.values[i].set(v),
        None => {
            let n = STORE.used.get();
            if n < SLOTS {
                STORE.addrs[n].set(a);
                STORE.values[n].set(v);
                STORE.used.set(n + 1);
            }
        }
    }
}

/// KS-01: asserts the precondition of UJ-002 (see `read`).
pub fn write(a: u32, v: u32) {
    assert!(super::hw::addr::kernel_access_ok(a), "mmio_write of an address outside the Kernel's registers (UJ-002)");
    STORE.writes.set(STORE.writes.get().wrapping_add(1));
    track(a, v);
    // KS-12: the Configurable Fault Status Register clears the bits written
    // and keeps the others (write one to clear; Armv7-M B3.2.15).
    let v = if a == super::hw::addr::CFSR { read(a) & !v } else { v };
    match slot(a) {
        Some(i) => STORE.values[i].set(v),
        None => {
            let n = STORE.used.get();
            if n < SLOTS {
                STORE.addrs[n].set(a);
                STORE.values[n].set(v);
                STORE.used.set(n + 1);
            }
        }
    }
    // NVIC_IPR read-back models 3 implemented bits (ASM-03).
    if a == super::hw::addr::NVIC_IPR {
        if let Some(i) = slot(a) {
            STORE.values[i].set(v & 0xE0E0_E0E0);
        }
    }
}

/// KS-01: asserts the precondition of UJ-009 (a byte of NVIC_IPR).
pub fn write_u8(a: u32, v: u8) {
    assert!(super::hw::addr::kernel_byte_access_ok(a), "mmio_write_u8 of an address outside NVIC_IPR (UJ-009)");
    let word = a & !3;
    let shift = (a & 3) * 8;
    let old = read(word);
    write(word, (old & !(0xFF << shift)) | ((v as u32) << shift));
}

pub fn set_basepri(v: u8) {
    STORE.basepri.set(v);
}

pub fn basepri() -> u8 {
    STORE.basepri.get()
}

pub fn set_primask(on: bool) {
    STORE.primask.set(on);
}

pub fn primask() -> bool {
    STORE.primask.get()
}

pub fn record_frame(sp: u32, words: [u32; 8]) {
    STORE.frame_sp.set(sp);
    let mut i = 0;
    while i < 8 {
        STORE.frame[i].set(words[i]);
        i += 1;
    }
}

pub fn last_frame() -> (u32, [u32; 8]) {
    let mut words = [0u32; 8];
    let mut i = 0;
    while i < 8 {
        words[i] = STORE.frame[i].get();
        i += 1;
    }
    (STORE.frame_sp.get(), words)
}

/// The simulated SVC instruction before `pc`: the low byte of the address
/// (host tests place the SVC number there).
pub fn svc_number_at(pc: u32) -> u8 {
    (pc & 0xFF) as u8
}

pub fn console(_s: &[u8]) {}

pub fn exit(code: u32) -> ! {
    STORE.exited.set(Some(code));
    #[cfg(test)]
    {
        panic!("semihosting exit {code}");
    }
    #[cfg(not(test))]
    {
        loop {}
    }
}

pub fn write_count() -> u32 {
    STORE.writes.get()
}
