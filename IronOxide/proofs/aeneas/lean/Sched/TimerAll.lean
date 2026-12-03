import Sched.Timer
open Aeneas Aeneas.Std Result

/-! # The timer entry passes over no armed, due slot (2026-12-03)

`Sched/Timer.lean` proves that `timer_event` changes the Kernel's state
only by serving slots, each armed and due when served
(`timer_event_served`). This file proves the other direction for the loop
over every slot: **the loop reaches every slot index in turn, and a slot
that is armed and due in the state the loop has when it reaches it is
served there** (`timer_loop1_all`, `timer_event_all`). So an event whose
slot is armed and due when the sweep comes to it is not left for a later
entry.

Not claimed: that no slot is armed and due when the entry returns. The
handler of a slot may arm a slot the sweep has passed, or re-arm its own
for an instant already reached (a periodic Task more than a period late);
the compare then pends the time base at once (`apply_core`,
`rearm_compare`). Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- What the sweep does at slot `j`, reached in state `kj`: served when
armed and due, with only served slots after it; passed otherwise. -/
def SweptAt (cfg : logic.Config NT NR NP) (k k' : logic.kernel.Kernel NT NR NP NL NS NE)
    (j : Usize) : Prop :=
  ∃ kj : logic.kernel.Kernel NT NR NP NL NS NE, ServedChain cfg k kj ∧
    (SlotDue kj j → ∃ k1, logic.kernel.Kernel.serve_slot kj cfg j = ok k1 ∧
      ServedChain cfg k1 k') ∧
    (¬ SlotDue kj j → ServedChain cfg kj k')

/-- **The loop over every slot serves each slot that is armed and due
when it is reached.** -/
theorem timer_loop1_all {cfg : logic.Config NT NR NP} :
    ∀ (n : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE),
      NS.val - i.val = n →
      logic.kernel.Kernel.timer_event_loop1 k cfg i = ok k' →
      ∀ j : Usize, i.val ≤ j.val → j.val < NS.val → SweptAt cfg k k' j := by
  intro n
  induction n with
  | zero =>
    intro k i k' hn h j hij hj
    omega
  | succ n ih =>
    intro k i k' hn h j hij hj
    unfold logic.kernel.Kernel.timer_event_loop1 loop at h
    simp only [logic.kernel.Kernel.timer_event_loop1.body] at h
    have hlt : i < NS := by scalar_tac
    simp only [hlt, ite_true, bind_eq_ok] at h
    obtain ⟨cf, ⟨slot, hslot, k1, hk1, i1, hi1, hcf⟩, hloop⟩ := h
    have hcf := ok_inj hcf
    subst hcf
    have hi1 := usize_add_ok hi1
    have h1 : (1#usize).val = 1 := rfl
    rw [h1] at hi1
    have hrec : logic.kernel.Kernel.timer_event_loop1 k1 cfg i1 = ok k' := by
      unfold logic.kernel.Kernel.timer_event_loop1
      simp only [logic.kernel.Kernel.timer_event_loop1.body]
      exact hloop
    have hrest := timer_loop1_served _ k1 i1 k' rfl hrec
    obtain ⟨hin, hsl⟩ := index_ok hslot
    have hsl : slotOf k i = slot := hsl.symm
    -- what the loop did at `i`
    have hat : (SlotDue k i → logic.kernel.Kernel.serve_slot k cfg i = ok k1) ∧
        (¬ SlotDue k i → k1 = k) := by
      split at hk1
      · rename_i harm
        split at hk1
        · rename_i hat
          refine ⟨fun _ => hk1, fun hnd => absurd ⟨hin, by rw [hsl]; exact harm, ?_⟩ hnd⟩
          rw [hsl]; exact hat
        · rename_i hat
          have hk1 := ok_inj hk1
          refine ⟨fun hd => absurd (by rw [← hsl]; exact hd.2.2) hat, fun _ => hk1.symm⟩
      · rename_i harm
        have hk1 := ok_inj hk1
        refine ⟨fun hd => absurd (by rw [← hsl]; exact hd.2.1) harm, fun _ => hk1.symm⟩
    by_cases hji : j.val = i.val
    · have e : j = i := UScalar.eq_of_val_eq hji
      subst e
      refine ⟨k, ServedChain.done _, fun hd => ⟨k1, hat.1 hd, hrest⟩, fun hnd => ?_⟩
      rw [← hat.2 hnd]; exact hrest
    · obtain ⟨kj, hc, hrest'⟩ := ih k1 i1 k' (by omega) hrec j (by omega) hj
      refine ⟨kj, ?_, hrest'⟩
      by_cases hd : SlotDue k i
      · exact ServedChain.serve k k1 kj i hd (hat.1 hd) hc
      · rw [← hat.2 hd]; exact hc

/-- **`timer_event` passes over no armed, due slot**: after the reading
of the time base, the charge of the Job on top and the deadline slots
(state `k2`, reached by serving slots only), every slot index is reached
by the sweep and served there when armed and due. -/
theorem timer_event_all {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64} {rc : U32}
    (h : logic.kernel.Kernel.timer_event k cfg now rc = ok k') :
    k'.sched = k.sched ∨
    ∃ k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE,
      k1.sched = k.sched ∧ ServedChain cfg k1 k2 ∧
      ∀ j : Usize, j.val < NS.val → SweptAt cfg k2 k' j := by
  unfold logic.kernel.Kernel.timer_event at h
  simp only [bind_eq_ok] at h
  obtain ⟨k0, hobs, h⟩ := h
  have hsch := observe_sched hobs
  split at h
  · have h := ok_inj h; subst h
    exact Or.inl hsch
  · simp only [bind_eq_ok] at h
    obtain ⟨b, _, ⟨k2, c2⟩, hl0, hl1⟩ := h
    obtain ⟨hc2, hch0⟩ := timer_loop0_served _ _ _ _ _ rfl hl0
    subst hc2
    exact Or.inr ⟨{ k0 with budget := b }, k2, hsch, hch0,
      fun j hj => timer_loop1_all _ k2 0#usize k' rfl hl1 j (Nat.zero_le _) hj⟩

end P18
