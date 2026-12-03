// S7-54 plain Rust (outside verus!) that uses Verus keywords as identifiers.
// rustc accepts it; a parser applying the Verus grammar to the whole file may not.
pub fn keywords_as_names(spec: u32, ghost: u32, tracked: u32) -> u32 {
    let proof = spec + 1;
    let requires = ghost;
    let ensures = tracked;
    let assume = proof + requires + ensures;
    let open = assume;
    let closed = open;
    closed
}
