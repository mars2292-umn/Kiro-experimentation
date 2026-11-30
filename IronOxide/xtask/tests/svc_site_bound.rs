//! The Kernel's bound on the address a supervisor call's number is read
//! from (`rsk_kernel::arch::cm4::svc_abi::SVC_SITE_END`, 2026-11-29) is a
//! constant of the Kernel; the flash of each Target is a row of the
//! Generator's Target table (`rsk_gen::target::TARGETS`). Neither crate
//! depends on the other. This test reads the constant from the Kernel's
//! source (one declaration per board feature) and compares it with every
//! Target of that board: the flash begins at 0 and
//! ends at the bound, so that the Kernel reads the halfword of every `svc`
//! a Flight_Build can hold and of no address past the flash.
#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

/// The constant as declared for the QEMU machine (`qemu`) or for the
/// nRF52840 (the declaration under the negated feature).
fn kernel_bound(qemu: bool) -> u32 {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../crates/rsk-kernel/src/arch/cm4/svc_abi.rs");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let decl = "pub const SVC_SITE_END: u32 = ";
    let lines: Vec<&str> = text.lines().collect();
    let found: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].starts_with(decl)).collect();
    assert_eq!(found.len(), 2, "two declarations of SVC_SITE_END in svc_abi.rs, one per board feature");
    let gate = if qemu { "#[cfg(feature = \"board-qemu-mps2\")]" } else { "#[cfg(not(feature = \"board-qemu-mps2\"))]" };
    let at: Vec<usize> = found.into_iter().filter(|&i| i > 0 && lines[i - 1] == gate).collect();
    assert_eq!(at.len(), 1, "one declaration of SVC_SITE_END under {gate}");
    let value = lines[at[0]][decl.len()..].trim_end_matches(';').replace('_', "");
    let hex = value.strip_prefix("0x").unwrap_or_else(|| panic!("SVC_SITE_END is written in hexadecimal: {value}"));
    u32::from_str_radix(hex, 16).unwrap_or_else(|e| panic!("{value}: {e}"))
}

#[test]
fn the_kernels_bound_on_a_supervisor_calls_site_is_the_end_of_every_targets_flash() {
    assert!(!rsk_gen::target::TARGETS.is_empty());
    for t in rsk_gen::target::TARGETS {
        // The Kernel's board feature of a Target: the QEMU machine's, or the nRF52840's.
        let bound = kernel_bound(t.name.starts_with("qemu"));
        assert!(t.flash.flash, "{}: the region named as the flash is flash", t.name);
        assert_eq!(t.flash.base, 0, "{}: the flash begins at address 0", t.name);
        assert_eq!(t.flash.base + t.flash.size, bound, "{}: the flash ends at the Kernel's SVC_SITE_END", t.name);
    }
}
