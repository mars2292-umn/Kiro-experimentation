-- The five definitions Aeneas gives for `crate::arch::cm4::reset_shell`
-- (proofs/aeneas/README.md) that `Sched/Kernel.lean` does not have: the
-- trait `ShellEnv` and the shells of the reset path (`mirror_events`,
-- empty without the HIL build's feature, `boot_shell`, `start_shell`,
-- `reset_shell`). The run's other 83 definitions are ones already
-- translated and stand where they were, in `Sched/Kernel.lean` (the same
-- text, but for the line numbers of the `Source:` comments). Not written
-- by hand.
module
public import Sched.Kernel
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

/-- Trait declaration: [rsk_kernel::arch::cm4::ShellEnv]
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 299:0-312:1
    Visibility: public -/
structure arch.cm4.ShellEnv (Self : Type _) where
  enter_safe_state : Self → Result Unit
  enter_boot_safe_state : Self → Result Unit
  ppi_boot : Self → Std.U32 → Result Bool

/-- [rsk_kernel::arch::cm4::mirror_events]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 635:0-640:1 -/
def arch.cm4.mirror_events
  {K : Type _} (boundKernelOpsInst : arch.bound.KernelOps K) (k : K) :
  Result Unit
  := do
  ok ()

/-- [rsk_kernel::arch::cm4::boot_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 507:0-548:1
    Visibility: public -/
def arch.cm4.boot_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (entryKernelArchInst : arch.cm4.entry.KernelArch A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState) 
  (env : E) :
  Result (Bool × K × A × arch.cm4.plan.ArchState)
  := do
  let (ok1, k1, hw1, state1) ←
    arch.cm4.entry.boot_core boundKernelOpsInst entryKernelArchInst
      entryTablesInst k hw tables state
  let (k2, hw2, state2, ok2) ←
    if ok1
    then
      do
      let i ← boundKernelOpsInst.config_checksum k1
      let b ← ShellEnvInst.ppi_boot env i
      let (t, t1, b1) ←
        if b
        then ok (k1, hw1, ok1)
        else
          do
          let hw3 ←
            entryKernelArchInst.apply hw1 (arch.cm4.entry.Action.Trace
              arch.cm4.entry.TR_BOOTFAIL arch.cm4.entry.BOOT_FAIL_CHECKSUM)
          let k3 ←
            boundKernelOpsInst.boot_failed k1 arch.cm4.entry.BOOT_FAIL_CHECKSUM
          ok (k3, hw3, false)
      ok (t, t1, state1, b1)
    else ok (k1, hw1, state1, ok1)
  arch.cm4.mirror_events boundKernelOpsInst k2
  ok (ok2, k2, hw2, state2)

/-- [rsk_kernel::arch::cm4::start_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 751:0-812:1
    Visibility: public -/
def arch.cm4.start_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (entryKernelArchInst : arch.cm4.entry.KernelArch A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState) 
  (env : E) :
  Result (K × A × arch.cm4.plan.ArchState)
  := do
  let hw1 ← entryKernelArchInst.apply hw arch.cm4.entry.Action.TimebaseInit
  let (safe, k1, hw2, state1) ←
    arch.cm4.entry.start_core boundKernelOpsInst entryKernelArchInst
      entryTablesInst k hw1 tables state
  arch.cm4.mirror_events boundKernelOpsInst k1
  if safe
  then ShellEnvInst.enter_safe_state env
       ok (k1, hw2, state1)
  else ok (k1, hw2, state1)

/-- [rsk_kernel::arch::cm4::reset_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 574:0-607:1
    Visibility: public -/
def arch.cm4.reset_shell
  {K : Type _} {A : Type _} {T : Type _} {E : Type _} (boundKernelOpsInst :
  arch.bound.KernelOps K) (entryKernelArchInst : arch.cm4.entry.KernelArch A)
  (entryTablesInst : arch.cm4.entry.Tables T) (ShellEnvInst : arch.cm4.ShellEnv
  E) (k : K) (hw : A) (tables : T) (state : arch.cm4.plan.ArchState) 
  (env : E) :
  Result (K × A × arch.cm4.plan.ArchState)
  := do
  let hw1 ← entryKernelArchInst.apply hw arch.cm4.entry.Action.PrimaskSet
  let (ok1, k1, hw2, state1) ←
    arch.cm4.boot_shell boundKernelOpsInst entryKernelArchInst entryTablesInst
      ShellEnvInst k hw1 tables state env
  if ok1
  then ok ()
  else ShellEnvInst.enter_boot_safe_state env
  arch.cm4.start_shell boundKernelOpsInst entryKernelArchInst entryTablesInst
    ShellEnvInst k1 hw2 tables state1 env

end rsk_kernel
