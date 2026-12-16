-- The definitions Aeneas gives for the three entry shells that no other
-- translation has (`irq_entry_shell`, `epilogue_shell`, `fault_shell`,
-- `crates/rsk-kernel/src/arch/cm4/mod.rs`, 2026-12-16): the entry's
-- observation of the time base, its core, and its last step `hold_core`.
-- The run is that of `Sched/HoldCore.lean`. Not written by hand.
module
public import Sched.SvcShell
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

/-- [rsk_kernel::arch::cm4::irq_entry_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 813:0-932:1
    Visibility: public -/
def arch.cm4.irq_entry_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (entryPendReadInst : arch.cm4.entry.PendRead A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState)
  (ipsr : Std.U32) (psp : Std.U32) (control : Std.U32) (exc_return : Std.U32)
  (env : E) :
  Result (arch.cm4.entry.DispatchPlan × K × A × arch.cm4.plan.ArchState)
  := do
  arch.cm4.pins_enter
  let k1 ←
    arch.cm4.entry.observe_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst k hw
  let ((plan, safe), k2, hw1, state1) ←
    arch.cm4.entry.irq_entry_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst entryTablesInst k1 hw tables state ipsr
      psp control exc_return
  let (k3, hw2, state2, plan1) ←
    if safe
    then ok (k2, hw1, state1, plan)
    else
      do
      let i ← lift (exc_return &&& 8#u32)
      let (k4, hw3, state3, rearm) ←
        if plan.psp = 0#u32
        then
          do
          let i1 ← lift (ipsr &&& 511#u32)
          let i2 ← lift (UScalar.cast .U16 i1)
          let b ← entryTablesInst.binding tables i2
          let b1 ←
            match b with
            | arch.cm4.entry.Binding.Dispatch _ => ok true
            | arch.cm4.entry.Binding.Intake _ _ => ok false
            | arch.cm4.entry.Binding.Kernel => ok false
            | arch.cm4.entry.Binding.Unbound => ok false
          ok (k2, hw1, state1, b1)
        else ok (k2, hw1, state1, false)
      let hw4 ←
        arch.cm4.entry.hold_core boundBudgetNextInst entryPendReadInst
          entryTablesInst k4 hw3 tables (i = 0#u32) rearm
      ok (k4, hw4, state3, plan)
  arch.cm4.mirror_events boundBudgetNextInst.KernelOpsInst k3
  if safe
  then ShellEnvInst.enter_safe_state env
  else ok ()
  let o ← boundBudgetNextInst.KernelOpsInst.top k3
  arch.cm4.pins_running o
  ok (plan1, k3, hw2, state2)

/-- [rsk_kernel::arch::cm4::epilogue_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1312:0-1379:1
    Visibility: public -/
def arch.cm4.epilogue_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (entryPendReadInst : arch.cm4.entry.PendRead A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState)
  (n : Std.U32) (env : E) :
  Result ((Std.U32 × Std.U32 × Std.U32 × Std.U32) × K × A ×
    arch.cm4.plan.ArchState)
  := do
  arch.cm4.pins_enter
  let k1 ←
    arch.cm4.entry.observe_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst k hw
  let ((r, safe), k2, hw1, state1) ←
    arch.cm4.entry.epilogue_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst entryTablesInst k1 hw tables state n
  let hw2 ←
    if safe
    then ok hw1
    else
      arch.cm4.entry.hold_core boundBudgetNextInst entryPendReadInst
        entryTablesInst k2 hw1 tables false false
  arch.cm4.mirror_events boundBudgetNextInst.KernelOpsInst k2
  if safe
  then ShellEnvInst.enter_safe_state env
  else ok ()
  let o ← boundBudgetNextInst.KernelOpsInst.top k2
  arch.cm4.pins_running o
  ok (r, k2, hw2, state1)

/-- [rsk_kernel::arch::cm4::fault_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1396:0-1457:1
    Visibility: public -/
def arch.cm4.fault_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (entryPendReadInst : arch.cm4.entry.PendRead A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState)
  (kind : Std.U8) (in_kernel : Bool) (env : E) :
  Result (Std.U32 × K × A × arch.cm4.plan.ArchState)
  := do
  arch.cm4.pins_enter
  let k1 ←
    arch.cm4.entry.observe_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst k hw
  let ((hop, safe), k2, hw1, state1) ←
    arch.cm4.entry.fault_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst entryTablesInst k1 hw tables state kind
      in_kernel
  let hw2 ←
    if safe
    then ok hw1
    else
      arch.cm4.entry.hold_core boundBudgetNextInst entryPendReadInst
        entryTablesInst k2 hw1 tables false false
  arch.cm4.mirror_events boundBudgetNextInst.KernelOpsInst k2
  if safe
  then ShellEnvInst.enter_safe_state env
  else ok ()
  let o ← boundBudgetNextInst.KernelOpsInst.top k2
  arch.cm4.pins_running o
  ok (hop, k2, hw2, state1)

end rsk_kernel
