-- The three definitions Aeneas gives for `crate::arch::cm4::panic_shell`
-- (proofs/aeneas/README.md) that no other translation has: the trait
-- `LastResort` and the handlers of last resort after their diagnostics
-- (`last_resort_shell`, `panic_shell`). The run's other two definitions
-- are ones already translated and stand where they were: the constant
-- `EV_PANIC` in `Sched/Kernel.lean` and the trait `ShellEnv` in
-- `Sched/ResetShell.lean` (the same text, but for the line numbers of the
-- `Source:` comments). Not written by hand.
module
public import Sched.ResetShell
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

/-- Trait declaration: [rsk_kernel::arch::cm4::LastResort]
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 327:0-334:1
    Visibility: public -/
structure arch.cm4.LastResort (Self : Type _) where
  kernel_fault : Self → Std.U8 → Result Self
  job_panic : Self → Result Unit

/-- [rsk_kernel::arch::cm4::last_resort_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 345:0-350:1
    Visibility: public -/
def arch.cm4.last_resort_shell
  {L : Type _} {E : Type _} (LastResortInst : arch.cm4.LastResort L)
  (ShellEnvInst : arch.cm4.ShellEnv E) (k : L) (kind : Std.U8) (env : E) :
  Result L
  := do
  let k1 ← LastResortInst.kernel_fault k kind
  ShellEnvInst.enter_safe_state env
  ok k1

/-- [rsk_kernel::arch::cm4::panic_shell]:
    Source: 'crates/rsk-kernel/src/arch/cm4/mod.rs', lines 357:0-364:1
    Visibility: public -/
def arch.cm4.panic_shell
  {L : Type _} {E : Type _} (LastResortInst : arch.cm4.LastResort L)
  (ShellEnvInst : arch.cm4.ShellEnv E) (k : L) (in_kernel : Bool) (env : E) :
  Result L
  := do
  if in_kernel
  then ok ()
  else LastResortInst.job_panic k
  arch.cm4.last_resort_shell LastResortInst ShellEnvInst k
    rsk_logic.logic.log.EV_PANIC env

end rsk_kernel
