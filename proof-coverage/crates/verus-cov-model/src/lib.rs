//! The Verus_Cov data model, shared by every other crate.
//!
//! This crate depends only on `serde` and `serde_json`, so that the patched
//! Verus build can depend on it for the sidecar format (task 22.6).

pub mod analysis;
pub mod check;
pub mod defaults;
pub mod diagnostic;
pub mod external;
pub mod ids;
pub mod obligation;
pub mod replace;
pub mod report;
pub mod sidecar;
pub mod source;
pub mod span;
pub mod status;
