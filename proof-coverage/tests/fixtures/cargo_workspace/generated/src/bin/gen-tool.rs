use vstd::prelude::*;

verus! {

// Uses the package's own library.
fn halve(x: u32) -> (r: u32)
    ensures
        r <= generated::GEN_LIMIT,
{
    generated::capped(x) / 2
}

fn main() {
    let _ = halve(3);
}

} // verus!
