//! Integration tests of the Z3 session against a real Z3 (task 21.3;
//! Requirements 7.3, 8.8, 9.2, 19.1).
//!
//! The Z3 is the one named by `VERUS_Z3_PATH`: the pinned Z3 4.16.0 when
//! `.tools/env.sh` is sourced. Every test prints a reason and returns when
//! the variable is unset or names no file, so `cargo test` passes without
//! Z3. The queries are small and handwritten; a Verus-produced labeled query
//! is not used, because the captured one in `spikes/01-hypothesis-labeling`
//! relies on a module prelude that the capture does not contain.
//!
//! Folds in the smoke tests of tasks 21.1 and 21.2.

/// The solver under test is the Z3 executable.
const FORK_MODE: bool = false;

include!("real_z3/body.rs");
