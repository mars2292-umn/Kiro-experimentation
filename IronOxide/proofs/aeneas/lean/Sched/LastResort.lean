import Sched.FaultTotal
open Aeneas Aeneas.Std Result

/-! # A handler of last resort returns from every state (2026-11-30)

`Sched/FaultTotal.lean` shows that `Kernel::fault` with the Kernel flag
returns, in the safe state, from every state whose log indices are in
range. That the indices are in range whenever a HardFault or an NMI can be
taken, also in the middle of `Log::push`, was by inspection of that
function.

Since 2026-11-30 the handlers of last resort (`arch::cm4::hard_fault`,
`panic`) call `Bound::last_resort` (`KernelLast`): `Log::repair`, which
puts the two indices in range whatever they hold and writes nothing when
they are, and then `Kernel::fault`. Here, on the translated code and for
every size:

- `repair_any`: `Log::repair` returns from any log, with the indices in
  range (and `repair_wf`: it returns the log it was given when they were).
- `last_resort_total`: **`Bound::last_resort` returns from every state of
  the Kernel**, in the safe state and with the log well formed. Nothing is
  assumed of the state. What is assumed is of the size alone: the log has
  an entry and fewer than 2^30 (the Generator's capacity).

The shell the handlers run around this call (`last_resort_shell`,
`panic_shell`) is in `Sched/LastResortShell.lean` (2026-12-01).

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- `Log::repair` returns from any log, with the indices in range. -/
theorem repair_any (l : logic.log.Log NE) (h0 : 0 < NE.val) (h1 : NE.val < 0x40000000) :
    logic.log.Log.repair l ⦃ l' => LogWf l' ⦄ := by
  unfold logic.log.Log.repair
  by_cases hh : l.head >= NE <;> by_cases hl : l.len > NE <;>
    simp only [hh, hl, ↓reduceIte, bind_ok, WP.spec_ok] <;>
    refine ⟨h0, h1, ?_, ?_⟩ <;> dsimp only <;> scalar_tac

/-- It writes nothing when the indices are in range. -/
theorem repair_wf (l : logic.log.Log NE) (h : LogWf l) : logic.log.Log.repair l = ok l := by
  obtain ⟨_, _, hh, hl⟩ := h
  unfold logic.log.Log.repair
  have h1 : ¬ l.head >= NE := by scalar_tac
  have h2 : ¬ l.len > NE := by scalar_tac
  simp only [h1, h2, ↓reduceIte, bind_ok]

/-- **A handler of last resort returns from every state of the Kernel**
(R14.4), in the safe state and with the log well formed. -/
theorem last_resort_total (b : arch.bound.Bound NT NR NP NL NS NE) (kind : U8)
    (h0 : 0 < NE.val) (h1 : NE.val < 0x40000000) :
    arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelLast.last_resort b kind
      ⦃ b' => b'.kernel.safe_state = true ∧ LogWf b'.kernel.log ⦄ := by
  unfold arch.bound.Bound.Insts.Rsk_kernelArchBoundKernelLast.last_resort
  refine WP.spec_bind (repair_any b.kernel.log h0 h1) (fun l hl => ?_)
  refine WP.spec_bind (fault_kernel_any { b.kernel with log := l } b.cfg kind hl) (fun k hk => ?_)
  simp only [WP.spec_ok]
  exact hk

end P18
