//! R41.3, A-P8 (audit of 2026-12-20, M1): a gate opens on a completed
//! receive on its own Endpoint only. `alpha` offers `ping`'s gate a
//! receive made on `pang`: E0271, the outcome's role is not the gate's.
#![no_std]
#![forbid(unsafe_code)]

api_decl_gate::rsk_partition_part0!();

pub fn alpha(mut cx: rsk_ctx::Alpha) {
    use rsk_roles::pang_a::{NotReceived, RecvS1, State};
    let next = match cx.pang.take(State::Empty) {
        State::S1(c) => match c.try_recv() {
            Ok(received) => {
                // Another Endpoint's receive: not evidence for `ping`'s gate.
                cx.ping_gate.open(&received);
                match received {
                    RecvS1::Rep(_, c0) => State::S0(c0),
                }
            }
            Err(NotReceived::Empty(c1)) | Err(NotReceived::Unexpected(c1)) | Err(NotReceived::Rejected(c1)) => State::S1(c1),
            Err(NotReceived::PeerChanged(c0)) => State::S0(c0),
        },
        other => other,
    };
    cx.pang.store(next);
}

pub fn beta(_cx: rsk_ctx::Beta) {}
