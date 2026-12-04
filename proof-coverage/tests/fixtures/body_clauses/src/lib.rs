// The body_clauses fixture of the verus-cov integration tests: requires
// clauses inside a function body, of assert-by proofs that Verus checks in a
// query of their own and of a closure. Each is a Source_Element of its own,
// and the hypotheses of those queries are attributed to it. See README.md.
//
// The integration test finds each clause by the marker comment at the end of
// its line; keep each marker on the line of its clause.

use vstd::prelude::*;

verus! {

/// The nonlinear query of the assert proves its goal from the first of its
/// requires clauses; the second is not needed.
pub proof fn nl_bound(v: u32, w: u32)
    requires
        v < 10,
        w < 5,
    ensures
        v * v < 100,
{
    assert(v * v < 100) by (nonlinear_arith)  // NL_ASSERT
        requires
            v < 10,  // NL_NEEDED
            w < 5,  // NL_DEAD
    ;
}

/// The bit-vector query of the assert proves its goal from its requires
/// clause.
pub proof fn bv_mask(x: u32)
    requires
        x < 16,
    ensures
        x & 15 == x,
{
    assert(x & 15 == x) by (bit_vector)  // BV_ASSERT
        requires
            x < 16,  // BV_NEEDED
    ;
}

/// A whole proof function checked as a bit-vector query: its first requires
/// clause is the query's needed hypothesis, its second is not needed.
pub proof fn bv_lemma(x: u32, y: u32)
    by (bit_vector)
    requires
        x < 16,  // BV_FN_NEEDED
        y < 4,  // BV_FN_DEAD
    ensures
        x & 15 == x,
{
}

/// The overflow check of `x + 1` in the closure body needs the closure's
/// requires clause.
pub fn closure_inc(a: u8) -> (r: u8)
    requires
        a < 100,
{
    let f = |x: u8| -> (y: u8)
        requires
            x < 100,  // CLOSURE_NEEDED
        ensures
            y == x + 1,
        { x + 1 };
    f(a)
}

} // verus!
