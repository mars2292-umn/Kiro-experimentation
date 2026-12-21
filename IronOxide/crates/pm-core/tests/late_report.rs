//! A Paced report that arrives after later events (the audit's medium
//! finding 44; findings B52 and B53 of 2026-12-04): what `step` does when
//! the report of a Pace that has fired is given only after other events.
//!
//! In a Mode that paces both Chambers the atrial Pace is made pending by
//! the ventricular one. A ventricular Pace accounted at a tick, before its
//! report, makes the atrial Pace pending with nothing armed for it; the
//! report arms it.
//!
//! B52: a second event later than that atrial instant, come before the
//! ventricular report, accounted the atrial Pace as delivered though no
//! compare was armed for it; the atrium was unconfirmed with no report to
//! come and no atrial Pace was armed again (0 atrial Paces in five seconds,
//! run on that date). B53: a change of State that came into force at the
//! ventricular report armed the atrial Pace only if it moved its instant.
//!
//! Since the same day `step` is given the driver's own flags (a report of
//! the Chamber is still to come) and accounts a Pace only where the driver
//! has one. These tests model the driver as far as that flag goes.
#![forbid(unsafe_code)]

use pm_core::*;

fn tick(now: u64) -> Event {
    Event::Tick { now: Micros(now), activity: 0, magnet: false, battery: Battery::Bol, link_up: false }
}

fn chamber(k: usize) -> Chamber {
    if k == 0 { Chamber::A } else { Chamber::V }
}

/// The driver as far as reports go: the instant armed for each Chamber,
/// and whether a Pace of it has fired and is not yet reported.
#[derive(Default)]
struct Driver {
    armed: [Option<u64>; 2],
    unreported: [bool; 2],
}

impl Driver {
    /// A report of the Chamber is still to come (`pm_hw::report_to_come`).
    fn live(&self) -> [bool; 2] {
        [self.armed[0].is_some() || self.unreported[0], self.armed[1].is_some() || self.unreported[1]]
    }

    /// The Chamber's compare fires: its instant.
    fn fire(&mut self, k: usize) -> u64 {
        let at = self.armed[k].take().expect("a compare is armed");
        self.unreported[k] = true;
        at
    }

    /// The next compare to fire, if any.
    fn next(&self) -> Option<(u64, usize)> {
        (0..2).filter_map(|k| self.armed[k].map(|t| (t, k))).min()
    }
}

/// One event given to the step with the driver's flags, and its
/// instructions applied to the driver. A Paced event is the report: the
/// driver has cleared the Chamber's flag before the step sees it.
fn apply(s: &mut State, d: &mut Driver, e: Event) {
    if let Event::Paced { chamber, .. } = e {
        d.unreported[chamber.index()] = false;
    }
    let p = *s.params();
    let (next, arming) = step(&p, s, e, d.live());
    *s = next;
    for (k, x) in [arming.atrial, arming.ventricular].into_iter().enumerate() {
        match x {
            Pace::At { at, .. } => d.armed[k] = Some(at.0),
            Pace::Withdraw => d.armed[k] = None,
            Pace::Keep => {}
        }
    }
}

/// Five seconds with every compare reported at its instant and a tick
/// every 20 ms: the Paces fired (atrial, ventricular).
fn five_seconds(s: &mut State, d: &mut Driver, from: u64) -> (u32, u32) {
    let mut next_tick = from;
    let end = next_tick + 5_000_000;
    let mut paces = [0u32; 2];
    loop {
        match d.next() {
            Some((t, k)) if t <= next_tick => {
                d.fire(k);
                paces[k] += 1;
                apply(s, d, Event::Paced { chamber: chamber(k), at: Micros(t) });
            }
            _ => {
                if next_tick > end {
                    break;
                }
                apply(s, d, tick(next_tick));
                next_tick += 20_000;
            }
        }
    }
    (paces[0], paces[1])
}

fn started() -> (State, Driver) {
    let p = Params { mode: Mode::DDD, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut d = Driver::default();
    apply(&mut s, &mut d, tick(0));
    (s, d)
}

/// DDD with the nominal set, paced from a first tick; the report of the
/// first Pace of Chamber `held` after one second is kept back until two
/// ticks have passed, the second later than the Pace the held one makes
/// pending in the other Chamber; then five seconds of ordinary running.
fn run(held: usize) -> (u32, u32, State) {
    let (mut s, mut d) = started();
    let mut fired = None;
    for _ in 0..20 {
        let (t, k) = d.next().expect("a compare is armed");
        d.fire(k);
        if k == held && t > 1_000_000 {
            fired = Some(t);
            break;
        }
        apply(&mut s, &mut d, Event::Paced { chamber: chamber(k), at: Micros(t) });
    }
    let fired = fired.expect("the held Chamber paced");
    apply(&mut s, &mut d, tick(fired + 10_000));
    assert!(s.chamber[held].unconfirmed, "the tick accounts the Pace that fired");
    let other = s.chamber[1 - held].pending;
    assert!(other.armed);
    apply(&mut s, &mut d, tick(other.at.0 + 10_000));
    apply(&mut s, &mut d, Event::Paced { chamber: chamber(held), at: Micros(fired) });
    let (a, v) = five_seconds(&mut s, &mut d, other.at.0 + 20_000);
    (a, v, s)
}

/// A late atrial report: both Chambers go on pacing (the ventricular
/// compare stays armed through it).
#[test]
fn pacing_goes_on_after_a_late_atrial_report() {
    let (a, v, s) = run(0);
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}

/// A late ventricular report (the sequence of finding B52): the atrial
/// Pace the accounting made pending is not accounted while nothing is
/// armed for it, the report arms it, and both Chambers go on pacing.
#[test]
fn pacing_goes_on_after_a_late_ventricular_report() {
    let (a, v, s) = run(1);
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}

/// A ventricular report missing for two and a half seconds, a tick every
/// 20 ms: the state accounts the Pace that fired and no other (its next
/// instants pass with no compare armed), and once the report is given both
/// Chambers are armed again.
#[test]
fn no_pace_is_accounted_that_no_compare_delivered() {
    let (mut s, mut d) = started();
    // The atrial Pace at its instant, reported; the ventricular one fires and is not reported.
    let ta = d.fire(0);
    apply(&mut s, &mut d, Event::Paced { chamber: Chamber::A, at: Micros(ta) });
    let tv = d.fire(1);
    let mut t = tv + 10_000;
    while t < tv + 2_500_000 {
        apply(&mut s, &mut d, tick(t));
        assert_eq!(d.armed, [None, None], "nothing is armed while the report is missing");
        assert!(s.chamber[1].unconfirmed && !s.chamber[0].unconfirmed);
        assert_eq!(s.chamber[1].last.0, tv, "the last ventricular event is the Pace that fired");
        t += 20_000;
    }
    apply(&mut s, &mut d, Event::Paced { chamber: Chamber::V, at: Micros(tv) });
    assert!(!s.chamber[1].unconfirmed);
    assert!(d.armed[0].is_some() && d.armed[1].is_some(), "the report arms both Chambers: {:?}", d.armed);
}

/// Finding B53: a change of State that comes into force at a ventricular
/// Paced report whose Pace was accounted before the report. Nothing is
/// late here: a tick falls in the 0.4 ms of the ventricular pulse, as the
/// design expects ("Events in the order they happened"), with a programmed
/// set waiting that leaves the rates as they were.
#[test]
fn pacing_goes_on_when_a_change_takes_force_at_an_accounted_ventricular_pace() {
    let (mut s, mut d) = started();
    // The first cycle and the second atrial Pace, each reported at its instant.
    for k in [0, 1, 0] {
        let t = d.fire(k);
        apply(&mut s, &mut d, Event::Paced { chamber: chamber(k), at: Micros(t) });
    }
    // A set is programmed with the same rates (another Mode of both
    // Chambers): it waits for the next timing event, and when it comes into
    // force the atrial Pace's instant is the one the accounting gave.
    apply(&mut s, &mut d, Event::Command(Command::Program(Params { mode: Mode::DDI, ..Params::NOMINAL })));
    assert!(s.change_waiting);
    // The ventricular compare fires; a tick 100 µs into the pulse accounts
    // the Pace; the report comes at the pulse's end.
    let tv = d.fire(1);
    apply(&mut s, &mut d, tick(tv + 100));
    assert!(s.chamber[1].unconfirmed);
    apply(&mut s, &mut d, Event::Paced { chamber: Chamber::V, at: Micros(tv) });
    let (a, v) = five_seconds(&mut s, &mut d, tv + 20_000);
    assert!(a >= 4 && v >= 4, "atrial {a}, ventricular {v}");
    assert!(!s.chamber[0].unconfirmed && !s.chamber[1].unconfirmed);
}

/// Finding B55 (the audit of 2026-12-20, H1): a change of State that comes
/// into force at the report of a Pace already accounted applies the event
/// under the new parameters without recording a second cycle of length
/// zero. With Rate Smoothing down, the next escape interval was the URL
/// interval (500 ms here) where the cycle before was 1 s: the next Pace was
/// pending at 3,500,000 µs with the change and at 4,000,000 µs without it.
fn next_pace_after_an_accounted_pace(mode: Mode, program_between: bool) -> (u64, u32) {
    let c = if mode == Mode::AAI { Chamber::A } else { Chamber::V };
    let k = c.index();
    let set = Params { mode, rate_smoothing_down: 3, url: interval_of_ppm(120), ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: set, ..State::POWER_ON_RESET };
    let mut go = |s: &mut State, e: Event, live: [bool; 2]| {
        let p = *s.params();
        let (n, _) = step(&p, s, e, live);
        *s = n;
    };
    go(&mut s, tick(0), [false, false]);
    go(&mut s, Event::Paced { chamber: c, at: Micros(1_000_000) }, [false, false]);
    go(&mut s, Event::Paced { chamber: c, at: Micros(2_000_000) }, [false, false]);
    if program_between {
        go(&mut s, Event::Command(Command::Program(Params { amplitude: [40, 40], ..set })), [true, true]);
        assert!(s.change_waiting);
    }
    // A tick 100 µs into the pulse accounts the Pace before its report.
    let mut live = [false, false];
    live[k] = true;
    go(&mut s, tick(3_000_100), live);
    assert!(s.chamber[k].unconfirmed);
    go(&mut s, Event::Paced { chamber: c, at: Micros(3_000_000) }, [false, false]);
    assert!(!s.change_waiting);
    (s.chamber[k].pending.at.0, s.last_cycle)
}

#[test]
fn a_change_at_an_accounted_pace_records_no_second_cycle() {
    for mode in [Mode::VVI, Mode::AAI, Mode::DDD] {
        let plain = next_pace_after_an_accounted_pace(mode, false);
        let changed = next_pace_after_an_accounted_pace(mode, true);
        assert_eq!(changed, plain, "{mode:?}");
        assert_eq!(plain, (4_000_000, 1_000_000), "{mode:?}");
    }
}
