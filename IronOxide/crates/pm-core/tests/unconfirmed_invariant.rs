//! "A Chamber the state holds unconfirmed has a report still to come" (the
//! audit's medium finding 44), as a randomized test of `step` against a
//! model of the pacing driver.
//!
//! The statement was not proven when this test was written (it is since
//! 2026-12-04; see the end of this comment). This test
//! searches for a sequence that breaks it: Paced reports delayed by random
//! times, up to a second and a half, Senses of either Chamber at random
//! instants, a tick every 20 ms, Pace-Now commands, in every Mode that
//! paces. The driver's model: an armed compare fires at its instant; a
//! fired Pace stays to be reported until its report is given; an arming of
//! a Chamber whose pulse is unreported is refused (`Armed::TooLate`), an
//! arming in the past is a forced pulse (`Armed::Late`), a withdrawal
//! after the start is too late. Before 2026-12-04 the sequence of finding
//! B52 broke the statement; this test finds that sequence in the old
//! `step` within the first seeds (checked once by hand). The second test,
//! with the State machine exercised, found finding B53 (a change of State
//! in force at a ventricular report whose Pace had been accounted).
//!
//! 2026-12-06: the statement above is proven since 2026-12-04 (the step is
//! handed the driver's flags; docs/verification_plan.md, "Finding 44
//! proven"), and is part of the declared invariant of `timing`. The search
//! stays as a check of the stronger invariant (`holds`: a Pace the step
//! could account has a report to come), with two
//! checks added on that date: in a Mode that paces the ventricle an atrial
//! Pace is pending only with a ventricular one, and an armed compare is at
//! the instant the state has pending.
//!
//! 2026-12-11: the stronger invariant and the first of the two checks are
//! proven by the App_Prover (`paces_inv` of the Therapy_Partition,
//! `pm_core::pair_inv`); the second, about the compare's instant, is not.
//! The search stays as a test of both against a driver's model.
#![forbid(unsafe_code)]

use pm_core::*;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The driver as far as reports go, per Chamber.
#[derive(Clone, Copy, Default)]
struct Line {
    /// A start compare armed for this instant.
    armed: Option<u64>,
    /// A Pace that fired at this instant, to be reported at `report_at`.
    fired: Option<(u64, u64)>,
}

impl Line {
    fn report_to_come(&self) -> bool {
        self.armed.is_some() || self.fired.is_some()
    }
}

fn chamber(k: usize) -> Chamber {
    if k == 0 { Chamber::A } else { Chamber::V }
}

/// One event given to the step, and its instructions applied to the lines.
fn apply(s: &mut State, lines: &mut [Line; 2], now: u64, rng: &mut Rng, e: Event) {
    let p = *s.params();
    let (next, arming) = step(&p, s, e, [lines[0].report_to_come(), lines[1].report_to_come()]);
    *s = next;
    for (k, x) in [arming.atrial, arming.ventricular].into_iter().enumerate() {
        match x {
            Pace::Keep => {}
            Pace::Withdraw => {
                // Too late once the pulse has started.
                lines[k].armed = None;
            }
            Pace::At { at, .. } => {
                if lines[k].fired.is_some() {
                    // `Armed::TooLate`: the pulse in progress stands.
                } else if at.0 <= now {
                    // `Armed::Late`: a forced pulse, now.
                    lines[k].armed = None;
                    lines[k].fired = Some((now, now + delay(rng)));
                    *s = rearmed(s, chamber(k), Micros(now));
                } else {
                    lines[k].armed = Some(at.0);
                }
            }
        }
    }
}

/// How long after a Pace its report is given: mostly within a millisecond,
/// sometimes tens of milliseconds, now and then up to a second and a half.
fn delay(rng: &mut Rng) -> u64 {
    match rng.below(20) {
        0 => 100_000 + rng.below(1_400_000),
        1 | 2 => 1_000 + rng.below(60_000),
        _ => 100 + rng.below(900),
    }
}

fn holds(s: &State, lines: &[Line; 2]) -> bool {
    (0..2).all(|k| { let acc = s.chamber[k].pending.armed && !s.chamber[k].unconfirmed && !(k == 0 && s.chamber[1].unconfirmed); !(s.chamber[k].unconfirmed || acc) || lines[k].report_to_come() })
}

fn any_mode(rng: &mut Rng) -> Mode {
    let base = [Mode::OFF, Mode::AOO, Mode::VOO, Mode::DOO, Mode::AAI, Mode::VVI, Mode::AAT, Mode::VVT, Mode::VDD, Mode::DDI, Mode::DDD, Mode::OAO, Mode::OVO, Mode::ODO][rng.below(14) as usize];
    Mode { adaptive: rng.below(3) == 0, ..base }
}

fn run(mode: Mode, seed: u64, events: usize, commands: bool) {
    let p = Params { mode, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut lines = [Line::default(); 2];
    let mut rng = Rng(seed | 1);
    let mut now = 0u64;
    let mut next_tick = 0u64;
    let mut magnet = false;
    let mut battery = Battery::Bol;
    for n in 0..events {
        // The next instant something happens: a tick, a compare, a report,
        // or a Sense at a random instant before those.
        let mut t = next_tick;
        for l in lines.iter() {
            if let Some(a) = l.armed {
                t = t.min(a);
            }
            if let Some((_, r)) = l.fired {
                t = t.min(r);
            }
        }
        let t = t.max(now);
        let sense = rng.below(12) == 0 && t > now + 1;
        if sense {
            now += 1 + rng.below(t - now - 1);
            let k = rng.below(2) as usize;
            apply(&mut s, &mut lines, now, &mut rng, Event::Sense { chamber: chamber(k), at: Micros(now), edges: 1 });
        } else {
            now = t;
            // Compares fire without software.
            for l in lines.iter_mut() {
                if let Some(a) = l.armed {
                    if a <= now {
                        l.armed = None;
                        l.fired = Some((a, a + delay(&mut rng)));
                    }
                }
            }
            // The reports that are due, the earlier Pace first, as `pace` gives them.
            let mut due: Vec<(u64, usize)> = (0..2).filter_map(|k| lines[k].fired.filter(|f| f.1 <= now).map(|f| (f.0, k))).collect();
            due.sort();
            for (_, k) in &due {
                lines[*k].fired = None;
            }
            for (at, k) in due {
                apply(&mut s, &mut lines, now, &mut rng, Event::Paced { chamber: chamber(k), at: Micros(at) });
            }
            if now >= next_tick {
                if rng.below(400) == 0 {
                    apply(&mut s, &mut lines, now, &mut rng, Event::Command(Command::PaceNow));
                }
                if commands && rng.below(150) == 0 {
                    let set = Params { mode: any_mode(&mut rng), lrl: interval_of_ppm(50 + 10 * rng.below(8) as u32), ..Params::NOMINAL };
                    let c = match rng.below(6) {
                        0 | 1 => Command::Program(set),
                        2 => Command::StartTemporary(set),
                        3 => Command::StepTemporary(set),
                        4 => Command::EndTemporary,
                        _ => Command::MagnetResponse(rng.below(2) == 0),
                    };
                    apply(&mut s, &mut lines, now, &mut rng, Event::Command(c));
                }
                if commands && rng.below(300) == 0 {
                    magnet = !magnet;
                }
                if commands && rng.below(500) == 0 {
                    battery = [Battery::Bol, Battery::Ern, Battery::Ert][rng.below(3) as usize];
                }
                let activity = if commands { rng.below(8) as u8 } else { 0 };
                let link_up = commands && rng.below(2) == 0;
                apply(&mut s, &mut lines, now, &mut rng, Event::Tick { now: Micros(now), activity, magnet, battery, link_up });
                next_tick += 20_000;
            }
        }
        // 2026-12-06, two more checks, toward "pacing goes on" (proven 2026-12-11, but for the compare's instant):
        // what an induction over the Jobs would need besides `holds`, and
        // that a compare armed for a Pace the step could account is at the
        // instant the state has the Pace pending.
        let q = *s.params();
        assert!(
            !(q.mode.paces(Chamber::V) && s.chamber[0].pending.armed) || s.chamber[1].pending.armed,
            "{mode:?}, seed {seed}, event {n}, instant {now}: an atrial Pace pending with no ventricular Pace pending in {:?}",
            q.mode,
        );
        for k in 0..2 {
            let accountable = s.chamber[k].pending.armed && !s.chamber[k].unconfirmed && !(k == 0 && s.chamber[1].unconfirmed);
            if let (true, Some(a)) = (accountable, lines[k].armed) {
                assert!(
                    a == s.chamber[k].pending.at.0,
                    "{mode:?}, seed {seed}, event {n}, instant {now}: Chamber {k} armed at {a}, pending at {}",
                    s.chamber[k].pending.at.0,
                );
            }
        }
        assert!(
            holds(&s, &lines),
            "{mode:?}, seed {seed}, event {n}, instant {now}: unconfirmed {:?} with no report to come (armed {:?}, fired {:?})",
            [s.chamber[0].unconfirmed, s.chamber[1].unconfirmed],
            [lines[0].armed, lines[1].armed],
            [lines[0].fired, lines[1].fired],
        );
    }
}

#[test]
fn an_unconfirmed_chamber_has_a_report_to_come() {
    for mode in [Mode::DDD, Mode::DDI, Mode::VDD, Mode::DOO, Mode::VVI, Mode::AAI, Mode::VOO, Mode::AOO, Mode::AAT, Mode::VVT] {
        for seed in 1..=40u64 {
            run(mode, seed * 0x9E37_79B9, 6_000, false);
        }
    }
}

/// The same with the State machine exercised: parameter sets programmed in
/// any Mode (rate-adaptive ones among them), temporary pacing started,
/// stepped and ended, the magnet response programmed, the magnet applied
/// and removed, the battery's state changed, the activity varied.
#[test]
fn an_unconfirmed_chamber_has_a_report_to_come_across_changes_of_state() {
    for mode in [Mode::DDD, Mode::VVI, Mode::AAI, Mode::DDI, Mode::VDD] {
        for seed in 1..=300u64 {
            run(mode, seed * 0x85EB_CA6B, 8_000, true);
        }
    }
}
