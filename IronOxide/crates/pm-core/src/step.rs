//! The step function (design PD-05, PD-06).
//!
//! Stage E1 (task 6.3): the single-chamber cycle. A Chamber the Mode paces
//! has a Pace pending one escape interval after its last event; the escape
//! interval is the LRL's; a non-refractory Sense in a Mode whose response is
//! I starts the interval again, which inhibits the pending Pace by moving
//! it; a Sense inside the Chamber's refractory period changes nothing.
//!
//! Stage E2, first part (tasks 11.1 and 11.5): the ventricular-based cycle
//! of the Modes that pace the ventricle, and the triggered response.
//!
//! - **The ventricular-based cycle (PM9.2).** A ventricular event at `v`
//!   puts the ventricular Pace at `v + E` and, in a Mode that paces the
//!   atrium, the atrial Pace at `v + E - AV`. An atrial event starts an AV
//!   delay: after an atrial Pace the ventricular Pace is due one paced AV
//!   delay later, after a tracked atrial Sense (response D) one sensed AV
//!   delay later (the paced one less the Sensed AV Delay Offset, PM11.5),
//!   and in neither case later than `v + E`, where it already was: the LRL
//!   interval is never lengthened by an atrial event. An atrial Sense
//!   withdraws the pending atrial Pace in every Mode that senses the atrium;
//!   with response I (DDI) it does no more. Until the ventricular event that
//!   ends it, an AV delay makes every atrial Sense a Refractory sense
//!   (PM11.6).
//! - **The triggered response (PM5.4).** A non-refractory Sense puts a Pace
//!   of its Chamber at the Sense's own instant, which is already past: the
//!   hardware layer then arms it one `LEAD` after the present, the earliest
//!   it can, and reports that instant ([`rearmed`]); the Pace is then a Pace
//!   like any other.
//!
//! Stage E2, second part (tasks 11.2 to 11.4), all in the ventricular-based
//! cycle:
//!
//! - **The dynamic AV delay (PM11.4).** Where it is on, the paced AV delay
//!   of a cycle is the previous cardiac cycle's length (ventricular event to
//!   ventricular event) times the Fixed AV Delay over the LRL interval,
//!   kept between the Minimum Dynamic AV Delay and the Fixed AV Delay; the
//!   Fixed AV Delay until a cycle has been measured.
//! - **The URL (PM10.1, PM10.2).** The ventricular Pace an atrial event
//!   leads to is not put earlier than one URL interval after the last
//!   ventricular event: it is delayed to that instant, not dropped
//!   (Property P1). The LRL's own Pace is one escape interval after the
//!   event and so later still, the URL interval being no longer than the
//!   LRL's in an admitted parameter set (Table 19-5, task 11.6).
//! - **PVARP (PM12.3).** A ventricular event starts it: until it ends an
//!   atrial Sense is a Refractory sense. A ventricular Sense with no atrial
//!   event since the last ventricular event is a PVC; with PVARP Extension
//!   on, the PVARP it starts is longer by the extension, unless the cycle
//!   before was extended (PM12.4, PM12.5; Property P8).
//! - **Ventricular blanking (PM4.5).** In a Mode that paces the atrium and
//!   senses the ventricle, a ventricular Sense within the Ventricular
//!   Blanking interval after an atrial Pace is discarded: nothing is armed
//!   or withdrawn and no Marker is made.
//!
//! The step reads the Mode by its letters, and reads a parameter only in
//! the Modes Table 19-3, as amended by Table 19-4, gives it to (PM5.8): the
//! Dynamic AV Delay and PVARP Extension in the Modes that track, the
//! Sensed AV Delay Offset in DDD. Hysteresis, the sensor rate and the State
//! machine, which this text listed as not delivered until 2026-12-22, are
//! here since tasks 16 and 19 (`escape`, the therapy State's transitions
//! below).
//! In the ventricular-based cycle the atrium's refractory periods are the
//! AV delay and the PVARP; the ARP is the single-chamber atrial Modes'
//! (PM12.2).
//!
//! **What is armed.** The arming the step returns is the difference the
//! event makes to the pending Paces, Chamber by Chamber: a new instant is
//! armed, a Pace no longer pending is withdrawn, an unchanged one is kept.
//! The difference is taken from the `accounted` state, so what accounting
//! itself changed is not armed by the event that happened to find it (a
//! Refractory sense arms nothing, Property P3). It is armed when the Pace
//! that was accounted is reported: a Chamber whose Pace has fired and is
//! not yet reported (`unconfirmed`) is left alone until then, since its
//! compares may not be written while its pulse is in progress, and its
//! `Paced` event arms it from the state; and the report of a ventricular
//! Pace that had been accounted arms the atrial Pace the ventricular event
//! made pending.
//!
//! Only a Pace a compare can have delivered is accounted (`account`,
//! finding B52, 2026-12-04): not the Pace of an unconfirmed Chamber, whose
//! compare is spent, and not the atrial Pace while the ventricle is
//! unconfirmed, which nothing has armed yet.

use crate::event::{Arming, Battery, Command, Event, Marker, Pace};
#[cfg(creusot)]
#[allow(unused_imports)]
use crate::mode::Chambers;
use crate::mode::{Chamber, Response};
// The App_Prover's view operator (`@`) in the contracts below.
#[cfg(creusot)]
#[allow(unused_imports)]
use creusot_std::model::View;

// The contracts (tasks 12.1 and 12.2). Each helper keeps what the step's
// contract states, so that the App_Prover can carry it through:
//
// - Property P4: the therapy State is not changed (the State machine is
//   stage E3; until then no event changes it).
// - Property P8: the PVARP of the present cycle and of the one before are
//   not both extended.
// - Property P2, as far as it is stated without ordering instants on a
//   counter that wraps: in a Mode that paces the ventricle a ventricular
//   Pace stays pending once it is, and a tick makes it so; after a
//   ventricular event it is pending at exactly the event plus the escape
//   interval; likewise the atrial Pace of a Mode that paces the atrium
//   alone.
use crate::mode::Mode;
use crate::params::{interval_of_ppm, Params};
#[cfg(creusot)]
#[allow(unused_imports)]
use crate::state::{allowed, own_of, params_of, same_set, same_timing};
use crate::rate::{fallback_interval, sensor_next, smoothed, interval_of, ATR_COUNT, NOISE_INTERVAL_US};
use crate::state::{AtrPhase, ChamberState, Pending, State, Therapy};
use crate::time::Micros;

/// Property P1 as a statement about a state (investigation of 2026-11-24):
/// a ventricular Pace that is pending is no earlier than the last
/// ventricular event plus the URL interval.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p1_inv(p: Params, st: State) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { st.chamber@[1].seen && st.chamber@[1].pending.armed ==> st.chamber@[1].pending.at.0@ >= crate::time::sum(st.chamber@[1].last, p.url) }
}

/// Property P2's "no later", as a statement about a state before and after
/// something that happened at `t`: in a Mode that paces the ventricle, a
/// ventricular Pace that was pending is pending, no later than it was or
/// no later than `t` plus the escape interval.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p2_rel(p: Params, old: State, new: State, t: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && old.chamber@[1].pending.armed
            ==> new.chamber@[1].pending.armed
                && (new.chamber@[1].pending.at.0@ <= old.chamber@[1].pending.at.0@ || new.chamber@[1].pending.at.0@ <= crate::time::sum_i(t, longest(p)))
    }
}

/// Property P2's "no later" for a Mode that paces the atrium alone: as
/// [`p2_rel`], of the atrial Pace.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p2_rel_a(p: Params, old: State, new: State, t: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        p.mode.paces == Chambers::A && old.chamber@[0].pending.armed
            ==> new.chamber@[0].pending.armed
                && (new.chamber@[0].pending.at.0@ <= old.chamber@[0].pending.at.0@ || new.chamber@[0].pending.at.0@ <= crate::time::sum_i(t, longest(p)))
    }
}

/// Property P2 for the atrium of a Mode that paces both Chambers, as a
/// statement about a state (2026-11-29): while a ventricular Pace is
/// pending, an atrial Pace is pending too or the cycle has had its atrial
/// event. (An atrial event withdraws the atrial Pace, and the ventricular
/// event that ends the cycle makes the next one pending.)
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p2_atrium(p: Params, st: State) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { p.mode.paces == Chambers::Both && st.chamber@[1].pending.armed ==> st.chamber@[0].pending.armed || st.atrial_since_ventricular }
}

/// Property P2's "no later" for the atrium of a Mode that paces both
/// Chambers, of a state before and after something that happened at `t`:
/// where an atrial Pace was pending or the cycle had had its atrial event,
/// an atrial Pace is pending after, no later than it was or no later than
/// `t` plus the longest escape interval, or none is and the cycle has had
/// its atrial event.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p2_rel_ab(p: Params, old: State, new: State, t: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        p.mode.paces == Chambers::Both && (old.chamber@[0].pending.armed || old.atrial_since_ventricular)
            ==> if new.chamber@[0].pending.armed {
                (old.chamber@[0].pending.armed && new.chamber@[0].pending.at.0@ <= old.chamber@[0].pending.at.0@) || new.chamber@[0].pending.at.0@ <= crate::time::sum_i(t, longest(p))
            } else {
                new.atrial_since_ventricular
            }
    }
}

/// Property P2 of a state in which the set `p` came into force at `t`
/// (a change of State): every Pace the Mode has is pending, no later than
/// `t` plus the longest escape interval `p` allows: the ventricular Pace
/// of a Mode that paces the ventricle, the atrial Pace of a Mode that
/// paces the atrium alone, and in a Mode that paces both the atrial Pace
/// unless the event was the cycle's atrial event.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p2_fresh(p: Params, st: State, t: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        ((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> st.chamber@[1].pending.armed && st.chamber@[1].pending.at.0@ <= crate::time::sum_i(t, longest(p)))
            && (p.mode.paces == Chambers::A ==> st.chamber@[0].pending.armed && st.chamber@[0].pending.at.0@ <= crate::time::sum_i(t, longest(p)))
            && (p.mode.paces == Chambers::Both ==> if st.chamber@[0].pending.armed { st.chamber@[0].pending.at.0@ <= crate::time::sum_i(t, longest(p)) } else { st.atrial_since_ventricular })
    }
}

/// What Property P2's bound supposes of a set that comes into force at an
/// atrial event: the Fixed AV Delay is not longer than the longest escape
/// interval (Table 19-1: at most 300 ms against an LRL interval of at
/// least 343 ms).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn av_fits(p: Params) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { p.fixed_av@ <= longest(p) }
}

/// For the App_Prover: no escape interval the set allows is shorter than
/// its URL interval: the URL interval is not longer than the LRL interval
/// and, in a rate-adaptive Mode, not longer than the MSR interval (a
/// sensor rate above the URL is not within Property P1 as it is stated).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn url_floor(p: Params) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { p.url@ <= shortest(p) }
}

/// What Property P1 supposes of the parameters: the URL interval is not
/// longer than any escape interval the set allows ([`url_floor`]; Table
/// 19-5 has URL against LRL for the Modes the URL limits),
/// the Mode paces the ventricle, its Paces are not triggered ones (P1's
/// exception), and a Mode with no response senses nothing (true of every
/// Mode a parameter set can name).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn p1_params(p: Params) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        url_floor(p)
            && (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both)
            && p.mode.response != Response::Triggered
            && (p.mode.response == Response::None ==> p.mode.senses == Chambers::None)
    }
}

/// The instant of an event (a command has none: 0).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn instant_of(e: Event) -> Micros {
    match e {
        Event::Sense { at, .. } => at,
        Event::Paced { at, .. } => at,
        Event::Tick { now, .. } => now,
        Event::Command(_) => Micros(0u64),
    }
}


/// What an instruction for Chamber `c` says of the state it is returned
/// with (audit of 2026-11-29: until then the instructions the step returns
/// had no contract, and the pins follow them, not the state): an arming is
/// of the Pace the state has pending, at its instant; a withdrawal is of a
/// Chamber with none pending.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn armed_as(st: State, c: creusot_std::prelude::Int, x: Pace) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        match x {
            Pace::Keep => true,
            Pace::Withdraw => !st.chamber@[c].pending.armed,
            Pace::At { at, .. } => st.chamber@[c].pending.armed && st.chamber@[c].pending.at == at,
        }
    }
}

/// The instruction `x` for Chamber `c` takes compares that are as `b` has
/// the Chamber pending to how `a` has it (the module's "What is armed"):
/// it is `armed_as` `a`; a Chamber whose Pace has fired and is not yet
/// reported is left alone; a Pace `a` has pending where `b` had none, or
/// had it at another instant, is armed; and a Pace `b` had pending and `a`
/// has not is withdrawn.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn diff_ok(b: State, a: State, c: creusot_std::prelude::Int, x: Pace) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        armed_as(a, c, x)
        && (a.chamber@[c].unconfirmed ==> x == Pace::Keep)
        && (!a.chamber@[c].unconfirmed && a.chamber@[c].pending.armed && !(b.chamber@[c].pending.armed && b.chamber@[c].pending.at == a.chamber@[c].pending.at) ==> x != Pace::Keep)
        && (!a.chamber@[c].unconfirmed && !a.chamber@[c].pending.armed && b.chamber@[c].pending.armed ==> x == Pace::Withdraw)
    }
}

/// A Pace of Chamber `c` the step could account at a later event is to come
/// in the driver (`live`): pending, the Chamber not awaiting its own report,
/// and, for the atrium, the ventricle not awaiting one (the ventricular
/// report is what arms the atrial Pace its accounting made pending).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn armed_or_live(st: State, c: creusot_std::prelude::Int, live: [bool; 2]) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { st.chamber@[c].pending.armed && !st.chamber@[c].unconfirmed && !(c == 0 && st.chamber@[1].unconfirmed) ==> live@[c] }
}

/// The same after a step, of the state returned and the instruction `x`
/// for the Chamber: the Pace is to come already, or the instruction arms
/// it.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn armed_after(st: State, c: creusot_std::prelude::Int, x: Pace, live: [bool; 2]) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { st.chamber@[c].pending.armed && !st.chamber@[c].unconfirmed && !(c == 0 && st.chamber@[1].unconfirmed) ==> live@[c] || x != Pace::Keep }
}

/// [`armed_or_live`] with the Chamber's flag given by itself (2026-12-11;
/// for the contract of `account`, which is handed one flag).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn pace_live(st: State, c: creusot_std::prelude::Int, l: bool) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { st.chamber@[c].pending.armed && !st.chamber@[c].unconfirmed && !(c == 0 && st.chamber@[1].unconfirmed) ==> l }
}

/// "Pacing goes on" (2026-12-11; the stronger form of the audit's finding
/// 44), the fact it needs of a state: in a Mode that paces the ventricle an
/// atrial Pace is pending only with a ventricular one. Without it an
/// accounted atrial Pace could make a ventricular Pace pending where none
/// was, at a Sense or a tick, with the instruction "keep" and so with no
/// compare armed for it. A ventricular event and a tick make the
/// ventricular Pace pending, an atrial event withdraws the atrial one, and
/// Pace-Now withdraws both.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn pair_inv(p: Params, st: State) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && st.chamber@[0].pending.armed ==> st.chamber@[1].pending.armed }
}

/// What [`pair_inv`] supposes of a Mode: it does not pace both Chambers
/// with the triggered response (a triggered atrial Pace would be pending
/// with no ventricular one before the first tick). No Mode a parameter set
/// can name does (`lemma_programmable_single`, `lemma_named_single`): the
/// triggered Modes are AAT and VVT.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn single_m(m: Mode) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { !(m.paces == Chambers::Both && m.response == Response::Triggered) }
}

/// [`single_m`] of every parameter set a state holds: the permanent, the
/// temporary and the staged one, and the one in force.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn sets_single(st: State) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { single_m(st.permanent.mode) && single_m(st.temporary.mode) && single_m(st.staged.mode) && single_m(st.in_force.mode) }
}

/// [`single_m`] of the set a command carries, if it carries one to be put
/// in force (a step of the threshold test takes the amplitudes and the
/// pulse widths of its set and nothing else).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn cmd_single(e: Event) -> bool {
    match e {
        Event::Command(Command::Program(set)) => single_m(set.mode),
        Event::Command(Command::StartTemporary(set)) => single_m(set.mode),
        _ => true,
    }
}

/// The named Modes and sets the step itself puts in force are
/// [`single_m`]: read off their definitions (`mode`'s contract).
#[cfg(creusot)]
#[creusot_std::macros::logic]
#[creusot_std::macros::ensures(single_m(Mode::VVI) && single_m(Mode::VOO) && single_m(Mode::OFF) && single_m(Params::POWER_ON_RESET.mode) && single_m(Params::PACE_NOW.mode) && single_m(Params::ZERO.mode))]
pub fn lemma_named_single() {}

/// Every Mode a parameter set can name is [`single_m`]: the 19 of Table
/// 19-1 and the three sensing-only Modes of a Temporary.
#[cfg(creusot)]
#[creusot_std::macros::logic]
#[creusot_std::macros::ensures(forall<i: creusot_std::prelude::Int> 0 <= i && i < 19 ==> single_m(Mode::PROGRAMMABLE@[i]))]
#[creusot_std::macros::ensures(forall<i: creusot_std::prelude::Int> 0 <= i && i < 3 ==> single_m(Mode::TEMPORARY_ONLY@[i]))]
pub fn lemma_programmable_single() {}

/// The Power-On Reset State: its sets are [`single_m`], nothing is pending
/// in it, no change of State waits, and its own set, in force in it, paces
/// the ventricle.
#[cfg(creusot)]
#[creusot_std::macros::logic]
#[creusot_std::macros::ensures(sets_single(State::POWER_ON_RESET) && !State::POWER_ON_RESET.chamber@[0].pending.armed && !State::POWER_ON_RESET.chamber@[1].pending.armed && !State::POWER_ON_RESET.chamber@[0].unconfirmed && !State::POWER_ON_RESET.chamber@[1].unconfirmed)]
#[creusot_std::macros::ensures(State::POWER_ON_RESET.therapy == Therapy::PowerOnReset && !State::POWER_ON_RESET.in_force_valid && !State::POWER_ON_RESET.change_waiting)]
#[creusot_std::macros::ensures(Params::POWER_ON_RESET.mode.paces == Chambers::V)]
pub fn lemma_por() {}

/// The set in force in a state whose sets are [`single_m`] is.
#[cfg(creusot)]
#[creusot_std::macros::logic]
#[creusot_std::macros::ensures(sets_single(st) ==> single_m(params_of(st).mode))]
pub fn lemma_params_single(st: State) {}

/// No Pace of Chamber `c` is due at `t`: none is pending, or the one
/// pending is later. A state with none due in either Chamber is its own
/// accounted state.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn not_due(st: State, c: creusot_std::prelude::Int, t: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { !st.chamber@[c].pending.armed || crate::time::before(t, st.chamber@[c].pending.at) }
}

/// `refractory`, for the contracts: the period the Chamber's last event
/// started; or, for the atrium in the ventricular-based cycle, an AV delay
/// in progress or the PVARP the last ventricular event started.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn in_refractory(p: Params, st: State, c: creusot_std::prelude::Int, at: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! {
        if c == 0 && (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) {
            st.atrial_since_ventricular || (st.chamber@[1].seen && crate::time::before(at, st.chamber@[0].refractory_until))
        } else {
            st.chamber@[c].seen && crate::time::before(at, st.chamber@[c].refractory_until)
        }
    }
}

/// `blanked`, for the contracts.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn in_blanking(st: State, c: creusot_std::prelude::Int, at: Micros) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { c == 1 && st.chamber@[1].blanked && crate::time::before(at, st.chamber@[1].blanking_until) }
}

/// For the App_Prover: the longest escape interval a parameter set allows:
/// the LRL interval, or the HRL interval where hysteresis makes it longer.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn longest(p: Params) -> creusot_std::prelude::Int {
    use creusot_std::macros::pearlite;
    pearlite! { if p.hrl@ > p.lrl@ { p.hrl@ } else { p.lrl@ } }
}

/// For the App_Prover: the shortest escape interval a parameter set
/// allows: the URL interval, or in a rate-adaptive Mode the MSR interval;
/// the LRL interval where that is shorter still (a set whose URL is below
/// its LRL, which the Modes that do not use the URL may have).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn shortest(p: Params) -> creusot_std::prelude::Int {
    use creusot_std::macros::pearlite;
    pearlite! {
        if p.mode.adaptive {
            // 2026-12-04: with the Atrial Tachycardia Response on, the
            // set can be in Fallback, where the floor is the shorter of
            // the MSR and URL intervals (`escape`).
            if p.atr {
                if p.msr@ < p.url@ {
                    if p.msr@ < p.lrl@ { p.msr@ } else { p.lrl@ }
                } else {
                    if p.url@ < p.lrl@ { p.url@ } else { p.lrl@ }
                }
            } else {
                if p.msr@ < p.lrl@ { p.msr@ } else { p.lrl@ }
            }
        } else {
            if p.url@ < p.lrl@ { p.url@ } else { p.lrl@ }
        }
    }
}

/// For the App_Prover: a parameter set with none of the rate behaviour of
/// stage E4 (no rate adaptation, no hysteresis, no Rate Smoothing, no
/// ATR). For such a set the escape interval is exactly the LRL interval,
/// which the contracts state beside the bounds that hold for every set.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn plain(p: Params) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { !p.mode.adaptive && p.hrl@ == 0 && p.rate_smoothing_up@ == 0 && p.rate_smoothing_down@ == 0 && !p.atr }
}

/// The escape interval in force at `at` (PM9.1; stage E4: PM15, PM16,
/// PM14.6): the LRL interval, or the HRL interval after a Sense where
/// hysteresis is on; the sensor's interval if that is shorter, in a
/// rate-adaptive Mode; the Fallback interval if that is shorter, in ATR
/// Fallback; kept within the Rate Smoothing percentage of the cycle
/// before; and in the end not shorter than the URL interval (the MSR
/// interval in a rate-adaptive Mode) and not longer than the LRL or HRL
/// interval it started from.
#[cfg_attr(creusot, creusot_std::macros::ensures(plain(*p) ==> result == p.lrl))]
#[cfg_attr(creusot, creusot_std::macros::ensures(shortest(*p) <= result@ && result@ <= longest(*p)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!st.hysteresis_active ==> result@ <= p.lrl@))]
#[inline(always)]
fn escape(p: &Params, st: &State, at: Micros) -> u32 {
    let longest = if st.hysteresis_active && p.hrl > p.lrl { p.hrl } else { p.lrl };
    let mut e = longest;
    if p.mode.adaptive && st.sensor_known && st.sensor_interval < e {
        e = st.sensor_interval;
    }
    if p.atr && matches!(st.atr.phase, AtrPhase::Fallback) {
        let f = fallback_interval(p, st.atr.fallback_from, at.elapsed_since(st.atr.fallback_start));
        if f < e {
            e = f;
        }
    }
    if (p.rate_smoothing_up != 0 || p.rate_smoothing_down != 0) && st.cycle_known {
        e = smoothed(e, st.last_cycle, p.rate_smoothing_up, p.rate_smoothing_down);
    }
    // PM14.6 (2026-12-04, the audit's finding): in Fallback the Mode in
    // force is VVIR, and until this date the floor was then the MSR
    // interval alone. A set whose MSR is below the rate Fallback began at
    // (it begins at a tracked rate, up to the URL) dropped to the MSR at
    // once instead of falling in a straight line to the LRL. In Fallback
    // the floor is the shorter of the two intervals; the sensor's own rate
    // is still held to the MSR where it is computed (`sensor_next`).
    let in_fallback = p.atr && matches!(st.atr.phase, AtrPhase::Fallback);
    let shortest = if p.mode.adaptive {
        if in_fallback && p.url < p.msr { p.url } else { p.msr }
    } else {
        p.url
    };
    if e < shortest {
        e = shortest;
    }
    if e > longest {
        e = longest;
    }
    e
}

/// The modifiers of a Pace at the end of the escape interval that the
/// event at `from` began in the state `st` (PM18.5; `record::modifier`):
/// what made that interval what it was, in the order [`escape`] composes
/// it. A hysteresis Pace: the interval was the HRL's. A sensor-rate Pace:
/// the sensor's interval was shorter and took its place. A Fallback
/// interval that was shorter still takes the place of both and has no
/// modifier (ATR-FB is an augmentation Marker). Rate Smoothing Up or Down:
/// the smoothing made the interval longer, or shorter, than that.
///
/// It is for the Marker stream and decides nothing of the timing.
///
/// Contract (2026-11-25): a set with none of stage E4's behaviour has no
/// modifier; the value is one of the nine the Markers have (hysteresis or
/// the sensor or neither, with Rate Smoothing Up or Down or neither); and
/// each modifier comes only of what it names: hysteresis of an HRL
/// interval in force, the sensor of a rate-adaptive Mode with a sensor
/// interval, Rate Smoothing of a percentage programmed and a cycle known.
#[cfg_attr(creusot, creusot_std::macros::ensures(plain(*p) ==> result@ == 0))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == 0 || result@ == 1 || result@ == 2 || result@ == 4 || result@ == 5 || result@ == 6 || result@ == 8 || result@ == 9 || result@ == 10))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == 1 || result@ == 5 || result@ == 9 ==> st.hysteresis_active && p.hrl@ > p.lrl@))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == 2 || result@ == 6 || result@ == 10 ==> p.mode.adaptive && st.sensor_known))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ >= 4 ==> (p.rate_smoothing_up@ != 0 || p.rate_smoothing_down@ != 0) && st.cycle_known))]
#[inline(always)]
#[must_use]
pub fn escape_modifiers(p: &Params, st: &State, from: Micros) -> u8 {
    use crate::record::modifier;
    let hysteresis = st.hysteresis_active && p.hrl > p.lrl;
    let mut e = if hysteresis { p.hrl } else { p.lrl };
    let mut m = if hysteresis { modifier::HYSTERESIS } else { 0 };
    if p.mode.adaptive && st.sensor_known && st.sensor_interval < e {
        e = st.sensor_interval;
        m = modifier::SENSOR;
    }
    if p.atr && matches!(st.atr.phase, AtrPhase::Fallback) {
        let f = fallback_interval(p, st.atr.fallback_from, from.elapsed_since(st.atr.fallback_start));
        if f < e {
            e = f;
            m = 0;
        }
    }
    if (p.rate_smoothing_up != 0 || p.rate_smoothing_down != 0) && st.cycle_known {
        let s = smoothed(e, st.last_cycle, p.rate_smoothing_up, p.rate_smoothing_down);
        if s > e {
            m = if m == modifier::SENSOR { modifier::SENSOR + modifier::SMOOTHING_UP } else if m == modifier::HYSTERESIS { modifier::HYSTERESIS + modifier::SMOOTHING_UP } else { modifier::SMOOTHING_UP };
        } else if s < e {
            m = if m == modifier::SENSOR { modifier::SENSOR + modifier::SMOOTHING_DOWN } else if m == modifier::HYSTERESIS { modifier::HYSTERESIS + modifier::SMOOTHING_DOWN } else { modifier::SMOOTHING_DOWN };
        }
    }
    m
}

/// The AV delay after an atrial Pace (PM11.2 to PM11.4): the Fixed AV
/// Delay; or, where the delay is dynamic and a cardiac cycle has been
/// measured, that cycle's length times the Fixed AV Delay over the LRL
/// interval, no shorter than the Minimum Dynamic AV Delay and no longer
/// than the Fixed AV Delay.
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ <= p.fixed_av@))]
#[inline(always)]
const fn paced_av(p: &Params, st: &State) -> u32 {
    // Table 19-3: the delay is dynamic in the Modes that track only.
    if !p.dynamic_av || !p.mode.tracks() || !st.cycle_known || p.lrl == 0 {
        return p.fixed_av;
    }
    // In 64 bits: two 32-bit values' product has room.
    let scaled = st.last_cycle as u64 * p.fixed_av as u64 / p.lrl as u64;
    let lowest = if p.min_dynamic_av < p.fixed_av { p.min_dynamic_av } else { p.fixed_av };
    if scaled >= p.fixed_av as u64 {
        p.fixed_av
    } else if scaled <= lowest as u64 {
        lowest
    } else {
        scaled as u32
    }
}

/// The AV delay after a tracked atrial Sense: the paced one less the Sensed
/// AV Delay Offset (PM11.5).
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ <= p.fixed_av@))]
#[inline(always)]
const fn sensed_av(p: &Params, st: &State) -> u32 {
    // Table 19-3: the offset is DDD's (and DDDR's).
    let offset = if p.mode.uses_sensed_av_offset() { p.sensed_av_offset } else { 0 };
    paced_av(p, st).saturating_sub(offset)
}

/// The escape interval of the atrium in the ventricular-based cycle: from a
/// ventricular event to the atrial Pace, so that the paced AV delay ends
/// one escape interval after the ventricular event.
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ <= longest(*p)))]
#[inline(always)]
fn atrial_escape(p: &Params, st: &State, at: Micros) -> u32 {
    escape(p, st, at).saturating_sub(paced_av(p, st))
}

/// Whether the cycle is the ventricular-based one: the Mode paces the
/// ventricle (PM9.2). Otherwise each paced Chamber is timed from its own
/// events (PM9.3).
#[cfg_attr(creusot, creusot_std::macros::ensures(result == (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both)))]
#[inline(always)]
const fn ventricular_based(p: &Params) -> bool {
    p.mode.paces(Chamber::V)
}

/// Whether the Mode's two Chambers depend on each other: it paces the
/// ventricle and paces or senses the atrium.
#[inline(always)]
const fn coupled(p: &Params) -> bool {
    ventricular_based(p) && (p.mode.paces(Chamber::A) || p.mode.senses(Chamber::A))
}

/// Whether a ventricular Sense now would be a PVC: the Mode senses both
/// Chambers in the ventricular-based cycle, and no atrial event has come
/// since the last ventricular event.
#[inline(always)]
const fn is_pvc(p: &Params, st: &State) -> bool {
    ventricular_based(p) && p.mode.senses(Chamber::A) && st.chamber[Chamber::V.index()].seen && !st.atrial_since_ventricular
}

/// A ventricular event at `v`, paced or sensed (`pvc`: a Sense that is a
/// PVC): the Chamber's last event, the start of the VRP (PM12.1) and of
/// the next escape interval; the end of a cardiac cycle, whose length is
/// kept, of an AV delay and of a blanking interval; in the
/// ventricular-based cycle the start of the PVARP, extended after a PVC
/// unless the cycle before was, and, in a Mode that paces both Chambers,
/// the atrial Pace of the next cycle.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*st).pvarp_extended && (*st).pvarp_extended_last_cycle) ==> !((^st).pvarp_extended && (^st).pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[1].pending.armed && crate::time::sum_i(v, shortest(*p)) <= (^st).chamber@[1].pending.at.0@ && (^st).chamber@[1].pending.at.0@ <= crate::time::sum_i(v, longest(*p)) && (^st).chamber@[1].last == v))]
#[cfg_attr(creusot, creusot_std::macros::ensures(plain(*p) && (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[1].pending.at.0@ == crate::time::sum(v, p.lrl)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!(p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[0] == (*st).chamber@[0]))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(*p) ==> p1_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel(*p, *st, ^st, v)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> p2_rel_a(*p, *st, ^st, t)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[1].seen && (^st).chamber@[1].last == v))]
// PM13.1 and finding B42: a ventricular event begins a noisy cycle of the
// ventricle and, in the ventricular-based cycle, of the atrium too.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[1].noisy && ((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[0].noisy)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.paces == Chambers::Both ==> (^st).chamber@[0].pending.armed && v.0@ <= (^st).chamber@[0].pending.at.0@ && (^st).chamber@[0].pending.at.0@ <= crate::time::sum_i(v, longest(*p))))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_ab(*p, *st, ^st, v)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
// 2026-12-04, night: the function leaves the two unconfirmed flags (for `account`'s clause).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
// 2026-12-11: the staged set is as it was (for `sets_single` through the step).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
// 2026-12-29 (audit of 2026-12-22, finding H5): an event applied once more,
// or a Pace of the beat the Chamber's last event was, leaves the record of
// the cardiac cycle.
#[cfg_attr(creusot, creusot_std::macros::ensures(again ==> (^st).last_cycle == (*st).last_cycle && (^st).cycle_known == (*st).cycle_known))]
#[inline(always)]
fn ventricular_event(p: &Params, st: &mut State, v: Micros, paced: bool, pvc: bool, again: bool) {
    let ch = &mut st.chamber[Chamber::V.index()];
    // `again`: the event was applied already and is applied once more under
    // another set of parameters (`switched`, at the report of a Pace that
    // was accounted), or it is a Pace of the beat the Chamber's last event
    // was (`same_beat`). What an event does once to the record of the cycles
    // is not done again: the cycle's length, ATR's counts and the PVARP
    // Extension's two flags stand as the first application left them
    // (finding B55, 2026-12-20: the cycle was recorded as 0, so Rate
    // Smoothing down gave the URL interval and Dynamic AV its minimum, and
    // ATR counted the event twice).
    if ch.seen && !again {
        st.last_cycle = v.elapsed_since(ch.last);
        st.cycle_known = true;
    }
    ch.seen = true;
    ch.last = v;
    ch.last_paced = paced;
    ch.refractory_until = v.plus(p.vrp);
    ch.blanked = false;
    // A new cycle: noisy until a service after the refractory period is
    // not (PM13.1).
    ch.noisy = true;
    let paces_v = p.mode.paces(Chamber::V);
    if paces_v {
        // PM16.1, PM16.2: a Sense in the Chamber that starts the LRL
        // interval begins hysteresis, a Pace ends it.
        st.hysteresis_active = !paced && p.hrl != 0 && matches!(p.mode.response, Response::Inhibited | Response::Tracked);
    }
    if !again {
        atr_ventricular(p, st, v);
    }
    let e = escape(p, st, v);
    st.chamber[Chamber::V.index()].pending = if paces_v { Pending::at(v.plus(e)) } else { Pending::NONE };
    st.atrial_since_ventricular = false;
    if ventricular_based(p) {
        // Property P8: not in two successive cycles.
        // Table 19-3: PVARP Extension is the tracking Modes'.
        let extend = if again { st.pvarp_extended } else { pvc && p.mode.tracks() && p.pvarp_extension != 0 && !st.pvarp_extended };
        if !again {
            st.pvarp_extended_last_cycle = st.pvarp_extended;
        }
        st.pvarp_extended = extend;
        let pvarp = if extend { p.pvarp.saturating_add(p.pvarp_extension) } else { p.pvarp };
        st.chamber[Chamber::A.index()].refractory_until = v.plus(pvarp);
        // The atrium's cycle begins here too: noisy until a service after
        // the PVARP is not (PM13.1). Without this an atrial line with
        // continuous edges was tracked at the URL (finding B42, the rig's
        // storm on the atrial line in DDD).
        st.chamber[Chamber::A.index()].noisy = true;
        if p.mode.paces(Chamber::A) {
            let escape = atrial_escape(p, st, v);
            st.chamber[Chamber::A.index()].pending = Pending::at(v.plus(escape));
        }
    }
}

/// For the App_Prover: what [`silent`] returns.
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn silent_cycle(a: crate::state::Atr) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { a.ventricular_since@ >= 1 }
}

/// Whether a ventricular event now would end a cycle with no atrial event
/// in it, paced or sensed, refractory Senses included (PM14.1; finding B43).
#[cfg_attr(creusot, creusot_std::macros::ensures(result == silent_cycle(*a)))]
#[inline(always)]
const fn silent(a: &crate::state::Atr) -> bool {
    a.ventricular_since >= 1
}

/// Whether the tachycardia has ended when a ventricular event comes now:
/// the counter is at zero, or the cycle that event ends takes it there.
#[cfg_attr(creusot, creusot_std::macros::ensures(result == (a.counter@ == 0 || (a.counter@ == 1 && silent_cycle(*a)))))]
#[inline(always)]
const fn over(a: &crate::state::Atr) -> bool {
    a.counter == 0 || (a.counter == 1 && silent(a))
}

/// ATR at a ventricular event (PM14.4, PM14.6 to PM14.8), where the
/// programmed set has ATR on and a Mode that tracks. ATR Duration counts
/// the event; when the count is out with the tachycardia still there,
/// Fallback begins. Fallback ends when the tachycardia has. A change of
/// phase that changes the Mode in force (to VVIR and back) is found by
/// the next tick as a change waiting (`waiting`), and the Mode changes at
/// the ventricular event after it, as every change of the State machine
/// does: this function changes the phase and the counts and nothing else.
///
/// PM14.1 as amended on 2026-12-15 (finding B43): a ventricular event that
/// ends a cycle with no atrial event in it lowers the detection counter by
/// one, as a long atrial interval does. Until then only an atrial event
/// moved the counter, and Fallback did not end while the atrium was
/// silent. At zero the tachycardia has ended: Duration ends at once.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber == (*st).chamber))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting && (^st).hysteresis_active == (*st).hysteresis_active && (^st).cycle_known == (*st).cycle_known && (^st).last_cycle == (*st).last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures(plain(*p) ==> ^st == *st))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
// Finding B43 (2026-12-15): the counter falls by one at the end of a cycle
// with no atrial event and is otherwise as it was; and in no phase but
// Idle is it zero after a ventricular event, so a silent atrium ends
// Duration and Fallback after as many cycles as the counter counts.
#[cfg_attr(creusot, creusot_std::macros::ensures(p.atr && crate::mode::tracks_spec(own_of(*st).mode) ==> (^st).atr.counter@ == (if silent_cycle((*st).atr) && (*st).atr.counter@ > 0 { (*st).atr.counter@ - 1 } else { (*st).atr.counter@ })))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.atr && (^st).atr.counter@ == 0 ==> (^st).atr.phase == AtrPhase::Idle))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.atr && crate::mode::tracks_spec(own_of(*st).mode) ==> (^st).atr.ventricular_since@ >= 1))]
#[inline(always)]
fn atr_ventricular(p: &Params, st: &mut State, v: Micros) {
    if !p.atr {
        return;
    }
    let tracks = st.own().mode.tracks();
    if !tracks {
        st.atr.phase = AtrPhase::Idle;
        st.atr.counter = 0;
        st.atr.ventricular_since = 0;
        return;
    }
    if silent(&st.atr) && st.atr.counter > 0 {
        st.atr.counter -= 1;
    }
    if st.atr.ventricular_since < 2 {
        st.atr.ventricular_since += 1;
    }
    match st.atr.phase {
        AtrPhase::Duration if st.atr.counter == 0 => st.atr.phase = AtrPhase::Idle,
        AtrPhase::Duration => {
            st.atr.cycles_left = st.atr.cycles_left.saturating_sub(1);
            if st.atr.cycles_left == 0 {
                st.atr.phase = AtrPhase::Fallback;
                st.atr.fallback_start = v;
                st.atr.fallback_from = if st.cycle_known { st.last_cycle } else { p.url };
            }
        }
        AtrPhase::Fallback => {
            if st.atr.counter == 0 {
                st.atr.phase = AtrPhase::Idle;
            }
        }
        AtrPhase::Idle => {}
    }
}

/// ATR at an atrial event at `a`, a refractory Sense included (PM14.1 to
/// PM14.5): the detection counter rises at an atrial interval shorter than
/// the URL interval and falls at a longer one; at PM-PAR-13 the onset is
/// detected and ATR Duration begins; at zero the tachycardia has ended,
/// which ends ATR Duration at once. A long interval in which a cycle with
/// no atrial event was counted already (`atr_ventricular`) is not counted
/// again. Returns whether this event is the onset.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy && (^st).chamber == (*st).chamber && (^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st) && (^st).atrial_since_ventricular == (*st).atrial_since_ventricular))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
fn atr_atrial(st: &mut State, a: Micros) -> bool {
    let own = *st.own();
    if !own.atr || !own.mode.tracks() {
        return false;
    }
    if st.atr.seen {
        if a.elapsed_since(st.atr.last_atrial) < own.url {
            if st.atr.counter < ATR_COUNT {
                st.atr.counter += 1;
            }
        } else if st.atr.counter > 0 && st.atr.ventricular_since < 2 {
            st.atr.counter -= 1;
        }
    }
    st.atr.ventricular_since = 0;
    st.atr.seen = true;
    st.atr.last_atrial = a;
    match st.atr.phase {
        AtrPhase::Idle if st.atr.counter >= ATR_COUNT => {
            st.atr.phase = AtrPhase::Duration;
            st.atr.cycles_left = own.atr_duration;
            true
        }
        AtrPhase::Duration if st.atr.counter == 0 => {
            st.atr.phase = AtrPhase::Idle;
            false
        }
        _ => false,
    }
}

/// An atrial event at `a`: a Pace, or a non-refractory Sense, which
/// `starts_av` says is tracked (response D). In the ventricular-based cycle
/// it ends the atrial escape interval and, when it starts an AV delay, puts
/// the ventricular Pace at the delay's end, or one URL interval after the
/// last ventricular event if that is later (PM10.2), unless the Pace is
/// already due sooner; an atrial Pace starts the Ventricular Blanking
/// interval in a Mode that senses the ventricle (PM4.5). In an atrial Mode
/// the event starts the ARP (PM12.2) and the next escape interval.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*st).chamber@[1].pending.armed ==> (^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) ==> (^st).chamber@[0].pending.armed && crate::time::sum_i(a, shortest(*p)) <= (^st).chamber@[0].pending.at.0@ && (^st).chamber@[0].pending.at.0@ <= crate::time::sum_i(a, longest(*p)) && (^st).chamber@[0].last == a))]
#[cfg_attr(creusot, creusot_std::macros::ensures(plain(*p) && (p.mode.paces == Chambers::A) ==> (^st).chamber@[0].pending.at.0@ == crate::time::sum(a, p.lrl)))]
// Property P1 on the path it concerns: the ventricular Pace an atrial event
// leaves pending is the one that was pending, or is not before the last
// ventricular event plus the URL interval.
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*st).chamber@[1].seen ==> (^st).chamber@[1].pending == (*st).chamber@[1].pending || (^st).chamber@[1].pending.at.0@ >= crate::time::sum((*st).chamber@[1].last, p.url)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p1_inv(*p, *st) ==> p1_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> p2_rel(*p, *st, ^st, t)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_a(*p, *st, ^st, a)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[1].seen == (*st).chamber@[1].seen && (^st).chamber@[1].last == (*st).chamber@[1].last))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).atrial_since_ventricular && !(^st).chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && !starts_av ==> (^st).chamber@[1].pending == (*st).chamber@[1].pending))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && starts_av && !(*st).chamber@[1].pending.armed ==> (^st).chamber@[1].pending.armed && ((^st).chamber@[1].pending.at.0@ <= crate::time::sum(a, p.fixed_av) || ((*st).chamber@[1].seen && (^st).chamber@[1].pending.at.0@ == crate::time::sum((*st).chamber@[1].last, p.url)))))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> p2_rel_ab(*p, *st, ^st, t)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
// 2026-12-04, night: the function leaves the two unconfirmed flags (for `account`'s clause).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
// 2026-12-11: in a Mode that does not pace the ventricle the ventricle's
// state is as it was (for `account`'s clauses on a Pace to come).
#[cfg_attr(creusot, creusot_std::macros::ensures(!(p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[1] == (*st).chamber@[1]))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
// 2026-12-29 (audit of 2026-12-22, finding H5): an event applied once more,
// or a Pace of the beat the Chamber's last event was, leaves the record of
// the cardiac cycle.
#[cfg_attr(creusot, creusot_std::macros::ensures(again ==> (^st).last_cycle == (*st).last_cycle && (^st).cycle_known == (*st).cycle_known))]
#[inline(always)]
fn atrial_event(p: &Params, st: &mut State, a: Micros, paced: bool, starts_av: bool, again: bool) {
    let based = ventricular_based(p);
    let delay = if paced { paced_av(p, st) } else { sensed_av(p, st) };
    let ch = &mut st.chamber[Chamber::A.index()];
    // The atrial cycle, for an atrial Mode's Rate Smoothing; not of an
    // event applied once more (`again`, as in `ventricular_event`).
    let cycle = if ch.seen && !again { Some(a.elapsed_since(ch.last)) } else { None };
    ch.seen = true;
    ch.last = a;
    ch.last_paced = paced;
    if based {
        // No ARP: the AV delay and the PVARP, which the last ventricular
        // event started, are the atrium's refractory periods here.
        ch.pending = Pending::NONE;
        st.atrial_since_ventricular = true;
        let v = &mut st.chamber[Chamber::V.index()];
        if paced && p.mode.senses(Chamber::V) {
            v.blanked = true;
            v.blanking_until = a.plus(p.v_blanking);
        }
        if starts_av {
            let mut end = a.plus(delay);
            if v.seen {
                let earliest = v.last.plus(p.url);
                if end.is_before(earliest) {
                    end = earliest;
                }
            }
            if !v.pending.armed || end.is_before(v.pending.at) {
                v.pending = Pending::at(end);
            }
        }
    } else {
        ch.refractory_until = a.plus(p.arp);
        ch.noisy = true;
        let paces_a = p.mode.paces(Chamber::A);
        if paces_a {
            st.hysteresis_active = !paced && p.hrl != 0 && matches!(p.mode.response, Response::Inhibited | Response::Tracked);
        }
        if let Some(cycle) = cycle {
            st.last_cycle = cycle;
            st.cycle_known = true;
        }
        let e = escape(p, st, a);
        st.chamber[Chamber::A.index()].pending = if paces_a { Pending::at(a.plus(e)) } else { Pending::NONE };
    }
}

/// Whether a Pace of `c` reported at `at` belongs to the beat of the
/// Chamber's last event, which the state has applied already (audit of
/// 2026-12-22, finding H5). It does where it comes inside the refractory
/// period that event began (the VRP, or the ARP for the atrium) and is one
/// of two things:
///
/// - a Pace the state did not have pending at this instant (`expected` is
///   false): a Sense started the interval again too late for the compare
///   to be withdrawn (design PD-04), and both occurred, the Sense first;
/// - in a triggered Mode, the Pace of a Sense (PM5.4), which follows the
///   Sense by the lead of its arming.
///
/// Such a Pace is the Chamber's event from its instant (the refractory
/// period and the escape interval start again) and no new cardiac cycle:
/// the cycle's length, ATR's counts and the PVARP Extension's flags stand
/// as the first event of the beat left them. Until 2026-12-29 the Pace
/// was recorded as a cycle of the distance between the two (0.2 ms in the
/// audit's run), from which Rate Smoothing down gave the URL interval for
/// the next cycle and let it grow by its percentage per cycle, and the
/// Dynamic AV Delay gave its minimum. An instant not after the Chamber's
/// last event counts as inside the period.
#[inline(always)]
fn same_beat(p: &Params, ch: &ChamberState, c: Chamber, at: Micros, expected: bool) -> bool {
    let period = match c {
        Chamber::A => p.arp,
        Chamber::V => p.vrp,
    };
    ch.seen && at.elapsed_since(ch.last) < period && (!expected || (matches!(p.mode.response, Response::Triggered) && !ch.last_paced))
}

/// A Pace of `c` at `at`.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*st).pvarp_extended && (*st).pvarp_extended_last_cycle) ==> !((^st).pvarp_extended && (^st).pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*st).chamber@[1].pending.armed ==> (^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) && (*st).chamber@[0].pending.armed ==> (^st).chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(*p) && p1_inv(*p, *st) ==> p1_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel(*p, *st, ^st, at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_a(*p, *st, ^st, at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(((^st).chamber@[1].seen == (*st).chamber@[1].seen && (^st).chamber@[1].last == (*st).chamber@[1].last) || ((^st).chamber@[1].seen && (^st).chamber@[1].last == at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(*p, *st) ==> p2_atrium(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_ab(*p, *st, ^st, at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
// 2026-12-04, night: the function leaves the two unconfirmed flags (for `account`'s clause).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
// 2026-12-11: `pair_inv` holds after a Pace of either Chamber.
#[cfg_attr(creusot, creusot_std::macros::ensures(pair_inv(*p, ^st)))]
// 2026-12-11: an atrial Pace in a Mode that does not pace the ventricle leaves the ventricle's part of the state.
#[cfg_attr(creusot, creusot_std::macros::ensures(c == Chamber::A && !(p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[1] == (*st).chamber@[1]))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
// 2026-12-29 (audit of 2026-12-22, finding H5): an event applied once more,
// or a Pace of the beat the Chamber's last event was, leaves the record of
// the cardiac cycle.
#[cfg_attr(creusot, creusot_std::macros::ensures(again ==> (^st).last_cycle == (*st).last_cycle && (^st).cycle_known == (*st).cycle_known))]
#[inline(always)]
fn apply_pace(p: &Params, st: &mut State, c: Chamber, at: Micros, again: bool) {
    match c {
        Chamber::A => atrial_event(p, st, at, true, true, again),
        Chamber::V => ventricular_event(p, st, at, true, false, again),
    }
}

/// A pending Pace whose instant is at or before `instant` has been
/// delivered: the armed compare fires without software. Apply it to `c`
/// and remember that its `Paced` event is still to come.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*st).pvarp_extended && (*st).pvarp_extended_last_cycle) ==> !((^st).pvarp_extended && (^st).pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*st).chamber@[1].pending.armed ==> (^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) && (*st).chamber@[0].pending.armed ==> (^st).chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(*p) && p1_inv(*p, *st) ==> p1_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel(*p, *st, ^st, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_a(*p, *st, ^st, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(((^st).chamber@[1].seen == (*st).chamber@[1].seen && (^st).chamber@[1].last == (*st).chamber@[1].last) || ((^st).chamber@[1].seen && (^st).chamber@[1].last.0@ <= instant.0@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((match c { Chamber::A => !(*st).chamber@[0].pending.armed, Chamber::V => !(*st).chamber@[1].pending.armed }) ==> ^st == *st))]
#[cfg_attr(creusot, creusot_std::macros::ensures((match c { Chamber::A => not_due(*st, 0, instant), Chamber::V => not_due(*st, 1, instant) }) ==> ^st == *st))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(*p, *st) ==> p2_atrium(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_ab(*p, *st, ^st, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
// 2026-12-04 (findings B52, B53; the audit's finding 44): a Pace is accounted
// only where the driver has a report of the Chamber still to come (`live`:
// a compare armed, a pulse in progress or forced, a report owed) and the
// Chamber is not already awaiting one. A Chamber is unconfirmed after only
// where it was before, or it is `c` and `live` held.
#[cfg_attr(creusot, creusot_std::macros::ensures((!live || match c { Chamber::A => (*st).chamber@[0].unconfirmed, Chamber::V => (*st).chamber@[1].unconfirmed }) ==> ^st == *st))]
#[cfg_attr(creusot, creusot_std::macros::ensures(((^st).chamber@[0].unconfirmed ==> (*st).chamber@[0].unconfirmed || (c == Chamber::A && live)) && ((^st).chamber@[1].unconfirmed ==> (*st).chamber@[1].unconfirmed || (c == Chamber::V && live))))]
// 2026-12-11 ("pacing goes on"): `pair_inv` is kept; a Pace of the atrium
// that is to come stays so, and with `pair_inv` one of the ventricle does
// (an accounted Chamber is unconfirmed, and an accounted atrial Pace moves
// a ventricular Pace that was pending already).
#[cfg_attr(creusot, creusot_std::macros::ensures(pair_inv(*p, *st) ==> pair_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<l: bool> pace_live(*st, 0, l) ==> pace_live(^st, 0, l)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<l: bool> pair_inv(*p, *st) && pace_live(*st, 1, l) ==> pace_live(^st, 1, l)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
#[inline(always)]
fn account(p: &Params, st: &mut State, c: Chamber, instant: Micros, live: bool) {
    let pending = st.chamber[c.index()].pending;
    // Only a Pace a compare can have delivered is accounted (findings B52
    // and B53, 2026-12-04). The driver says whether a report of the Chamber
    // is still to come (`live`): with none, nothing was armed for the Pace
    // the state has pending (the atrial Pace an accounted ventricular Pace
    // made pending, which the ventricular report arms), and it cannot have
    // been delivered. And a Chamber already awaiting its report has its
    // compare spent until then: the driver's flag is that report's, not a
    // second Pace's. Until 2026-12-04 a Pace was accounted whenever its
    // instant had passed, and between that date and this the first case
    // was inferred from the ventricle's flag instead of asked of the driver.
    let spent = st.chamber[c.index()].unconfirmed;
    if pending.armed && instant.is_at_or_after(pending.at) && !spent && live {
        apply_pace(p, st, c, pending.at, false);
        st.chamber[c.index()].unconfirmed = true;
    }
}

/// The state with every pending Pace due at or before `instant` applied
/// (design, "Events in the order they happened"). Every event is applied to
/// this state, so Property P3 is stated against it. The atrium first: in
/// the ventricular-based cycle its Pace is the earlier of the two, and the
/// ventricular Pace it leads to may be due as well.
#[cfg_attr(creusot, creusot_std::macros::ensures(result.therapy == s.therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*s).pvarp_extended && (*s).pvarp_extended_last_cycle) ==> !(result.pvarp_extended && result.pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*s).chamber@[1].pending.armed ==> result.chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) && (*s).chamber@[0].pending.armed ==> result.chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.change_waiting == s.change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(*p) && p1_inv(*p, *s) ==> p1_inv(*p, result)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel(*p, *s, result, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_a(*p, *s, result, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(((result).chamber@[1].seen == (*s).chamber@[1].seen && (result).chamber@[1].last == (*s).chamber@[1].last) || ((result).chamber@[1].seen && (result).chamber@[1].last.0@ <= instant.0@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!s.chamber@[0].pending.armed && !s.chamber@[1].pending.armed ==> result == *s))]
#[cfg_attr(creusot, creusot_std::macros::ensures(not_due(*s, 0, instant) && not_due(*s, 1, instant) ==> result == *s))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(*p, *s) ==> p2_atrium(*p, result)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_ab(*p, *s, result, instant)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*s, result)))]
// 2026-12-04, night: a Chamber is unconfirmed after only where it was before or the driver has its report to come.
#[cfg_attr(creusot, creusot_std::macros::ensures((result.chamber@[0].unconfirmed ==> s.chamber@[0].unconfirmed || live@[0]) && (result.chamber@[1].unconfirmed ==> s.chamber@[1].unconfirmed || live@[1])))]
// 2026-12-11 ("pacing goes on"): as `account`, for both Chambers.
#[cfg_attr(creusot, creusot_std::macros::ensures(pair_inv(*p, *s) ==> pair_inv(*p, result)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(armed_or_live(*s, 0, live) ==> armed_or_live(result, 0, live)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(pair_inv(*p, *s) && armed_or_live(*s, 1, live) ==> armed_or_live(result, 1, live)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.staged == s.staged))]
#[inline(always)]
#[must_use]
pub fn accounted(p: &Params, s: &State, instant: Micros, live: [bool; 2]) -> State {
    let mut st = *s;
    account(p, &mut st, Chamber::A, instant, live[0]);
    #[cfg(creusot)]
    let mid = creusot_std::macros::snapshot!(st);
    #[cfg(creusot)]
    {
        creusot_std::macros::proof_assert!(pace_live(*s, 0, live@[0]) ==> pace_live(st, 0, live@[0]));
        creusot_std::macros::proof_assert!(pair_inv(*p, *s) && pace_live(*s, 1, live@[1]) ==> pace_live(st, 1, live@[1]));
    }
    account(p, &mut st, Chamber::V, instant, live[1]);
    #[cfg(creusot)]
    {
        creusot_std::macros::proof_assert!(pace_live(*mid, 0, live@[0]) ==> pace_live(st, 0, live@[0]));
        creusot_std::macros::proof_assert!(pair_inv(*p, *mid) && pace_live(*mid, 1, live@[1]) ==> pace_live(st, 1, live@[1]));
    }
    st
}

/// The hardware layer armed the pending Pace of `c` at `at` and not at the
/// instant the step gave (`Armed::Ok { moved: true, .. }`, or a pulse it
/// had to force): the state's pending instant becomes the armed one, so
/// that a Pace is accounted when it has fired and not before. A Chamber
/// with no Pace pending is left as it is.
#[cfg_attr(creusot, creusot_std::macros::ensures(result.pvarp_extended == s.pvarp_extended && result.pvarp_extended_last_cycle == s.pvarp_extended_last_cycle && result.therapy == s.therapy))]
// 2026-11-30, for Property P2 at the end of a Job of `control`: the sets
// are as they were, and a Pace is pending in a Chamber exactly where one was.
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*s, result) && result.chamber@[0].pending.armed == s.chamber@[0].pending.armed && result.chamber@[1].pending.armed == s.chamber@[1].pending.armed))]
// 2026-12-04, night: the two unconfirmed flags are as they were.
#[cfg_attr(creusot, creusot_std::macros::ensures(result.chamber@[0].unconfirmed == s.chamber@[0].unconfirmed && result.chamber@[1].unconfirmed == s.chamber@[1].unconfirmed))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.staged == s.staged && result.change_waiting == s.change_waiting))]
#[inline(always)]
#[must_use]
pub fn rearmed(s: &State, c: Chamber, at: Micros) -> State {
    let mut st = *s;
    if st.chamber[c.index()].pending.armed {
        st.chamber[c.index()].pending = Pending::at(at);
    }
    st
}

#[cfg_attr(creusot, creusot_std::macros::ensures((^a).markers == (*a).markers))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match c { Chamber::A => (^a).atrial == pace && (^a).ventricular == (*a).ventricular, Chamber::V => (^a).ventricular == pace && (^a).atrial == (*a).atrial }))]
#[inline(always)]
fn set_pace(a: &mut Arming, c: Chamber, pace: Pace) {
    match c {
        Chamber::A => a.atrial = pace,
        Chamber::V => a.ventricular = pace,
    }
}

#[cfg_attr(creusot, creusot_std::macros::ensures((^a).atrial == (*a).atrial && (^a).ventricular == (*a).ventricular && (^a).markers.augmentation == (*a).markers.augmentation))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match c { Chamber::A => (^a).markers.atrial == Some((marker, at)) && (^a).markers.ventricular == (*a).markers.ventricular, Chamber::V => (^a).markers.ventricular == Some((marker, at)) && (^a).markers.atrial == (*a).markers.atrial }))]
#[inline(always)]
fn set_marker(a: &mut Arming, c: Chamber, marker: Marker, at: Micros) {
    match c {
        Chamber::A => a.markers.atrial = Some((marker, at)),
        Chamber::V => a.markers.ventricular = Some((marker, at)),
    }
}

/// The instruction that arms `c` as the state has it pending.
#[cfg_attr(creusot, creusot_std::macros::ensures(match c { Chamber::A => armed_as(*st, 0, result) && (st.chamber@[0].pending.armed ==> result != Pace::Keep), Chamber::V => armed_as(*st, 1, result) && (st.chamber@[1].pending.armed ==> result != Pace::Keep) }))]
#[inline(always)]
fn arm_from(p: &Params, st: &State, c: Chamber) -> Pace {
    let pending = st.chamber[c.index()].pending;
    if pending.armed {
        Pace::At { at: pending.at, width: p.width[c.index()] }
    } else {
        Pace::Keep
    }
}

/// What to do with `c`'s compares so that they are as `after` has the
/// Chamber pending, given that they were as `before` had it (the module's
/// "What is armed").
#[cfg_attr(creusot, creusot_std::macros::ensures(match c { Chamber::A => diff_ok(*before, *after, 0, result), Chamber::V => diff_ok(*before, *after, 1, result) }))]
#[inline(always)]
fn difference(p: &Params, before: &State, after: &State, c: Chamber) -> Pace {
    let (b, a) = (before.chamber[c.index()].pending, after.chamber[c.index()].pending);
    if after.chamber[c.index()].unconfirmed {
        Pace::Keep
    } else if a.armed {
        if b.armed && b.at.0 == a.at.0 {
            Pace::Keep
        } else {
            Pace::At { at: a.at, width: p.width[c.index()] }
        }
    } else if b.armed {
        Pace::Withdraw
    } else {
        Pace::Keep
    }
}

/// The arming of both Chambers from the states before and after.
#[cfg_attr(creusot, creusot_std::macros::ensures((^out).markers == (*out).markers))]
#[cfg_attr(creusot, creusot_std::macros::ensures(diff_ok(*before, *after, 0, (^out).atrial) && diff_ok(*before, *after, 1, (^out).ventricular)))]
#[inline(always)]
fn arm_difference(p: &Params, before: &State, after: &State, out: &mut Arming) {
    out.atrial = difference(p, before, after, Chamber::A);
    out.ventricular = difference(p, before, after, Chamber::V);
}

/// A tick: a Mode that paces has its cycle started if nothing is pending,
/// and a Chamber the Mode does not pace has nothing pending. In the
/// ventricular-based cycle the start is as after a ventricular event: the
/// ventricular Pace one escape interval from now and, if the Mode paces the
/// atrium, the atrial Pace one AV delay before it.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> (^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) ==> (^st).chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(*p) && ((*st).chamber@[1].seen ==> now.0@ >= (*st).chamber@[1].last.0@) && p1_inv(*p, *st) ==> p1_inv(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> p2_rel(*p, *st, ^st, t)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> p2_rel_a(*p, *st, ^st, t)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> if (*st).chamber@[1].pending.armed { (^st).chamber@[1].pending == (*st).chamber@[1].pending && (^st).atrial_since_ventricular == (*st).atrial_since_ventricular && (p.mode.paces == Chambers::Both ==> (^st).chamber@[0].pending == (*st).chamber@[0].pending) } else { (^st).chamber@[1].pending.at.0@ <= crate::time::sum_i(now, longest(*p)) && (p.mode.paces == Chambers::Both ==> (^st).chamber@[0].pending.armed && (^st).chamber@[0].pending.at.0@ <= crate::time::sum_i(now, longest(*p))) }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.paces == Chambers::A ==> if (*st).chamber@[0].pending.armed { (^st).chamber@[0].pending == (*st).chamber@[0].pending } else { (^st).chamber@[0].pending.at.0@ <= crate::time::sum_i(now, longest(*p)) }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!(p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> !(^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!(*st).chamber@[1].pending.armed || p2_atrium(*p, *st) ==> p2_atrium(*p, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_rel_ab(*p, *st, ^st, now)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st)))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
fn tick(p: &Params, st: &mut State, now: Micros) {
    let paces_a = p.mode.paces(Chamber::A);
    if ventricular_based(p) {
        if !st.chamber[Chamber::V.index()].pending.armed {
            let e = escape(p, st, now);
            st.chamber[Chamber::V.index()].pending = Pending::at(now.plus(e));
            st.atrial_since_ventricular = false;
            if paces_a {
                let escape = atrial_escape(p, st, now);
                st.chamber[Chamber::A.index()].pending = Pending::at(now.plus(escape));
            }
        }
        if !paces_a {
            st.chamber[Chamber::A.index()].pending = Pending::NONE;
        }
    } else {
        st.chamber[Chamber::V.index()].pending = Pending::NONE;
        if paces_a {
            if !st.chamber[Chamber::A.index()].pending.armed {
                let e = escape(p, st, now);
                st.chamber[Chamber::A.index()].pending = Pending::at(now.plus(e));
            }
        } else {
            st.chamber[Chamber::A.index()].pending = Pending::NONE;
        }
    }
}

/// Whether a Sense of `c` at `at` falls in a refractory period of the
/// Chamber: the period its last event started (PM12.1, PM12.2); or, for the
/// atrium in the ventricular-based cycle, an AV delay in progress (PM11.6)
/// or the PVARP the last ventricular event started (PM12.3).
#[cfg_attr(creusot, creusot_std::macros::ensures(result == match c { Chamber::A => in_refractory(*p, *st, 0, at), Chamber::V => in_refractory(*p, *st, 1, at) }))]
#[inline(always)]
fn refractory(p: &Params, st: &State, c: Chamber, at: Micros) -> bool {
    let ch = &st.chamber[c.index()];
    if matches!(c, Chamber::A) && ventricular_based(p) {
        st.atrial_since_ventricular || (st.chamber[Chamber::V.index()].seen && at.is_before(ch.refractory_until))
    } else {
        ch.seen && at.is_before(ch.refractory_until)
    }
}

/// Whether a ventricular Sense at `at` falls in the Ventricular Blanking
/// interval an atrial Pace started (PM4.5).
#[cfg_attr(creusot, creusot_std::macros::ensures(result == match c { Chamber::A => in_blanking(*st, 0, at), Chamber::V => in_blanking(*st, 1, at) }))]
#[inline(always)]
fn blanked(st: &State, c: Chamber, at: Micros) -> bool {
    let ch = &st.chamber[c.index()];
    matches!(c, Chamber::V) && ch.blanked && at.is_before(ch.blanking_until)
}

/// The Mode a battery level of ERT or ERP leaves of `m` (PM17.7): no rate
/// adaptation; DOO becomes VOO; every other Mode that paces or senses both
/// Chambers (VDD among them) becomes VVI; a Mode of one Chamber stays.
// 2026-12-11: VOO, VVI, or the Mode's own Chambers and response.
#[cfg_attr(creusot, creusot_std::macros::ensures(single_m(m) ==> single_m(result)))]
#[inline(always)]
const fn depleted(m: Mode) -> Mode {
    let both_paced = matches!(m.paces, crate::mode::Chambers::Both);
    let both_sensed = matches!(m.senses, crate::mode::Chambers::Both);
    if both_paced && matches!(m.senses, crate::mode::Chambers::None) {
        Mode::VOO
    } else if both_paced || both_sensed {
        Mode::VVI
    } else {
        Mode { adaptive: false, ..m }
    }
}

/// The Mode of the Magnet State over `m` (PM8.1): the Chambers `m` paces,
/// paced asynchronously; nothing where `m` paces nothing.
// 2026-12-03 (the audit's item on PM8.1): the Mode of the Magnet State
// senses nothing, responds to nothing and is not rate-adaptive.
#[cfg_attr(creusot, creusot_std::macros::ensures(result.senses == crate::mode::Chambers::None && result.response == crate::mode::Response::None && !result.adaptive))]
#[inline(always)]
const fn asynchronous(m: Mode) -> Mode {
    // AOO, VOO, DOO or OFF by the Chambers paced, written by its fields
    // (2026-12-03) so that the App_Prover reads the contract above off it:
    // the named constants are opaque to it.
    Mode { paces: m.paces, senses: crate::mode::Chambers::None, response: crate::mode::Response::None, adaptive: false }
}

/// The parameter set in force in the state `st`: the State's own set
/// (`State::own`), with the Mode a depleted battery leaves of it, and in
/// the Magnet State paced asynchronously at the rate that shows the
/// battery level: 100 ppm at BOL, 90 at ERN, 85 below (PM8.2).
// The URL is the State's own set's: neither the battery level nor the
// magnet changes it (2026-11-29, for Property P1 across a step of the
// threshold test).
#[cfg_attr(creusot, creusot_std::macros::ensures(result.url == own_of(*st).url))]
// PM8.1, PM8.2 (2026-12-03, the audit's item): in the Magnet State the set
// in force has none of the rate behaviour (`plain`), so its escape interval
// is its LRL interval (`escape`'s first contract), and that interval is the
// magnet's: 100, 90 or 85 pulses per minute by the battery level.
#[cfg_attr(creusot, creusot_std::macros::ensures(st.therapy == Therapy::Magnet ==> plain(result)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(st.therapy == Therapy::Magnet ==>
    result.lrl@ == (if st.battery_in_force == Battery::Bol { 600_000 } else { if st.battery_in_force == Battery::Ern { 666_666 } else { 705_882 } })))]
#[cfg_attr(creusot, creusot_std::macros::ensures(st.therapy == Therapy::Magnet ==>
    result.mode.senses == crate::mode::Chambers::None && result.mode.response == crate::mode::Response::None))]
// 2026-12-11: the Mode in force is the own set's, VVIR, what a depleted
// battery leaves of one of them, or an asynchronous Mode.
#[cfg_attr(creusot, creusot_std::macros::ensures(single_m(own_of(*st).mode) ==> single_m(result.mode)))]
#[inline(always)]
fn in_force(st: &State) -> Params {
    let mut p = *st.own();
    // PM5.8: the Atrial Tachycardia Response is the tracking Modes'.
    p.atr = p.atr && p.mode.tracks();
    // PM8.1, PM8.2 (audit of 2026-12-03): the Magnet State paces the
    // Chambers of the State's own Mode asynchronously at the rate that
    // shows the battery level, and nothing else sets its rate. With the
    // response left on, a magnet applied during Fallback paced VOO at the
    // Fallback interval (near the URL) for the rest of the Fallback Time.
    if matches!(st.therapy, Therapy::Magnet) {
        p.atr = false;
    }
    // PM14.6: in ATR Fallback the Mode is VVIR.
    if p.atr && matches!(st.atr.phase, AtrPhase::Fallback) {
        p.mode = Mode::VVI.rate_adaptive();
    }
    let low = matches!(st.battery_in_force, Battery::Ert | Battery::Erp | Battery::Tripped);
    if low {
        p.mode = depleted(p.mode);
        // PM17.7, PM5.8 (audit of 2026-12-20, M9): the Mode a depleted
        // battery leaves tracks nothing, so the Atrial Tachycardia
        // Response is off in it. Left on, a Fallback under way at ERT
        // paced VVI at the Fallback interval, faster than the LRL.
        p.atr = false;
    }
    if matches!(st.therapy, Therapy::Magnet) {
        p.mode = asynchronous(p.mode);
        p.lrl = match st.battery_in_force {
            Battery::Bol => interval_of_ppm(100),
            Battery::Ern => interval_of_ppm(90),
            _ => interval_of_ppm(85),
        };
    }
    // PM5.8: a parameter the Mode in force does not use changes nothing
    // (Table 19-3): hysteresis and Rate Smoothing are off outside their
    // Modes, among them the asynchronous Modes of the Magnet State.
    if !p.mode.uses_hysteresis() {
        p.hrl = 0;
    }
    if !p.mode.uses_rate_smoothing() {
        p.rate_smoothing_up = 0;
        p.rate_smoothing_down = 0;
    }
    p
}

/// One event applied to the state: the new state, and what to do with each
/// Chamber's compares. `p` is the parameter set in force.
///
/// Total, without side effect, allocation or loop, in integer arithmetic.
/// The State the requests ask for, put in force (design, "Therapy State
/// Machine"; PM6, PM7.4, PM8.1, PM8.3). In this order: a programmed set
/// becomes the permanent one, which takes Power-On Reset and Pace-Now to
/// Permanent; temporary pacing begins from Permanent while it is wanted and
/// the link is up, and ends when either is no longer so; the magnet
/// interrupts every State but Pace-Now and remembers it. Called at a timing
/// event; Pace-Now alone is entered at once, by its command.
///
/// Contract, Property P4: the State after is the State before or one the
/// State machine allows from it; nothing of the timing is touched.
#[cfg_attr(creusot, creusot_std::macros::ensures(allowed((*st).therapy, (^st).therapy)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle && (^st).chamber == (*st).chamber))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!(^st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).in_force_valid))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
#[cfg_attr(creusot, creusot_std::macros::ensures(sets_single(*st) ==> sets_single(^st)))]
fn resolve(st: &mut State) {
    // The State under a Magnet State is the one it interrupted.
    let mut base = match (st.therapy, st.before_magnet) {
        (Therapy::Magnet, Therapy::Magnet) => Therapy::PowerOnReset,
        (Therapy::Magnet, b) => b,
        (t, _) => t,
    };
    // Temporary pacing is not entered from Power-On Reset or Pace-Now,
    // also not in the event that leaves them.
    if matches!(base, Therapy::PowerOnReset | Therapy::PaceNow) {
        st.temporary_wanted = false;
    }
    if st.staged_valid {
        st.permanent = st.staged;
        st.programmed = true;
        st.staged_valid = false;
        if matches!(base, Therapy::PowerOnReset | Therapy::PaceNow) {
            base = Therapy::Permanent;
        }
    }
    // The battery level comes into force here (PM17.7). At ERT and below
    // there is no temporary pacing.
    st.battery_in_force = st.battery;
    let low = matches!(st.battery_in_force, Battery::Ert | Battery::Erp | Battery::Tripped);
    let temporary = st.temporary_wanted && st.link_up && !low;
    base = match base {
        Therapy::Permanent if temporary => Therapy::Temporary,
        Therapy::Temporary if !temporary => Therapy::Permanent,
        b => b,
    };
    if !matches!(base, Therapy::Temporary) {
        st.temporary_wanted = false;
    }
    if st.magnet && !st.magnet_off && !matches!(base, Therapy::PaceNow) {
        st.therapy = Therapy::Magnet;
        st.before_magnet = base;
    } else {
        st.therapy = base;
        st.before_magnet = Therapy::PowerOnReset;
    }
    st.change_waiting = false;
    st.in_force = in_force(st);
    st.in_force_valid = true;
}

/// Whether [`resolve`] would change the State or the parameters: a change
/// is waiting for the next timing event.
#[inline(always)]
fn waiting(st: &State) -> bool {
    let mut t = *st;
    // What the next ventricular event will do to ATR's phase (`switched`):
    // the Mode it brings is in force from that event (finding B41).
    // Duration is foreseen to end in Fallback even where a silent cycle is
    // about to end it: an atrial event may still come before the
    // ventricular one, and `switched` decides on what is true then.
    if t.own().atr && t.own().mode.tracks() {
        if matches!(t.atr.phase, AtrPhase::Duration) && t.atr.cycles_left <= 1 {
            t.atr.phase = AtrPhase::Fallback;
        } else if matches!(t.atr.phase, AtrPhase::Fallback) && over(&t.atr) {
            t.atr.phase = AtrPhase::Idle;
        }
    }
    resolve(&mut t);
    st.staged_valid
        || t.therapy as u8 != st.therapy as u8
        || t.before_magnet as u8 != st.before_magnet as u8
        || st.battery as u8 != st.battery_in_force as u8
        // ATR Fallback began or ended: the Mode in force is to change.
        || crate::wire::mode_byte(t.in_force.mode) != crate::wire::mode_byte(st.params().mode)
}

/// A timing event of `chamber` at `at` at which a change was waiting: the
/// State is resolved, and the event is applied under the parameters now in
/// force, which it returns. Nothing stays pending from the Mode before: the
/// event starts the new Mode's cycle, and what the new Mode paces and the
/// event did not arm is armed as a tick arms it. One case is not the
/// tick's: a ventricular event that brings a Mode of the atrium alone
/// leaves the atrial Pace one escape interval after the atrium's last
/// event, where that is still to come (PM9.1, PM9.3).
///
/// Contract: Property P4 as on `resolve`; Property P8 kept; and, of
/// Property P2, a ventricular Pace is pending after it in a Mode that
/// paces the ventricle, an atrial one in a Mode that paces the atrium alone.
#[cfg_attr(creusot, creusot_std::macros::ensures(allowed((*st).therapy, (^st).therapy)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*st).pvarp_extended && (*st).pvarp_extended_last_cycle) ==> !((^st).pvarp_extended && (^st).pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((result.mode.paces == Chambers::V || result.mode.paces == Chambers::Both) ==> (^st).chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((result.mode.paces == Chambers::A) ==> (^st).chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).in_force_valid && result == (^st).in_force && !(^st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(url_floor(result) && (chamber == Chamber::V || ((*st).chamber@[1].seen ==> at.0@ >= (*st).chamber@[1].last.0@)) ==> p1_inv(result, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p2_atrium(result, ^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(chamber == Chamber::V || (av_fits(result) && url_floor(result) && ((*st).chamber@[1].seen ==> at.0@ >= (*st).chamber@[1].last.0@)) ==> p2_fresh(result, ^st, at)))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
// 2026-12-11 ("pacing goes on"): the sets stay `single_m`, and `pair_inv`
// holds of the set now in force (the tick that ends the function makes the
// ventricular Pace pending in a Mode that paces the ventricle).
#[cfg_attr(creusot, creusot_std::macros::ensures(sets_single(*st) ==> sets_single(^st)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(pair_inv(result, ^st)))]
// 2026-12-21 (for the triggered response at the Sense that brings in a
// change): in a Mode that paces the ventricle the ventricular Pace is
// pending after the function (its last act is the tick's).
#[cfg_attr(creusot, creusot_std::macros::ensures((result.mode.paces == Chambers::V || result.mode.paces == Chambers::Both) ==> (^st).chamber@[1].pending.armed))]
fn switched(st: &mut State, chamber: Chamber, at: Micros, paced: bool, again: bool) -> Params {
    // PM14.6 to PM14.8: a ventricular event at which ATR Duration is out
    // with the tachycardia still there begins Fallback, and one at which
    // the tachycardia has ended ends it; the Mode changes at that event
    // (finding B41: until 2026-11-25 it changed one ventricular event
    // later, and DDD paced the atrium in the cycle between). `waiting`
    // foresees both, so that the event comes here. `atr_ventricular`,
    // called for the event below, then finds the phase as it is to be.
    //
    // `again` (finding B55, 2026-12-20): the event is a Pace that was
    // accounted before its report. `atr_ventricular` ran for it then, and
    // moved the phase if the count was out; deciding here once more would
    // begin Fallback one cycle early, from an interval of zero.
    if !again && matches!(chamber, Chamber::V) && st.own().atr && st.own().mode.tracks() {
        // The count of a silent cycle that this event ends is
        // `atr_ventricular`'s, below; only what comes of it is decided here.
        if !matches!(st.atr.phase, AtrPhase::Idle) && over(&st.atr) {
            st.atr.phase = AtrPhase::Idle;
        } else if matches!(st.atr.phase, AtrPhase::Duration) && st.atr.cycles_left <= 1 {
            let v = st.chamber[Chamber::V.index()];
            st.atr.cycles_left = 0;
            st.atr.phase = AtrPhase::Fallback;
            st.atr.fallback_start = at;
            st.atr.fallback_from = if v.seen { at.elapsed_since(v.last) } else { st.own().url };
        }
    }
    resolve(st);
    let np = *st.params();
    st.chamber[Chamber::A.index()].pending = Pending::NONE;
    st.chamber[Chamber::V.index()].pending = Pending::NONE;
    st.atrial_since_ventricular = false;
    match chamber {
        Chamber::V => {
            ventricular_event(&np, st, at, paced, false, again);
            // PM9.1, PM9.3 (audit of 2026-12-20, low; 2026-12-22): the
            // Mode before was timed by the ventricle and the one now in
            // force is timed by the atrium alone (DDD to AAI). The event
            // that starts its interval is the atrium's last, not this
            // ventricular one: until this date the tick below made the
            // atrial Pace pending one escape interval from now, and the
            // atrial interval across the change was that and the AV delay
            // just ended. Where the atrium's last event is less than one
            // escape interval old, the Pace is one escape interval after
            // it. Otherwise (no atrial event, or one that old: the Mode
            // before did not pace the atrium) the tick's rule stands.
            if !ventricular_based(&np) && np.mode.paces(Chamber::A) {
                let a = st.chamber[Chamber::A.index()];
                if a.seen && !a.pending.armed {
                    let e = escape(&np, st, at);
                    let due = a.last.plus(e);
                    if at.is_before(due) && !at.plus(e).is_before(due) {
                        st.chamber[Chamber::A.index()].pending = Pending::at(due);
                    }
                }
            }
        }
        Chamber::A => {
            let starts_av = (paced && np.mode.paces(Chamber::A)) || (!paced && np.mode.tracks());
            atrial_event(&np, st, at, paced, starts_av, again);
        }
    }
    tick(&np, st, at);
    np
}

/// Whether `c` is the Chamber whose events are the Mode's timing events:
/// the ventricle, or the atrium in a Mode of the atrium alone (PM9.2, PM9.3).
#[inline(always)]
fn is_timing(p: &Params, c: Chamber) -> bool {
    matches!((p.mode.timing_chamber(), c), (Chamber::A, Chamber::A) | (Chamber::V, Chamber::V))
}

/// A service of `chamber`'s sense line at `at` that reported `edges`
/// edges, for the noise rule (PM13.1; design, "Sense intake, MIT and
/// noise"). The service is "close" when it reports more than one edge or
/// comes within PM-PAR-12 of the service before. A Chamber is noisy for
/// the cycle while every service since the end of its refractory period
/// has been close. Returns whether this service finds the cycle noisy: the
/// Sense is then no Sense. A service in a refractory period is only
/// recorded (its instant is what the next service is close to or not); a
/// blanked edge and an edge of a Chamber the Mode does not sense leave
/// no record.
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).therapy == (*st).therapy && (^st).change_waiting == (*st).change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).pvarp_extended == (*st).pvarp_extended && (^st).pvarp_extended_last_cycle == (*st).pvarp_extended_last_cycle))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].pending == (*st).chamber@[0].pending && (^st).chamber@[1].pending == (*st).chamber@[1].pending))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[1].seen == (*st).chamber@[1].seen && (^st).chamber@[1].last == (*st).chamber@[1].last))]
// The noise rule (PM13.1), as far as it is stated on the state: a service
// is found noisy only in a cycle that is still noisy, only of a Chamber
// the Mode senses, and only when it is close (several edges, or a service
// before it); the cycle then stays noisy; and no service makes a cycle
// noisy that was not: only the event that begins a cycle does.
#[cfg_attr(creusot, creusot_std::macros::ensures(result ==> match chamber { Chamber::A => (*st).chamber@[0].noisy && (^st).chamber@[0].noisy, Chamber::V => (*st).chamber@[1].noisy && (^st).chamber@[1].noisy }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result && edges@ <= 1 ==> match chamber { Chamber::A => (*st).chamber@[0].serviced, Chamber::V => (*st).chamber@[1].serviced }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result ==> (p.mode.senses == Chambers::Both || (p.mode.senses == Chambers::A && chamber == Chamber::A) || (p.mode.senses == Chambers::V && chamber == Chamber::V))))]
#[cfg_attr(creusot, creusot_std::macros::ensures(((^st).chamber@[0].noisy ==> (*st).chamber@[0].noisy) && ((^st).chamber@[1].noisy ==> (*st).chamber@[1].noisy)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*st, ^st) && (^st).atrial_since_ventricular == (*st).atrial_since_ventricular))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).chamber@[0].unconfirmed == (*st).chamber@[0].unconfirmed && (^st).chamber@[1].unconfirmed == (*st).chamber@[1].unconfirmed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((^st).staged == (*st).staged))]
fn serviced(p: &Params, st: &mut State, chamber: Chamber, at: Micros, edges: u32) -> bool {
    // A Chamber the Mode does not sense, and a blanked edge, leave no
    // record: nothing of the state changes for them.
    if !p.mode.senses(chamber) || blanked(st, chamber, at) {
        return false;
    }
    let ch = st.chamber[chamber.index()];
    let close = edges > 1 || (ch.serviced && at.elapsed_since(ch.last_service) < NOISE_INTERVAL_US);
    let counted = !refractory(p, st, chamber, at);
    let noisy = counted && ch.noisy && close;
    let c = &mut st.chamber[chamber.index()];
    c.serviced = true;
    c.last_service = at;
    if counted {
        c.noisy = noisy;
    }
    noisy
}

/// A Sense of `chamber` at `at`, applied to the accounted state `before`.
///
/// Contract (task 12.1), Property P3 by what the step returns: a Sense it
/// marks as a Refractory sense, and a Sense it gives no Marker (one the
/// Mode does not sense, or a blanked one), leave the accounted state as it
/// was and arm and withdraw nothing. The other contracts are those the
/// step keeps.
#[cfg_attr(creusot, creusot_std::macros::ensures(result.0.therapy == before.therapy))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*before).pvarp_extended && (*before).pvarp_extended_last_cycle) ==> !(result.0.pvarp_extended && result.0.pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*before).chamber@[1].pending.armed ==> result.0.chamber@[1].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures((p.mode.paces == Chambers::A) && (*before).chamber@[0].pending.armed ==> result.0.chamber@[0].pending.armed))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.1.markers.atrial == None && result.1.markers.ventricular == None ==> result.0 == *before && result.1.atrial == Pace::Keep && result.1.ventricular == Pace::Keep))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.1.markers.atrial == Some((Marker::Sense { refractory: true }, at)) || result.1.markers.ventricular == Some((Marker::Sense { refractory: true }, at)) ==> result.0 == *before && result.1.atrial == Pace::Keep && result.1.ventricular == Pace::Keep))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.0.change_waiting == before.change_waiting))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p1_params(*p) && p1_inv(*p, *before) ==> p1_inv(*p, result.0)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.response != Response::Triggered ==> p2_rel(*p, *before, result.0, at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.response != Response::Triggered ==> p2_rel_a(*p, *before, result.0, at)))]
// No Marker of a Sense is the noise Marker: that one is the step's, for a
// service the noise rule found noisy.
#[cfg_attr(creusot, creusot_std::macros::ensures(forall<t: Micros> result.1.markers.atrial != Some((Marker::Noise, t)) && result.1.markers.ventricular != Some((Marker::Noise, t))))]
// Audit of 2026-11-29. The instructions: they take compares that are as
// the accounted state has them to how the state returned has them. And
// the Refractory sense in both directions: a Sense of a Chamber the Mode
// senses, outside the blanking interval, is marked refractory exactly
// when it falls in a refractory period (until this date only "what is
// marked refractory changes nothing" was stated, which a step that marked
// nothing so would have met).
#[cfg_attr(creusot, creusot_std::macros::ensures(diff_ok(*before, result.0, 0, result.1.atrial) && diff_ok(*before, result.0, 1, result.1.ventricular)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match chamber {
    Chamber::A => (p.mode.senses == Chambers::Both || p.mode.senses == Chambers::A) && !in_blanking(*before, 0, at) ==> (in_refractory(*p, *before, 0, at) == (result.1.markers.atrial == Some((Marker::Sense { refractory: true }, at)))) && (!in_refractory(*p, *before, 0, at) == (result.1.markers.atrial == Some((Marker::Sense { refractory: false }, at)))),
    Chamber::V => (p.mode.senses == Chambers::Both || p.mode.senses == Chambers::V) && !in_blanking(*before, 1, at) ==> (in_refractory(*p, *before, 1, at) == (result.1.markers.ventricular == Some((Marker::Sense { refractory: true }, at)))) && (!in_refractory(*p, *before, 1, at) == (result.1.markers.ventricular == Some((Marker::Sense { refractory: false }, at)))),
}))]
#[cfg_attr(creusot, creusot_std::macros::ensures(same_set(*before, result.0)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.response != Response::Triggered ==> p2_rel_ab(*p, *before, result.0, at)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(p.mode.response != Response::Triggered && p2_atrium(*p, *before) ==> p2_atrium(*p, result.0)))]
#[inline(always)]
// 2026-12-04, night: the function leaves the two unconfirmed flags (the audit's finding 44).
#[cfg_attr(creusot, creusot_std::macros::ensures(result.0.chamber@[0].unconfirmed == before.chamber@[0].unconfirmed && result.0.chamber@[1].unconfirmed == before.chamber@[1].unconfirmed))]
// 2026-12-11 ("pacing goes on"): `pair_inv` is kept in every Mode that is
// `single_m`.
#[cfg_attr(creusot, creusot_std::macros::ensures(single_m(p.mode) && pair_inv(*p, *before) ==> pair_inv(*p, result.0)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(result.0.staged == before.staged))]
fn sense(p: &Params, before: &State, chamber: Chamber, at: Micros) -> (State, Arming) {
    let mut out = Arming::NONE;
    let mut st = *before;
    if !p.mode.senses(chamber) {
        // PM5.7: a Chamber the Mode does not sense.
        return (st, out);
    }
    if blanked(&st, chamber, at) {
        // PM4.5: discarded, without a Marker.
        return (st, out);
    }
    if refractory(p, &st, chamber, at) {
        // PM4.4, PM11.6: a Refractory sense inhibits and triggers
        // nothing.
        set_marker(&mut out, chamber, Marker::Sense { refractory: true }, at);
        return (st, out);
    }
    let paces = p.mode.paces(chamber);
    match (p.mode.response, chamber) {
        (Response::Triggered, _) if paces => {
            // PM5.4: a Pace of the Chamber at once. The Sense is the
            // Chamber's event until the Pace is, a moment later.
            let period = match chamber {
                Chamber::A => p.arp,
                Chamber::V => p.vrp,
            };
            // The beat's cardiac cycle ends at the Sense (2026-12-29, with
            // finding H5 of the audit of 2026-12-22). Until then it was
            // left to the Pace, which recorded the distance from this
            // Sense to itself, the lead of its arming, as the cycle.
            if st.chamber[chamber.index()].seen {
                st.last_cycle = at.elapsed_since(st.chamber[chamber.index()].last);
                st.cycle_known = true;
            }
            let ch = &mut st.chamber[chamber.index()];
            ch.seen = true;
            ch.last = at;
            ch.last_paced = false;
            ch.refractory_until = at.plus(period);
            ch.pending = Pending::at(at);
        }
        (Response::Inhibited | Response::Tracked, Chamber::V) => {
            // PM5.5: the pending ventricular Pace is cancelled; the
            // cycle starts again from the Sense.
            let pvc = is_pvc(p, &st);
            ventricular_event(p, &mut st, at, false, pvc, false);
            if pvc {
                out.markers.augmentation = Some((Marker::Pvc, at));
            }
        }
        (Response::Inhibited, Chamber::A) => {
            // PM5.5: the pending atrial Pace is cancelled. In DDI
            // the ventricular Pace stays where it was.
            atrial_event(p, &mut st, at, false, false, false);
        }
        (Response::Tracked, Chamber::A) => {
            // PM5.6: a ventricular Pace one AV delay after it.
            atrial_event(p, &mut st, at, false, true, false);
        }
        _ => {
            // A Mode that senses the Chamber and does not respond
            // (the temporary Modes OAO, OVO, ODO): the event is kept.
            let period = match chamber {
                Chamber::A => p.arp,
                Chamber::V => p.vrp,
            };
            let ch = &mut st.chamber[chamber.index()];
            ch.seen = true;
            ch.last = at;
            ch.last_paced = false;
            ch.refractory_until = at.plus(period);
        }
    }
    arm_difference(p, before, &st, &mut out);
    set_marker(&mut out, chamber, Marker::Sense { refractory: false }, at);
    (st, out)
}

/// Contracts (tasks 12.1, 12.2, 16.2): Property P4 (the therapy State
/// returned is the one given or one the State machine allows from it);
/// Property P8 (kept); Property P2's "a Pace is pending" for the ventricle
/// in a Mode that paces it and for the atrium in a Mode that paces it alone
/// (kept by every event at which no change of State was waiting, made so by
/// a tick; at a change, `switched` makes it so for the new Mode; a command
/// is not an event of the heart and Pace-Now withdraws what is pending
/// until the next tick).
#[cfg_attr(creusot, creusot_std::macros::ensures(allowed(s.therapy, result.0.therapy)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(!((*s).pvarp_extended && (*s).pvarp_extended_last_cycle) ==> !(result.0.pvarp_extended && result.0.pvarp_extended_last_cycle)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(_) => true, _ => (p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && (*s).chamber@[1].pending.armed && !(*s).change_waiting ==> result.0.chamber@[1].pending.armed }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(_) => true, _ => (p.mode.paces == Chambers::A) && (*s).chamber@[0].pending.armed && !(*s).change_waiting ==> result.0.chamber@[0].pending.armed }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { .. } => ((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) ==> result.0.chamber@[1].pending.armed) && ((p.mode.paces == Chambers::A) ==> result.0.chamber@[0].pending.armed), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { .. } => !s.change_waiting && p1_params(*p) && p1_inv(*p, *s) ==> p1_inv(*p, result.0), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { .. } => !s.change_waiting && p1_params(*p) && p1_inv(*p, *s) ==> p1_inv(*p, result.0), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { now, .. } => !s.change_waiting && p1_params(*p) && (s.chamber@[1].seen ==> now.0@ >= s.chamber@[1].last.0@) && p1_inv(*p, *s) ==> p1_inv(*p, result.0), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(_) => true, _ => !s.change_waiting && p.mode.response != Response::Triggered ==> p2_rel(*p, *s, result.0, instant_of(e)) }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(_) => true, _ => !s.change_waiting && p.mode.response != Response::Triggered ==> p2_rel_a(*p, *s, result.0, instant_of(e)) }))]
// PM13.1, PM13.2 (2026-11-25): a service found noisy arms nothing and
// withdraws nothing, so the pending Paces stay where they are
// (asynchronous pacing); and it is reported only of a Chamber the Mode
// senses.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { chamber, at, .. } => result.1.markers.atrial == Some((Marker::Noise, at)) || result.1.markers.ventricular == Some((Marker::Noise, at)) ==> result.1.atrial == Pace::Keep && result.1.ventricular == Pace::Keep && (p.mode.senses == Chambers::Both || (p.mode.senses == Chambers::A && chamber == Chamber::A) || (p.mode.senses == Chambers::V && chamber == Chamber::V)), _ => true }))]
// Audit of 2026-11-29: what the step returns for the compares. Every
// instruction but "keep" is of the Pace the returned state has pending, at
// its instant, or the withdrawal of a Chamber it has none pending in; at a
// Paced event the Chamber that paced is armed with the Pace the state has
// pending next (the pacing loop: each Pace arms its successor); a tick on
// a state with nothing pending arms what it makes pending (the start of
// pacing); and Pace-Now withdraws what was armed. Not stated: that "keep"
// is returned at a Sense only where the compare already stands as the new
// state has it, which is `diff_ok` against the accounted state (`sense`'s
// contract) and has no statement over the state the step was given.
#[cfg_attr(creusot, creusot_std::macros::ensures(armed_as(result.0, 0, result.1.atrial) && armed_as(result.0, 1, result.1.ventricular)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { chamber: Chamber::A, .. } => result.0.chamber@[0].pending.armed ==> result.1.atrial != Pace::Keep, Event::Paced { chamber: Chamber::V, .. } => result.0.chamber@[1].pending.armed ==> result.1.ventricular != Pace::Keep, _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { .. } => !s.chamber@[0].pending.armed && !s.chamber@[1].pending.armed ==> (result.0.chamber@[0].pending.armed && !result.0.chamber@[0].unconfirmed ==> result.1.atrial != Pace::Keep) && (result.0.chamber@[1].pending.armed && !result.0.chamber@[1].unconfirmed ==> result.1.ventricular != Pace::Keep), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::PaceNow) => s.therapy != Therapy::PaceNow ==> (s.chamber@[0].pending.armed && !s.chamber@[0].unconfirmed ==> result.1.atrial == Pace::Withdraw) && (s.chamber@[1].pending.armed && !s.chamber@[1].unconfirmed ==> result.1.ventricular == Pace::Withdraw), _ => true }))]
// "Keep", over the state the step is given (2026-11-29, later the same
// day): at a Sense or a tick with no Pace due in either Chamber (the
// state is then its own accounted state), the instructions take compares
// that are as the given state has them to how the returned state has
// them (`diff_ok`): "keep" is returned only where the Pace pending is the
// one that was, at the same instant, or none is and none was. When a Pace
// is due, its Chamber's compare has fired: the Chamber is left alone
// until its Paced event (the second line), which arms it (above).
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { at, .. } => not_due(*s, 0, at) && not_due(*s, 1, at) ==> diff_ok(*s, result.0, 0, result.1.atrial) && diff_ok(*s, result.0, 1, result.1.ventricular), Event::Tick { now, .. } => not_due(*s, 0, now) && not_due(*s, 1, now) ==> diff_ok(*s, result.0, 0, result.1.atrial) && diff_ok(*s, result.0, 1, result.1.ventricular), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { .. } | Event::Tick { .. } => (result.0.chamber@[0].unconfirmed ==> result.1.atrial == Pace::Keep) && (result.0.chamber@[1].unconfirmed ==> result.1.ventricular == Pace::Keep), _ => true }))]
// Properties P1 and P2 across changes of State, across commands, and for
// the atrium of the Modes that pace both Chambers (2026-11-29). Until this
// date the statements above were of events with no change waiting, and of
// the atrium only in a Mode that paces it alone.
//
// An event of the heart with a change waiting either leaves it waiting or
// puts it in force (`switched`), and the state returned says which. Where
// it is left waiting (and where none was), the set in force is as it was
// and everything above holds of `p`, with Property P2 for the atrium of a
// Mode that paces both Chambers (`p2_atrium`, `p2_rel_ab`).
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { at, .. } => result.0.change_waiting || !s.change_waiting ==> same_set(*s, result.0) && ((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && s.chamber@[1].pending.armed ==> result.0.chamber@[1].pending.armed) && (p.mode.paces == Chambers::A && s.chamber@[0].pending.armed ==> result.0.chamber@[0].pending.armed) && (p1_params(*p) && p1_inv(*p, *s) ==> p1_inv(*p, result.0)) && (p.mode.response != Response::Triggered ==> p2_rel(*p, *s, result.0, at) && p2_rel_a(*p, *s, result.0, at) && p2_rel_ab(*p, *s, result.0, at) && (p2_atrium(*p, *s) ==> p2_atrium(*p, result.0))), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { at, .. } => result.0.change_waiting || !s.change_waiting ==> same_set(*s, result.0) && ((p.mode.paces == Chambers::V || p.mode.paces == Chambers::Both) && s.chamber@[1].pending.armed ==> result.0.chamber@[1].pending.armed) && (p.mode.paces == Chambers::A && s.chamber@[0].pending.armed ==> result.0.chamber@[0].pending.armed) && (p1_params(*p) && p1_inv(*p, *s) ==> p1_inv(*p, result.0)) && (p.mode.response != Response::Triggered ==> p2_rel(*p, *s, result.0, at) && p2_rel_a(*p, *s, result.0, at) && p2_rel_ab(*p, *s, result.0, at) && (p2_atrium(*p, *s) ==> p2_atrium(*p, result.0))), _ => true }))]
// Where the change is put in force, the set in force is the returned
// state's `in_force`, and of that set: Property P1 holds outright (it
// supposes only `url_floor` of the new set, and at an atrial event that
// the event is not before the last ventricular event), every Pace the new
// Mode has is pending no later than the event plus the new set's longest
// escape interval (`p2_fresh`; at an atrial event it supposes `av_fits`
// too), and `p2_atrium` holds.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { chamber, at } => s.change_waiting && !result.0.change_waiting ==> result.0.in_force_valid && p2_atrium(result.0.in_force, result.0) && (url_floor(result.0.in_force) && (chamber == Chamber::V || (s.chamber@[1].seen ==> at.0@ >= s.chamber@[1].last.0@)) ==> p1_inv(result.0.in_force, result.0)) && (chamber == Chamber::V || (av_fits(result.0.in_force) && url_floor(result.0.in_force) && (s.chamber@[1].seen ==> at.0@ >= s.chamber@[1].last.0@)) ==> p2_fresh(result.0.in_force, result.0, at)), _ => true }))]
// 2026-12-21 (audit of 2026-12-20, M9; the user's word): at a Sense that
// brings in a change, Property P1 of the new set is stated for a Mode
// whose Paces are not triggered ones, P1's exception as in `p1_params`;
// until then the clause had no exception. A triggered Mode in force from
// the Sense paces the Chamber at the Sense (PM5.4), which is earlier than
// the Sense plus the URL interval. The clause for a Pace's report is as
// it was.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Sense { chamber, at, .. } => s.change_waiting && !result.0.change_waiting ==> result.0.in_force_valid && p2_atrium(result.0.in_force, result.0) && (url_floor(result.0.in_force) && result.0.in_force.mode.response != Response::Triggered && (chamber == Chamber::V || (s.chamber@[1].seen ==> at.0@ >= s.chamber@[1].last.0@)) ==> p1_inv(result.0.in_force, result.0)) && (chamber == Chamber::V || (av_fits(result.0.in_force) && url_floor(result.0.in_force) && (s.chamber@[1].seen ==> at.0@ >= s.chamber@[1].last.0@)) ==> p2_fresh(result.0.in_force, result.0, at)), _ => true }))]
// A tick: whether a change is waiting makes no difference to it in a Mode
// that paces, and a tick that finds nothing pending (the first, and the
// one after Pace-Now) makes every Pace the Mode has pending no later than
// the tick plus the longest escape interval (`p2_fresh`). In a Mode that
// paces nothing a change is in force from the
// tick; given the set in force (`params_of`, what the Therapy_Partition
// passes), the properties hold of the set in force after it.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { now, .. } => (p1_params(*p) && (s.chamber@[1].seen ==> now.0@ >= s.chamber@[1].last.0@) && p1_inv(*p, *s) ==> p1_inv(*p, result.0)) && p2_rel(*p, *s, result.0, now) && p2_rel_a(*p, *s, result.0, now) && p2_rel_ab(*p, *s, result.0, now), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { now, .. } => (p.mode.paces != Chambers::None ==> same_set(*s, result.0) && (p2_atrium(*p, *s) ==> p2_atrium(*p, result.0))) && (p.mode.paces != Chambers::None && !s.chamber@[0].pending.armed && !s.chamber@[1].pending.armed ==> p2_fresh(*p, result.0, now)), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Tick { now, .. } => p.mode.paces == Chambers::None && *p == params_of(*s) ==> p2_fresh(params_of(result.0), result.0, now) && p2_atrium(params_of(result.0), result.0) && (url_floor(params_of(result.0)) && (s.chamber@[1].seen ==> now.0@ >= s.chamber@[1].last.0@) ==> p1_inv(params_of(result.0), result.0)), _ => true }))]
// Commands. None but Pace-Now touches a Chamber's timing, so Property P1
// is kept of every set, and with the set as it was so is Property P2.
// Program, the start and the end of temporary pacing and the magnet
// response leave the set in force as it was (theirs is the change at the
// next timing event, above). Pace-Now withdraws what is pending (PM6.5):
// Property P2 does not hold from it to the next tick, which makes the
// Pace-Now Mode's Pace pending within that Mode's escape interval. A step
// of the threshold test puts its set in force at once and leaves what is
// pending: the set in force after it is the one before or has the
// command's URL, and Property P1 is kept of it if the command's URL
// interval is not longer than that of the set in force; otherwise it is
// not (the Pace pending was placed by the set before).
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(_) => forall<q: Params> p1_inv(q, *s) ==> p1_inv(q, result.0), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::PaceNow) => if s.therapy == Therapy::PaceNow { result.0.chamber == s.chamber && same_set(*s, result.0) } else { !result.0.chamber@[0].pending.armed && !result.0.chamber@[1].pending.armed }, Event::Command(_) => result.0.chamber == s.chamber && result.0.atrial_since_ventricular == s.atrial_since_ventricular && result.0.therapy == s.therapy, _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::PaceNow) | Event::Command(Command::StepTemporary(_)) => true, Event::Command(_) => params_of(result.0) == params_of(*s), _ => true }))]
// A step of the threshold test (2026-11-30): the set in force after it
// is the set before in everything but the amplitudes and the pulse widths
// (`same_timing`), which are the set before's or the command's; so
// Properties P1 and P2 are kept across it of the set in force, whatever
// set the command carries.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::StepTemporary(set)) => same_timing(params_of(*s), params_of(result.0)) && ((params_of(result.0).amplitude == params_of(*s).amplitude && params_of(result.0).width == params_of(*s).width) || (params_of(result.0).amplitude == set.amplitude && params_of(result.0).width == set.width)), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::StepTemporary(set)) => s.therapy == Therapy::Temporary && s.temporary_wanted ==> params_of(result.0).amplitude == set.amplitude && params_of(result.0).width == set.width && result.0.temporary.amplitude == set.amplitude && result.0.temporary.width == set.width, _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Command(Command::StepTemporary(_)) => (p1_inv(params_of(*s), *s) ==> p1_inv(params_of(result.0), result.0)) && (p2_atrium(params_of(*s), *s) ==> p2_atrium(params_of(result.0), result.0)) && (forall<t: Micros> p2_fresh(params_of(*s), *s, t) ==> p2_fresh(params_of(result.0), result.0, t)), _ => true }))]
// The audit's finding 44 (2026-12-04, night), the step's part: a Chamber the
// returned state holds unconfirmed was unconfirmed in the state given or
// has a report to come in the driver (`live`); and the instruction for an
// unconfirmed Chamber is "keep", whatever the event, so that nothing the
// step asks of the driver withdraws that report.
#[cfg_attr(creusot, creusot_std::macros::ensures((result.0.chamber@[0].unconfirmed ==> s.chamber@[0].unconfirmed || live@[0]) && (result.0.chamber@[1].unconfirmed ==> s.chamber@[1].unconfirmed || live@[1])))]
#[cfg_attr(creusot, creusot_std::macros::ensures((result.0.chamber@[0].unconfirmed ==> result.1.atrial == Pace::Keep) && (result.0.chamber@[1].unconfirmed ==> result.1.ventricular == Pace::Keep)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { chamber: Chamber::A, .. } => !result.0.chamber@[0].unconfirmed, Event::Paced { chamber: Chamber::V, .. } => !result.0.chamber@[1].unconfirmed, _ => true }))]
// The hand-off at a Paced report (2026-12-04, findings B52 and B53 as a
// statement): if the other Chamber's Pace, where the step could account
// it, was to come in the driver before the report (nothing is supposed
// of the reported Chamber, whose flag the report has cleared), then after
// it every such Pace of either Chamber is to come already or is armed by
// the step's instruction. Both
// findings were a Pace left pending at a report with nothing armed for it.
// Not stated of a Sense or a tick: there an accounted atrial Pace can make
// a ventricular one pending where none was, with "keep".
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { chamber: Chamber::A, .. } => armed_or_live(*s, 1, live) ==> armed_after(result.0, 0, result.1.atrial, live) && armed_after(result.0, 1, result.1.ventricular, live), Event::Paced { chamber: Chamber::V, .. } => armed_or_live(*s, 0, live) ==> armed_after(result.0, 0, result.1.atrial, live) && armed_after(result.0, 1, result.1.ventricular, live), _ => true }))]
// "Pacing goes on" (2026-12-11; the stronger form of the audit's finding
// 44), at the three other kinds of event. A Pace of a Chamber the step
// could account that was to come in the driver before a Sense, a tick or a
// command is to come after it or is armed by the step's instruction: for
// the atrium outright, for the ventricle where `pair_inv` held (see there).
// `pair_inv` is kept by every event under a set in force that is
// `single_m`, of the set in force after the event; and the sets a state
// holds stay `single_m` if a command's set is.
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { .. } => true, _ => (armed_or_live(*s, 0, live) ==> armed_after(result.0, 0, result.1.atrial, live)) && (pair_inv(*p, *s) && armed_or_live(*s, 1, live) ==> armed_after(result.0, 1, result.1.ventricular, live)) }))]
// At a Paced report the reported Chamber's own Pace, where the state has
// one pending after it, is armed by the instruction, whatever the other
// Chamber's flag (the report of the other Chamber may have been read by
// the same Job and not yet given).
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { chamber: Chamber::A, .. } => armed_after(result.0, 0, result.1.atrial, live), Event::Paced { chamber: Chamber::V, .. } => armed_after(result.0, 1, result.1.ventricular, live), _ => true }))]
#[cfg_attr(creusot, creusot_std::macros::ensures(single_m(p.mode) && *p == params_of(*s) && pair_inv(*p, *s) ==> pair_inv(params_of(result.0), result.0)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(sets_single(*s) && cmd_single(e) ==> sets_single(result.0)))]
// A Paced report with no change of State waiting leaves none waiting (with
// the clause above that it leaves the State and its sets: for the Jobs of
// the Therapy_Partition before its first Job of `control`).
#[cfg_attr(creusot, creusot_std::macros::ensures(match e { Event::Paced { .. } => !s.change_waiting ==> !result.0.change_waiting, _ => true }))]
#[inline(always)]
#[must_use]
pub fn step(p: &Params, s: &State, e: Event, live: [bool; 2]) -> (State, Arming) {
    let mut out = Arming::NONE;
    match e {
        Event::Paced { chamber, at } => {
            let mut st = *s;
            // The other Chamber's Pace, if it was due by now.
            // The other Chamber's flag, by cases (the App_Prover reads the
            // match, not `index`).
            let other_live = match chamber {
                Chamber::A => live[1],
                Chamber::V => live[0],
            };
            account(p, &mut st, chamber.other(), at, other_live);
            if matches!(chamber, Chamber::A) {
                let _ = atr_atrial(&mut st, at);
            }
            let before = st;
            let ch = st.chamber[chamber.index()];
            // A Pace the state no longer had pending at this instant: a
            // Sense moved or withdrew it too late for the compare (PD-04).
            let expected = ch.unconfirmed || (ch.pending.armed && at.is_at_or_after(ch.pending.at));
            // A Pace of a beat the state has applied already: one that was
            // accounted before its report, or one that follows the
            // Chamber's last event at once (`same_beat`). The record of
            // the cycles is not written a second time for it.
            let again = ch.unconfirmed || same_beat(p, &ch, chamber, at, expected);
            if st.change_waiting && is_timing(p, chamber) {
                // The State machine: the change in force from this event.
                let np = switched(&mut st, chamber, at, true, again);
                st.chamber[chamber.index()].unconfirmed = false;
                arm_difference(&np, &before, &st, &mut out);
                set_pace(&mut out, chamber, arm_from(&np, &st, chamber));
                // 2026-12-04, night (finding B53): as below, a ventricular Pace
                // that had been accounted left the atrial Pace it made
                // pending armed by nothing. Where the change leaves that
                // Pace at the same instant the difference above keeps it,
                // and until this date nothing armed it: the atrium was
                // accounted at its instant with no compare and not paced
                // again.
                if ch.unconfirmed && matches!(chamber, Chamber::V) && !st.chamber[Chamber::A.index()].unconfirmed {
                    set_pace(&mut out, Chamber::A, arm_from(&np, &st, Chamber::A));
                }
                set_marker(&mut out, chamber, Marker::Pace { fused: !expected }, at);
                return (st, out);
            }
            if !ch.unconfirmed {
                apply_pace(p, &mut st, chamber, at, again);
            } else if ch.last_paced && at.0 != ch.last.0 && !coupled(p) {
                // A Pace already applied, reported at another instant than
                // the state had it pending (an arming the hardware layer
                // moved and `rearmed` was not told of): in a Mode of one
                // Chamber the interval restarts from the reported instant,
                // unless a Sense has started it again since. In a Mode of
                // both Chambers the other Chamber's instants hang on this
                // one and events of it may have come since, so the state
                // stands. The cycle recorded when the Pace was accounted
                // stands too (2026-12-29, with finding H5 of the audit of
                // 2026-12-22: until then a second cycle was recorded here,
                // of the distance between the two instants).
                apply_pace(p, &mut st, chamber, at, true);
            }
            st.chamber[chamber.index()].unconfirmed = false;
            arm_difference(p, &before, &st, &mut out);
            // The Chamber that paced is armed from the state: its compare
            // is spent whatever the state had pending before.
            set_pace(&mut out, chamber, arm_from(p, &st, chamber));
            // A ventricular Pace that had been accounted: the atrial Pace
            // it made pending was armed by nothing yet.
            if ch.unconfirmed && matches!(chamber, Chamber::V) && !st.chamber[Chamber::A.index()].unconfirmed {
                set_pace(&mut out, Chamber::A, arm_from(p, &st, Chamber::A));
            }
            set_marker(&mut out, chamber, Marker::Pace { fused: !expected }, at);
            (st, out)
        }
        Event::Sense { chamber, at, edges } => {
            // Property P3 is stated on `sense`, against this state: the
            // accounted one, with what every service of a sense line
            // records whatever comes of it (the atrial interval for ATR,
            // the service for the noise rule).
            let mut before = accounted(p, s, at, live);
            let onset = matches!(chamber, Chamber::A) && atr_atrial(&mut before, at);
            if serviced(p, &mut before, chamber, at, edges) {
                // PM13.1, PM13.2: a noisy cycle. The pending Pace stays
                // where it is, whatever was sensed: asynchronous pacing.
                set_marker(&mut out, chamber, Marker::Noise, at);
                return (before, out);
            }
            if onset {
                out.markers.augmentation = Some((Marker::AtrialTachy, at));
            }
            if before.change_waiting && is_timing(p, chamber) && p.mode.senses(chamber) && !blanked(&before, chamber, at) && !refractory(p, &before, chamber, at) {
                // The State machine: the change in force from this Sense.
                let mut st = before;
                let np = switched(&mut st, chamber, at, false, false);
                // PM5.4 (audit of 2026-12-20, M9; the user's decision of
                // 2026-12-21): the change is in force from this Sense, so
                // the Mode now in force answers it. A triggered Mode that
                // paces the Chamber paces it at once, as `sense` does;
                // until then the Pace came one escape interval later.
                if matches!(np.mode.response, Response::Triggered) && np.mode.paces(chamber) {
                    st.chamber[chamber.index()].pending = Pending::at(at);
                }
                arm_difference(&np, &before, &st, &mut out);
                set_marker(&mut out, chamber, Marker::Sense { refractory: false }, at);
                return (st, out);
            }
            let (st, mut sensed) = sense(p, &before, chamber, at);
            if onset && sensed.markers.augmentation.is_none() {
                sensed.markers.augmentation = out.markers.augmentation;
            }
            (st, sensed)
        }
        Event::Tick { now, magnet, link_up, battery, activity } => {
            let before = accounted(p, s, now, live);
            let mut st = before;
            // PM15: the sensor rate, one step per period, in a
            // rate-adaptive Mode; it is in force from the next event that
            // starts an escape interval.
            if p.mode.adaptive {
                let from = if st.sensor_known { st.sensor_rate } else { 0 };
                st.sensor_rate = sensor_next(p, from, activity);
                st.sensor_interval = interval_of(st.sensor_rate);
                st.sensor_known = true;
            } else {
                st.sensor_known = false;
            }
            // The inputs of the State machine, and whether they ask for a
            // change: it comes into force at the next timing event.
            st.magnet = magnet;
            st.link_up = link_up;
            st.battery = battery;
            st.change_waiting = waiting(&st);
            if st.change_waiting && matches!(p.mode.paces, crate::mode::Chambers::None) {
                // A Mode that paces nothing may have no timing event to
                // come: the change is in force from this tick.
                resolve(&mut st);
                let np = *st.params();
                st.chamber[Chamber::A.index()].pending = Pending::NONE;
                st.chamber[Chamber::V.index()].pending = Pending::NONE;
                st.atrial_since_ventricular = false;
                tick(&np, &mut st, now);
                arm_difference(&np, &before, &st, &mut out);
            } else {
                tick(p, &mut st, now);
                arm_difference(p, &before, &st, &mut out);
            }
            (st, out)
        }
        Event::Command(c) => {
            let mut st = *s;
            match c {
                Command::Program(set) => {
                    // PM7.4, PM6.7: in force, and the State with it, at the
                    // next timing event.
                    st.staged = set;
                    st.staged_valid = true;
                }
                Command::StartTemporary(set) => {
                    // PM6.3: from the Permanent State (also under the
                    // magnet), with the link up; otherwise the command is
                    // without effect. The set is not in force until the
                    // State is.
                    let base = match st.therapy {
                        Therapy::Magnet => st.before_magnet,
                        t => t,
                    };
                    let low = matches!(st.battery, Battery::Ert | Battery::Erp | Battery::Tripped);
                    if matches!(base, Therapy::Permanent) && st.link_up && !low {
                        st.temporary = set;
                        st.temporary_wanted = true;
                    }
                }
                Command::StepTemporary(set) => {
                    // PM17.4: only in the Temporary State, which it does
                    // not change. Of the command's set the step takes the
                    // values a threshold test steps and no other: the
                    // amplitudes and the pulse widths, in force from here
                    // as its pulses are from the next arming. Nothing of
                    // the timing is the command's to change (2026-11-30:
                    // until then the whole set was put in force, and a
                    // set with other rates left a Pace pending that the
                    // new rates did not allow).
                    if matches!(st.therapy, Therapy::Temporary) && st.temporary_wanted {
                        st.temporary.amplitude = set.amplitude;
                        st.temporary.width = set.width;
                        if st.in_force_valid {
                            st.in_force.amplitude = set.amplitude;
                            st.in_force.width = set.width;
                        }
                    }
                }
                Command::EndTemporary => st.temporary_wanted = false,
                // PM8.4: in force, with the State, at the next timing event.
                Command::MagnetResponse(on) => st.magnet_off = !on,
                Command::PaceNow => {
                    // PM6.5: at once. What was pending is withdrawn; the
                    // next tick arms the first Pace-Now pulse, one Pace-Now
                    // escape interval from it (PM6.6).
                    if !matches!(st.therapy, Therapy::PaceNow) {
                        st.therapy = Therapy::PaceNow;
                        st.before_magnet = Therapy::PowerOnReset;
                        st.temporary_wanted = false;
                        st.staged_valid = false;
                        st.chamber[Chamber::A.index()].pending = Pending::NONE;
                        st.chamber[Chamber::V.index()].pending = Pending::NONE;
                        st.atrial_since_ventricular = false;
                        st.in_force = in_force(&st);
                        st.in_force_valid = true;
                        arm_difference(p, s, &st, &mut out);
                    }
                }
            }
            st.change_waiting = waiting(&st);
            (st, out)
        }
    }
}

/// [`step`] for a caller with no driver to ask (the host tests of the
/// timing logic, which report every Pace at its instant): every pending
/// Pace is taken to have a compare armed. The Therapy_Partition does not
/// use this: it passes the driver's flags.
#[inline(always)]
#[must_use]
pub fn step_armed(p: &Params, s: &State, e: Event) -> (State, Arming) {
    step(p, s, e, [true, true])
}
