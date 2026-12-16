-- The four definitions Aeneas gives for `crate::arch::cm4::svc_shell` and
-- `crate::arch::cm4::svc_check_shell` (proofs/aeneas/README.md) that no
-- other translation has: the supervisor call's two shells, the stack check
-- of the frame and the service, and the two pin markers they call (empty
-- without the HIL build's feature). The run's other 123 definitions are
-- those of `Sched/Kernel.lean`, `Sched/ResetShell.lean` and `Sched/SvcCheck.lean`, the same text
-- but for the line numbers of the `Source:` comments (compared by a script
-- when the file was made, 2026-12-15). Made again on 2026-12-16, when the
-- shells got their last step (`hold_core`, `Sched/HoldCore.lean`). Not
-- written by hand.
module
public import Sched.ResetShell
public import Sched.SvcCheck
public import Sched.HoldCore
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

/-- [rsk_kernel::arch::cm4::pins_enter]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1000:0-1003:1 -/
def arch.cm4.pins_enter : Result Unit := do
  ok ()

/-- [rsk_kernel::arch::cm4::pins_running]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1007:0-1012:1 -/
def arch.cm4.pins_running (task : Option Std.U8) : Result Unit := do
  ok ()

/-- [rsk_kernel::arch::cm4::svc_check_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1042:0-1114:1
    Visibility: public -/
def arch.cm4.svc_check_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (entryPendReadInst : arch.cm4.entry.PendRead A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState)
  (psp : Std.U32) (exc_return : Std.U32) (env : E) :
  Result ((Option Std.U32) × K × A × arch.cm4.plan.ArchState)
  := do
  let i ← lift (exc_return &&& 4#u32)
  if i = 0#u32
  then ok (none, k, hw, state)
  else
    if state.current_partition = 255#u8
    then ok (none, k, hw, state)
    else
      let b ← arch.cm4.entry.psp_in_stack entryTablesInst tables state psp
      if b
      then ok (none, k, hw, state)
      else
        let k1 ←
          arch.cm4.entry.observe_core boundBudgetNextInst.KernelOpsInst
            entryPendReadInst.KernelArchInst k hw
        let (o, k2, hw1, state1) ←
          arch.cm4.entry.svc_check_core boundBudgetNextInst.KernelOpsInst
            entryPendReadInst.KernelArchInst entryTablesInst k1 hw tables state
            psp exc_return
        match o with
        | none => ok (none, k2, hw1, state1)
        | some r =>
          let (hop, safe) := r
          let hw2 ←
            if safe
            then ok hw1
            else
              arch.cm4.entry.hold_core boundBudgetNextInst entryPendReadInst
                entryTablesInst k2 hw1 tables false false
          arch.cm4.pins_enter
          arch.cm4.mirror_events boundBudgetNextInst.KernelOpsInst k2
          if safe
          then ShellEnvInst.enter_safe_state env
          else ok ()
          let o1 ← boundBudgetNextInst.KernelOpsInst.top k2
          arch.cm4.pins_running o1
          ok (some hop, k2, hw2, state1)

/-- [rsk_kernel::arch::cm4::svc_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 1148:0-1287:1
    Visibility: public -/
def arch.cm4.svc_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundBudgetNextInst :
  arch.bound.BudgetNext K) (entryPendReadInst : arch.cm4.entry.PendRead A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState)
  (frame : Array Std.U32 8#usize) (number : Std.U8) (env : E) :
  Result (Std.U32 × K × A × arch.cm4.plan.ArchState × (Array Std.U32
    8#usize))
  := do
  arch.cm4.pins_enter
  let k1 ←
    arch.cm4.entry.observe_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst k hw
  let ((hop, safe), k2, hw1, state1, frame1) ←
    arch.cm4.entry.svc_core boundBudgetNextInst.KernelOpsInst
      entryPendReadInst.KernelArchInst entryTablesInst k1 hw tables state frame
      number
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
  ok (hop, k2, hw2, state1, frame1)

end rsk_kernel
