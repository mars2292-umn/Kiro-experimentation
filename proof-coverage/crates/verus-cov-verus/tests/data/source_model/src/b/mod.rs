use vstd::prelude::*;

pub mod inner {
    use vstd::prelude::*;

    verus! {

    pub fn deep() -> (r: bool)
        ensures r,
    {
        true
    }

    } // verus!
}
