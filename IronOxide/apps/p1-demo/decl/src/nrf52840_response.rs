//! The response configuration of the fault-injection suite (task 7.5,
//! R14.11; feature `nrf52840_response`): `nrf52840.rs` over 2 seconds with
//! one Partition declaring each response of the closed sets of R14.5,
//! and the Partition crates' `response` feature injecting, at fixed
//! instants, the faults that trigger them (Verification_Plan 11.4):
//! part0 (level A) RECORD_AND_CONTINUE for a Budget overrun and
//! RECORD_ONLY for a deadline miss, then SAFE_STATE for a fault at 1.9 s;
//! part1 (level C) END_JOB for an overrun and RESTART_PARTITION for a
//! fault; part2 (level B) END_JOB for a fault, END_JOB for an overrun
//! inside a Critical_Section (which escalates to RESTART_PARTITION,
//! R18.4), and STOP_PARTITION for a deadline miss (its Jobs held pending
//! past their deadlines by sensor's 120 ms Job). The rig judges the run
//! from the Kernel's event mirror and the counts; the target's own
//! verdict is only that the report ran.
rsk::app! {
    target = nrf52840, profile = Ravenscar, operating_duration = 2.s(),
    safe_state = crate::report_and_exit, log_capacity = 32;

    partition part0 (level = A, crate = p1_demo_part0, code = 32.KiB(), ram = 32.KiB(), stack = 4.KiB(),
                     fault = SAFE_STATE, overrun = RECORD_AND_CONTINUE, deadline_miss = RECORD_ONLY,
                     mit_threshold = 10) {
        peripherals = [];
        resource state: u32 = 0;
        // Set by sensor around its Critical_Section on `state`, read by control:
        // shared between two Tasks, so a Resource (PR-05), not per-Task state.
        resource in_cs: u32 = 0 invariant |v: u32| v@ <= 1;
        signal tick;
        // Per-Task state (PR-25): the demo's counters, read by the safe state.
        state control.count: u32 = 0;
        state control.blocked: u32 = 0;
        // Tasks 21.2 to 21.4 (the `telemetry` feature of the Partition crates):
        // the Endpoint counters the QEMU configuration declares.
        state control.telemetry_full: u32 = 0;
        state control.pingpong_reps: u32 = 0;
        state control.pingpong_last: u32 = 0;
        state control.telemetry_peer: u32 = 0;
        state control.pingpong_peer: u32 = 0;
        state control.pingpong_rejected: u32 = 0;
        state echo.count: u32 = 0;
        state sensor.count: u32 = 0;
        task control (periodic, period = 10.ms(), offset = 0.ms(), deadline = 10.ms(), budget = 1.ms(),
                      priority = 7, resources = [state, in_cs], raises = [tick]);
        task echo (sporadic, signal = tick, mit = 20.ms(), mit_policy = defer, deadline = 20.ms(),
                   budget = 300.us(), priority = 6);
        task sensor (periodic, period = 20.ms(), offset = 5.ms(), deadline = 20.ms(), budget = 7800.us(),
                     priority = 5, resources = [state, in_cs]);
    }

    partition part1 (level = C, crate = p1_demo_part1, code = 32.KiB(), ram = 32.KiB(), stack = 4.KiB(),
                     fault = RESTART_PARTITION, overrun = END_JOB, deadline_miss = RECORD_ONLY,
                     mit_threshold = 10) {
        peripherals = [GPIOTE, P0];
        // R15.8: LED1 (P0.13), the stimulus input (P1.01) and the response
        // line (P1.10).
        pins = [P0_13, P1_01, P1_10];
        state log.count: u32 = 0;
        state log.telemetry_rx: u32 = 0;
        state log.telemetry_last: u32 = 0;
        state log.pingpong_reqs: u32 = 0;
        state pulse.count: u32 = 0;
        task log (periodic, period = 40.ms(), deadline = 40.ms(), budget = 6.ms(), priority = 2);
        task pulse (sporadic, binds = GPIOTE, mit = 15.ms(), mit_policy = defer, deadline = 15.ms(),
                    budget = 500.us(), priority = 4);
    }

    partition part2 (level = B, crate = p1_demo_part2, code = 32.KiB(), ram = 32.KiB(), stack = 4.KiB(),
                     fault = END_JOB, overrun = END_JOB, deadline_miss = STOP_PARTITION,
                     mit_threshold = 10) {
        peripherals = [SPIM0];
        // R15.8, R17.8: the pins the Kernel connects the Partition's SPI
        // master to (clock, data out, data in; the measurement build's
        // traffic), and no other.
        pins = [P0_14, P0_15, P0_16];
        // A Resource of the Partition's own type with a relational invariant
        // (R46.4, task 17.1): accepted transfers never exceed requested ones.
        resource stats: crate::Stats = crate::Stats::new() invariant |s: crate::Stats| s.ok@ <= s.total@;
        state filter.count: u32 = 0;
        state filter.y: f32 = 0.0;
        state sampler.count: u32 = 0;
        state sampler.dma_ok: u32 = 0;
        state sampler.buf: rsk::DmaBuf<16> = rsk::DmaBuf::new();
        state sampler.held: rsk::DmaHeld = rsk::DmaHeld::none();
        task filter (periodic, period = 25.ms(), deadline = 25.ms(), budget = 800.us(), priority = 3, fpu,
                     resources = [stats]);
        task sampler (periodic, period = 100.ms(), deadline = 100.ms(), budget = 650.us(),
                      priority = 1, resources = [stats]);
    }

    // Tasks 21.2 to 21.5: the QEMU configuration's Endpoints, Protocol, and
    // chain on the board: the response configuration's restart of `part1` at 800 ms shows `control` the peer-state error on each (task 21.4, R42.3; the HIL Partition-restart case).
    endpoint telemetry: u32 { ctl => part0.control validate = crate::validate_rep, sink => part1.log ops = 4 } capacity = 4, payload = 4;
    protocol PingPong {
        rec Loop {
            choice at ctl {
                Req(u32): ctl -> sink;
                Rep(u32): sink -> ctl;
                continue Loop;
            } or {
                Stop(): ctl -> sink;
                end;
            }
        }
    }
    endpoint pingpong: protocol PingPong { ctl => part0.control validate = { Rep = crate::validate_rep }, sink => part1.log ops = 2 } capacity = 1, payload = 8;
    chain telemetry_path { part0.control -> part1.log } deadline = 100.ms();
}
