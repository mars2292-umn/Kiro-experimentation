use vstd::prelude::*;

/// Read with `env!`: the run needs Cargo's package variables.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[verifier::external]
pub fn base() -> u32 {
    plain::base()
}

verus! {

// Present only with the default feature `checked`.
#[cfg(feature = "checked")]
pub fn twice(x: u32) -> (r: u32)
    requires
        x < lemmas::LIMIT,
    ensures
        r == lemmas::double(x as int),
        r % 2 == 0,
{
    proof {
        lemmas::lemma_double_even(x as int);
    }
    x * 2
}

// Needs `lemma_hidden`'s first ensures clause: `hidden` is closed.
pub proof fn hidden_positive(x: int)
    requires
        x >= 0,
    ensures
        lemmas::hidden(x) > 0,
{
    lemmas::lemma_hidden(x);
}

} // verus!
