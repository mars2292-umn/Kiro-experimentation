import Sched.LastResort
import Sched.LastShell
open Aeneas Aeneas.Std Result

/-! # The handlers of last resort after their diagnostics (2026-12-01)

`Sched/LastResort.lean` proves that `Bound::last_resort` returns from
every state of the Kernel, in the safe state. What the handlers
(`arch::cm4::hard_fault`, `panic`) do with the Kernel is not that call but
the shell around it (`last_resort_shell`, `panic_shell` of
`arch/cm4/mod.rs`), generic over the trait `LastResort`, and was read.
`Sched/LastShell.lean` is the translation of the two shells. Here, on it:

- `last_resort_shell_is`: **the shell is one call of the trait's
  `kernel_fault` on the Kernel it was given and then the system safe
  state, and nothing else**: no other function runs on the Kernel's state,
  and nothing of it is read.
- `last_resort_shell_safe`: with `kernel_fault` the linked Kernel's
  `Bound::last_resort` (`IsLast`), that call returns from every state of
  the Kernel, and the state the system safe state is entered with has the
  Kernel's safe-state flag set and a well-formed log. Nothing is assumed
  of the state; of the size, that the log has an entry and fewer than
  2^30.
- `panic_shell_kernel`, `panic_shell_job`: the panic handler's body. A
  panic in Kernel code is `last_resort_shell` with the panic's kind
  (`EV_PANIC`, 1) and nothing before it; a panic in a Job is the panic
  supervisor call first (which on the Target does not return here).

Assumed (`IsLast`): that the trait's `kernel_fault` is
`Bound::last_resort`. On the Target it is the one-line body of
`SysLast::kernel_fault`, which reaches the Kernel's one state through the
generated system crate's accessor (a `static`), outside any translation.
Also not here: the diagnostics the handlers write before the shell, and
that the system safe state does not return (`ShellEnv`, trusted).
Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize} {L E : Type} {ei : arch.cm4.ShellEnv E}

/-- **The shell is one `kernel_fault` and then the system safe state.** -/
theorem last_resort_shell_is (li : arch.cm4.LastResort L) (ei : arch.cm4.ShellEnv E) (k : L)
    (kind : U8) (env : E) :
    arch.cm4.last_resort_shell li ei k kind env =
      (do let k1 ← li.kernel_fault k kind
          ei.enter_safe_state env
          ok k1) := by
  unfold arch.cm4.last_resort_shell
  rfl

/-- The linked Kernel as the handlers' `LastResort`: its `kernel_fault` is
`Bound::last_resort`. -/
structure IsLast (li : arch.cm4.LastResort (arch.bound.Bound NT NR NP NL NS NE)) : Prop where
  kernel_fault :
    li.kernel_fault = arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelLast.last_resort

/-- **A handler of last resort enters the system safe state with the
Kernel in the safe state, from every state of the Kernel** (R14.4). -/
theorem last_resort_shell_safe {li : arch.cm4.LastResort (arch.bound.Bound NT NR NP NL NS NE)}
    (hl : IsLast li) (b : arch.bound.Bound NT NR NP NL NS NE) (kind : U8) (env : E)
    (h0 : 0 < NE.val) (h1 : NE.val < 0x40000000) :
    ∃ b', li.kernel_fault b kind = ok b' ∧
      b'.kernel.safe_state = true ∧ LogWf b'.kernel.log ∧
      arch.cm4.last_resort_shell li ei b kind env =
        (do ei.enter_safe_state env
            ok b') := by
  obtain ⟨b', hb, hs⟩ := spec_returns (last_resort_total b kind h0 h1)
  refine ⟨b', by rw [hl.kernel_fault]; exact hb, hs.1, hs.2, ?_⟩
  rw [last_resort_shell_is, hl.kernel_fault, hb]
  simp only [bind_ok]

theorem ev_panic : logic.log.EV_PANIC = 1#u8 := by
  unfold logic.log.EV_PANIC; rfl

/-- **A panic in Kernel code is the handler of last resort with the
panic's kind**, and nothing before it. -/
theorem panic_shell_kernel (li : arch.cm4.LastResort L) (ei : arch.cm4.ShellEnv E) (k : L)
    (env : E) :
    arch.cm4.panic_shell li ei k true env = arch.cm4.last_resort_shell li ei k 1#u8 env := by
  unfold arch.cm4.panic_shell
  simp only [↓reduceIte, bind_ok, ev_panic]

/-- A panic in a Job: the panic supervisor call first. -/
theorem panic_shell_job (li : arch.cm4.LastResort L) (ei : arch.cm4.ShellEnv E) (k : L)
    (env : E) :
    arch.cm4.panic_shell li ei k false env =
      (do li.job_panic k
          arch.cm4.last_resort_shell li ei k 1#u8 env) := by
  unfold arch.cm4.panic_shell
  simp only [Bool.false_eq_true, ↓reduceIte, ev_panic]

/-- **A panic in Kernel code enters the system safe state with the Kernel
in the safe state, from every state of the Kernel** (PR-19, R14.2). -/
theorem panic_shell_safe {li : arch.cm4.LastResort (arch.bound.Bound NT NR NP NL NS NE)}
    (hl : IsLast li) (b : arch.bound.Bound NT NR NP NL NS NE) (env : E)
    (h0 : 0 < NE.val) (h1 : NE.val < 0x40000000) :
    ∃ b', li.kernel_fault b 1#u8 = ok b' ∧
      b'.kernel.safe_state = true ∧ LogWf b'.kernel.log ∧
      arch.cm4.panic_shell li ei b true env =
        (do ei.enter_safe_state env
            ok b') := by
  rw [panic_shell_kernel]
  exact last_resort_shell_safe hl b 1#u8 env h0 h1

end P18
