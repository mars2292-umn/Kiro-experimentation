//! The pulse generator's system crate: the tables of Generated_Config come
//! from the App_Declaration (`pacemaker_decl`, `rsk::app!`) through the
//! `rsk_system!` manifest; this crate adds the safe state.
//!
//! On the board the safe state first makes the pace outputs safe and then
//! idles with the watchdog fed (PM23.5, PM27.4, PM28.4). The Kernel has
//! stopped every Task, but the therapy timer, its compares and the PPI
//! channels from them to the pace pins are hardware and go on: until
//! 2026-12-23 this crate did nothing about them, on the argument that
//! nothing arms a compare any more, and a start compare left behind the
//! counter set its pin when the counter came round to it, 53.7 minutes
//! later, for minutes (audit of 2026-12-22, finding H2; the rig had
//! watched the pins for 10.8 s). Now the channels from the start compares
//! to the pins are disabled first, a pulse in progress ends at its own end
//! compare, both pins are then driven low, and every channel and the timer
//! are stopped (`pm_hw::make_safe`, `PaceOutputs` below).
//!
//! On QEMU the safe state at the end of the operating duration is the
//! report of the run (task 7.3): the event ring against the sequence the
//! script of Senses must give, and the exit status 0 when they agree.
#![no_std]
#![forbid(unsafe_code)]

use rsk_kernel::arch::cm4::unsafe_module::hw;

pacemaker_decl::rsk_system!();

/// The trace freeze's expectation (the Kernel's event mirror, feature
/// `trace-ram`): no Health_Monitor event is the Application's own.
pub const TRACE_EXPECT: (u32, u8, u32) = (0, 0xFF, 0);

/// The pace outputs as the safe state reaches them, at the Kernel's level
/// (`pm_hw::Outputs`): the registers of the PPI, of GPIOTE and of TIMER3
/// that `therapy`'s board layer and the declared channels use.
#[cfg(feature = "nrf52840")]
struct PaceOutputs;

#[cfg(feature = "nrf52840")]
mod outputs {
    use super::hw;
    use pacemaker_therapy::board::{pace_channels, GPIOTE, G_CLR, G_SET, TIMER3, T_STOP};
    use pm_core::Chamber;

    /// Whether a declared channel sets a GPIOTE pin: its task or its fork
    /// is one of the eight TASKS_SET registers.
    const fn sets_a_pin(channel: &[u32; 3]) -> bool {
        (channel[1] >= GPIOTE + G_SET && channel[1] < GPIOTE + G_SET + 32) || (channel[2] >= GPIOTE + G_SET && channel[2] < GPIOTE + G_SET + 32)
    }

    /// The channels from a start compare to a pace pin and its copy:
    /// channels 2 and 3 of the declaration (`pace_a_start`, `pace_v_start`;
    /// a channel's number is its place in the table, `ppi::ppi_boot`).
    pub const STARTS: u32 = (1 << 2) | (1 << 3);

    // The declaration's six channels are the ones this sequence was written
    // for: exactly channels 2 and 3 set a pin, and the pins they set are the
    // pace pins and their copies.
    const _: () = {
        let t = &super::RSK_PPI;
        assert!(t.len() == 6);
        assert!(!sets_a_pin(&t[0]) && !sets_a_pin(&t[1]) && sets_a_pin(&t[2]) && sets_a_pin(&t[3]) && !sets_a_pin(&t[4]) && !sets_a_pin(&t[5]));
        let (a, a_copy) = pace_channels(Chamber::A);
        let (v, v_copy) = pace_channels(Chamber::V);
        assert!(t[2][1] == GPIOTE + G_SET + 4 * a && t[2][2] == GPIOTE + G_SET + 4 * a_copy);
        assert!(t[3][1] == GPIOTE + G_SET + 4 * v && t[3][2] == GPIOTE + G_SET + 4 * v_copy);
    };

    /// CPU cycles in a microsecond (64 on the nRF52840).
    const CYCLES_PER_MICRO: u32 = (pacemaker_therapy::rsk_target::TICK_HZ / 1_000_000) as u32 * hw::CYCLES_PER_TICK;

    /// The polls of the cycle counter the wait makes at most
    /// (`hw::safe_state_wait`): enough for the wait to end by the counter
    /// (a poll is three cycles or more, so 2^17 polls are above the 256,000
    /// cycles of `pm_hw::PULSE_END`), and, where the counter does not
    /// advance, a wait of 2^17 polls: no shorter than that, and 33 ms at
    /// most (`hw::SAFE_STATE_POLL_CYCLES_MAX`), inside the watchdog's reload.
    const WAIT_POLLS: u32 = 1 << 17;
    const _: () = assert!(pm_hw::PULSE_END as u64 * (CYCLES_PER_MICRO as u64) <= 3 * WAIT_POLLS as u64);

    impl pm_hw::Outputs for super::PaceOutputs {
        fn starts_off(&mut self) {
            hw::mmio_write(hw::addr::NRF_PPI_CHENCLR, STARTS);
        }

        fn wait(&mut self, micros: u32) {
            hw::safe_state_wait::<WAIT_POLLS>(micros.saturating_mul(CYCLES_PER_MICRO));
        }

        fn pins_low(&mut self) {
            let (a, a_copy) = pace_channels(Chamber::A);
            let (v, v_copy) = pace_channels(Chamber::V);
            hw::mmio_write(GPIOTE + G_CLR + 4 * a, 1);
            hw::mmio_write(GPIOTE + G_CLR + 4 * a_copy, 1);
            hw::mmio_write(GPIOTE + G_CLR + 4 * v, 1);
            hw::mmio_write(GPIOTE + G_CLR + 4 * v_copy, 1);
        }

        fn timer_off(&mut self) {
            hw::ppi_disable_all();
            hw::mmio_write(TIMER3 + T_STOP, 1);
        }
    }
}

/// The system safe state on the board (R14.4): the pace outputs made safe
/// (PM23.5, PM28.4), then quiet, watchdog fed, forever.
#[cfg(feature = "nrf52840")]
pub fn safe_state() -> ! {
    pm_hw::make_safe(&mut PaceOutputs);
    loop {
        hw::safe_state_idle()
    }
}

/// The sequence of a QEMU run in an inhibited Mode (VVI, AAI; the script
/// of `pacemaker_therapy::board::SCRIPT` at 120 ppm), in therapy
/// microseconds, all in the paced Chamber:
///
/// ```text
/// S 300,000   S 450,000     P 800,000   P 1,300,000   S 1,700,000   P 2,200,000   P 2,700,000
///   |- refractory -|           |-- 500 ms --|              |---- 500 ms ----|-- 500 ms --|
///   |--------- 500 ms ---------|
/// ```
///
/// The Sense of the script in the other Chamber, at 1,000,000, leaves no
/// record: a single-chamber Mode does not sense it.
///
/// The Sense at 1,700,000 comes 400 ms after the Pace before it, which is
/// shorter than the URL interval (500 ms at the nominal 120 ppm). In the
/// atrium that is the Marker AT (PM18.5; `SENSE_AT_1_7`): it inhibits as
/// any non-refractory Sense does. Until 2026-11-27 the AAI run expected a
/// plain Sense there, as before the AT Marker existed, and failed on it.
#[cfg(feature = "qemu-aai")]
const SENSE_AT_1_7: u8 = pacemaker_therapy::kind::AT;
#[cfg(not(any(feature = "nrf52840", feature = "qemu-voo", feature = "qemu-aoo", feature = "qemu-aai")))]
const SENSE_AT_1_7: u8 = pacemaker_therapy::kind::SENSE;
#[cfg(not(any(feature = "nrf52840", feature = "qemu-voo", feature = "qemu-aoo")))]
const INHIBITED: [(u8, u32); 7] = {
    use pacemaker_therapy::kind::{PACE, SENSE, SENSE_REFRACTORY};
    [(SENSE, 300_000), (SENSE_REFRACTORY, 450_000), (PACE, 800_000), (PACE, 1_300_000), (SENSE_AT_1_7, 1_700_000), (PACE, 2_200_000), (PACE, 2_700_000)]
};

// The loop bounds (R35.1): a `u32` has at most ten decimal digits. The
// Profile_Lint did not read this function until 2026-11-29 (it took every
// feature as enabled, and so skipped `not(feature = ..)`).
#[cfg(not(feature = "nrf52840"))]
#[rsk::bounds('digits = 10, 'copy = 10)]
fn print_number(label: &[u8], v: u32) {
    let mut line = [0u8; 48];
    let mut n = 0;
    while n < label.len() && n < 32 {
        line[n] = label[n];
        n += 1;
    }
    line[n] = b'=';
    n += 1;
    let mut digits = [0u8; 10];
    let mut d = 0;
    let mut x = v;
    'digits: loop {
        digits[d] = b'0' + (x % 10) as u8;
        d += 1;
        x /= 10;
        if x == 0 || d == 10 {
            break;
        }
    }
    'copy: while d > 0 {
        d -= 1;
        line[n] = digits[d];
        n += 1;
    }
    line[n] = b'\n';
    hw::semihosting_write(&line[..n + 1]);
}

/// The system safe state on QEMU: the report, and the exit.
#[cfg(not(feature = "nrf52840"))]
pub fn safe_state() -> ! {
    let t = pacemaker_therapy::rsk_resources::TIMING.peek();
    hw::semihosting_write(b"\nPM-SAFE-STATE\n");
    print_number(b"started", t.started as u32);
    print_number(b"hw_fault", t.hw_fault as u32);
    print_number(b"mode_paces_ventricle", t.state.params().mode.paces(pm_core::Chamber::V) as u32);
    print_number(b"mode_senses", (t.state.params().mode.senses(pm_core::Chamber::A) || t.state.params().mode.senses(pm_core::Chamber::V)) as u32);
    print_number(b"escape_us", t.state.params().lrl);
    print_number(b"records", t.written);
    print_number(b"too_late", t.counts.too_late);
    print_number(b"moved", t.counts.moved);
    print_number(b"forced", t.counts.late);
    let paced = pacemaker_therapy::board::PACED;
    print_number(b"paced_chamber", paced as u32);
    let mut ok = t.started && !t.hw_fault && t.counts.late == 0 && t.counts.dropped == 0;
    let mut i = 0;
    while i < pacemaker_therapy::RING && i < t.written as usize {
        let r = t.ring[i];
        print_number(match r.kind {
            pacemaker_therapy::kind::PACE => b"pace_at",
            pacemaker_therapy::kind::PACE_FUSED => b"fused_pace_at",
            pacemaker_therapy::kind::SENSE => b"sense_at",
            pacemaker_therapy::kind::SENSE_REFRACTORY => b"refractory_sense_at",
            pacemaker_therapy::kind::AT => b"at_sense_at",
            _ => b"other_record_at",
        }, r.at);
        // Every record is of the paced Chamber.
        if r.chamber != paced {
            ok = false;
        }
        i += 1;
    }
    let pending = t.state.chamber[paced as usize].pending;
    print_number(b"pending_at", (pending.at.0 % 0x1_0000_0000) as u32);
    if t.state.chamber[1 - paced as usize].pending.armed {
        ok = false;
    }
    // An inhibited Mode: exactly the sequence above, and the next Pace
    // pending one escape interval after the last.
    #[cfg(not(any(feature = "qemu-voo", feature = "qemu-aoo")))]
    {
        if t.written as usize != INHIBITED.len() || !(pending.armed && pending.at.0 == 3_200_000) {
            ok = false;
        }
        let mut k = 0;
        while k < INHIBITED.len() && k < t.written as usize {
            if (t.ring[k].kind, t.ring[k].at) != INHIBITED[k] {
                ok = false;
            }
            k += 1;
        }
    }
    // An asynchronous Mode (VOO, AOO): no Sense leaves a record; the first
    // Pace is one escape interval after `control`'s first tick, which is
    // within the first period, and every Pace follows the one before by
    // exactly the escape interval, to the end of the 3 s.
    #[cfg(any(feature = "qemu-voo", feature = "qemu-aoo"))]
    {
        let n = t.written as usize;
        if n != 5 || !(pending.armed && n > 0 && (pending.at.0 % 0x1_0000_0000) as u32 == t.ring[n - 1].at.wrapping_add(500_000)) {
            ok = false;
        }
        let mut k = 0;
        while k < n && k < pacemaker_therapy::RING {
            let r = t.ring[k];
            if r.kind != pacemaker_therapy::kind::PACE {
                ok = false;
            }
            if k == 0 && !(r.at >= 500_000 && r.at < 520_000) {
                ok = false;
            }
            if k > 0 && r.at != t.ring[k - 1].at.wrapping_add(500_000) {
                ok = false;
            }
            k += 1;
        }
    }
    if ok {
        hw::semihosting_write(b"PM-OK\n");
        hw::semihosting_exit(0)
    } else {
        hw::semihosting_write(b"PM-FAIL\n");
        hw::semihosting_exit(1)
    }
}
