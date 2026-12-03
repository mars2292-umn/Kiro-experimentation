// Spike 4 usage-error variant: a borrow-check (lifetime) error in exec code
// next to a function that fails verification.
use vstd::prelude::*;

verus! {

fn borrow_error(v: Vec<u8>) -> usize {
    let w = v;
    v.len()
}

fn would_fail(x: u8) {
    assert(x > 0);
}

} // verus!
