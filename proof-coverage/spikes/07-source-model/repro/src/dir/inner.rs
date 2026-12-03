// S7-03 dir/inner.rs
use vstd::prelude::*;

verus! {

pub proof fn inner_lemma(x: nat)
    ensures
        x + 0 == x,
{
}

pub fn inner_admit_exec(x: u8) -> (r: u8)
    ensures
        r == x,
{
    proof {
        admit();
    }
	proof { /* 中é */ assume(x == x); } // S7-55 tab, a wide char and a 2-byte char before the assume
    x
}

} // verus!
