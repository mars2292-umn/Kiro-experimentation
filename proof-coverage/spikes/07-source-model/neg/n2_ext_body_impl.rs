#![allow(unused)]
use vstd::prelude::*;

verus! {
pub struct S { pub x: u8 }
// N2 external_body on an inherent impl block
#[verifier::external_body]
impl S {
    pub fn f(&self) -> (r: u8) ensures r == 1 { 2 }
}
} // verus!
fn main() {}
