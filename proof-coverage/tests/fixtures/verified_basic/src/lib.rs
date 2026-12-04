// The verified_basic fixture of the verus-cov integration tests (task 25.1):
// a small crate that verifies with the pinned Verus. See README.md.

use vstd::prelude::*;

verus! {

/// The sum of 0, 1, ..., n - 1.
pub open spec fn triangle(n: nat) -> nat
    decreases n,
{
    if n == 0 { 0 } else { ((n - 1) + triangle((n - 1) as nat)) as nat }
}

/// A lemma with a precondition and a postcondition, proven by induction.
pub proof fn lemma_triangle_monotonic(i: nat, j: nat)
    requires
        i <= j,
    ensures
        triangle(i) <= triangle(j),
    decreases j,
{
    if i < j {
        lemma_triangle_monotonic(i, (j - 1) as nat);
    }
}

/// requires and ensures on an exec function.
pub fn add_small(x: u32, y: u32) -> (r: u32)
    requires
        x < 1000,
        y < 1000,
    ensures
        r == x + y,
{
    x + y
}

/// A loop with an invariant and a decreases clause.
pub fn sum_to(n: u32) -> (s: u64)
    requires
        n < 1000,
    ensures
        s == triangle(n as nat),
{
    let mut s: u64 = 0;
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
            n < 1000,
            s == triangle(i as nat),
            s <= i * 1000,
        decreases n - i,
    {
        assert(triangle((i + 1) as nat) == i + triangle(i as nat));
        s = s + i as u64;
        i = i + 1;
    }
    s
}

/// An assert and a lemma call.
pub fn bounded(n: u32) -> (s: u64)
    requires
        n < 1000,
    ensures
        s <= triangle(1000),
{
    let s = sum_to(n);
    proof {
        lemma_triangle_monotonic(n as nat, 1000);
    }
    assert(s == triangle(n as nat));
    s
}

/// Ensures clauses with no requires clause and no loop.
pub fn max_of(a: u32, b: u32) -> (m: u32)
    ensures
        m >= a,
        m >= b,
        m == a || m == b,
{
    if a >= b { a } else { b }
}

} // verus!
