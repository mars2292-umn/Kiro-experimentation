//! P1 demo Partition 1 (`part1`, level C): the `log` Task (Priority 2),
//! which runs for a few milliseconds and is preempted by both Tasks of
//! Partition 0. Its Context type and Job wrapper come from the
//! App_Declaration through `rsk_partition_part1!` (task 10.5); the counters
//! are declared per-Task state (PR-25).
#![no_std]
#![forbid(unsafe_code)]

p1_demo_decl::rsk_partition_part1!();

/// The fault-injection suite (task 7.5): whether the time base is inside
/// `[from, from + len)` milliseconds, and a busy wait of `ms` milliseconds
/// by the time base (bounded in iterations too, PR-16). Injections are
/// placed by instant, not by Job count, so that a restarted Partition
/// (its counts back to 0) does not repeat them.
#[cfg(any(feature = "response", feature = "stress"))]
mod inject {
    #[cfg(feature = "response")]
    pub fn window(from_ms: u64, len_ms: u64) -> bool {
        let now = rsk::now();
        // Saturating, as part0's: the App_Prover's overflow obligation (part1-response member, 2026-11-09).
        now >= super::rsk_target::ms(from_ms) && now < super::rsk_target::ms(from_ms.saturating_add(len_ms))
    }

    /// Returns the iterations the loop ran (the loop report, task 19.2);
    /// the label names the loop there, nothing breaks to it.
    #[allow(unused_labels)]
    pub fn spin_ms(ms: u64) -> u32 {
        let start = rsk::now();
        let mut i = 0u32;
        #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 100_000_000))]
        #[cfg_attr(creusot, rsk::creusot_std::macros::variant(100_000_000 - i@))]
        'spin: while rsk::now().wrapping_sub(start) < super::rsk_target::ms(ms) && i < 100_000_000 {
            i += 1;
        }
        i
    }

    /// A write into the Kernel's RAM, outside every Partition's view: a
    /// MemManage fault attributed to the Partition (R14.3).
    #[cfg(feature = "response")]
    pub fn fault() {
        rsk::mmio::write(0x2000_0000, 1);
    }
}

/// The Release_Source of `pulse` on each board, started by `log`'s first
/// Job and acknowledged by every `pulse` Job. QEMU mps2-an386: the CMSDK
/// dual timer (window 0x4000_2000), Timer1 load, control (bit 7 enable,
/// bit 6 periodic, bit 5 interrupt, bit 1 32-bit) and interrupt clear,
/// clocked at 25 MHz, every 18 ms (longer than the 15 ms MIT, so every
/// event is accepted); no response line.
#[cfg(not(feature = "nrf52840"))]
mod pulse_source {
    const DUALTIMER: u32 = 0x4000_2000;
    const TIMER1_LOAD: u32 = DUALTIMER + 0x00;
    const TIMER1_CONTROL: u32 = DUALTIMER + 0x08;
    const TIMER1_INTCLR: u32 = DUALTIMER + 0x0C;
    const PERIOD_TICKS: u32 = 450_000;

    pub fn start() {
        rsk::mmio::write(TIMER1_LOAD, PERIOD_TICKS);
        rsk::mmio::write(TIMER1_CONTROL, (1 << 7) | (1 << 6) | (1 << 5) | (1 << 1));
    }

    pub fn acknowledge() {
        rsk::mmio::write(TIMER1_INTCLR, 1);
    }

    pub fn respond(_count: u32) {}
}

/// nRF52840-DK on the HIL_Rig (task 7.1, `hil-rig.toml`): GPIOTE channel
/// 0 (window 0x4000_6000, PS 6.9) in event mode on the rising edge of
/// P1.01 (Arduino D0), the line the stimulus board pulses every 18 ms;
/// the IN[0] interrupt is the Task's Release_Source. The response line
/// P1.10 (D8, the analyzer's D0) toggles in every `pulse` Job against the
/// stimulus mirror on the analyzer's D6, and LED1 (P0.13) toggles every
/// 14 pulses as the visible sign. The Partition's `P0` window holds port 1.
#[cfg(feature = "nrf52840")]
mod pulse_source {
    const GPIOTE: u32 = 0x4000_6000;
    const EVENTS_IN0: u32 = GPIOTE + 0x100;
    const INTENSET: u32 = GPIOTE + 0x304;
    const CONFIG0: u32 = GPIOTE + 0x510;
    const P0: u32 = 0x5000_0000;
    const P1: u32 = 0x5000_0300;
    const P0_OUT: u32 = P0 + 0x504;
    const P0_OUTSET: u32 = P0 + 0x508;
    const P0_OUTCLR: u32 = P0 + 0x50C;
    const P0_PIN_CNF: u32 = P0 + 0x700;
    const P1_OUT: u32 = P1 + 0x504;
    const P1_OUTSET: u32 = P1 + 0x508;
    const P1_OUTCLR: u32 = P1 + 0x50C;
    const P1_PIN_CNF: u32 = P1 + 0x700;
    /// The stimulus input, P1.01.
    const INPUT: u32 = 1;
    /// The response output, P1.10.
    const RESPONSE: u32 = 10;
    /// LED1 of the DK, P0.13, lit when low.
    const LED1: u32 = 13;

    pub fn start() {
        // Input connected with a pull-down (an unwired line reads low and
        // raises nothing); response and LED as outputs, low and off.
        rsk::mmio::write(P1_PIN_CNF + 4 * INPUT, 0b0100);
        rsk::mmio::write(P1_OUTCLR, 1 << RESPONSE);
        rsk::mmio::write(P0_OUTSET, 1 << LED1);
        rsk::mmio::write(P1_PIN_CNF + 4 * RESPONSE, 0b11);
        rsk::mmio::write(P0_PIN_CNF + 4 * LED1, 0b11);
        // CONFIG[0]: MODE = Event (1), PSEL = INPUT, PORT = 1, POLARITY = LoToHi (1).
        rsk::mmio::write(CONFIG0, 1 | (INPUT << 8) | (1 << 13) | (1 << 16));
        rsk::mmio::write(EVENTS_IN0, 0);
        rsk::mmio::write(INTENSET, 1);
    }

    pub fn acknowledge() {
        rsk::mmio::write(EVENTS_IN0, 0);
    }

    pub fn respond(count: u32) {
        if rsk::mmio::read(P1_OUT) & (1 << RESPONSE) != 0 {
            rsk::mmio::write(P1_OUTCLR, 1 << RESPONSE);
        } else {
            rsk::mmio::write(P1_OUTSET, 1 << RESPONSE);
        }
        if count % 14 == 0 {
            if rsk::mmio::read(P0_OUT) & (1 << LED1) != 0 {
                rsk::mmio::write(P0_OUTCLR, 1 << LED1);
            } else {
                rsk::mmio::write(P0_OUTSET, 1 << LED1);
            }
        }
    }
}

/// The isolation suite (task 7.4, R16.8): the access matrix of this
/// Partition, one attempt per Job of `log` (see part0's `matrix_step`).
#[cfg(feature = "isolation")]
fn matrix_step(index: &mut rsk::PerTask<'_, u32>, survived: &mut rsk::PerTask<'_, u32>) {
    use rsk_target::layout as l;
    let layout = rsk::matrix::Layout {
        this: l::SELF, code: &l::CODE, ram: &l::RAM, ram_srd: &l::RAM_SRD, stack: &l::STACK, windows: &l::WINDOWS, windows_ro: &l::WINDOWS_RO,
        kernel_flash: l::KERNEL_FLASH, kernel_ram: l::KERNEL_RAM, kernel_windows: &l::KERNEL_WINDOWS,
    };
    let i = index.get();
    if (i as usize) >= rsk::matrix::count(&layout) {
        return;
    }
    index.set(i + 1);
    if matches!(rsk::matrix::perform(&layout, i as usize), rsk::matrix::Outcome::Survived) {
        survived.with(|m| *m |= 1 << i);
    }
}

/// Task `log`: busy for 3 ms by the time base (bounded in iterations too,
/// PR-16; within its 6 ms Budget on any Target), then counts. Its first Job
/// starts the Release_Source of `pulse` (task 5.4).
// The loop's label names it in the loop report (task 19.2); nothing breaks to it.
// App_Prover (task 21.7 follow-up, 2026-11-09): the body assumes its gates
// closed (A-P8: `rsk_spec::log_pre`) and proves panic freedom; its gated
// `relay` operations require the gate its `pingpong` receive opens.
#[cfg_attr(creusot, rsk::creusot_std::macros::requires(rsk_spec::log_pre(&cx)))]
#[allow(unused_labels)]
pub fn log(mut cx: rsk_ctx::Log) {
    // Audit finding 2 (2026-11-13; conformance case fi-R42-4-forged-rejection):
    // a rejected-message report against `control`, role 0 of `telemetry`
    // (Endpoint 0), from this Task's role 1, which declares no validation
    // function and received nothing. The Kernel must record API misuse of
    // this Task and leave part0 alone.
    #[cfg(feature = "fi-forged-rejection")]
    if cx.count.get() == 0 {
        rsk::report_rejected_message(0, 1, 0);
    }
    // The audit's findings 8 and 9 (2026-11-13; conformance cases
    // fi-R16-5-stack-*): an SVC with the stack pointer outside this
    // Partition's stack region. The Kernel must report a stack violation of
    // this Partition and read or write nothing through the pointer.
    #[cfg(feature = "fi-stack-window")]
    if cx.count.get() == 0 {
        // Inside this Partition's own peripheral window (the first one).
        rsk::hw_dt::svc_with_sp(rsk_target::layout::WINDOWS[rsk_target::layout::SELF][0].0 + 0x800);
    }
    #[cfg(feature = "fi-stack-unmapped")]
    if cx.count.get() == 0 {
        // No memory there: a Kernel read through it would be a Kernel fault.
        rsk::hw_dt::svc_with_sp(0x6000_0100);
    }
    #[cfg(feature = "fi-stack-bottom")]
    if cx.count.get() == 0 {
        // Less than a frame's room: the SVC's entry cannot stack.
        rsk::hw_dt::svc_with_sp(rsk_target::layout::RAM[rsk_target::layout::SELF].0 + 16);
    }
    // The stacking-fault probe (audit of 2026-12-03; rig only). `intake`:
    // with the GPIOTE interrupt disabled, wait for the stimulus edge to
    // latch, then move the stack pointer to where no frame fits and enable
    // the interrupt: the intake's exception entry cannot stack. `spin`:
    // the same stack pointer, then wait for the time base.
    #[cfg(all(feature = "fi-stack-intake", feature = "nrf52840"))]
    if cx.count.get() == 3 {
        const GPIOTE: u32 = 0x4000_6000;
        rsk::mmio::write(GPIOTE + 0x308, 1);
        rsk::mmio::write(GPIOTE + 0x100, 0);
        let mut i = 0u32;
        while i < 4_000_000 && rsk::mmio::read(GPIOTE + 0x100) == 0 {
            i += 1;
        }
        rsk::hw_dt::store_with_sp(rsk_target::layout::RAM[rsk_target::layout::SELF].0 + 16, GPIOTE + 0x304, 1);
    }
    #[cfg(all(feature = "fi-stack-spin", feature = "nrf52840"))]
    if cx.count.get() == 3 {
        rsk::hw_dt::store_with_sp(rsk_target::layout::RAM[rsk_target::layout::SELF].0 + 16, 0x5000_0300 + 0x50C, 0);
    }
    // The second-fault cases (audit of 2026-12-22, H3; conformance cases
    // fi-R16-4-usagefault-stack-bottom and fi-R16-4-busfault-stack-bottom):
    // a fault of this Job with less than a frame's room on its stack. The
    // fault's exception entry cannot stack, so two faults are raised and the
    // processor enters one handler with the other fault pending. The Kernel
    // must answer once, with this Partition's fault response, and the
    // pending fault must not be taken on the context that runs next.
    // On QEMU the first Job faults; on the rig the fourth (`--stack-probe
    // usage|bus`), as the probes above, so that the run before it is the
    // response configuration's own.
    #[cfg(feature = "fi-fault-stack-usage")]
    if cx.count.get() == if cfg!(feature = "nrf52840") { 3 } else { 0 } {
        rsk::hw_dt::udf_with_sp(rsk_target::layout::RAM[rsk_target::layout::SELF].0 + 16);
    }
    #[cfg(feature = "fi-fault-stack-bus")]
    if cx.count.get() == if cfg!(feature = "nrf52840") { 3 } else { 0 } {
        // NVIC_ISPR0: an unprivileged access to the Private Peripheral Bus
        // is a BusFault (HW-08, HW-11).
        rsk::hw_dt::store_with_sp(rsk_target::layout::RAM[rsk_target::layout::SELF].0 + 16, 0xE000_E200, 0);
    }
    if cx.count.get() == 0 {
        pulse_source::start();
        // The measurement configurations (task 19.2): the EasyDMA traffic
        // scenario's SPIM0 pins, P0.14 and P0.15 (LED2, LED3) as outputs
        // for SCK and MOSI and P0.16 (LED4) as the MISO input; this
        // Partition owns `P0`, part2 selects them in SPIM0.
        #[cfg(feature = "measure")]
        {
            const P0_PIN_CNF: u32 = 0x5000_0700;
            rsk::mmio::write(P0_PIN_CNF + 4 * 14, 0b11);
            rsk::mmio::write(P0_PIN_CNF + 4 * 15, 0b11);
            rsk::mmio::write(P0_PIN_CNF + 4 * 16, 0);
        }
    }
    // Task 21.2: drains the `telemetry` Endpoint (the QEMU configuration
    // declares it): at most its capacity of messages per Job, the loop's
    // bound; a receive never waits (R40.4).
    #[cfg(feature = "telemetry")]
    {
        let mut i = 0u32;
        #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 4))]
        #[cfg_attr(creusot, rsk::creusot_std::macros::variant(4 - i@))]
        'drain: while i < 4 {
            match cx.telemetry.recv() {
                Ok(Some(v)) => {
                    cx.telemetry_rx.with(|n| *n = n.saturating_add(1));
                    cx.telemetry_last.set(v);
                    i += 1;
                }
                // Empty, or the peer-state change (R42.3) after a restart of
                // `part0`: nothing more this Job.
                Ok(None) | Err(_) => break 'drain,
            }
        }
    }
    // Task 21.3: the `sink` role of `PingPong` on `pingpong`: a request
    // received is answered with its value in the same Job. Task 21.4: in
    // the QEMU configuration the fifth reply is 0xFFFF_FFFF, which
    // `control`'s validation function rejects (R42.4): this Partition's
    // fault, its STOP_PARTITION.
    // Task 21.6 (R41.3, A-P8): whether this Job's `pingpong` receive
    // delivered a request, the gate of its operations on `relay`.
    #[cfg(feature = "gating")]
    let mut pingpong_received = false;
    #[cfg(feature = "telemetry")]
    {
        use rsk_roles::pingpong_sink::{NotReceived, NotSent, RecvS0, State};
        let state = cx.pingpong.take(State::Empty);
        let next = match state {
            State::S0(s) => match s.try_recv() {
                Ok(received) => {
                    // Task 21.6 (A-P8): the completed receive opens the gate
                    // of this Job's operations on `relay`.
                    #[cfg(feature = "gating")]
                    {
                        cx.pingpong_gate.open(&received);
                        pingpong_received = true;
                    }
                    match received {
                        RecvS0::Req(v, s1) => {
                            #[cfg(feature = "qemu-inject")]
                            let v = if cx.pingpong_reqs.get() == 4 { 0xFFFF_FFFF } else { v };
                            // The response configuration (task 21.4 on the board,
                            // R42.4): the reply of the Job of 600 ms is invalid;
                            // `control`'s validation rejects it and the Kernel
                            // answers with part1's fault response.
                            #[cfg(feature = "response")]
                            let v = if inject::window(600, 40) { 0xFFFF_FFFF } else { v };
                            // The flood configuration (task 21.6, A-P7): every
                            // reply invalid, every one rejected by `control`.
                            #[cfg(feature = "qemu-flood")]
                            let v = {
                                let _ = v;
                                0xFFFF_FFFFu32
                            };
                            match s1.send_rep(v) {
                                Ok(s0) => {
                                    cx.pingpong_reqs.with(|n| *n = n.saturating_add(1));
                                    State::S0(s0)
                                }
                                Err(NotSent::Full(s1)) | Err(NotSent::Refused(s1)) => State::S1(s1),
                                Err(NotSent::PeerChanged(s0)) => State::S0(s0),
                            }
                        }
                        RecvS0::Stop(e) => e.finish(),
                    }
                }
                Err(NotReceived::Empty(s0)) | Err(NotReceived::Unexpected(s0)) | Err(NotReceived::Rejected(s0)) | Err(NotReceived::PeerChanged(s0)) => State::S0(s0),
            },
            State::S1(s) => match s.send_rep(0) {
                Ok(s0) => State::S0(s0),
                Err(NotSent::Full(s1)) | Err(NotSent::Refused(s1)) => State::S1(s1),
                Err(NotSent::PeerChanged(s0)) => State::S0(s0),
            },
            other => other,
        };
        cx.pingpong.store(next);
    }
    // Task 21.6 (R41.3, A-P8): the `ctl` role of `PingPong` on `relay`
    // (`after = pingpong`, rank 1): only a Job whose `pingpong` receive
    // delivered a request steps the role, in S0 sending the count of
    // answered requests on to `filter`, in S1 taking `filter`'s reply (a
    // completed round); a Job that did not receive leaves the state as it
    // was. The state goes back to the slot either way (R41.2).
    #[cfg(feature = "gating")]
    {
        use rsk_roles::relay_ctl::{NotReceived, NotSent, RecvS1, State};
        let state = cx.relay.take(State::Empty);
        let next = if !pingpong_received {
            state
        } else {
            match state {
                State::S0(c) => match c.send_req(cx.pingpong_reqs.get(), &cx.pingpong_gate) {
                    Ok(c1) => State::S1(c1),
                    Err(NotSent::Full(c0)) | Err(NotSent::Refused(c0)) | Err(NotSent::PeerChanged(c0)) => State::S0(c0),
                },
                State::S1(c) => match c.try_recv(&cx.pingpong_gate) {
                    Ok(RecvS1::Rep(_, c0)) => {
                        cx.relay_rounds.with(|n| *n = n.saturating_add(1));
                        State::S0(c0)
                    }
                    Err(NotReceived::Empty(c1)) | Err(NotReceived::Unexpected(c1)) | Err(NotReceived::Rejected(c1)) => State::S1(c1),
                    Err(NotReceived::PeerChanged(c0)) => State::S0(c0),
                },
                other => other,
            }
        };
        cx.relay.store(next);
    }
    // Task 21.7 (multiparty Endpoints): the `mid` role of `Triangle` on
    // `triangle`: a request from `ctl` (`control`) is forwarded to `sink`
    // (`filter`) with its value in the same Job; a `Stop` is answered with
    // `Done` to `sink` and the role finishes. A forward refused keeps the
    // state for the next Job (S1 or S2); a peer-state change resets it.
    #[cfg(feature = "gating")]
    {
        use rsk_roles::triangle_mid::{NotReceived, NotSent, RecvS0, State};
        let state = cx.triangle.take(State::Empty);
        let next = match state {
            State::S0(m) => match m.try_recv() {
                Ok(RecvS0::Req(v, m1)) => match m1.send_fwd(v) {
                    Ok(m0) => {
                        cx.triangle_fwd.with(|n| *n = n.saturating_add(1));
                        State::S0(m0)
                    }
                    Err(NotSent::Full(m1)) | Err(NotSent::Refused(m1)) => State::S1(m1),
                    Err(NotSent::PeerChanged(m0)) => State::S0(m0),
                },
                Ok(RecvS0::Stop(m2)) => match m2.send_done() {
                    Ok(m3) => m3.finish(),
                    Err(NotSent::Full(m2)) | Err(NotSent::Refused(m2)) => State::S2(m2),
                    Err(NotSent::PeerChanged(m0)) => State::S0(m0),
                },
                Err(NotReceived::Empty(m0)) | Err(NotReceived::Unexpected(m0)) | Err(NotReceived::Rejected(m0)) | Err(NotReceived::PeerChanged(m0)) => State::S0(m0),
            },
            State::S1(m) => match m.send_fwd(0) {
                Ok(m0) => State::S0(m0),
                Err(NotSent::Full(m1)) | Err(NotSent::Refused(m1)) => State::S1(m1),
                Err(NotSent::PeerChanged(m0)) => State::S0(m0),
            },
            State::S2(m) => match m.send_done() {
                Ok(m3) => m3.finish(),
                Err(NotSent::Full(m2)) | Err(NotSent::Refused(m2)) => State::S2(m2),
                Err(NotSent::PeerChanged(m0)) => State::S0(m0),
            },
            other => other,
        };
        cx.triangle.store(next);
    }
    // The isolation suite (task 7.4): one access attempt per Job, after
    // the source is started (the first Job's attempt would otherwise end
    // the Job before it).
    #[cfg(feature = "isolation")]
    matrix_step(&mut cx.matrix, &mut cx.survived);
    // The cycle-attribution test (task 7.5, R18.1): the same spin as
    // `control`'s, at the lowest periodic Priority, preempted by every
    // other Task; the 3 ms wall-clock wait below is skipped.
    #[cfg(feature = "cycles")]
    {
        rsk::spin_even::<24_000>();
        cx.count.with(|c| *c = c.saturating_add(1));
        rsk::debug(&[b'C']);
        return;
    }
    // The response configuration (task 7.5, R14.11): the Job of 400 ms
    // exceeds its 6 ms Budget outside any Critical_Section (END_JOB: this
    // Job ends before it counts; 25 ms of busy wait, of which sensor's
    // 8 ms Critical_Section and control's Jobs take their share, so that
    // the Job's own execution passes 6 ms), and the Job of 800 ms faults
    // (RESTART_PARTITION: the Partition's state returns to its initial
    // values and this Task's next first Job restarts `pulse`'s source).
    #[cfg(feature = "response")]
    {
        if inject::window(400, 40) {
            let n = inject::spin_ms(25);
            #[cfg(feature = "measure")]
            cx.loop_spin.with(|m| if n > *m { *m = n });
            #[cfg(not(feature = "measure"))]
            let _ = n;
        }
        if inject::window(800, 40) {
            inject::fault();
        }
    }
    // The stress configuration (task 7.5, R18.8): every fourth Job exceeds
    // its 6 ms Budget outside a Critical_Section (END_JOB): 20 ms of busy
    // wait, of which sensor's Critical_Section and control's Jobs take up
    // to 10 ms (9 ms of wall time never reached 6 ms of execution).
    // Chosen by the Job's period, not the count: a Job the Overrun_Response
    // ends never counts, so a count-based choice repeated the overrun at
    // every Job once the first was ended (seen when the Budget accounting
    // of task 19.1 charged every segment, 2026-11-02).
    // The division's obligation (the part1-stress member, 2026-11-09) is
    // discharged from the generated `ms`'s contract: the period is the
    // Target's ticks per 40 ms, never zero.
    #[cfg(feature = "stress")]
    {
        let period = rsk_target::ms(40);
        if (rsk::now() / period) % 4 == 3 {
            let n = inject::spin_ms(20);
            #[cfg(feature = "measure")]
            cx.loop_spin.with(|m| if n > *m { *m = n });
            #[cfg(not(feature = "measure"))]
            let _ = n;
        }
    }
    let start = rsk::now();
    let mut i = 0u32;
    #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 10_000_000))]
    #[cfg_attr(creusot, rsk::creusot_std::macros::variant(10_000_000 - i@))]
    'busy: while rsk::now().wrapping_sub(start) < rsk_target::ms(3) && i < 10_000_000 {
        i += 1;
    }
    // The measurement build (task 19.2, R35.4): the largest iteration count
    // the loop reached, for the safe state's loop report.
    #[cfg(feature = "measure")]
    cx.loop_busy.with(|m| if i > *m { *m = i });
    cx.count.with(|c| *c = c.saturating_add(1));
    rsk::debug(&[b'C']);
}

/// Task `pulse` (sporadic): acknowledges the source's event, counts, and
/// answers on the response line where the board has one.
#[cfg_attr(creusot, rsk::creusot_std::macros::requires(rsk_spec::pulse_pre(&cx)))]
pub fn pulse(mut cx: rsk_ctx::Pulse) {
    pulse_source::acknowledge();
    cx.count.with(|c| *c = c.saturating_add(1));
    pulse_source::respond(cx.count.get());
    rsk::debug(&[b'D']);
}
