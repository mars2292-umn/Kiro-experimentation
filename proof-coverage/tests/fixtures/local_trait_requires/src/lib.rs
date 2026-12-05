// The local_trait_requires fixture: a trait declared in this crate whose
// method has a requires clause, and an implementation that inherits it.
// See README.md.

use vstd::prelude::*;

verus! {

pub trait Counter: Sized {
    spec fn inv(&self) -> bool;

    fn get(&self) -> (n: u8)
        requires
            self.inv(), // @trait-requires
        ensures
            n < 10;
}

pub struct C {
    pub v: u8,
}

impl Counter for C {
    open spec fn inv(&self) -> bool {
        self.v < 10
    }

    // Its postcondition needs the requires clause inherited from the
    // declaration above.
    fn get(&self) -> (n: u8) {
        self.v
    }
}

} // verus!
