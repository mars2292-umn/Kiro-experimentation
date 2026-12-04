// Assume-and-admit fixture (task 25.6): Contains_Assume functions, their
// Trusted assume and admit statements, and the Trusted_Base counts per
// module. Every function verifies with the pinned Verus. Lines the test
// looks for carry a `MARK:` comment.
use vstd::prelude::*;

verus! {

// An assume the overflow check needs.
fn with_assume(x: u32) -> (r: u32)
    ensures
        r == x + 1,
{
    assume(x < 1000); // MARK: assume in with_assume
    x + 1
}

// An admit that proves the postcondition.
proof fn with_admit(x: int)
    ensures
        x * x >= 0,
{
    admit(); // MARK: admit in with_admit
}

// An assume in a proof block inside a loop body.
fn assume_in_loop(n: u32) -> (r: u32)
    ensures
        r == n,
{
    let mut i: u32 = 0;
    while i < n
        invariant
            i <= n,
        decreases n - i,
    {
        proof {
            assume(i < 1000); // MARK: assume in loop
        }
        i = i + 1;
    }
    i
}

// No assume or admit: Verified.
fn plain(x: u32) -> (r: u32)
    requires
        x < 10,
    ensures
        r == x,
{
    x
}

pub mod inner {
    use vstd::prelude::*;

    // An assume in a submodule, which its own Trusted_Base counts cover.
    pub fn assume_in_module(x: u32) -> (r: u32)
        ensures
            r <= x,
    {
        assume(x > 0); // MARK: assume in inner
        x
    }
}

} // verus!
