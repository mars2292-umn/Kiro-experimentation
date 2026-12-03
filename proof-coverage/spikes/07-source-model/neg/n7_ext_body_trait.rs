#![allow(unused)]
use vstd::prelude::*;

verus! {
// N7 external_body on a trait declaration
#[verifier::external_body]
pub trait T { fn g(&self) -> (r: u8) ensures r == 1; }
} // verus!
fn main() {}
