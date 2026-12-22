//! `rsk-wcet`: a placeholder. The WCET_Harness of tasks 19.1 to 19.3 was
//! not built here: its host side is the HIL_Rig's runner (`cargo xtask
//! hil`, crate `rsk-hil`: `wcet_records` writes the WCET_Records and the
//! Kernel_Timing_Parameters from a run on the board), and its Target side
//! is the Kernel's `measure` and `trace-ram` features, not the
//! `rsk-wcet-agent` crate, which is empty. (Audit of 2026-12-20, low:
//! until 2026-12-22 this said the tasks were not implemented yet.)
#![forbid(unsafe_code)]

fn main() {
    eprintln!("rsk-wcet: nothing to run here; the WCET_Harness (tasks 19.1 to 19.3) is `cargo xtask hil` (crate rsk-hil)");
    std::process::exit(2);
}
