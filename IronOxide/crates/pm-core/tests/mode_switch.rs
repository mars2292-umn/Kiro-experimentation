//! A change of Mode from the ventricular-based cycle to a Mode of the
//! atrium alone (audit of 2026-12-20, low: "DDD to AAI makes one A-A
//! interval LRL + AV").
//!
//! A change waits for the next timing event of the Mode in force, which in
//! a Mode that paces the ventricle is a ventricular event. The Mode that
//! comes into force there may be timed by the atrium (AAI, AOO, AAT), whose
//! last event is the one before that ventricular event. Until 2026-12-22
//! the atrial Pace was made pending one escape interval after the
//! ventricular event, so the atrial interval across the change was the
//! escape interval and the AV delay (1,150 ms at the nominal 60 ppm and
//! 150 ms), where PM9.1 has a Pace no later than one LRL interval after the
//! event that starts the interval, and in a Mode of the atrium alone that
//! event is the atrial one (PM9.3).
#![forbid(unsafe_code)]

use pm_core::*;

fn tick(now: u64) -> Event {
    Event::Tick { now: Micros(now), activity: 0, magnet: false, battery: Battery::Bol, link_up: false }
}

/// The driver as far as these tests need it: the instant armed for each
/// Chamber. Every Pace is reported at its instant.
#[derive(Default)]
struct Driver {
    armed: [Option<u64>; 2],
}

fn apply(s: &mut State, d: &mut Driver, e: Event) {
    let p = *s.params();
    let live = [d.armed[0].is_some(), d.armed[1].is_some()];
    let (next, arming) = step(&p, s, e, live);
    *s = next;
    for (k, x) in [arming.atrial, arming.ventricular].into_iter().enumerate() {
        match x {
            Pace::At { at, .. } => d.armed[k] = Some(at.0),
            Pace::Withdraw => d.armed[k] = None,
            Pace::Keep => {}
        }
    }
}

/// Fires the next compare and reports it: (instant, Chamber's index).
fn fire(s: &mut State, d: &mut Driver) -> (u64, usize) {
    let (t, k) = (0..2).filter_map(|k| d.armed[k].map(|t| (t, k))).min().expect("a compare is armed");
    d.armed[k] = None;
    apply(s, d, Event::Paced { chamber: if k == 0 { Chamber::A } else { Chamber::V }, at: Micros(t) });
    (t, k)
}

/// `from` paces three cycles, `to` is programmed after an atrial Pace, and
/// the Paces go on: the atrial instants (the last before the change comes
/// into force, the first two after) and the number of ventricular Paces
/// after it.
fn across(from: Mode, to: Mode) -> ([u64; 3], u32) {
    let old = Params { mode: from, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: old, ..State::POWER_ON_RESET };
    let mut d = Driver::default();
    apply(&mut s, &mut d, tick(0));
    let mut last_a = 0;
    // To the fourth atrial Pace.
    let mut atrial = 0;
    while atrial < 4 {
        let (t, k) = fire(&mut s, &mut d);
        if k == 0 {
            atrial += 1;
            last_a = t;
        }
    }
    apply(&mut s, &mut d, Event::Command(Command::Program(Params { mode: to, ..Params::NOMINAL })));
    assert!(s.change_waiting);
    // The ventricular Pace that ends the AV delay brings the change.
    let (tv, k) = fire(&mut s, &mut d);
    assert_eq!(k, 1);
    assert_eq!(tv, last_a + Params::NOMINAL.fixed_av as u64);
    assert!(!s.change_waiting);
    let mut after = Vec::new();
    let mut ventricular = 0;
    while after.len() < 2 {
        let (t, k) = fire(&mut s, &mut d);
        if k == 0 {
            after.push(t);
        } else {
            ventricular += 1;
        }
    }
    ([last_a, after[0], after[1]], ventricular)
}

#[test]
fn the_atrial_interval_across_a_change_to_a_mode_of_the_atrium_is_the_lrl_interval() {
    let lrl = Params::NOMINAL.lrl as u64;
    for from in [Mode::DDD, Mode::DDI, Mode::DOO] {
        for to in [Mode::AAI, Mode::AOO, Mode::AAT] {
            let ([a0, a1, a2], v) = across(from, to);
            assert_eq!(a1 - a0, lrl, "{from:?} to {to:?}: across the change");
            assert_eq!(a2 - a1, lrl, "{from:?} to {to:?}: the interval after");
            assert_eq!(v, 0, "{from:?} to {to:?}: a Mode of the atrium paces no ventricle");
        }
    }
}

/// Where the atrium's last event is one escape interval old or older at
/// the change (here a Mode that paces the ventricle alone, whose atrium
/// had no event at all), the atrial Pace is one escape interval after the
/// event that brought the change, as before.
#[test]
fn with_no_recent_atrial_event_the_first_atrial_pace_is_one_interval_after_the_change() {
    let lrl = Params::NOMINAL.lrl as u64;
    let old = Params { mode: Mode::VOO, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: old, ..State::POWER_ON_RESET };
    let mut d = Driver::default();
    apply(&mut s, &mut d, tick(0));
    for _ in 0..3 {
        fire(&mut s, &mut d);
    }
    apply(&mut s, &mut d, Event::Command(Command::Program(Params { mode: Mode::AAI, ..Params::NOMINAL })));
    let (tv, k) = fire(&mut s, &mut d);
    assert_eq!(k, 1);
    assert!(!s.change_waiting);
    let (ta, k) = fire(&mut s, &mut d);
    assert_eq!((ta, k), (tv + lrl, 0));
}
