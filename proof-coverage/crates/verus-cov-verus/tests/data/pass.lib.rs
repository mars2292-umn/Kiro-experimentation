use vstd::prelude::*;
verus! {
fn inc(x: u8) -> (r: u8)
    requires x < 255,
    ensures r == x + 1,
{
    x + 1
}
}
