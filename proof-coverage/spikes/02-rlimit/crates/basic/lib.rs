// Spike 2 crate `basic`: small functions with arithmetic, branches and short
// loops. Most queries here are cheap; they exercise near-zero Baseline_Costs.
use vstd::prelude::*;

verus! {

pub fn add1(x: u32) -> (r: u32)
    requires x < 100,
    ensures r == x + 1,
{
    x + 1
}

pub fn add2(x: u32) -> (r: u32)
    requires x < 100,
    ensures r == x + 2,
{
    let y = add1(x);
    assert(y < 200);
    y + 1
}

pub fn max3(a: u64, b: u64, c: u64) -> (r: u64)
    ensures r >= a && r >= b && r >= c, r == a || r == b || r == c,
{
    let mut m = a;
    if b > m { m = b; }
    if c > m { m = c; }
    m
}

pub fn clamp(x: i32, lo: i32, hi: i32) -> (r: i32)
    requires lo <= hi,
    ensures lo <= r <= hi, (lo <= x <= hi) ==> r == x,
{
    if x < lo { lo } else if x > hi { hi } else { x }
}

pub fn sum_to(n: u32) -> (r: u64)
    requires n <= 1000,
    ensures r <= 1000 * 1000,
{
    let mut i: u32 = 0;
    let mut s: u64 = 0;
    while i < n
        invariant i <= n, n <= 1000, s <= i * 1000,
        decreases n - i,
    {
        i = i + 1;
        s = s + i as u64;
    }
    s
}

pub enum Shape { Square(u32), Rect(u32, u32) }

pub open spec fn area_spec(s: Shape) -> int {
    match s { Shape::Square(a) => a * a, Shape::Rect(a, b) => a * b }
}

pub fn area(s: Shape) -> (r: u64)
    requires match s { Shape::Square(a) => a < 1000, Shape::Rect(a, b) => a < 1000 && b < 1000 },
    ensures r == area_spec(s),
{
    match s {
        Shape::Square(a) => {
            assert((a as int) * (a as int) < 1000 * 1000) by (nonlinear_arith) requires a < 1000 {}
            (a as u64) * (a as u64)
        }
        Shape::Rect(a, b) => {
            assert((a as int) * (b as int) < 1000 * 1000) by (nonlinear_arith) requires a < 1000, b < 1000 {}
            (a as u64) * (b as u64)
        }
    }
}

pub struct Counter { pub value: u32, pub limit: u32 }

impl Counter {
    pub open spec fn wf(&self) -> bool { self.value <= self.limit }

    pub fn incr(&mut self)
        requires old(self).wf(), old(self).value < old(self).limit,
        ensures final(self).wf(), final(self).value == old(self).value + 1, final(self).limit == old(self).limit,
    {
        self.value = self.value + 1;
    }

    pub fn reset(&mut self)
        ensures final(self).wf(), final(self).value == 0, final(self).limit == old(self).limit,
    {
        self.value = 0;
    }
}

pub fn abs_diff(a: u32, b: u32) -> (r: u32)
    ensures (a >= b ==> r == a - b), (a < b ==> r == b - a),
{
    if a >= b { a - b } else { b - a }
}

pub fn gcd_step(a: u32, b: u32) -> (r: (u32, u32))
    requires b > 0,
    ensures r.0 == b, r.1 == a % b, r.1 < b,
{
    (b, a % b)
}

pub open spec fn fib(n: nat) -> nat
    decreases n,
{
    if n < 2 { n } else { fib((n - 1) as nat) + fib((n - 2) as nat) }
}

pub proof fn lemma_fib_mono(i: nat, j: nat)
    requires i <= j,
    ensures fib(i) <= fib(j),
    decreases j - i,
{
    if i < j {
        lemma_fib_mono(i, (j - 1) as nat);
        if j >= 2 {
            assert(fib(j) == fib((j - 1) as nat) + fib((j - 2) as nat));
        }
    }
}

} // verus!
