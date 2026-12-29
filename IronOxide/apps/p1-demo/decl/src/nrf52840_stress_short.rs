//! The stress configuration of the fault-injection suite (task 7.5,
//! R18.8, R19.3; feature `nrf52840_stress_short`): `nrf52840.rs` over 3 minutes, the pipeline check
//! with the lower-criticality Partitions misbehaving throughout under
//! the Partition crates' `stress` feature (part1's `log` exceeding its
//! Budget outside a Critical_Section every fourth Job; part2's `filter`
//! holding its Resource for its maximal Critical_Section every Job and
//! exceeding its Budget inside it every eighth, `sampler` exceeding its
//! Budget every second Job) and the stimulus board driving `pulse`'s
//! source at the highest rate it can generate (`hil-stimulus` feature
//! `storm`). The rig checks that every Job of part0 (level A) completes
//! within the WCRT the Analyzer computes and that the source costs one
//! intake per MIT (Verification_Plan 11.4).
//! Outside the schedulability claim (2026-11-05, task 19.2): its Tasks
//! exceed their Budgets and deadlines by design, so its measured analysis
//! supplies the Kernel_Timing_Parameters and interference figures and
//! makes no claim about the set (Verification_Plan 11.11).
rsk::app! {
    target = nrf52840, profile = Ravenscar, operating_duration = 3.min(),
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
        // Budget 750 µs since 2026-12-02 (1 ms until then): the Analyzer's term
        // for deferred dispatch vectors (R29.3) took the analysis's room, and
        // `control`'s measured WCET with its margin is 0.58 ms or less.
        task control (periodic, period = 10.ms(), offset = 0.ms(), deadline = 10.ms(), budget = 750.us(),
                      priority = 7, resources = [state, in_cs], raises = [tick]);
        task echo (sporadic, signal = tick, mit = 20.ms(), mit_policy = defer, deadline = 20.ms(),
                   budget = 350.us(), priority = 6);
        // Budget 6.5 ms since 2026-12-11 (7.8 ms until then): with the records
        // of 2026-12-10 (the register clears of R16.11) and the Δ_dispatch
        // that goes with Δ_hm (R29.3) the set's utilization passed 100 % and
        // the Analyzer computed no WCRT; `sensor`'s measured WCET with its
        // margin is 6.34 ms or less.
        task sensor (periodic, period = 20.ms(), offset = 5.ms(), deadline = 20.ms(), budget = 6500.us(),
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
        // Budget 4 ms here (6 in the plain demo; the Job's 3 ms wait measures
        // 3.2 ms, and the injected 20 ms spins overrun any Budget): with the
        // measured Kernel_Timing_Parameters the set's utilization passed
        // 100 % at 6 ms and the Analyzer computed no WCRT at all; at 4 ms the
        // fixed point exists and part0's WCRTs are the claim of task 19.4.
        task log (periodic, period = 40.ms(), deadline = 40.ms(), budget = 4500.us(), priority = 2);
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
        // Budget 900 µs here (800 until 2026-11-28): the hour-long run of that
        // night measured 41,422 cycles, 51,778 with the margin against 51,200
        // (R28.4); the maximum moves by one timer entry (about 3,700 cycles)
        // from run to run. The short twin carries the same Budget.
        task filter (periodic, period = 25.ms(), deadline = 25.ms(), budget = 900.us(), priority = 3, fpu,
                     resources = [stats]);
        // Budget 900 µs here (500 in the plain demo): the first Job of each
        // incarnation starts the EasyDMA traffic scenario (task 19.2), which
        // the restarts of this configuration repeat every 200 ms, and its
        // measured record with the margin must stay within the Budget for
        // the measured analysis to have a verdict (R28.4; task 19.4). 800 µs
        // until 2026-11-16: the hour-long run on the Kernel with `settle`
        // recorded one Job of 41,133 cycles (37,506 the run before, the mean
        // unchanged), 51,417 with the margin against 51,200.
        task sampler (periodic, period = 100.ms(), deadline = 100.ms(), budget = 900.us(),
                      priority = 1, resources = [stats]);
    }
}
