//! Host test of the forced pulse that software ends (audit of 2026-12-03;
//! PM9.1, PM25.3): the hardware reports no such pulse, so `control` gives
//! the step its `Paced` event from the driver's own mark. Without that the
//! Chamber stayed unconfirmed and was never armed again.

use super::*;
use pm_hw::{Armed, Disarmed, Fired, HwFault, Sensed};

/// A hardware layer whose first arming is a forced pulse ended by software.
struct Forcing {
    now: u64,
    arms: u32,
    last_arm: u64,
    owed: [bool; 2],
    owed_at: [u64; 2],
}

impl Hw for Forcing {
    fn configure(&mut self) -> Result<(), HwFault> {
        Ok(())
    }
    fn now(&mut self) -> Micros {
        Micros(self.now)
    }
    fn arm(&mut self, chamber: Chamber, start: Micros, _width: u32) -> Armed {
        self.arms += 1;
        self.last_arm = start.0;
        if self.arms == 1 {
            self.owed[chamber.index()] = true;
            self.owed_at[chamber.index()] = self.now;
            return Armed::Late { at: Micros(self.now), timed: false };
        }
        Armed::Ok { at: start, moved: false }
    }
    fn disarm(&mut self, _chamber: Chamber) -> Disarmed {
        Disarmed::Withdrawn
    }
    fn refresh(&mut self, _chamber: Chamber) {}
    fn fired(&mut self) -> Fired {
        Fired { fired: [false; 2], at: [Micros(0); 2] }
    }
    fn owed(&mut self) -> Fired {
        let out = Fired { fired: self.owed, at: [Micros(self.owed_at[0]), Micros(self.owed_at[1])] };
        self.owed = [false; 2];
        out
    }
    fn sensed(&mut self, _chamber: Chamber) -> Option<Sensed> {
        None
    }
    fn magnet(&mut self) -> bool {
        false
    }
    // A report is to come for a pulse this double has owed; every other
    // Pace it is asked to arm is taken as armed.
    fn live(&self) -> [bool; 2] {
        [true, true]
    }
}

#[test]
fn a_forced_pulse_ended_by_software_is_accounted_and_the_chamber_armed_again() {
    let mut t = Timing::new();
    t.state = State { therapy: Therapy::Permanent, programmed: true, permanent: pm_core::Params { mode: pm_core::Mode::VVI, lrl: 1_000_000, ..pm_core::Params::NOMINAL }, ..State::POWER_ON_RESET };
    let mut hw = Forcing { now: 0, arms: 0, last_arm: 0, owed: [false; 2], owed_at: [0; 2] };
    let inbox = Inbox::none();
    let mut forced_at = 0;
    let mut job = 0u64;
    // `control`'s Jobs until the Chamber is armed again, three seconds at most.
    while job < 150 && hw.arms < 2 {
        hw.now = job * 20_000;
        let before = hw.arms;
        let Timing { state, ring, written, drained, marks, counts, link, .. } = &mut t;
        let _ = served(state, ring, written, drained, marks, counts, link, &mut hw, &inbox, None, 0, Battery::Bol);
        if before == 0 && hw.arms == 1 {
            forced_at = hw.now;
        }
        job += 1;
    }
    assert_eq!(t.counts.late, 1);
    // The forced pulse was accounted as the ventricular Pace it was, and
    // the next Pace armed one escape interval after it.
    assert_eq!(hw.arms, 2, "the Chamber was never armed again");
    assert!(!t.state.chamber[1].unconfirmed);
    assert_eq!(hw.last_arm, forced_at + 1_000_000);
}

/// A hardware layer with a ventricular pulse in progress: too late to
/// withdraw, and reported by `fired` only from its end on, once.
struct InProgress {
    now: u64,
    start: u64,
    end: u64,
    flag: bool,
    arms: u32,
}

impl Hw for InProgress {
    fn configure(&mut self) -> Result<(), HwFault> {
        Ok(())
    }
    fn now(&mut self) -> Micros {
        Micros(self.now)
    }
    fn arm(&mut self, _chamber: Chamber, start: Micros, _width: u32) -> Armed {
        if self.flag {
            return Armed::TooLate;
        }
        self.arms += 1;
        Armed::Ok { at: start, moved: false }
    }
    fn disarm(&mut self, chamber: Chamber) -> Disarmed {
        if chamber == Chamber::V && self.flag { Disarmed::TooLate } else { Disarmed::Withdrawn }
    }
    fn refresh(&mut self, _chamber: Chamber) {}
    fn fired(&mut self) -> Fired {
        let mut out = Fired { fired: [false; 2], at: [Micros(0); 2] };
        if self.flag && self.now >= self.end {
            self.flag = false;
            out.fired[1] = true;
            out.at[1] = Micros(self.start);
        }
        out
    }
    fn owed(&mut self) -> Fired {
        Fired { fired: [false; 2], at: [Micros(0); 2] }
    }
    fn sensed(&mut self, _chamber: Chamber) -> Option<Sensed> {
        None
    }
    fn magnet(&mut self) -> bool {
        false
    }
    fn live(&self) -> [bool; 2] {
        [true, true]
    }
}

/// The audit of 2026-12-05, finding 99: a pulse in progress when the
/// battery level is first seen below the trip level is not reported after
/// the level returns. The Job of `control` that trips cannot withdraw it;
/// the pulse ends by itself; the next Job of `control` below the level
/// reads its report and drops it, so that nothing of it is left for the
/// first Job of `pace` above the level, and the state stays the Power-On
/// Reset State with an empty ring.
#[test]
fn a_pulse_in_progress_at_the_trip_is_not_reported_after_it() {
    let mut t = Timing::new();
    t.state = State { therapy: Therapy::Permanent, programmed: true, permanent: pm_core::Params { mode: pm_core::Mode::VVI, lrl: 1_000_000, ..pm_core::Params::NOMINAL }, ..State::POWER_ON_RESET };
    t.state.chamber[1].pending = pm_core::Pending::at(Micros(999_000));
    let mut hw = InProgress { now: 1_000_000, start: 999_000, end: 1_000_400, flag: true, arms: 0 };
    // The Job that first sees the level low, 1 ms into the pulse.
    {
        let Timing { state, ring, written, drained, marks, counts, link, .. } = &mut t;
        trip(state, ring, written, drained, marks, counts, link, &mut hw);
        discard(state, &mut hw);
        assert_eq!((link.tripped, counts.too_late), (1, 1));
    }
    assert!(hw.flag, "the pulse has not ended: its report is still to come");
    // The next Job of `control`, a period later and still below the level.
    hw.now += 20_000;
    {
        let Timing { state, ring, written, drained, marks, counts, link, .. } = &mut t;
        trip(state, ring, written, drained, marks, counts, link, &mut hw);
        discard(state, &mut hw);
    }
    assert!(!hw.flag, "the report was read and dropped below the level");
    // Above the level again: nothing is left to report, and nothing of the
    // pulse is in the state or the ring.
    hw.now += 5_000_000;
    let late = hw.fired();
    assert_eq!(late.fired, [false, false]);
    assert_eq!((t.written, t.drained), (0, 0));
    assert!(t.state.therapy == Therapy::PowerOnReset && !t.state.chamber[1].unconfirmed && !t.state.chamber[1].pending.armed);
    // And a Chamber the step holds unconfirmed keeps its report: `discard`
    // reads nothing then (not a state below the level; the guard's other side).
    let mut hw = InProgress { now: 2_000_000, start: 999_000, end: 1_000_400, flag: true, arms: 0 };
    let mut st = State::POWER_ON_RESET;
    st.chamber[1].unconfirmed = true;
    discard(&st, &mut hw);
    assert!(hw.flag);
}
