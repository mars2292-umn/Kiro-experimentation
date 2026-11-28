-- The two definitions Aeneas gives for `crate::arch::cm4::apply::apply_on`
-- (proofs/aeneas/README.md): the trait `Leaves` and the function. The run's
-- other definitions are ones already translated, and stand where they
-- were: the types `Action` and `View` in `Sched/Kernel.lean`, the trait
-- `Regs` and the register drivers in `Hw/Drivers.lean` (the same text,
-- but for the order and the line numbers of the `Source:` comments). Not
-- written by hand.
module
public import Sched.Kernel
public import Hw.Drivers
@[expose] public section
open Aeneas Aeneas.Std Result ControlFlow Error
set_option linter.dupNamespace false
set_option linter.hashCommand false
set_option linter.unusedVariables false
set_option linter.style.whitespace false
set_option linter.style.setOption false
set_option linter.style.longLine false
set_option linter.internalConstructors false

namespace rsk_kernel

/-- Trait declaration: [rsk_kernel::arch::cm4::apply::Leaves]
    Source: 'crates/rsk-kernel/src/arch/cm4/apply.rs', lines 29:0-61:1
    Visibility: public -/
structure arch.cm4.apply.Leaves (Self : Type _) where
  write_basepri : Self → Std.U8 → Result Self
  primask_set : Self → Result Self
  primask_clear : Self → Result Self
  barrier : Self → Result Self
  timebase_arm : Self → Std.U64 → Result Self
  timebase_rearm : Self → Std.U64 → Result Self
  timebase_cancel : Self → Result Self
  timebase_ack : Self → Result Self
  timebase_init : Self → Result Self
  mpu_load : Self → rsk_logic.logic.mpu.View → Result Self
  fpu_set_access : Self → Bool → Result Self
  write_frame : Self → Std.U32 → Std.U32 → Result Self
  clear_fault_status : Self → Result Self
  dma_program : Self → Std.U32 → Std.U32 → Std.U32 → Std.U32 → Result
    Self
  dma_stop : Self → Std.U32 → Result Self
  dma_list_off : Self → Std.U32 → Result Self
  dma_write : Self → Std.U32 → Std.U32 → Result Self
  ppi_disable_all : Self → Result Self
  partition_reinit : Self → Std.U8 → Result Self
  watchdog_start : Self → Std.U32 → Result Self
  watchdog_feed : Self → Result Self
  copy_words : Self → Std.U32 → Std.U32 → Std.U32 → Result Self
  trace : Self → Std.U8 → Std.U32 → Result Self

/-- [rsk_kernel::arch::cm4::apply::apply_on]:
    Source: 'crates/rsk-kernel/src/arch/cm4/apply.rs', lines 65:0-111:1
    Visibility: public -/
def arch.cm4.apply.apply_on
  {R : Type _} {L : Type _} (driversRegsInst : arch.cm4.drivers.Regs R)
  (LeavesInst : arch.cm4.apply.Leaves L) (r : R) (l : L)
  (a : arch.cm4.entry.Action) :
  Result (R × L)
  := do
  match a with
  | arch.cm4.entry.Action.SetBasepri v =>
    let l1 ← LeavesInst.write_basepri l v
    ok (r, l1)
  | arch.cm4.entry.Action.Pend n =>
    let r1 ← arch.cm4.drivers.nvic_set_pending driversRegsInst r n
    ok (r1, l)
  | arch.cm4.entry.Action.Enable n =>
    let r1 ← arch.cm4.drivers.nvic_enable driversRegsInst r n
    ok (r1, l)
  | arch.cm4.entry.Action.Disable n =>
    let r1 ← arch.cm4.drivers.nvic_disable driversRegsInst r n
    ok (r1, l)
  | arch.cm4.entry.Action.SetPriority n p =>
    let r1 ← arch.cm4.drivers.nvic_set_priority driversRegsInst r n p
    ok (r1, l)
  | arch.cm4.entry.Action.ArmCompare «at» =>
    let l1 ← LeavesInst.timebase_arm l «at»
    ok (r, l1)
  | arch.cm4.entry.Action.RearmCompare «at» =>
    let l1 ← LeavesInst.timebase_rearm l «at»
    ok (r, l1)
  | arch.cm4.entry.Action.CancelCompare =>
    let l1 ← LeavesInst.timebase_cancel l
    ok (r, l1)
  | arch.cm4.entry.Action.TimebaseAck =>
    let l1 ← LeavesInst.timebase_ack l
    ok (r, l1)
  | arch.cm4.entry.Action.TimebaseInit =>
    let l1 ← LeavesInst.timebase_init l
    ok (r, l1)
  | arch.cm4.entry.Action.DwtEnable =>
    let r1 ← arch.cm4.drivers.dwt_enable driversRegsInst r
    ok (r1, l)
  | arch.cm4.entry.Action.LoadView _ view =>
    let l1 ← LeavesInst.mpu_load l view
    ok (r, l1)
  | arch.cm4.entry.Action.FpuAccess on =>
    let l1 ← LeavesInst.fpu_set_access l on
    ok (r, l1)
  | arch.cm4.entry.Action.WriteFrame frame entry =>
    let l1 ← LeavesInst.write_frame l frame entry
    ok (r, l1)
  | arch.cm4.entry.Action.PrimaskSet =>
    let l1 ← LeavesInst.primask_set l
    ok (r, l1)
  | arch.cm4.entry.Action.PrimaskClear =>
    let l1 ← LeavesInst.primask_clear l
    ok (r, l1)
  | arch.cm4.entry.Action.PrigroupAllPreempt =>
    let r1 ← arch.cm4.drivers.set_prigroup_all_preempt driversRegsInst r
    ok (r1, l)
  | arch.cm4.entry.Action.Nonbasethrdena on =>
    let r1 ← arch.cm4.drivers.set_nonbasethrdena driversRegsInst r on
    ok (r1, l)
  | arch.cm4.entry.Action.Disdefwbuf on =>
    let r1 ← arch.cm4.drivers.set_disdefwbuf driversRegsInst r on
    ok (r1, l)
  | arch.cm4.entry.Action.FpuEager fz =>
    let r1 ← arch.cm4.drivers.fpu_configure_eager driversRegsInst r fz
    let l1 ← LeavesInst.barrier l
    ok (r1, l1)
  | arch.cm4.entry.Action.KernelExceptionPriorities =>
    let r1 ←
      arch.cm4.drivers.set_kernel_exception_priorities driversRegsInst r
    ok (r1, l)
  | arch.cm4.entry.Action.MpuEnableBackground =>
    let r1 ← arch.cm4.drivers.mpu_enable_background driversRegsInst r
    let l1 ← LeavesInst.barrier l
    ok (r1, l1)
  | arch.cm4.entry.Action.ClearFaultStatus =>
    let l1 ← LeavesInst.clear_fault_status l
    ok (r, l1)
  | arch.cm4.entry.Action.ClearPending n =>
    let r1 ← arch.cm4.drivers.nvic_clear_pending driversRegsInst r n
    ok (r1, l)
  | arch.cm4.entry.Action.DmaProgram ptr_reg ptr cnt_reg len =>
    let l1 ← LeavesInst.dma_program l ptr_reg ptr cnt_reg len
    ok (r, l1)
  | arch.cm4.entry.Action.DmaStop reg =>
    let l1 ← LeavesInst.dma_stop l reg
    ok (r, l1)
  | arch.cm4.entry.Action.DmaListOff reg =>
    let l1 ← LeavesInst.dma_list_off l reg
    ok (r, l1)
  | arch.cm4.entry.Action.DmaShortsOff reg =>
    let l1 ← LeavesInst.dma_list_off l reg
    ok (r, l1)
  | arch.cm4.entry.Action.DmaWrite reg value =>
    let l1 ← LeavesInst.dma_write l reg value
    ok (r, l1)
  | arch.cm4.entry.Action.PpiDisableAll =>
    let l1 ← LeavesInst.ppi_disable_all l
    ok (r, l1)
  | arch.cm4.entry.Action.ReinitPartition p =>
    let l1 ← LeavesInst.partition_reinit l p
    ok (r, l1)
  | arch.cm4.entry.Action.WatchdogStart reload =>
    let l1 ← LeavesInst.watchdog_start l reload
    ok (r, l1)
  | arch.cm4.entry.Action.WatchdogFeed =>
    let l1 ← LeavesInst.watchdog_feed l
    ok (r, l1)
  | arch.cm4.entry.Action.Copy dst src len =>
    let l1 ← LeavesInst.copy_words l dst src len
    ok (r, l1)
  | arch.cm4.entry.Action.Trace tag v =>
    let l1 ← LeavesInst.trace l tag v
    ok (r, l1)

end rsk_kernel
