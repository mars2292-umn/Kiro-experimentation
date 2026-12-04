// Goals the patched Verus records with their attribution (task 22.6):
// an assert, whose expression Verus evaluates into a temporary, and an
// assert produced by a macro_rules macro, whose goal span lies in the
// macro's definition. Lines the test looks for carry a `MARK:` comment.
use vstd::prelude::*;

verus! {

macro_rules! check_pos {
    ($e:expr) => {
        proof! { assert($e > 0); } // MARK: definition
    };
}

fn asserted(x: u32)
    requires
        x < 10,
{
    assert(x < 20); // MARK: assert
}

fn expanded(x: u32)
    requires
        x > 5,
{
    check_pos!(x); // MARK: invocation
}

} // verus!
