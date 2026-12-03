// Spike 3 crate "unknown": a query that does NOT verify; Z3 exhausts the
// default rlimit (30,000,000) and returns unknown. Used only to check that the
// unknown / resource-limit outcome and its rlimit-count are reproducible.
use vstd::prelude::*;

verus! {

pub proof fn nl_mod(x: int, m: int)
    requires 0 < m, 0 <= x,
    ensures (x * x) % m == ((x % m) * (x % m)) % m,
{
    assert((x * x) % m == ((x % m) * (x % m)) % m) by(nonlinear_arith)
        requires 0 < m, 0 <= x;
}

} // verus!
