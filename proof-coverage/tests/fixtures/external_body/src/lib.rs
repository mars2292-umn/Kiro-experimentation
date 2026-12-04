// external_body fixture (task 25.7): External_Body functions, their Trusted
// requires and ensures, their Not_Verified bodies and decreases clauses, and
// the body line counts. Every function verifies with the pinned Verus. Lines
// the test looks for carry a `MARK:` comment.
use vstd::prelude::*;

verus! {

// An external_body exec function: its body is not verified.
#[verifier::external_body]
fn ext_add(a: u32, b: u32) -> (r: u32)
    requires
        a < 100, // MARK: ext_add requires a
        b < 100, // MARK: ext_add requires b
    ensures
        r == a + b, // MARK: ext_add ensures
{ // MARK: ext_add body open

    // A comment line and the blank line above count as body lines.
    let s = a + b; // MARK: ext_add body let
    s // MARK: ext_add body tail
} // MARK: ext_add body close

// An external_body proof function with a decreases clause.
#[verifier::external_body]
proof fn ext_lemma(n: nat)
    ensures
        n + 0 == n, // MARK: ext_lemma ensures
    decreases n, // MARK: ext_lemma decreases
{ // MARK: ext_lemma body open
    assert(n >= 0); // MARK: ext_lemma body assert
} // MARK: ext_lemma body close

// A verified caller that relies on ext_add's specification.
fn caller() -> (r: u32)
    ensures
        r == 5,
{
    ext_add(2, 3)
}

pub mod inner {
    use vstd::prelude::*;

    // An external_body function in a submodule, counted in its own module.
    #[verifier::external_body]
    pub fn ext_in_module(x: u32) -> (r: u32)
        ensures
            r == x, // MARK: ext_in_module ensures
    { // MARK: ext_in_module body open
        x // MARK: ext_in_module body tail
    } // MARK: ext_in_module body close
}

} // verus!
