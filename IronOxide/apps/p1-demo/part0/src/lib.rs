//! P1 demo Partition 0 (`part0`, level A): `control` (Priority 7) and
//! `sensor` (Priority 5) share the Resource `state` (Ceiling 7). The
//! Resource cells, the per-Task state cells, the Context types and the Job
//! wrappers come from the App_Declaration through `rsk_partition_part0!`
//! (task 10.5); Task bodies are synchronous functions that take their
//! Context and return to their Release_Point (PR-09). The counters the safe
//! state reads are declared per-Task state (PR-25), so this crate holds no
//! `static` of its own (PR-05).
#![no_std]
#![forbid(unsafe_code)]

p1_demo_decl::rsk_partition_part0!();

/// The fault-injection suite (task 7.5): whether the time base is inside
/// `[from, from + len)` milliseconds, and a busy wait of `ms` milliseconds
/// by the time base (bounded in iterations too, PR-16). Injections are
/// placed by instant, not by Job count, so that a restarted Partition
/// (its counts back to 0) does not repeat them.
#[cfg(feature = "response")]
mod inject {
    pub fn window(from_ms: u64, len_ms: u64) -> bool {
        let now = rsk::now();
        // Saturating: an obligation the App_Prover cannot discharge otherwise (task 17.1).
        now >= super::rsk_target::ms(from_ms) && now < super::rsk_target::ms(from_ms.saturating_add(len_ms))
    }

    /// Returns the iterations the loop ran (the measurement build's loop
    /// report, task 19.2, R35.4). The loop's label names it in that report
    /// and in the Profile_Lint's export (R35.3); nothing breaks to it.
    #[allow(unused_labels)]
    pub fn spin_ms(ms: u64) -> u32 {
        let start = rsk::now();
        let mut i = 0u32;
        // The App_Prover's bound of the loop equals the Loop_Bound_Annotation
        // the Profile_Lint derives from the guard (R35.2; the lint compares them).
        #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 100_000_000))]
        #[cfg_attr(creusot, rsk::creusot_std::macros::variant(100_000_000 - i@))]
        'spin: while rsk::now().wrapping_sub(start) < super::rsk_target::ms(ms) && i < 100_000_000 {
            i += 1;
        }
        i
    }

    /// A write into the Kernel's RAM, outside every Partition's view: a
    /// MemManage fault attributed to the Partition (R14.3).
    pub fn fault() {
        rsk::mmio::write(0x2000_0000, 1);
    }
}

/// The isolation suite (task 7.4, R16.8): the access matrix of this
/// Partition, one attempt per Job of `control` (`rsk::matrix`, from the
/// generated memory map). The attempt index advances before the access,
/// since a refused access ends the Job (END_JOB) before anything after
/// it runs; an access that returns sets the attempt's bit in `survived`.
#[cfg(feature = "isolation")]
fn matrix_step(index: &mut rsk::PerTask<'_, u32>, survived: &mut rsk::PerTask<'_, u32>) {
    use rsk_target::layout as l;
    let layout = rsk::matrix::Layout {
        this: l::SELF, code: &l::CODE, ram: &l::RAM, ram_srd: &l::RAM_SRD, stack: &l::STACK, windows: &l::WINDOWS, windows_ro: &l::WINDOWS_RO,
        kernel_flash: l::KERNEL_FLASH, kernel_ram: l::KERNEL_RAM, kernel_windows: &l::KERNEL_WINDOWS,
    };
    let i = index.get();
    // `i < 32` for the bit below (25 attempts here); saturating for the
    // App_Prover (task 17.1), which proves this body as the isolation
    // configuration compiles it.
    if i >= 32 || (i as usize) >= rsk::matrix::count(&layout) {
        return;
    }
    index.set(i.saturating_add(1));
    if matches!(rsk::matrix::perform(&layout, i as usize), rsk::matrix::Outcome::Survived) {
        survived.with(|m| *m |= 1 << i);
    }
}

/// The cycle-attribution test's spin (task 7.5, R18.1): the same constant
/// in `control` and `log`, so that their executions compare. 24,000
/// iterations of `rsk::spin_even` (3.5 cycles each on the board, 2026-12-04)
/// are the 84,000 cycles the 8,000 iterations of `rsk::spin` took where the
/// linker had put `log`'s copy: the Jobs keep their length, so `log` is
/// preempted as often and a Job's band stays narrow beside its mean.
#[cfg(feature = "cycles")]
pub const CYCLES_SPIN: u32 = 24_000;

/// Task `control`: reads the state under the lock, counts, and raises
/// `tick` on every third Job (R10.5; every 30 ms, so every raise is
/// accepted against echo's 20 ms MIT). `in_cs` says whether this Release
/// fell inside sensor's Critical_Section: a control Release during that
/// window was blocked by the Ceiling, not preempting (R8.4).
/// The receiver-side validation function of `Rep` on `pingpong`, of the
/// `telemetry` payload (task 21.4; R42.4), and of `Req` on `report` (task
/// 21.6: `filter` sends its Job count, a 31-bit value too): a reply echoes a request,
/// `control`'s Job count, a 31-bit value, so a word with bit 31 set is no
/// reply this Partition asked for (the QEMU configuration's injected reply
/// is 0xFFFF_FFFF). Total and panic-free (the App_Prover proves it with the
/// bodies, with its postcondition); the Endpoint_Library delivers only
/// replies it accepts and reports a rejected one as `part1`'s fault.
#[cfg_attr(creusot, rsk::creusot_std::macros::ensures(result == ((*v)@ < 0x8000_0000)))]
pub fn validate_rep(v: &u32) -> bool {
    *v < 0x8000_0000
}

// App_Prover (task 17.1): the body assumes its Resources' declared
// invariants (`in_cs` is 0 or 1) and proves, beyond panic freedom, that
// the Job advances its counter by one (saturating).
#[cfg_attr(creusot, rsk::creusot_std::macros::requires(rsk_spec::control_pre(&cx)))]
pub fn control(mut cx: rsk_ctx::Control) {
    // The response configuration (task 7.5, R14.11): the Job of 200 ms
    // exceeds its 1 ms Budget (RECORD_AND_CONTINUE, R18.6, so it still
    // counts), and the Job of 1,900 ms faults into the declared SAFE_STATE.
    #[cfg(feature = "response")]
    {
        if inject::window(200, 10) {
            inject::spin_ms(2);
        }
        if inject::window(1900, 10) {
            inject::fault();
        }
    }
    // The isolation suite (task 7.4): one access attempt per Job, before
    // any Resource is held (a fault inside a Critical_Section would
    // escalate END_JOB to a restart, R18.4).
    #[cfg(feature = "isolation")]
    matrix_step(&mut cx.matrix, &mut cx.survived);
    // The cycle-attribution test (task 7.5, R18.1): the same spin as `log`'s
    // and nothing else (no lock, no raise: the SVCs' cost is the Job's own
    // and would not compare), at the highest Priority (about 1.2 ms; the
    // Budget is 2 ms in that configuration).
    // Task 21.2: one telemetry word per Job to part1's `log` over the
    // `telemetry` Endpoint (the QEMU configuration declares it); a full
    // channel is counted, never waited for (R40.4, R40.5).
    #[cfg(feature = "telemetry")]
    {
        let word = cx.count.get();
        match cx.telemetry.send(&word) {
            Ok(()) => {}
            // Task 21.4 (R42.3): the peer Partition was stopped or restarted.
            Err(rsk::SendError::PeerChanged) => cx.telemetry_peer.with(|n| *n = n.saturating_add(1)),
            Err(_) => cx.telemetry_full.with(|f| *f = f.saturating_add(1)),
        }
    }
    // Task 21.3 (R38.4, R38.7, R41.2): the `ctl` role of `PingPong` on
    // `pingpong`, one step per Job: in S0 send a request, in S1 take the
    // reply when it has arrived; the state goes back to the slot. Task
    // 21.4: a reply the validation function rejects (R42.4) is counted and
    // the state kept; a peer-state change (R42.3) resets the role, which
    // is counted. In the QEMU configuration the Job of count 19 (the run's
    // last) drops its state in S1 instead of storing it: the dropped value
    // and the empty slot are each reported to the Health_Monitor, which the
    // safe state counts.
    #[cfg(feature = "telemetry")]
    {
        use rsk_roles::pingpong_ctl::{NotReceived, NotSent, RecvS1, State};
        let state = cx.pingpong.take(State::Empty);
        let next = match state {
            State::S0(c) => match c.send_req(cx.count.get()) {
                Ok(c1) => State::S1(c1),
                Err(NotSent::Full(c0)) | Err(NotSent::Refused(c0)) => State::S0(c0),
                Err(NotSent::PeerChanged(c0)) => {
                    cx.pingpong_peer.with(|n| *n = n.saturating_add(1));
                    State::S0(c0)
                }
            },
            State::S1(c) => match c.try_recv() {
                Ok(RecvS1::Rep(v, c0)) => {
                    cx.pingpong_reps.with(|n| *n = n.saturating_add(1));
                    cx.pingpong_last.set(v);
                    State::S0(c0)
                }
                Err(NotReceived::Rejected(c1)) => {
                    cx.pingpong_rejected.with(|n| *n = n.saturating_add(1));
                    State::S1(c1)
                }
                Err(NotReceived::Empty(c1)) | Err(NotReceived::Unexpected(c1)) => State::S1(c1),
                Err(NotReceived::PeerChanged(c0)) => {
                    cx.pingpong_peer.with(|n| *n = n.saturating_add(1));
                    State::S0(c0)
                }
            },
            other => other,
        };
        #[cfg(feature = "qemu-inject")]
        let keep = cx.count.get() != 19 || matches!(next, State::S0(_));
        // The response configuration (task 21.3 on the board, R41.2): a
        // Job from 1,870 ms to 1,890 ms (the safe state is at 1,900 ms)
        // drops its state in S1.
        #[cfg(all(feature = "response", not(feature = "qemu-inject")))]
        let keep = !inject::window(1870, 20) || matches!(next, State::S0(_));
        #[cfg(not(any(feature = "qemu-inject", feature = "response")))]
        let keep = true;
        if keep {
            cx.pingpong.store(next);
        }
    }
    // Task 21.6 (R41.3, A-P8): the `sink` role of `PingPong` on `report`,
    // the Endpoint of rank 2 in the gating order (pingpong -> relay ->
    // report): a request `filter` sends on after answering `log`'s relay
    // is answered with its value in the same Job, as `log` answers on
    // `pingpong`; the count of answered requests is the safe state's
    // evidence that a round went through all three Endpoints. The
    // validation function of `Req` is `validate_rep` (R42.4: `filter`'s
    // Partition is at level B, below this one).
    #[cfg(feature = "gating")]
    {
        use rsk_roles::report_sink::{NotReceived, NotSent, RecvS0, State};
        let state = cx.report.take(State::Empty);
        let next = match state {
            State::S0(s) => match s.try_recv() {
                Ok(RecvS0::Req(v, s1)) => match s1.send_rep(v) {
                    Ok(s0) => {
                        cx.report_reqs.with(|n| *n = n.saturating_add(1));
                        State::S0(s0)
                    }
                    Err(NotSent::Full(s1)) | Err(NotSent::Refused(s1)) => State::S1(s1),
                    Err(NotSent::PeerChanged(s0)) => State::S0(s0),
                },
                Ok(RecvS0::Stop(e)) => e.finish(),
                Err(NotReceived::Empty(s0)) | Err(NotReceived::Unexpected(s0)) | Err(NotReceived::Rejected(s0)) | Err(NotReceived::PeerChanged(s0)) => State::S0(s0),
            },
            State::S1(s) => match s.send_rep(0) {
                Ok(s0) => State::S0(s0),
                Err(NotSent::Full(s1)) | Err(NotSent::Refused(s1)) => State::S1(s1),
                Err(NotSent::PeerChanged(s0)) => State::S0(s0),
            },
            other => other,
        };
        cx.report.store(next);
    }
    // Task 21.7 (multiparty Endpoints): the `ctl` role of `Triangle` on
    // `triangle`, one operation per Job: in S0 send a request to `mid`
    // (`log`), in S1 take `sink`'s (`filter`'s) acknowledgement, a round
    // through all three roles; a peer-state change (R42.3: `part1`'s stop
    // in the QEMU run re-initializes the Endpoint) resets the role. The
    // validation function of `Ack` is `validate_rep` (R42.4: `filter`'s
    // Partition is at level B, below this one).
    #[cfg(feature = "gating")]
    {
        use rsk_roles::triangle_ctl::{NotReceived, NotSent, RecvS1, State};
        let state = cx.triangle.take(State::Empty);
        let next = match state {
            State::S0(c) => match c.send_req(cx.count.get()) {
                Ok(c1) => State::S1(c1),
                Err(NotSent::Full(c0)) | Err(NotSent::Refused(c0)) | Err(NotSent::PeerChanged(c0)) => State::S0(c0),
            },
            State::S1(c) => match c.try_recv() {
                Ok(RecvS1::Ack(_, c0)) => {
                    cx.triangle_rounds.with(|n| *n = n.saturating_add(1));
                    State::S0(c0)
                }
                Err(NotReceived::Empty(c1)) | Err(NotReceived::Unexpected(c1)) | Err(NotReceived::Rejected(c1)) => State::S1(c1),
                Err(NotReceived::PeerChanged(c0)) => State::S0(c0),
            },
            other => other,
        };
        cx.triangle.store(next);
    }
    #[cfg(feature = "cycles")]
    {
        rsk::spin_even::<CYCLES_SPIN>();
        cx.count.set(cx.count.get().saturating_add(1));
        let _ = &mut cx.in_cs;
        let _ = &mut cx.state;
        let _ = &mut cx.blocked;
        let _ = &cx.tick;
        return;
    }
    #[cfg(creusot)]
    let count_before = rsk::creusot_std::macros::snapshot!(cx.count@);
    // A Critical_Section's closure carries its postcondition for the
    // App_Prover (an unspecified closure's is `true`, which cannot show the
    // Resource invariant preserved, R46.4).
    #[cfg(creusot)]
    let read = #[rsk::creusot_std::macros::ensures(^v == *v && result == *v)] |v: &mut u32| *v;
    #[cfg(not(creusot))]
    let read = |v: &mut u32| *v;
    let in_cs = cx.in_cs.lock(read);
    #[cfg(creusot)]
    rsk::creusot_std::macros::proof_assert!(in_cs@ <= 1);
    cx.state.lock(|s| {
        let _ = *s;
    });
    if in_cs != 0 {
        cx.blocked.with(|b| *b = b.saturating_add(1));
    }
    // Saturating: a bound the App_Prover can see (task 17.1).
    let n = cx.count.get().saturating_add(1);
    cx.count.set(n);
    #[cfg(creusot)]
    rsk::creusot_std::macros::proof_assert!(cx.count@ == n && n@ >= (*count_before)@ && n@ <= (*count_before)@ + 1);
    if n % 3 == 0 {
        let _ = cx.tick.raise();
        // fi-PR-12: a second raise while echo's Release is pending (echo's
        // Priority 6 is below control's 7, so it has not run): the
        // Kernel counts an MIT_Violation (R9.8, PR-12).
        #[cfg(feature = "fi-pr12")]
        {
            let _ = cx.tick.raise();
        }
    }
    // Byte arrays, not byte-string literals: Creusot has no `b".."` yet.
    rsk::debug(&[b'A']);
}

/// Task `echo` (sporadic, released by `tick`): counts.
pub fn echo(mut cx: rsk_ctx::Echo) {
    #[cfg(creusot)]
    let before = rsk::creusot_std::macros::snapshot!(cx.count@);
    cx.count.with(|c| *c = c.saturating_add(1));
    #[cfg(creusot)]
    rsk::creusot_std::macros::proof_assert!(cx.count@@ >= (*before)@ && cx.count@@ <= (*before)@ + 1);
    // fi-PR-19: a panic in a Job reaches the Kernel's panic handler as a
    // fault of the Partition (R14.2).
    #[cfg(feature = "fi-pr19")]
    {
        if cx.count.get() == 2 {
            panic!("fi-PR-19");
        }
    }
    // fi-PR-22: an unprivileged write to the NVIC (the Private Peripheral
    // Bus) is a BusFault (DD-01, R16.10).
    #[cfg(feature = "fi-pr22")]
    {
        if cx.count.get() == 2 {
            rsk::mmio::write(0xE000_E100, 1);
        }
    }
    // fi-PR-29: a write into another Partition's RAM is a MemManage fault
    // (R16.4; P1RAM of the QEMU memory map).
    #[cfg(feature = "fi-pr29")]
    {
        if cx.count.get() == 2 {
            rsk::mmio::write(0x2001_0000, 1);
        }
    }
    rsk::debug(&[b'E']);
}

/// Task `sensor`: released 5 ms into each 20 ms period, holds the Resource
/// for 8 ms (so that the control Release at 10 ms into the period falls
/// inside the Critical_Section and is blocked by the Ceiling, R8.4) and
/// updates it.
// The two writes to `in_cs` preserve its invariant (R46.4), which the
// App_Prover checks at each `lock`.
/// The Critical_Section's length: 6 ms, or 12 ms in the release-timing
/// configuration (task 7.3), so that it is in progress at `control`'s
/// nominal instants (10 ms into every 20 ms period; sensor's Jobs start
/// at 5 ms). It was 8 ms until the WCET_Records of task 19.1 (2026-11-02):
/// with the 25 % margin of R34.6 the measured section of 8.1 ms made
/// `control`'s blocking term 10.1 ms against its 10 ms deadline and
/// sensor's 8.35 ms Job exceed its 8.8 ms Budget; at 6 ms the measured
/// analysis of the demo has a verdict (Verification_Plan 11.6).
// 5 ms since 2026-11-14 (6 ms before): the response-time analysis began to
// charge every Task the timer entries of the Tasks below it and the
// housekeeping event, which put the HIL configurations above full
// utilization; `sensor`'s Budget went from 8.8 ms to 7.8 ms there (8 ms to
// 7 ms in the measurement configuration) with it. The section still
// straddles `control`'s Release 10 ms into the period (sensor's Jobs start
// at 5 ms). The cycle-attribution configurations keep 6 ms: they are
// probes, not analysed, and their comparison of `control`'s and `log`'s
// executions is tuned to the section's place (at 5 ms the two differ by
// 10.0 to 10.7 % against the 10 % of the rig's check, four runs).
#[cfg(not(any(feature = "timing", feature = "cycles")))]
const CS_MS: u64 = 5;
#[cfg(all(feature = "cycles", not(feature = "timing")))]
const CS_MS: u64 = 6;
#[cfg(feature = "timing")]
const CS_MS: u64 = 12;

/// The first `sensor` Job count at which the release-timing test's late
/// Job is injected (every 1024th Job from there on). The hour-long
/// configuration starts at the 14th multiple, 286.7 s into the run: past
/// the time base's first 32-bit wrap (268 s at 16 MHz). A late Job can
/// make `control` miss its deadline (the deliberate overload case), and
/// the first such miss freezes the Kernel trace; the rig's counter-wrap
/// step reads the wrap count from the trace's last tick, so a freeze
/// before the first wrap left it nothing to judge (the run of 2026-11-21
/// froze at 246 s; 13 of the 178 late Jobs fell before the wrap). The
/// 3-minute configuration never wraps and injects from the first multiple.
#[cfg(feature = "timing-long")]
pub const LATE_FROM: u32 = 14 * 1024;
#[cfg(not(feature = "timing-long"))]
pub const LATE_FROM: u32 = 0;

#[cfg_attr(creusot, rsk::creusot_std::macros::requires(rsk_spec::sensor_pre(&cx)))]
// The loops' labels name them in the loop report (task 19.2) and the
// Profile_Lint's export; nothing breaks to them.
#[allow(unused_labels)]
pub fn sensor(mut cx: rsk_ctx::Sensor) {
    #[cfg(creusot)]
    let enter = #[rsk::creusot_std::macros::ensures(^v == 1u32)] |v: &mut u32| *v = 1;
    #[cfg(not(creusot))]
    let enter = |v: &mut u32| *v = 1;
    #[cfg(creusot)]
    let leave = #[rsk::creusot_std::macros::ensures(^v == 0u32)] |v: &mut u32| *v = 0;
    #[cfg(not(creusot))]
    let leave = |v: &mut u32| *v = 0;
    cx.in_cs.lock(enter);
    cx.state.lock(|s| {
        // 8 ms by the Kernel time base (`rsk_target::ms`), bounded in
        // iterations too (PR-16).
        let start = rsk::now();
        let mut i = 0u32;
        // `wrapping_sub`: the time base is monotone, but the App_Prover knows
        // nothing of `now()` beyond its type (task 17.1).
        // The variant proves the loop runs at most 10,000,000 times, the
        // bound the Profile_Lint derives from the guard (R35.2).
        #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 10_000_000))]
        #[cfg_attr(creusot, rsk::creusot_std::macros::variant(10_000_000 - i@))]
        'hold: while rsk::now().wrapping_sub(start) < rsk_target::ms(CS_MS) && i < 10_000_000 {
            i += 1;
        }
        // The measurement build (task 19.2, R35.4): the largest iteration
        // count the loop reached, for the safe state's loop report.
        #[cfg(feature = "measure")]
        cx.loop_hold.with(|m| if i > *m { *m = i });
        *s = s.saturating_add(1);
    });
    cx.in_cs.lock(leave);
    cx.count.with(|c| *c = c.saturating_add(1));
    // The release-timing test (task 7.3, R9.10): every 1024th Job runs
    // on for 38 ms outside the Critical_Section (50 ms in all, past two
    // of the Task's 20 ms nominal instants and short of the third), so
    // that R9.7 holds one Release and R9.8 discards the next with an
    // MIT_Violation (RECORD_AND_CONTINUE lets the Job complete, R18.6;
    // the Budget overrun and the deadline miss are the test's expected
    // events).
    // The response configuration (task 7.5): the Job of 1,305 ms runs on
    // for 120 ms outside the Critical_Section (its own Budget overrun and
    // deadline miss recorded, RECORD_AND_CONTINUE and RECORD_ONLY) so that
    // the lower-Priority Tasks of the other Partitions miss their deadlines
    // while their Jobs are pending: the deadline-miss responses of part1
    // (RECORD_ONLY) and part2 (STOP_PARTITION).
    #[cfg(feature = "response")]
    if inject::window(1300, 20) {
        let n = inject::spin_ms(120);
        #[cfg(feature = "measure")]
        cx.loop_spin.with(|m| if n > *m { *m = n });
        #[cfg(not(feature = "measure"))]
        let _ = n;
    }
    #[cfg(feature = "timing")]
    if cx.count.get() % 1024 == 0 && cx.count.get() >= LATE_FROM {
        let start = rsk::now();
        let mut i = 0u32;
        #[cfg_attr(creusot, rsk::creusot_std::macros::invariant(i@ <= 50_000_000))]
        #[cfg_attr(creusot, rsk::creusot_std::macros::variant(50_000_000 - i@))]
        'late: while rsk::now().wrapping_sub(start) < rsk_target::ms(38) && i < 50_000_000 {
            i += 1;
        }
        #[cfg(feature = "measure")]
        cx.loop_late.with(|m| if i > *m { *m = i });
    }
    rsk::debug(&[b'B']);
}
