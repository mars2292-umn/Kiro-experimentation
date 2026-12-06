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

// For the uses from other crates (Requirement 27): `app` cannot see the body
// of `hidden`, so its proof needs the first ensures clause of `lemma_hidden`.
// It does not need the second, and it never calls `lemma_never_called`.
pub closed spec fn hidden(x: int) -> int {
    x + 1
}

pub proof fn lemma_hidden(x: int)
    requires
        x >= 0,
    ensures
        hidden(x) > 0,
        hidden(x) != x,
{
}

pub proof fn lemma_never_called(x: int)
    ensures
        hidden(x) == x + 1,
{
}

// `app` turns on `wide`; without it `app` does not verify.
#[cfg(feature = "wide")]
pub const LIMIT: u32 = 1000;

#[cfg(not(feature = "wide"))]
pub const LIMIT: u32 = u32::MAX;

} // verus!
