//! R8.6 / PR-05 / PR-25 (audit of 2026-12-03): a Resource's cell is reached
//! through `Shared::lock` and by no other path. The cells are private to
//! the generated Job wrappers' module; `beta`, which does not declare
//! `state`, names the cell itself: E0603. What the crate exports of a cell
//! is a read-only handle (`rsk::PeekCell`), which has no `with`: E0599.
#![no_std]
#![forbid(unsafe_code)]

api_decl::rsk_partition_part0!();

pub fn alpha(mut cx: rsk_ctx::Alpha) {
    cx.state.lock(|s| *s += 1);
}

pub fn beta(_cx: rsk_ctx::Beta) {
    rsk_jobs::rsk_cells::R_STATE.with(|s| *s += 1);
    rsk_resources::STATE.with(|s| *s += 1);
}

pub fn gamma(_cx: rsk_ctx::Gamma) {}
