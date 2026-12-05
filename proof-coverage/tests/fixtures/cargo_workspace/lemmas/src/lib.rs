use vstd::prelude::*;

verus! {

pub open spec fn double(x: int) -> int {
    2 * x
}

pub proof fn lemma_double_even(x: int)
    ensures
        double(x) % 2 == 0,
{
}

// `app` turns on `wide`; without it `app` does not verify.
#[cfg(feature = "wide")]
pub const LIMIT: u32 = 1000;

#[cfg(not(feature = "wide"))]
pub const LIMIT: u32 = u32::MAX;

} // verus!
