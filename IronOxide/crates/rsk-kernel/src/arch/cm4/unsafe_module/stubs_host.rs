//! Host doubles of the assembly entry points, so that the `rsk` API and the
//! arch logic compile and test on the host (no Flight_Build compiles this).

use super::sim;

pub fn job_end_trampoline() {}

pub fn svc_lock(r: u8) -> bool {
    sim::write(0xFFFF_FFF0, r as u32);
    true
}

pub fn svc_unlock(r: u8) -> bool {
    sim::write(0xFFFF_FFF4, r as u32);
    true
}

pub fn svc_now() -> u64 {
    0
}

pub fn svc_raise(signal: u8) -> bool {
    sim::write(0xFFFF_FFE8, signal as u32);
    true
}

// Recorded through the Partition-side double: these two cells are no
// register of the Kernel's, and `sim::write` has asserted UJ-002's
// precondition since 2026-11-06, so a host test that made a request
// failed there (found 2026-11-16 by the first one that did).
pub fn svc_dma(i: u8, ptr: u32, len: u32) -> bool {
    sim::partition_write(0xFFFF_FFF8, i as u32);
    sim::partition_write(0xFFFF_FFFC, ptr.wrapping_add(len));
    true
}

pub fn svc_dma_disarm(i: u8) -> bool {
    let _ = i;
    true
}

/// The register-write double applies the write when this cell is not 0
/// (2026-12-04, KS-10; R17.5): a harness sets it and names the window of
/// the channel's peripheral in `DMA_WINDOW`.
pub const DMA_APPLY: u32 = 0xFFFF_FFC0;
/// The window the double takes as the channel's peripheral's.
pub const DMA_WINDOW: u32 = 0xFFFF_FFC4;
/// One reaction of the peripheral, for a harness to state: after a write
/// of a value that is not 0 to the register at offset `DMA_REACT_ON`, the
/// register at offset `DMA_REACT_TO` is set to `DMA_REACT_VALUE` when
/// that is not 0, and left as it is otherwise (a STOP task and the STOPPED
/// event that follows it, or does not; the peripheral clears no event).
pub const DMA_REACT_ON: u32 = 0xFFFF_FFC8;
pub const DMA_REACT_TO: u32 = 0xFFFF_FFCC;
pub const DMA_REACT_VALUE: u32 = 0xFFFF_FFD0;

pub fn svc_dma_write(i: u8, offset: u32, value: u32) -> bool {
    sim::partition_write(0xFFFF_FFF8, 0x8000_0000 | i as u32);
    sim::partition_write(0xFFFF_FFFC, offset.wrapping_add(value));
    // What the Kernel's service does for a channel of the Partition: the
    // register is written. Until 2026-12-04 the double recorded its
    // arguments only, so a clear of an event had no effect in a harness
    // and a reading from before the clear was as good as one after it.
    if sim::partition_read(DMA_APPLY) != 0 {
        let window = sim::partition_read(DMA_WINDOW);
        sim::partition_write(window.wrapping_add(offset), value);
        // The peripheral sets an event and never clears one: a value of 0
        // leaves the register as it is (an event from before stays set
        // unless the Partition cleared it).
        let reaction = sim::partition_read(DMA_REACT_VALUE);
        if value != 0 && reaction != 0 && offset == sim::partition_read(DMA_REACT_ON) {
            sim::partition_write(window.wrapping_add(sim::partition_read(DMA_REACT_TO)), reaction);
        }
    }
    true
}

/// The host doubles of the Endpoint services (task 21.2): a send is always
/// taken, a receive always finds the channel empty.
pub fn svc_send(arg: u32, ptr: u32, len: u32) -> u32 {
    sim::write(0xFFFF_FFF0, arg);
    sim::write(0xFFFF_FFF4, ptr.wrapping_add(len));
    0
}

pub fn svc_recv(arg: u32, _ptr: u32, _len: u32) -> u32 {
    sim::write(0xFFFF_FFF0, arg);
    1
}

pub fn svc_violation(arg: u32) {
    sim::write(0xFFFF_FFF0, 10 | (arg << 8));
}

pub fn svc_panic() {}
