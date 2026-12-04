// The unsat_preconditions fixture of the verus-cov integration tests (task
// 25.8): a crate that verifies with the pinned Verus and has one function
// whose requires clauses contradict each other. See README.md. The
// integration test finds lines by the `// @` markers.

use vstd::prelude::*;

verus! {

/// Contradictory requires clauses: every assertion of the body verifies
/// vacuously. It has no ensures clause, so its only Proof_Obligation is the
/// assertion.
pub fn contradictory(x: u32) -> (r: u32)
    requires
        x > 10, // @contradictory-req-low
        x < 5, // @contradictory-req-high
{
    assert(x == 7); // @contradictory-assert
    x
}

/// Control: satisfiable requires clauses, used by the body.
pub fn consistent(x: u32) -> (r: u32)
    requires
        x < 5, // @consistent-req
    ensures
        r == x + 1,
{
    x + 1
}

/// Control: no requires clause, so no Precondition_Check.
pub fn unconstrained(x: u32) -> (r: u32)
    ensures
        r <= x,
{
    x / 2
}

} // verus!
