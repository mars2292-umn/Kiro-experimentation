#![allow(unused)]
use vstd::prelude::*;

verus! {
pub trait T { fn g(&self) -> u8; }
pub struct S { pub x: u8 }
impl T for S {
    // N6 external on one item of a trait impl
    #[verifier::external]
    fn g(&self) -> u8 { 1 }
}
} // verus!
fn main() {}
