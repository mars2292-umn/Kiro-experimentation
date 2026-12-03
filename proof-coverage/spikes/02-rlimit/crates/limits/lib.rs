// Spike 2 crate `limits`: where Verus puts the resource limit. One function
// per attribute form; `looped` has a loop (two queries) and a nonlinear
// assertion (a spun-off query in its own Z3 process).
use vstd::prelude::*;

verus! {

pub fn plain(x: u32) -> (r: u32)
    requires x < 10,
    ensures r == x + 1,
{
    x + 1
}

#[verifier::rlimit(2)]
pub fn looped(n: u32) -> (r: u64)
    requires n <= 100,
    ensures r <= 100 * 100,
{
    let mut i: u32 = 0;
    let mut s: u64 = 0;
    while i < n
        invariant i <= n, n <= 100, s <= i * 100,
        decreases n - i,
    {
        i = i + 1;
        s = s + i as u64;
    }
    assert((n as int) * (n as int) <= 100 * 100) by (nonlinear_arith) requires n <= 100 {}
    s
}

// Same body as `looped`; its limit (0.0042 x 3,000,000 = 12,600) is above the
// cost of each of its queries but below their sum.
#[verifier::rlimit(0.0042)]
pub fn looped_split(n: u32) -> (r: u64)
    requires n <= 100,
    ensures r <= 100 * 100,
{
    let mut i: u32 = 0;
    let mut s: u64 = 0;
    while i < n
        invariant i <= n, n <= 100, s <= i * 100,
        decreases n - i,
    {
        i = i + 1;
        s = s + i as u64;
    }
    assert((n as int) * (n as int) <= 100 * 100) by (nonlinear_arith) requires n <= 100 {}
    s
}

#[verifier::rlimit(infinity)]
pub fn unlimited(x: u32) -> (r: u32)
    requires x < 10,
    ensures r == x * 2,
{
    x * 2
}

#[verifier::rlimit(0.0001)]
pub fn tiny(x: u32) -> (r: u32)
    requires x < 10,
    ensures r == x,
{
    x
}

#[verifier::rlimit(3)]
pub open spec fn tri(n: nat) -> nat
    decreases n,
{
    if n == 0 { 0 } else { n + tri((n - 1) as nat) }
}

} // verus!
