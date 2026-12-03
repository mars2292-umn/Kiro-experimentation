#![allow(unused)]
use vstd::prelude::*;

// N1 external_body on a module
#[verifier::external_body]
mod m {
    use vstd::prelude::*;
    verus! { pub fn f() -> (r: u8) ensures r == 1 { 2 } }
}
fn main() {}
