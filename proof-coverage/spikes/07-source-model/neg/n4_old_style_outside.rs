#![allow(unused)]
use vstd::prelude::*;

// N4 old-style #[verifier(external_body)] outside verus!
#[verifier(external_body)]
pub fn f() -> u8 { 2 }
fn main() {}
