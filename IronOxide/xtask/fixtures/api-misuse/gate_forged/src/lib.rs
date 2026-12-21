//! R41.3, A-P8 (audit of 2026-12-20, M1): the evidence that opens a gate
//! is a receipt only generated code makes. `alpha` offers `ping`'s gate a
//! type of its own, whose receipt it cannot make: E0451, the receipt's
//! field is private (its one constructor is the Generator's, which the
//! Profile_Lint refuses in Partition code).
#![no_std]
#![forbid(unsafe_code)]

api_decl_gate::rsk_partition_part0!();

pub struct Mine;

impl rsk::Received for Mine {
    type Endpoint = rsk_roles::ping_a::Arrival;
    fn receipt(&self) -> rsk::Receipt<rsk_roles::ping_a::Arrival> {
        rsk::Receipt { of: core::marker::PhantomData }
    }
}

pub fn alpha(mut cx: rsk_ctx::Alpha) {
    cx.ping_gate.open(&Mine);
}

pub fn beta(_cx: rsk_ctx::Beta) {}
