//! Host tests of what the hardware does while no Job of the Partition has
//! its state (audit of 2026-12-22, findings H1 and H2), over the model of
//! `board_model`: the Tasks' real bodies (`on_pace`, `on_control`) and the
//! real driver on a timer that outlives a restart and the safe state.
//!
//! H1: a restart of the Partition with a Pace, or the end of a pulse, due
//! before `control`'s first Job. Until the fix the `pace` Job released by
//! that pulse ran on the zeroed state, a second pulse followed at once, and
//! nothing paced again.
//!
//! H2: the safe state, in which no Job runs. Until the fix the timer and
//! its channels went on, and a start compare left behind the counter set
//! its pin when the counter came round, 53.7 minutes later.

use super::*;
use crate::board::{Hard, Safe};
use pm_hw::Outputs;

/// `control`'s period and `pace`'s minimum inter-arrival time, µs.
const PERIOD: u64 = 20_000;
/// From an end flag to the `pace` Job it releases, µs.
const PACE_LAG: u64 = 100;

/// The Kernel's restart of the Partition: the statics zeroed, the board as
/// it was (in this model the hardware is a field of the board's words, and
/// is carried over).
fn restart(t: &mut Timing) {
    let hard = t.board.hard;
    *t = Timing::new();
    t.board.hard = hard;
}

/// Runs the Partition over the model from a reset of the board until the
/// Kernel's instant `until`: `control` every 20 ms from `first`, its first
/// Job `late` µs behind its Release (the Paces are armed from that Job's
/// reading of the present, so this is where they fall between the Jobs
/// after it), `pace` 100 µs after an end flag unless its source is masked
/// (the interrupt is a level: a flag left set releases the Task again when
/// the mask ends), and a restart of the Partition at `restart_at`, which
/// also drops the pending Release. Returns the Resource, the hardware in
/// its board's words.
fn run(first: u64, late: u64, restart_at: Option<u64>, until: u64) -> Timing {
    assert!(late < PERIOD);
    let mut t = Timing::new();
    let mut next_control = first + late;
    let mut jobs = 0u64;
    let mut masked_until = 0u64;
    let mut pace_at: Option<u64> = None;
    let mut restarted = false;
    let inbox = Inbox::none();
    loop {
        t.board.hard.tick();
        let k = t.board.hard.k;
        if k >= until {
            break;
        }
        if let (Some(r), false) = (restart_at, restarted) {
            if k >= r {
                restart(&mut t);
                pace_at = None;
                restarted = true;
            }
        }
        let line = t.board.hard.end_ev[0] || t.board.hard.end_ev[1];
        if line && k >= masked_until && pace_at.is_none() {
            pace_at = Some(k + PACE_LAG);
            masked_until = k + PERIOD;
        }
        if pace_at.is_some_and(|p| k >= p) {
            pace_at = None;
            t.on_pace();
        }
        if k >= next_control {
            jobs += 1;
            next_control = first + jobs * PERIOD;
            let _ = t.on_control(&inbox);
        }
    }
    t
}

#[test]
fn a_restart_with_a_pace_due_before_the_first_job_of_control() {
    let mut cases = 0;
    for (first, late) in [(400u64, 7_000u64), (1_500, 13_000)] {
        // The run without a restart: the set's interval, the pulse's
        // width, and where the Paces fall.
        let regular = run(first, late, None, 9_000_000).board.hard;
        assert!(regular.rises(1).count() >= 9);
        let pace_of = |n: usize| regular.rises(1).nth(n).unwrap();
        let interval = pace_of(1) - pace_of(0);
        let mut n = 1;
        while n < regular.rises(1).count() {
            assert_eq!(pace_of(n) - pace_of(n - 1), interval, "the run without a restart is not regular");
            n += 1;
        }
        let (rise, fall) = regular.pulses(1).next().unwrap();
        let width = fall - rise;
        for n in [2usize, 5, 7] {
            let pace = pace_of(n);
            // `control`'s last Job before that Pace.
            let job = first + (pace - first) / PERIOD * PERIOD;
            // The restart 1 ms after that Job, the Pace still to come; and
            // 100 µs into its pulse, the pulse's end still to come. Each
            // where the pulse ends before `control`'s next Job (whose
            // `configure` would end it).
            let whole = pace + width + PACE_LAG < job + PERIOD;
            for (at, applies) in [(job + 1_000, whole && job + 1_000 < pace), (pace + 100, whole)] {
                if !applies {
                    continue;
                }
                cases += 1;
                let end = 30_000_000;
                let t = run(first, late, Some(at), end);
                let h = &t.board.hard;
                // The Pace of the incarnation before is the hardware's: it
                // is delivered, whole, as every pulse of the run is.
                assert!(h.rises(1).any(|r| r == pace), "restart at {at}: the Pace due at {pace} was not delivered");
                for (rise, fall) in h.pulses(1) {
                    assert_eq!(fall - rise, width, "restart at {at}, Pace due at {pace}: the pulse at {rise}");
                }
                // No pulse follows it at once, and pacing goes on to the
                // end of the run: each interval is the set's, the one
                // across the restart longer by `control`'s period at most
                // and what an arming can be moved by.
                let mut last = None;
                for rise in h.rises(1) {
                    if let Some(before) = last {
                        let d: u64 = rise - before;
                        assert!(d >= interval - 2, "restart at {at}, Pace due at {pace}: a Pace at {rise}, {d} µs after the one before");
                        assert!(d <= interval + PERIOD + 1_000, "restart at {at}, Pace due at {pace}: {d} µs without a Pace before {rise}");
                    }
                    last = Some(rise);
                }
                let last = last.unwrap();
                assert!(end - last <= interval + PERIOD + 1_000, "restart at {at}, Pace due at {pace}: pacing stopped at {last}");
                // Nothing of the incarnation before is in the state.
                assert!(t.started && !t.state.chamber[1].unconfirmed);
                assert_eq!((t.counts.too_late, t.counts.late), (0, 0), "restart at {at}, Pace due at {pace}");
            }
        }
    }
    assert_eq!(cases, 12, "the cases that had the window");
}

/// A Job of `pace` before `control`'s first Job changes nothing and reads
/// nothing: the report stays in the timer.
#[test]
fn pace_before_the_first_job_of_control_changes_nothing() {
    let mut t = run(400, 0, None, 1_500_000);
    // The timer as a pulse's end left it, on a Partition that has restarted.
    restart(&mut t);
    t.board.hard.start_ev[1] = true;
    t.board.hard.end_ev[1] = true;
    let k = t.board.hard.k;
    t.on_pace();
    assert!(!t.started && t.state == State::POWER_ON_RESET && t.driver == Timing::new().driver);
    assert_eq!((t.written, t.counts.too_late, t.counts.moved, t.counts.late), (0, 0, 0, 0));
    assert!(t.board.hard.start_ev[1] && t.board.hard.end_ev[1], "the report was read before the start");
    assert_eq!(t.board.hard.k, k, "the hardware was accessed before the start");
}

/// `control`'s first Job starts from the Power-On Reset State with nothing
/// to come from the hardware layer, whatever the Resource held.
#[test]
fn the_first_job_of_control_starts_from_nothing() {
    let mut t = Timing::new();
    t.state.chamber[1].unconfirmed = true;
    t.state.chamber[1].pending = pm_core::Pending::at(Micros(5));
    t.driver.armed = [true, true];
    t.driver.forced[0] = true;
    t.driver.owed[1] = 1;
    t.init();
    assert!(t.started);
    assert_eq!((t.driver.armed, t.driver.forced, t.driver.owed), ([false; 2], [false; 2], [0; 2]));
    assert!(!t.state.chamber[1].unconfirmed && !t.state.chamber[1].pending.armed && !t.state.chamber[0].pending.armed);
}

/// With no Job running from the Kernel's instant `stop` on: the longest a
/// pin is high, µs, over three rounds of the counter.
fn longest_high_after(h: &mut Hard, stop: u64) -> u64 {
    let end = h.k + 3 * (1u64 << 32);
    let mut longest = 0;
    let mut rose = [None::<u64>; 2];
    for i in 0..2 {
        if h.pin[i] {
            rose[i] = Some(stop);
        }
    }
    while h.k < end {
        let was = h.pin;
        h.to_next_compare();
        for i in 0..2 {
            if h.pin[i] && !was[i] {
                rose[i] = Some(h.k);
            }
            if !h.pin[i] && was[i] {
                let d = h.k - rose[i].take().unwrap_or(stop);
                if d > longest {
                    longest = d;
                }
            }
        }
    }
    for r in rose.into_iter().flatten() {
        if h.k - r > longest {
            longest = h.k - r;
        }
    }
    longest
}

#[test]
fn the_pins_stay_low_in_the_safe_state() {
    for stop in [10_010_000u64, 45_000_000] {
        // What the board did until the fix (so that this test cannot pass
        // on a model that would never show the fault): with no Job
        // running, a pin is high for minutes when the counter comes round.
        let mut h = run(400, 0, None, stop).board.hard;
        let edges = h.edge_count;
        assert!(longest_high_after(&mut h, stop) > 60_000_000, "the model does not show the fault of finding H2");
        assert!(h.edge_count > edges);

        // The safe state's sequence at the same instant.
        let mut h = run(400, 0, None, stop).board.hard;
        let edges = h.edge_count;
        pm_hw::make_safe(&mut Safe(&mut h));
        assert_eq!(h.pin, [false; 2]);
        assert!(h.stopped && h.start_off == [true; 2] && h.end_off == [true; 2]);
        assert_eq!(longest_high_after(&mut h, stop), 0);
        assert_eq!(h.edge_count, edges, "a pin moved in the safe state");
        assert_eq!(h.pin, [false; 2]);

        // The first step alone: the timer goes on for three rounds of the
        // counter and no pin rises.
        let mut h = run(400, 0, None, stop).board.hard;
        let edges = h.edge_count;
        Safe(&mut h).starts_off();
        assert_eq!(longest_high_after(&mut h, stop), 0);
        assert_eq!(h.edge_count, edges);
    }
}

/// A pulse in progress when the safe state begins ends at its own end
/// compare, whole; a Pace armed and not yet begun is not delivered.
#[test]
fn a_pulse_in_progress_at_the_safe_state_ends_whole() {
    let regular = run(400, 0, None, 4_000_000).board.hard;
    let (rise, fall) = regular.pulses(1).next().unwrap();
    let width = fall - rise;
    let third = regular.rises(1).nth(2).unwrap();
    // 100 µs into the third pulse.
    let stop = third + 100;
    let mut h = run(400, 0, None, stop).board.hard;
    assert!(h.pin[1], "no pulse in progress at {stop}");
    pm_hw::make_safe(&mut Safe(&mut h));
    assert_eq!(h.pulses(1).count(), 3);
    let (rise, fall) = h.pulses(1).nth(2).unwrap();
    assert_eq!(fall - rise, width, "the pulse in progress was cut");
    assert_eq!(longest_high_after(&mut h, stop), 0);
    assert_eq!(h.rises(1).count(), 3);

    // 5 ms before the third Pace: armed, and not delivered.
    let stop = third - 5_000;
    let mut h = run(400, 0, None, stop).board.hard;
    pm_hw::make_safe(&mut Safe(&mut h));
    assert_eq!(longest_high_after(&mut h, stop), 0);
    assert_eq!(h.rises(1).count(), 2);
}

/// A pin that is high with no end compare in force (finding H8's fault, or
/// a pulse set by software) is low when the sequence ends, `PULSE_END` µs
/// after it began at the latest.
#[test]
fn a_pin_left_high_is_low_after_the_wait() {
    let stop = 2_000_000;
    let mut h = run(400, 0, None, stop).board.hard;
    // High by software, its end compare a long way behind the counter.
    h.set(0, true);
    h.end_cc[0] = h.counter().wrapping_sub(1_000_000);
    let k = h.k;
    pm_hw::make_safe(&mut Safe(&mut h));
    assert_eq!(h.pin, [false; 2]);
    let fall = h.falls(0).last().unwrap();
    assert!(fall - k <= pm_hw::PULSE_END as u64, "the pin was high for {} µs of the safe state", fall - k);
    assert_eq!(longest_high_after(&mut h, stop), 0);
}
