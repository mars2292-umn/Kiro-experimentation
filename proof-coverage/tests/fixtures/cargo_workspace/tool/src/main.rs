use vstd::prelude::*;

verus! {

// A package with a binary and no library.
fn add_one(x: u8) -> (r: u16)
    ensures
        r == x + 1,
{
    x as u16 + 1
}

fn main() {
    let _ = add_one(1);
}

} // verus!
