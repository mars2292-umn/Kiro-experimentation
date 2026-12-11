import Sched.StartedKept
open Aeneas Aeneas.Std Result

/-! # `Kernel::start` leaves the safe-state flag (2026-12-10)

`Sched/StartedKept.lean` proves that `Kernel::start` sets `started` and
that its loop leaves that flag. The same for `safe_state`: the loop arms
the release slots and the start arms two more; neither writes the flag.
Used by the witness of `Inv` on a generated configuration
(`Tab/Qemu/WitnessInv.lean`). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic
variable {NT NR NL NP NS NE : Usize}
variable {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {cfg : logic.Config NT NR NP}

theorem start_loop_safe {t : Usize} {cfg' : logic.Config NT NR NP}
    (h : logic.kernel.Kernel.start_loop k cfg t = ok (k', cfg')) :
    k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.start_loop at h
  refine loop_inv _ (fun x => x.1.safe_state = k.safe_state)
    (fun r => r.1.safe_state = k.safe_state) ?_ ?_ (k, t) (k', cfg') rfl h
  · rintro ⟨st, c⟩ ⟨st', c'⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    all_goals exact hinv
  · rintro ⟨st, c⟩ ⟨y, z⟩ hinv hb
    dsimp only at hinv hb ⊢
    unfold logic.kernel.Kernel.start_loop.body at hb
    peel hb
    exact hinv

set_option maxHeartbeats 2000000 in
/-- `Kernel::start` leaves the safe-state flag. -/
theorem start_safe (h : logic.kernel.Kernel.start k cfg = ok k') :
    k'.safe_state = k.safe_state := by
  unfold logic.kernel.Kernel.start at h
  peel h
  all_goals
    have hl := ‹logic.kernel.Kernel.start_loop k cfg 0#usize = ok (_, _)›
    have e := start_loop_safe hl
    exact e

end P18

