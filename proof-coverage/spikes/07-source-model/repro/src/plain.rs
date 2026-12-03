// S7-01 plain Rust: no verus!, no verifier attributes. Verus treats every item
// here as external by default (rust_verify/src/external.rs, VerifState::Default).
pub fn plain_add(a: u32, b: u32) -> u32 {
    a + b
}

pub fn plain_mul(a: u32, b: u32) -> u32 {
    a * b
}

pub struct PlainStruct {
    pub x: u32,
}

pub trait PlainTrait {
    fn get(&self) -> u32;
}

// S7-41 a verifier attribute outside verus!: opts the item in (external.rs
// opts_in_to_verus), so Verus processes this fn although it is not in verus!.
#[verifier::verify]
fn plain_opt_in(x: u32) -> u32 {
    x
}

pub fn plain_sub(a: u32) -> u32 {
    a.wrapping_sub(1)
}
