//! The Verus_Driver: runs Verus and yields the verification result and, on
//! success, the per-obligation queries and the source model.

pub mod fallback;
pub mod obligations;
pub mod pinned;
pub mod preflight;
pub mod primary;
pub mod runner;
pub mod source_model;
pub mod unsupported_args;
