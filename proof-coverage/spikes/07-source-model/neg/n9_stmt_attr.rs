#![allow(unused)]
use vstd::prelude::*;

verus! {
// N9 a verus! attribute in statement position: proof_note on assert
pub fn f(x: u8) {
    #[verifier::proof_note("note")]
    assert(x <= 255);
    #[verifier::no_such_stmt_attr]
    assert(true);
}
} // verus!
fn main() {}
