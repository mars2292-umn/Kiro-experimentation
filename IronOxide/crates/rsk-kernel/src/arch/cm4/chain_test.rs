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
use super::entry::{epilogue_core, fault_core, hold_core, irq_entry_core, start_core, svc_core, timer_core, Action, DispatchPlan, KernelArch, PendRead, Tables};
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
        crate::arch::DmaCfg { partition: 0xFF, ptr: 0, maxcnt: 0, stops: [0, 0], lists: [0, 0], shorts: 0, pins: [0, 0] }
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
    log_dispatched_with(200_000)
}

/// The same with `control`'s first Release at `control_offset` (its own
/// parameter since 2026-12-28; `log_dispatched` is the case 200,000).
fn log_dispatched_with(control_offset: u64) -> (SeqKernel, SeqHw, ArchState, DispatchPlan) {
    let mut cfg = config();
    cfg.tasks[0].offset = control_offset;
    cfg.tasks[2].offset = 400_000;
    cfg.tasks[6].offset = 300_000;
    cfg.tasks[FILTER as usize].offset = 10_000;
    let (mut k, mut hw, mut state) = started(cfg);
    // The time base at instant 0 releases `log`; its dispatch from the idle activity.
    let (hop, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan_l, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + LOG as u32, 0, 0, 0xFFFF_FFF9);
    assert!(!safe && plan_l.psp != 0 && k.top() == Some(LOG));
    (k, hw, state, plan_l)
}

/// The Kernel of configuration `cfg` on the layout of these tests, after
/// its start, at instant 0 with no Release taken in yet. (The first half
/// of `log_dispatched_with`, its own function since 2026-12-29.)
fn started(cfg: Config<NT, NR, NP>) -> (SeqKernel, SeqHw, ArchState) {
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
    (k, hw, state)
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

// ---------------------------------------------------------------------
// A rejected-message report behind a re-initialization of its Endpoint
// (the audit of 2026-12-22, H6; R42.4, R14.9).

/// The demo's tables with one Endpoint: three roles as the demo's
/// `triangle` binds them, `control` of part0 (role 0), `log` of part1
/// (role 1) and `filter` of part2 (role 2), one message of 8 bytes per
/// channel; `filter` declares a validation function for what it receives
/// from `log` (level C to level B, the upward edge of R42.4).
struct EpTables;

const CONTROL: u8 = 0;
const R_CONTROL: u32 = 0;
const R_LOG: u32 = 1;
const R_FILTER: u32 = 2;

impl Tables for EpTables {
    fn binding(&self, n: u16) -> crate::arch::Binding {
        SeqTables.binding(n)
    }
    fn dispatch_vector(&self, t: u8) -> u16 {
        SeqTables.dispatch_vector(t)
    }
    fn intake_vector(&self, t: u8) -> Option<u16> {
        SeqTables.intake_vector(t)
    }
    fn stack_top(&self, p: u8) -> u32 {
        SeqTables.stack_top(p)
    }
    fn stack_bottom(&self, p: u8) -> u32 {
        SeqTables.stack_bottom(p)
    }
    fn task_entry_address(&self, t: u8) -> u32 {
        SeqTables.task_entry_address(t)
    }
    fn irq_count(&self) -> u16 {
        SeqTables.irq_count()
    }
    fn config_checksum(&self) -> u32 {
        SeqTables.config_checksum()
    }
    fn layout_checksum(&self) -> u32 {
        SeqTables.layout_checksum()
    }
    fn timer_vector(&self) -> u16 {
        SeqTables.timer_vector()
    }
    fn priority_bits(&self) -> u8 {
        SeqTables.priority_bits()
    }
    fn boot_expect(&self) -> BootExpect {
        SeqTables.boot_expect()
    }
    fn fp_flush_to_zero(&self) -> bool {
        SeqTables.fp_flush_to_zero()
    }
    fn tick_hz(&self) -> u64 {
        SeqTables.tick_hz()
    }
    fn dma_count(&self) -> usize {
        0
    }
    fn dma(&self, i: usize) -> crate::arch::DmaCfg {
        SeqTables.dma(i)
    }
    fn endpoint_count(&self) -> usize {
        1
    }
    fn endpoint(&self, _i: usize) -> crate::arch::EndpointCfg {
        let mut validates = [[false; 4]; 4];
        validates[R_FILTER as usize][R_LOG as usize] = true;
        crate::arch::EndpointCfg {
            capacity: 1,
            payload: 8,
            roles: 3,
            tasks: [CONTROL, LOG, FILTER, 0xFF],
            partitions: [0, 1, 2, 0xFF],
            release: [false; 4],
            storage: 0,
            validates,
        }
    }
    fn endpoint_storage(&self) -> (u32, u32) {
        (0x2000_4000, 256)
    }
    fn signal_count(&self) -> usize {
        0
    }
    fn signal(&self, i: usize) -> crate::arch::SignalCfg {
        SeqTables.signal(i)
    }
}

/// One supervisor call of the executing Job on `EpTables`, and the unwind
/// of every level the call ended, as the stub runs it. Returns the reply
/// word.
fn svc(k: &mut SeqKernel, hw: &mut SeqHw, state: &mut ArchState, number: u8, r0: u32, r1: u32, r2: u32) -> u32 {
    let mut frame = [r0, r1, r2, 0, 0, 0, 0, 0];
    let (mut hop, safe) = svc_core(k, hw, &EpTables, state, &mut frame, number);
    assert!(!safe, "not the safe state (supervisor call {number})");
    let mut rounds = 0;
    while hop != 0 {
        let ((_, _, _, next), safe) = epilogue_core(k, hw, &EpTables, state, hop);
        assert!(!safe);
        hop = next;
        rounds += 1;
        assert!(rounds <= 8);
    }
    frame[0]
}

/// The request word of a send or a receive of role `role` with role `peer`.
fn ep_word(role: u32, peer: u32) -> u32 {
    role << 8 | peer << 12
}

/// The report word of a message of role `from` that role `role` rejected.
fn rejection(role: u32, from: u32) -> u32 {
    1 | role << 16 | from << 20
}

/// The report word of a Protocol violation of role `role`.
fn violation(role: u32) -> u32 {
    2 | role << 16
}

/// How many events of `kind` the log holds from index `from` on.
fn events(k: &SeqKernel, from: usize, kind: u8) -> usize {
    let mut n = 0;
    let mut i = from;
    while i < k.log_len() {
        if k.log_kind(i) == kind {
            n += 1;
        }
        i += 1;
    }
    n
}

/// `log` sent one message to `filter`, `filter` preempted it and received
/// the message: `filter` executes with the message in its hands (its
/// validation function is running), `log` is preempted below it. Returns
/// also `filter`'s stack pointer.
fn filter_validating() -> (SeqKernel, SeqHw, ArchState, u32) {
    use super::entry::{ENDPOINT_OK, SVC_RECV, SVC_SEND};
    let (mut k, mut hw, mut state, _) = log_dispatched_with(10_200);
    assert_eq!(svc(&mut k, &mut hw, &mut state, SVC_SEND, ep_word(R_LOG, R_FILTER), SEQ_RAM[1] + 0x2000, 8), ENDPOINT_OK);
    hw.now = 10_000;
    hw.cycles = 10_000;
    let (hop, safe) = timer_core(&mut k, &mut hw, &EpTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan_f, safe) = irq_entry_core(&mut k, &mut hw, &EpTables, &mut state, 36 + FILTER as u32, SEQ_RAM[1] + 2048, 1, 0xFFFF_FFFD);
    assert!(!safe && plan_f.psp != 0 && k.top() == Some(FILTER) && k.depth() == 2);
    assert_eq!(svc(&mut k, &mut hw, &mut state, SVC_RECV, ep_word(R_FILTER, R_LOG), SEQ_RAM[2] + 0x2000, 8), ENDPOINT_OK);
    (k, hw, state, plan_f.psp)
}

/// H6 as the audit ran it: while `filter` (part2, level B) validates a
/// message of `log` (part1, level C), `pulse` of part1 preempts it and
/// panics. part1 is stopped (its fault response), which re-initializes the
/// Endpoint. `filter` then finds the message invalid and reports it, as
/// the Endpoint_Library must (R42.4). The report concerns a session of the
/// Endpoint that is over: it changes nothing, `filter` goes on, and its
/// next operation reports the peer-state change (R42.3). Until 2026-12-28
/// the report was API misuse of `filter` and part2 was restarted: a fault
/// of the lower Partition imposed the higher one's fault response (R14.9).
#[test]
fn a_rejection_behind_the_senders_fault_is_void_and_the_receiver_goes_on() {
    use super::entry::{ENDPOINT_PEER, SVC_PANIC, SVC_RECV, SVC_VIOLATION};
    use crate::logic::log::{EV_API_MISUSE, EV_MESSAGE_REJECTED, EV_PANIC, EV_PARTITION_RESTART, EV_PARTITION_STOP};
    let (mut k, mut hw, mut state, psp_f) = filter_validating();
    // `pulse`'s Release_Source while `filter` validates; its dispatch; its panic.
    hw.now = 10_100;
    hw.cycles = 10_100;
    let (plan_i, safe) = irq_entry_core(&mut k, &mut hw, &EpTables, &mut state, 26, psp_f, 1, 0xFFFF_FFFD);
    assert!(!safe && plan_i.hop == 0);
    let (plan_p, safe) = irq_entry_core(&mut k, &mut hw, &EpTables, &mut state, 36 + PULSE as u32, psp_f, 1, 0xFFFF_FFFD);
    assert!(!safe && plan_p.psp != 0 && k.top() == Some(PULSE));
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_PANIC, 0, 0, 0);
    assert!(k.partition_stopped(1), "part1 is stopped");
    assert_eq!(k.top(), Some(FILTER), "`filter` is resumed");
    assert_eq!(events(&k, before, EV_PANIC), 1);
    assert_eq!(events(&k, before, EV_PARTITION_STOP), 1);
    // `filter` reports the message it was validating.
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, rejection(R_FILTER, R_LOG), 0, 0);
    assert_eq!(events(&k, before, EV_API_MISUSE), 0, "not API misuse of `filter`");
    assert_eq!(events(&k, before, EV_PARTITION_RESTART), 0, "part2 is not restarted");
    assert_eq!(events(&k, before, EV_MESSAGE_REJECTED), 0, "and nothing is charged to the stopped Partition a second time");
    assert_eq!(k.log_len(), before, "the report records nothing");
    assert_eq!(k.top(), Some(FILTER), "`filter` goes on");
    assert!(!k.partition_stopped(2) && !k.partition_stopped(0));
    // Its next operation on the Endpoint reports the peer-state change, once.
    assert_eq!(svc(&mut k, &mut hw, &mut state, SVC_RECV, ep_word(R_FILTER, R_LOG), SEQ_RAM[2] + 0x2000, 8), ENDPOINT_PEER);
    assert_eq!(k.top(), Some(FILTER));
}

/// The other way to the same state: while `filter` validates, `control`
/// (part0, role 0 of the same Endpoint) preempts it and reports a Protocol
/// violation of its own role, which re-initializes the Endpoint with no
/// fault response. `filter`'s report of the message is void as above.
#[test]
fn a_rejection_behind_another_roles_violation_report_is_void() {
    use super::entry::{ENDPOINT_PEER, SVC_JOB_END, SVC_RECV, SVC_VIOLATION};
    use crate::logic::log::{EV_API_MISUSE, EV_PARTITION_RESTART, EV_PROTOCOL_VIOLATION};
    let (mut k, mut hw, mut state, psp_f) = filter_validating();
    // The time base at 10,200 releases `control`, which preempts `filter`.
    hw.now = 10_200;
    hw.cycles = 10_200;
    let (hop, safe) = timer_core(&mut k, &mut hw, &EpTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan_c, safe) = irq_entry_core(&mut k, &mut hw, &EpTables, &mut state, 36 + CONTROL as u32, psp_f, 1, 0xFFFF_FFFD);
    assert!(!safe && plan_c.psp != 0 && k.top() == Some(CONTROL));
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, violation(R_CONTROL), 0, 0);
    assert_eq!(events(&k, before, EV_PROTOCOL_VIOLATION), 1);
    svc(&mut k, &mut hw, &mut state, SVC_JOB_END, 0, 0, 0);
    assert_eq!(k.top(), Some(FILTER), "`filter` is resumed");
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, rejection(R_FILTER, R_LOG), 0, 0);
    assert_eq!(events(&k, before, EV_API_MISUSE), 0, "not API misuse of `filter`");
    assert_eq!(events(&k, before, EV_PARTITION_RESTART), 0, "part2 is not restarted");
    assert_eq!(k.log_len(), before);
    assert_eq!(k.top(), Some(FILTER));
    assert!(!k.partition_stopped(1), "and part1 is as it was");
    assert_eq!(svc(&mut k, &mut hw, &mut state, SVC_RECV, ep_word(R_FILTER, R_LOG), SEQ_RAM[2] + 0x2000, 8), ENDPOINT_PEER);
}

/// What the change must keep (K-18, R42.4). A report with nothing
/// delivered and no peer-state change waiting is API misuse of the caller;
/// so is one over an edge the role does not validate, whatever is waiting;
/// and a report behind a delivery is the fault of the sending Partition.
#[test]
fn a_forged_rejection_is_still_api_misuse_and_a_true_one_still_the_senders_fault() {
    use super::entry::{ENDPOINT_OK, SVC_RECV, SVC_SEND, SVC_VIOLATION};
    use crate::logic::log::{EV_API_MISUSE, EV_MESSAGE_REJECTED, EV_PARTITION_RESTART, EV_PARTITION_STOP};
    // A true report: the message was delivered and nothing happened since.
    let (mut k, mut hw, mut state, _) = filter_validating();
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, rejection(R_FILTER, R_LOG), 0, 0);
    assert_eq!(events(&k, before, EV_MESSAGE_REJECTED), 1);
    assert_eq!(events(&k, before, EV_PARTITION_STOP), 1);
    assert!(k.partition_stopped(1) && !k.partition_stopped(2));
    assert_eq!(k.top(), Some(FILTER));
    assert_eq!(events(&k, before, EV_API_MISUSE), 0);

    // Nothing delivered, nothing waiting: `filter` executes and reports at once.
    let (mut k, mut hw, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, rejection(R_FILTER, R_LOG), 0, 0);
    assert_eq!(events(&k, before, EV_API_MISUSE), 1, "API misuse of `filter`");
    assert_eq!(events(&k, before, EV_PARTITION_RESTART), 1, "part2's fault response");
    assert!(!k.partition_stopped(1));

    // An edge the role does not validate, with a peer-state change waiting:
    // `log` reports against `filter` after `filter`'s own violation report
    // re-initialized the Endpoint. (`log` executes alone.)
    let (mut k, mut hw, mut state, _) = log_dispatched();
    assert_eq!(svc(&mut k, &mut hw, &mut state, SVC_SEND, ep_word(R_LOG, R_FILTER), SEQ_RAM[1] + 0x2000, 8), ENDPOINT_OK);
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, violation(R_LOG), 0, 0);
    let before = k.log_len();
    svc(&mut k, &mut hw, &mut state, SVC_VIOLATION, rejection(R_LOG, R_FILTER), 0, 0);
    assert_eq!(events(&k, before, EV_API_MISUSE), 1, "API misuse of `log`");
    assert!(k.partition_stopped(1), "part1's fault response");
    assert!(!k.partition_stopped(2));
    let _ = SVC_RECV;
}

// ---------------------------------------------------------------------
// Pin selection through the EasyDMA register-write service (the audit of
// 2026-12-22, H7; R15.8, R17.8).

/// The demo's tables with two EasyDMA channels, each of a serial
/// peripheral of its own: channel 0 of part2 (window 0x4000_3000), which
/// declares the pins P0.14, P0.15, P0.16 and P1.02, and channel 1 of part1
/// (window 0x4000_4000), which declares P1.10.
struct PinTables;

const PIN_WINDOWS: [u32; 2] = [0x4000_3000, 0x4000_4000];
const PINS_PART2: [u32; 2] = [1 << 14 | 1 << 15 | 1 << 16, 1 << 2];
const PINS_PART1: [u32; 2] = [0, 1 << 10];
const PSEL_SCK: u32 = 0x508;
const PSEL_MOSI: u32 = 0x50C;
const PSEL_MISO: u32 = 0x510;
const PSEL_CSN: u32 = 0x514;

impl Tables for PinTables {
    fn binding(&self, n: u16) -> crate::arch::Binding {
        SeqTables.binding(n)
    }
    fn dispatch_vector(&self, t: u8) -> u16 {
        SeqTables.dispatch_vector(t)
    }
    fn intake_vector(&self, t: u8) -> Option<u16> {
        SeqTables.intake_vector(t)
    }
    fn stack_top(&self, p: u8) -> u32 {
        SeqTables.stack_top(p)
    }
    fn stack_bottom(&self, p: u8) -> u32 {
        SeqTables.stack_bottom(p)
    }
    fn task_entry_address(&self, t: u8) -> u32 {
        SeqTables.task_entry_address(t)
    }
    fn irq_count(&self) -> u16 {
        SeqTables.irq_count()
    }
    fn config_checksum(&self) -> u32 {
        SeqTables.config_checksum()
    }
    fn layout_checksum(&self) -> u32 {
        SeqTables.layout_checksum()
    }
    fn timer_vector(&self) -> u16 {
        SeqTables.timer_vector()
    }
    fn priority_bits(&self) -> u8 {
        SeqTables.priority_bits()
    }
    fn boot_expect(&self) -> BootExpect {
        SeqTables.boot_expect()
    }
    fn fp_flush_to_zero(&self) -> bool {
        SeqTables.fp_flush_to_zero()
    }
    fn tick_hz(&self) -> u64 {
        SeqTables.tick_hz()
    }
    fn endpoint_count(&self) -> usize {
        SeqTables.endpoint_count()
    }
    fn endpoint(&self, i: usize) -> crate::arch::EndpointCfg {
        SeqTables.endpoint(i)
    }
    fn endpoint_storage(&self) -> (u32, u32) {
        SeqTables.endpoint_storage()
    }
    fn signal_count(&self) -> usize {
        SeqTables.signal_count()
    }
    fn signal(&self, i: usize) -> crate::arch::SignalCfg {
        SeqTables.signal(i)
    }
    fn dma_count(&self) -> usize {
        2
    }
    fn dma(&self, i: usize) -> crate::arch::DmaCfg {
        let (partition, pins) = if i == 0 { (2, PINS_PART2) } else { (1, PINS_PART1) };
        let w = PIN_WINDOWS[i.min(1)];
        crate::arch::DmaCfg { partition, ptr: w + 0x534, maxcnt: w + 0x538, stops: [w + 0x014, 0], lists: [w + 0x540, 0], shorts: w + 0x200, pins }
    }
}

/// A hardware double that keeps the register writes of the service.
struct WriteHw {
    writes: [(u32, u32); 8],
    count: usize,
}

impl WriteHw {
    fn new() -> WriteHw {
        WriteHw { writes: [(0, 0); 8], count: 0 }
    }
    fn written(&self) -> &[(u32, u32)] {
        &self.writes[..self.count]
    }
}

impl KernelArch for WriteHw {
    fn apply(&mut self, a: Action) {
        if let Action::DmaWrite(reg, value) = a {
            self.writes[self.count] = (reg, value);
            self.count += 1;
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
        10_050
    }
    fn cycles(&self) -> u32 {
        10_050
    }
    fn boot_checks(&self, _expect: &BootExpect) -> u32 {
        0
    }
    fn boot_info(&self) -> u32 {
        0
    }
}

/// One register write of the executing Job through the service (supervisor
/// call 6 with bit 31 of its first word set), on `PinTables`, and the
/// unwind of every level the call ended. Returns whether the reply says
/// "written".
fn pin_write(k: &mut SeqKernel, hw: &mut WriteHw, state: &mut ArchState, channel: u32, offset: u32, value: u32) -> bool {
    use super::entry::SVC_DMA;
    let mut frame = [0x8000_0000 | channel, offset, value, 0, 0, 0, 0, 0];
    let (mut hop, safe) = svc_core(k, hw, &PinTables, state, &mut frame, SVC_DMA);
    assert!(!safe, "not the safe state");
    let mut rounds = 0;
    while hop != 0 {
        let ((_, _, _, next), safe) = epilogue_core(k, hw, &PinTables, state, hop);
        assert!(!safe);
        hop = next;
        rounds += 1;
        assert!(rounds <= 8);
    }
    frame[0] == 0
}

/// R17.8: `filter` of part2 connects the signals of its peripheral to the
/// pins part2 declares, on either port, and disconnects them; the Kernel
/// writes the register and the value asked for, and records nothing.
#[test]
fn a_pin_selection_of_a_declared_pin_or_a_disconnect_is_written() {
    let (mut k, _, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
    let mut hw = WriteHw::new();
    let before = k.log_len();
    let asked = [
        (PSEL_SCK, 14),
        (PSEL_MOSI, 15),
        (PSEL_MISO, 16),
        (PSEL_CSN, 32 + 2),
        (PSEL_SCK, 0xFFFF_FFFF),
        (PSEL_MISO, 0x8000_0000 | 42),
        (PSEL_CSN, 16),
    ];
    for (offset, value) in asked {
        assert!(pin_write(&mut k, &mut hw, &mut state, 0, offset, value), "offset {offset:#x}, value {value:#x}");
    }
    assert_eq!(hw.count, asked.len());
    for (i, (offset, value)) in asked.iter().enumerate() {
        assert_eq!(hw.written()[i], (PIN_WINDOWS[0] + offset, *value));
    }
    assert_eq!(k.log_len(), before);
    assert_eq!(k.top(), Some(FILTER));
}

/// R17.8, H7 as the audit states it: with the value 42 in a pin-selection
/// register `filter` would connect its peripheral to P1.10, which part1
/// declares. The Kernel refuses that value and every other one that names
/// a pin part2 does not declare: a pin of no Partition, the declared pin
/// number on the other port, a declared pin with a reserved bit set. Each
/// refusal writes nothing, is a refused EasyDMA request of part2 (R17.2)
/// and brings part2's fault response; part1 is not touched. Until
/// 2026-12-29 each of these values was written.
#[test]
fn a_pin_selection_of_a_pin_the_partition_does_not_declare_is_refused() {
    use crate::logic::log::{EV_DMA_REJECTED, EV_PARTITION_RESTART, EV_PARTITION_STOP};
    for (offset, value) in [(PSEL_SCK, 32 + 10), (PSEL_MOSI, 13), (PSEL_CSN, 2), (PSEL_MISO, 32 + 14), (PSEL_SCK, 64 + 14), (PSEL_MISO, 0x0100_000E), (PSEL_CSN, 63)] {
        let (mut k, _, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
        let mut hw = WriteHw::new();
        let before = k.log_len();
        assert!(!pin_write(&mut k, &mut hw, &mut state, 0, offset, value), "offset {offset:#x}, value {value:#x}");
        assert!(hw.written().is_empty(), "offset {offset:#x}, value {value:#x}: nothing is written");
        assert_eq!(events(&k, before, EV_DMA_REJECTED), 1);
        assert_eq!(events(&k, before, EV_PARTITION_RESTART), 1, "part2's fault response");
        assert_eq!(events(&k, before, EV_PARTITION_STOP), 0);
        assert!(!k.partition_stopped(1));
        assert_eq!(k.top(), Some(LOG), "`filter` was ended and `log` goes on");
    }
}

/// The rule is the pin-selection registers' alone: the words beside them
/// take any value, as before, and so do the registers the Partition drives
/// a transfer with.
#[test]
fn the_registers_beside_the_pin_selections_take_any_value() {
    let (mut k, _, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
    let mut hw = WriteHw::new();
    let before = k.log_len();
    let asked = [(0x504, 42), (0x518, 42), (0x524, 0x8000_0000), (0x554, 3), (0x010, 1), (0x500, 7)];
    for (offset, value) in asked {
        assert!(pin_write(&mut k, &mut hw, &mut state, 0, offset, value), "offset {offset:#x}");
    }
    assert_eq!(hw.count, asked.len());
    assert_eq!(k.log_len(), before);
}

/// Each Partition has its own pins: `log` of part1 connects its peripheral
/// to P1.10 and is refused P0.14, which part2 declares (part1's fault
/// response is to stop the Partition); and `filter` cannot reach part1's
/// pin through part1's channel either (R17.3).
#[test]
fn each_partition_selects_its_own_pins_through_its_own_channel() {
    use crate::logic::log::{EV_DMA_REJECTED, EV_PARTITION_RESTART};
    let (mut k, _, mut state, _) = log_dispatched();
    let mut hw = WriteHw::new();
    assert!(pin_write(&mut k, &mut hw, &mut state, 1, PSEL_SCK, 32 + 10));
    assert_eq!(hw.written(), [(PIN_WINDOWS[1] + PSEL_SCK, 42)]);
    let before = k.log_len();
    assert!(!pin_write(&mut k, &mut hw, &mut state, 1, PSEL_MOSI, 14));
    assert_eq!(hw.count, 1);
    assert_eq!(events(&k, before, EV_DMA_REJECTED), 1);
    assert!(k.partition_stopped(1) && !k.partition_stopped(2));

    let (mut k, _, mut state, _) = preempted_once(SEQ_RAM[1] + 2048);
    let mut hw = WriteHw::new();
    let before = k.log_len();
    assert!(!pin_write(&mut k, &mut hw, &mut state, 1, PSEL_SCK, 32 + 10));
    assert!(hw.written().is_empty());
    assert_eq!(events(&k, before, EV_DMA_REJECTED), 1);
    assert_eq!(events(&k, before, EV_PARTITION_RESTART), 1);
}

// ---------------------------------------------------------------------------
// The audit of 2026-12-22, H4 (R18.2): a lock served right behind the entry
// that admitted a higher Task.

const SAMPLER: u8 = 6;
/// part2.stats: Ceiling 3, `filter`'s Priority; `sampler` and `filter` may lock it.
const STATS: u32 = 2;

/// `sampler` (part2, Priority 1) executes from instant 0, `filter` (part2,
/// Priority 3) has its first Release at tick 1,000, and no other Periodic
/// Task has a Release before 200,000. Returns also the instant of
/// `sampler`'s Budget event and the earliest of the other events.
fn sampler_executes() -> (SeqKernel, HoldHw, ArchState, u64, u64) {
    let mut cfg = config();
    cfg.tasks[0].offset = 200_000;
    cfg.tasks[2].offset = 400_000;
    cfg.tasks[LOG as usize].offset = 600_000;
    cfg.tasks[FILTER as usize].offset = 1_000;
    let (mut k, base, mut state) = started(cfg);
    let mut hw = HoldHw { base, pending: 0, compare: None };
    let (hop, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
    assert!(hop == 0 && !safe);
    let (plan, safe) = irq_entry_core(&mut k, &mut hw, &SeqTables, &mut state, 36 + SAMPLER as u32, 0, 0, 0xFFFF_FFF9);
    assert!(!safe && plan.psp != 0 && k.top() == Some(SAMPLER));
    let (budget, others) = k.budget_next().unwrap();
    assert!(budget > 1_000, "the Budget event is after `filter`'s Release");
    assert_eq!(others, Some(1_000));
    (k, hw, state, budget, 1_000)
}

/// The time base's entry at tick `at` after `cycles` cycles of the Job.
fn time_base(k: &mut SeqKernel, hw: &mut HoldHw, state: &mut ArchState, at: u64, cycles: u32) {
    hw.base.now = at;
    hw.base.cycles = cycles;
    let (hop, safe) = timer_core(k, hw, &SeqTables, state);
    assert!(hop == 0 && !safe);
    hold_core(k, hw, &SeqTables, false, false);
}

/// The executing Job's lock or unlock of `stats`, with the entry's last step.
fn stats_call(k: &mut SeqKernel, hw: &mut HoldHw, state: &mut ArchState, number: u8) -> u32 {
    let mut frame = [STATS, 0, 0, 0, 0, 0, 0, 0];
    let (hop, safe) = svc_core(k, hw, &SeqTables, state, &mut frame, number);
    assert!(hop == 0 && !safe);
    hold_core(k, hw, &SeqTables, false, false);
    frame[0]
}

/// The order of the finding: the time base's interrupt is taken between
/// `sampler`'s `svc` instruction and its handler. Its entry releases
/// `filter`, pends its vector and disarms `sampler`'s Budget event for the
/// dispatch; the lock, served next, raises the System_Ceiling to `filter`'s
/// Priority, so the vector waits and `sampler` goes on in its
/// Critical_Section. Its Budget event is armed again at the instant it had,
/// and the compare with it; at that instant the Overrun is reported. Until
/// 2026-12-29 the lock wrote BASEPRI and nothing else: no Budget event was
/// armed, and the compare stood at the next event of another Task.
#[test]
fn a_lock_behind_the_release_of_a_higher_task_keeps_the_budget_event() {
    let (mut k, mut hw, mut state, budget, release) = sampler_executes();
    time_base(&mut k, &mut hw, &mut state, release, 400);
    assert_eq!(k.select(), Some(FILTER));
    assert_eq!(hw.pending, 36 + FILTER as u16);
    assert_eq!(k.budget_next(), None, "disarmed for the dispatch");
    // The lock's entry comes before the vector's (the supervisor call is
    // above every dispatch vector).
    assert_eq!(stats_call(&mut k, &mut hw, &mut state, super::entry::SVC_LOCK), 1);
    assert_eq!(k.select(), None, "`filter` is not admitted under the Ceiling");
    assert_eq!(k.top(), Some(SAMPLER));
    assert_eq!(k.budget_next().map(|b| b.0), Some(budget), "the Budget event is armed again, at its instant");
    assert_eq!(k.next_compare(), Some(budget));
    assert_eq!(hw.compare, Some(budget), "and the compare is armed for it");
    // `sampler` stays in its Critical_Section and has used 12,600 cycles
    // of its 12,500 at the Budget event: the Overrun is reported there,
    // and part2's response ends the Job.
    let from = k.log_len();
    hw.base.now = budget;
    hw.base.cycles = 12_600;
    let (hop, safe) = timer_core(&mut k, &mut hw, &SeqTables, &mut state);
    assert!(!safe && hop != 0, "the Job is ended at its Budget event");
    assert_eq!(events(&k, from, crate::logic::log::EV_OVERRUN), 1);
}

/// The other order, as before: the lock first, then the Release. The
/// Budget event stays armed at the same instant.
#[test]
fn a_lock_before_the_release_of_a_higher_task_keeps_the_budget_event() {
    let (mut k, mut hw, mut state, budget, release) = sampler_executes();
    assert_eq!(stats_call(&mut k, &mut hw, &mut state, super::entry::SVC_LOCK), 1);
    assert_eq!(k.budget_next().map(|b| b.0), Some(budget));
    assert_eq!(hw.compare, Some(release), "the next event is `filter`'s Release");
    time_base(&mut k, &mut hw, &mut state, release, 400);
    assert_eq!(k.select(), None);
    assert_eq!(k.budget_next().map(|b| b.0), Some(budget));
    assert_eq!(hw.compare, Some(budget));
    // The unlock admits `filter`: its vector is pended and the Budget
    // event disarmed for the dispatch.
    assert_eq!(stats_call(&mut k, &mut hw, &mut state, super::entry::SVC_UNLOCK), 1);
    assert_eq!(k.select(), Some(FILTER));
    assert_eq!(hw.pending, 36 + FILTER as u16);
    assert_eq!(k.budget_next(), None);
}

/// A lock that masks nothing leaves the dispatch pended and the Budget
/// event disarmed for it: `sampler`'s refused lock (a Resource of another
/// Partition) behind `filter`'s Release.
#[test]
fn a_refused_lock_behind_a_release_leaves_the_dispatch_pended() {
    let (mut k, mut hw, mut state, _, release) = sampler_executes();
    time_base(&mut k, &mut hw, &mut state, release, 400);
    let mut frame = [0u32; 8];
    let (hop, safe) = svc_core(&mut k, &mut hw, &SeqTables, &mut state, &mut frame, super::entry::SVC_LOCK);
    assert!(hop == 0 && !safe);
    assert_eq!(frame[0], 0, "part0.state is not `sampler`'s to lock");
    assert_eq!(k.select(), Some(FILTER));
    assert_eq!(hw.pending, 36 + FILTER as u16);
    assert_eq!(k.budget_next(), None);
}
