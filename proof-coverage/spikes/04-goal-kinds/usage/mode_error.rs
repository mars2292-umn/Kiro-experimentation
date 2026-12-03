// Spike 4 usage-error variant: a Verus-specific error (mode error): exec code
// calls a spec function and assigns a ghost value to an exec variable.
use vstd::prelude::*;

verus! {

spec fn s(x: u8) -> u8 {
    x
}

fn mode_error(x: u8) -> u8 {
    let y = s(x);
    y
}

} // verus!
