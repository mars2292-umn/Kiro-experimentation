// Spike 4 usage-error variant: a Verus well-formedness error raised in VIR
// (no trigger can be inferred for a quantifier) next to a function that would
// fail verification.
use vstd::prelude::*;

verus! {

proof fn vir_error() {
    assert(forall|i: int| i == i);
}

fn would_fail(x: u8) {
    assert(x > 0);
}

} // verus!
