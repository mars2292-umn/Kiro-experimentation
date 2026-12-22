//! pm-core: the therapy logic of the PACEMAKER experiment
//! (`docs/pacemaker/design.md`, decision PD-05).
//!
//! This crate is the only one with therapy knowledge. It has no rsk
//! dependency and no hardware access, so the same code runs in the
//! Therapy_Partition, in the DCM_Stub, and in host tests.
//!
//! Task 6.1 (`docs/pacemaker/tasks.md`) defines the types:
//!
//! - [`Micros`]: an instant of the therapy, 64 bits of microseconds that
//!   do not wrap, compared as numbers (`time.rs`; 32 bits compared by
//!   signed difference until the investigation of 2026-11-24);
//! - [`Chamber`], [`Mode`]: a Mode is its four properties, not a name;
//! - [`Params`]: Table 19-1 with every interval already in microseconds;
//! - [`State`]: everything the step function carries from one event to the
//!   next. Its all-zero value is the Power-On Reset State (PM30.4);
//! - [`Event`], [`Arming`]: what the step function is given and returns.
//!
//! Tasks 6.2 and 6.3 added [`validate`] and [`step`] for the single-chamber
//! Modes of stage E1 (Off, AOO, VOO, AAI, VVI); the later stages added the
//! dual-chamber, triggered and rate-adaptive Modes (`mode.rs`,
//! `Mode::PROGRAMMABLE`).
#![no_std]
// The contracts stacked on `step` nest one attribute expansion each; the
// default limit of 128 was reached on 2026-11-29, and 256 later the same day. The App_Prover's build only.
#![cfg_attr(creusot, recursion_limit = "1024")]
#![forbid(unsafe_code)]

// The App_Prover's library, when this source is compiled under it.
#[cfg(feature = "creusot")]
extern crate creusot_std;

mod event;
pub mod frame;
pub mod wire;
pub mod record;
pub mod threshold;
mod mode;
mod params;
pub mod rate;
mod state;
mod step;
mod time;
mod validate;

pub use event::{Arming, Battery, Command, Event, Marker, Markers, Pace};
pub use mode::{Chamber, Chambers, Mode, Response};
pub use params::{interval_of_ppm, ActivityThreshold, Params};
pub use state::{Atr, AtrPhase, ChamberState, Pending, State, Therapy};
// For the contracts of the Therapy_Partition (2026-11-30): the set in force
// in a state, as the App_Prover reads it.
#[cfg(creusot)]
pub use state::{params_of, same_set};
// For the Therapy_Partition's "pacing goes on" (2026-12-11).
#[cfg(creusot)]
pub use step::{armed_after, armed_or_live, cmd_single, lemma_named_single, lemma_params_single, lemma_por, lemma_programmable_single, pair_inv, sets_single, single_m};
pub use step::{accounted, escape_modifiers, rearmed, step, step_armed};
pub use time::Micros;
pub use validate::{delivered_in_e1, delivered_in_e2, validate, validate_temporary, word, NOMINAL_WORDS, WORDS};
