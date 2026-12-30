//! One beat, one recorded cardiac cycle (audit of 2026-12-22, finding H5).
//!
//! The state keeps the length of the last cardiac cycle of the Chamber
//! that times the Mode; Rate Smoothing and the Dynamic AV Delay are
//! computed from it. A Pace that comes inside the refractory period the
//! Chamber's last event began is not a new beat: it belongs to the beat of
//! that event, and the record of the cycles is not written a second time.
//!
//! Three ways a Pace follows another event of its Chamber at once:
//!
//! - a Sense falls so shortly before a due Pace that its Job cannot
//!   withdraw the compare (design PD-04): both reach the step, the Sense
//!   first (the audit's case);
//! - the triggered response (PM5.4): the Pace is made by the Sense;
//! - a Pace the step had accounted is reported at another instant, because
//!   the hardware layer moved the arming.
//!
//! Until 2026-12-29 the Pace was recorded in each as a cardiac cycle of the
//! distance between the two (0.2 ms in the audit's run), and Rate Smoothing
//! Down held the next interval at the URL interval and let it grow back by
//! its percentage per beat.
#![forbid(unsafe_code)]

use pm_core::*;

fn tick(now: u64) -> Event {
    Event::Tick { now: Micros(now), activity: 0, magnet: false, battery: Battery::Bol, link_up: false }
}

fn chamber_of(mode: Mode) -> Chamber {
    if mode == Mode::AAI || mode == Mode::AAT { Chamber::A } else { Chamber::V }
}

/// LRL 60, URL 120, Rate Smoothing Down 3 %: the audit's set.
fn set(mode: Mode) -> Params {
    Params { mode, rate_smoothing_down: 3, url: interval_of_ppm(120), ..Params::NOMINAL }
}

fn go(s: &mut State, e: Event, live: [bool; 2]) -> Arming {
    let p = *s.params();
    let (n, a) = step(&p, s, e, live);
    *s = n;
    a
}

/// Paced at 1 s, 2 s; then the events of `third`, which end with a Pace
/// near 3 s; then every Pace at its pending instant, twelve times. Returns
/// the cycle recorded after the events of `third`, and the intervals of
/// the Paces that follow, from the Pace near 3 s.
fn run(mode: Mode, third: impl FnOnce(&mut State, Chamber) -> u64) -> (u32, Vec<u64>) {
    let c = chamber_of(mode);
    let k = c.index();
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: set(mode), ..State::POWER_ON_RESET };
    go(&mut s, tick(0), [false, false]);
    go(&mut s, Event::Paced { chamber: c, at: Micros(1_000_000) }, [false, false]);
    go(&mut s, Event::Paced { chamber: c, at: Micros(2_000_000) }, [false, false]);
    assert_eq!(s.chamber[k].pending.at.0, 3_000_000);
    let mut last = third(&mut s, c);
    let recorded = s.last_cycle;
    let mut intervals = Vec::new();
    for _ in 0..12 {
        let at = s.chamber[k].pending.at.0;
        assert!(s.chamber[k].pending.armed);
        go(&mut s, Event::Paced { chamber: c, at: Micros(at) }, [false, false]);
        intervals.push(at - last);
        last = at;
    }
    (recorded, intervals)
}

/// The audit's run: a Sense at 2.9998 s, too late to stop the Pace due at
/// 3.0 s. The Sense ends a cycle of 999.8 ms; the Pace 0.2 ms later is the
/// same beat. Every interval after it is the LRL interval (the audit's run
/// gave 500, 515, 530 ms and so on).
#[test]
fn a_pace_just_after_a_sense_is_no_cardiac_cycle() {
    for mode in [Mode::VVI, Mode::AAI] {
        let (recorded, intervals) = run(mode, |s, c| {
            let k = c.index();
            let mut live = [false, false];
            live[k] = true;
            let a = go(s, Event::Sense { chamber: c, at: Micros(2_999_800), edges: 1 }, live);
            // The Sense starts the interval again; the compare fires all the same.
            assert_eq!(a.pace(c), Pace::At { at: Micros(3_999_800), width: set(mode).width[k] }, "{mode:?}");
            assert_eq!(s.last_cycle, 999_800);
            let a = go(s, Event::Paced { chamber: c, at: Micros(3_000_000) }, [false, false]);
            let marker = if k == 0 { a.markers.atrial } else { a.markers.ventricular };
            assert_eq!(marker, Some((Marker::Pace { fused: true }, Micros(3_000_000))), "{mode:?}");
            // The Pace is the Chamber's event: its instant, its refractory period.
            assert_eq!(s.chamber[k].last, Micros(3_000_000));
            assert!(s.chamber[k].last_paced);
            let period = if k == 0 { set(mode).arp } else { set(mode).vrp };
            assert_eq!(s.chamber[k].refractory_until, Micros(3_000_000 + u64::from(period)));
            3_000_000
        });
        assert_eq!(recorded, 999_800, "{mode:?}: the fused Pace was recorded as a cycle");
        assert_eq!(intervals, [1_000_000; 12], "{mode:?}");
    }
}

/// The same with a change of State that takes force at the fused Pace.
#[test]
fn a_change_at_a_pace_just_after_a_sense_records_no_cycle() {
    for mode in [Mode::VVI, Mode::AAI] {
        let (recorded, intervals) = run(mode, |s, c| {
            let mut live = [false, false];
            live[c.index()] = true;
            go(s, Event::Sense { chamber: c, at: Micros(2_999_800), edges: 1 }, live);
            go(s, Event::Command(Command::Program(Params { amplitude: [40, 40], ..set(mode) })), live);
            assert!(s.change_waiting);
            go(s, Event::Paced { chamber: c, at: Micros(3_000_000) }, [false, false]);
            assert!(!s.change_waiting);
            3_000_000
        });
        assert_eq!(recorded, 999_800, "{mode:?}");
        assert_eq!(intervals, [1_000_000; 12], "{mode:?}");
    }
}

/// The triggered response: a Sense at 2.8 s, the Pace it triggers armed
/// one lead later (300 µs here). The beat's cycle is the Sense's, 800 ms;
/// with Rate Smoothing Down 3 % the next interval is 824 ms, then 848.72 ms
/// and so on up to the LRL interval, counted from the Pace.
#[test]
fn a_triggered_pace_is_the_beat_of_its_sense() {
    for mode in [Mode::VVT, Mode::AAT] {
        let (recorded, intervals) = run(mode, |s, c| {
            let k = c.index();
            let mut live = [false, false];
            live[k] = true;
            let a = go(s, Event::Sense { chamber: c, at: Micros(2_800_000), edges: 1 }, live);
            assert_eq!(a.pace(c), Pace::At { at: Micros(2_800_000), width: set(mode).width[k] }, "{mode:?}");
            // The hardware layer arms it a lead after the present.
            *s = rearmed(s, c, Micros(2_800_300));
            go(s, Event::Paced { chamber: c, at: Micros(2_800_300) }, [false, false]);
            assert_eq!(s.chamber[k].last, Micros(2_800_300));
            assert!(s.chamber[k].last_paced);
            2_800_300
        });
        assert_eq!(recorded, 800_000, "{mode:?}: the cycle of a triggered beat");
        assert_eq!(intervals[0], 824_000, "{mode:?}");
        assert!(intervals.windows(2).all(|w| w[0] <= w[1]) && intervals.iter().all(|i| (824_000..=1_000_000).contains(i)), "{mode:?}: {intervals:?}");
        assert_eq!(intervals[11], 1_000_000, "{mode:?}: {intervals:?}");
    }
}

/// A Pace accounted at a tick and reported at another instant than the
/// state had it (the hardware layer moved the arming by 300 µs and the
/// step was not told): the interval restarts from the reported instant,
/// and the cycle recorded when the Pace was accounted stands.
#[test]
fn an_accounted_pace_reported_at_another_instant_records_no_second_cycle() {
    for mode in [Mode::VVI, Mode::AAI] {
        let (recorded, intervals) = run(mode, |s, c| {
            let k = c.index();
            let mut live = [false, false];
            live[k] = true;
            go(s, tick(3_000_400), live);
            assert!(s.chamber[k].unconfirmed);
            assert_eq!(s.last_cycle, 1_000_000);
            go(s, Event::Paced { chamber: c, at: Micros(3_000_300) }, [false, false]);
            assert_eq!(s.chamber[k].last, Micros(3_000_300));
            3_000_300
        });
        assert_eq!(recorded, 1_000_000, "{mode:?}");
        assert_eq!(intervals, [1_000_000; 12], "{mode:?}");
    }
}

/// What is not the same beat: a Pace the state did not expect that comes
/// after the refractory period of the Chamber's last event is a beat of
/// its own, and its cycle is recorded as before. Here a Pace reported
/// 400 ms after a Sense (VRP 320 ms, ARP 250 ms), which the state had
/// pending 1 s after the Sense.
#[test]
fn an_unexpected_pace_after_the_refractory_period_is_a_cycle() {
    for mode in [Mode::VVI, Mode::AAI] {
        let (recorded, _) = run(mode, |s, c| {
            let mut live = [false, false];
            live[c.index()] = true;
            go(s, Event::Sense { chamber: c, at: Micros(2_600_000), edges: 1 }, live);
            assert_eq!(s.last_cycle, 600_000);
            go(s, Event::Paced { chamber: c, at: Micros(3_000_000) }, [false, false]);
            3_000_000
        });
        assert_eq!(recorded, 400_000, "{mode:?}");
    }
}
