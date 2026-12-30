//! pm-hw: the hardware layer of the PACEMAKER experiment
//! (`docs/pacemaker/design.md`, decisions PD-02, PD-03 and PD-10; task 7.1).
//!
//! The therapy Tasks see the board through [`Hw`]. [`Driver`] implements it
//! as sequences of register accesses over a [`Board`], which names the
//! registers by their role: on the nRF52840 a role is a register of TIMER3,
//! of a counter (TIMER1, TIMER2) or of GPIOTE, reached through `rsk::mmio`
//! (task 7.2); on the host it is the register model of this crate's tests,
//! which lets the timer run on, and a compare fire, between any two
//! accesses. The sequences are the same code in both.
//!
//! What the sequences have to get right (design, "Arming and the lead"):
//!
//! - a compare written with a value the counter has passed does not fire
//!   until the counter wraps, so a start is only called armed when a
//!   reading of the present taken after the write still has it ahead;
//! - an end compare written while its pulse is high, or just before an
//!   armed start fires, leaves the pin high until the new value, so an end
//!   compare is written only with the start disarmed, its event flag clear
//!   and no forced pulse in progress (Property P6).
#![no_std]
#![forbid(unsafe_code)]

// The App_Prover's library, when this source is compiled under it.
#[cfg(feature = "creusot")]
extern crate creusot_std;

use pm_core::{Chamber, Micros};

pub mod count;
pub use count::Count;

/// How far ahead a start is placed when the instant asked for cannot be
/// met: it has to cover what can delay the Job between its reading of the
/// present and its write of the start compare (a Kernel hold, and entries
/// that follow it). Proposal; task 1.3 measures it.
pub const LEAD: u32 = 500;

/// What a start compare must still be ahead of the present, read after the
/// write, to count as armed: the error of the present's reading (half the
/// clock offset's spread, "The two clocks") and the timer's own latency of
/// a few ticks. Proposal; task 1.3 measures it.
pub const GUARD: u32 = 64;

/// How far behind the present a disarmed start compare is put: far enough
/// that no error of the present's reading puts it ahead. It would fire
/// when the counter comes round to it, 2^32 - 2^30 µs (53.7 minutes)
/// later, so a Chamber that stays disarmed is refreshed ([`Hw::refresh`]).
pub const FAR: u32 = 1 << 30;

/// The rounds of the arming sequence (a constant bound, PR-16).
pub const ROUNDS: usize = 3;

/// The rounds of the sense service's exact re-arming (a constant bound).
pub const SENSE_ROUNDS: usize = 3;

/// How many edges ahead the sense compare is put when every exact round
/// lost its race against arriving edges: only a storm of edges faster than
/// a register access does that, and it reaches the compare at once.
pub const STORM_SKIP: u32 = 16;

/// How long the safe state waits for a pulse that has begun to end by its
/// own end compare, in µs: above the widest pulse (1.9 ms, Table 19-1)
/// behind the lead of a forced one ([`LEAD`]).
pub const PULSE_END: u32 = 4_000;

/// The pace outputs as the safe state reaches them (audit of 2026-12-22,
/// finding H2; PM23.5, PM28.4). No Job runs in the safe state, while the
/// therapy timer, its compares and the channels from them to the pins go
/// on: a start compare left behind the counter comes round after 53.7
/// minutes and sets its pin, and nothing clears it but an end compare that
/// may be a long way off. So the Application's safe state begins with
/// [`make_safe`], which needs these four steps of the board.
pub trait Outputs {
    /// No start compare reaches a pace pin any more: the channels from the
    /// start compares to the pins' set tasks are disabled.
    fn starts_off(&mut self);
    /// At least `micros` µs pass.
    fn wait(&mut self, micros: u32);
    /// Every pace pin, and its copy, low by software.
    fn pins_low(&mut self);
    /// Every channel disabled and the therapy timer stopped.
    fn timer_off(&mut self);
}

/// The pace outputs made safe: no pulse begins from the first step on; a
/// pulse that had begun ends at its own end compare, whole, during the
/// wait; then both pins are low whatever has happened (an end compare that
/// was not in force), and nothing of the timer reaches them again.
#[inline(always)]
pub fn make_safe<O: Outputs>(o: &mut O) {
    o.starts_off();
    o.wait(PULSE_END);
    o.pins_low();
    o.timer_off();
}

/// A register by its role. The Board maps each to a register address.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub enum Reg {
    /// The therapy timer's compare that starts the Chamber's pulse.
    StartCompare(Chamber),
    /// The compare that ends it.
    EndCompare(Chamber),
    /// The start compare's event flag: reads non-zero once the compare has
    /// fired; written 0 to clear.
    StartEvent(Chamber),
    /// The end compare's event flag, which raises the timer's interrupt.
    EndEvent(Chamber),
    /// The therapy timer's capture of the Chamber's latest sense edge.
    SenseInstant(Chamber),
    /// The Chamber's edge counter: written 1, captures the count.
    CountCapture(Chamber),
    /// The captured count.
    Count(Chamber),
    /// The count at which the counter raises its interrupt.
    CountCompare(Chamber),
    /// The counter's compare event flag; written 0 to clear.
    CountEvent(Chamber),
    /// Written 1: the Chamber's pace pin (and its copy) high, by software.
    PaceSet(Chamber),
    /// Written 1: the Chamber's pace pin (and its copy) low, by software.
    PaceClear(Chamber),
    /// Reads non-zero while the magnet is applied.
    Magnet,
}

/// The board's fault at Init.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub enum HwFault {
    /// The offset between the Kernel time base and the therapy timer could
    /// not be measured within its spread.
    ClockOffset,
}

/// The registers and the clock of a board.
pub trait Board {
    /// Init: pins, channels, timers started, the clock offset measured.
    fn configure(&mut self) -> Result<(), HwFault>;
    fn read(&mut self, reg: Reg) -> u32;
    fn write(&mut self, reg: Reg, value: u32);
    /// The present, in therapy microseconds.
    fn now(&mut self) -> Count;
}

/// A borrowed board is a board: the Tasks keep the board's own words in
/// the Resource and lend them to a driver for one Critical_Section.
impl<B: Board + ?Sized> Board for &mut B {
    #[inline(always)]
    fn configure(&mut self) -> Result<(), HwFault> {
        (**self).configure()
    }

    #[inline(always)]
    fn read(&mut self, reg: Reg) -> u32 {
        (**self).read(reg)
    }

    #[inline(always)]
    fn write(&mut self, reg: Reg, value: u32) {
        (**self).write(reg, value)
    }

    #[inline(always)]
    fn now(&mut self) -> Count {
        (**self).now()
    }
}

/// The outcome of arming a Pace.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub enum Armed {
    /// The start compare is armed at `at`, ahead of the present, with its
    /// end compare at `at` plus the width. `moved`: `at` is later than the
    /// instant asked for, by no more than [`LEAD`] past the present.
    Ok { at: Micros, moved: bool },
    /// A Pace of the Chamber has fired and is not yet reported: nothing
    /// was written. The `pace` Job arms from the state.
    TooLate,
    /// No start compare could be armed in [`ROUNDS`] rounds: the pin was
    /// set by software at about `at`. `timed`: its end compare ends the
    /// pulse; otherwise the pin was cleared by software as well. Either
    /// way the pulse's length is software's, not the programmed width.
    Late { at: Micros, timed: bool },
}

/// The outcome of withdrawing a Pace.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub enum Disarmed {
    /// The start compare is disarmed; no Pace of the Chamber will fire.
    Withdrawn,
    /// The Pace had fired already (design PD-04).
    TooLate,
}

/// The Paces whose pulses have ended since the last report.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub struct Fired {
    /// Per Chamber, whether a Pace is reported.
    pub fired: [bool; 2],
    /// Its instant, when it is.
    pub at: [Micros; 2],
}

/// One service of a Chamber's sense line.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub struct Sensed {
    /// The instant of the latest edge.
    pub at: Micros,
    /// The edges since the last service.
    pub edges: u32,
}

/// What the therapy Tasks need of the board.
///
/// For the App_Prover (2026-12-04, the audit's finding 44): `to_come(i)`
/// says a report of Chamber `i` is still to come from this layer (a Pace
/// armed, a pulse in progress or forced, a report owed). The contracts say
/// what each call does to it: an arming leaves a report of its Chamber to
/// come; a call about one Chamber leaves the other's as it was; a report
/// to come stays until `fired` or `owed` returns it; nothing else changes
/// it. `live` returns it for both Chambers, which is what the therapy hands
/// the step, so that the step accounts a Pace only where one can have been
/// delivered.
pub trait Hw {
    #[cfg(creusot)]
    #[creusot_std::macros::logic]
    fn to_come(self, i: creusot_std::prelude::Int) -> bool;

    /// Init: pins, channels, timers started, the clock offset measured.
    /// Nothing of an incarnation before is kept: each start compare is put
    /// behind the counter, each pin low and each event flag clear, so no
    /// report of either Chamber is to come when the call returns (audit of
    /// 2026-12-22, finding H1; until then the contract said the reports to
    /// come were kept, which the hardware did not do).
    #[cfg_attr(creusot, creusot_std::macros::ensures(!(^self).to_come(0) && !(^self).to_come(1)))]
    fn configure(&mut self) -> Result<(), HwFault>;
    /// The present, in therapy microseconds.
    #[cfg_attr(creusot, creusot_std::macros::ensures((^self).to_come(0) == (*self).to_come(0) && (^self).to_come(1) == (*self).to_come(1)))]
    fn now(&mut self) -> Micros;
    /// Arm a Pace of `chamber`: high at `start`, low `width` µs later.
    #[cfg_attr(creusot, creusot_std::macros::ensures((chamber == Chamber::A ==> (^self).to_come(0) && (^self).to_come(1) == (*self).to_come(1)) && (chamber == Chamber::V ==> (^self).to_come(1) && (^self).to_come(0) == (*self).to_come(0))))]
    fn arm(&mut self, chamber: Chamber, start: Micros, width: u32) -> Armed;
    /// Withdraw the armed Pace of `chamber`, if its start has not passed.
    #[cfg_attr(creusot, creusot_std::macros::ensures((chamber == Chamber::A ==> (^self).to_come(1) == (*self).to_come(1)) && (chamber == Chamber::V ==> (^self).to_come(0) == (*self).to_come(0))))]
    fn disarm(&mut self, chamber: Chamber) -> Disarmed;
    /// Keep a Chamber that has no Pace armed disarmed: called every period
    /// of `control`, so that a start compare left behind the counter never
    /// comes round. Does nothing to a Chamber with a Pace armed or fired.
    #[cfg_attr(creusot, creusot_std::macros::ensures((^self).to_come(0) == (*self).to_come(0) && (^self).to_come(1) == (*self).to_come(1)))]
    fn refresh(&mut self, chamber: Chamber);
    /// The Paces whose pulses have ended since the last call (`pace`).
    #[cfg_attr(creusot, creusot_std::macros::ensures(((*self).to_come(0) ==> (^self).to_come(0) || result.fired@[0]) && ((*self).to_come(1) ==> (^self).to_come(1) || result.fired@[1])))]
    fn fired(&mut self) -> Fired;
    /// The forced pulses that software ended since the last call
    /// (`Armed::Late { timed: false, .. }`): no interrupt follows such a
    /// pulse, so `control` asks for them every period and gives each to the
    /// step as its `Paced` event.
    #[cfg_attr(creusot, creusot_std::macros::ensures(((*self).to_come(0) ==> (^self).to_come(0) || result.fired@[0]) && ((*self).to_come(1) ==> (^self).to_come(1) || result.fired@[1])))]
    fn owed(&mut self) -> Fired;
    /// The edges of `chamber` since the last call and the latest one's
    /// instant. The call also arms the Chamber's counter for the next edge,
    /// so Init makes one call per Chamber before any edge can be awaited.
    #[cfg_attr(creusot, creusot_std::macros::ensures((^self).to_come(0) == (*self).to_come(0) && (^self).to_come(1) == (*self).to_come(1)))]
    fn sensed(&mut self, chamber: Chamber) -> Option<Sensed>;
    /// The magnet pin.
    #[cfg_attr(creusot, creusot_std::macros::ensures((^self).to_come(0) == (*self).to_come(0) && (^self).to_come(1) == (*self).to_come(1)))]
    fn magnet(&mut self) -> bool;
    /// Per Chamber, whether a report of it is still to come: a Pace armed,
    /// a pulse in progress or forced, or a report owed. The therapy hands
    /// this to the step with every event (findings B52, B53).
    #[cfg_attr(creusot, creusot_std::macros::ensures(result@[0] == self.to_come(0) && result@[1] == self.to_come(1)))]
    fn live(&self) -> [bool; 2];
}

/// The counter's value at an instant: its low 32 bits.
#[inline(always)]
#[must_use]
pub const fn count_of(m: Micros) -> Count {
    Count((m.0 % 0x1_0000_0000) as u32)
}

/// What the driver keeps between calls. All zero at start (a Partition's
/// statics are): nothing armed, nothing forced, no edge counted.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(not(creusot), derive(PartialEq, Eq))]
pub struct DriverState {
    /// Per Chamber: a start compare was armed and its Pace is not yet
    /// reported or withdrawn.
    pub armed: [bool; 2],
    /// The instant last written to the start compare, or of a forced pulse.
    pub last_start: [Micros; 2],
    /// A pulse set by software is high until its end compare (no start
    /// event flag stands for it).
    pub forced: [bool; 2],
    /// The count of the Chamber's edge counter at the last service.
    pub counted: [u32; 2],
    /// Pulses set by software because no start compare could be armed.
    pub late_arms: u32,
    /// Of those, pulses whose end was also made by software.
    pub untimed: u32,
    /// Per Chamber: a pulse ended by software whose report is owed
    /// ([`Hw::owed`]; audit of 2026-12-03). No end compare and no start
    /// flag stands for such a pulse, so [`Hw::fired`] never reports it.
    /// 1 when owed; a word a Chamber, so that the state has no padding
    /// (the Partition's statics are read as bytes at build time).
    pub owed: [u32; 2],
    /// The present as the therapy counts it (64 bits, from the Partition's
    /// start, never wrapping), and the counter's value it belongs to: every
    /// reading of the counter moves both on, and a counter value near the
    /// present is given its 64-bit instant from them ([`Driver::extend`]).
    pub now: Micros,
    pub now_count: u32,
}

/// The witness that a Chamber's start compare has just been put on the far
/// side of the counter and its event flag then read clear: what Property P6
/// asks before an end compare is written. Only
/// [`Driver::disarm_and_check`] makes one, it cannot be copied, and
/// [`Driver::write_end`], the only writer of an end compare, consumes it:
/// the order of P6 is checked by the compiler (task 12.4).
struct Free(Chamber);

/// For the App_Prover: the driver's three flags of every Chamber are as
/// they were (what a reading of the counter or a register write leaves).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn flags_kept(a: DriverState, b: DriverState) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { b.armed == a.armed && b.forced == a.forced && b.owed == a.owed }
}

/// For the App_Prover: a report of Chamber `i` is still to come: a Pace
/// is armed or its pulse forced (`Hw::fired` reports it), or a pulse ended
/// by software is owed (`Hw::owed`).
#[cfg(creusot)]
#[creusot_std::macros::logic(open)]
pub fn report_to_come(d: DriverState, i: creusot_std::prelude::Int) -> bool {
    use creusot_std::macros::pearlite;
    pearlite! { d.armed@[i] || d.forced@[i] || d.owed@[i]@ != 0 }
}

/// [`Hw`] over a [`Board`].
pub struct Driver<B: Board> {
    pub board: B,
    pub state: DriverState,
    /// The lead and the guard in force: [`LEAD`] and [`GUARD`], unless a
    /// measurement sets others (the spike of task 1.3 sweeps them).
    pub lead: u32,
    pub guard: u32,
}

impl<B: Board> Driver<B> {
    #[inline(always)]
    pub fn new(board: B) -> Driver<B> {
        Driver { board, state: DriverState { armed: [false; 2], last_start: [Micros(0); 2], forced: [false; 2], counted: [0; 2], late_arms: 0, untimed: 0, owed: [0; 2], now: Micros(0), now_count: 0 }, lead: LEAD, guard: GUARD }
    }

    /// A driver that goes on from `state`, with the lead and the guard of
    /// the design: for one Critical_Section, after which the caller keeps
    /// `self.state` again.
    #[cfg_attr(creusot, creusot_std::macros::ensures(result.state == state))]
    #[inline(always)]
    pub fn resume(board: B, state: DriverState) -> Driver<B> {
        Driver { board, state, lead: LEAD, guard: GUARD }
    }

    /// The counter read, and the present moved on by what it has advanced
    /// since the last reading. The counter wraps every 71.6 minutes and is
    /// read at least every period of `control`, so the advance is the
    /// difference modulo 2^32.
    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn present(&mut self) -> Count {
        let c = self.board.now();
        let advanced = c.0.wrapping_sub(self.state.now_count);
        self.state.now = self.state.now.plus(advanced);
        self.state.now_count = c.0;
        c
    }

    /// The instant of a counter value within 2^31 µs (35.8 minutes) of the
    /// present, on either side: a compare just written, or a sense edge
    /// just captured.
    #[inline(always)]
    #[must_use]
    pub fn extend(&self, c: Count) -> Micros {
        let ahead = c.0.wrapping_sub(self.state.now_count);
        if ahead < 0x8000_0000 {
            self.state.now.plus(ahead)
        } else {
            self.state.now.minus(self.state.now_count.wrapping_sub(c.0))
        }
    }

    /// Steps 1 and 2 of the sequence: the start compare to the far side of
    /// the counter, after which nothing of the Chamber can fire; then
    /// whether a Pace had fired before that (its event flag is set).
    /// Returns the witness that the Chamber is free (disarmed and nothing
    /// fired), or `None`.
    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn disarm_and_check(&mut self, c: Chamber) -> Option<Free> {
        let far = self.present().minus(FAR);
        self.board.write(Reg::StartCompare(c), far.0);
        if self.board.read(Reg::StartEvent(c)) == 0 {
            Some(Free(c))
        } else {
            None
        }
    }

    /// The one place an end compare is written (Property P6): it takes the
    /// witness of [`Driver::disarm_and_check`] and spends it, so that no
    /// end compare can be written without the start compare disarmed and
    /// its event flag read clear just before, and none twice on one check.
    /// The end flag is cleared after the compare is written (no pulse is
    /// in progress, so a set flag is stale: the end compare of a withdrawn
    /// Pace, or of a round that was not in time, coming past).
    ///
    /// The compare first, then the flag (audit of 2026-12-22, finding H8).
    /// Until 2026-12-29 the flag was cleared first, and the compare still
    /// in force could come past between the two writes and set it again;
    /// a `pace` Job that then ran inside the new pulse took the pulse as
    /// ended, and the next arming moved the end compare from under it.
    /// With the old compare replaced before the clear, only the new one
    /// can set the flag afterwards. If the new one fires before the clear
    /// (an end at or behind the counter), its start is behind the counter
    /// too and does not fire: the caller's check of the start sends it to
    /// another round, which writes the end again.
    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn write_end(&mut self, free: Free, end: Count) {
        let Free(c) = free;
        self.board.write(Reg::EndCompare(c), end.0);
        self.board.write(Reg::EndEvent(c), 0);
    }

    /// The count of the Chamber's edge counter.
    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn count(&mut self, c: Chamber) -> u32 {
        self.board.write(Reg::CountCapture(c), 1);
        self.board.read(Reg::Count(c))
    }
}

impl<B: Board> Hw for Driver<B> {
    #[cfg(creusot)]
    #[creusot_std::macros::logic(open)]
    fn to_come(self, i: creusot_std::prelude::Int) -> bool {
        report_to_come(self.state, i)
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(result@[0] == report_to_come(self.state, 0) && result@[1] == report_to_come(self.state, 1)))]
    #[inline(always)]
    fn live(&self) -> [bool; 2] {
        [
            self.state.armed[0] || self.state.forced[0] || self.state.owed[0] != 0,
            self.state.armed[1] || self.state.forced[1] || self.state.owed[1] != 0,
        ]
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(!report_to_come((^self).state, 0) && !report_to_come((^self).state, 1)))]
    #[inline(always)]
    fn configure(&mut self) -> Result<(), HwFault> {
        let configured = self.board.configure();
        let _ = self.present();
        // The Partition may be starting again with the timer as the
        // incarnation before left it (PM23.2, PM28.4): a Pace armed, a
        // pulse high, or a pulse ended whose report its `pace` Job never
        // made. Nothing of it is kept: each start compare goes to the far
        // side of the counter, each pin low, and each event flag clear, so
        // that no Pace of that incarnation fires or is reported in this one
        // (reported, it would carry this incarnation's zeroed instant, and
        // the step would pace again at once: found on the rig, task 17.1).
        // The driver's own flags go with them (audit of 2026-12-22, finding
        // H1): a flag left set would stand for a report that the cleared
        // hardware never makes, and its Chamber would wait for it for good.
        let mut k = 0;
        #[cfg_attr(creusot, creusot_std::macros::variant(2 - k@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(k@ <= 2))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(forall<j: creusot_std::prelude::Int> 0 <= j && j < k@ ==> !report_to_come(self.state, j)))]
        while k < 2 {
            let c = if k == 0 { Chamber::A } else { Chamber::V };
            let far = self.present().minus(FAR);
            self.board.write(Reg::StartCompare(c), far.0);
            self.board.write(Reg::PaceClear(c), 1);
            self.board.write(Reg::StartEvent(c), 0);
            self.board.write(Reg::EndEvent(c), 0);
            self.state.armed[k] = false;
            self.state.forced[k] = false;
            self.state.owed[k] = 0;
            k += 1;
        }
        configured
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn now(&mut self) -> Micros {
        let _ = self.present();
        self.state.now
    }

    // 2026-12-04 (the audit's finding on an unconfirmed Chamber): whatever
    // the answer, a report of the Chamber is still to come when the call
    // returns. Until this date a `TooLate` answered on a start flag found
    // set with no Pace armed by the driver left no flag set, and the state
    // could hold the Chamber unconfirmed with nothing in the driver that
    // stood for the report.
    #[cfg_attr(creusot, creusot_std::macros::ensures((c == Chamber::A ==> report_to_come((^self).state, 0)) && (c == Chamber::V ==> report_to_come((^self).state, 1))))]
    #[cfg_attr(creusot, creusot_std::macros::ensures((c == Chamber::A ==> report_to_come((^self).state, 1) == report_to_come((*self).state, 1)) && (c == Chamber::V ==> report_to_come((^self).state, 0) == report_to_come((*self).state, 0))))]
    #[inline(always)]
    fn arm(&mut self, c: Chamber, start: Micros, width: u32) -> Armed {
        let i = c.index();
        if self.state.forced[i] {
            return Armed::TooLate;
        }
        // The instant as the therapy has it, and as the counter's value.
        let mut instant = start;
        let mut start = count_of(start);
        let mut moved = false;
        let mut round = 0;
        #[cfg(creusot)]
        let was = creusot_std::macros::snapshot!(self.state);
        // Property P7: the sequence ends within `ROUNDS` rounds.
        #[cfg_attr(creusot, creusot_std::macros::variant(ROUNDS@ - round@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(round@ <= ROUNDS@))]
        // The other Chamber's flags are as at the call (2026-12-04).
        #[cfg_attr(creusot, creusot_std::macros::invariant((c == Chamber::A ==> self.state.armed@[1] == was.armed@[1] && self.state.forced@[1] == was.forced@[1] && self.state.owed@[1] == was.owed@[1]) && (c == Chamber::V ==> self.state.armed@[0] == was.armed@[0] && self.state.forced@[0] == was.forced@[0] && self.state.owed@[0] == was.owed@[0])))]
        while round < ROUNDS {
            let free = match self.disarm_and_check(c) {
                Some(free) => free,
                // Before this Job, or as it began; or, in a later round,
                // the start of the round before, delivered with its own
                // end in force. A start has fired: its report is to come
                // (`fired`, at its end), whether or not this driver armed
                // it, and the flag says so.
                None => {
                    self.state.armed[i] = true;
                    return Armed::TooLate;
                }
            };
            // The start is disarmed and nothing has fired: the end may be
            // written, and then the start.
            self.write_end(free, start.plus(width));
            self.board.write(Reg::StartCompare(c), start.0);
            self.state.last_start[i] = instant;
            self.state.armed[i] = true;
            // Read after the write: if the start is still ahead by the
            // guard, the write was in time and the compare will fire.
            let now = self.present();
            if start.since(now) >= self.guard as i32 {
                return Armed::Ok { at: instant, moved };
            }
            start = now.plus(self.lead);
            instant = self.extend(start);
            moved = true;
            round += 1;
        }
        // No round was in time. The last start may fire all the same.
        let free = match self.disarm_and_check(c) {
            Some(free) => free,
            None => {
                self.state.armed[i] = true;
                return Armed::TooLate;
            }
        };
        let now = self.present();
        let end = now.plus(self.lead).plus(width);
        self.write_end(free, end);
        self.board.write(Reg::PaceSet(c), 1);
        let forced_at = self.state.now;
        self.state.last_start[i] = forced_at;
        self.state.armed[i] = true;
        self.state.forced[i] = true;
        self.state.late_arms = self.state.late_arms.saturating_add(1);
        let timed = end.since(self.present()) >= self.guard as i32;
        if !timed {
            // The end compare may be behind the counter: end the pulse now.
            self.board.write(Reg::PaceClear(c), 1);
            self.state.forced[i] = false;
            self.state.armed[i] = false;
            self.state.untimed = self.state.untimed.saturating_add(1);
            self.state.owed[i] = 1;
        }
        Armed::Late { at: forced_at, timed }
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures((c == Chamber::A ==> report_to_come((^self).state, 1) == report_to_come((*self).state, 1)) && (c == Chamber::V ==> report_to_come((^self).state, 0) == report_to_come((*self).state, 0))))]
    #[inline(always)]
    fn disarm(&mut self, c: Chamber) -> Disarmed {
        let i = c.index();
        if self.state.forced[i] {
            return Disarmed::TooLate;
        }
        match self.disarm_and_check(c) {
            Some(_) => {
                self.state.armed[i] = false;
                Disarmed::Withdrawn
            }
            None => Disarmed::TooLate,
        }
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn refresh(&mut self, c: Chamber) {
        let i = c.index();
        if !self.state.armed[i] && !self.state.forced[i] {
            let far = self.present().minus(FAR);
            self.board.write(Reg::StartCompare(c), far.0);
        }
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures((report_to_come((*self).state, 0) ==> report_to_come((^self).state, 0) || result.fired@[0]) && (report_to_come((*self).state, 1) ==> report_to_come((^self).state, 1) || result.fired@[1])))]
    #[inline(always)]
    fn owed(&mut self) -> Fired {
        let mut out = Fired { fired: [false; 2], at: [Micros(0); 2] };
        let mut k = 0;
        #[cfg(creusot)]
        let was = creusot_std::macros::snapshot!(self.state);
        #[cfg_attr(creusot, creusot_std::macros::variant(2 - k@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(k@ <= 2))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(forall<j: creusot_std::prelude::Int> 0 <= j && j < 2 ==> (j < k@ ==> (report_to_come(*was, j) ==> report_to_come(self.state, j) || out.fired@[j])) && (j >= k@ ==> self.state.armed@[j] == was.armed@[j] && self.state.forced@[j] == was.forced@[j] && self.state.owed@[j] == was.owed@[j])))]
        while k < 2 {
            if self.state.owed[k] != 0 {
                self.state.owed[k] = 0;
                out.fired[k] = true;
                out.at[k] = self.state.last_start[k];
            }
            k += 1;
        }
        out
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures((report_to_come((*self).state, 0) ==> report_to_come((^self).state, 0) || result.fired@[0]) && (report_to_come((*self).state, 1) ==> report_to_come((^self).state, 1) || result.fired@[1])))]
    #[inline(always)]
    fn fired(&mut self) -> Fired {
        let mut out = Fired { fired: [false; 2], at: [Micros(0); 2] };
        let mut k = 0;
        #[cfg(creusot)]
        let was = creusot_std::macros::snapshot!(self.state);
        #[cfg_attr(creusot, creusot_std::macros::variant(2 - k@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(k@ <= 2))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(forall<j: creusot_std::prelude::Int> 0 <= j && j < 2 ==> (j < k@ ==> (report_to_come(*was, j) ==> report_to_come(self.state, j) || out.fired@[j])) && (j >= k@ ==> self.state.armed@[j] == was.armed@[j] && self.state.forced@[j] == was.forced@[j] && self.state.owed@[j] == was.owed@[j])))]
        while k < 2 {
            let c = if k == 0 { Chamber::A } else { Chamber::V };
            // A Pace is reported, and its start flag cleared, only when its
            // pulse has ended: until then the Chamber's compares must not
            // be written, and the set start flag is what says so.
            if self.board.read(Reg::EndEvent(c)) != 0 {
                self.board.write(Reg::EndEvent(c), 0);
                let reported = if self.state.forced[k] {
                    self.state.forced[k] = false;
                    true
                } else if self.board.read(Reg::StartEvent(c)) != 0 {
                    self.board.write(Reg::StartEvent(c), 0);
                    true
                } else {
                    // The end compare of a withdrawn Pace came past.
                    false
                };
                if reported {
                    self.state.armed[k] = false;
                    out.fired[k] = true;
                    out.at[k] = self.state.last_start[k];
                }
            }
            k += 1;
        }
        out
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn sensed(&mut self, c: Chamber) -> Option<Sensed> {
        let i = c.index();
        let mut n = self.count(c);
        let mut round = 0;
        let mut exact = false;
        #[cfg(creusot)]
        let was = creusot_std::macros::snapshot!(self.state);
        #[cfg_attr(creusot, creusot_std::macros::variant(SENSE_ROUNDS@ - round@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(round@ <= SENSE_ROUNDS@))]
        #[cfg_attr(creusot, creusot_std::macros::invariant(flags_kept(*was, self.state)))]
        while round < SENSE_ROUNDS && !exact {
            // The flag first, then the compare: the compare still in force
            // is at or behind the count and cannot fire, so the flag stays
            // clear until an edge reaches the new compare, and no edge is
            // lost between a clear and a write.
            self.board.write(Reg::CountEvent(c), 0);
            // The next edge raises the interrupt, unless it came between
            // the capture and this write: the second capture tells.
            self.board.write(Reg::CountCompare(c), n.wrapping_add(1));
            let again = self.count(c);
            exact = again == n;
            n = again;
            round += 1;
        }
        if !exact {
            self.board.write(Reg::CountEvent(c), 0);
            self.board.write(Reg::CountCompare(c), n.wrapping_add(STORM_SKIP));
        }
        // The edge's capture, a counter value just behind the present.
        let _ = self.present();
        let captured = Count(self.board.read(Reg::SenseInstant(c)));
        let at = self.extend(captured);
        let edges = n.wrapping_sub(self.state.counted[i]);
        self.state.counted[i] = n;
        if edges == 0 {
            None
        } else {
            Some(Sensed { at, edges })
        }
    }

    #[cfg_attr(creusot, creusot_std::macros::ensures(flags_kept((*self).state, (^self).state)))]
    #[inline(always)]
    fn magnet(&mut self) -> bool {
        self.board.read(Reg::Magnet) != 0
    }
}
