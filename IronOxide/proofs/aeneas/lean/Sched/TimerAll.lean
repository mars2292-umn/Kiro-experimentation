import Sched.Timer
open Aeneas Aeneas.Std Result

/-! # The timer entry passes over no armed, due slot (2026-12-03)

`Sched/Timer.lean` proves that `timer_event` changes the Kernel's state
only by serving slots, each armed and due when served
(`timer_event_served`). This file proves the other direction for the loop
over every slot: **the loop reaches every slot index in turn, and a slot
that is armed and due in the state the loop has when it reaches it is
served there** (`timer_loop1_sweep`, `timer_loop1_all`, `timer_event_all`).
The loop's state at each index is stated since 2026-12-06 (`Sweep`: the
sweep of the slots below an index ends in one state, `Sweep.unique`). So an event whose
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

/-- The sweep from slot index `lo` up to `hi`, slot after slot: from the
state `k` it serves slot `lo` when it is armed and due in `k` and passes
it otherwise, and goes on from the state that leaves at `lo + 1`. The
state at each index is therefore fixed by the state at the start: it is
the loop's own state when it reaches that index. (2026-12-06, the audit of
2026-12-05, finding 105: until then `SweptAt` named a state on some chain
of served slots, which the state at the return or at the start satisfies
whenever the slot is not due there.) -/
inductive Sweep (cfg : logic.Config NT NR NP) :
    Nat → Nat → logic.kernel.Kernel NT NR NP NL NS NE →
    logic.kernel.Kernel NT NR NP NL NS NE → Prop
  | done (lo : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Sweep cfg lo lo k k
  | serve (lo hi : Nat) (k k1 k' : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize)
      (hv : i.val = lo) (hlt : lo < hi) (hdue : SlotDue k i)
      (hs : logic.kernel.Kernel.serve_slot k cfg i = ok k1)
      (rest : Sweep cfg (lo + 1) hi k1 k') : Sweep cfg lo hi k k'
  | pass (lo hi : Nat) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize)
      (hv : i.val = lo) (hlt : lo < hi) (hnd : ¬ SlotDue k i)
      (rest : Sweep cfg (lo + 1) hi k k') : Sweep cfg lo hi k k'

/-- A sweep changes the state only by serving slots. -/
theorem Sweep.served {cfg : logic.Config NT NR NP} {lo hi : Nat}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : Sweep cfg lo hi k k') :
    ServedChain cfg k k' := by
  induction h with
  | done => exact ServedChain.done _
  | serve lo hi k k1 k' i _ _ hdue hs _ ih => exact ServedChain.serve k k1 k' i hdue hs ih
  | pass _ _ _ _ _ _ _ _ _ ih => exact ih

/-- **The state a sweep reaches is fixed by where it starts**: two sweeps
of the same indices from one state end in one state. -/
theorem Sweep.unique {cfg : logic.Config NT NR NP} {lo hi : Nat}
    {k a : logic.kernel.Kernel NT NR NP NL NS NE} (h1 : Sweep cfg lo hi k a) :
    ∀ b, Sweep cfg lo hi k b → a = b := by
  induction h1 with
  | done lo k =>
    intro b h2
    cases h2 with
    | done => rfl
    | serve _ _ _ _ _ _ _ hlt _ _ _ => omega
    | pass _ _ _ _ _ _ hlt _ _ => omega
  | serve lo hi k k1 k' i hv hlt hdue hs _ ih =>
    intro b h2
    cases h2 with
    | done => omega
    | serve _ _ _ k1' _ i' hv' hlt' hdue' hs' rest' =>
      have e : i' = i := UScalar.eq_of_val_eq (hv'.trans hv.symm)
      subst e
      have e1 : k1' = k1 := ok_inj (hs'.symm.trans hs)
      subst e1
      exact ih b rest'
    | pass _ _ _ _ i' hv' hlt' hnd' rest' =>
      have e : i' = i := UScalar.eq_of_val_eq (hv'.trans hv.symm)
      subst e
      exact absurd hdue hnd'
  | pass lo hi k k' i hv hlt hnd _ ih =>
    intro b h2
    cases h2 with
    | done => omega
    | serve _ _ _ k1' _ i' hv' hlt' hdue' hs' rest' =>
      have e : i' = i := UScalar.eq_of_val_eq (hv'.trans hv.symm)
      subst e
      exact absurd hdue' hnd
    | pass _ _ _ _ i' hv' hlt' hnd' rest' =>
      have e : i' = i := UScalar.eq_of_val_eq (hv'.trans hv.symm)
      subst e
      exact ih b rest'

/-- What the sweep from `lo` to `hi` does at slot `j`: `kj` is the state
the sweep has when it reaches `j` (the sweep of the slots below `j` ends
in it, and by `Sweep.unique` no other state does); the slot is served
there when armed and due, and passed otherwise; the sweep of the slots
above `j` goes on from what that leaves. -/
def SweptAt (cfg : logic.Config NT NR NP) (lo hi : Nat)
    (k k' : logic.kernel.Kernel NT NR NP NL NS NE) (j : Usize) : Prop :=
  ∃ kj : logic.kernel.Kernel NT NR NP NL NS NE, Sweep cfg lo j.val k kj ∧
    (SlotDue kj j → ∃ k1, logic.kernel.Kernel.serve_slot kj cfg j = ok k1 ∧
      Sweep cfg (j.val + 1) hi k1 k') ∧
    (¬ SlotDue kj j → Sweep cfg (j.val + 1) hi kj k')

/-- A sweep cut at one of its slots. -/
theorem Sweep.cut {cfg : logic.Config NT NR NP} {lo hi : Nat}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h : Sweep cfg lo hi k k') :
    ∀ j : Usize, lo ≤ j.val → j.val < hi → SweptAt cfg lo hi k k' j := by
  induction h with
  | done lo k => intro j h1 h2; omega
  | serve lo hi k k1 k' i hv hlt hdue hs rest ih =>
    intro j h1 h2
    by_cases hji : j.val = lo
    · have e : j = i := UScalar.eq_of_val_eq (hji.trans hv.symm)
      subst e
      refine ⟨k, by rw [hji]; exact Sweep.done _ _, fun _ => ⟨k1, hs, ?_⟩, fun hnd => absurd hdue hnd⟩
      rw [hji]; exact rest
    · obtain ⟨kj, hc, hr⟩ := ih j (by omega) h2
      exact ⟨kj, Sweep.serve _ _ k k1 kj i hv (by omega) hdue hs hc, hr⟩
  | pass lo hi k k' i hv hlt hnd rest ih =>
    intro j h1 h2
    by_cases hji : j.val = lo
    · have e : j = i := UScalar.eq_of_val_eq (hji.trans hv.symm)
      subst e
      refine ⟨k, by rw [hji]; exact Sweep.done _ _, fun hd => absurd hd hnd, fun _ => ?_⟩
      rw [hji]; exact rest
    · obtain ⟨kj, hc, hr⟩ := ih j (by omega) h2
      exact ⟨kj, Sweep.pass _ _ k kj i hv (by omega) hnd hc, hr⟩

/-- **The loop over every slot is the sweep**: from index `i` it serves
each slot that is armed and due in the state the loop has when it reaches
it, passes every other, and changes the state in no other way. -/
theorem timer_loop1_sweep {cfg : logic.Config NT NR NP} :
    ∀ (n : Nat) (k : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize)
      (k' : logic.kernel.Kernel NT NR NP NL NS NE),
      NS.val - i.val = n → i.val ≤ NS.val →
      logic.kernel.Kernel.timer_event_loop1 k cfg i = ok k' →
      Sweep cfg i.val NS.val k k' := by
  intro n
  induction n with
  | zero =>
    intro k i k' hn hle h
    unfold logic.kernel.Kernel.timer_event_loop1 loop at h
    simp only [logic.kernel.Kernel.timer_event_loop1.body] at h
    have hlt : ¬ i < NS := by scalar_tac
    simp only [hlt, ite_false, bind_ok] at h
    have h := ok_inj h
    subst h
    have e : i.val = NS.val := by scalar_tac
    rw [e]
    exact Sweep.done _ _
  | succ n ih =>
    intro k i k' hn hle h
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
    have hrest := ih k1 i1 k' (by omega) (by omega) hrec
    rw [hi1] at hrest
    have hiv : i.val < NS.val := by scalar_tac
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
    by_cases hd : SlotDue k i
    · exact Sweep.serve _ _ k k1 k' i rfl hiv hd (hat.1 hd) hrest
    · have e := hat.2 hd
      subst e
      exact Sweep.pass _ _ k1 k' i rfl hiv hd hrest

/-- **The loop over every slot serves each slot that is armed and due
when it is reached**: at every slot index from `i` on, in the loop's own
state at that index. -/
theorem timer_loop1_all {cfg : logic.Config NT NR NP}
    (k : logic.kernel.Kernel NT NR NP NL NS NE) (i : Usize)
    (k' : logic.kernel.Kernel NT NR NP NL NS NE) (hle : i.val ≤ NS.val)
    (h : logic.kernel.Kernel.timer_event_loop1 k cfg i = ok k') :
    ∀ j : Usize, i.val ≤ j.val → j.val < NS.val → SweptAt cfg i.val NS.val k k' j :=
  (timer_loop1_sweep _ k i k' rfl hle h).cut

/-- **`timer_event` passes over no armed, due slot**: after the reading
of the time base, the charge of the Job on top and the deadline slots
(state `k2`, reached by serving slots only), the rest of the entry is the
sweep of every slot index from 0 (`Sweep`), and so every slot index is
reached and the slot served there when armed and due in the sweep's own
state at that index (`SweptAt`). -/
theorem timer_event_all {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {now : U64} {rc : U32}
    (h : logic.kernel.Kernel.timer_event k cfg now rc = ok k') :
    k'.sched = k.sched ∨
    ∃ k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE,
      k1.sched = k.sched ∧ ServedChain cfg k1 k2 ∧ Sweep cfg 0 NS.val k2 k' ∧
      ∀ j : Usize, j.val < NS.val → SweptAt cfg 0 NS.val k2 k' j := by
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
    have hsw := timer_loop1_sweep _ k2 0#usize k' rfl (Nat.zero_le _) hl1
    have h0 : (0#usize).val = 0 := rfl
    rw [h0] at hsw
    exact Or.inr ⟨{ k0 with budget := b }, k2, hsch, hch0, hsw,
      fun j hj => hsw.cut j (Nat.zero_le _) hj⟩

end P18
