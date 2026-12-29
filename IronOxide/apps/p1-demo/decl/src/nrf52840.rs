//! The P1 demo on the nRF52840-DK (feature `nrf52840`): the declaration of
//! `lib.rs` with the Target and its peripherals changed, nothing else:
//! Partition 1's `pulse` is released by GPIOTE (an edge on P1.01, driven by
//! the HIL_Rig's stimulus board every 18 ms, task 7.1; before the rig,
//! TIMER1 stood in) and answers on P1.10 for the logic analyzer; it owns
//! GPIOTE and P0. Partition 2 owns SPIM0 for the sampler's EasyDMA
//! request. Kept in step with `lib.rs` by hand; the conformance suite's
//! anchors live in `lib.rs`.
rsk::app! {
    target = nrf52840, profile = Ravenscar, operating_duration = 200.ms(),
    safe_state = crate::report_and_exit, log_capacity = 32;

    partition part0 (level = A, crate = p1_demo_part0, code = 32.KiB(), ram = 32.KiB(), stack = 4.KiB(),
                     fault = RESTART_PARTITION, overrun = RECORD_AND_CONTINUE, deadline_miss = RECORD_ONLY,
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
        state pulse.count: u32 = 0;
        task log (periodic, period = 40.ms(), deadline = 40.ms(), budget = 6.ms(), priority = 2);
        task pulse (sporadic, binds = GPIOTE, mit = 15.ms(), mit_policy = defer, deadline = 15.ms(),
                    budget = 500.us(), priority = 4);
    }

    partition part2 (level = B, crate = p1_demo_part2, code = 32.KiB(), ram = 32.KiB(), stack = 4.KiB(),
                     fault = RESTART_PARTITION, overrun = END_JOB, deadline_miss = RECORD_ONLY,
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
}
