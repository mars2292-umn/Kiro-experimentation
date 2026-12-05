// The spec_fn_bodies fixture of the verus-cov integration tests: a spec
// function's body is Prelude (Requirement 5.10), never under a Label, but
// the statements that make it available, `reveal` and `reveal_with_fuel`,
// are Source_Elements like any other. See README.md.
//
// The integration test finds each statement by the marker comment at the
// end of its line; keep each marker on the line of its statement.

use vstd::prelude::*;

verus! {

/// Recursive: Verus unfolds it once unless given more fuel.
pub open spec fn tri(n: nat) -> nat
    decreases n,
{
    if n == 0 {
        0
    } else {
        n + tri((n - 1) as nat)
    }
}

/// Opaque: its body is in no query until a `reveal`.
#[verifier::opaque]
pub open spec fn big(x: int) -> bool {
    x > 3
}

/// Three unfoldings of `tri`: the fuel is needed.
pub proof fn tri_two()
    ensures
        tri(2) == 3,
{
    reveal_with_fuel(tri, 3);  // FUEL
}

/// The body of `big`: the reveal is needed.
pub proof fn five_is_big()
    ensures
        big(5),
{
    reveal(big);  // REVEAL
}

/// The requires clause gives the goal: the reveal is not needed.
pub proof fn big_stays_big(x: int)
    requires
        big(x),
    ensures
        big(x),
{
    reveal(big);  // SPARE
}

} // verus!
