use vstd::prelude::*;

verus! {

// Verus checks the value of a const for overflow, as a function body.
pub const MASK: u64 = (1u64 << 29) | (1u64 << 22);

} // verus!
