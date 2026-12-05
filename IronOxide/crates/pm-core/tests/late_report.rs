//! A Paced report that arrives late (the audit's medium finding 44,
//! 2026-12-04): what `step` does when the report of a Pace that has fired
//! is given only after later events.
//!
//! Finding B52: in a Mode that paces both Chambers the atrial Pace is made
//! pending by the ventricular one. A ventricular Pace accounted at a tick,
//! before its report, makes the atrial Pace pending with nothing armed for
//! it (the report arms it). Until 2026-12-04 a second event later than
//! that atrial instant, come before the ventricular report, accounted the
//! atrial Pace as delivered though no compare was armed for it: the atrium
//! was unconfirmed with no report to come and no atrial Pace was armed
//! again (0 atrial Paces in five seconds, run on that date). And a Chamber
//! whose report was missing past its next instant had that next Pace
//! accounted too, a Pace that never happened. `step` now accounts only a
//! Pace a compare can have delivered.
#![forbid(unsafe_code)]

use pm_core::*;

fn tick(now: u64) -> Event {
    Event::Tick { now: Micros(now), activity: 0, magnet: false, battery: Battery::Bol, link_up: false }
}

/// The compares as the instructions of `step` leave them: the instant
/// armed for each Chamber, if any.
type Compares = [Option<u64>; 2];

fn apply(s: &mut State, drv: &mut Compares, e: Event) {
    let p = *s.params();
    let (next, arming) = step(&p, s, e);
    *s = next;
    for (k, x) in [arming.atrial, arming.ventricular].into_iter().enumerate() {
        match x {
            Pace::At { at, .. } => drv[k] = Some(at.0),
            Pace::Withdraw => drv[k] = None,
            Pace::Keep => {}
        }
    }
}

fn chamber(k: usize) -> Chamber {
    if k == 0 { Chamber::A } else { Chamber::V }
}

/// DDD with the nominal set, paced from a first tick; the report of the
/// first Pace of Chamber `held` after one second is kept back until two
/// ticks have passed, the second later than the Pace the held one makes
/// pending in the other Chamber; then five seconds with every compare
/// reported at its instant and a tick every 20 ms. Returns the Paces armed
/// and fired in those five seconds (atrial, ventricular) and the state.
fn run(held: usize) -> (u32, u32, State) {
    let p = Params { mode: Mode::DDD, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut drv: Compares = [None, None];
    apply(&mut s, &mut drv, tick(0));
    let mut fired = None;
    for _ in 0..20 {
        let (t, k) = (0..2).filter_map(|k| drv[k].map(|t| (t, k))).min().expect("a compare is armed");
        drv[k] = None;
        if k == held && t > 1_000_000 {
            fired = Some(t);
            break;
        }
        apply(&mut s, &mut drv, Event::Paced { chamber: chamber(k), at: Micros(t) });
    }
    let fired = fired.expect("the held Chamber paced");
    apply(&mut s, &mut drv, tick(fired + 10_000));
    assert!(s.chamber[held].unconfirmed, "the tick accounts the Pace that fired");
    let other = s.chamber[1 - held].pending;
    assert!(other.armed);
    apply(&mut s, &mut drv, tick(other.at.0 + 10_000));
    apply(&mut s, &mut drv, Event::Paced { chamber: chamber(held), at: Micros(fired) });
    let mut next_tick = other.at.0 + 20_000;
    let end = next_tick + 5_000_000;
    let mut paces = [0u32; 2];
    loop {
        match (0..2).filter_map(|k| drv[k].map(|t| (t, k))).min() {
            Some((t, k)) if t <= next_tick => {
                drv[k] = None;
                paces[k] += 1;
                apply(&mut s, &mut drv, Event::Paced { chamber: chamber(k), at: Micros(t) });
            }
            _ => {
                if next_tick > end {
                    break;
                }
                apply(&mut s, &mut drv, tick(next_tick));
                next_tick += 20_000;
            }
        }
    }
    (paces[0], paces[1], s)
}

/// A late atrial report: both Chambers go on pacing (the ventricular
/// compare stays armed through it).
#[test]
fn pacing_goes_on_after_a_late_atrial_report() {
    let (a, v, s) = run(0);
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}

/// A late ventricular report (the sequence of finding B52): the report
/// arms the atrial Pace the accounting made pending, and both Chambers go
/// on pacing.
#[test]
fn pacing_goes_on_after_a_late_ventricular_report() {
    let (a, v, s) = run(1);
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}

/// A ventricular report missing for two and a half seconds, a tick every
/// 20 ms: the state accounts the Pace that fired and no other (its next
/// instants pass with no compare armed), and once the report is given both
/// Chambers pace again.
#[test]
fn no_pace_is_accounted_that_no_compare_delivered() {
    let p = Params { mode: Mode::DDD, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut drv: Compares = [None, None];
    apply(&mut s, &mut drv, tick(0));
    // The atrial Pace at its instant, reported; the ventricular one fires and is not reported.
    let ta = drv[0].take().expect("an atrial compare");
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::A, at: Micros(ta) });
    let tv = drv[1].take().expect("a ventricular compare");
    let mut t = tv + 10_000;
    while t < tv + 2_500_000 {
        apply(&mut s, &mut drv, tick(t));
        assert_eq!(drv, [None, None], "nothing is armed while the report is missing");
        assert!(s.chamber[1].unconfirmed && !s.chamber[0].unconfirmed);
        assert_eq!(s.chamber[1].last.0, tv, "the last ventricular event is the Pace that fired");
        t += 20_000;
    }
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::V, at: Micros(tv) });
    assert!(!s.chamber[1].unconfirmed);
    assert!(drv[0].is_some() && drv[1].is_some(), "the report arms both Chambers: {drv:?}");
}

/// Finding B53 (2026-12-04, night): a change of State that comes into force at a
/// ventricular Paced report whose Pace was accounted before the report.
/// Nothing is late here: a tick falls in the 0.4 ms of the ventricular
/// pulse, as the design expects ("Events in the order they happened"), with
/// a programmed set waiting. Returns the atrial and ventricular Paces of
/// the five seconds after, and the state.
fn change_at_an_accounted_ventricular_pace() -> (u32, u32, State) {
    let p = Params { mode: Mode::DDD, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut drv: Compares = [None, None];
    apply(&mut s, &mut drv, tick(0));
    // The first cycle, each Pace reported at its instant.
    let ta = drv[0].take().expect("an atrial compare");
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::A, at: Micros(ta) });
    let tv = drv[1].take().expect("a ventricular compare");
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::V, at: Micros(tv) });
    let ta = drv[0].take().expect("an atrial compare");
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::A, at: Micros(ta) });
    // A set is programmed with the same rates (here another Mode of both
    // Chambers): it waits for the next timing event, and when it comes into
    // force the atrial Pace's instant is the one the accounting gave.
    apply(&mut s, &mut drv, Event::Command(Command::Program(Params { mode: Mode::DDI, ..Params::NOMINAL })));
    assert!(s.change_waiting);
    // The ventricular compare fires; a tick 100 µs into the pulse accounts
    // the Pace; the report comes at the pulse's end, 400 µs after its start.
    let tv = drv[1].take().expect("a ventricular compare");
    apply(&mut s, &mut drv, tick(tv + 100));
    assert!(s.chamber[1].unconfirmed);
    apply(&mut s, &mut drv, Event::Paced { chamber: Chamber::V, at: Micros(tv) });
    let mut next_tick = tv + 20_000;
    let end = next_tick + 5_000_000;
    let mut paces = [0u32; 2];
    loop {
        match (0..2).filter_map(|k| drv[k].map(|t| (t, k))).min() {
            Some((t, k)) if t <= next_tick => {
                drv[k] = None;
                paces[k] += 1;
                apply(&mut s, &mut drv, Event::Paced { chamber: chamber(k), at: Micros(t) });
            }
            _ => {
                if next_tick > end {
                    break;
                }
                apply(&mut s, &mut drv, tick(next_tick));
                next_tick += 20_000;
            }
        }
    }
    (paces[0], paces[1], s)
}

#[test]
fn pacing_goes_on_when_a_change_takes_force_at_an_accounted_ventricular_pace() {
    let (a, v, s) = change_at_an_accounted_ventricular_pace();
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}
