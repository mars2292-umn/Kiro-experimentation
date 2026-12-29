//! An executed test of the chain case of a stack exhaustion (the audit's
//! medium finding 9, closed in `entry::dispatch_vector_core` on 2026-12-04):
//! the entry cores that Flight_Builds run, on the demo's configuration,
//! with the hardware and the tables replaced by the doubles of the Kani
//! sequence harness (`unsafe_module::kani`, copied here because that module
//! is compiled only under `cfg(kani)`).
//!
//! The case needs three Jobs in an order no declared rig configuration
//! produces on demand (a Job of a Partition with its stack pointer within
//! a frame of the bottom of its stack region, a Job of another Partition
//! on top of it, then a dispatch of a higher Task of the first Partition),
//! so it is run here on the host and not on a board.
#![forbid(unsafe_code)]

use super::drivers::{self, addr, Regs};
use super::entry::{fault_core, hold_core, irq_entry_core, start_core, timer_core, Action, DispatchPlan, KernelArch, PendRead};
use super::plan::{ArchState, BootExpect};
use crate::arch::{BudgetNext, KernelOps};
use crate::logic::mpu::Interval;
use crate::logic::{Config, PartitionCfg, ResourceCfg, TaskCfg, KIND_PERIODIC, KIND_SPORADIC, MIT_DEFER, RESP_END_JOB, RESP_RECORD_AND_CONTINUE, RESP_RECORD_ONLY, RESP_RESTART_PARTITION, RESP_STOP_PARTITION};

const NT: usize = 7;
const NR: usize = 3;
const NP: usize = 3;
const NS: usize = 23;

/// The demo's `CONFIG` (the literal of `rsk_logic::logic::kani_harness`).
fn config() -> Config<NT, NR, NP> {
    Config {
        tasks: [
            TaskCfg { priority: 7, partition: 0, kind: KIND_PERIODIC, offset: 0, period: 250000, deadline: 250000, budget: 25000, mit_policy: MIT_DEFER, fpu: false }, // part0.control
            TaskCfg { priority: 6, partition: 0, kind: KIND_SPORADIC, offset: 0, period: 500000, deadline: 500000, budget: 7500, mit_policy: MIT_DEFER, fpu: false }, // part0.echo
            TaskCfg { priority: 5, partition: 0, kind: KIND_PERIODIC, offset: 125000, period: 500000, deadline: 500000, budget: 212500, mit_policy: MIT_DEFER, fpu: false }, // part0.sensor
            TaskCfg { priority: 2, partition: 1, kind: KIND_PERIODIC, offset: 0, period: 1000000, deadline: 1000000, budget: 150000, mit_policy: MIT_DEFER, fpu: false }, // part1.log
            TaskCfg { priority: 4, partition: 1, kind: KIND_SPORADIC, offset: 0, period: 375000, deadline: 375000, budget: 12500, mit_policy: MIT_DEFER, fpu: false }, // part1.pulse
            TaskCfg { priority: 3, partition: 2, kind: KIND_PERIODIC, offset: 0, period: 625000, deadline: 625000, budget: 20000, mit_policy: MIT_DEFER, fpu: true }, // part2.filter
            TaskCfg { priority: 1, partition: 2, kind: KIND_PERIODIC, offset: 0, period: 2500000, deadline: 2500000, budget: 12500, mit_policy: MIT_DEFER, fpu: false }, // part2.sampler
        ],
        resources: [
            ResourceCfg { ceiling: 7, partition: 0 }, // part0.state
            ResourceCfg { ceiling: 7, partition: 0 }, // part0.in_cs
            ResourceCfg { ceiling: 3, partition: 2 }, // part2.stats
        ],
        access: [
            [true, true, false],
            [false, false, false],
            [true, true, false],
            [false, false, false],
            [false, false, false],
            [false, false, true],
            [false, false, true],
        ],
        partitions: [
            PartitionCfg { level: 0, fault_response: RESP_RESTART_PARTITION, overrun_response: RESP_RECORD_AND_CONTINUE, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part0
            PartitionCfg { level: 2, fault_response: RESP_STOP_PARTITION, overrun_response: RESP_END_JOB, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part1
            PartitionCfg { level: 1, fault_response: RESP_RESTART_PARTITION, overrun_response: RESP_END_JOB, deadline_response: RESP_RECORD_ONLY, mit_threshold: 10 }, // part2
        ],
        operating_duration: 5000000,
        slot_release: [0, 3, 6, 9, 12, 15, 18],
        slot_deadline: [1, 4, 7, 10, 13, 16, 19],
        slot_budget: [2, 5, 8, 11, 14, 17, 20],
        slot_count: NS as u8,
    }
}

struct SeqHw {
    now: u64,
    cycles: u32,
}

impl KernelArch for SeqHw {
    fn apply(&mut self, _a: Action) {}
    fn svc_clear_pending(&mut self) {}
    fn stacking_fault_discard(&mut self) {}
    fn copy_in(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn copy_out(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn now(&self) -> u64 {
        self.now
    }
    fn cycles(&self) -> u32 {
        self.cycles
    }
    fn boot_checks(&self, _expect: &BootExpect) -> u32 {
        0
    }
    fn boot_info(&self) -> u32 {
        0
    }
}

/// The demo's tables as far as the entry cores read them: the dispatch
/// vectors 36 to 42 in Task order, the time base on vector 25, `pulse`'s
/// source on vector 26, the stack regions of the demo's layout, no EasyDMA
/// channel, Endpoint or signal.

struct SeqTables;

const SEQ_RAM: [u32; 3] = [0x2000_8000, 0x2001_0000, 0x2001_8000];
const SEQ_STACK: u32 = 4096;

impl crate::arch::cm4::entry::Tables for SeqTables {
    fn binding(&self, n: u16) -> crate::arch::Binding {
        if n == 25 {
            crate::arch::Binding::Kernel
        } else if n >= 36 && n <= 42 {
            crate::arch::Binding::Dispatch((n - 36) as u8)
        } else if n == 26 {
            crate::arch::Binding::Intake { task: 4, partition: 1 }
        } else {
            crate::arch::Binding::Unbound
        }
    }
    fn dispatch_vector(&self, t: u8) -> u16 {
        36 + t as u16
    }
    fn intake_vector(&self, t: u8) -> Option<u16> {
        if t == 4 { Some(26) } else { None }
    }
    fn stack_top(&self, p: u8) -> u32 {
        if (p as usize) < 3 { SEQ_RAM[p as usize] + SEQ_STACK } else { 0 }
    }
    fn stack_bottom(&self, p: u8) -> u32 {
        if (p as usize) < 3 { SEQ_RAM[p as usize] } else { 0 }
    }
    fn task_entry_address(&self, _t: u8) -> u32 {
        0x0002_0101
    }
    fn irq_count(&self) -> u16 {
        48
    }
    fn config_checksum(&self) -> u32 {
        0
    }
    fn layout_checksum(&self) -> u32 {
        0
    }
    fn timer_vector(&self) -> u16 {
        25
    }
    fn priority_bits(&self) -> u8 {
        3
    }
    fn boot_expect(&self) -> BootExpect {
        BootExpect { priority_bits: 3, cpuid: 0x410F_C241, hfclk_xtal: true, fpu_needed: true }
    }
    fn fp_flush_to_zero(&self) -> bool {
        false
    }
    fn tick_hz(&self) -> u64 {
        16_000_000
    }
    fn dma_count(&self) -> usize {
        0
    }
    fn dma(&self, _i: usize) -> crate::arch::DmaCfg {
        crate::arch::DmaCfg { partition: 0xFF, ptr: 0, maxcnt: 0, stops: [0, 0], lists: [0, 0], shorts: 0 }
    }
    fn endpoint_count(&self) -> usize {
        0
    }
    fn endpoint(&self, _i: usize) -> crate::arch::EndpointCfg {
        crate::arch::EndpointCfg { capacity: 0, payload: 0, roles: 0, tasks: [0xFF; 4], partitions: [0xFF; 4], release: [false; 4], storage: 0, validates: [[false; 4]; 4] }
    }
    fn endpoint_storage(&self) -> (u32, u32) {
        (0, 0)
    }
    fn signal_count(&self) -> usize {
        0
    }
    fn signal(&self, _i: usize) -> crate::arch::SignalCfg {
        crate::arch::SignalCfg { partition: 0xFF, task: 0xFF }
    }
}

type SeqKernel = crate::arch::Bound<7, 3, 3, 6, 23, 32>;

const LOG: u8 = 3;
const PULSE: u8 = 4;
const FILTER: u8 = 5;

/// The Kernel after `log` (part1, Priority 2) was dispatched from the idle
/// activity; and `log`'s plan. (The first half of `preempted_once`, its own
/// function since 2026-12-28.)
fn log_dispatched() -> (SeqKernel, SeqHw, ArchState, DispatchPlan) {
    let mut cfg = config();
    cfg.tasks[0].offset = 200_000;
    cfg.tasks[2].offset = 400_000;
    cfg.tasks[6].offset = 300_000;
    cfg.tasks[FILTER as usize].offset = 10_000;
    let no_window = Interval { base: 0, size_log2: 5 };
    let part = |code: u32, ram: u32| crate::logic::mpu::PartitionLayout {
        code: Interval { base: code, size_log2: 15 },
        code_srd: 0,
        ram: Interval { base: ram, size_log2: 15 },
        ram_srd: 0,
        stack_size: SEQ_STACK,
        windows: [no_window; 5],
        window_count: 0,
        windows_ro: [false; 5],
    };
    let layout = crate::logic::mpu::Layout {
        kernel_flash: Interval { base: 0x0000_0000, size_log2: 16 },
        shared_code: Interval { base: 0x0001_0000, size_log2: 16 },
        kernel_ram: Interval { base: 0x2000_0000, size_log2: 15 },
        kernel_windows: [Interval { base: 0xE000_0000, size_log2: 20 }, no_window, no_window, no_window, no_window, no_window, no_window, no_window],
        kernel_window_count: 1,
        partitions: [part(0x0002_0000, SEQ_RAM[0]), part(0x0002_8000, SEQ_RAM[1]), part(0x0003_0000, SEQ_RAM[2])],
    };
    let mut k: SeqKernel = crate::arch::Bound { cfg, kernel: crate::arch::placeholder_kernel(), layout, views: [crate::arch::placeholder_view(), crate::arch::placeholder_view(), crate::arch::placeholder_view()] };
    assert!(k.validate());
    k.init();
    let mut hw = SeqHw { now: 0, cycles: 0 };
    let mut state = ArchState::new();
    // The stack floors as `boot_core` sets them.
    state.floor[0] = SEQ_RAM[0] + SEQ_STACK;
    state.floor[1] = SEQ_RAM[1] + SEQ_STACK;
    state.floor[2] = SEQ_RAM[2] + SEQ_STACK;
    state.booted = true;
    assert!(!start_core(&mut k, &mut hw, &SeqTables, &mut state));
    // The time base at instant 0 releases `log`; its dispatch from the idle activity.
    let (hop, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan_l, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + LOG as u32, 0, 0, 0xFFFF_FFF9);
    assert!(!safe && plan_l.psp != 0 && k.top() == Some(LOG));
    (k, hw, state, plan_l)
}

/// The same, and then `log` was preempted by `filter` (part2, Priority 3)
/// with its stack pointer at `log_psp`; and `filter`'s plan.
fn preempted_once(log_psp: u32) -> (SeqKernel, SeqHw, ArchState, DispatchPlan) {
    let (mut k, mut hw, mut state, _) = log_dispatched();
    // The time base at 10,000 releases `filter`, which preempts `log` at `log_psp`.
    hw.now = 10_000;
    hw.cycles = 10_000;
    let (hop, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan_f, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + FILTER as u32, log_psp, 1, 0xFFFF_FFFD);
    assert!(!safe && plan_f.psp != 0 && k.top() == Some(FILTER) && k.depth() == 2);
    (k, hw, state, plan_f)
}

/// The same, and then `pulse` (part1, Priority 4) was released by its
/// Release_Source; and `filter`'s stack pointer.
fn preempted_twice(log_psp: u32) -> (SeqKernel, SeqHw, ArchState, u32) {
    let (mut k, mut hw, mut state, plan_f) = preempted_once(log_psp);
    // `pulse`'s Release_Source, taken in while `filter` executes.
    hw.now = 10_100;
    hw.cycles = 10_100;
    let (plan_i, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 26, plan_f.psp, plan_f.control, 0xFFFF_FFFD);
    assert!(!safe && plan_i.hop == 0 && k.top() == Some(FILTER) && k.depth() == 2);
    assert!(k.select() == Some(PULSE));
    (k, hw, state, plan_f.psp)
}

/// The chain case: `log` left its stack pointer 16 bytes above the bottom
/// of part1's stack region, so there is no room for `pulse`'s frame under
/// it. The dispatch of `pulse` is part1's stack violation, recorded against
/// `pulse` and answered with part1's fault response (stop the Partition);
/// the Kernel does not enter the safe state, and `filter` of part2 goes on
/// executing. Before 2026-12-04 this entry was a Kernel fault into the safe
/// state.
#[test]
fn a_dispatch_into_an_exhausted_stack_stops_that_partition_only() {
    let (mut k, mut hw, mut state, psp_f) = preempted_twice(SEQ_RAM[1] + 16);
    let before = k.log_len();
    let (plan, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + PULSE as u32, psp_f, 1, 0xFFFF_FFFD);
    assert!(!safe, "not the safe state");
    assert!(!k.safe_state());
    assert_eq!(plan.psp, 0, "no Job is dispatched by this entry");
    assert!(k.partition_stopped(1), "part1 is stopped (its fault response)");
    assert!(!k.partition_stopped(0) && !k.partition_stopped(2));
    assert_eq!(k.top(), Some(FILTER), "the executing Job of part2 is kept");
    assert_eq!(state.current_partition, 2);
    // The stack violation is recorded against `pulse`, in part1.
    let mut found = false;
    let mut i = before;
    while i < k.log_len() {
        if k.log_kind(i) == crate::logic::log::EV_STACK_VIOLATION && k.log_task(i) == PULSE && k.log_partition(i) == 1 {
            found = true;
        }
        assert!(k.log_kind(i) != crate::logic::log::EV_SAFE_STATE && k.log_kind(i) != crate::logic::log::EV_PANIC);
        i += 1;
    }
    assert!(found, "a stack-violation record for pulse in part1");
}

/// The same sequence with room under `log`'s stack pointer: `pulse` is
/// dispatched and nothing is stopped (the control of the test above).
#[test]
fn a_dispatch_with_room_under_the_floor_is_made() {
    let (mut k, mut hw, mut state, psp_f) = preempted_twice(SEQ_RAM[1] + 2048);
    let (plan, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + PULSE as u32, psp_f, 1, 0xFFFF_FFFD);
    assert!(!safe && plan.psp != 0);
    assert!(plan.psp >= SEQ_RAM[1] && plan.psp + 32 <= SEQ_RAM[1] + 2048);
    assert_eq!(k.top(), Some(PULSE));
    assert_eq!(k.depth(), 3);
    assert!(!k.partition_stopped(1));
}

/// The last step of an entry (`entry::hold_core`, 2026-12-16): hardware
/// that answers one pending vector and records the compare.
struct HoldHw {
    base: SeqHw,
    /// The exception number that reads as pending (0: none).
    pending: u16,
    compare: Option<u64>,
}

impl KernelArch for HoldHw {
    fn apply(&mut self, a: Action) {
        match a {
            Action::ArmCompare(at) | Action::RearmCompare(at) => self.compare = Some(at),
            Action::CancelCompare => self.compare = None,
            Action::Pend(n) => self.pending = n,
            _ => {}
        }
    }
    fn svc_clear_pending(&mut self) {}
    fn stacking_fault_discard(&mut self) {}
    fn copy_in(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn copy_out(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn now(&self) -> u64 {
        self.base.now
    }
    fn cycles(&self) -> u32 {
        self.base.cycles
    }
    fn boot_checks(&self, _expect: &BootExpect) -> u32 {
        0
    }
    fn boot_info(&self) -> u32 {
        0
    }
}

impl PendRead for HoldHw {
    fn pending(&self, n: u16) -> bool {
        n == self.pending
    }
}

/// `filter` executes from 10,000 with a Budget of 20,000 cycles (5,000
/// ticks): its Budget event at 15,000 is the earliest, and the next of the
/// others is later. The compare as the dispatch left it.
fn filter_executes() -> (SeqKernel, HoldHw, ArchState, DispatchPlan, u64) {
    let (k, base, state, plan) = preempted_once(SEQ_RAM[1] + 2048);
    let (budget, others) = k.budget_next().unwrap();
    assert_eq!(budget, 15_000);
    assert_eq!(k.next_compare(), Some(budget));
    let others = others.unwrap();
    assert!(others > budget);
    let hw = HoldHw { base, pending: 0, compare: Some(budget) };
    (k, hw, state, plan, others)
}

/// No vector waits: the compare stays armed for the Budget event.
#[test]
fn the_budget_compare_is_kept_where_no_vector_waits() {
    let (k, mut hw, _, _, _) = filter_executes();
    hold_core(&k, &mut hw, &SeqTables, false, false);
    assert_eq!(hw.compare, Some(15_000));
}

/// A vector waits that is taken before `filter` goes on (`pulse`'s, with no
/// Release behind it): the compare is for the earliest of the other events.
#[test]
fn the_budget_compare_waits_for_a_vector_taken_first() {
    let (k, mut hw, _, _, others) = filter_executes();
    hw.pending = 36 + PULSE as u16;
    hold_core(&k, &mut hw, &SeqTables, false, false);
    assert_eq!(hw.compare, Some(others));
    assert_eq!(k.next_compare(), Some(15_000), "the Kernel's event is as it was");
}

/// A pending vector of a Task below `filter`, or `filter`'s own, is not
/// taken before it: nothing waits.
#[test]
fn a_vector_not_above_the_executing_level_holds_nothing() {
    for t in [LOG, FILTER] {
        let (k, mut hw, _, _, _) = filter_executes();
        hw.pending = 36 + t as u16;
        hold_core(&k, &mut hw, &SeqTables, false, false);
        assert_eq!(hw.compare, Some(15_000));
    }
}

/// An entry nested in a dispatch stub's window: that stub's core comes
/// first, whatever the pending bits say.
#[test]
fn the_budget_compare_waits_in_a_stubs_window() {
    let (k, mut hw, _, _, others) = filter_executes();
    hold_core(&k, &mut hw, &SeqTables, true, false);
    assert_eq!(hw.compare, Some(others));
}

/// The waiting vector's own entry dispatches nothing and arms the compare
/// for the Budget event again.
#[test]
fn the_stale_vectors_entry_arms_the_budget_compare_again() {
    let (mut k, mut hw, mut state, plan_f, others) = filter_executes();
    hw.pending = 36 + PULSE as u16;
    hold_core(&k, &mut hw, &SeqTables, false, false);
    assert_eq!(hw.compare, Some(others));
    // The exception entry clears the pending bit (HW-05).
    hw.pending = 0;
    let (plan, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + PULSE as u32, plan_f.psp, plan_f.control, 0xFFFF_FFFD);
    assert!(!safe && plan.psp == 0 && k.top() == Some(FILTER));
    hold_core(&k, &mut hw, &SeqTables, false, true);
    let at = k.next_compare().unwrap();
    assert!(at < others, "the Budget event is the earliest again");
    assert_eq!(hw.compare, Some(at));
}

/// Hardware that keeps whether `pulse`'s source vector (26) is enabled and
/// whether `pulse`'s dispatch vector was pended.
struct MaskHw {
    base: SeqHw,
    enabled: bool,
    pended: bool,
}

impl KernelArch for MaskHw {
    fn apply(&mut self, a: Action) {
        match a {
            Action::Enable(26) => self.enabled = true,
            Action::Disable(26) => self.enabled = false,
            Action::Pend(n) if n == 36 + PULSE as u16 => self.pended = true,
            _ => {}
        }
    }
    fn svc_clear_pending(&mut self) {}
    fn stacking_fault_discard(&mut self) {}
    fn copy_in(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn copy_out(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn now(&self) -> u64 {
        self.base.now
    }
    fn cycles(&self) -> u32 {
        self.base.cycles
    }
    fn boot_checks(&self, _expect: &BootExpect) -> u32 {
        0
    }
    fn boot_info(&self) -> u32 {
        0
    }
}

/// The audit of 2026-12-20 (H6): an event of an interrupt Release_Source
/// after the Operating_Duration (5,000,000 ticks here), before the timer
/// entry of its end is taken, makes no Release and leaves the source's
/// vector disabled (R10.1 with R9.9, DD-06). Until that day the entry
/// enabled the vector again, and a source that stays asserted on a vector
/// taken before the time base's could keep the end's entry from running.
#[test]
fn an_intake_after_the_operating_duration_leaves_its_source_masked() {
    for at in [5_000_001u64, 5_000_000, 6_000_000] {
        let (mut k, base, mut state, plan_f) = preempted_once(SEQ_RAM[1] + 2048);
        let mut hw = MaskHw { base, enabled: true, pended: false };
        hw.base.now = at;
        let (_, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 26, plan_f.psp, plan_f.control, 0xFFFF_FFFD);
        assert!(!safe, "the safe state is the timer entry's to enter");
        assert!(!hw.enabled, "the source's vector is left disabled at {at}");
        assert!(k.source_masked(PULSE), "the source is recorded masked at {at}");
        assert!(!hw.pended, "no Release of `pulse` at {at}");
        // The timer entry of the end then enters the safe state.
        let (_, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
        assert!(safe, "the end of the Operating_Duration at {at}");
    }
}

// ------------------------------------------------ two faults of one Job
//
// The audit of 2026-12-22 (H3). A Job that faults where its exception
// frame does not fit raises two faults at once: its own, and the MemManage
// fault of the entry that cannot stack. The processor enters one handler
// and leaves the other fault pending in SHCSR (which of the two is the
// hardware's: QEMU 9.2 enters MemManage first; for an interrupt's entry
// the nRF52840 was measured to enter the interrupt's handler first,
// 2026-12-03). The handler entered ends the Job; the fault left pending is
// that Job's and must go with it. Until 2026-12-28 it stayed pending and
// was taken on whatever ran next.
//
// The tests below run the real fault core and the real register drivers
// (`drivers::svc_clear_pending`, `drivers::stacking_fault_discard`) over a
// register file that keeps SHCSR and CFSR as the processor does, and then
// let the processor take what is still pending.

const USGFAULTPENDED: u32 = 1 << 12;
const MEMFAULTPENDED: u32 = 1 << 13;
const BUSFAULTPENDED: u32 = 1 << 14;
const SVCALLPENDED: u32 = 1 << 15;
/// The three fault enables the boot sets (bits 16 to 18).
const ENABLES: u32 = 7 << 16;
/// CFSR: MSTKERR (bit 4), PRECISERR with BFARVALID (bits 9 and 15),
/// UNDEFINSTR (bit 16).
const MSTKERR: u32 = 1 << 4;
const PRECISERR: u32 = (1 << 9) | (1 << 15);
const UNDEFINSTR: u32 = 1 << 16;

/// SHCSR and CFSR as the processor keeps them: SHCSR a plain word, CFSR
/// cleared by the bits written (Armv7-M B3.2.13, B3.2.15).
struct FaultRegs {
    shcsr: u32,
    cfsr: u32,
    writes: u32,
}

impl Regs for FaultRegs {
    fn read(&mut self, a: u32) -> u32 {
        if a == addr::SHCSR {
            self.shcsr
        } else if a == addr::CFSR {
            self.cfsr
        } else {
            panic!("a read of {a:#x}")
        }
    }
    fn write(&mut self, a: u32, v: u32) {
        self.writes += 1;
        if a == addr::SHCSR {
            self.shcsr = v;
        } else if a == addr::CFSR {
            self.cfsr &= !v;
        } else {
            panic!("a write of {a:#x}")
        }
    }
    fn write_u8(&mut self, a: u32, _v: u8) {
        panic!("a byte write of {a:#x}")
    }
}

/// The hardware of the entry cores with those two registers behind the
/// calls that reach them on the Target (`Cm4Hw`: the fault status clear of
/// `apply`, and the two drivers).
struct FaultHw {
    base: SeqHw,
    regs: FaultRegs,
}

impl KernelArch for FaultHw {
    fn apply(&mut self, a: Action) {
        if let Action::ClearFaultStatus = a {
            // `hw::clear_fault_status`.
            let v = self.regs.read(addr::CFSR);
            self.regs.write(addr::CFSR, v);
        }
    }
    fn svc_clear_pending(&mut self) {
        drivers::svc_clear_pending(&mut self.regs);
    }
    fn stacking_fault_discard(&mut self) {
        drivers::stacking_fault_discard(&mut self.regs);
    }
    fn copy_in(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn copy_out(&mut self, _dst: u32, _src: u32, _len: u32) -> u32 {
        0
    }
    fn now(&self) -> u64 {
        self.base.now
    }
    fn cycles(&self) -> u32 {
        self.base.cycles
    }
    fn boot_checks(&self, _expect: &BootExpect) -> u32 {
        0
    }
    fn boot_info(&self) -> u32 {
        0
    }
}

/// A fault handler of `arch::cm4` (`mem_manage`, `bus_fault`,
/// `usage_fault`) for a fault taken from a Job: the status is cleared, then
/// the core runs. Returns whether the core asks for the safe state.
fn fault_handler(k: &mut SeqKernel, hw: &mut FaultHw, state: &mut ArchState, kind: u8) -> bool {
    hw.apply(Action::ClearFaultStatus);
    let (_, safe) = fault_core(k, hw, &SeqTables, state, kind, false);
    safe
}

/// What the processor does when the handler returns: it takes each fault
/// still pending, lowest exception number first (HW-05), on the context
/// the Kernel resumed. Returns how many it took and whether one of them
/// ended in the safe state.
fn take_what_is_pending(k: &mut SeqKernel, hw: &mut FaultHw, state: &mut ArchState) -> (u32, bool) {
    use crate::logic::log::{EV_BUSFAULT, EV_MEMMANAGE, EV_USAGEFAULT};
    let mut taken = 0;
    for (bit, kind) in [(MEMFAULTPENDED, EV_MEMMANAGE), (BUSFAULTPENDED, EV_BUSFAULT), (USGFAULTPENDED, EV_USAGEFAULT)] {
        if hw.regs.shcsr & bit != 0 {
            hw.regs.shcsr &= !bit;
            taken += 1;
            if fault_handler(k, hw, state, kind) {
                return (taken, true);
            }
        }
    }
    (taken, false)
}

/// The pairs: the handler entered (its event kind), the fault left pending
/// behind it, and the status the two faults set.
fn pairs() -> [(u8, u32, u32); 4] {
    use crate::logic::log::{EV_BUSFAULT, EV_MEMMANAGE, EV_USAGEFAULT};
    [
        // An undefined instruction, MemManage entered first (QEMU) or the UsageFault.
        (EV_MEMMANAGE, USGFAULTPENDED, MSTKERR | UNDEFINSTR),
        (EV_USAGEFAULT, MEMFAULTPENDED, MSTKERR | UNDEFINSTR),
        // A bus error, in both orders.
        (EV_MEMMANAGE, BUSFAULTPENDED, MSTKERR | PRECISERR),
        (EV_BUSFAULT, MEMFAULTPENDED, MSTKERR | PRECISERR),
    ]
}

/// `log` of part1 executes alone and faults with no room for the frame.
/// The handler entered stops part1 (its fault response); nothing is left
/// pending, so nothing is taken on the idle activity, and the Kernel does
/// not enter the safe state. Until 2026-12-28 the second fault was taken
/// with no Job executing: the Kernel's fault, and the safe state.
#[test]
fn a_second_fault_of_an_ended_job_is_discarded_with_no_job_below() {
    for (entered, pending, status) in pairs() {
        let (mut k, base, mut state, _) = log_dispatched();
        let mut hw = FaultHw { base, regs: FaultRegs { shcsr: ENABLES | pending, cfsr: status, writes: 0 } };
        let before = k.log_len();
        assert!(!fault_handler(&mut k, &mut hw, &mut state, entered), "the first fault is part1's (handler {entered})");
        assert!(k.partition_stopped(1) && k.depth() == 0);
        assert_eq!(hw.regs.shcsr, ENABLES, "no fault is pending and the enables are kept (handler {entered})");
        assert_eq!(hw.regs.cfsr, 0, "no status is left (handler {entered})");
        let (taken, safe) = take_what_is_pending(&mut k, &mut hw, &mut state);
        assert_eq!(taken, 0);
        assert!(!safe && !k.safe_state(), "not the safe state (handler {entered})");
        // One fault record, of `log` in part1; none of the Kernel's.
        let mut faults = 0;
        let mut i = before;
        while i < k.log_len() {
            let kind = k.log_kind(i);
            if kind >= crate::logic::log::EV_MEMMANAGE && kind <= crate::logic::log::EV_HARDFAULT {
                faults += 1;
                assert!(kind == entered && k.log_task(i) == LOG && k.log_partition(i) == 1);
            }
            assert!(kind != crate::logic::log::EV_SAFE_STATE);
            i += 1;
        }
        assert_eq!(faults, 1);
    }
}

/// `filter` of part2 executes above `log` of part1 and faults with no room
/// for the frame. The handler entered restarts part2; `log` is resumed and
/// is charged nothing. Until 2026-12-28 the second fault was taken on
/// `log`'s context and answered with part1's fault response.
#[test]
fn a_second_fault_of_an_ended_job_is_not_charged_to_the_job_below() {
    for (entered, pending, status) in pairs() {
        let (mut k, base, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
        let mut hw = FaultHw { base, regs: FaultRegs { shcsr: ENABLES | pending, cfsr: status, writes: 0 } };
        assert!(!fault_handler(&mut k, &mut hw, &mut state, entered));
        assert_eq!(k.top(), Some(LOG), "`log` is resumed (handler {entered})");
        assert_eq!((hw.regs.shcsr, hw.regs.cfsr), (ENABLES, 0));
        let (taken, safe) = take_what_is_pending(&mut k, &mut hw, &mut state);
        assert_eq!(taken, 0);
        assert!(!safe && !k.safe_state());
        assert!(!k.partition_stopped(1), "part1 is not stopped (handler {entered})");
        assert_eq!(k.top(), Some(LOG));
    }
}

/// A fault of a Job whose frame was stacked leaves nothing pending and one
/// status to clear, which the handler has cleared: the two drivers write
/// nothing. And a pending SVCall of the ended Job is dropped with the
/// faults (audit finding 4, 2026-11-13), the enables kept.
#[test]
fn a_single_fault_writes_nothing_more_and_a_pending_svcall_goes_too() {
    let (mut k, base, mut state, _) = log_dispatched();
    let mut hw = FaultHw { base, regs: FaultRegs { shcsr: ENABLES, cfsr: UNDEFINSTR, writes: 0 } };
    assert!(!fault_handler(&mut k, &mut hw, &mut state, crate::logic::log::EV_USAGEFAULT));
    assert_eq!((hw.regs.shcsr, hw.regs.cfsr), (ENABLES, 0));
    assert_eq!(hw.regs.writes, 1, "the handler's clear of the status and no other write");

    let (mut k, base, mut state, _) = log_dispatched();
    let mut hw = FaultHw { base, regs: FaultRegs { shcsr: ENABLES | SVCALLPENDED | USGFAULTPENDED, cfsr: MSTKERR | UNDEFINSTR, writes: 0 } };
    assert!(!fault_handler(&mut k, &mut hw, &mut state, crate::logic::log::EV_MEMMANAGE));
    assert_eq!((hw.regs.shcsr, hw.regs.cfsr), (ENABLES, 0));
}

/// The case of 2026-12-03 (K-27), which the change of 2026-12-28 must keep:
/// an interrupt arrives where `log`'s stack has no room for the frame, the
/// interrupt's handler is entered first and MemManage is pending behind it
/// with its status not yet cleared by any handler. The intake reports
/// part1's stack violation and ends the Job; the pending fault and its
/// status are discarded.
#[test]
fn a_stacking_fault_behind_an_interrupts_entry_is_discarded_with_its_status() {
    let (mut k, base, mut state, _) = log_dispatched();
    let mut hw = FaultHw { base, regs: FaultRegs { shcsr: ENABLES | MEMFAULTPENDED, cfsr: MSTKERR, writes: 0 } };
    hw.base.now = 100;
    hw.base.cycles = 100;
    // `pulse`'s source (vector 26), taken with `log`'s stack pointer below its stack region.
    let (plan, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 26, SEQ_RAM[1] - 16, 1, 0xFFFF_FFFD);
    assert!(!safe && plan.psp == 0);
    assert!(k.partition_stopped(1) && k.depth() == 0);
    assert_eq!((hw.regs.shcsr, hw.regs.cfsr), (ENABLES, 0));
    let (taken, safe) = take_what_is_pending(&mut k, &mut hw, &mut state);
    assert!(taken == 0 && !safe && !k.safe_state());
}
