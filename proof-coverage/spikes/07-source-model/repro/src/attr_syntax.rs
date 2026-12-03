// S7-51 the attribute-based Verus syntax (no verus! macro): #[verus_spec] and
// #[verus_verify(..)] attribute macros, with proof code inside proof! { }.
use vstd::prelude::*;

#[verus_spec(r =>
    requires
        x < 10,
    ensures
        r == x,
)]
pub fn attr_spec_fn(x: u32) -> u32 {
    proof! {
        assume(x < 5); // assume inside proof! in attribute-syntax code
    }
    x
}

#[verus_verify(external_body)] // expands to #[verifier::external_body]
#[verus_spec(r =>
    ensures
        r == 0,
)]
pub fn attr_ext_body() -> u32 {
    1
}

#[verus_verify]
pub fn attr_no_spec(x: u32) -> u32 {
    x
}
