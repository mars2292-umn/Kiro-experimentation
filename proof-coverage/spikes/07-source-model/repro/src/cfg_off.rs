// S7-05 never loaded: the `mod cfg_off;` declaration is cfg'd out.
// A syntax-only Source_File discovery that ignores cfg would wrongly include it.
use vstd::prelude::*;

verus! {

pub fn cfg_off_fn() {
    proof {
        assume(false);
    }
}

} // verus!
