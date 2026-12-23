//! The board of this crate's unit tests (audit of 2026-12-22, findings H1
//! and H2): a model of what the nRF52840-DK keeps outside the Partition's
//! memory, so that a test can restart the Partition, or stop every Job,
//! and let the hardware go on. It holds the therapy timer with its start
//! and end compares and their event flags, the channels from the compares
//! to the pace pins, and the pins. The timer advances one microsecond with
//! every register access, as the model of `pm-hw`'s tests does, and by
//! [`Hard::tick`] between Jobs.
//!
//! The crate is `no_std` in its tests too (R6.1), so the hardware has no
//! place of its own: it is a field of the board layer's words, [`Hard`],
//! and a test that restarts the Partition carries it over to the zeroed
//! Resource (`restart_tests::restart`), which is what the restart leaves.
//! For the same reason it is, like every word of a Partition static, all
//! zero at a reset and without a padding byte (the declaration reads the
//! Resource's bytes at build time): a channel is on and the timer counts
//! where its flag here is false.
//!
//! Not modelled: the sense inputs and their counters (no test here senses),
//! the pins' copies (they move with the pins) and the magnet.

use pm_hw::{Count, HwFault, Outputs, Reg};

/// The edges of the pins a run can record.
pub const EDGES: usize = 256;

/// One edge of a pin: the Kernel's instant, the Chamber's index, and
/// whether the pin rose (1) or fell (0).
#[derive(Clone, Copy)]
pub struct Edge {
    pub at: u64,
    pub chamber: u32,
    pub rose: u32,
}

/// What outlives a restart of the Partition.
#[derive(Clone, Copy)]
pub struct Hard {
    /// The Kernel's time base, µs.
    pub k: u64,
    /// The therapy timer has been started, at the Kernel's instant
    /// `started_at` (its counter is 0 then), and counts unless stopped.
    pub started: bool,
    pub started_at: u64,
    pub stopped: bool,
    /// The compares: 0 after a reset.
    pub start_cc: [u32; 2],
    pub end_cc: [u32; 2],
    pub start_ev: [bool; 2],
    pub end_ev: [bool; 2],
    /// The channel from the Chamber's start compare to its pin's set is
    /// disabled (the Kernel's boot enables the declared channels).
    pub start_off: [bool; 2],
    /// The channel from its end compare to the pin's clear is disabled.
    pub end_off: [bool; 2],
    pub pin: [bool; 2],
    /// Always zero (no padding byte).
    pub reserved: [u8; 4],
    /// Every edge of a pin, in order; `edge_count` of them.
    pub edges: [Edge; EDGES],
    pub edge_count: usize,
}

impl Hard {
    /// The board after a reset, with the declared channels enabled by the
    /// Kernel's boot.
    pub const fn reset() -> Hard {
        Hard {
            k: 0,
            started: false,
            started_at: 0,
            stopped: false,
            start_cc: [0; 2],
            end_cc: [0; 2],
            start_ev: [false; 2],
            end_ev: [false; 2],
            start_off: [false; 2],
            end_off: [false; 2],
            pin: [false; 2],
            reserved: [0; 4],
            edges: [Edge { at: 0, chamber: 0, rose: 0 }; EDGES],
            edge_count: 0,
        }
    }

    /// The timer counts.
    pub fn running(&self) -> bool {
        self.started && !self.stopped
    }

    pub fn counter(&self) -> u32 {
        if self.started {
            (self.k - self.started_at) as u32
        } else {
            0
        }
    }

    /// The pin of Chamber `i` to a level, its edge recorded.
    pub fn set(&mut self, i: usize, high: bool) {
        if self.pin[i] != high {
            assert!(self.edge_count < EDGES, "the model's record of edges is full");
            self.edges[self.edge_count] = Edge { at: self.k, chamber: i as u32, rose: high as u32 };
            self.edge_count += 1;
        }
        self.pin[i] = high;
    }

    /// One microsecond passes.
    pub fn tick(&mut self) {
        self.k += 1;
        if !self.running() {
            return;
        }
        let c = self.counter();
        for i in 0..2 {
            if self.start_cc[i] == c {
                self.start_ev[i] = true;
                if !self.start_off[i] {
                    self.set(i, true);
                }
            }
            if self.end_cc[i] == c {
                self.end_ev[i] = true;
                if !self.end_off[i] {
                    self.set(i, false);
                }
            }
        }
    }

    /// Time passes up to the next compare of a running timer, which is
    /// then taken (a whole round of the counter at most); with the timer
    /// stopped, a round of the counter passes.
    pub fn to_next_compare(&mut self) {
        if !self.running() {
            self.k += 1u64 << 32;
            return;
        }
        let c = self.counter();
        let mut next = 1u64 << 32;
        for i in 0..2 {
            for x in [self.start_cc[i], self.end_cc[i]] {
                let d = x.wrapping_sub(c);
                let d = if d == 0 { 1u64 << 32 } else { d as u64 };
                if d < next {
                    next = d;
                }
            }
        }
        self.k += next - 1;
        self.tick();
    }

    /// The rises of Chamber `i`'s pin so far.
    pub fn rises(&self, i: usize) -> impl Iterator<Item = u64> + '_ {
        self.edges[..self.edge_count].iter().filter(move |e| e.chamber as usize == i && e.rose == 1).map(|e| e.at)
    }

    /// The falls of Chamber `i`'s pin so far.
    pub fn falls(&self, i: usize) -> impl Iterator<Item = u64> + '_ {
        self.edges[..self.edge_count].iter().filter(move |e| e.chamber as usize == i && e.rose == 0).map(|e| e.at)
    }

    /// The ended pulses of Chamber `i`: each rise with the fall after it.
    pub fn pulses(&self, i: usize) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.rises(i).zip(self.falls(i))
    }
}

/// The board layer's own words: the offset from the Kernel's time base to
/// the therapy timer, as on the nRF52840-DK, all zero before Init; and, in
/// this model only, the hardware.
#[derive(Clone, Copy)]
pub struct Words {
    pub offset: u32,
    pub reserved: u32,
    pub hard: Hard,
}

impl Words {
    pub const fn new() -> Words {
        Words { offset: 0, reserved: 0, hard: Hard::reset() }
    }
}

pub struct Board<'a> {
    pub words: &'a mut Words,
}

impl Board<'_> {
    /// The QEMU board's script of Senses: none here.
    pub fn play(&mut self) -> u32 {
        0
    }
}

impl pm_hw::Board for Board<'_> {
    fn configure(&mut self) -> Result<(), HwFault> {
        let h = &mut self.words.hard;
        // Starting a timer that runs changes nothing.
        if !h.started {
            h.started = true;
            h.started_at = h.k;
        }
        self.words.offset = h.counter().wrapping_sub(h.k as u32);
        Ok(())
    }

    fn read(&mut self, reg: Reg) -> u32 {
        let h = &mut self.words.hard;
        h.tick();
        match reg {
            Reg::StartCompare(c) => h.start_cc[c.index()],
            Reg::EndCompare(c) => h.end_cc[c.index()],
            Reg::StartEvent(c) => h.start_ev[c.index()] as u32,
            Reg::EndEvent(c) => h.end_ev[c.index()] as u32,
            _ => 0,
        }
    }

    fn write(&mut self, reg: Reg, value: u32) {
        let h = &mut self.words.hard;
        h.tick();
        match reg {
            Reg::StartCompare(c) => h.start_cc[c.index()] = value,
            Reg::EndCompare(c) => h.end_cc[c.index()] = value,
            Reg::StartEvent(c) => h.start_ev[c.index()] = value != 0,
            Reg::EndEvent(c) => h.end_ev[c.index()] = value != 0,
            Reg::PaceSet(c) => h.set(c.index(), true),
            Reg::PaceClear(c) => h.set(c.index(), false),
            _ => {}
        }
    }

    fn now(&mut self) -> Count {
        Count((self.words.hard.k as u32).wrapping_add(self.words.offset))
    }
}

/// The model's pace outputs as the safe state reaches them: the steps of
/// `pm_hw::make_safe` on the model's channels, pins and timer.
pub struct Safe<'a>(pub &'a mut Hard);

impl Outputs for Safe<'_> {
    fn starts_off(&mut self) {
        self.0.start_off = [true; 2];
    }

    fn wait(&mut self, micros: u32) {
        let mut n = 0;
        while n < micros {
            self.0.tick();
            n += 1;
        }
    }

    fn pins_low(&mut self) {
        self.0.set(0, false);
        self.0.set(1, false);
    }

    fn timer_off(&mut self) {
        self.0.start_off = [true; 2];
        self.0.end_off = [true; 2];
        self.0.stopped = true;
    }
}
