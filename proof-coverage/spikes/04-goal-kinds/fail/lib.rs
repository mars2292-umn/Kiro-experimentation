// Spike 4 failing variant: each f_<kind> function has one goal of that kind
// that does not verify; f_multi has several failing goals of different kinds
// in one function (one SMT query); f_rlimit exceeds its resource limit.
use vstd::prelude::*;

verus! {

fn f_ensures(x: u8) -> (r: u8)
    ensures
        r == x + 1,
{
    x
}

// one ensures clause that fails at two exits: two goals, two errors with the
// same primary span
fn f_ensures_two_exits(x: u8) -> (r: u8)
    ensures
        r > x,
{
    if x > 10 {
        return x;
    }
    x
}

proof fn f_assert(x: int) {
    assert(x > 0);
}

fn f_loop_inv_entry(n: u32) {
    let mut i: u32 = 0;
    while i < n
        invariant
            i >= 1,
        decreases n - i,
    {
        i = i + 1;
    }
}

fn f_loop_inv_preserve(n: u32) {
    let mut i: u32 = 0;
    while i < n
        invariant
            i == 0,
        decreases n - i,
    {
        i = i + 1;
    }
}

fn local_callee(x: u8)
    requires
        x < 10,
{
}

fn f_callee_local(x: u8) {
    local_callee(x);
}

fn f_callee_vstd_vec(v: &mut Vec<u8>, i: usize) {
    let _x = v.remove(i);
}

fn f_callee_vstd_unwrap(o: Option<u8>) -> u8 {
    o.unwrap()
}

proof fn f_callee_vstd_lemma(x: int, d: int) {
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, d);
}

fn f_overflow(a: u8, b: u8) -> u8 {
    a + b
}

fn f_underflow(a: u8, b: u8) -> u8 {
    a - b
}

fn f_signed_sub(a: i8, b: i8) -> i8 {
    a - b
}

fn f_mul(a: u8, b: u8) -> u8 {
    a * b
}

fn f_div0(a: u8, b: u8) -> u8 {
    a / b
}

fn f_signed_div(a: i8, b: i8) -> i8
    requires
        b != 0,
{
    a / b
}

fn f_shift(a: u32, s: u32) -> u32 {
    a << s
}

fn f_bounds_vec(v: &Vec<u8>, i: usize) -> u8 {
    v[i]
}

fn f_bounds_slice(s: &[u8], i: usize) -> u8 {
    s[i]
}

fn f_bounds_array(a: &[u8; 4], i: usize) -> u8 {
    a[i]
}

fn f_decreases_exec(n: u64)
    decreases n,
{
    f_decreases_exec(n);
}

proof fn f_decreases_proof(n: nat)
    decreases n,
{
    f_decreases_proof(n + 1);
}

spec fn f_decreases_spec(n: nat) -> nat
    decreases n,
{
    f_decreases_spec(n + 1)
}

fn f_decreases_loop(n: u32) {
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
        decreases i,
    {
        i = i + 1;
    }
}

proof fn f_assert_nonlinear(x: int, y: int) {
    assert(x * y > 0) by (nonlinear_arith);
}

proof fn f_assert_bv(x: u32) {
    assert(x & 1 == 0) by (bit_vector);
}

// several failing goals of different kinds in one function
fn f_multi(v: &Vec<u8>, i: usize, a: u8, b: u8) -> (r: u8)
    ensures
        r == 0,
{
    assert(a > 5);
    let x = v[i];
    let y = a + b;
    local_callee(y);
    x
}

// goals that hold and goals that fail in one query: checking each goal alone
// (other goal labels disabled) must separate them
fn f_partial(a: u8, b: u8) -> (r: u8)
    requires
        a < 100,
        b < 100,
    ensures
        r == a + b,
{
    assert(a > 5);
    let y = a + b;
    local_callee(y);
    y
}

// exceeds its resource limit
#[verifier::rlimit(0.0001)]
proof fn f_rlimit(s: Seq<int>, t: Seq<int>)
    requires
        s.len() == 10,
        t.len() == 10,
        forall|i: int| 0 <= i < 10 ==> s[i] == t[i],
{
    assert(s =~= t);
    assert(s.add(t).len() == 20);
    assert(s.add(t)[15] == t[5]);
}

} // verus!
