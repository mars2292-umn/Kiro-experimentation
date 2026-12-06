// The replaceable fixture of the verus-cov integration tests (Requirement
// 28): a crate that verifies with the pinned Verus, with a requires clause
// that another can replace and one that nothing can. See README.md.
//
// The integration test finds each element by the marker comment at the end
// of its line; keep each marker on the line of its clause.

use vstd::prelude::*;

verus! {

/// Either requires clause proves the ensures clause.
pub proof fn two_ways(x: int)
    requires
        x > 5, // EITHER
        x > 3, // EITHER
    ensures
        x > 2,
{
}

/// Only its one requires clause does.
pub proof fn one_way(x: int)
    requires
        x > 5, // ONLY
    ensures
        x > 2,
{
}

} // verus!
