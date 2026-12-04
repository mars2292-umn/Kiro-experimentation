use vstd::prelude::*;

verus! {

pub fn in_a(x: u8) -> (r: u8)
    requires x < 10,
    ensures r == x + 1,
{
    x + 1
}

} // verus!
