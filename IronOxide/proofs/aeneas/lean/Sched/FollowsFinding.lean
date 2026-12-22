import Sched.NvicPending
import Sched.RestoreK
import Sched.Sporadic
open Aeneas Aeneas.Std Result

/-! # `FollowsNone` holds of no invariant at a state whose Job can lock (2026-12-04)

`FollowsNone I cfg P` (`Sched/NvicPending.lean`) asks, of every state of
`I` and every lock `Kernel::svc_lock` grants from it with `Sched::select`
returning no Task, that the run has transitions to a state of `I` with the
Kernel state the call returned; the same for the unlock. The Kernel grants
a lock whenever the Task may access the Resource, does not hold it and the
lock stack has room: it counts nothing per Job. The run's only transition
that lengthens the lock stack, `KStep.lock`, takes at least one unit of the
execution the Job still needs (since 2026-12-22; until then it took one of
a count of locks per Job, `rl`, set at a dispatch), and that execution is
set at a dispatch from the pending Job's and only falls.

This file proves the consequence that was argued on 2026-12-04:

- `follows_none_unsat`: for a configuration whose Tasks are all
  non-periodic with a positive minimum inter-arrival time, **no `I` with
  `FollowsNone I cfg P` holds of a state from whose Kernel state a lock is
  granted and its unlock returns that Kernel state**, `Sched::select`
  returning no Task in both.
- `follows_hw_unsat`: the same from a state whose Kernel has not started,
  with `FollowsHw`: the Kernel starts, dispatches a Task, grants a lock and
  its unlock, then grants the lock again with its unlock returning the
  Kernel state before it.

The hypotheses about the Kernel in both are results of the Kernel's own
functions, stated, not derived here: that a second lock and unlock of the
same Resource by a Job return the Kernel state they started from (the
first round leaves the stale entry of the lock stack in place, and a
granted lock and unlock change the scheduler state alone) is read from
`Sched::lock` and `Sched::unlock`, not proven in this file.
(Since 2026-12-11 it is proven, in `Sched/LockRound.lean`:
`follows_none_unsat_round` and `follows_hw_unsat_round` need one granted
lock and unlock. Configurations with Periodic_Tasks:
`Sched/FollowsPeriodic.lean`.)

How. `allowance` is the execution the run can still take without a
Release being made: what every Task's Job in progress still needs and what
its pending Job will ask for. No transition raises it but one that
makes a Release pending (`kstep_ghost`); a transition that lengthens the
lock stack is `KStep.lock`, which lowers it (`kstep_len`, the proof of
`kstep_shape` with the ghost side kept). A Release of a non-periodic Task
made pending moves the Task's last due instant forward
(`kstep_sprel`, `Sched/Sporadic.lean`), and nothing moves it back, so a
stretch of the run that returns to a Kernel state makes none. Each round
of lock and unlock therefore lowers the allowance, which is a natural
number.

What is not here: the same for a configuration with a Periodic_Task (a
Periodic_Task's Release moves its nominal instant, `kstep_nomrel`, except
its last one; `Sched/FollowsPeriodic.lean` has every case but that one),
and the Kernel-side hypotheses exhibited on a generated configuration.


Since 2026-12-11 (evening) the `Follows*` structures take a relation `G`
of the transitions asked of the run (`Sched/EntryRun.lean`). The
statements of this file are of the structures with every transition in
`G` (`fun _ _ => True`), which is what they were when this was written;
with a smaller relation the structures have witnesses
(`Sched/FollowsWitness.lean`).

Handwritten; no `sorry`. -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-! ## The allowance -/

/-- The execution one Task can still take with no Release made: what its
Job in progress still needs and what its pending Job will ask for. A lock
takes at least one unit of it (`KStep.lock`), so it bounds the locks. (Until
2026-12-22 the run counted locks per Job and this was that count.) -/
def allowAt (run pend : Nat) : Nat := run + pend

theorem allowAt_le {run pend run' pend' : Nat} (h1 : run' ≤ run) (h2 : pend' ≤ pend) :
    allowAt run' pend' ≤ allowAt run pend := by
  unfold allowAt
  omega

theorem allowAt_dispatch (run pend : Nat) : allowAt pend 0 ≤ allowAt run pend := by
  unfold allowAt
  omega

theorem allowAt_lock {run pend c : Nat} (h0 : 0 < c) (hc : c < run) :
    allowAt (run - c) pend < allowAt run pend := by
  unfold allowAt
  omega

/-- Task `u`'s part of the allowance in a state of the run. -/
def allowOf (_P : Params) (x : KSt NT NR NP NL NS NE) (u : Nat) : Nat :=
  allowAt (x.run u) (x.pend u)

theorem normRun_le (s : logic.sched.Sched NT NR NL) (run : Nat → Nat) (u : Nat) :
    normRun s run u ≤ run u := by
  unfold normRun
  split <;> omega

theorem normPend_le (s : logic.sched.Sched NT NR NL) (pend : Nat → Nat) (u : Nat) :
    normPend s pend u ≤ pend u := by
  unfold normPend
  split <;> omega

theorem upd_take_le (f : Nat → Nat) (a c x : Nat) :
    Function.update f a (f a - c) x ≤ f x := by
  by_cases e : x = a
  · subst e; simp
  · rw [Function.update_of_ne e]

theorem upd_zero_le (f : Nat → Nat) (v u : Nat) : Function.update f v 0 u ≤ f u := by
  by_cases e : u = v
  · subst e; simp
  · rw [Function.update_of_ne e]

/-- The allowance of a state: over every value a Task's index can take. -/
def allowance (P : Params) (x : KSt NT NR NP NL NS NE) : Nat :=
  ∑ u ∈ Finset.range 256, allowOf P x u

theorem normRun_pos {s : logic.sched.Sched NT NR NL} {run : Nat → Nat} {u : Nat}
    (h : 0 < normRun s run u) : 0 < run u := by
  unfold normRun at h
  split at h
  · omega
  · exact h

theorem normPend_pos {s : logic.sched.Sched NT NR NL} {pend : Nat → Nat} {u : Nat}
    (h : 0 < normPend s pend u) : 0 < pend u := by
  unfold normPend at h
  split at h
  · omega
  · exact h

/-- A Release of Task `u` is made pending from `x` to `y`. -/
def MadeAt (x y : KSt NT NR NP NL NS NE) (u : Nat) : Prop :=
  rel y.k.sched u = 1 ∧ rel x.k.sched u ≠ 1

/-- **No transition raises a Task's part of the allowance unless it makes
a Release pending.** -/
theorem kstep_ghost {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) :
    (∃ u, MadeAt x y u) ∨ ∀ u, allowOf P y u ≤ allowOf P x u := by
  have norm : ∀ (s : logic.sched.Sched NT NR NL) (run pend : Nat → Nat) (u : Nat),
      allowAt (normRun s run u) (normPend s pend u) ≤ allowAt (run u) (pend u) :=
    fun s run pend u => allowAt_le (normRun_le s run u) (normPend_le s pend u)
  have zero : ∀ (run pend : Nat → Nat) (v u : Nat),
      allowAt (Function.update run v 0 u) (pend u) ≤ allowAt (run u) (pend u) :=
    fun run pend v u => allowAt_le (upd_zero_le run v u) (Nat.le_refl _)
  cases hs with
  | jarrive t ht hsp => exact Or.inr fun u => Nat.le_refl _
  | earrive q hq hsp => exact Or.inr fun u => Nat.le_refl _
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      exact Or.inl ⟨t.val, hc.2, by omega⟩
    · exact Or.inr fun u => norm _ _ _ u
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      exact Or.inl ⟨t.val, hc.2, by omega⟩
    · exact Or.inr fun u => norm _ _ _ u
  | dispatch t pc c k' hk hsel hc hs =>
    refine Or.inr fun u => ?_
    unfold allowOf
    dsimp only
    by_cases e : u = t.val
    · subst e
      simp only [Function.update_self]
      exact allowAt_dispatch _ _
    · simp only [Function.update_of_ne e]
      exact Nat.le_refl _
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    refine Or.inr fun u => ?_
    unfold allowOf
    dsimp only
    exact allowAt_le (upd_take_le _ _ _ _) (Nat.le_refl _)
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    refine Or.inr fun u => ?_
    unfold allowOf
    dsimp only
    exact allowAt_le (upd_take_le _ _ _ _) (Nat.le_refl _)
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs => exact Or.inr fun u => zero _ _ _ u
  | unwind ec k' hs => exact Or.inr fun u => zero _ _ _ u
  | resp partition response cause t k' hs => exact Or.inr fun u => norm _ _ _ u
  | faulted kind kn k' hs => exact Or.inr fun u => norm _ _ _ u
  | faulted_of kind t k' hs => exact Or.inr fun u => norm _ _ _ u
  | bserved t i k' hs => exact Or.inr fun u => norm _ _ _ u
  | opend i k1 k' hcode h1 hs => exact Or.inr fun u => norm _ _ _ u
  | settle r k' hs => exact Or.inr fun u => Nat.le_refl _
  | observed now k' hs => exact Or.inr fun u => Nat.le_refl _
  | charged t rc b hs => exact Or.inr fun u => Nat.le_refl _
  | acked_reinit p k' hs => exact Or.inr fun u => Nat.le_refl _
  | acked_stop p k' hs => exact Or.inr fun u => Nat.le_refl _
  | logged kind task partition prs detail k' hs => exact Or.inr fun u => Nat.le_refl _
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      exact Or.inl ⟨t.val, hc.2, by omega⟩
    · exact Or.inr fun u => norm _ _ _ u
  | deadline q c t i k' hq hk hw hc hdl hs => exact Or.inr fun u => norm _ _ _ u
  | plain_h q c k' hq hk hw hc hnd i hcode hs => exact Or.inr fun u => Nat.le_refl _
  | svc_h hsel hk c k' hd hrun hre hal hcode => exact Or.inr fun u => Nat.le_refl _
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    exact Or.inr fun u => Nat.le_refl _
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact Or.inr fun u => zero _ _ _ u
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact Or.inr fun u => Nat.le_trans (norm _ _ _ u) (zero _ _ _ u)
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact Or.inr fun u => norm _ _ _ u
  | ktick hk hj => exact Or.inr fun u => Nat.le_refl _
  | idle hsel hk hj hd => exact Or.inr fun u => Nat.le_refl _
  | exec hsel hk hj hd hr hal =>
    refine Or.inr fun u => ?_
    unfold allowOf
    dsimp only
    exact allowAt_le (upd_take_le _ _ _ _) (Nat.le_refl _)

/-- **A transition that lengthens the lock stack is `KStep.lock`**: the
transition takes `c` units, at least one and fewer than the execution the
Job on top has left, from that execution. (`kstep_shape`'s
proof, with what the lock does to the accounts.) -/
theorem kstep_len {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) :
    y.k.sched.lock_len.val ≤ x.k.sched.lock_len.val ∨
    (∃ c, 0 < c ∧ c < x.run x.top ∧
      y.run = Function.update x.run x.top (x.run x.top - c) ∧ y.pend = x.pend) := by
  cases hs with
  | jarrive t ht hsp => exact Or.inl (Nat.le_refl _)
  | earrive q hq hsp => exact Or.inl (Nat.le_refl _)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases periodic_release_eff hs with ⟨_, hmp⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2).1
    · exact Or.inl (down_rsteps hrs).1
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases intake_release_eff hs with ⟨_, hmp⟩ | ⟨s1, _, hdf, hrs⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2).1
    · exact Or.inl (down_trans (down_same (defer_views hdf).2.2.2.2.2) (down_rsteps hrs)).1
    · exact Or.inl (down_rsteps hrs).1
  | dispatch t pc c k' hk hsel hc hs =>
    exact Or.inl (down_same (start_views (dispatch_eff hs)).2.2.2.2.2.2).1
  | lock hsel hk r a c k' hrun hrl hc ha hal hs => exact Or.inr ⟨max c 1, by omega, hrl, rfl, rfl⟩
  | unlock hsel hk r c k' hrun hru hc hal hs =>
    exact Or.inl (down_unlock (svc_unlock_eff hs)).1
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact Or.inl (down_finish_top hf).1
  | unwind ec k' hs =>
    obtain ⟨r, hf⟩ := job_return_eff hs
    exact Or.inl (down_finish_top hf).1
  | resp partition response cause t k' hs => exact Or.inl (down_rsteps (apply_response_r hs)).1
  | faulted kind kn k' hs => exact Or.inl (down_rsteps (fault_r hs)).1
  | faulted_of kind t k' hs => exact Or.inl (down_rsteps (fault_of_r hs)).1
  | bserved t i k' hs => exact Or.inl (down_rsteps (budget_event_eff hs)).1
  | opend i k1 k' hcode h1 hs =>
    have hr := enter_safe_state_r hs
    rw [h1] at hr
    exact Or.inl (down_rsteps hr).1
  | settle r k' hs => exact Or.inl (down_eq (settle_sched hs)).1
  | observed now k' hs => exact Or.inl (down_eq (observe_sched hs)).1
  | charged t rc b hs => exact Or.inl (Nat.le_refl _)
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact Or.inl (Nat.le_refl _)
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact Or.inl (Nat.le_refl _)
  | logged kind task partition prs detail k' hs =>
    exact Or.inl (down_eq (push_event_sched hs)).1
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    rw [ite_k (k' := k') rfl rfl]
    rcases deferred_release_eff hs with ⟨_, hmp⟩ | hrs
    · exact Or.inl (down_same (make_pending_views hmp).2.2.2.2.2).1
    · exact Or.inl (down_rsteps hrs).1
  | deadline q c t i k' hq hk hw hc hdl hs =>
    exact Or.inl (down_rsteps (deadline_miss_eff hs)).1
  | plain_h q c k' hq hk hw hc hnd i hcode hs => exact Or.inl (down_eq hs).1
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    rcases hcode with e | ⟨kind, t, h⟩
    · exact Or.inl (down_eq (by rw [e])).1
    · exact Or.inl (down_eq (record_event_sched h)).1
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs => exact Or.inl (down_eq hs).1
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact Or.inl (down_finish_top hs).1
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact Or.inl (down_trans (down_finish_top hs) (down_rsteps hrs)).1
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact Or.inl (down_rsteps (budget_event_eff hcode)).1
  | ktick hk hj => exact Or.inl (Nat.le_refl _)
  | idle hsel hk hj hd => exact Or.inl (Nat.le_refl _)
  | exec hsel hk hj hd hr hal => exact Or.inl (Nat.le_refl _)

/-! ## The Kernel's side: a Release made pending is not undone -/

/-- A held Release of Task `u` is deferred to one MIT after the last due
instant. -/
def HeldOk (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE)
    (u : Nat) : Prop :=
  rel k.sched u = 2 → hlOf k u = true ∧ duOf k u = ldOf k u + cfgPeriod cfg u

/-- Task `u`'s last due instant, counted from one, or zero when no Release
of it was ever accepted. -/
def dueRank (k : logic.kernel.Kernel NT NR NP NL NS NE) (u : Nat) : Nat :=
  if hlOf k u = true then ldOf k u + 1 else 0

/-- What a transition does to a non-periodic Task with a positive MIT:
the held Release stays as `HeldOk` says, the rank does not fall, and it
rises when a Release of the Task is made pending. -/
theorem spat_rank {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {u : Nat}
    (hrel : SpAtRel cfg k k' u) (hnp : npk cfg u) (hper : 0 < cfgPeriod cfg u)
    (hh : HeldOk cfg k u) :
    HeldOk cfg k' u ∧ dueRank k u ≤ dueRank k' u ∧
    (rel k'.sched u = 1 → rel k.sched u ≠ 1 → dueRank k u < dueRank k' u) := by
  unfold HeldOk dueRank at *
  rcases hrel with ⟨ehl, eld, edu, h2, h1⟩ | ⟨hl', hspace, r0, r1⟩ | ⟨hl, hl', eld, edu, rne⟩ |
    ⟨r2, hl', eld, r1⟩
  · refine ⟨fun e => ?_, ?_, fun e1 e0 => absurd (h1 hnp e1) e0⟩
    · rw [ehl, eld, edu]; exact hh (h2 e)
    · rw [ehl, eld]
  · refine ⟨fun e => by omega, ?_, fun _ _ => ?_⟩ <;>
    · rw [ite_eq_left hl']
      split
      · rename_i hl
        have := hspace hl
        omega
      · omega
  · refine ⟨fun _ => ⟨hl', by omega⟩, ?_, fun e1 _ => absurd e1 rne⟩
    rw [ite_eq_left hl, ite_eq_left hl', eld]
  · obtain ⟨hl, hdu⟩ := hh r2
    refine ⟨fun e => by omega, ?_, fun _ _ => ?_⟩ <;>
    · rw [ite_eq_left hl, ite_eq_left hl']
      omega

/-- A Release state of one is of a Task. -/
theorem rel_one_lt {s : logic.sched.Sched NT NR NL} {u : Nat} (h : rel s u = 1) : u < NT.val := by
  by_contra hn
  unfold rel at h
  have hl : s.release.val.length = NT.val := s.release.property
  rw [getElem!_neg _ _ (by omega)] at h
  simp at h

/-! ## A stretch of the run -/

/-- The configuration's Tasks are all non-periodic with a positive MIT. -/
def AllSporadic (cfg : logic.Config NT NR NP) : Prop :=
  ∀ u, u < NT.val → npk cfg u ∧ 0 < cfgPeriod cfg u

/-- What one transition gives. -/
theorem kstep_fall {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : AllSporadic cfg) {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y)
    (hh : ∀ u, u < NT.val → HeldOk cfg x.k u) :
    (∀ u, u < NT.val → HeldOk cfg y.k u) ∧
    (∀ u, u < NT.val → dueRank x.k u ≤ dueRank y.k u) ∧
    ((∀ u, u < NT.val → dueRank y.k u ≤ dueRank x.k u) →
      allowance P y ≤ allowance P x ∧
      (x.k.sched.lock_len.val < y.k.sched.lock_len.val → allowance P y < allowance P x)) := by
  have hsp := kstep_sprel hs
  have hr := fun u (hu : u < NT.val) =>
    spat_rank (hsp u hu) (hcfg u hu).1 (hcfg u hu).2 (hh u hu)
  refine ⟨fun u hu => (hr u hu).1, fun u hu => (hr u hu).2.1, fun hback => ?_⟩
  have hle : ∀ u, allowOf P y u ≤ allowOf P x u := by
    rcases kstep_ghost (P := P) hs with ⟨u, h1, h0⟩ | h
    · have hu := rel_one_lt h1
      have := (hr u hu).2.2 h1 h0
      have := hback u hu
      omega
    · exact h
  refine ⟨Finset.sum_le_sum fun u _ => hle u, fun hlen => ?_⟩
  rcases kstep_len hs with h | ⟨c, hc0, hc, erun, epend⟩
  · omega
  · have htop : x.top ∈ Finset.range 256 := by
      rw [Finset.mem_range]
      unfold KSt.top stk
      scalar_tac
    refine Finset.sum_lt_sum (fun u _ => hle u) ⟨x.top, htop, ?_⟩
    unfold allowOf
    rw [erun, epend, Function.update_self]
    exact allowAt_lock hc0 hc

/-- The same over a stretch of the run. -/
theorem ksteps_fall {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : AllSporadic cfg) {x y : KSt NT NR NP NL NS NE} (hs : KSteps cfg P x y)
    (hh : ∀ u, u < NT.val → HeldOk cfg x.k u) :
    (∀ u, u < NT.val → HeldOk cfg y.k u) ∧
    (∀ u, u < NT.val → dueRank x.k u ≤ dueRank y.k u) ∧
    ((∀ u, u < NT.val → dueRank y.k u ≤ dueRank x.k u) →
      allowance P y ≤ allowance P x ∧
      (x.k.sched.lock_len.val < y.k.sched.lock_len.val → allowance P y < allowance P x)) := by
  induction hs with
  | refl => exact ⟨hh, fun _ _ => Nat.le_refl _, fun _ => ⟨Nat.le_refl _, fun h => by omega⟩⟩
  | step y z _ hyz ih =>
    obtain ⟨hy, m1, a1⟩ := ih
    obtain ⟨hz, m2, a2⟩ := kstep_fall (P := P) hcfg hyz hy
    refine ⟨hz, fun u hu => Nat.le_trans (m1 u hu) (m2 u hu), fun hback => ?_⟩
    have b1 : ∀ u, u < NT.val → dueRank y.k u ≤ dueRank x.k u := fun u hu => by
      have := m2 u hu
      have := hback u hu
      omega
    have b2 : ∀ u, u < NT.val → dueRank z.k u ≤ dueRank y.k u := fun u hu => by
      have := m1 u hu
      have := hback u hu
      omega
    obtain ⟨l1, s1⟩ := a1 b1
    obtain ⟨l2, s2⟩ := a2 b2
    refine ⟨Nat.le_trans l2 l1, fun hlen => ?_⟩
    by_cases c : x.k.sched.lock_len.val < y.k.sched.lock_len.val
    · have := s1 c
      omega
    · have := s2 (by omega)
      omega

/-! ## The finding -/

/-- **No invariant with `FollowsNone` holds of a state from whose Kernel
state a lock is granted and its unlock returns that Kernel state.** The
configuration's Tasks are non-periodic with a positive MIT; `Sched::select`
returns no Task in both Kernel states; a held Release, if there is one, is
as the Kernel leaves it (`HeldOk`). -/
theorem follows_none_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : AllSporadic cfg) (F : FollowsNone I (fun _ _ => True) cfg P)
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8}
    (hheld : ∀ u, u < NT.val → HeldOk cfg k u)
    (hsel : logic.sched.Sched.select k.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1))
    (hsel1 : logic.sched.Sched.select k1.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock k1 cfg r = ok (true, k))
    (x : KSt NT NR NP NL NS NE) (hI : I x) (hk : x.k = k) : False := by
  have hlen : k.sched.lock_len.val < k1.sched.lock_len.val := by
    have := (lock_views (svc_lock_eff hlock)).2.2.2.1
    omega
  suffices h : ∀ n (x : KSt NT NR NP NL NS NE), allowance P x ≤ n → I x → x.k = k → False from
    h _ x (Nat.le_refl _) hI hk
  intro n
  induction n with
  | zero =>
    intro x hn hI hk
    subst hk
    obtain ⟨y1, p1, e1, I1⟩ := F.lock x r true k1 hI trivial hsel hlock
    obtain ⟨hy1, m1, a1⟩ := ksteps_fall (P := P) hcfg p1 hheld
    obtain ⟨y2, p2, e2, I2⟩ := F.unlock y1 r true x.k I1 trivial (by rw [e1]; exact hsel1)
      (by rw [e1]; exact hunlock)
    obtain ⟨_, m2, _⟩ := ksteps_fall (P := P) hcfg p2 hy1
    have := (a1 (fun u hu => by have := m2 u hu; rw [e2] at this; exact this)).2
      (by rw [e1]; exact hlen)
    omega
  | succ n ih =>
    intro x hn hI hk
    subst hk
    obtain ⟨y1, p1, e1, I1⟩ := F.lock x r true k1 hI trivial hsel hlock
    obtain ⟨hy1, m1, a1⟩ := ksteps_fall (P := P) hcfg p1 hheld
    obtain ⟨y2, p2, e2, I2⟩ := F.unlock y1 r true x.k I1 trivial (by rw [e1]; exact hsel1)
      (by rw [e1]; exact hunlock)
    obtain ⟨_, m2, a2⟩ := ksteps_fall (P := P) hcfg p2 hy1
    have s1 := (a1 (fun u hu => by have := m2 u hu; rw [e2] at this; exact this)).2
      (by rw [e1]; exact hlen)
    have l2 := (a2 (fun u hu => by have := m1 u hu; rw [e2]; exact this)).1
    exact ih y2 (by omega) I2 e2

/-- **The same from the start of an execution.** With `FollowsHw` and an
invariant that holds of a state whose Kernel has not started: if the Kernel
starts, dispatches a Task, grants it a lock and the unlock, and then grants
the same lock again with its unlock returning the Kernel state before it
(each a result of the Kernel's own function, `Sched::select` returning no
Task where the Job runs), there is a contradiction. The hypotheses about
the Kernel are those of an execution in which a Job enters a
Critical_Section twice. -/
theorem follows_hw_unsat {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : AllSporadic cfg) (F : FollowsHw I (fun _ _ => True) cfg P)
    {k0 ka kb kc k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {t r : U8} {pc : U32}
    (x0 : KSt NT NR NP NL NS NE) (hI : I x0) (hk0 : x0.k = k0)
    (h0 : k0.started = false)
    (hstart : logic.kernel.Kernel.start k0 cfg = ok ka)
    (hst : ka.started = true)
    (hsela : logic.sched.Sched.select ka.sched cfg = ok (some t))
    (hdisp : logic.kernel.Kernel.dispatch ka cfg t pc = ok kb)
    (hselb : logic.sched.Sched.select kb.sched cfg = ok none)
    (hlock0 : logic.kernel.Kernel.svc_lock kb cfg r = ok (true, kc))
    (hselc : logic.sched.Sched.select kc.sched cfg = ok none)
    (hunlock0 : logic.kernel.Kernel.svc_unlock kc cfg r = ok (true, k))
    (hheld : ∀ u, u < NT.val → HeldOk cfg k u)
    (hsel : logic.sched.Sched.select k.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1))
    (hsel1 : logic.sched.Sched.select k1.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock k1 cfg r = ok (true, k)) : False := by
  subst hk0
  obtain ⟨xa, _, ea, Ia⟩ := F.start x0 ka hI trivial h0 hstart
  obtain ⟨xb, _, eb, Ib⟩ := F.dispatch xa t pc kb Ia trivial (by rw [ea]; exact hst)
    (by rw [ea]; exact hsela) (by rw [ea]; exact hdisp)
  obtain ⟨xc, _, ec, Ic⟩ := F.lock xb r true kc Ib trivial (by rw [eb]; exact hselb)
    (by rw [eb]; exact hlock0)
  obtain ⟨xd, _, ed, Id⟩ := F.unlock xc r true k Ic trivial (by rw [ec]; exact hselc)
    (by rw [ec]; exact hunlock0)
  exact follows_none_unsat hcfg F.toFollowsNone hheld hsel hlock hsel1 hunlock xd Id ed

end P18
