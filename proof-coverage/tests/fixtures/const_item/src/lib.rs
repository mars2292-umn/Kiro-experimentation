use vstd::prelude::*;

verus! {

// Verus checks the value of a const for overflow, as a function body.
pub const MASK: u64 = (1u64 << 29) | (1u64 << 22);

// A const with an ensures clause, which Verus proves from the value.
pub exec const SHIFTED: u64
    ensures
        SHIFTED > 4,
{
    let a = 4u64 + 4;
    a
}

} // verus!
