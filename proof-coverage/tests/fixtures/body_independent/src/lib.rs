// The body_independent fixture of the verus-cov integration tests (task
// 25.9): a crate that verifies with the pinned Verus and has two
// postconditions proved without the function body. See README.md. The
// integration test finds lines by the `// @` markers.

use vstd::prelude::*;

verus! {

/// A postcondition that holds whatever the body does: its proof needs no
/// Source_Element (prelude_only).
pub fn prelude_only(x: u32) -> (r: u32)
    ensures
        x == x, // @prelude-only-ensures
{
    x / 2
}

/// A postcondition that follows from the requires clause alone
/// (requires_only).
pub fn requires_only(x: u32) -> (r: u32)
    requires
        x > 5, // @requires-only-req
    ensures
        x > 3, // @requires-only-ensures
{
    x - 1
}

/// Control: the postcondition needs the body.
pub fn uses_body(x: u32) -> (r: u32)
    requires
        x < 100, // @uses-body-req
    ensures
        r == x + 1, // @uses-body-ensures
{
    x + 1
}

} // verus!
