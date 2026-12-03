// Spike 1 reproducer: one of each construct the labeling hook must handle.
use vstd::prelude::*;

// A user macro defined outside verus! that expands to an exec statement.
macro_rules! bump {
    ($v:ident) => {
        $v = $v + 1;
    };
}

verus! {

// A user macro defined inside verus! that expands to an assume (a trusted assumption).
macro_rules! trust_me {
    ($e:expr) => {
        proof! { assume($e); }
    };
}

// A user macro defined inside verus! that expands to a proof statement.
macro_rules! check_gt {
    ($a:expr, $b:expr) => {
        proof! { assert($a > $b); }
    };
}

#[verifier::opaque]
spec fn double(x: int) -> int {
    2 * x
}

proof fn lemma_double_gt(x: int)
    requires
        x > 0,
    ensures
        double(x) > x,
        double(x) >= 2,
{
    reveal(double);
}

// assert + lemma call
proof fn uses_lemma(x: int)
    requires
        x > 3,
    ensures
        double(x) > 3,
{
    lemma_double_gt(x);
    assert(double(x) > x);
}

// multi-conjunct requires clause + loop invariant + macro-generated exec statement
fn count_to(n: u32) -> (r: u32)
    requires
        n < 1000 && n > 0,
        n != 7,
    ensures
        r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
            n < 1000,
        decreases n - i,
    {
        bump!(i);
    }
    i
}

// if, early return, block, match tail expression, a macro-generated proof statement,
// and a statement nothing needs
fn early(a: u32, b: u32) -> (r: u32)
    requires
        a < 100,
        b < 100,
    ensures
        r >= a,
{
    if a > b {
        return a;
    }
    let c = a + b;
    check_gt!(c + 1, c);
    let unused = b;
    let d = {
        let t = c;
        t
    };
    check_gt!(d + 2, d);
    match d {
        0 => 0,
        _ => d,
    }
}

// a trusted assumption hidden in a macro expansion
fn trusted_via_macro(x: u32) -> (r: u32)
    ensures
        r > x,
{
    trust_me!(x < 100);
    x + 1
}

// a user assume(false): it must carry its element's label like any other assumption
proof fn assumes_false(x: int)
    ensures
        x > x + 1,
{
    assume(false);
}

} // verus!
