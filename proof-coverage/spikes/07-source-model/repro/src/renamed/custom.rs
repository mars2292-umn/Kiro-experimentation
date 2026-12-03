// S7-04 loaded through #[path = "renamed/custom.rs"] mod custom;
use vstd::prelude::*;

verus! {

pub fn custom_fn(x: u16) -> (r: u16)
    ensures
        r == x,
{
    x
}

} // verus!
