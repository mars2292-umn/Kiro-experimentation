import Sched.LockRound
import Sched.TimeCount
open Aeneas Aeneas.Std Result

/-! # The lock finding for configurations with Periodic_Tasks (2026-12-11)

`follows_none_unsat` (`Sched/FollowsFinding.lean`) is stated for
configurations whose Tasks are all non-periodic: its measure of what the
Kernel has done is each Task's last due instant, which a periodic Release
does not move. This file adds the Periodic_Task's own measure, the nominal
instant and the count of nominal instants (`timing.nominal`, `timing.k`),
which `Timing::advance_periodic` moves at every periodic Release but the
last.

- `advance_full`, `periodic_release_adv`: `periodic_release` leaves the
  nominal instants and the counts, and then a Periodic_Task has no further
  nominal instant (`¬ NotLast`); or it moves the Task's instant by its
  period and its count by one. `kstep_jrel`: every transition keeps each
  Task's instant and count or moves them together.
- `kstep_ghost2`: a transition raises a Task's part of the allowance only
  by making a Release of that Task pending, through one of three
  functions (`MadeBy`). `made_rank`: that raises the Task's last due
  instant or nominal instant, unless it is a Periodic_Task with no further
  nominal instant.
- `kstep_fall2`, `ksteps_fall2`: over a stretch of the run that returns to
  the ranks it started from, with every Periodic_Task having a further
  nominal instant at its start, the allowance does not rise and falls
  when the lock stack grows.
- `follows_none_unsat_mixed`, `follows_none_unsat_mixed_round`,
  `follows_hw_unsat_mixed`: the finding for configurations with Tasks of
  both kinds.

**Not covered: a Periodic_Task at its last nominal instant.** There
`periodic_release` makes a Release and moves no field of the Kernel's
timing state (`advance_periodic` returns no instant), and it does so again
if called again: nothing in the Kernel's timing state records that
Release, and the argument has no measure there. The hypothesis `NotLast`
excludes it at the Kernel state of the lock. No
`sorry`.

Since 2026-12-11 (evening) the `Follows*` structures take a relation `G`
of the transitions asked of the run (`Sched/EntryRun.lean`). The
statements of this file are of the structures with every transition in
`G` (`fun _ _ => True`), which is what they were when this was written;
with a smaller relation the structures have witnesses
(`Sched/FollowsWitness.lean`). -/

namespace P18
open rsk_kernel rsk_kernel.rsk_logic

variable {NT NR NL NP NS NE : Usize}

/-- Task `u`'s count of nominal instants in the Kernel's state. -/
def cntOf (k : logic.kernel.Kernel NT NR NP NL NS NE) (u : Nat) : Nat :=
  (k.timing.k.val[u]!).val

/-- Task `u` has a further nominal instant: the next one is within the
operating duration and the count has room. This is the condition under
which `Timing::advance_periodic` moves the nominal instant. -/
def NotLast (cfg : logic.Config NT NR NP) (k : logic.kernel.Kernel NT NR NP NL NS NE)
    (u : Nat) : Prop :=
  nomOf k u + cfgPeriod cfg u ≤ cfg.operating_duration.val ∧ cntOf k u < U64.max

/-- `Timing::advance_periodic` in full: nothing changed, and then the Task
has no further nominal instant; or the nominal instant moved by the Task's
period and the count by one, those of the other Tasks as they were. -/
theorem advance_full {tm tm' : logic.time.Timing NT} {cfg : logic.Config NT NR NP}
    {t : U8} {o : Option U64}
    (h : logic.time.Timing.advance_periodic tm cfg t = ok (o, tm')) :
    (tm' = tm ∧
      ¬ ((tm.nominal.val[t.val]!).val + cfgPeriod cfg t.val ≤ cfg.operating_duration.val ∧
        (tm.k.val[t.val]!).val < U64.max)) ∨
    ((∀ u, (tm'.nominal.val[u]!).val =
        if u = t.val then (tm.nominal.val[t.val]!).val + cfgPeriod cfg t.val
        else (tm.nominal.val[u]!).val) ∧
      (∀ u, (tm'.k.val[u]!).val =
        if u = t.val then (tm.k.val[t.val]!).val + 1 else (tm.k.val[u]!).val)) := by
  unfold logic.time.Timing.advance_periodic at h
  simp only [bind_eq_ok, lift, bind_ok] at h
  obtain ⟨tc, htc, n, hn, h⟩ := h
  obtain ⟨_, htc'⟩ := index_ok' htc
  obtain ⟨_, hn'⟩ := index_ok hn
  rw [U8.cast_Usize_val_eq] at htc' hn'
  have hper : cfgPeriod cfg t.val = tc.period.val := by unfold cfgPeriod; rw [htc']
  rw [hper, ← hn']
  cases hadd : U64.checked_add n tc.period with
  | none =>
    rw [hadd] at h
    simp only at h
    have h := ok_inj h
    injection h with h1 h2
    refine Or.inl ⟨h2.symm, fun hc => ?_⟩
    have := U64.checked_add_bv_spec n tc.period
    rw [hadd] at this
    simp only at this
    scalar_tac
  | some next =>
    rw [hadd] at h
    simp only at h
    have hnext : next.val = n.val + tc.period.val := by
      have := U64.checked_add_bv_spec n tc.period
      rw [hadd] at this
      simp only at this
      scalar_tac
    split at h
    · rename_i hle
      simp only [bind_eq_ok] at h
      obtain ⟨i3, hi3, h⟩ := h
      obtain ⟨_, hi3'⟩ := index_ok hi3
      rw [U8.cast_Usize_val_eq] at hi3'
      split at h
      · rename_i hmax
        have h := ok_inj h
        injection h with h1 h2
        refine Or.inl ⟨h2.symm, fun hc => ?_⟩
        rw [← hi3', hmax] at hc
        have hmv : (core.num.U64.MAX).val = 18446744073709551615 := by
          simp [core.num.U64.MAX, U64.rMax]
        have hm2 : U64.max = 18446744073709551615 := by scalar_tac
        omega
      · simp only [bind_eq_ok] at h
        obtain ⟨i5, hi5, i6, hi6, a, ha, a1, ha1, h⟩ := h
        have h := ok_inj h
        injection h with h1 h2
        subst h2
        rw [hi3] at hi5
        cases ok_inj hi5
        obtain ⟨hb, rfl⟩ := update_ok ha
        obtain ⟨hb1, rfl⟩ := update_ok ha1
        have h6 : i6.val = i3.val + 1 := u64_add_ok hi6
        refine Or.inr ⟨fun u => ?_, fun u => ?_⟩
        · dsimp only
          rw [get_set _ _ _ _ hb1, U8.cast_Usize_val_eq]
          split
          · omega
          · rfl
        · dsimp only
          rw [get_set _ _ _ _ hb, U8.cast_Usize_val_eq]
          split
          · rw [h6, hi3']
          · rfl
    · rename_i hgt
      have h := ok_inj h
      injection h with h1 h2
      refine Or.inl ⟨h2.symm, fun hc => ?_⟩
      scalar_tac

/-! ## The nominal instant and the count move together -/

/-- From `k` to `k'` every Task's nominal instant and count are where they
were, or the instant is one period of the Task later and the count one
more. -/
def JRel (cfg : logic.Config NT NR NP) (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∀ u, (nomOf k' u = nomOf k u ∧ cntOf k' u = cntOf k u) ∨
    (nomOf k' u = nomOf k u + cfgPeriod cfg u ∧ cntOf k' u = cntOf k u + 1)

theorem JRel.of_eq {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h : k'.timing.nominal = k.timing.nominal) (hc : k'.timing.k = k.timing.k) :
    JRel cfg k k' := by
  intro u
  left
  unfold nomOf cntOf
  rw [h, hc]
  exact ⟨rfl, rfl⟩

set_option maxHeartbeats 8000000 in
/-- `Kernel::periodic_release` on the nominal instants and the counts:
none moved, and then a Periodic_Task `t` has no further nominal instant;
or `t`'s instant moved by its period and its count by one. -/
theorem periodic_release_adv {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') :
    (k'.timing.nominal = k.timing.nominal ∧ k'.timing.k = k.timing.k ∧
      (¬ npk cfg t.val → ¬ NotLast cfg k t.val)) ∨
    ((∀ u, nomOf k' u = if u = t.val then nomOf k t.val + cfgPeriod cfg t.val else nomOf k u) ∧
      (∀ u, cntOf k' u = if u = t.val then cntOf k t.val + 1 else cntOf k u)) := by
  have h0 := h
  unfold logic.kernel.Kernel.periodic_release at h0
  simp only [bind_eq_ok, lift, bind_ok] at h0
  obtain ⟨tc, htc, nominal, hnom, tc1, htc1, h1⟩ := h0
  rw [htc] at htc1
  have e := ok_inj htc1
  subst e
  obtain ⟨_, htc'⟩ := index_ok' htc
  rw [U8.cast_Usize_val_eq] at htc'
  by_cases hk : tc.kind = logic.KIND_PERIODIC
  · have hkb : (tc.kind != logic.KIND_PERIODIC) = false := by rw [hk]; simp
    simp only [hkb, Bool.false_eq_true, ite_false, bind_eq_ok] at h1
    obtain ⟨i5, hi5, b, hb, sf, hsf, self1, hself1, h1⟩ := h1
    have htk : TimeKept k self1 := by
      peel hself1
      all_goals tk_close
    have hck : self1.timing.k = k.timing.k := by
      peel hself1
      all_goals ck_close
    simp only [Prod.exists] at h1
    obtain ⟨o, t1, hadv, h1⟩ := h1
    have ht1 : k'.timing = t1 := by
      peel h1
      all_goals rfl
    subst ht1
    rcases advance_full hadv with ⟨e, hl⟩ | ⟨hn, hc⟩
    · left
      rw [e]
      refine ⟨htk.2, hck, fun _ hnl => hl ?_⟩
      unfold NotLast nomOf cntOf at hnl
      rw [htk.2, hck]
      exact hnl
    · right
      unfold nomOf cntOf
      rw [← htk.2, ← hck]
      exact ⟨hn, hc⟩
  · have hne : (tc.kind != logic.KIND_PERIODIC) = true := by simp [hk]
    simp only [hne, ite_true, bind_eq_ok] at h1
    obtain ⟨sl, _, h1⟩ := h1
    have h1 := ok_inj h1
    subst h1
    left
    refine ⟨rfl, rfl, fun hnp => absurd (fun tc' htc2 => ?_) hnp⟩
    rw [htc'] at htc2
    cases htc2
    exact hk

theorem periodic_release_jrel {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.periodic_release k cfg t i = ok k') : JRel cfg k k' := by
  rcases periodic_release_adv h with ⟨e1, e2, _⟩ | ⟨hn, hc⟩
  · exact JRel.of_eq e1 e2
  · intro u
    rw [hn u, hc u]
    split
    · rename_i e
      subst e
      exact Or.inr ⟨rfl, rfl⟩
    · exact Or.inl ⟨rfl, rfl⟩

set_option maxHeartbeats 8000000 in
theorem serve_slot_jrel {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {i : Usize}
    (h : logic.kernel.Kernel.serve_slot k cfg i = ok k') : JRel cfg k k' := by
  unfold logic.kernel.Kernel.serve_slot at h
  peel h
  all_goals first
    | exact periodic_release_jrel h
    | exact JRel.of_eq (deferred_release_tk h).2 (deferred_release_ck h)
    | exact JRel.of_eq (deadline_miss_tk h).2 (deadline_miss_ck h)
    | exact JRel.of_eq (budget_event_tk h).2 (budget_event_ck h)
    | (refine JRel.of_eq ?_ ?_
       · repeat tk_step
       · repeat ck_step)

/-- Every transition of the run keeps each Task's nominal instant and
count, or moves them together. -/
theorem kstep_jrel {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (h : KStep cfg P x y) : JRel cfg x.k y.k := by
  cases h with
  | jarrive => exact JRel.of_eq rfl rfl
  | earrive => exact JRel.of_eq rfl rfl
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    have := periodic_release_jrel hs
    split <;> exact this
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    have := JRel.of_eq (cfg := cfg) (intake_release_nom hs) (intake_release_cnt hs)
    split <;> exact this
  | dispatch t pc c k' hk hsel hc hs => exact JRel.of_eq (dispatch_tk hs).2 (dispatch_ck hs)
  | lock hsel hk r a c k' hrun hrl hc ha hal hs => exact JRel.of_eq (svc_lock_tk hs).2 (svc_lock_ck hs)
  | unlock hsel hk r c k' hrun hru hc hal hs => exact JRel.of_eq (svc_unlock_tk hs).2 (svc_unlock_ck hs)
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs => exact JRel.of_eq (job_return_tk hs).2 (job_return_ck hs)
  | unwind ec k' hs => exact JRel.of_eq (job_return_tk hs).2 (job_return_ck hs)
  | resp partition response cause t k' hs => exact JRel.of_eq (apply_response_tk hs).2 (apply_response_ck hs)
  | bserved t i k' hs => exact JRel.of_eq (budget_event_tk hs).2 (budget_event_ck hs)
  | opend i k1 k' hcode h1 hs => exact serve_slot_jrel hcode
  | settle r k' hs => exact JRel.of_eq (settle_tk hs).2 (settle_ck hs)
  | charged t rc b hs => exact JRel.of_eq rfl rfl
  | acked_reinit p k' hs =>
    obtain ⟨a, rfl⟩ := ack_reinit_upd hs
    exact JRel.of_eq rfl rfl
  | acked_stop p k' hs =>
    obtain ⟨a, rfl⟩ := ack_stop_dma_upd hs
    exact JRel.of_eq rfl rfl
  | logged kind task partition prs detail k' hs => exact JRel.of_eq (push_event_tk hs).2 (push_event_ck hs)
  | observed now k' hs => exact JRel.of_eq (observe_nom hs) (observe_cnt hs)
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    have := JRel.of_eq (cfg := cfg) (deferred_release_tk hs).2 (deferred_release_ck hs)
    split <;> exact this
  | deadline q c t i k' hq hk hw hc hdl hs => exact JRel.of_eq (deadline_miss_tk hs).2 (deadline_miss_ck hs)
  | plain_h q c k' hq hk hw hc hnd i hcode hs => exact serve_slot_jrel hcode
  | svc_h hsel hk c k' hd hrun hre hal hcode =>
    rcases hcode with e | ⟨kind, t, h⟩
    · exact JRel.of_eq (by rw [e]) (by rw [e])
    · exact JRel.of_eq (record_event_tk h).2 (record_event_ck h)
  | faulted kind kn k' hs => exact JRel.of_eq (fault_tk hs).2 (fault_ck hs)
  | faulted_of kind t k' hs => exact JRel.of_eq (fault_of_tk hs).2 (fault_of_ck hs)
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    exact JRel.of_eq (budget_event_tk hcode).2 (budget_event_ck hcode)
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact JRel.of_eq (budget_event_tk hcode).2 (budget_event_ck hcode)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact JRel.of_eq (budget_event_tk hcode).2 (budget_event_ck hcode)
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact JRel.of_eq (budget_event_tk hcode).2 (budget_event_ck hcode)
  | ktick => exact JRel.of_eq rfl rfl
  | idle => exact JRel.of_eq rfl rfl
  | exec => exact JRel.of_eq rfl rfl

/-! ## Which transition raises a Task's part of the allowance -/

/-- A Release of Task `u` is made pending from `k` to `k'` by one of the
three functions of the Kernel that make one. -/
def MadeBy (cfg : logic.Config NT NR NP) (k k' : logic.kernel.Kernel NT NR NP NL NS NE)
    (u : Nat) : Prop :=
  (∃ (t : U8) (i : Usize), u = t.val ∧
    logic.kernel.Kernel.periodic_release k cfg t i = ok k' ∧
    rel k.sched u = 0 ∧ rel k'.sched u = 1) ∨
  (∃ (t sp off : U8) (now : U64), u = t.val ∧
    logic.kernel.Kernel.intake_release k cfg t sp now off = ok k' ∧
    rel k.sched u = 0 ∧ rel k'.sched u = 1) ∨
  (∃ (t : U8) (i : Usize), u = t.val ∧
    logic.kernel.Kernel.deferred_release k cfg t i = ok k' ∧
    rel k.sched u = 2 ∧ rel k'.sched u = 1)

/-- **A transition raises a Task's part of the allowance only by making a
Release of that Task pending**, through `periodic_release`,
`intake_release` or `deferred_release`. (`kstep_ghost` Task by Task, with
the function named.) -/
theorem kstep_ghost2 {cfg : logic.Config NT NR NP} {P : Params}
    {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y) :
    ∀ u, allowOf P y u ≤ allowOf P x u ∨ MadeBy cfg x.k y.k u := by
  have norm : ∀ (s : logic.sched.Sched NT NR NL) (run pend rl : Nat → Nat) (u : Nat),
      allowAt (P.S u) (normRun s run u) (rl u) (normPend s pend u)
        ≤ allowAt (P.S u) (run u) (rl u) (pend u) := fun s run pend rl u =>
    allowAt_le (fun h => ⟨normRun_pos h, Nat.le_refl _⟩) normPend_pos
  have zero : ∀ (run pend rl : Nat → Nat) (v u : Nat),
      allowAt (P.S u) (Function.update run v 0 u) (rl u) (pend u)
        ≤ allowAt (P.S u) (run u) (rl u) (pend u) := fun run pend rl v u => by
    refine allowAt_le (fun h => ⟨?_, Nat.le_refl _⟩) id
    by_cases e : u = v
    · subst e; simp at h
    · rwa [Function.update_of_ne e] at h
  cases hs with
  | jarrive t ht hsp => exact fun u => Or.inl (Nat.le_refl _)
  | earrive q hq hsp => exact fun u => Or.inl (Nat.le_refl _)
  | periodic q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      intro u
      by_cases e : u = t.val
      · subst e
        exact Or.inr (Or.inl ⟨t, i, rfl, hs, hc.1, hc.2⟩)
      · left
        unfold allowOf
        dsimp only
        rw [Function.update_of_ne e]
    · exact fun u => Or.inl (norm _ _ _ _ u)
  | intake q t sp off now d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      intro u
      by_cases e : u = t.val
      · subst e
        exact Or.inr (Or.inr (Or.inl ⟨t, sp, off, now, rfl, hs, hc.1, hc.2⟩))
      · left
        unfold allowOf
        dsimp only
        rw [Function.update_of_ne e]
    · exact fun u => Or.inl (norm _ _ _ _ u)
  | dispatch t pc c k' hk hsel hc hs =>
    refine fun u => Or.inl ?_
    unfold allowOf
    dsimp only
    by_cases e : u = t.val
    · subst e
      simp only [Function.update_self]
      exact allowAt_dispatch _ _ _ _
    · simp only [Function.update_of_ne e]
      exact Nat.le_refl _
  | lock hsel hk r a c k' hrun hrl hc ha hal hs =>
    refine fun u => Or.inl ?_
    unfold allowOf
    dsimp only
    exact allowAt_le (fun h => ⟨h, by
      by_cases e : u = x.top
      · rw [e, Function.update_self]; omega
      · rw [Function.update_of_ne e]⟩) id
  | unlock hsel hk r c k' hrun hru hc hal hs => exact fun u => Or.inl (Nat.le_refl _)
  | finish hsel hk hj ec c k' hd hr0 hr hc hal hs => exact fun u => Or.inl (zero _ _ _ _ u)
  | unwind ec k' hs => exact fun u => Or.inl (zero _ _ _ _ u)
  | resp partition response cause t k' hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | faulted kind kn k' hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | faulted_of kind t k' hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | bserved t i k' hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | opend i k1 k' hcode h1 hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | settle r k' hs => exact fun u => Or.inl (Nat.le_refl _)
  | observed now k' hs => exact fun u => Or.inl (Nat.le_refl _)
  | charged t rc b hs => exact fun u => Or.inl (Nat.le_refl _)
  | acked_reinit p k' hs => exact fun u => Or.inl (Nat.le_refl _)
  | acked_stop p k' hs => exact fun u => Or.inl (Nat.le_refl _)
  | logged kind task partition prs detail k' hs => exact fun u => Or.inl (Nat.le_refl _)
  | deferred q t i d c k' hq hk hw hrel hnd hc hs hmade =>
    split
    · rename_i hc
      intro u
      by_cases e : u = t.val
      · subst e
        exact Or.inr (Or.inr (Or.inr ⟨t, i, rfl, hs, hc.1, hc.2⟩))
      · left
        unfold allowOf
        dsimp only
        rw [Function.update_of_ne e]
    · exact fun u => Or.inl (norm _ _ _ _ u)
  | deadline q c t i k' hq hk hw hc hdl hs => exact fun u => Or.inl (norm _ _ _ _ u)
  | plain_h q c k' hq hk hw hc hnd i hcode hs => exact fun u => Or.inl (Nat.le_refl _)
  | svc_h hsel hk c k' hd hrun hre hal hcode => exact fun u => Or.inl (Nat.le_refl _)
  | bevent_h hq harmed hk c k' hd hrun hrb hc t i hcode hs =>
    exact fun u => Or.inl (Nat.le_refl _)
  | overrun_h hq harmed hk hj c r k' hd hr0 hr hstop hrb hc hal t i hcode hs =>
    exact fun u => Or.inl (zero _ _ _ _ u)
  | overrun_p hq harmed hk hj c r s1 k' hd hr0 hr hstop hrb hc hal t i hcode hs hrs =>
    exact fun u => Or.inl (Nat.le_trans (norm _ _ _ _ u) (zero _ _ _ _ u))
  | bevent_r hq harmed hk c k' hd hrun hrb hc t i hcode =>
    exact fun u => Or.inl (norm _ _ _ _ u)
  | ktick hk hj => exact fun u => Or.inl (Nat.le_refl _)
  | idle hsel hk hj hd => exact fun u => Or.inl (Nat.le_refl _)
  | exec hsel hk hj hd hr hal =>
    refine fun u => Or.inl ?_
    unfold allowOf
    dsimp only
    refine allowAt_le (fun h => ⟨?_, Nat.le_refl _⟩) id
    by_cases e : u = x.top
    · rw [e]; omega
    · rwa [Function.update_of_ne e] at h

/-! ## What each of the three functions does to the Task's rank -/

/-- An intake that makes the Release pending accepted the event: the last
due instant is set, at least one MIT after the one before. -/
theorem intake_made_rank {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t sp off : U8} {now : U64}
    (h : logic.kernel.Kernel.intake_release k cfg t sp now off = ok k')
    (h0 : rel k.sched t.val = 0) (h1 : rel k'.sched t.val = 1) :
    hlOf k' t.val = true ∧
    (hlOf k t.val = true → ldOf k t.val + cfgPeriod cfg t.val ≤ ldOf k' t.val) := by
  rcases intake_release_sp h with ⟨hr0, hmp, rn, now1, d, hdec, hd, hacc⟩ |
    ⟨s1, rn, now1, d, a, tm2, hr0, hdf, hrs, hdec, hd, htd, hhl, hsw⟩ | ⟨hrs, hk⟩
  · obtain ⟨ht, hrv, _⟩ := make_pending_views hmp
    obtain ⟨_, ehl, eld, edu⟩ := accept_elem hacc
    have hci : (UScalar.cast .Usize t : Usize).val < NT.val := by
      rw [U8.cast_Usize_val_eq]; exact ht
    refine ⟨?_, ?_⟩
    · unfold hlOf
      rw [ehl, get_set _ _ _ _ hci, U8.cast_Usize_val_eq]
      simp
    · intro hl
      obtain ⟨tc, htc, hsp⟩ := (intake_decision_accept hdec hd).2 hl
      unfold ldOf cfgPeriod
      rw [eld, get_set _ _ _ _ hci, U8.cast_Usize_val_eq, htc]
      simpa using hsp
  · obtain ⟨ht, hdv, _⟩ := defer_views hdf
    have h2 := hdv t.val
    rw [ite_eq_left rfl] at h2
    rcases rsteps_rel hrs t.val with e | e <;> omega
  · rcases rsteps_rel hrs t.val with e | e <;> omega

/-- A deferred release that makes the Release pending sets the last due
instant to the instant the Release was deferred to. -/
theorem deferred_made_rank {k k' : logic.kernel.Kernel NT NR NP NL NS NE}
    {cfg : logic.Config NT NR NP} {t : U8} {i : Usize}
    (h : logic.kernel.Kernel.deferred_release k cfg t i = ok k')
    (h2 : rel k.sched t.val = 2) (h1 : rel k'.sched t.val = 1) :
    hlOf k' t.val = true ∧ ldOf k' t.val = duOf k t.val := by
  rcases deferred_release_sp h with ⟨hr2, hmp, a, hidx, hdc⟩ | ⟨hrs, hk⟩
  · obtain ⟨ht, hrv, _⟩ := make_pending_views hmp
    obtain ⟨_, ehl, eld, edu⟩ := deferred_due_clamped_elem hdc
    obtain ⟨_, ha⟩ := index_ok hidx
    have hci : (UScalar.cast .Usize t : Usize).val < NT.val := by
      rw [U8.cast_Usize_val_eq]; exact ht
    rw [U8.cast_Usize_val_eq] at ha
    refine ⟨?_, ?_⟩
    · unfold hlOf
      rw [ehl, get_set _ _ _ _ hci, U8.cast_Usize_val_eq]
      simp
    · unfold ldOf duOf
      rw [eld, get_set _ _ _ _ hci, U8.cast_Usize_val_eq, ite_eq_left rfl, ha]
  · rcases rsteps_rel hrs t.val with e | e <;> omega

/-- **A Release made pending raises the Task's rank**: its last due
instant (an intake, a deferred release) or its nominal instant (a periodic
release), unless the Task is a Periodic_Task with no further nominal
instant. -/
theorem made_rank {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {u : Nat}
    (hper : 0 < cfgPeriod cfg u) (hh : HeldOk cfg k u) (hm : MadeBy cfg k k' u) :
    dueRank k u < dueRank k' u ∨ nomOf k u < nomOf k' u ∨ (¬ npk cfg u ∧ ¬ NotLast cfg k u) := by
  rcases hm with ⟨t, i, rfl, hs, h0, h1⟩ | ⟨t, sp, off, now, rfl, hs, h0, h1⟩ |
    ⟨t, i, rfl, hs, h2, h1⟩
  · rcases periodic_release_adv hs with ⟨_, _, hl⟩ | ⟨hn, _⟩
    · by_cases hnp : npk cfg t.val
      · rw [periodic_release_np hnp hs] at h1
        omega
      · exact Or.inr (Or.inr ⟨hnp, hl hnp⟩)
    · have := hn t.val
      rw [ite_eq_left rfl] at this
      exact Or.inr (Or.inl (by omega))
  · obtain ⟨hl', hsp⟩ := intake_made_rank hs h0 h1
    left
    unfold dueRank
    rw [ite_eq_left hl']
    split
    · rename_i hl
      have := hsp hl
      omega
    · omega
  · obtain ⟨hl', eld⟩ := deferred_made_rank hs h2 h1
    obtain ⟨hl, hdu⟩ := hh h2
    left
    unfold dueRank
    rw [ite_eq_left hl', ite_eq_left hl]
    omega

/-! ## A stretch of the run, Periodic_Tasks included -/

/-- Every Task of the configuration has a positive period (a
Periodic_Task) or minimum inter-arrival time. -/
def PosPeriod (cfg : logic.Config NT NR NP) : Prop :=
  ∀ u, u < NT.val → 0 < cfgPeriod cfg u

/-- The ranks of `k` are not above those of `k'`: each Task's last due
instant, nominal instant and count. -/
def RankLe (k k' : logic.kernel.Kernel NT NR NP NL NS NE) : Prop :=
  ∀ u, u < NT.val →
    dueRank k u ≤ dueRank k' u ∧ nomOf k u ≤ nomOf k' u ∧ cntOf k u ≤ cntOf k' u

theorem RankLe.trans {k k' k'' : logic.kernel.Kernel NT NR NP NL NS NE}
    (h1 : RankLe k k') (h2 : RankLe k' k'') : RankLe k k'' := fun u hu => by
  have := h1 u hu
  have := h2 u hu
  omega

/-- Between two Kernel states of equal ranks, a further nominal instant of
one is a further nominal instant of the other. -/
theorem notlast_of_rank {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} (h1 : RankLe k k') (h2 : RankLe k' k)
    {u : Nat} (hu : u < NT.val) (h : NotLast cfg k u) : NotLast cfg k' u := by
  have := h1 u hu
  have := h2 u hu
  unfold NotLast at *
  omega

/-- What a transition does to a Task with a positive period, of either
kind: a held Release stays as `HeldOk` says and the last due instant's
rank does not fall. (`spat_rank` without the Task's kind.) -/
theorem spat_rank_any {cfg : logic.Config NT NR NP}
    {k k' : logic.kernel.Kernel NT NR NP NL NS NE} {u : Nat}
    (hrel : SpAtRel cfg k k' u) (hper : 0 < cfgPeriod cfg u) (hh : HeldOk cfg k u) :
    HeldOk cfg k' u ∧ dueRank k u ≤ dueRank k' u := by
  unfold HeldOk dueRank at *
  rcases hrel with ⟨ehl, eld, edu, h2, h1⟩ | ⟨hl', hspace, r0, r1⟩ | ⟨hl, hl', eld, edu, rne⟩ |
    ⟨r2, hl', eld, r1⟩
  · refine ⟨fun e => ?_, ?_⟩
    · rw [ehl, eld, edu]; exact hh (h2 e)
    · rw [ehl, eld]
  · refine ⟨fun e => by omega, ?_⟩
    rw [ite_eq_left hl']
    split
    · rename_i hl
      have := hspace hl
      omega
    · omega
  · refine ⟨fun _ => ⟨hl', by omega⟩, ?_⟩
    rw [ite_eq_left hl, ite_eq_left hl', eld]
  · obtain ⟨hl, hdu⟩ := hh r2
    refine ⟨fun e => by omega, ?_⟩
    rw [ite_eq_left hl, ite_eq_left hl']
    omega

/-- What one transition gives, for a configuration with Tasks of both
kinds: no rank falls; and if none rose and every Periodic_Task has a
further nominal instant, the allowance did not rise, and fell if the lock
stack grew. -/
theorem kstep_fall2 {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : PosPeriod cfg) {x y : KSt NT NR NP NL NS NE} (hs : KStep cfg P x y)
    (hh : ∀ u, u < NT.val → HeldOk cfg x.k u) :
    (∀ u, u < NT.val → HeldOk cfg y.k u) ∧ RankLe x.k y.k ∧
    (RankLe y.k x.k → (∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg x.k u) →
      allowance P y ≤ allowance P x ∧
      (x.k.sched.lock_len.val < y.k.sched.lock_len.val → allowance P y < allowance P x)) := by
  have hsp := kstep_sprel hs
  have hj := kstep_jrel hs
  have hr := fun u (hu : u < NT.val) => spat_rank_any (hsp u hu) (hcfg u hu) (hh u hu)
  refine ⟨fun u hu => (hr u hu).1, fun u hu => ⟨(hr u hu).2, ?_, ?_⟩, fun hback hnl => ?_⟩
  · rcases hj u with h | h <;> omega
  · rcases hj u with h | h <;> omega
  have hle : ∀ u, allowOf P y u ≤ allowOf P x u := by
    intro u
    rcases kstep_ghost2 (P := P) hs u with h | hm
    · exact h
    · have hu : u < NT.val := by
        rcases hm with ⟨_, _, _, _, _, h1⟩ | ⟨_, _, _, _, _, _, _, h1⟩ | ⟨_, _, _, _, _, h1⟩ <;>
          exact rel_one_lt h1
      have hb := hback u hu
      rcases made_rank (hcfg u hu) (hh u hu) hm with h | h | ⟨hnp, h⟩
      · omega
      · omega
      · exact absurd (hnl u hu hnp) h
  refine ⟨Finset.sum_le_sum fun u _ => hle u, fun hlen => ?_⟩
  rcases kstep_len hs with h | ⟨hrun, hrl, erun, epend, erl⟩
  · omega
  · have htop : x.top ∈ Finset.range 256 := by
      rw [Finset.mem_range]
      unfold KSt.top stk
      scalar_tac
    refine Finset.sum_lt_sum (fun u _ => hle u) ⟨x.top, htop, ?_⟩
    unfold allowOf
    rw [erun, epend, erl, Function.update_self]
    exact allowAt_lock hrun hrl

/-- The same over a stretch of the run. -/
theorem ksteps_fall2 {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : PosPeriod cfg) {x y : KSt NT NR NP NL NS NE} (hs : KSteps cfg P x y)
    (hh : ∀ u, u < NT.val → HeldOk cfg x.k u) :
    (∀ u, u < NT.val → HeldOk cfg y.k u) ∧ RankLe x.k y.k ∧
    (RankLe y.k x.k → (∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg x.k u) →
      allowance P y ≤ allowance P x ∧
      (x.k.sched.lock_len.val < y.k.sched.lock_len.val → allowance P y < allowance P x)) := by
  induction hs with
  | refl =>
    exact ⟨hh, fun _ _ => ⟨Nat.le_refl _, Nat.le_refl _, Nat.le_refl _⟩,
      fun _ _ => ⟨Nat.le_refl _, fun h => by omega⟩⟩
  | step y z _ hyz ih =>
    obtain ⟨hy, m1, a1⟩ := ih
    obtain ⟨hz, m2, a2⟩ := kstep_fall2 (P := P) hcfg hyz hy
    refine ⟨hz, m1.trans m2, fun hback hnl => ?_⟩
    have b1 : RankLe y.k x.k := m2.trans hback
    have b2 : RankLe z.k y.k := hback.trans m1
    obtain ⟨l1, s1⟩ := a1 b1 hnl
    obtain ⟨l2, s2⟩ := a2 b2 (fun u hu hnp => notlast_of_rank m1 b1 hu (hnl u hu hnp))
    refine ⟨Nat.le_trans l2 l1, fun hlen => ?_⟩
    by_cases c : x.k.sched.lock_len.val < y.k.sched.lock_len.val
    · have := s1 c
      omega
    · have := s2 (by omega)
      omega

/-! ## The finding for configurations with Periodic_Tasks -/

/-- **No invariant with `FollowsNone` holds of a state from whose Kernel
state a lock is granted and its unlock returns that Kernel state**, for a
configuration with Tasks of both kinds: every Task has a positive period
or MIT, and every Periodic_Task has a further nominal instant in that
Kernel state (`NotLast`). `follows_none_unsat` is the case with no
Periodic_Task. -/
theorem follows_none_unsat_mixed {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : PosPeriod cfg) (F : FollowsNone I (fun _ _ => True) cfg P)
    {k k1 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8}
    (hheld : ∀ u, u < NT.val → HeldOk cfg k u)
    (hnl : ∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg k u)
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
  have round : ∀ (x : KSt NT NR NP NL NS NE), I x → x.k = k →
      ∃ y2 : KSt NT NR NP NL NS NE, I y2 ∧ y2.k = k ∧ allowance P y2 < allowance P x := by
    intro x hI hk
    subst hk
    obtain ⟨y1, p1, e1, I1⟩ := F.lock x r true k1 hI trivial hsel hlock
    obtain ⟨hy1, m1, a1⟩ := ksteps_fall2 (P := P) hcfg p1 hheld
    obtain ⟨y2, p2, e2, I2⟩ := F.unlock y1 r true x.k I1 trivial (by rw [e1]; exact hsel1)
      (by rw [e1]; exact hunlock)
    obtain ⟨_, m2, a2⟩ := ksteps_fall2 (P := P) hcfg p2 hy1
    rw [e2] at m2
    have s1 := (a1 m2 hnl).2 (by rw [e1]; exact hlen)
    have l2 := (a2 (by rw [e2]; exact m1)
      (fun u hu hnp => notlast_of_rank m1 m2 hu (hnl u hu hnp))).1
    exact ⟨y2, I2, e2, by omega⟩
  intro n
  induction n with
  | zero =>
    intro x hn hI hk
    obtain ⟨y2, _, _, hlt⟩ := round x hI hk
    omega
  | succ n ih =>
    intro x hn hI hk
    obtain ⟨y2, I2, e2, hlt⟩ := round x hI hk
    exact ih y2 (by omega) I2 e2

/-- **The same without the repeated round as a hypothesis**: a lock is
granted and its unlock is granted (`svc_lock_again` gives the round). -/
theorem follows_none_unsat_mixed_round {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hcfg : PosPeriod cfg) (F : FollowsNone I (fun _ _ => True) cfg P)
    {k k1 k2 : logic.kernel.Kernel NT NR NP NL NS NE} {r : U8}
    (hheld : ∀ u, u < NT.val → HeldOk cfg k u)
    (hnl : ∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg k u)
    (hceil : IsCeil cfg k.sched k.sched.lock_len.val k.sched.ceiling.val)
    (hsel : logic.sched.Sched.select k.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock k cfg r = ok (true, k1))
    (hsel1 : logic.sched.Sched.select k1.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock k1 cfg r = ok (true, k2))
    (x : KSt NT NR NP NL NS NE) (hI : I x) (hk : x.k = k) : False := by
  subst hk
  obtain ⟨y1, p1, e1, I1⟩ := F.lock x r true k1 hI trivial hsel hlock
  obtain ⟨hy1, _, _⟩ := ksteps_fall2 (P := P) hcfg p1 hheld
  obtain ⟨y2, p2, e2, I2⟩ := F.unlock y1 r true k2 I1 trivial (by rw [e1]; exact hsel1)
    (by rw [e1]; exact hunlock)
  obtain ⟨hy2, _, _⟩ := ksteps_fall2 (P := P) hcfg p2 hy1
  obtain ⟨h2, r1, r2, r3, r4, r5, rt⟩ := svc_lock_again hceil hlock hunlock
  have hsel2 : logic.sched.Sched.select k2.sched cfg = ok none :=
    select_raised r1 r2 r3 r4 (by rw [r5]) hsel
  have hnl2 : ∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg k2 u := fun u hu hnp => by
    have := hnl u hu hnp
    unfold NotLast nomOf cntOf at *
    rw [rt]
    exact this
  exact follows_none_unsat_mixed hcfg F
    (fun u hu => by have := hy2 u hu; rw [e2] at this; exact this)
    hnl2 hsel2 h2 hsel1 hunlock y2 I2 e2

/-- **From the start of an execution.** With `FollowsHw` and an invariant
that holds of the boot state of the run, for a configuration with Tasks
of both kinds: if the Kernel starts, dispatches a Task, grants it a lock
and grants the unlock (each a result of the Kernel's own function,
`Sched::select` returning no Task where the Job runs), and every
Periodic_Task has a further nominal instant when the lock is taken, there
is a contradiction. -/
theorem follows_hw_unsat_mixed {I : KSt NT NR NP NL NS NE → Prop}
    {cfg : logic.Config NT NR NP} {P : Params}
    (hNT : NT.val ≤ 256) (hcfg : PosPeriod cfg) (F : FollowsHw I (fun _ _ => True) cfg P)
    {k0 ka kb kc kd : logic.kernel.Kernel NT NR NP NL NS NE} {t r : U8} {pc : U32}
    (h0 : logic.sched.Sched.new NL cfg = ok k0.sched)
    (hI : I (KSt.boot k0))
    (hns : k0.started = false)
    (hstart : logic.kernel.Kernel.start k0 cfg = ok ka)
    (hst : ka.started = true)
    (hsela : logic.sched.Sched.select ka.sched cfg = ok (some t))
    (hdisp : logic.kernel.Kernel.dispatch ka cfg t pc = ok kb)
    (hnl : ∀ u, u < NT.val → ¬ npk cfg u → NotLast cfg kb u)
    (hselb : logic.sched.Sched.select kb.sched cfg = ok none)
    (hlock : logic.kernel.Kernel.svc_lock kb cfg r = ok (true, kc))
    (hselc : logic.sched.Sched.select kc.sched cfg = ok none)
    (hunlock : logic.kernel.Kernel.svc_unlock kc cfg r = ok (true, kd)) : False := by
  have hb : KReach cfg P (KSt.boot k0) := KReach.boot k0 h0
  have hh0 : ∀ u, u < NT.val → HeldOk cfg (KSt.boot k0).k u := fun u hu h2 => by
    have := (new_views h0).1 u hu
    simp only [KSt.boot] at h2
    omega
  obtain ⟨xa, sa, ea, Ia⟩ := F.start (KSt.boot k0) ka hI trivial hns hstart
  obtain ⟨ha, _, _⟩ := ksteps_fall2 (P := P) hcfg sa hh0
  obtain ⟨xb, sb, eb, Ib⟩ := F.dispatch xa t pc kb Ia trivial (by rw [ea]; exact hst)
    (by rw [ea]; exact hsela) (by rw [ea]; exact hdisp)
  obtain ⟨hhb, _, _⟩ := ksteps_fall2 (P := P) hcfg sb ha
  have w := reach_wf (ksim hNT (sb.reach (sa.reach hb)))
  have hceil := w.ceil_is
  dsimp only [KSt.st] at hceil
  rw [eb] at hceil
  exact follows_none_unsat_mixed_round hcfg F.toFollowsNone
    (fun u hu => by have := hhb u hu; rw [eb] at this; exact this)
    hnl hceil hselb hlock hselc hunlock xb Ib eb

end P18
