// Spike 4 usage-error variant: a crate that does not type-check in rustc.
use vstd::prelude::*;

verus! {

fn type_error(x: u8) -> u8 {
    let y: bool = x;
    x
}

} // verus!
