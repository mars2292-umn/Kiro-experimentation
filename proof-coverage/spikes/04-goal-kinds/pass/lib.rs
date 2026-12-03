// Spike 4 reproducer: one goal of each kind, in a crate that verifies.
// Each function is named after the goal kind it exercises (g_<kind>), so the
// logged SMT (one query per function) can be matched to the kind by name.
use vstd::prelude::*;

verus! {

// --- postcondition (ensures) ---
fn g_ensures(x: u8) -> (r: u8)
    ensures
        r == x,
{
    x
}

// --- assertion (assert statement), in proof and exec mode ---
proof fn g_assert_proof(x: int) {
    assert(x + 1 > x);
}

fn g_assert_exec(x: u8) {
    assert(x as int + 1 > x as int);
}

// --- loop invariant (entry and preservation) plus loop decreases ---
// i + 1 is also an arithmetic goal; it is kept so the loop is realistic.
fn g_loop(n: u32) {
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
        decreases n - i,
    {
        i = i + 1;
    }
}

// --- callee requires, local callee ---
fn local_callee(x: u8)
    requires
        x < 10,
{
}

fn g_callee_local() {
    local_callee(3);
}

// --- callee requires, local proof lemma ---
proof fn local_lemma(x: int)
    requires
        x > 0,
    ensures
        x * x > 0,
{
    assert(x * x > 0) by (nonlinear_arith)
        requires
            x > 0,
    ;
}

proof fn g_callee_local_lemma() {
    local_lemma(5);
}

// --- callee requires, vstd function (Vec::remove assume_specification) ---
fn g_callee_vstd_vec(v: &mut Vec<u8>)
    requires
        old(v).len() > 0,
{
    let _x = v.remove(0);
}

// --- callee requires, vstd lemma ---
proof fn g_callee_vstd_lemma(x: int) {
    vstd::arithmetic::div_mod::lemma_fundamental_div_mod(x, 7);
}

// --- arithmetic: unsigned add (overflow), unsigned sub (underflow), mul ---
fn g_arith_add(a: u8, b: u8) -> u8
    requires
        a < 100,
        b < 100,
{
    a + b
}

fn g_arith_sub(a: u8, b: u8) -> u8
    requires
        a >= b,
{
    a - b
}

fn g_arith_mul(a: u8) -> u8
    requires
        a < 100,
{
    a * 2
}

// --- arithmetic: signed sub (both directions possible) ---
fn g_arith_signed_sub(a: i8, b: i8) -> i8
    requires
        0 <= a,
        0 <= b,
{
    a - b
}

// --- arithmetic: division by zero, signed division edge case, shift ---
fn g_arith_div(a: u8, b: u8) -> u8
    requires
        b != 0,
{
    a / b
}

fn g_arith_signed_div(a: i8, b: i8) -> i8
    requires
        b > 0,
{
    a / b
}

fn g_arith_shift(a: u32, s: u32) -> u32
    requires
        s < 32,
{
    a << s
}

// --- bounds: Vec index, slice index, array index ---
fn g_bounds_vec(v: &Vec<u8>, i: usize) -> u8
    requires
        i < v.len(),
{
    v[i]
}

fn g_bounds_slice(s: &[u8], i: usize) -> u8
    requires
        i < s.len(),
{
    s[i]
}

fn g_bounds_array(a: &[u8; 4], i: usize) -> u8
    requires
        i < 4,
{
    a[i]
}

// --- termination: recursion (exec, proof, spec) ---
fn g_decreases_exec(n: u64)
    decreases n,
{
    if n > 0 {
        g_decreases_exec(n - 1);
    }
}

proof fn g_decreases_proof(n: nat)
    decreases n,
{
    if n > 0 {
        g_decreases_proof((n - 1) as nat);
    }
}

spec fn g_decreases_spec(n: nat) -> nat
    decreases n,
{
    if n == 0 {
        0
    } else {
        g_decreases_spec((n - 1) as nat)
    }
}

// --- several goals of different kinds in one function (one query) ---
fn g_mixed(v: &Vec<u8>, i: usize, a: u8) -> (r: u8)
    requires
        i < v.len(),
        a < 100,
    ensures
        r >= a,
{
    let x = v[i];
    assert(x == v@[i as int]);
    let y = a + 1;
    local_callee(3);
    y
}


// --- postcondition: two ensures clauses checked at two exits ---
fn g_ensures_two_exits(x: u8) -> (r: u8)
    ensures
        r <= x,
        r == x || r == 0,
{
    if x > 10 {
        return 0;
    }
    x
}

// --- loop invariant: two clauses, plus a loop with a break ---
fn g_loop_two_invariants(n: u32) {
    let mut i: u32 = 0;
    let mut j: u32 = 0;
    while i < n
        invariant
            i <= n,
            j == i,
        decreases n - i,
    {
        i = i + 1;
        j = j + 1;
    }
}

fn g_loop_break(n: u32) {
    let mut i: u32 = 0;
    loop
        invariant_except_break
            i <= n,
        ensures
            i == n,
        decreases n - i,
    {
        if i == n {
            break;
        }
        i = i + 1;
    }
}

// --- bounds: Vec index assignment (IndexMut), range index on a slice (Index trait) ---
fn g_bounds_vec_mut(v: &mut Vec<u8>, i: usize)
    requires
        i < old(v).len(),
{
    v[i] = 5;
}

fn g_bounds_slice_range(s: &[u8]) -> &[u8]
    requires
        s.len() >= 3,
{
    &s[1..3]
}

// --- assertion forms: assert by, assert forall by ---
proof fn g_assert_by(x: int)
    requires
        x > 0,
{
    assert(x * x > 0) by {
        local_lemma(x);
    }
    assert forall|y: int| #[trigger] g_decreases_spec(y as nat) == 0 && y > x implies y > 0 by {
    }
}

} // verus!
