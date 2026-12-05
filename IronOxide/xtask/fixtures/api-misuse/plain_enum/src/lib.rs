//! R42.1 (task 21.4): `Plain` cannot be derived for an enum (not every bit
//! pattern of its size is a value) nor for a struct without a `#[repr(C)]`
//! or `#[repr(transparent)]` layout; the derive names the rule. Since
//! 2026-12-04 nor for a struct with padding bytes (they would cross the
//! Partition boundary undefined) nor for a generic struct.
#![no_std]
#![forbid(unsafe_code)]

api_decl::rsk_partition_part0!();

#[derive(Clone, Copy, rsk::Plain)]
#[repr(u8)]
pub enum Mode {
    Idle,
    Armed,
}

#[derive(Clone, Copy, rsk::Plain)]
pub struct Unlaid {
    pub seq: u32,
}

#[derive(Clone, Copy, rsk::Plain)]
#[repr(C)]
pub struct Padded {
    pub tag: u8,
    pub value: u32,
}

#[derive(Clone, Copy, rsk::Plain)]
#[repr(C)]
pub struct Generic<T: Copy> {
    pub value: T,
}

pub fn alpha(mut cx: rsk_ctx::Alpha) {
    cx.ping.store(rsk_roles::ping_a::State::Empty);
}

pub fn beta(mut cx: rsk_ctx::Beta) {
    cx.ping.store(rsk_roles::ping_b::State::Empty);
}

pub fn gamma(_cx: rsk_ctx::Gamma) {}
