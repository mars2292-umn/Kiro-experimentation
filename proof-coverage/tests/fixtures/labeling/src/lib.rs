// Labeling-preservation fixture (task 22.8): one of each construct whose
// Hypotheses the Verus_Drivers must label without changing a verdict.
// Every function verifies with the pinned Verus.
use vstd::prelude::*;

verus! {

// A user macro that expands to a proof statement (an element produced by a
// macro_rules invocation).
macro_rules! check_lt {
    ($a:expr, $b:expr) => {
        proof! { assert($a < $b); }
    };
}

// A spec function.
spec fn sq(x: int) -> int {
    x * x
}

// A local lemma with ensures, called below.
proof fn lemma_sq_nonneg(x: int)
    ensures
        sq(x) >= 0,
{
    assert(x * x >= 0) by (nonlinear_arith);
}

// requires/ensures.
fn add_small(a: u32, b: u32) -> (r: u32)
    requires
        a < 1000,
        b < 1000,
    ensures
        r == a + b,
        r < 2000,
{
    a + b
}

// A loop with an invariant and a decreases clause, and a macro invocation.
fn count_up(n: u32) -> (r: u32)
    requires
        n < 100,
    ensures
        r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
        decreases n - i,
    {
        i = i + 1;
    }
    check_lt!(i, 100);
    i
}

// An assert, an assert-by and a lemma call.
proof fn uses_lemma(x: int)
    requires
        x > 2,
    ensures
        sq(x) > x,
{
    lemma_sq_nonneg(x);
    assert(x > 0);
    assert(sq(x) > x) by {
        assert(x * x > x * 1) by (nonlinear_arith)
            requires
                x > 2,
        ;
    }
}

// A bit-vector query.
fn low_bits(x: u32) -> (r: u32)
    ensures
        r <= 7,
{
    let r = x & 7;
    assert(r <= 7) by (bit_vector)
        requires
            r == x & 7,
    ;
    r
}

// A trait whose declaration carries requires and ensures, and an impl.
trait Halver {
    fn halve(&self, x: u32) -> (r: u32)
        requires
            x % 2 == 0,
        ensures
            r * 2 == x;
}

struct Exact;

impl Halver for Exact {
    fn halve(&self, x: u32) -> (r: u32) {
        x / 2
    }
}

fn use_halver(h: &Exact) -> (r: u32)
    ensures
        r == 5,
{
    h.halve(10)
}

// A closure with requires and ensures.
fn apply_closure() -> (r: u32)
    ensures
        r == 4,
{
    let f = |x: u32| -> (y: u32)
        requires
            x < 10,
        ensures
            y == x + 1,
        { x + 1 };
    f(3)
}

} // verus!
