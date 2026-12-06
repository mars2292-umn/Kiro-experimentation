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

} // verus!

// An ensures clause whose expression a macro writes, in a function that is
// written out: `app` needs it too.
macro_rules! above {
    ($e:expr, $k:expr) => {
        ::verus_builtin_macros::verus_proof_expr! { $e + $k > $k }
    };
}

verus! {

pub proof fn lemma_hidden_above(x: int)
    requires
        x >= 0,
    ensures
        above!(hidden(x), 3),
{
}

// Two methods of one name in one module: `app` unfolds the body of the
// first only.
pub struct Low {
    pub v: int,
}

pub struct High {
    pub v: int,
}

impl Low {
    pub open spec fn fits(&self) -> bool {
        self.v < 10
    }
}

impl High {
    pub open spec fn fits(&self) -> bool {
        self.v > 10
    }
}

// `app` turns on `wide`; without it `app` does not verify.
#[cfg(feature = "wide")]
pub const LIMIT: u32 = 1000;

#[cfg(not(feature = "wide"))]
pub const LIMIT: u32 = u32::MAX;

} // verus!
