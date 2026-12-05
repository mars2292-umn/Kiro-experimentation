use vstd::prelude::*;

// Written by the build script into OUT_DIR.
include!(concat!(env!("OUT_DIR"), "/limits.rs"));

/// Set by the build script with `cargo::rustc-env`.
pub const TAG: &str = env!("GEN_TAG");

verus! {

// Present only with the build script's cfg `gen_cfg`.
#[cfg(gen_cfg)]
pub fn capped(x: u32) -> (r: u32)
    ensures
        r <= GEN_LIMIT,
{
    if x < GEN_LIMIT {
        x
    } else {
        GEN_LIMIT
    }
}

} // verus!
