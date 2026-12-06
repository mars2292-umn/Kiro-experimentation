use vstd::prelude::*;

verus! {

// For the uses from other crates (Requirement 27): `app` cannot see the body
// of `sealed`, brings the broadcast lemma into use, and calls nothing.
pub closed spec fn sealed(x: int) -> int {
    x + 1
}

pub broadcast proof fn lemma_sealed_positive(x: int)
    requires
        x >= 0,
    ensures
        #[trigger] sealed(x) >= 1,
{
}

} // verus!
