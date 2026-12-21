//@ scope: application
//@ PR-16: the Kernel's two loop functions called through a path keep the exemption (a system crate's safe state).
pub fn halt() -> ! {
    loop {
        hw::safe_state_idle()
    }
}

pub fn idle() -> ! {
    loop {
        rsk_kernel::hw::wait_for_interrupt();
    }
}
