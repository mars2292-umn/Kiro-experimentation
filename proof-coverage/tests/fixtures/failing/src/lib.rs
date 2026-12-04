// The failing fixture of the verus-cov integration tests (task 25.3): a
// crate that does not verify with the pinned Verus. Two goals fail, in two
// functions; a third function verifies. See README.md.
//
// The integration test finds each failing goal by the marker comment at the
// end of its line (`// FAILS`); keep each marker on the line of its goal.

use vstd::prelude::*;

verus! {

/// Verifies: not a Failed_Obligation.
pub fn double(x: u32) -> (r: u32)
    requires
        x < 1000,
    ensures
        r == 2 * x,
{
    x + x
}

/// The postcondition does not hold for x == 0.
pub fn decrement(x: u32) -> (r: u32)
    ensures
        r < x,  // FAILS
{
    if x > 0 { x - 1 } else { 0 }
}

/// The assert does not follow from the requires clause.
pub fn check_bound(x: u32)
    requires
        x < 100,
{
    assert(x < 50);  // FAILS
}

} // verus!
