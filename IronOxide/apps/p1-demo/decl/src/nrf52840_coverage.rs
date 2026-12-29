//! The Kernel coverage configuration of task 19.5 (feature
//! `nrf52840_coverage`; Verification_Plan section 14): the plain measurement
//! configuration on the `nrf52840_coverage` Target, the same silicon with
//! the Kernel's flash and RAM regions enlarged for the instrumented
//! Kernel's code and counters (`cargo xtask hil --coverage --kernel`).
//! Kept in step with `nrf52840_measure.rs` by hand.
rsk::app! {
    target = nrf52840_coverage, profile = Ravenscar, operating_duration = 3.min(),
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
        // The measurement build (task 19.2, R34.9, R35.4; the Partition crates'
        // `measure` feature): the largest iteration count each bounded loop
        // reached, by loop, reported by the safe state as `loop:part0:<fn>:<label>`.
        state sensor.loop_spin: u32 = 0;
        state sensor.loop_hold: u32 = 0;
        state sensor.loop_late: u32 = 0;
        task control (periodic, period = 10.ms(), offset = 0.ms(), deadline = 10.ms(), budget = 3.ms(),
                      priority = 7, resources = [state, in_cs], raises = [tick]);
        // (pulse 2 ms, filter and sampler 3 ms since the same day: sampler
        // overran its 2 ms at 2.23 ms in the next run.)
        // echo's Budget is 1.5 ms since 2026-11-15: with 1 ms a Job that three
        // of the instrumented Kernel's entries interrupted (each about 250 µs,
        // charged to the interrupted Job, R18.1) overran at 1.06 and 1.08 ms
        // in two of three runs that day (Verification_Plan 7.3).
        task echo (sporadic, signal = tick, mit = 20.ms(), mit_policy = defer, deadline = 20.ms(),
                   budget = 1500.us(), priority = 6);
        task sensor (periodic, period = 20.ms(), offset = 5.ms(), deadline = 20.ms(), budget = 12.ms(),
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
        state log.loop_spin: u32 = 0;
        state log.loop_busy: u32 = 0;
        task log (periodic, period = 40.ms(), deadline = 40.ms(), budget = 6.ms(), priority = 2);
        task pulse (sporadic, binds = GPIOTE, mit = 15.ms(), mit_policy = defer, deadline = 15.ms(),
                    budget = 2.ms(), priority = 4);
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
        state filter.loop_hold: u32 = 0;
        state sampler.loop_spin: u32 = 0;
        // The EasyDMA traffic scenario of R17.4 and R34.5 (task 19.2): SPIM0
        // transfers over these buffers continuously (END_START shortcut) for
        // the whole run; `dma_end` counts the Jobs that found a transfer
        // ended since the last, `dma_after_stop` the restarts after which a
        // transfer still ran once the Kernel had stopped the peripheral (R17.6).
        state sampler.tx: rsk::DmaBuf<64> = rsk::DmaBuf::new();
        state sampler.tx_held: rsk::DmaHeld = rsk::DmaHeld::none();
        state sampler.rx: rsk::DmaGuarded<64> = rsk::DmaGuarded::new();
        state sampler.rx_held: rsk::DmaHeld = rsk::DmaHeld::none();
        state sampler.dma_footprint: u32 = 0;
        state sampler.dma_footprint_1m: u32 = 0;
        state sampler.dma_footprint_125k: u32 = 0;
        state sampler.dma_end: u32 = 0;
        state sampler.dma_after_stop: u32 = 0;
        task filter (periodic, period = 25.ms(), deadline = 25.ms(), budget = 3.ms(), priority = 3, fpu,
                     resources = [stats]);
        // Budget 600 µs here (500 in the plain demo): the first Job of the
        // run starts the EasyDMA traffic scenario (task 19.2; eight Kernel
        // services and the buffers' setup, 25,786 cycles measured), which
        // with the 25 % margin passes the plain Budget by 0.7 % and would
        // have the measured analysis rejected under R28.4.
        // Every Budget is two to three times the plain demo's (control 3 ms,
        // echo 1.5 ms, sensor 12 ms, pulse 2 ms, filter 3 ms, sampler 3 ms):
        // the instrumented Kernel's services, charged to the calling Job, are
        // about three times slower (control's 1 ms Budget overran at 1.24 ms,
        // sampler's 600 µs at the traffic start, 2026-11-06). Not a timing
        // configuration.
        task sampler (periodic, period = 100.ms(), deadline = 100.ms(), budget = 3.ms(),
                      priority = 1, resources = [stats]);
    }
}
