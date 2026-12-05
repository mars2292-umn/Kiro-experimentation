//! Writes `limits.rs` into `OUT_DIR` and sets a cfg and a variable: the
//! package verifies only when all three reach the Verus command line.

use std::path::Path;

fn main() {
    let out = std::env::var("OUT_DIR").expect("Cargo sets OUT_DIR");
    std::fs::write(
        Path::new(&out).join("limits.rs"),
        "vstd::prelude::verus! {\n    pub const GEN_LIMIT: u32 = 77;\n}\n",
    )
    .expect("OUT_DIR is writable");
    println!("cargo::rustc-cfg=gen_cfg");
    println!("cargo::rustc-env=GEN_TAG=fixture");
    println!("cargo::rerun-if-changed=build.rs");
}
