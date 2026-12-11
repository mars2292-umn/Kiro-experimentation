//! The App_Declaration of the PACEMAKER experiment's pulse generator
//! (docs/pacemaker/design.md, "Partitions, Tasks and Resources"; task 8.1).
//!
//! Stage E1 declares the Therapy_Partition alone: the Partition `therapy`
//! at Criticality_Level A with the Tasks of Table 2 that belong to it
//! (`pace`, `sense_v`, `sense_a`, `control`) and the Resource `timing`
//! that all four share. `comms` and `diag` come with stages E3 and E5.
//!
//! Two variants, one per Target (PM26.4):
//!
//! - the nRF52840-DK (`src/nrf52840.rs`, cargo feature `nrf52840`): the
//!   five peripherals of Table 1, the three sporadic Tasks bound to
//!   TIMER3, TIMER2 and TIMER1, and the six fixed PPI channels of
//!   "Hardware signal flow", each with its fork;
//! - QEMU (below, the default): the Target has no PPI and one
//!   Partition-ownable timer, so `pace` is bound to that timer and the two
//!   sense Tasks are released by Release_Signals that `control` raises as
//!   it plays a table of Senses (design, "The hardware layer"). It is for
//!   the logic, not for timing claims.
//!
//! The deadlines and the board's Budgets are those tasks 9.2 and 9.8 settled
//! on the measured records (design.md, Table 2 and "Timing Design"): 350 µs
//! for each sporadic Task (the longest Job measured took 234 µs) and
//! deadlines of 2, 3 and 4 ms for `pace`, `sense_v` and `sense_a`. With
//! Budgets of 400 µs the Analyzer's bound for `sense_a` was 36 µs over its
//! 4 ms once the Kernel's fault entry and stubs were measured; 350 µs was
//! the user's decision of 2026-11-23. Since 2026-11-24 they are 450 µs, also
//! by the user's decision: on the stage E3 code a Job of 261 µs with two of
//! the Kernel's timer entries inside it reached 350 µs in DDD and restarted
//! the Partition (findings B36). Since 2026-11-28 the deadlines are 3, 4.5
//! and 6 ms, the user's decision: on the records of that day the Analyzer's
//! bounds were 2.556, 3.976 and 5.424 ms (PM-PAR-15 is 6 ms with them; design,
//! "Other things the runs settled"). Since the evening of that day the
//! Budgets are 500 µs and the deadlines 3, 5 and 7 ms, PM-PAR-15 7 ms, again
//! the user's decision: the campaign's measurement had a Job of `sense_v`
//! of 23,041 cycles, which with the margin of 25 % is above 450 µs (R28.4),
//! and with Budgets of 500 µs the Analyzer's bound for `sense_a` on those
//! records is 6.228 ms. The three responses of the Partition
//! are RESTART_PARTITION (PM23.3), so a Budget set too low restarts pacing.
//! The QEMU variant keeps Budgets of 1 ms: its execution times are the
//! emulator's and are not measured.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(all(feature = "nrf52840", not(any(feature = "nrf52840_sweep", feature = "nrf52840_measure", feature = "nrf52840_rig", feature = "nrf52840_rig_stop", feature = "nrf52840_coverage"))))]
mod nrf52840;
#[cfg(feature = "nrf52840_sweep")]
mod nrf52840_sweep;
#[cfg(all(feature = "nrf52840_measure", not(feature = "nrf52840_sweep")))]
mod nrf52840_measure;
#[cfg(all(feature = "nrf52840_rig", not(any(feature = "nrf52840_sweep", feature = "nrf52840_measure", feature = "nrf52840_rig_stop"))))]
mod nrf52840_rig;
#[cfg(all(feature = "nrf52840_rig_stop", not(any(feature = "nrf52840_sweep", feature = "nrf52840_measure"))))]
mod nrf52840_rig_stop;
#[cfg(all(feature = "nrf52840_coverage", not(any(feature = "nrf52840_sweep", feature = "nrf52840_measure", feature = "nrf52840_rig"))))]
mod nrf52840_coverage;

#[cfg(not(feature = "nrf52840"))]
rsk::app! {
    target = qemu_mps2_an386, profile = Ravenscar, operating_duration = 3000.ms(),
    safe_state = crate::safe_state, log_capacity = 32;

    // A stack of 24 KiB (12 until 2026-11-27): the Link_Checker's bound for
    // the four Tasks of this build is 20,176 bytes once it reads the
    // frames allocated with `sub.w sp, sp, #const` whose immediate has its
    // top bit set (the board's variants: 15,864 of 16 KiB).
    partition therapy (level = A, crate = pacemaker_therapy, code = 64.KiB(), ram = 32.KiB(), stack = 24.KiB(),
                       fault = RESTART_PARTITION, overrun = RESTART_PARTITION, deadline_miss = RESTART_PARTITION,
                       mit_threshold = 10) {
        peripherals = [CMSDK_DUALTIMER];
        // The step function's state, the driver's, the board's own words
        // and the event ring (design: Resource `timing`, Ceiling 7).
        // The declared invariant (2026-11-29): Property P8 as a statement
        // about the state, kept by every Critical_Section (`kept_p8`), and,
        // since 2026-12-04, that a Chamber the state holds unconfirmed has a
        // report still to come in the driver's state (`reports_inv`, the
        // audit's finding 44); and, since 2026-12-11, that every Pace the
        // step could account has one ("pacing goes on", `paces_inv`).
        resource timing: crate::Timing = crate::Timing::new() invariant |t: crate::Timing| !(t.state.pvarp_extended && t.state.pvarp_extended_last_cycle) && crate::reports_inv(t) && crate::paces_inv(t);
        // QEMU only: the Release_Sources of the sense Tasks.
        signal sensed_a;
        signal sensed_v;
        task pace (sporadic, binds = CMSDK_DUALTIMER, mit = 20.ms(), mit_policy = defer, deadline = 3.ms(),
                   budget = 1.ms(), priority = 7, resources = [timing]);
        task sense_v (sporadic, signal = sensed_v, mit = 50.ms(), mit_policy = defer, deadline = 5.ms(),
                      budget = 1.ms(), priority = 6, resources = [timing]);
        task sense_a (sporadic, signal = sensed_a, mit = 50.ms(), mit_policy = defer, deadline = 7.ms(),
                      budget = 1.ms(), priority = 5, resources = [timing]);
        task control (periodic, period = 20.ms(), deadline = 20.ms(), budget = 5.ms(), priority = 4,
                      resources = [timing], raises = [sensed_a, sensed_v]);
    }
}
