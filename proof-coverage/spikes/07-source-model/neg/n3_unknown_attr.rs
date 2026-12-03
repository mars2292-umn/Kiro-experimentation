#![allow(unused)]
use vstd::prelude::*;

verus! {
// N3 an attribute Verus does not know
#[verifier::no_such_attribute]
pub fn f() {}
} // verus!
fn main() {}
