//! The CLI as a library, so argument handling, exit statuses and the pipeline
//! can be tested without a process. `main.rs` is a thin wrapper.

pub mod args;
pub mod cargo;
pub mod exit;
pub mod pipeline;
pub mod tools;
pub mod workspace;
