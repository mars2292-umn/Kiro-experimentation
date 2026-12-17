import Sched.Slots
open Aeneas Aeneas.Std Result

/-! # A withdrawn dispatch leaves the Budget event where it was (2026-12-16)

The entry that makes a dispatch pending disarms the executing Job's Budget
event (`Kernel::settle`, `Sched/Calls.lean`). When a later entry drops that
dispatch's Release before its vector is taken, the Job goes on executing
and `settle` arms the event again. Until 2026-12-16 it did so from the
remaining Budget at the Job's last charge, without the cycles the Job had
run since: the event, and an Overrun's report, came late by those.

`settle_holds`: the first `settle` leaves the event in its slot.
`settle_restores`: a `settle` that finds it there, with no Task admitted,
arms it as it was. `withdrawn_event_restored`: together, the slot after the
withdrawal is the slot before the dispatch was made pending, whatever the
entries in between did, so long as they left that one slot alone. That the
Kernel's functions in between leave it alone is not stated here. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NP NL NS NE : Usize}

/-- The Budget slot of the Task on top of the stack. -/
def topBud (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE) : Nat :=
  (cfg.slot_budget.val[(k.sched.stack.val[k.sched.depth.val - 1]!).val]!).val

set_option maxHeartbeats 4000000 in
/-- **The event disarmed for a dispatch stays in its slot.** -/
theorem settle_holds {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {sel : Option U8}
    (h : logic.kernel.Kernel.settle k cfg = ok ((sel, true), k')) :
    (slotAt k.slots (topBud cfg k)).armed = true ∧
    slotAt k'.slots (topBud cfg k) = { slotAt k.slots (topBud cfg k) with armed := false } := by
  unfold logic.kernel.Kernel.settle at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨adm, _, sel0, _, h⟩ := h
  split at h
  · have h := ok_inj h; simp at h
  · simp only [bind_eq_ok] at h
    obtain ⟨i, hi, t, ht, i2, hi2, h⟩ := h
    have htop : topBud cfg k = (UScalar.cast .Usize i2 : Usize).val := by
      obtain ⟨_, hiv⟩ := usize_sub_ok hi
      obtain ⟨_, rfl⟩ := index_ok ht
      obtain ⟨_, rfl⟩ := index_ok hi2
      have h1 : (1#usize).val = 1 := rfl
      simp only [topBud, U8.cast_Usize_val_eq, hiv, h1]
    rw [htop]
    cases adm with
    | none =>
      exfalso
      dsimp only at h
      peel h
    | some u =>
      dsimp only at h
      simp only [bind_eq_ok] at h
      obtain ⟨s, hs, h⟩ := h
      have hs2 : slotAt k.slots (UScalar.cast .Usize i2 : Usize).val = s := (index_ok hs).2.symm
      split at h
      · rename_i ha
        simp only [bind_eq_ok] at h
        obtain ⟨s1, hs1, h⟩ := h
        have h := ok_inj h; cases h
        refine ⟨by rw [hs2]; exact ha, ?_⟩
        rw [(hold_at hs1 _).2, ite_eq_left rfl]
      · have h := ok_inj h; simp at h

set_option maxHeartbeats 4000000 in
/-- **An event the slot keeps is armed again as it was**, when R7.1 admits
no Task and the Job on top is in progress with no Overrun reported. -/
theorem settle_restores {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {r : Option U8 × Bool}
    (h : logic.kernel.Kernel.settle k cfg = ok (r, k'))
    (hadm : logic.sched.Sched.select k.sched cfg = ok none)
    (hst : k.started = true) (hsafe : k.safe_state = false) (hd : 0 < k.sched.depth.val)
    (hjob : k.sched.job.val[(k.sched.stack.val[k.sched.depth.val - 1]!).val]!
      = logic.sched.JOB_RUNNING)
    (hrep : k.budget.reported.val[(k.sched.stack.val[k.sched.depth.val - 1]!).val]! = false)
    (ha : (slotAt k.slots (topBud cfg k)).armed = false)
    (hk : (slotAt k.slots (topBud cfg k)).kind = logic.time.SLOT_BUDGET)
    (htk : (slotAt k.slots (topBud cfg k)).task = k.sched.stack.val[k.sched.depth.val - 1]!) :
    slotAt k'.slots (topBud cfg k) = { slotAt k.slots (topBud cfg k) with armed := true } := by
  unfold logic.kernel.Kernel.settle at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨adm, hadm', sel0, _, h⟩ := h
  rw [hadm] at hadm'
  have hadm' := ok_inj hadm'
  subst hadm'
  simp only [hst, ↓reduceIte] at h
  split at h
  · rename_i h0; rw [h0] at hd; simp at hd
  · simp only [bind_eq_ok] at h
    obtain ⟨i, hi, t, ht, i2, hi2, h⟩ := h
    have e : k.sched.stack.val[k.sched.depth.val - 1]! = t ∧
        topBud cfg k = (UScalar.cast .Usize i2 : Usize).val := by
      obtain ⟨_, hiv⟩ := usize_sub_ok hi
      obtain ⟨_, rfl⟩ := index_ok ht
      obtain ⟨_, rfl⟩ := index_ok hi2
      have h1 : (1#usize).val = 1 := rfl
      simp only [topBud, U8.cast_Usize_val_eq, hiv, h1, and_self]
    obtain ⟨et, htop⟩ := e
    rw [et] at hjob hrep htk
    rw [htop] at ha hk htk ⊢
    rw [ite_eq_right (by simp [hsafe])] at h
    simp only [bind_eq_ok] at h
    obtain ⟨s, hs, h⟩ := h
    have hs2 : slotAt k.slots (UScalar.cast .Usize i2 : Usize).val = s := (index_ok hs).2.symm
    rw [hs2] at ha hk htk
    rw [ite_eq_right (by simp [ha])] at h
    simp only [bind_eq_ok] at h
    obtain ⟨j, hj, h⟩ := h
    have hj2 : j = logic.sched.JOB_RUNNING := by
      rw [(index_ok hj).2, U8.cast_Usize_val_eq]; exact hjob
    rw [ite_eq_left hj2] at h
    simp only [bind_eq_ok] at h
    obtain ⟨rp, hrp, h⟩ := h
    have hrp2 : rp = false := by
      rw [(index_ok hrp).2, U8.cast_Usize_val_eq]; exact hrep
    rw [ite_eq_right (by simp [hrp2]), ite_eq_left hk, ite_eq_left htk] at h
    simp only [bind_eq_ok] at h
    obtain ⟨s1, hs1, h⟩ := h
    have h := ok_inj h; cases h
    rw [(restore_at hs1 _).2, ite_eq_left rfl]

/-- **The withdrawal of a dispatch puts the Budget event back where it
was**: `k` is the state the dispatch was made pending in, `k1` the one its
entry left, `k2` the one `settle` finds in a later entry that admits no
Task, `k3` the one it leaves. The instant is that of `k`. -/
theorem withdrawn_event_restored {k k1 k2 k3 : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {sel : Option U8} {r : Option U8 × Bool}
    (h1 : logic.kernel.Kernel.settle k cfg = ok ((sel, true), k1))
    (hk : (slotAt k.slots (topBud cfg k)).kind = logic.time.SLOT_BUDGET)
    (htk : (slotAt k.slots (topBud cfg k)).task = k.sched.stack.val[k.sched.depth.val - 1]!)
    (hstk : k2.sched.stack = k.sched.stack) (hdep : k2.sched.depth = k.sched.depth)
    (hd : 0 < k.sched.depth.val)
    (hslot : slotAt k2.slots (topBud cfg k) = slotAt k1.slots (topBud cfg k))
    (hadm : logic.sched.Sched.select k2.sched cfg = ok none)
    (hst : k2.started = true) (hsafe : k2.safe_state = false)
    (hjob : k2.sched.job.val[(k2.sched.stack.val[k2.sched.depth.val - 1]!).val]!
      = logic.sched.JOB_RUNNING)
    (hrep : k2.budget.reported.val[(k2.sched.stack.val[k2.sched.depth.val - 1]!).val]! = false)
    (h3 : logic.kernel.Kernel.settle k2 cfg = ok (r, k3)) :
    slotAt k3.slots (topBud cfg k) = slotAt k.slots (topBud cfg k) := by
  obtain ⟨ha, hh⟩ := settle_holds h1
  have et : topBud cfg k2 = topBud cfg k := by unfold topBud; rw [hstk, hdep]
  have e2 : slotAt k2.slots (topBud cfg k)
      = { slotAt k.slots (topBud cfg k) with armed := false } := hslot.trans hh
  have hr := settle_restores h3 hadm hst hsafe (by rw [hdep]; exact hd) hjob hrep
    (by rw [et, e2]) (by rw [et, e2]; exact hk) (by rw [et, e2, hstk, hdep]; exact htk)
  rw [et, e2] at hr
  rw [hr, ← ha]

end P18
