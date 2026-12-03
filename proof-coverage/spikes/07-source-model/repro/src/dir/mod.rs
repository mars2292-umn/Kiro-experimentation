// S7-03 dir/mod.rs: declares a child module file and an inline module.
use vstd::prelude::*;

pub mod inner; // dir/inner.rs

verus! {

pub fn dir_fn(x: u64) -> (r: u64)
    requires
        x < 1000,
    ensures
        r == x + 1,
{
    x + 1
}

pub mod inline_child { // inline module inside verus!
    use vstd::prelude::*;

    pub fn inline_fn() -> (r: bool)
        ensures
            r,
    {
        true
    }
}

} // verus!
