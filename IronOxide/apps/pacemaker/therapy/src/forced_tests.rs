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
