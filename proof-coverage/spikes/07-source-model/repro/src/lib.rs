// Spike 7 reproducer: crate root. Every construct is tagged with an `S7-xx`
// comment so FINDINGS.md and the parser output can refer to it.
#![allow(unused)]
use vstd::prelude::*;

// --- Source_File discovery cases -------------------------------------------
mod plain; // S7-01 plain Rust file, no verus!: items are external by default
mod modfile; // S7-02 module file with verus!, local trait with specs, impls
mod dir; // S7-03 dir/mod.rs, which declares dir/inner.rs
#[path = "renamed/custom.rs"]
mod custom; // S7-04 #[path] module
#[cfg(feature = "never_enabled")]
mod cfg_off; // S7-05 cfg'd-out module: cfg_off.rs exists but rustc never reads it

mod attr_syntax; // S7-51 attribute-based Verus syntax
mod plain_keywords; // S7-54 Verus keywords as identifiers outside verus!

include!("included.rs"); // S7-06 include! at item level

// --- User macros that expand to trust constructs ----------------------------
// S7-07 a user macro_rules! outside verus! whose expansion is an assume
macro_rules! my_assume {
    ($e:expr) => {
        assume_($e)
    };
}

// S7-08 a user macro that expands to admit()
macro_rules! my_admit {
    () => {
        admit()
    };
}

verus! {

// S7-09 a macro_rules! defined inside verus!; verus! leaves its body untouched
// (a plain `proof { .. }` there fails to compile), so it uses the proof! macro,
// which applies the Verus syntax to its own input after expansion.
macro_rules! assume_in_proof {
    ($e:expr) => {
        proof! { assume($e); }
    };
}

// --- spec functions ----------------------------------------------------------
pub open spec fn double(x: int) -> int {
    2 * x
}

pub uninterp spec fn mystery(x: int) -> int; // S7-10 uninterp spec fn

pub closed spec fn hidden_pos(x: int) -> bool {
    x > 0
}

#[verifier::opaque] // S7-11 opaque spec fn
pub open spec fn opaque_pos(x: int) -> bool {
    x > 0
}

// --- axioms ------------------------------------------------------------------
pub axiom fn axiom_mystery_nonneg(x: int) // S7-12 axiom keyword
    ensures
        mystery(x) >= 0,
;

pub broadcast axiom fn axiom_mystery_not_m1(x: int) // S7-13 broadcast axiom
    ensures
        #[trigger] mystery(x) != -1,
;

#[verifier::external_body] // S7-14 axiom written as an external_body proof fn
pub proof fn lemma_mystery_bounded(x: int)
    ensures
        mystery(x) <= 1000,
{
}

// --- verified and trusted proof functions -----------------------------------
pub proof fn lemma_double(x: int)
    ensures
        double(x) == x + x,
{
}

pub proof fn lemma_admit(x: int) // S7-15 admit in a proof fn
    ensures
        x * x >= 0,
{
    admit();
}

pub proof fn lemma_uses_axioms(x: int)
    ensures
        0 <= mystery(x) <= 1000,
{
    axiom_mystery_nonneg(x);
    lemma_mystery_bounded(x);
}

// --- exec functions with assume at various nesting -----------------------------
pub fn exec_assume_in_proof(x: u32) -> (r: u32) // S7-16 assume in proof block
    requires
        x < 100,
    ensures
        r == x + 1,
{
    proof {
        assume(x < 50);
    }
    x + 1
}

pub fn assert_by_assume(x: u32) -> (r: u32) // S7-17 assume in assert-by
    ensures
        r == x,
{
    assert(x <= 0xffff_ffff) by {
        assume(true);
    }
    x
}

pub fn loop_assume(n: u32) -> (r: u32) // S7-18 assume in loop body
    ensures
        r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
        decreases n - i,
    {
        proof {
            assume(i < n);
        }
        i = i + 1;
    }
    i
}

pub fn closure_assume(x: u32) { // S7-19 assume in closure body; no ensures
    let f = |y: u32| -> (z: u32)
        requires
            y < 10,
        ensures
            z == y,
        {
            proof {
                assume(y < 5);
            }
            y
        };
    if x < 10 {
        let _ = f(x);
    }
}

pub fn outer_with_nested(x: u32) -> (r: u32) // S7-20 nested fn item with assume
    ensures
        r == x,
{
    fn nested_helper(y: u32) -> (s: u32)
        ensures
            s == y,
    {
        proof {
            assume(y == y);
        }
        y
    }
    nested_helper(x)
}

pub fn user_macro_assume(x: u32) -> (r: u32) // S7-21 user macro expanding to assume
    ensures
        r == x,
{
    proof {
        my_assume!(x == x);
    }
    x
}

pub proof fn user_macro_admit() // S7-22 user macro expanding to admit
    ensures
        false,
{
    my_admit!();
}

pub fn inner_macro_assume(x: u32) -> (r: u32) // S7-23 verus!-internal macro_rules
    ensures
        r == x,
{
    assume_in_proof!(x == x);
    x
}

pub fn returns_form(x: u32) -> (r: u32) // S7-24 `returns` instead of ensures
    returns
        x,
{
    x
}

// --- attributes that change what Verus checks -----------------------------------
#[verifier::rlimit(20)] // S7-25
#[verifier::spinoff_prover] // S7-26
pub fn attrs_fn(x: u8) -> (r: u8)
    ensures
        r == x,
{
    x
}

#[verifier::exec_allows_no_decreases_clause] // S7-27
pub fn no_decreases(n: u32) {
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
    {
        i = i + 1;
    }
}

#[verifier::loop_isolation(false)] // S7-28
pub fn loop_iso(n: u32) -> (r: u32)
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
    i
}

pub fn truncate_cast(x: u32) -> (r: u8) { // S7-29 #[verifier::truncate] on a cast
    #[verifier::truncate]
    (x as u8)
}

#[verifier::assume_termination] // S7-30 assume_termination
pub fn spins(x: u32) -> (r: u32)
    ensures
        r == x,
{
    let mut y = x;
    loop
        invariant
            y == x,
    {
        if y == x {
            break;
        }
    }
    y
}

#[verifier::external_body] // S7-31 external_body exec fn
pub fn ext_body_exec(x: u32) -> (r: u32)
    requires
        x < 10,
    ensures
        r == x * 2,
{
    proof {
        assume(false); // assume inside an External_Body body
    }
    x * 2
}

#[verifier::external] // S7-32 external fn inside verus!
pub fn ext_inside_verus(x: u32) -> u32 {
    x.wrapping_mul(3)
}

#[verifier::external_body] // S7-33 external_body datatype
pub struct OpaqueBox {
    pub v: u64,
}

#[verifier::accept_recursive_types(T)] // S7-34
pub enum List<T> {
    Nil,
    Cons(T, Box<List<T>>),
}

// S7-35 assume_specification for a function defined outside verus! in this crate
pub assume_specification[ crate::plain::plain_add ](a: u32, b: u32) -> (r: u32)
    requires
        a < 100,
        b < 100,
    ensures
        r == a + b,
;

// S7-36 the older external_fn_specification form
#[verifier::external_fn_specification]
pub fn ex_plain_mul(a: u32, b: u32) -> (r: u32)
    requires
        a < 100,
        b < 100,
    ensures
        r == a * b,
{
    crate::plain::plain_mul(a, b)
}

// S7-37 external_type_specification for a type defined outside verus!
#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExPlainStruct(crate::plain::PlainStruct);

pub fn calls_plain(a: u32) -> (r: u32)
    requires
        a < 10,
    ensures
        r == a + a,
{
    crate::plain::plain_add(a, a)
}

// S7-38 allow_in_spec with returns
#[verifier::allow_in_spec]
pub fn get_two() -> u32
    returns
        2u32,
{
    2
}

// S7-39 when_used_as_spec
pub open spec fn spec_three() -> u32 {
    3
}

#[verifier::when_used_as_spec(spec_three)]
pub fn three() -> (r: u32)
    ensures
        r == spec_three(),
{
    3
}

pub fn no_ensures_exec(x: u32) -> u32 { // S7-40 exec without ensures
    x
}

// S7-52 calls an external function that has no Verus declaration (unsound per
// the comment on Attr::ExternalsAvailableWithoutDeclaration)
// (run.sh passes --cfg s7_hide_undeclared for the second --no-cheating run,
// because this error stops Verus before the deferred --no-cheating errors)
#[cfg(not(s7_hide_undeclared))]
#[verifier::assume(externals_available_without_declaration)]
pub fn calls_undeclared(a: u32) -> u32 {
    crate::plain::plain_sub(a)
}

#[verifier::external_body] // S7-53 external_body on a const
pub const TRUSTED_CONST: u32 = 7;

} // verus!
