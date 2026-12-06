//! Integration tests of the `verus-cov` binary on the Verus fixture crates in
//! `proof-coverage/tests/fixtures/` (task 25).
//!
//! Cargo builds this directory as one test target, `integration`, from this
//! entry file; each test module is a `mod` below and uses [`harness`].
//!
//! The tests run only when `VERUS_COV_INTEGRATION=1` and a patched Verus
//! build and a Z3 are found (see [`harness::tools`]); otherwise each test
//! prints why it skipped and passes. With the tools of this folder:
//!
//! ```text
//! . .tools/env.sh
//! VERUS_COV_INTEGRATION=1 cargo test -p verus-cov-cli --test integration
//! ```

mod assume_admit;
mod body_clauses;
mod body_independent;
mod cargo_wrapper;
mod dead_assert;
mod determinism;
mod external_body;
mod failing;
mod harness;
mod inherited_requires;
mod macro_spans;
mod replaceable;
mod review_regressions;
mod smoke;
mod source_immutability;
mod spec_fn_bodies;
mod unsat_preconditions;
mod unsupported_config;
