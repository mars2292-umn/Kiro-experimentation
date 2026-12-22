//! rsk-wcet-agent: empty. It was laid out as the Target side of the
//! WCET_Harness (task 19.1), a separate `no_std` crate beside the host
//! runner `rsk-wcet`. The harness was built elsewhere: the Target side is
//! the Kernel's `measure` and `trace-ram` features and the host side is
//! `rsk-hil` (`cargo xtask hil`). No build links this crate. (Audit of
//! 2026-12-20, low: until 2026-12-22 this said measurement builds link it.)
#![no_std]
#![forbid(unsafe_code)]
