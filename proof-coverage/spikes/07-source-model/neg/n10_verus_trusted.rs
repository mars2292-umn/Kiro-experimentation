#![allow(unused)]
use vstd::prelude::*;

// N10 a crate-level verifier attribute and #[verus::trusted]
verus! {
#[verus::trusted]
pub fn trusted_fn() -> (r: u8) ensures r == 1 { 1 }
} // verus!
fn main() {}
