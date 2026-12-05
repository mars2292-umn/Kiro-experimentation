//! "A Chamber the state holds unconfirmed has a report still to come" (the
//! audit's medium finding 44), as a randomized test of `step` against a
//! model of the pacing driver.
//!
//! The statement is not proven (see docs/verification_plan.md). This test
//! searches for a sequence that breaks it: Paced reports delayed by random
//! times, up to a second and a half, Senses of either Chamber at random
//! instants, a tick every 20 ms, Pace-Now commands, in every Mode that
//! paces. The driver's model: an armed compare fires at its instant; a
//! fired Pace stays to be reported until its report is given; an arming of
//! a Chamber whose pulse is unreported is refused (`Armed::TooLate`), an
//! arming in the past is a forced pulse (`Armed::Late`), a withdrawal
//! after the start is too late. Before 2026-12-04 the sequence of finding
//! B52 broke the statement; this test finds that sequence in the old
//! `step` within the first seeds (checked once by hand).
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
    let (next, arming) = step(&p, s, e);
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
    (0..2).all(|k| !s.chamber[k].unconfirmed || lines[k].report_to_come())
}

fn run(mode: Mode, seed: u64, events: usize) {
    let p = Params { mode, ..Params::NOMINAL };
    let mut s = State { therapy: Therapy::Permanent, programmed: true, permanent: p, ..State::POWER_ON_RESET };
    let mut lines = [Line::default(); 2];
    let mut rng = Rng(seed | 1);
    let mut now = 0u64;
    let mut next_tick = 0u64;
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
                apply(&mut s, &mut lines, now, &mut rng, Event::Tick { now: Micros(now), activity: 0, magnet: false, battery: Battery::Bol, link_up: false });
                next_tick += 20_000;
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
            run(mode, seed * 0x9E37_79B9, 6_000);
        }
    }
}
