// The dead_assert fixture of the verus-cov integration tests (task 25.2): a
// crate that verifies with the pinned Verus, with one proof statement the
// proofs need and one assert they do not. See README.md.
//
// The integration test finds each element by the marker comment at the end
// of its line (`// NEEDED`, `// DEAD`); keep each marker on the line of its
// statement.

use vstd::prelude::*;

verus! {

/// A bound Z3's linear arithmetic cannot derive on its own: it is proven
/// with nonlinear arithmetic, in a query of its own.
pub proof fn lemma_square_bound(v: u32)
    requires
        v < 10,
    ensures
        v * v < 100,
{
    assert(v * v < 100) by (nonlinear_arith)
        requires
            v < 10,
    ;
}

/// The lemma call is needed: without it neither the overflow check of
/// `v * v` nor the postcondition is provable. The assert is not: every goal
/// after it follows from the requires clause alone.
pub fn square(v: u32) -> (r: u32)
    requires
        v < 10,
    ensures
        r < 100,
{
    proof {
        lemma_square_bound(v);  // NEEDED
    }
    assert(v < 20);  // DEAD
    v * v
}

} // verus!
