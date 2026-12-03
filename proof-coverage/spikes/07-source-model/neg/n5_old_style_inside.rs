#![allow(unused)]
use vstd::prelude::*;

verus! {
// N5 old-style #[verifier(external_body)] inside verus!
#[verifier(external_body)]
pub fn f() -> (r: u8) ensures r == 1 { 2 }
} // verus!
fn main() {}
