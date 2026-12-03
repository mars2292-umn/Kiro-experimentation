// Spike 3 crate "slow": slow queries that still verify under the default rlimit
// (pigeonhole with a quantified at-most-one constraint), plus small nonlinear and
// quantifier-chain proofs.
use vstd::prelude::*;

verus! {

pub proof fn nl_bound(a: int, b: int, c: int, d: int)
    requires 0 <= a <= c, 0 <= b <= d, c < 1000, d < 1000,
    ensures a * b * a <= c * d * c,
{
    assert(a * b * a <= c * d * c) by(nonlinear_arith)
        requires 0 <= a <= c, 0 <= b <= d;
}

pub proof fn nl_cube(x: int, y: int, z: int)
    requires 0 < x < y, 0 < z,
    ensures x * x * z < y * y * z,
{
    assert(x * x * z < y * y * z) by(nonlinear_arith)
        requires 0 < x < y, 0 < z;
}

pub proof fn nl_div(x: int, y: int)
    requires 0 < y, 0 <= x,
    ensures (x / y) * y <= x < (x / y) * y + y,
{
    assert((x / y) * y <= x < (x / y) * y + y) by(nonlinear_arith)
        requires 0 < y, 0 <= x;
}

pub uninterp spec fn f(i: int) -> int;

pub proof fn chain(n: int)
    requires
        forall|i: int| #[trigger] f(i) <= f(i + 1),
        forall|i: int, j: int| #[trigger] f(i) <= #[trigger] f(j) ==> f(i) + (j - i) * 0 <= f(j),
    ensures f(0) <= f(12),
{
    assert(f(0) <= f(1));  assert(f(1) <= f(2));  assert(f(2) <= f(3));
    assert(f(3) <= f(4));  assert(f(4) <= f(5));  assert(f(5) <= f(6));
    assert(f(6) <= f(7));  assert(f(7) <= f(8));  assert(f(8) <= f(9));
    assert(f(9) <= f(10)); assert(f(10) <= f(11)); assert(f(11) <= f(12));
}

pub open spec fn pow2(n: nat) -> nat
    decreases n,
{
    if n == 0 { 1 } else { 2 * pow2((n - 1) as nat) }
}

pub proof fn pow2_mono(a: nat, b: nat)
    requires a <= b,
    ensures pow2(a) <= pow2(b),
    decreases b - a,
{
    if a < b {
        pow2_mono(a, (b - 1) as nat);
        reveal_with_fuel(pow2, 2);
    }
}

pub uninterp spec fn p(i: int, j: int) -> bool;

// pigeonhole: 11 pigeons, 10 holes (propositional search, slow and seed-sensitive)
pub proof fn php10()
    requires
        p(0, 0) || p(0, 1) || p(0, 2) || p(0, 3) || p(0, 4) || p(0, 5) || p(0, 6) || p(0, 7) || p(0, 8) || p(0, 9),
        p(1, 0) || p(1, 1) || p(1, 2) || p(1, 3) || p(1, 4) || p(1, 5) || p(1, 6) || p(1, 7) || p(1, 8) || p(1, 9),
        p(2, 0) || p(2, 1) || p(2, 2) || p(2, 3) || p(2, 4) || p(2, 5) || p(2, 6) || p(2, 7) || p(2, 8) || p(2, 9),
        p(3, 0) || p(3, 1) || p(3, 2) || p(3, 3) || p(3, 4) || p(3, 5) || p(3, 6) || p(3, 7) || p(3, 8) || p(3, 9),
        p(4, 0) || p(4, 1) || p(4, 2) || p(4, 3) || p(4, 4) || p(4, 5) || p(4, 6) || p(4, 7) || p(4, 8) || p(4, 9),
        p(5, 0) || p(5, 1) || p(5, 2) || p(5, 3) || p(5, 4) || p(5, 5) || p(5, 6) || p(5, 7) || p(5, 8) || p(5, 9),
        p(6, 0) || p(6, 1) || p(6, 2) || p(6, 3) || p(6, 4) || p(6, 5) || p(6, 6) || p(6, 7) || p(6, 8) || p(6, 9),
        p(7, 0) || p(7, 1) || p(7, 2) || p(7, 3) || p(7, 4) || p(7, 5) || p(7, 6) || p(7, 7) || p(7, 8) || p(7, 9),
        p(8, 0) || p(8, 1) || p(8, 2) || p(8, 3) || p(8, 4) || p(8, 5) || p(8, 6) || p(8, 7) || p(8, 8) || p(8, 9),
        p(9, 0) || p(9, 1) || p(9, 2) || p(9, 3) || p(9, 4) || p(9, 5) || p(9, 6) || p(9, 7) || p(9, 8) || p(9, 9),
        p(10, 0) || p(10, 1) || p(10, 2) || p(10, 3) || p(10, 4) || p(10, 5) || p(10, 6) || p(10, 7) || p(10, 8) || p(10, 9),
        forall|i: int, k: int, j: int| i != k ==> !(#[trigger] p(i, j) && #[trigger] p(k, j)),
    ensures false,
{
}

// pigeonhole: 12 pigeons, 11 holes (propositional search, slow and seed-sensitive)
pub proof fn php11()
    requires
        p(0, 0) || p(0, 1) || p(0, 2) || p(0, 3) || p(0, 4) || p(0, 5) || p(0, 6) || p(0, 7) || p(0, 8) || p(0, 9) || p(0, 10),
        p(1, 0) || p(1, 1) || p(1, 2) || p(1, 3) || p(1, 4) || p(1, 5) || p(1, 6) || p(1, 7) || p(1, 8) || p(1, 9) || p(1, 10),
        p(2, 0) || p(2, 1) || p(2, 2) || p(2, 3) || p(2, 4) || p(2, 5) || p(2, 6) || p(2, 7) || p(2, 8) || p(2, 9) || p(2, 10),
        p(3, 0) || p(3, 1) || p(3, 2) || p(3, 3) || p(3, 4) || p(3, 5) || p(3, 6) || p(3, 7) || p(3, 8) || p(3, 9) || p(3, 10),
        p(4, 0) || p(4, 1) || p(4, 2) || p(4, 3) || p(4, 4) || p(4, 5) || p(4, 6) || p(4, 7) || p(4, 8) || p(4, 9) || p(4, 10),
        p(5, 0) || p(5, 1) || p(5, 2) || p(5, 3) || p(5, 4) || p(5, 5) || p(5, 6) || p(5, 7) || p(5, 8) || p(5, 9) || p(5, 10),
        p(6, 0) || p(6, 1) || p(6, 2) || p(6, 3) || p(6, 4) || p(6, 5) || p(6, 6) || p(6, 7) || p(6, 8) || p(6, 9) || p(6, 10),
        p(7, 0) || p(7, 1) || p(7, 2) || p(7, 3) || p(7, 4) || p(7, 5) || p(7, 6) || p(7, 7) || p(7, 8) || p(7, 9) || p(7, 10),
        p(8, 0) || p(8, 1) || p(8, 2) || p(8, 3) || p(8, 4) || p(8, 5) || p(8, 6) || p(8, 7) || p(8, 8) || p(8, 9) || p(8, 10),
        p(9, 0) || p(9, 1) || p(9, 2) || p(9, 3) || p(9, 4) || p(9, 5) || p(9, 6) || p(9, 7) || p(9, 8) || p(9, 9) || p(9, 10),
        p(10, 0) || p(10, 1) || p(10, 2) || p(10, 3) || p(10, 4) || p(10, 5) || p(10, 6) || p(10, 7) || p(10, 8) || p(10, 9) || p(10, 10),
        p(11, 0) || p(11, 1) || p(11, 2) || p(11, 3) || p(11, 4) || p(11, 5) || p(11, 6) || p(11, 7) || p(11, 8) || p(11, 9) || p(11, 10),
        forall|i: int, k: int, j: int| i != k ==> !(#[trigger] p(i, j) && #[trigger] p(k, j)),
    ensures false,
{
}

} // verus!
