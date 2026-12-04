// The review_regressions fixture of the verus-cov integration tests: one
// construct per defect found in the review of 2026-12-04. See README.md. The
// integration test finds lines by the `// @` markers.

use vstd::calc;
use vstd::prelude::*;

verus! {

/// Contradictory requires clauses and a nonlinear assert-by, which Verus
/// checks in a spun-off query of its own. The Precondition_Check must use
/// the function's main query, which holds its requires clauses.
proof fn contradictory_nl(x: int)
    requires
        x > 0,
        x < 0,
    ensures
        x * x == 7,
{
    assert(x * x >= 0) by (nonlinear_arith); // @nl-assert
}

#[verifier::opaque]
spec fn f() -> bool {
    true
}

proof fn lemma_f()
    ensures
        f(),
{
    reveal(f);
}

macro_rules! two {
    () => {
        proof! { assert(1int < 2); lemma_f(); }
    };
}

/// Two statements from one macro_rules invocation: the needed one is the
/// call of `lemma_f`, the second statement of the expansion.
fn macro_two()
    ensures
        f(),
{
    two!(); // @macro-call
}

/// An array literal: its proof uses the Verus prelude's named axiom
/// `prelude_axiom_array_index`, which Z3 lists in the unsat core.
fn array_index() {
    let a = [1u8, 2, 3];
    assert(a[1] == 2); // @array-assert
}

/// An assume inside a `calc!` step: the function contains an assume.
proof fn assume_in_calc(x: int)
    ensures
        x == x,
{
    calc! { (==) x; { assume(false); } x; } // @calc
}

} // verus!
