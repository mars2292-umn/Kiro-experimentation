#![allow(unused)]
use vstd::prelude::*;

// N8 external on a whole trait impl outside verus!; external_body on a verus!-wrapped impl item
pub trait T { fn g(&self) -> u8; }
pub struct S { pub x: u8 }
#[verifier::external]
impl T for S { fn g(&self) -> u8 { 1 } }
verus! {
pub struct U { pub x: u8 }
impl U {
    #[verifier::external_body]
    pub fn h(&self) -> (r: u8) ensures r == 1 { 2 }
}
} // verus!
fn main() {}
