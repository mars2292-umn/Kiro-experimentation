// The impl_const fixture: an associated const whose value Verus checks for
// overflow. See README.md.

use vstd::prelude::*;

verus! {

pub struct Flags;

impl Flags {
    pub const MASK: u64 = (1u64 << 29) | (1u64 << 22);
}

} // verus!
