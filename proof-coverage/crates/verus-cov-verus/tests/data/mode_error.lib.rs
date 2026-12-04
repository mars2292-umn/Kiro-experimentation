use vstd::prelude::*;
verus! {
spec fn s(x: int) -> int { x }
fn e(x: u8) -> u8 {
    let y = s(x as int);
    x
}
}
