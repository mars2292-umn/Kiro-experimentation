// The inherited_requires fixture of the verus-cov integration tests: two
// implementations of vstd's ResourceAlgebra, whose `valid_op` inherits the
// requires clause `Self::op(a, b).valid()` from the trait declaration in
// vstd. See README.md. The integration test finds lines by the `// @`
// markers.

use vstd::prelude::*;
use vstd::resource::algebra::ResourceAlgebra;

verus! {

/// No element is valid, so the inherited requires clause of `valid_op` is
/// unsatisfiable and its body verifies vacuously.
pub struct Never;

impl ResourceAlgebra for Never {
    open spec fn valid(self) -> bool {
        false
    }

    open spec fn op(a: Self, b: Self) -> Self {
        Never
    }

    proof fn associative(a: Self, b: Self, c: Self) {
    }

    proof fn commutative(a: Self, b: Self) {
    }

    proof fn valid_op(a: Self, b: Self) { // @never-valid-op
    }
}

/// Control: every element is valid, so the inherited requires clause is
/// satisfiable.
pub struct Always;

impl ResourceAlgebra for Always {
    open spec fn valid(self) -> bool {
        true
    }

    open spec fn op(a: Self, b: Self) -> Self {
        Always
    }

    proof fn associative(a: Self, b: Self, c: Self) {
    }

    proof fn commutative(a: Self, b: Self) {
    }

    proof fn valid_op(a: Self, b: Self) { // @always-valid-op
    }
}

} // verus!
