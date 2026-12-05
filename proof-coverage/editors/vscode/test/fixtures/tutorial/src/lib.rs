// The example crate of the verus-cov tutorial (README.md). It verifies, and
// each function shows one kind of finding; the README walks through them.

use vstd::prelude::*;

verus! {

pub proof fn lemma_square_bound(v: u32)
    by (nonlinear_arith)
    requires
        v < 10,
    ensures
        v * v < 100,
{
}

pub fn square(v: u32) -> (r: u32)
    requires
        v < 10,
    ensures
        r < 100,
{
    proof {
        lemma_square_bound(v);
    }
    assert(v < 20);
    v * v
}

pub fn clamp(x: u32, hi: u32) -> (r: u32)
    requires
        hi > 0,
    ensures
        r <= hi,
{
    if x > hi {
        hi
    } else {
        x
    }
}

pub fn count_up(n: u32) -> (r: u32)
    ensures
        r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
            i >= 0,
        decreases n - i,
    {
        i = i + 1;
    }
    i
}

pub fn next(x: u32) -> (r: u32)
    requires
        x < 5,
    ensures
        x < 10,
{
    x + 1
}

pub fn impossible(x: u32)
    requires
        x > 5,
        x < 3,
    ensures
        false,
{
}

pub fn increment_unchecked(x: u32) -> (r: u32)
    ensures
        r > x,
{
    assume(x < 100);
    x + 1
}

#[verifier::external_body]
pub fn read_sensor() -> (r: u32)
    ensures
        r < 1000,
{
    42
}

pub fn log_value(x: u32) {
    let _y = x;
}

} // verus!
